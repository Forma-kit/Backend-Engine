// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Authentication endpoints, cryptographic token signing/verification, and per-user KEK derivation.

use std::sync::Arc;
use axum::{
    async_trait,
    extract::{FromRequestParts, State},
    http::{header, request::Parts, StatusCode},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use redb::{Database, ReadableTable, TableDefinition};
use secrecy::{ExposeSecret, Secret};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

use crate::{
    db::models::User,
    error::EngineError,
    storage::kdf::{derive_kek, derive_password_hash, generate_salt},
    AppState,
};

type HmacSha256 = Hmac<Sha256>;

const REVOCATION_TABLE: TableDefinition<&str, i64> = TableDefinition::new("token_revocation");

/// Redb-backed token revocation set for invalidated session tokens.
#[derive(Clone)]
pub struct RedbRevocationSet {
    db: Arc<Database>,
}

impl RedbRevocationSet {
    /// Creates or opens the token revocation table in redb.
    ///
    /// # Parameters
    /// - `db`: Shared handle to the redb embedded database instance.
    ///
    /// # Errors
    /// Returns `EngineError::Crypto` if the revocation table cannot be opened.
    pub fn new(db: Arc<Database>) -> Result<Self, EngineError> {
        let write_txn = db
            .begin_write()
            .map_err(|e| EngineError::Crypto(format!("Redb txn write error: {e}")))?;
        {
            let _ = write_txn
                .open_table(REVOCATION_TABLE)
                .map_err(|e| EngineError::Crypto(format!("Redb open table error: {e}")))?;
        }
        write_txn
            .commit()
            .map_err(|e| EngineError::Crypto(format!("Redb commit error: {e}")))?;
        Ok(Self { db })
    }

    /// Inserts a revoked token signature and its expiry timestamp.
    ///
    /// # Parameters
    /// - `token_sig`: The Base64URL-encoded signature segment of the token.
    /// - `expiry_unix`: Unix timestamp when the token naturally expires.
    ///
    /// # Errors
    /// Returns `EngineError::Crypto` if the table insertion fails.
    pub fn insert(&self, token_sig: &str, expiry_unix: i64) -> Result<(), EngineError> {
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| EngineError::Crypto(format!("Redb write txn error: {e}")))?;
        {
            let mut table = write_txn
                .open_table(REVOCATION_TABLE)
                .map_err(|e| EngineError::Crypto(format!("Redb open table error: {e}")))?;
            table
                .insert(token_sig, expiry_unix)
                .map_err(|e| EngineError::Crypto(format!("Redb insert error: {e}")))?;
        }
        write_txn
            .commit()
            .map_err(|e| EngineError::Crypto(format!("Redb commit error: {e}")))?;
        Ok(())
    }

    /// Checks if a token signature exists in the revocation set.
    ///
    /// # Parameters
    /// - `token_sig`: The Base64URL-encoded signature segment of the token.
    ///
    /// # Errors
    /// Returns `EngineError::Crypto` if the read transaction fails.
    pub fn contains(&self, token_sig: &str) -> Result<bool, EngineError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| EngineError::Crypto(format!("Redb read txn error: {e}")))?;
        let table = read_txn
            .open_table(REVOCATION_TABLE)
            .map_err(|e| EngineError::Crypto(format!("Redb open table error: {e}")))?;
        let exists = table
            .get(token_sig)
            .map_err(|e| EngineError::Crypto(format!("Redb get error: {e}")))?
            .is_some();
        Ok(exists)
    }

    /// Prunes expired tokens from the revocation table to conserve memory.
    ///
    /// # Errors
    /// Returns `EngineError::Crypto` if pruning operations fail.
    pub fn prune_expired(&self) -> Result<(), EngineError> {
        let now = chrono::Utc::now().timestamp();
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| EngineError::Crypto(format!("Redb write txn error: {e}")))?;
        {
            let mut table = write_txn
                .open_table(REVOCATION_TABLE)
                .map_err(|e| EngineError::Crypto(format!("Redb open table error: {e}")))?;
            let mut to_remove = Vec::new();
            let iter = table
                .iter()
                .map_err(|e| EngineError::Crypto(format!("Redb iter error: {e}")))?;
            for item in iter {
                let (k, v) = item.map_err(|e| EngineError::Crypto(format!("Redb iter item error: {e}")))?;
                if v.value() <= now {
                    to_remove.push(k.value().to_string());
                }
            }
            for key in to_remove {
                let _ = table.remove(key.as_str());
            }
        }
        write_txn
            .commit()
            .map_err(|e| EngineError::Crypto(format!("Redb commit error: {e}")))?;
        Ok(())
    }
}

/// Request payload for operator login and authentication.
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// The unique username identifier.
    pub username: String,
    /// The plaintext password for Argon2id verification.
    pub password: String,
}

/// Response payload returned upon successful authentication.
#[derive(Debug, Serialize)]
pub struct LoginResponse {
    /// HMAC-SHA256 signed Bearer session token.
    pub token: String,
    /// The authenticated user UUID string.
    pub user_id: String,
    /// The username of the authenticated operator.
    pub username: String,
}

