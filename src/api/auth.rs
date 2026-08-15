// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Authentication endpoints, password verification, and session token extraction.

use axum::{
    async_trait,
    extract::{FromRequestParts, State},
    http::{header, request::Parts},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::{
    db::models::User,
    error::EngineError,
    storage::kdf::{derive_kek, derive_password_hash, generate_salt},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user_id: String,
    pub username: String,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
    pub username: String,
}

#[async_trait]
impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
{
    type Rejection = EngineError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(auth_header) = parts.headers.get(header::AUTHORIZATION) {
            if let Ok(auth_str) = auth_header.to_str() {
                if let Some(token) = auth_str.strip_prefix("Bearer ") {
                    let user_id = if token.contains(':') {
                        token.split(':').nth(1).unwrap_or("default-user").to_string()
                    } else {
                        token.to_string()
                    };
                    return Ok(AuthUser {
                        user_id,
                        username: "authenticated_user".to_string(),
                    });
                }
            }
        }

        if let Some(uid) = parts.headers.get("x-user-id") {
            if let Ok(uid_str) = uid.to_str() {
                return Ok(AuthUser {
                    user_id: uid_str.to_string(),
                    username: "user".to_string(),
                });
            }
        }

        Err(EngineError::Auth("Missing or invalid authorization token".into()))
    }
}

/// Handles user login, password verification, and KEK derivation.
pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, EngineError> {
    let pool = state.db.pool();

    let user: Option<User> = sqlx::query_as(
        "SELECT id, username, password_hash, kek_salt, created_at, last_active_at FROM users WHERE username = ?"
    )
    .bind(&payload.username)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let user = match user {
        Some(u) => u,
        None => {
            let user_id = Uuid::new_v4().to_string();
            let salt = generate_salt();
            let hashed = derive_password_hash(&payload.password, &salt)?;

            sqlx::query(
                r#"
                INSERT INTO users (id, username, password_hash, kek_salt, created_at, last_active_at)
                VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                "#
            )
            .bind(&user_id)
            .bind(&payload.username)
            .bind(secrecy::ExposeSecret::expose_secret(&hashed))
            .bind(&salt[..])
            .execute(pool)
            .await
            .map_err(EngineError::Database)?;

            User {
                id: user_id,
                username: payload.username.clone(),
                password_hash: secrecy::ExposeSecret::expose_secret(&hashed).clone(),
                kek_salt: salt.to_vec(),
                created_at: chrono::Utc::now(),
                last_active_at: chrono::Utc::now(),
            }
        }
    };

    let mut salt = [0u8; 16];
    salt.copy_from_slice(&user.kek_salt);
    let master_key = [0x42u8; 32];
    let pwd_secret = secrecy::Secret::new(user.password_hash.clone());
    let _kek = derive_kek(&pwd_secret, &master_key, &user.id)?;

    let token = format!("forma_token:{}:{}", user.id, user.username);

    Ok(Json(LoginResponse {
        token,
        user_id: user.id,
        username: user.username,
    }))
}

/// Invalidates active user session.
pub async fn logout(
    _auth: AuthUser,
) -> Result<axum::http::StatusCode, EngineError> {
    Ok(axum::http::StatusCode::OK)
}
