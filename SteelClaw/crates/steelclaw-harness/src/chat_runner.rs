use std::sync::Arc;

use futures::StreamExt;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use steelclaw_core::config::Config;
use steelclaw_core::db::queries;
use steelclaw_core::db::DbPool;
use steelclaw_core::error::AppError;

use crate::state::ChatEvent;

#[derive(Deserialize)]
struct SandboxAllocateResponse {
    sandbox_id: Uuid,
    container_id: String,
    status: String,
    orchestrator_url: String,
}

pub async fn run_chat(
    db: DbPool,
    config: Arc<Config>,
    tx: tokio::sync::broadcast::Sender<ChatEvent>,
    conversation_id: Uuid,
    user_id: Uuid,
    model: String,
    attachments: Vec<String>,
) {
    if let Err(e) = run_chat_inner(
        &db,
        &config,
        &tx,
        conversation_id,
        user_id,
        &model,
        &attachments,
    )
    .await
    {
        tracing::error!(error = %e, "chat runner failed");
        let _ = tx.send(ChatEvent::Error {
            message: e.to_string(),
        });
    }
    let _ = tx.send(ChatEvent::Done);
}

async fn run_chat_inner(
    db: &DbPool,
    config: &Config,
    tx: &tokio::sync::broadcast::Sender<ChatEvent>,
    conversation_id: Uuid,
    user_id: Uuid,
    model: &str,
    attachments: &[String],
) -> anyhow::Result<()> {
    let client = reqwest::Client::new();
    let mut sandbox_id: Option<Uuid> = None;

    let messages = queries::list_messages(db, conversation_id, 100)
        .await
        .map_err(app_error_to_anyhow)?;

    if !attachments.is_empty() {
        let scheduler_url = format!(
            "http://{}:{}/v1/sandbox/allocate",
            resolve_host(&config.scheduler_host),
            config.scheduler_port
        );

        let upload_dir = std::env::current_dir()
            .unwrap_or_default()
            .join("uploads")
            .join(user_id.to_string())
            .join(conversation_id.to_string());

        let job_description = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Chat with attached files")
            .to_string();

        let gateway_url = format!(
            "http://{}:{}",
            resolve_host(&config.gateway_host),
            config.gateway_port
        );

        let alloc_resp = client
            .post(&scheduler_url)
            .json(&json!({
                "user_id": user_id,
                "job_description": job_description,
                "upload_dir": upload_dir.to_string_lossy(),
                "gateway_url": gateway_url,
                "gateway_token": config.gateway_internal_token,
            }))
            .send()
            .await;

        match alloc_resp {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.json::<SandboxAllocateResponse>().await {
                    sandbox_id = Some(body.sandbox_id);
                    let _ = tx.send(ChatEvent::SandboxAllocated {
                        sandbox_id: body.sandbox_id,
                        container_id: body.container_id,
                        status: body.status,
                        orchestrator_url: body.orchestrator_url,
                    });
                    tracing::info!(sandbox_id = ?sandbox_id, "Sandbox allocated for chat with attachments");
                }
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                tracing::warn!(%status, %body, "Sandbox allocation failed, falling back to direct gateway");
            }
            Err(e) => {
                tracing::warn!(error = %e, "Scheduler unreachable, falling back to direct gateway");
            }
        }
    }

    let inner = async {
        let mut api_messages: Vec<serde_json::Value> = Vec::new();

        if !attachments.is_empty() {
            let file_list = attachments.join(", ");
            api_messages.push(json!({
                "role": "system",
                "content": format!(
                    "The user has uploaded files to this conversation. File IDs: {}. \
                     If a sandbox is available, the files are mounted at /workspace/uploads/. \
                     You can help the user analyze these files using Python, shell commands, or other tools.",
                    file_list
                )
            }));
        }

        for m in &messages {
            api_messages.push(json!({ "role": m.role, "content": m.content }));
        }

        let msg_id = Uuid::new_v4().to_string();
        let _ = tx.send(ChatEvent::MessageStart {
            message_id: msg_id.clone(),
        });

        let gateway_url = format!(
            "http://{}:{}/v1/chat/completions",
            resolve_host(&config.gateway_host),
            config.gateway_port
        );

        let resp = client
            .post(&gateway_url)
            .header(
                "Authorization",
                format!("Bearer {}", config.gateway_internal_token),
            )
            .header("X-User-Id", user_id.to_string())
            .header("X-Conversation-Id", conversation_id.to_string())
            .json(&json!({
                "model": model,
                "messages": api_messages,
                "stream": true,
            }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Gateway returned {}: {}", status, body);
        }

        let mut full_content = String::new();
        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut stream_finished = false;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(newline_pos) = buffer.find('\n') {
                let line = buffer[..newline_pos].trim().to_string();
                buffer = buffer[newline_pos + 1..].to_string();

                if line.is_empty() {
                    continue;
                }

                if line == "data: [DONE]" {
                    stream_finished = true;
                    break;
                }

                if let Some(data) = line.strip_prefix("data: ") {
                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta) = parsed["choices"][0]["delta"]["content"].as_str() {
                            if !delta.is_empty() {
                                full_content.push_str(delta);
                                let _ = tx.send(ChatEvent::ContentDelta {
                                    delta: delta.to_string(),
                                });
                            }
                        }
                    }
                }
            }

            if stream_finished {
                break;
            }
        }

        if !full_content.is_empty() {
            let _ = tx.send(ChatEvent::ContentDone {
                full_content: full_content.clone(),
            });
            queries::add_message(
                db,
                conversation_id,
                "assistant",
                &full_content,
                &json!({}),
            )
            .await
            .map_err(app_error_to_anyhow)?;
        }

        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(sid) = sandbox_id {
        let release_url = format!(
            "http://{}:{}/v1/sandbox/{}/release",
            resolve_host(&config.scheduler_host),
            config.scheduler_port,
            sid
        );
        if let Err(e) = client.post(&release_url).send().await {
            tracing::warn!(error = %e, "Failed to release sandbox");
        }
    }

    inner
}

/// Resolve 0.0.0.0 to 127.0.0.1 for local connections
fn resolve_host(host: &str) -> &str {
    if host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        host
    }
}

fn app_error_to_anyhow(e: AppError) -> anyhow::Error {
    anyhow::anyhow!("{e:?}")
}