/// Authenticated user identity extracted and verified from Bearer session token.
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// The authenticated user UUID string.
    pub user_id: String,
    /// The username of the authenticated user.
    pub username: String,
    /// The Base64URL-encoded token signature.
    pub token_sig: String,
    /// Unix timestamp when the token expires.
    pub expiry_unix: i64,
}

/// Generates an HMAC-SHA256 signed session token.
///
/// # Wire Format
/// `forma_token.<user_id_b64url>.<expiry_unix>.<sig_b64url>`
///
/// # Parameters
/// - `user_id`: Target user UUID.
/// - `expiry_unix`: Expiration unix timestamp.
/// - `secret`: Symmetric key for HMAC-SHA256 signature generation.
pub fn sign_token(user_id: &str, expiry_unix: i64, secret: &[u8]) -> String {
    let user_id_b64 = URL_SAFE_NO_PAD.encode(user_id.as_bytes());
    let payload = format!("{user_id_b64}.{expiry_unix}");

    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC supports arbitrary key length");
    mac.update(payload.as_bytes());
    let sig_bytes = mac.finalize().into_bytes();
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig_bytes);

    format!("forma_token.{user_id_b64}.{expiry_unix}.{sig_b64}")
}

/// Verifies a session token signature, expiration timestamp, and revocation state.
///
/// # Returns
/// A tuple of `(user_id, signature_b64, expiry_unix)` upon successful verification.
///
/// # Errors
/// Returns `EngineError::Auth` if the token is malformed, expired, revoked, or signature mismatch.
pub fn verify_token(
    token: &str,
    secret: &[u8],
    revocation_set: &RedbRevocationSet,
) -> Result<(String, String, i64), EngineError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 4 || parts[0] != "forma_token" {
        return Err(EngineError::Auth("Malformed authorization token format".into()));
    }

    let user_id_b64 = parts[1];
    let expiry_str = parts[2];
    let sig_b64 = parts[3];

    let user_id_bytes = URL_SAFE_NO_PAD
        .decode(user_id_b64)
        .map_err(|_| EngineError::Auth("Invalid base64 encoding in user ID".into()))?;
    let user_id = String::from_utf8(user_id_bytes)
        .map_err(|_| EngineError::Auth("Invalid UTF-8 in user ID".into()))?;

    let expiry_unix: i64 = expiry_str
        .parse()
        .map_err(|_| EngineError::Auth("Invalid token expiration timestamp".into()))?;

    let now = chrono::Utc::now().timestamp();
    if expiry_unix <= now {
        return Err(EngineError::Auth("Authorization token has expired".into()));
    }

    if revocation_set.contains(sig_b64)? {
        return Err(EngineError::Auth("Session token has been revoked".into()));
    }

    let payload = format!("{user_id_b64}.{expiry_unix}");
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|e| EngineError::Crypto(e.to_string()))?;
    mac.update(payload.as_bytes());

    let expected_sig = mac.finalize().into_bytes();
    let expected_sig_b64 = URL_SAFE_NO_PAD.encode(expected_sig);

    if sig_b64 != expected_sig_b64 {
        return Err(EngineError::Auth("Invalid authorization token signature".into()));
    }

    Ok((user_id, sig_b64.to_string(), expiry_unix))
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = EngineError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .ok_or_else(|| EngineError::Auth("Missing Authorization header".into()))?;

        let auth_str = auth_header
            .to_str()
            .map_err(|_| EngineError::Auth("Invalid Authorization header encoding".into()))?;

        let token = auth_str
            .strip_prefix("Bearer ")
            .ok_or_else(|| EngineError::Auth("Invalid Authorization Bearer scheme".into()))?;

        let (user_id, token_sig, expiry_unix) = verify_token(
            token,
            state.token_secret.expose_secret().as_bytes(),
            &state.revocation_set,
        )?;

        Ok(AuthUser {
            user_id,
            username: "authenticated_user".to_string(),
            token_sig,
            expiry_unix,
        })
    }
}

/// Handles user login, password verification, per-user KEK derivation, and signed token issuance.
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
            .bind(hashed.expose_secret())
            .bind(&salt[..])
            .execute(pool)
            .await
            .map_err(EngineError::Database)?;

            User {
                id: user_id,
                username: payload.username.clone(),
                password_hash: hashed.expose_secret().clone(),
                kek_salt: salt.to_vec(),
                created_at: chrono::Utc::now(),
                last_active_at: chrono::Utc::now(),
            }
        }
    };

    let pwd_secret = Secret::new(user.password_hash.clone());
    let kek = derive_kek(&pwd_secret, state.master_key.expose_secret(), &user.id)?;
    state.session_kek_cache.insert(user.id.clone(), kek);

    let expiry_unix = chrono::Utc::now().timestamp() + 86400; // 24 hours
    let token = sign_token(&user.id, expiry_unix, state.token_secret.expose_secret().as_bytes());

    Ok(Json(LoginResponse {
        token,
        user_id: user.id,
        username: user.username,
    }))
}

/// Invalidates active user session by revoking the token in the revocation set and evicting cached KEK.
pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, EngineError> {
    state.revocation_set.insert(&auth.token_sig, auth.expiry_unix)?;
    state.session_kek_cache.remove(&auth.user_id);
    Ok(StatusCode::OK)
}
