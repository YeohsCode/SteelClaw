use std::sync::Arc;

use axum::Router;
use tokio::sync::{broadcast, RwLock};
use tower_http::trace::TraceLayer;

mod api;
mod orchestrator;
mod pool;
mod reaper;
mod state;

const ORCHESTRATOR_PORT: u16 = 50051;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .json()
        .init();

    let config = steelclaw_core::config::Config::from_env()?;
    let db = steelclaw_core::db::create_pool(&config.database_url).await?;

    let sandbox_pool = Arc::new(
        pool::SandboxPool::new(
            50,  // max_containers from config
            300, // idle_timeout_secs from config
            ORCHESTRATOR_PORT,
        )
        .await?,
    );

    let (job_tx, _job_rx) = broadcast::channel::<orchestrator::JobEvent>(256);

    let state = state::SchedulerState {
        db,
        config: Arc::new(config.clone()),
        sandbox_pool: sandbox_pool.clone(),
        job_events: Arc::new(RwLock::new(Some(job_tx))),
        orchestrator_port: ORCHESTRATOR_PORT,
    };

    let reaper_pool = sandbox_pool.clone();
    let reaper_db = state.db.clone();
    tokio::spawn(async move {
        reaper::run_reaper(reaper_db, reaper_pool, 60).await;
    });

    let app = Router::new()
        .route("/v1/sandbox/allocate", axum::routing::post(api::allocate))
        .route("/v1/sandbox/{id}/release", axum::routing::post(api::release))
        .route("/v1/sandbox/{id}/heartbeat", axum::routing::post(api::heartbeat))
        .route("/v1/sandboxes", axum::routing::get(api::list_sandboxes))
        .route("/health", axum::routing::get(|| async { "ok" }))
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    let orch_router = orchestrator::router().with_state(state);
    let orch_addr = format!("0.0.0.0:{ORCHESTRATOR_PORT}");
    let orch_listener = tokio::net::TcpListener::bind(&orch_addr).await?;
    tokio::spawn(async move {
        tracing::info!("Orchestrator API listening on {}", orch_addr);
        axum::serve(orch_listener, orch_router).await.unwrap();
    });

    let addr = format!("{}:{}", config.scheduler_host, config.scheduler_port);
    tracing::info!("Sandbox Scheduler listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
