use chrono::{DateTime, Utc};
use tokio_postgres::Row;
use uuid::Uuid;

use crate::db::pool::DbPool;
use crate::error::AppError;
use crate::models::*;

fn row_to_user(row: &Row) -> User {
    User {
        id: row.get("id"),
        email: row.get("email"),
        display_name: row.get("display_name"),
        role: row.get("role"),
        status: row.get("status"),
        email_verified: row.get("email_verified"),
        last_login_at: row.get("last_login_at"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

fn row_to_conversation(row: &Row) -> Conversation {
    Conversation {
        id: row.get("id"),
        user_id: row.get("user_id"),
        title: row.get("title"),
        model: row.get("model"),
        archived: row.get("archived"),
        last_activity: row.get("last_activity"),
        created_at: row.get("created_at"),
    }
}

fn row_to_message(row: &Row) -> Message {
    Message {
        id: row.get("id"),
        conversation_id: row.get("conversation_id"),
        role: row.get("role"),
        content: row.get("content"),
        metadata: row.get("metadata"),
        created_at: row.get("created_at"),
    }
}

fn row_to_user_quota(row: &Row) -> UserQuota {
    UserQuota {
        user_id: row.get("user_id"),
        plan: row.get("plan"),
        monthly_token_limit: row.get("monthly_token_limit"),
        monthly_tokens_used: row.get("monthly_tokens_used"),
        token_reset_at: row.get("token_reset_at"),
        rpm_limit: row.get("rpm_limit"),
        tpm_limit: row.get("tpm_limit"),
        max_concurrent_sandboxes: row.get("max_concurrent_sandboxes"),
    }
}

pub async fn create_user(
    pool: &DbPool,
    email: &str,
    display_name: &str,
    password_hash: &str,
) -> Result<User, AppError> {
    let client = pool.get().await?;
    let id = Uuid::new_v4();
    let row = client
        .query_one(
            "INSERT INTO users (id, email, display_name, password_hash, role, status, email_verified, created_at, updated_at)
             VALUES ($1, $2, $3, $4, 'user', 'active', false, NOW(), NOW())
             RETURNING id, email, display_name, role, status, email_verified, last_login_at, created_at, updated_at",
            &[&id, &email, &display_name, &password_hash],
        )
        .await?;
    Ok(row_to_user(&row))
}

pub async fn get_user_by_email(pool: &DbPool, email: &str) -> Result<Option<UserWithPassword>, AppError> {
    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT id, email, display_name, password_hash, role, status, email_verified, last_login_at, created_at, updated_at
             FROM users WHERE email = $1",
            &[&email],
        )
        .await?;
    Ok(row.map(|r| {
        let password_hash: String = r.get("password_hash");
        UserWithPassword {
            user: row_to_user(&r),
            password_hash,
        }
    }))
}

pub async fn get_user_by_id(pool: &DbPool, user_id: Uuid) -> Result<Option<User>, AppError> {
    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT id, email, display_name, role, status, email_verified, last_login_at, created_at, updated_at
             FROM users WHERE id = $1",
            &[&user_id],
        )
        .await?;
    Ok(row.map(|r| row_to_user(&r)))
}

pub async fn store_refresh_token(
    pool: &DbPool,
    user_id: Uuid,
    token_hash: &str,
    device_info: Option<&str>,
    expires_at: DateTime<Utc>,
) -> Result<(), AppError> {
    let client = pool.get().await?;
    client
        .execute(
            "INSERT INTO user_tokens (id, user_id, token_hash, device_info, expires_at)
             VALUES ($1, $2, $3, $4, $5)",
            &[&Uuid::new_v4(), &user_id, &token_hash, &device_info, &expires_at],
        )
        .await?;
    Ok(())
}

pub async fn validate_refresh_token(pool: &DbPool, token_hash: &str) -> Result<Option<Uuid>, AppError> {
    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT user_id FROM user_tokens
             WHERE token_hash = $1 AND revoked = false AND expires_at > NOW()",
            &[&token_hash],
        )
        .await?;
    Ok(row.map(|r| r.get::<_, Uuid>("user_id")))
}

