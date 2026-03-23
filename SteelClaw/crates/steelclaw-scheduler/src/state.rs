use std::sync::Arc;

use tokio::sync::{broadcast, RwLock};

use steelclaw_core::{config::Config, db::DbPool};

use crate::orchestrator::JobEvent;
use crate::pool::SandboxPool;

#[derive(Clone)]
pub struct SchedulerState {
    pub db: DbPool,
    pub config: Arc<Config>,
    pub sandbox_pool: Arc<SandboxPool>,
    pub job_events: Arc<RwLock<Option<broadcast::Sender<JobEvent>>>>,
    pub orchestrator_port: u16,
}
