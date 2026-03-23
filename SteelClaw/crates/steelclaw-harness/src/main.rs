mod chat_runner;
mod handlers;
mod middleware;
mod state;

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::RwLock;

use axum::{
    middleware as axum_middleware,
    routing::{delete, get, post},
    Router,
};
use axum::routing::any;
use steelclaw_core::config::Config;
use steelclaw_core::db::create_pool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::handlers::auth;
use crate::handlers::chat;
use crate::handlers::upload;
use crate::middleware::inject_jwt_secret;
use crate::state::AppState;

async fn stub_not_implemented() -> axum::http::StatusCode {
    axum::http::StatusCode::NOT_IMPLEMENTED
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let pool = create_pool(&config.database_url).await?;
    let config = Arc::new(config);
    let state = AppState {
        db: pool,
        config: Arc::clone(&config),
        streams: Arc::new(RwLock::new(HashMap::new())),
    };

    let stub_router = Router::new()
        .route("/", any(stub_not_implemented))
        .route("/{*path}", any(stub_not_implemented));

    let public = Router::new()
        .route("/api/v1/auth/register", post(auth::register))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/refresh", post(auth::refresh));

    let protected = Router::new()
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/logout", delete(auth::logout))
        .route(
            "/api/v1/chat/conversations/{id}/upload",
            post(upload::upload_file),
        )
        .nest("/api/v1/chat", chat::router())
        .nest("/api/v1/memory", stub_router.clone())
        .nest("/api/v1/skills", stub_router.clone())
        .nest("/api/v1/admin", stub_router)
        .layer(axum_middleware::from_fn_with_state(
            state.clone(),
            inject_jwt_secret,
        ));

    let app = Router::new()
        .merge(public)
        .merge(protected)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = format!(
        "{}:{}",
        config.harness_host, config.harness_port
    );
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "steelclaw-harness listening");
    axum::serve(listener, app).await?;

    Ok(())
}
