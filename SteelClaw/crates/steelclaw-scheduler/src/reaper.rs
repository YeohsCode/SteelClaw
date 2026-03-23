use std::sync::Arc;

use steelclaw_core::db::DbPool;

use crate::pool::SandboxPool;

pub async fn run_reaper(db: DbPool, pool: Arc<SandboxPool>, interval_secs: u64) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(interval_secs));
    loop {
        interval.tick().await;
        let reaped = pool.reap_idle().await;
        if !reaped.is_empty() {
            tracing::info!(count = reaped.len(), "Reaped idle sandboxes");
            if let Ok(client) = db.get().await {
                for id in &reaped {
                    let _ = client
                        .execute(
                            "UPDATE sandbox_instances SET status = 'stopped', stopped_at = NOW() WHERE id = $1",
                            &[id],
                        )
                        .await;
                }
            }
        }
    }
}
