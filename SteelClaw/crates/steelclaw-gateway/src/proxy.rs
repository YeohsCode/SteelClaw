use std::convert::Infallible;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Json, Response, Sse};
use bytes::Bytes;
use chrono::Utc;
use futures_util::stream::Stream;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_stream::wrappers::UnboundedReceiverStream;
use uuid::Uuid;

use crate::audit::log_gateway_call;
use crate::auth::GatewayAuth;
use crate::quota::check_quota;
use crate::state::GatewayState;
use steelclaw_core::error::AppError;

#[derive(Deserialize, Clone)]
pub struct ChatCompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Deserialize, Serialize)]
pub struct ChatCompletionResponse {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub model: String,
    pub choices: Vec<Choice>,
    pub usage: Usage,
}

#[derive(Deserialize, Serialize)]
pub struct Choice {
    pub index: u32,
    pub message: ChatMessage,
    #[serde(default)]
    pub finish_reason: String,
}

#[derive(Deserialize, Serialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

type ChatSseStream = UnboundedReceiverStream<Result<Event, Infallible>>;

fn estimate_cost(prompt_tokens: u32, completion_tokens: u32) -> f64 {
    // MVP placeholder pricing curve (not provider-accurate).
    f64::from(prompt_tokens) * 1.5e-6 + f64::from(completion_tokens) * 2.0e-6
}

fn rough_token_estimate(char_count: usize) -> i32 {
    ((char_count + 3) / 4).max(1) as i32
}

fn estimate_prompt_tokens(messages: &[ChatMessage]) -> i32 {
    let sum: usize = messages.iter().map(|m| m.content.len()).sum();
    rough_token_estimate(sum)
}

fn mock_completion(req: &ChatCompletionRequest) -> ChatCompletionResponse {
    let prompt_tokens = 8u32;
    let completion_tokens = 12u32;
    ChatCompletionResponse {
        id: format!("chatcmpl-mock-{}", Uuid::new_v4()),
        object: "chat.completion".to_string(),
        created: Utc::now().timestamp(),
        model: req.model.clone(),
        choices: vec![Choice {
            index: 0,
            message: ChatMessage {
                role: "assistant".to_string(),
                content: "Mock completion (set OPENAI_API_KEY to call OpenAI).".to_string(),
            },
            finish_reason: "stop".to_string(),
        }],
        usage: Usage {
            prompt_tokens,
            completion_tokens,
            total_tokens: prompt_tokens + completion_tokens,
        },
    }
}

fn mock_stream_chunk_json(model: &str, content: &str, is_last: bool) -> String {
    let finish_reason: Value = if is_last {
        json!("stop")
    } else {
        Value::Null
    };
    json!({
        "id": format!("chatcmpl-mock-{}", Uuid::new_v4()),
        "object": "chat.completion.chunk",
        "created": Utc::now().timestamp(),
        "model": model,
        "choices": [{
            "index": 0,
            "delta": { "content": content },
            "finish_reason": finish_reason
        }]
    })
    .to_string()
}

