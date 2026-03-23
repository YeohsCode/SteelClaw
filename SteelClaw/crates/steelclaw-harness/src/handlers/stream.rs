use axum::extract::{Path, State};
use axum::response::sse::{Event, Sse};
use futures::stream::Stream;
use std::convert::Infallible;
use uuid::Uuid;

use steelclaw_core::db::queries;
use steelclaw_core::error::AppError;

use crate::middleware::AuthUser;
use crate::state::{AppState, ChatEvent};

fn user_id_from_claims(auth: &AuthUser) -> Result<Uuid, AppError> {
    Uuid::parse_str(&auth.0.sub)
        .map_err(|_| AppError::Unauthorized("invalid subject in access token".into()))
}

pub async fn stream_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>> + Send>, AppError> {
    let user_id = user_id_from_claims(&auth)?;

    queries::get_conversation(&state.db, user_id, conversation_id)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation not found".into()))?;

    let mut rx = state.subscribe_stream(conversation_id).await;

    let stream = async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(event) => match event {
                    ChatEvent::SandboxAllocated {
                        sandbox_id,
                        container_id,
                        status,
                        orchestrator_url,
                    } => {
                        let data = serde_json::json!({
                            "sandbox_id": sandbox_id,
                            "container_id": container_id,
                            "status": status,
                            "orchestrator_url": orchestrator_url,
                        })
                        .to_string();
                        yield Ok(Event::default().event("sandbox_allocated").data(data));
                    }
                    ChatEvent::Done => {
                        yield Ok(Event::default().event("done").data("{}"));
                        break;
                    }
                    ChatEvent::MessageStart { message_id } => {
                        let data = serde_json::json!({ "message_id": message_id }).to_string();
                        yield Ok(Event::default().event("message_start").data(data));
                    }
                    ChatEvent::ContentDelta { delta } => {
                        let data = serde_json::json!({ "delta": delta }).to_string();
                        yield Ok(Event::default().event("content_delta").data(data));
                    }
                    ChatEvent::ContentDone { full_content } => {
                        let data = serde_json::json!({ "content": full_content }).to_string();
                        yield Ok(Event::default().event("content_done").data(data));
                    }
                    ChatEvent::Error { message } => {
                        let data = serde_json::json!({ "message": message }).to_string();
                        yield Ok(Event::default().event("error").data(data));
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(skipped = n, "SSE client lagged");
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    yield Ok(Event::default().event("done").data("{}"));
                    break;
                }
            }
        }
    };

    Ok(Sse::new(stream))
}
