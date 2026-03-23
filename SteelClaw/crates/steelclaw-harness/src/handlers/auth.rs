use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use steelclaw_core::auth::{
    create_access_token, create_refresh_token, hash_password, verify_password,
};
use steelclaw_core::config::Config;
use steelclaw_core::db::queries;
use steelclaw_core::db::DbPool;
use steelclaw_core::error::AppError;
use uuid::Uuid;

use crate::middleware::AuthUser;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    pub device_info: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

fn sha256_hex(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}

fn validate_email(email: &str) -> Result<(), AppError> {
    if email.is_empty() || !email.contains('@') {
        return Err(AppError::Validation("invalid email".into()));
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), AppError> {
    if password.len() < 8 {
        return Err(AppError::Validation(
            "password must be at least 8 characters".into(),
        ));
    }
    Ok(())
}

async fn issue_token_pair(
    pool: &DbPool,
    config: &Config,
    user_id: Uuid,
    email: &str,
    role: &str,
    device_info: Option<&str>,
) -> Result<Value, AppError> {
    let access_token = create_access_token(
        user_id,
        email,
        role,
        &config.jwt_secret,
        config.jwt_access_expiry_secs,
    )?;
    let refresh_token = create_refresh_token();
    let token_hash = sha256_hex(refresh_token.as_bytes());
    let expires_at = Utc::now() + Duration::days(config.jwt_refresh_expiry_days as i64);
    queries::store_refresh_token(pool, user_id, &token_hash, device_info, expires_at).await?;

    Ok(json!({
        "access_token": access_token,
        "refresh_token": refresh_token,
        "expires_in": config.jwt_access_expiry_secs,
    }))
}

pub async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterRequest>,
) -> Result<Json<Value>, AppError> {
    validate_email(&body.email)?;
    validate_password(&body.password)?;

    if queries::get_user_by_email(&state.db, &body.email)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict("email already registered".into()));
    }

    let password_hash = hash_password(&body.password)?;
    let user = queries::create_user(
        &state.db,
        &body.email,
        &body.display_name,
        &password_hash,
    )
    .await?;
    queries::insert_default_user_quota(&state.db, user.id).await?;

    let tokens = issue_token_pair(
        &state.db,
        &state.config,
        user.id,
        &user.email,
        &user.role,
        None,
    )
    .await?;

    Ok(Json(json!({
        "user": user,
        "tokens": tokens,
    })))
}

pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Result<Json<Value>, AppError> {
    validate_email(&body.email)?;

    let found = queries::get_user_by_email(&state.db, &body.email)
        .await?
        .ok_or_else(|| AppError::Unauthorized("invalid email or password".into()))?;

    let ok = verify_password(&body.password, &found.password_hash)?;
    if !ok {
        return Err(AppError::Unauthorized("invalid email or password".into()));
    }

    let user = found.user;
    let device = body.device_info.as_deref();
    let tokens = issue_token_pair(
        &state.db,
        &state.config,
        user.id,
        &user.email,
        &user.role,
        device,
    )
    .await?;

    Ok(Json(json!({
        "user": user,
        "tokens": tokens,
    })))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(body): Json<RefreshRequest>,
) -> Result<Json<Value>, AppError> {
    if body.refresh_token.is_empty() {
        return Err(AppError::Validation("refresh_token is required".into()));
    }

    let token_hash = sha256_hex(body.refresh_token.as_bytes());
    let user_id = queries::validate_refresh_token(&state.db, &token_hash)
        .await?
        .ok_or_else(|| AppError::Unauthorized("invalid or expired refresh token".into()))?;

    let user = queries::get_user_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("user not found".into()))?;

    let tokens = issue_token_pair(
        &state.db,
        &state.config,
        user.id,
        &user.email,
        &user.role,
        None,
    )
    .await?;

    Ok(Json(json!({
        "user": user,
        "tokens": tokens,
    })))
}

pub async fn me(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
) -> Result<Json<Value>, AppError> {
    let user_id = Uuid::parse_str(&claims.sub).map_err(|_| {
        AppError::Unauthorized("invalid subject in access token".into())
    })?;

    let user = queries::get_user_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    let quota = queries::get_user_quota(&state.db, user_id).await?;

    Ok(Json(json!({
        "user": user,
        "quota": quota,
    })))
}

pub async fn logout(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
) -> Result<StatusCode, AppError> {
    let user_id = Uuid::parse_str(&claims.sub).map_err(|_| {
        AppError::Unauthorized("invalid subject in access token".into())
    })?;

    queries::revoke_user_tokens(&state.db, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
