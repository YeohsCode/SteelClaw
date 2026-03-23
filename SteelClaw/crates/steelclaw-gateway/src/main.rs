use std::sync::Arc;

use axum::{routing::get, routing::post, Router};
use tower_http::trace::TraceLayer;

mod audit;
mod auth;
mod proxy;
mod quota;
mod rate_limiter;
mod state;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .json()
        .init();

    let config = steelclaw_core::config::Config::from_env()?;
    let db = steelclaw_core::db::create_pool(&config.database_url).await?;

    let rpm_limit = std::env::var("GATEWAY_RPM_LIMIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60u32);

    let state = state::GatewayState {
        db,
        config: Arc::new(config.clone()),
        http: reqwest::Client::new(),
        rate_limiter: Arc::new(rate_limiter::RateLimiter::new(rpm_limit)),
    };

    let app = Router::new()
        .route(
            "/v1/chat/completions",
            post(proxy::chat_completions),
        )
        .route("/health", get(|| async { "ok" }))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = format!("{}:{}", config.gateway_host, config.gateway_port);
    tracing::info!("AI Gateway listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