async fn forward_openai_sse<S>(mut byte_stream: S, tx: tokio::sync::mpsc::UnboundedSender<Result<Event, Infallible>>, state: GatewayState, user_id: Uuid, conversation_id: Option<Uuid>, sandbox_id: Option<Uuid>, model: String, messages: Vec<ChatMessage>, started: Instant)
where
    S: Stream<Item = Result<Bytes, reqwest::Error>> + Unpin,
{
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut saw_done = false;
    let mut stream_error = false;

    while let Some(item) = byte_stream.next().await {
        match item {
            Ok(b) => {
                buf.push_str(&String::from_utf8_lossy(&b));
                loop {
                    let Some(nl) = buf.find('\n') else {
                        break;
                    };
                    let raw_line = buf[..nl].to_string();
                    buf.replace_range(..nl + 1, "");
                    let line = raw_line.trim_end_matches('\r');
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(rest) = line.strip_prefix("data:") {
                        let data = rest.trim();
                        if data.is_empty() {
                            continue;
                        }
                        if data == "[DONE]" {
                            let _ = tx.send(Ok(Event::default().data("[DONE]")));
                            saw_done = true;
                            break;
                        }
                        if let Ok(v) = serde_json::from_str::<Value>(data) {
                            if let Some(s) = v
                                .get("choices")
                                .and_then(|c| c.as_array())
                                .and_then(|a| a.first())
                                .and_then(|c| c.get("delta"))
                                .and_then(|d| d.get("content"))
                                .and_then(|x| x.as_str())
                            {
                                out_chars += s.len();
                            }
                        }
                        let _ = tx.send(Ok(Event::default().data(data)));
                    }
                }
                if saw_done {
                    break;
                }
            }
            Err(e) => {
                tracing::error!(error = %e, "OpenAI streaming chunk read failed");
                stream_error = true;
                break;
            }
        }
    }

    if !saw_done {
        let _ = tx.send(Ok(Event::default().data("[DONE]")));
    }

    let latency_ms = started.elapsed().as_millis() as i32;
    let input = estimate_prompt_tokens(&messages);
    let output = rough_token_estimate(out_chars);
    let status = if stream_error { "error" } else { "success" };
    let provider = "openai";

    if status == "success" {
        let cost = estimate_cost(input as u32, output as u32);
        let _ = log_gateway_call(
            &state.db,
            user_id,
            conversation_id,
            provider,
            &model,
            input,
            output,
            cost,
            latency_ms,
            status,
            sandbox_id,
        )
        .await;
    } else {
        let _ = log_gateway_call(
            &state.db,
            user_id,
            conversation_id,
            provider,
            &model,
            0,
            0,
            0.0,
            latency_ms,
            "error",
            sandbox_id,
        )
        .await;
    }
}

async fn mock_sse_stream_task(
    tx: tokio::sync::mpsc::UnboundedSender<Result<Event, Infallible>>,
    model: String,
    messages: Vec<ChatMessage>,
    state: GatewayState,
    user_id: Uuid,
    conversation_id: Option<Uuid>,
    sandbox_id: Option<Uuid>,
    started: Instant,
) {
    const MOCK_TEXT: &str = "This is a mock streaming response from SteelClaw AI Gateway.";
    let words: Vec<&str> = MOCK_TEXT.split_whitespace().collect();
    let n = words.len();

    for i in 0..n {
        if i > 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let content: String = if i + 1 < n {
            format!("{} ", words[i])
        } else {
            words[i].to_string()
        };
        let chunk = mock_stream_chunk_json(&model, &content, i + 1 == n);
        let _ = tx.send(Ok(Event::default().data(chunk)));
    }
    let _ = tx.send(Ok(Event::default().data("[DONE]")));

    let latency_ms = started.elapsed().as_millis() as i32;
    let input = estimate_prompt_tokens(&messages);
    let output = rough_token_estimate(MOCK_TEXT.len());
    let cost = estimate_cost(input as u32, output as u32);
    let _ = log_gateway_call(
        &state.db,
        user_id,
        conversation_id,
        "mock",
        &model,
        input,
        output,
        cost,
        latency_ms,
        "success",
        sandbox_id,
    )
    .await;
}

async fn handle_streaming(
    state: GatewayState,
    auth: GatewayAuth,
    req: ChatCompletionRequest,
) -> Result<Sse<ChatSseStream>, AppError> {
    let started = Instant::now();
    let api_key = std::env::var("OPENAI_API_KEY").ok().filter(|s| !s.is_empty());

    if let Some(key) = api_key {
        let body = json!({
            "model": req.model,
            "messages": req.messages,
            "stream": true,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
        });

        let upstream = state
            .http
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "OpenAI request failed");
                AppError::Internal("failed to reach OpenAI".to_string())
            })?;

        let status_code = upstream.status();
        if !status_code.is_success() {
            let text = upstream.text().await.map_err(|e| {
                tracing::error!(error = %e, "OpenAI response body read failed");
                AppError::Internal("failed to read OpenAI response".to_string())
            })?;
            tracing::error!(%status_code, body = %text, "OpenAI returned error");
            return Err(AppError::Internal(format!(
                "OpenAI error: {status_code} {text}"
            )));
        }

        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let state_for_task = state.clone();
        let user_id = auth.user_id;
        let conversation_id = auth.conversation_id;
        let sandbox_id = auth.sandbox_id;
        let model = req.model.clone();
        let messages = req.messages.clone();
        let byte_stream = upstream.bytes_stream();

        tokio::spawn(async move {
            forward_openai_sse(byte_stream, tx, state_for_task, user_id, conversation_id, sandbox_id, model, messages, started).await;
        });

        Ok(Sse::new(UnboundedReceiverStream::new(rx)))
    } else {
        tracing::info!("OPENAI_API_KEY not set; returning mock streaming completion");
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let state_for_task = state.clone();
        let user_id = auth.user_id;
        let conversation_id = auth.conversation_id;
        let sandbox_id = auth.sandbox_id;
        let model = req.model.clone();
        let messages = req.messages.clone();

        tokio::spawn(async move {
            mock_sse_stream_task(
                tx,
                model,
                messages,
                state_for_task,
                user_id,
                conversation_id,
                sandbox_id,
                started,
            )
            .await;
        });

        Ok(Sse::new(UnboundedReceiverStream::new(rx)))
    }
}

