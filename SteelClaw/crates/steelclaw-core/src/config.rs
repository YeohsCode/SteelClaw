use std::str::FromStr;

/// Reads `key` from the environment; if missing or empty, returns `default`.
pub fn env_or<T: FromStr>(key: &str, default: T) -> T {
    std::env::var(key)
        .ok()
        .and_then(|s| {
            if s.is_empty() {
                None
            } else {
                s.parse().ok()
            }
        })
        .unwrap_or(default)
}

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub jwt_access_expiry_secs: u64,
    pub jwt_refresh_expiry_days: u64,
    pub harness_host: String,
    pub harness_port: u16,
    pub gateway_host: String,
    pub gateway_port: u16,
    pub gateway_internal_token: String,
    pub scheduler_host: String,
    pub scheduler_port: u16,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        dotenvy::dotenv().ok();

        let database_url = std::env::var("DATABASE_URL")?;
        let redis_url = std::env::var("REDIS_URL")?;
        let jwt_secret = std::env::var("JWT_SECRET")?;
        let gateway_internal_token = std::env::var("GATEWAY_INTERNAL_TOKEN")?;

        Ok(Self {
            database_url,
            redis_url,
            jwt_secret,
            jwt_access_expiry_secs: env_or("JWT_ACCESS_EXPIRY_SECS", 3600u64),
            jwt_refresh_expiry_days: env_or("JWT_REFRESH_EXPIRY_DAYS", 30u64),
            harness_host: env_or("HARNESS_HOST", "0.0.0.0".to_string()),
            harness_port: env_or("HARNESS_PORT", 8080u16),
            gateway_host: env_or("GATEWAY_HOST", "0.0.0.0".to_string()),
            gateway_port: env_or("GATEWAY_PORT", 8090u16),
            gateway_internal_token,
            scheduler_host: env_or("SCHEDULER_HOST", "0.0.0.0".to_string()),
            scheduler_port: env_or("SCHEDULER_PORT", 8091u16),
        })
    }
}
