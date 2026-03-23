use axum::{
    extract::{Json, Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::pool::SandboxPool;
use crate::state::SchedulerState;
use steelclaw_core::error::AppError;

#[derive(Deserialize)]
pub struct AllocateRequest {
    pub user_id: Uuid,
    pub job_id: Option<Uuid>,
    pub job_description: String,
    pub upload_dir: Option<String>,
    pub gateway_url: Option<String>,
    pub gateway_token: Option<String>,
    pub cpu: Option<String>,
    pub memory: Option<String>,
    pub timeout_secs: Option<i32>,
}

#[derive(Serialize)]
pub struct AllocateResponse {
    pub sandbox_id: Uuid,
    pub container_id: String,
    pub status: String,
    pub orchestrator_url: String,
}

fn orchestrator_url_for_client(state: &SchedulerState) -> String {
    let host = if state.config.scheduler_host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        state.config.scheduler_host.as_str()
    };
    format!("http://{}:{}", host, state.orchestrator_port)
}

pub async fn allocate(
    State(state): State<SchedulerState>,
    Json(req): Json<AllocateRequest>,
) -> Result<Json<AllocateResponse>, AppError> {
    let gateway_url = req.gateway_url.unwrap_or_else(|| {
        SandboxPool::gateway_base_url_for_container(state.config.gateway_port)
    });
    let gateway_token = req
        .gateway_token
        .unwrap_or_else(|| state.config.gateway_internal_token.clone());

    let info = state
        .sandbox_pool
        .allocate(
            req.user_id,
            &req.job_description,
            req.upload_dir.clone(),
            &gateway_url,
            &gateway_token,
        )
        .await?;

    let cpu = req.cpu.as_deref().unwrap_or("1");
    let memory = req.memory.as_deref().unwrap_or("512Mi");
    let timeout_secs = req.timeout_secs.unwrap_or(300);

    let client = state.db.get().await?;
    client
        .execute(
            "INSERT INTO sandbox_instances (id, user_id, container_id, status, cpu_limit, memory_limit, timeout_secs, current_job_id, last_activity, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())
             ON CONFLICT (id) DO UPDATE SET
               user_id = EXCLUDED.user_id,
               container_id = EXCLUDED.container_id,
               status = EXCLUDED.status,
               cpu_limit = EXCLUDED.cpu_limit,
               memory_limit = EXCLUDED.memory_limit,
               timeout_secs = EXCLUDED.timeout_secs,
               current_job_id = EXCLUDED.current_job_id,
               last_activity = NOW(),
               stopped_at = NULL,
               idle_since = NULL",
            &[
                &info.id,
                &info.user_id,
                &info.container_id,
                &info.status,
                &cpu,
                &memory,
                &timeout_secs,
                &req.job_id,
            ],
        )
        .await?;

    Ok(Json(AllocateResponse {
        sandbox_id: info.id,
        container_id: info.container_id,
        status: info.status,
        orchestrator_url: orchestrator_url_for_client(&state),
    }))
}

pub async fn release(
    State(state): State<SchedulerState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    state.sandbox_pool.release(id).await?;

    let client = state.db.get().await?;
    client
        .execute(
            "UPDATE sandbox_instances SET status = 'stopped', stopped_at = NOW(), last_activity = NOW() WHERE id = $1",
            &[&id],
        )
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn heartbeat(
    State(state): State<SchedulerState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    state.sandbox_pool.heartbeat(id).await?;

    let client = state.db.get().await?;
    client
        .execute(
            "UPDATE sandbox_instances SET last_activity = NOW() WHERE id = $1",
            &[&id],
        )
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_sandboxes(State(state): State<SchedulerState>) -> Json<serde_json::Value> {
    let sandboxes = state.sandbox_pool.list().await;
    let data: Vec<serde_json::Value> = sandboxes
        .iter()
        .map(|s| {
            serde_json::json!({
                "id": s.id,
                "user_id": s.user_id,
                "container_id": s.container_id,
                "status": s.status,
                "created_at": s.created_at.to_rfc3339(),
                "last_activity": s.last_activity.to_rfc3339(),
                "job_description": s.job_description,
                "orchestrator_token": s.orchestrator_token,
            })
        })
        .collect();
    Json(serde_json::json!({"data": data, "total": data.len()}))
}
