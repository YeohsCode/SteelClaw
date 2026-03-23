use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};

use super::stream;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use steelclaw_core::db::queries;
use steelclaw_core::error::AppError;

use crate::middleware::AuthUser;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(default)]
    pub archived: bool,
    #[serde(default = "default_page")]
    pub page: i64,
    #[serde(default = "default_per_page")]
    pub per_page: i64,
}

fn default_page() -> i64 {
    1
}

fn default_per_page() -> i64 {
    20
}

#[derive(Debug, Deserialize)]
pub struct CreateConversationRequest {
    pub title: Option<String>,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SendMessageRequest {
    pub content: String,
    #[serde(default)]
    pub attachments: Vec<String>, // file IDs from upload
}

fn user_id_from_claims(auth: &AuthUser) -> Result<Uuid, AppError> {
    Uuid::parse_str(&auth.0.sub)
        .map_err(|_| AppError::Unauthorized("invalid subject in access token".into()))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/conversations", get(list_conversations).post(create_conversation))
        .route(
            "/conversations/{id}",
            get(get_conversation).delete(delete_conversation),
        )
        .route(
            "/conversations/{id}/messages",
            get(list_conversation_messages).post(send_message),
        )
        .route(
            "/conversations/{id}/stream",
            get(stream::stream_conversation),
        )
}

pub async fn list_conversations(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(params): Query<ListParams>,
) -> Result<Json<Value>, AppError> {
    let user_id = user_id_from_claims(&auth)?;
    let list = queries::list_conversations(
        &state.db,
        user_id,
        params.archived,
        params.page,
        params.per_page,
    )
    .await?;
    Ok(Json(json!({ "conversations": list })))
}

pub async fn create_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<CreateConversationRequest>,
) -> Result<Json<Value>, AppError> {
    let user_id = user_id_from_claims(&auth)?;
    let conv = queries::create_conversation(
        &state.db,
        user_id,
        body.title.as_deref(),
        body.model.as_deref(),
        body.system_prompt.as_deref(),
    )
    .await?;
    Ok(Json(json!({ "conversation": conv })))
}

pub async fn get_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, AppError> {
    let user_id = user_id_from_claims(&auth)?;
    let conv = queries::get_conversation(&state.db, user_id, id)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation not found".into()))?;
    Ok(Json(json!({ "conversation": conv })))
}

pub async fn list_conversation_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Value>, AppError> {
    let user_id = user_id_from_claims(&auth)?;
    queries::get_conversation(&state.db, user_id, conversation_id)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation not found".into()))?;
    let messages = queries::list_messages(&state.db, conversation_id, 500).await?;
    Ok(Json(json!({ "messages": messages })))
}

pub async fn delete_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let user_id = user_id_from_claims(&auth)?;
    let deleted = queries::delete_conversation(&state.db, user_id, id).await?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Ok(StatusCode::NOT_FOUND)
    }
}

pub async fn send_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
    Json(body): Json<SendMessageRequest>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let user_id = user_id_from_claims(&auth)?;
    let conv = queries::get_conversation(&state.db, user_id, conversation_id)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation not found".into()))?;

    if body.content.is_empty() {
        return Err(AppError::Validation("content must not be empty".into()));
    }

    let metadata = if body.attachments.is_empty() {
        json!({})
    } else {
        json!({"attachments": body.attachments})
    };
    let msg = queries::add_message(
        &state.db,
        conversation_id,
        "user",
        &body.content,
        &metadata,
    )
    .await?;

    let model = conv
        .model
        .unwrap_or_else(|| "gpt-4o".to_string());
    let tx = state.get_or_create_stream(conversation_id).await;
    let db = state.db.clone();
    let config = state.config.clone();
    tokio::spawn(async move {
        crate::chat_runner::run_chat(
            db,
            config,
            tx,
            conversation_id,
            user_id,
            model,
            body.attachments,
        )
        .await;
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "message_id": msg.id,
            "status": "processing",
            "stream_url": format!("/api/v1/chat/conversations/{}/stream", conversation_id),
        })),
    ))
}
