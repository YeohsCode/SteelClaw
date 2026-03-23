use chrono::Utc;
use steelclaw_core::db::DbPool;
use steelclaw_core::error::AppError;
use uuid::Uuid;

pub async fn log_gateway_call(
    db: &DbPool,
    user_id: Uuid,
    conversation_id: Option<Uuid>,
    provider: &str,
    model: &str,
    input_tokens: i32,
    output_tokens: i32,
    estimated_cost: f64,
    latency_ms: i32,
    status: &str,
    sandbox_id: Option<Uuid>,
) -> Result<(), AppError> {
    let client = db.get().await?;
    let id = Uuid::new_v4();
    let cost_str = format!("{estimated_cost:.6}");

    client
        .execute(
            "INSERT INTO ai_gateway_logs (
                id, user_id, conversation_id, provider, model, request_type,
                input_tokens, output_tokens, estimated_cost, latency_ms, status, sandbox_id
            ) VALUES ($1, $2, $3, $4, $5, 'chat', $6, $7, CAST($8 AS NUMERIC), $9, $10, $11)",
            &[
                &id,
                &user_id,
                &conversation_id,
                &provider,
                &model,
                &input_tokens,
                &output_tokens,
                &cost_str,
                &latency_ms,
                &status,
                &sandbox_id,
            ],
        )
        .await?;

    let today = Utc::now().date_naive();
    let is_error = status != "success";
    let input_i64 = i64::from(input_tokens);
    let output_i64 = i64::from(output_tokens);
    let cost_for_fn = format!("{estimated_cost:.6}");

    client
        .execute(
            "SELECT record_ai_usage($1, $2, $3, $4, $5, $6, CAST($7 AS NUMERIC), $8)",
            &[
                &user_id,
                &today,
                &provider,
                &model,
                &input_i64,
                &output_i64,
                &cost_for_fn,
                &is_error,
            ],
        )
        .await?;

    Ok(())
}
