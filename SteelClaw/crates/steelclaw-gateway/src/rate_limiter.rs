use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use steelclaw_core::error::AppError;

pub struct RateLimiter {
    windows: Mutex<HashMap<String, Vec<Instant>>>,
    rpm_limit: u32,
}

impl RateLimiter {
    pub fn new(rpm_limit: u32) -> Self {
        Self {
            windows: Mutex::new(HashMap::new()),
            rpm_limit: rpm_limit.max(1),
        }
    }

    /// Fixed one-minute sliding window: at most `rpm_limit` requests per key per rolling minute.
    pub fn check(&self, key: &str) -> Result<(), AppError> {
        let mut windows = self
            .windows
            .lock()
            .map_err(|_| AppError::Internal("rate limiter lock poisoned".to_string()))?;

        let now = Instant::now();
        let cutoff = now - Duration::from_secs(60);
        let entries = windows.entry(key.to_string()).or_default();
        entries.retain(|t| *t > cutoff);

        if entries.len() >= self.rpm_limit as usize {
            return Err(AppError::RateLimited { retry_after_secs: 1 });
        }

        entries.push(now);
        Ok(())
    }
}
