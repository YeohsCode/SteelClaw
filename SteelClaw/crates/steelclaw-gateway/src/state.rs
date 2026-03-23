use std::sync::Arc;

use reqwest::Client;
use steelclaw_core::{config::Config, db::DbPool};

use crate::rate_limiter::RateLimiter;

#[derive(Clone)]
pub struct GatewayState {
    pub db: DbPool,
    pub config: Arc<Config>,
    pub http: Client,
    pub rate_limiter: Arc<RateLimiter>,
}
