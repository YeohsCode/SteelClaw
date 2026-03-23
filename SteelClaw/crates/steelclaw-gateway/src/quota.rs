use steelclaw_core::db::{queries, DbPool};
use steelclaw_core::error::AppError;
use uuid::Uuid;

pub async fn check_quota(db: &DbPool, user_id: Uuid) -> Result<(), AppError> {
    let Some(quota) = queries::get_user_quota(db, user_id).await? else {
        return Err(AppError::NotFound("user quota not found".to_string()));
    };

    if quota.monthly_tokens_used >= quota.monthly_token_limit {
        return Err(AppError::QuotaExceeded {
            limit: quota.monthly_token_limit,
            used: quota.monthly_tokens_used,
            resets_at: quota.token_reset_at,
        });
    }

    Ok(())
}
