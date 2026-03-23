use axum::{
    extract::{Multipart, Path, State},
    Json,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use tokio::fs;
use uuid::Uuid;

use steelclaw_core::db::queries;
use steelclaw_core::error::AppError;

use crate::middleware::AuthUser;
use crate::state::AppState;

const MAX_FILE_SIZE: usize = 50 * 1024 * 1024; // 50MB

#[derive(Serialize)]
pub struct UploadedFile {
    pub id: String,
    pub name: String,
    pub size: usize,
    pub content_type: String,
}

fn upload_dir(user_id: Uuid, conversation_id: Uuid) -> PathBuf {
    PathBuf::from("uploads")
        .join(user_id.to_string())
        .join(conversation_id.to_string())
}

pub async fn upload_file(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<Json<Value>, AppError> {
    let user_id = Uuid::parse_str(&auth.0.sub)
        .map_err(|_| AppError::Unauthorized("invalid subject".into()))?;

    // Verify conversation ownership
    queries::get_conversation(&state.db, user_id, conversation_id)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation not found".into()))?;

    let dir = upload_dir(user_id, conversation_id);
    fs::create_dir_all(&dir).await.map_err(|e| {
        AppError::Internal(format!("failed to create upload directory: {}", e))
    })?;

    let mut uploaded_files = Vec::new();

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        AppError::Validation(format!("multipart error: {}", e))
    })? {
        let original_name = field.file_name().unwrap_or("unnamed").to_string();
        let content_type = field
            .content_type()
            .map(|m| m.to_string())
            .unwrap_or_else(|| "application/octet-stream".to_string());

        let data = field.bytes().await.map_err(|e| {
            AppError::Validation(format!("failed to read file: {}", e))
        })?;

        if data.len() > MAX_FILE_SIZE {
            return Err(AppError::Validation(format!(
                "file too large: {} bytes (max {})",
                data.len(),
                MAX_FILE_SIZE
            )));
        }

        let file_id = Uuid::new_v4().to_string();
        // Preserve extension from original name
        let ext = std::path::Path::new(&original_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let stored_name = if ext.is_empty() {
            file_id.clone()
        } else {
            format!("{}.{}", file_id, ext)
        };

        let file_path = dir.join(&stored_name);
        fs::write(&file_path, &data).await.map_err(|e| {
            AppError::Internal(format!("failed to write file: {}", e))
        })?;

        uploaded_files.push(UploadedFile {
            id: file_id,
            name: original_name,
            size: data.len(),
            content_type,
        });
    }

    if uploaded_files.is_empty() {
        return Err(AppError::Validation("no files uploaded".into()));
    }

    Ok(Json(json!({ "files": uploaded_files })))
}