pub async fn revoke_user_tokens(pool: &DbPool, user_id: Uuid) -> Result<(), AppError> {
    let client = pool.get().await?;
    client
        .execute(
            "UPDATE user_tokens SET revoked = true WHERE user_id = $1 AND revoked = false",
            &[&user_id],
        )
        .await?;
    Ok(())
}

/// Ensures a `user_quotas` row exists for a new user (defaults from table definition).
pub async fn insert_default_user_quota(pool: &DbPool, user_id: Uuid) -> Result<(), AppError> {
    let client = pool.get().await?;
    client
        .execute(
            "INSERT INTO user_quotas (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING",
            &[&user_id],
        )
        .await?;
    Ok(())
}

pub async fn get_user_quota(pool: &DbPool, user_id: Uuid) -> Result<Option<UserQuota>, AppError> {
    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT user_id, plan, monthly_token_limit, monthly_tokens_used, token_reset_at,
                    rpm_limit, tpm_limit, max_concurrent_sandboxes
             FROM user_quotas WHERE user_id = $1",
            &[&user_id],
        )
        .await?;
    Ok(row.map(|r| row_to_user_quota(&r)))
}

pub async fn create_conversation(
    pool: &DbPool,
    user_id: Uuid,
    title: Option<&str>,
    model: Option<&str>,
    system_prompt: Option<&str>,
) -> Result<Conversation, AppError> {
    let client = pool.get().await?;
    let id = Uuid::new_v4();
    let row = client
        .query_one(
            "INSERT INTO conversations (id, user_id, title, model, system_prompt, archived, last_activity, created_at)
             VALUES ($1, $2, $3, $4, $5, false, NOW(), NOW())
             RETURNING id, user_id, title, model, archived, last_activity, created_at",
            &[&id, &user_id, &title, &model, &system_prompt],
        )
        .await?;
    Ok(row_to_conversation(&row))
}

pub async fn list_conversations(
    pool: &DbPool,
    user_id: Uuid,
    archived: bool,
    page: i64,
    per_page: i64,
) -> Result<Vec<Conversation>, AppError> {
    let client = pool.get().await?;
    let offset = (page.max(1) - 1) * per_page.max(1);
    let rows = client
        .query(
            "SELECT id, user_id, title, model, archived, last_activity, created_at
             FROM conversations
             WHERE user_id = $1 AND archived = $2
             ORDER BY last_activity DESC
             LIMIT $3 OFFSET $4",
            &[&user_id, &archived, &per_page, &offset],
        )
        .await?;
    Ok(rows.iter().map(row_to_conversation).collect())
}

pub async fn get_conversation(
    pool: &DbPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<Option<Conversation>, AppError> {
    let client = pool.get().await?;
    let row = client
        .query_opt(
            "SELECT id, user_id, title, model, archived, last_activity, created_at
             FROM conversations WHERE id = $1 AND user_id = $2",
            &[&conversation_id, &user_id],
        )
        .await?;
    Ok(row.map(|r| row_to_conversation(&r)))
}

pub async fn delete_conversation(
    pool: &DbPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<bool, AppError> {
    let client = pool.get().await?;
    let n = client
        .execute(
            "DELETE FROM conversations WHERE id = $1 AND user_id = $2",
            &[&conversation_id, &user_id],
        )
        .await?;
    Ok(n > 0)
}

pub async fn add_message(
    pool: &DbPool,
    conversation_id: Uuid,
    role: &str,
    content: &str,
    metadata: &serde_json::Value,
) -> Result<Message, AppError> {
    let client = pool.get().await?;
    let id = Uuid::new_v4();
    let row = client
        .query_one(
            "INSERT INTO conversation_messages (id, conversation_id, role, content, metadata)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, conversation_id, role, content, metadata, created_at",
            &[&id, &conversation_id, &role, &content, &metadata],
        )
        .await?;
    Ok(row_to_message(&row))
}

pub async fn list_messages(
    pool: &DbPool,
    conversation_id: Uuid,
    limit: i64,
) -> Result<Vec<Message>, AppError> {
    let client = pool.get().await?;
    let rows = client
        .query(
            "SELECT id, conversation_id, role, content, metadata, created_at
             FROM conversation_messages
             WHERE conversation_id = $1
             ORDER BY created_at ASC
             LIMIT $2",
            &[&conversation_id, &limit],
        )
        .await?;
    Ok(rows.iter().map(row_to_message).collect())
}
