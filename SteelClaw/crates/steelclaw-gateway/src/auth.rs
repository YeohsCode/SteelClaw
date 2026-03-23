use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, HeaderMap},
};
use steelclaw_core::error::AppError;
use uuid::Uuid;

use crate::state::GatewayState;

#[derive(Debug, Clone)]
pub struct GatewayAuth {
    pub user_id: Uuid,
    pub conversation_id: Option<Uuid>,
    pub sandbox_id: Option<Uuid>,
}

fn header_uuid(headers: &HeaderMap, name: &str) -> Result<Option<Uuid>, AppError> {
    let Some(raw) = headers.get(name) else {
        return Ok(None);
    };
    let s = raw
        .to_str()
        .map_err(|_| AppError::Validation(format!("invalid UTF-8 in {name} header")))?;
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    Uuid::parse_str(s)
        .map(Some)
        .map_err(|_| AppError::Validation(format!("invalid UUID in {name} header")))
}

impl FromRequestParts<GatewayState> for GatewayAuth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &GatewayState,
    ) -> Result<Self, Self::Rejection> {
        let headers = &parts.headers;
        let Some(authz) = headers.get(AUTHORIZATION) else {
            return Err(AppError::Unauthorized(
                "missing Authorization header".to_string(),
            ));
        };
        let authz = authz
            .to_str()
            .map_err(|_| AppError::Unauthorized("invalid Authorization header".to_string()))?;
        let expected = format!("Bearer {}", state.config.gateway_internal_token);
        if authz != expected {
            return Err(AppError::Unauthorized(
                "invalid gateway internal token".to_string(),
            ));
        }

        let Some(user_raw) = headers.get("x-user-id") else {
            return Err(AppError::Unauthorized(
                "missing X-User-Id header".to_string(),
            ));
        };
        let user_str = user_raw
            .to_str()
            .map_err(|_| AppError::Validation("invalid X-User-Id header".to_string()))?;
        let user_id = Uuid::parse_str(user_str.trim()).map_err(|_| {
            AppError::Validation("X-User-Id must be a valid UUID".to_string())
        })?;

        let conversation_id = header_uuid(headers, "x-conversation-id")?;
        let sandbox_id = header_uuid(headers, "x-sandbox-id")?;

        Ok(GatewayAuth {
            user_id,
            conversation_id,
            sandbox_id,
        })
    }
}
