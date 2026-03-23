use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub email_verified: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct UserWithPassword {
    pub user: User,
    pub password_hash: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UserQuota {
    pub user_id: Uuid,
    pub plan: String,
    pub monthly_token_limit: i64,
    pub monthly_tokens_used: i64,
    pub token_reset_at: DateTime<Utc>,
    pub rpm_limit: i32,
    pub tpm_limit: i32,
    pub max_concurrent_sandboxes: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Conversation {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: Option<String>,
    pub model: Option<String>,
    pub archived: bool,
    pub last_activity: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub role: String,
    pub content: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Skill {
    pub id: Uuid,
    pub name: String,
    pub version: String,
    pub description: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub approved: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct McpServer {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub transport: String,
    pub health_status: String,
    pub tools: serde_json::Value,
    pub approved: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SandboxInstance {
    pub id: Uuid,
    pub user_id: Uuid,
    pub container_id: String,
    pub status: String,
    pub cpu_limit: String,
    pub memory_limit: String,
    pub timeout_secs: i32,
    pub last_activity: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GatewayLog {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: String,
    pub model: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub estimated_cost: f64,
    pub latency_ms: Option<i32>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}
