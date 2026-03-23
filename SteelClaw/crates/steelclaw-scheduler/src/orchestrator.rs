use axum::{
    extract::{Json, Path, State},
    http::StatusCode,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::state::SchedulerState;

#[derive(Serialize)]
pub struct JobDescription {
    pub title: String,
    pub description: String,
}

#[derive(Deserialize)]
pub struct ProxyCompletionRequest {
    pub messages: Vec<Value>,
    pub model: Option<String>,
    pub stream: Option<bool>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub tools: Option<Vec<Value>>,
}

#[derive(Deserialize)]
pub struct StatusUpdate {
    pub state: String,
    pub message: Option<String>,
    pub iteration: Option<u32>,
}

#[derive(Deserialize)]
pub struct CompletionReport {
    pub success: bool,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct JobEvent {
    pub job_id: Uuid,
    pub event_type: String,
    pub data: Value,
}

pub fn router() -> Router<SchedulerState> {
    Router::new()
        .route("/worker/{job_id}/job", get(get_job))
        .route("/worker/{job_id}/llm/complete", post(llm_proxy))
        .route("/worker/{job_id}/status", post(report_status))
        .route("/worker/{job_id}/complete", post(report_complete))
        .route("/worker/{job_id}/event", post(job_event))
        .route("/health", get(|| async { "ok" }))
}

async fn get_job(
    State(state): State<SchedulerState>,
    Path(job_id): Path<Uuid>,
) -> Result<Json<JobDescription>, StatusCode> {
    let sandbox = state
        .sandbox_pool
        .get(job_id)
        .await
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(JobDescription {
        title: format!("Job {}", job_id),
        description: sandbox.job_description.unwrap_or_default(),
    }))
}

async fn llm_proxy(
    State(state): State<SchedulerState>,
    Path(job_id): Path<Uuid>,
    Json(req): Json<ProxyCompletionRequest>,
) -> Result<Json<Value>, StatusCode> {
    let sandbox = state
        .sandbox_pool
        .get(job_id)
        .await
        .ok_or(StatusCode::NOT_FOUND)?;

    let gateway_host = if state.config.gateway_host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        state.config.gateway_host.as_str()
    };
    let gateway_url = format!(
        "http://{}:{}/v1/chat/completions",
        gateway_host, state.config.gateway_port
    );

    let mut body = serde_json::json!({
        "model": req.model.unwrap_or_else(|| "gpt-4o".to_string()),
        "messages": req.messages,
        "stream": req.stream.unwrap_or(false),
        "max_tokens": req.max_tokens,
        "temperature": req.temperature,
    });
    if let Some(ref tools) = req.tools {
        body["tools"] = json!(tools);
    }

    let client = reqwest::Client::new();
    let resp = client
        .post(&gateway_url)
        .header(
            "Authorization",
            format!("Bearer {}", state.config.gateway_internal_token),
        )
        .header("X-User-Id", sandbox.user_id.to_string())
        .header("X-Sandbox-Id", job_id.to_string())
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Gateway proxy failed");
            StatusCode::BAD_GATEWAY
        })?;

    let status = resp.status();
    let text = resp.text().await.map_err(|_| StatusCode::BAD_GATEWAY)?;

    if !status.is_success() {
        tracing::error!(%status, body = %text, "Gateway returned error");
        return Err(StatusCode::BAD_GATEWAY);
    }

    let parsed: Value = serde_json::from_str(&text).map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(parsed))
}

async fn report_status(
    State(state): State<SchedulerState>,
    Path(job_id): Path<Uuid>,
    Json(update): Json<StatusUpdate>,
) -> StatusCode {
    tracing::info!(%job_id, state = %update.state, "Worker status update");

    if let Some(ref tx) = *state.job_events.read().await {
        let _ = tx.send(JobEvent {
            job_id,
            event_type: "status".to_string(),
            data: json!({
                "state": update.state,
                "message": update.message,
                "iteration": update.iteration,
            }),
        });
    }

    StatusCode::OK
}

async fn report_complete(
    State(state): State<SchedulerState>,
    Path(job_id): Path<Uuid>,
    Json(report): Json<CompletionReport>,
) -> StatusCode {
    tracing::info!(%job_id, success = report.success, "Worker completed");

    if let Some(ref tx) = *state.job_events.read().await {
        let _ = tx.send(JobEvent {
            job_id,
            event_type: "complete".to_string(),
            data: json!({
                "success": report.success,
                "message": report.message,
            }),
        });
    }

    let _ = state.sandbox_pool.release(job_id).await;

    StatusCode::OK
}

async fn job_event(
    State(state): State<SchedulerState>,
    Path(job_id): Path<Uuid>,
    Json(data): Json<Value>,
) -> StatusCode {
    if let Some(ref tx) = *state.job_events.read().await {
        let _ = tx.send(JobEvent {
            job_id,
            event_type: data["type"].as_str().unwrap_or("unknown").to_string(),
            data,
        });
    }
    StatusCode::OK
}
