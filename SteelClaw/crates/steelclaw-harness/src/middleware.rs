use axum::{
    body::Body,
    extract::{FromRequestParts, State},
    http::{header::AUTHORIZATION, request::Parts},
    middleware::Next,
    response::Response,
};
use steelclaw_core::auth::{validate_token, Claims};
use steelclaw_core::error::AppError;

use crate::state::AppState;

#[derive(Clone)]
pub struct JwtSecret(pub String);

pub async fn inject_jwt_secret(
    State(app_state): State<AppState>,
    mut request: axum::http::Request<Body>,
    next: Next,
) -> Response {
    request
        .extensions_mut()
        .insert(JwtSecret(app_state.config.jwt_secret.clone()));
    next.run(request).await
}

pub struct AuthUser(pub Claims);

impl<S: Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let secret = parts
            .extensions
            .get::<JwtSecret>()
            .map(|j| j.0.clone());
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        async move {
            let secret = secret.ok_or_else(|| {
                AppError::Internal("JWT secret missing from request extensions".into())
            })?;

            let auth_header = auth_header
                .ok_or_else(|| AppError::Unauthorized("missing Authorization header".into()))?;

            let token = auth_header
                .strip_prefix("Bearer ")
                .ok_or_else(|| AppError::Unauthorized("expected Bearer token".into()))?;

            let claims = validate_token(token, &secret)?;
            Ok(AuthUser(claims))
        }
    }
}
