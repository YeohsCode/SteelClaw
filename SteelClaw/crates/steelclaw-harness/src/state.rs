use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

use steelclaw_core::{config::Config, db::DbPool};

#[derive(Clone, Debug, serde::Serialize)]
pub enum ChatEvent {
    SandboxAllocated {
        sandbox_id: Uuid,
        container_id: String,
        status: String,
        orchestrator_url: String,
    },
    MessageStart { message_id: String },
    ContentDelta { delta: String },
    ContentDone { full_content: String },
    Error { message: String },
    Done,
}

#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub config: Arc<Config>,
    pub streams: Arc<RwLock<HashMap<Uuid, broadcast::Sender<ChatEvent>>>>,
}

impl AppState {
    pub async fn get_or_create_stream(&self, conversation_id: Uuid) -> broadcast::Sender<ChatEvent> {
        let mut map = self.streams.write().await;
        map.entry(conversation_id)
            .or_insert_with(|| broadcast::channel(256).0)
            .clone()
    }

    pub async fn subscribe_stream(&self, conversation_id: Uuid) -> broadcast::Receiver<ChatEvent> {
        let sender = self.get_or_create_stream(conversation_id).await;
        sender.subscribe()
    }
}