async fn handle_non_streaming(
    state: GatewayState,
    auth: GatewayAuth,
    req: ChatCompletionRequest,
) -> Result<Json<ChatCompletionResponse>, AppError> {
    let started = Instant::now();
    let provider = "openai";
    let api_key = std::env::var("OPENAI_API_KEY").ok().filter(|s| !s.is_empty());

    let (response, status, err_detail, log_provider) = if let Some(key) = api_key {
        let body = json!({
            "model": req.model,
            "messages": req.messages,
            "stream": false,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
        });

        let upstream = state
            .http
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "OpenAI request failed");
                AppError::Internal("failed to reach OpenAI".to_string())
            })?;

        let status_code = upstream.status();
        let text = upstream.text().await.map_err(|e| {
            tracing::error!(error = %e, "OpenAI response body read failed");
            AppError::Internal("failed to read OpenAI response".to_string())
        })?;

        if !status_code.is_success() {
            tracing::error!(%status_code, body = %text, "OpenAI returned error");
            (
                None,
                "error",
                Some(format!("OpenAI error: {status_code} {text}")),
                provider,
            )
        } else {
            match serde_json::from_str::<ChatCompletionResponse>(&text) {
                Ok(parsed) => (Some(parsed), "success", None, provider),
                Err(e) => {
                    tracing::error!(error = %e, body = %text, "OpenAI JSON parse failed");
                    (
                        None,
                        "error",
                        Some("invalid JSON from OpenAI".to_string()),
                        provider,
                    )
                }
            }
        }
    } else {
        tracing::info!("OPENAI_API_KEY not set; returning mock completion");
        (Some(mock_completion(&req)), "success", None, "mock")
    };

    let latency_ms = started.elapsed().as_millis() as i32;

    match (response, err_detail) {
        (Some(resp), None) => {
            let input = resp.usage.prompt_tokens as i32;
            let output = resp.usage.completion_tokens as i32;
            let cost = estimate_cost(resp.usage.prompt_tokens, resp.usage.completion_tokens);
            log_gateway_call(
                &state.db,
                auth.user_id,
                auth.conversation_id,
                log_provider,
                &req.model,
                input,
                output,
                cost,
                latency_ms,
                status,
                auth.sandbox_id,
            )
            .await?;
            Ok(Json(resp))
        }
        (_, optional_err) => {
            let msg = optional_err.unwrap_or_else(|| "upstream error".to_string());
            let _ = log_gateway_call(
                &state.db,
                auth.user_id,
                auth.conversation_id,
                log_provider,
                &req.model,
                0,
                0,
                0.0,
                latency_ms,
                "error",
                auth.sandbox_id,
            )
            .await;
            Err(AppError::Internal(msg))
        }
    }
}

pub async fn chat_completions(
    State(state): State<GatewayState>,
    auth: GatewayAuth,
    Json(req): Json<ChatCompletionRequest>,
) -> Result<Response, AppError> {
    state.rate_limiter.check(&auth.user_id.to_string())?;

    check_quota(&state.db, auth.user_id).await?;

    if req.stream {
        Ok(handle_streaming(state, auth, req).await?.into_response())
    } else {
        Ok(handle_non_streaming(state, auth, req).await?.into_response())
    }
}
