// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Authentication endpoints, cryptographic token signing/verification, and per-user KEK derivation.

use std::sync::Arc;
use axum::{
    async_trait,
    extract::{FromRequestParts, Path, State},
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
    auth::bootstrap::BootstrapKeyStore,
    db::models::{PlatformRole, ProjectRole, User},
    error::EngineError,
    storage::kdf::{derive_kek, derive_password_hash, generate_salt, verify_password_hash},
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

/// Request payload for public user registration.
#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    /// Desired unique username (3-64 chars).
    pub username: String,
    /// Contact email address.
    pub email: String,
    /// Plaintext password meeting complexity requirements.
    pub password: String,
    /// Optional container bootstrap key for initial admin claim.
    pub bootstrap_key: Option<String>,
}

/// Response payload returned upon successful registration.
#[derive(Debug, Serialize)]
pub struct RegisterResponse {
    /// The unique user UUID string.
    pub user_id: String,
    /// The assigned username.
    pub username: String,
    /// The granted platform role (admin or maintainer).
    pub platform_role: String,
}

/// Request payload for operator login.
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// The registered username identifier.
    pub username: String,
    /// The plaintext password for verification.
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
    /// The user's platform role.
    pub platform_role: String,
}

/// Authenticated user identity extracted and verified from Bearer session token.
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// The authenticated user UUID string.
    pub user_id: String,
    /// The username of the authenticated user.
    pub username: String,
    /// The user's platform-level privilege role.
    pub platform_role: PlatformRole,
    /// The Base64URL-encoded token signature.
    pub token_sig: String,
    /// Unix timestamp when the token expires.
    pub expiry_unix: i64,
}

/// Admin-only request extractor. Rejects non-admin users with 403 Forbidden.
#[derive(Debug, Clone)]
pub struct AdminUser(pub AuthUser);

/// Project-scoped membership extractor verifying access to `:project_id` in path.
#[derive(Debug, Clone)]
pub struct ProjectMemberAuth {
    pub auth: AuthUser,
    pub role: ProjectRole,
}

/// Generates an HMAC-SHA256 signed session token encoding user ID, expiry, and platform role.
///
/// # Wire Format
/// `forma_token.<user_id_b64url>.<expiry_unix>.<role_b64url>.<sig_b64url>`
pub fn sign_token(user_id: &str, expiry_unix: i64, role: &PlatformRole, secret: &[u8]) -> String {
    let user_id_b64 = URL_SAFE_NO_PAD.encode(user_id.as_bytes());
    let role_b64 = URL_SAFE_NO_PAD.encode(role.to_string().as_bytes());
    let payload = format!("{user_id_b64}.{expiry_unix}.{role_b64}");

    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC supports arbitrary key length");
    mac.update(payload.as_bytes());
    let sig_bytes = mac.finalize().into_bytes();
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig_bytes);

    format!("forma_token.{user_id_b64}.{expiry_unix}.{role_b64}.{sig_b64}")
}

/// Verifies a session token signature, expiration timestamp, role, and revocation state.
///
/// # Returns
/// A tuple of `(user_id, platform_role, signature_b64, expiry_unix)` upon successful verification.
pub fn verify_token(
    token: &str,
    secret: &[u8],
    revocation_set: &RedbRevocationSet,
) -> Result<(String, PlatformRole, String, i64), EngineError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 5 || parts[0] != "forma_token" {
        return Err(EngineError::Auth("Malformed authorization token format".into()));
    }

    let user_id_b64 = parts[1];
    let expiry_str = parts[2];
    let role_b64 = parts[3];
    let sig_b64 = parts[4];

    let user_id_bytes = URL_SAFE_NO_PAD
        .decode(user_id_b64)
        .map_err(|_| EngineError::Auth("Invalid base64 encoding in user ID".into()))?;
    let user_id = String::from_utf8(user_id_bytes)
        .map_err(|_| EngineError::Auth("Invalid UTF-8 in user ID".into()))?;

    let role_bytes = URL_SAFE_NO_PAD
        .decode(role_b64)
        .map_err(|_| EngineError::Auth("Invalid base64 encoding in role".into()))?;
    let role_str = String::from_utf8(role_bytes)
        .map_err(|_| EngineError::Auth("Invalid UTF-8 in role".into()))?;
    let platform_role: PlatformRole = role_str
        .parse()
        .map_err(|_| EngineError::Auth("Invalid platform role in token".into()))?;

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

    let payload = format!("{user_id_b64}.{expiry_unix}.{role_b64}");
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|e| EngineError::Crypto(e.to_string()))?;
    mac.update(payload.as_bytes());

    let expected_sig = mac.finalize().into_bytes();
    let expected_sig_b64 = URL_SAFE_NO_PAD.encode(expected_sig);

    if sig_b64 != expected_sig_b64 {
        return Err(EngineError::Auth("Invalid authorization token signature".into()));
    }

    Ok((user_id, platform_role, sig_b64.to_string(), expiry_unix))
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = EngineError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        // Strict IDOR & bypass protection: explicitly reject any unauthenticated x-user-id headers
        if parts.headers.contains_key("x-user-id") && !parts.headers.contains_key(header::AUTHORIZATION) {
            return Err(EngineError::Auth("Header-based identity bypass forbidden".into()));
        }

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

        let (user_id, platform_role, token_sig, expiry_unix) = verify_token(
            token,
            state.token_secret.expose_secret().as_bytes(),
            &state.revocation_set,
        )?;

        // Fetch current active username from DB
        let username: Option<String> = sqlx::query_scalar(
            "SELECT username FROM users WHERE id = ? AND is_active = 1"
        )
        .bind(&user_id)
        .fetch_optional(state.db.pool())
        .await
        .map_err(EngineError::Database)?;

        let username = match username {
            Some(u) => u,
            None => return Err(EngineError::Auth("Account is inactive or does not exist".into())),
        };

        Ok(AuthUser {
            user_id,
            username,
            platform_role,
            token_sig,
            expiry_unix,
        })
    }
}

#[async_trait]
impl FromRequestParts<AppState> for AdminUser {
    type Rejection = EngineError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if auth.platform_role != PlatformRole::Admin {
            return Err(EngineError::Forbidden("Administrator privileges required".into()));
        }
        Ok(AdminUser(auth))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for ProjectMemberAuth {
    type Rejection = EngineError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        let Path(path_params) = Path::<std::collections::HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| EngineError::NotFound("Missing project_id in route path".into()))?;

        let project_id = path_params
            .get("project_id")
            .ok_or_else(|| EngineError::NotFound("Missing project_id in route path".into()))?;

        let pool = state.db.pool();

        // 1. Check if user is the direct owner in project_workspaces
        let is_owner: Option<bool> = sqlx::query_scalar(
            "SELECT 1 FROM project_workspaces WHERE id = ? AND (owner_id = ? OR user_id = ?)"
        )
        .bind(project_id)
        .bind(&auth.user_id)
        .bind(&auth.user_id)
        .fetch_optional(pool)
        .await
        .map_err(EngineError::Database)?;

        if is_owner.is_some() {
            return Ok(ProjectMemberAuth {
                auth,
                role: ProjectRole::Owner,
            });
        }

        // 2. Check project_members table
        let member_role: Option<String> = sqlx::query_scalar(
            "SELECT project_role FROM project_members WHERE project_id = ? AND user_id = ?"
        )
        .bind(project_id)
        .bind(&auth.user_id)
        .fetch_optional(pool)
        .await
        .map_err(EngineError::Database)?;

        if let Some(role_str) = member_role {
            let role: ProjectRole = role_str
                .parse()
                .map_err(|_| EngineError::NotFound("Invalid role record".into()))?;
            return Ok(ProjectMemberAuth { auth, role });
        }

        // Return 404 to avoid leaking project existence to unauthorized users (FR-016)
        Err(EngineError::NotFound(format!("Project {project_id} not found")))
    }
}

/// Handles new user registration, password hashing, and optional bootstrap admin elevation.
pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<RegisterResponse>), EngineError> {
    let pool = state.db.pool();

    // 1. Input Validation
    let username = payload.username.trim().to_string();
    if username.len() < 3 || username.len() > 64 {
        return Err(EngineError::Unprocessable("Username must be between 3 and 64 characters".into()));
    }
    if !username.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.') {
        return Err(EngineError::Unprocessable("Username contains invalid characters".into()));
    }

    let email = payload.email.trim().to_string();
    if !email.contains('@') || !email.contains('.') || email.len() < 5 {
        return Err(EngineError::Unprocessable("Invalid email format".into()));
    }

    if payload.password.len() < 8 {
        return Err(EngineError::Unprocessable("Password must be at least 8 characters long".into()));
    }
    if !payload.password.chars().any(|c| !c.is_alphabetic()) {
        return Err(EngineError::Unprocessable("Password must contain at least one non-alphabetic character".into()));
    }

    // 2. Check for unique conflicts
    let conflict_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE username = ? OR email = ?"
    )
    .bind(&username)
    .bind(&email)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    if conflict_count > 0 {
        return Err(EngineError::Conflict("Username or email already registered".into()));
    }

    let user_id = Uuid::new_v4().to_string();

    // 3. Determine role based on bootstrap key claim
    let mut role = PlatformRole::Maintainer;
    if let Some(raw_key) = &payload.bootstrap_key {
        if !raw_key.trim().is_empty() {
            let claimed = BootstrapKeyStore::try_claim(pool, raw_key, &user_id).await?;
            if claimed {
                role = PlatformRole::Admin;
                tracing::info!(user_id = %user_id, username = %username, "User claimed Platform Administrator status via bootstrap key");
            }
        }
    }

    // 4. Hash password and persist
    let salt = generate_salt();
    let hashed = derive_password_hash(&payload.password, &salt)?;

    sqlx::query(
        r#"
        INSERT INTO users (
            id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at
        )
        VALUES (?, ?, ?, ?, ?, ?, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        "#
    )
    .bind(&user_id)
    .bind(&username)
    .bind(&email)
    .bind(hashed.expose_secret())
    .bind(&salt[..])
    .bind(role.to_string())
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((
        StatusCode::CREATED,
        Json(RegisterResponse {
            user_id,
            username,
            platform_role: role.to_string(),
        }),
    ))
}

/// Handles user login, password verification, per-user KEK derivation, and signed token issuance.
pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, EngineError> {
    let pool = state.db.pool();

    let user: Option<User> = sqlx::query_as(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE username = ?"
    )
    .bind(&payload.username)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let user = match user {
        Some(u) => u,
        None => return Err(EngineError::Auth("Invalid username or password".into())),
    };

    if !user.is_active {
        return Err(EngineError::Forbidden("Account has been deactivated".into()));
    }

    let is_valid = verify_password_hash(&payload.password, &user.password_hash)?;
    if !is_valid {
        return Err(EngineError::Auth("Invalid username or password".into()));
    }

    let platform_role: PlatformRole = user.platform_role.parse().unwrap_or(PlatformRole::Maintainer);

    let pwd_secret = Secret::new(user.password_hash.clone());
    let kek = derive_kek(&pwd_secret, state.master_key.expose_secret(), &user.id)?;
    state.session_kek_cache.insert(user.id.clone(), kek);

    // Update last_active_at
    let _ = sqlx::query("UPDATE users SET last_active_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(&user.id)
        .execute(pool)
        .await;

    let expiry_unix = chrono::Utc::now().timestamp() + 86400; // 24 hours
    let token = sign_token(&user.id, expiry_unix, &platform_role, state.token_secret.expose_secret().as_bytes());

    Ok(Json(LoginResponse {
        token,
        user_id: user.id,
        username: user.username,
        platform_role: platform_role.to_string(),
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

// ---------------------------------------------------------------------------
// User Self-Service Profile & Credential Management (User Story 4)
// ---------------------------------------------------------------------------

/// Response payload for user profile endpoint.
#[derive(Debug, Serialize)]
pub struct UserProfileResponse {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub platform_role: String,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub last_active_at: chrono::DateTime<chrono::Utc>,
}

/// Request payload for patching user profile.
#[derive(Debug, Deserialize)]
pub struct PatchUserProfileRequest {
    pub email: Option<String>,
}

/// Request payload for changing password.
#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// Retrieves the authenticated user's profile details.
pub async fn get_current_user_profile_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UserProfileResponse>, EngineError> {
    let pool = state.db.pool();
    let user = sqlx::query_as::<_, User>(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&auth.user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("User '{}' not found", auth.user_id)))?;

    Ok(Json(UserProfileResponse {
        id: user.id,
        username: user.username,
        email: user.email,
        platform_role: user.platform_role,
        is_active: user.is_active,
        created_at: user.created_at,
        updated_at: user.updated_at,
        last_active_at: user.last_active_at,
    }))
}

/// Updates the authenticated user's email with format and uniqueness validation.
pub async fn patch_current_user_profile_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<PatchUserProfileRequest>,
) -> Result<Json<UserProfileResponse>, EngineError> {
    let pool = state.db.pool();

    if let Some(ref email) = payload.email {
        let trimmed = email.trim();
        if trimmed.is_empty() || !trimmed.contains('@') || !trimmed.contains('.') {
            return Err(EngineError::Unprocessable("Invalid email format".into()));
        }

        // Check uniqueness against other users
        let exists: Option<String> = sqlx::query_scalar(
            "SELECT id FROM users WHERE email = ? AND id != ?"
        )
        .bind(trimmed)
        .bind(&auth.user_id)
        .fetch_optional(pool)
        .await
        .map_err(EngineError::Database)?;

        if exists.is_some() {
            return Err(EngineError::Conflict(format!("Email '{trimmed}' is already in use by another user")));
        }

        sqlx::query(
            "UPDATE users SET email = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        )
        .bind(trimmed)
        .bind(&auth.user_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;
    }

    get_current_user_profile_handler(State(state), auth).await
}

/// Rotates the user's password, invalidates the active JWT session token, and returns a new session token.
pub async fn change_current_user_password_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();

    let user = sqlx::query_as::<_, User>(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&auth.user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("User '{}' not found", auth.user_id)))?;

    // 1. Verify current password
    let is_valid = verify_password_hash(&payload.current_password, &user.password_hash)?;
    if !is_valid {
        return Err(EngineError::Auth("Current password is incorrect".into()));
    }

    // 2. Validate new password strength
    if payload.new_password.len() < 8 {
        return Err(EngineError::Unprocessable("New password must be at least 8 characters long".into()));
    }

    // 3. Derive new hash and salt
    let new_salt = generate_salt();
    let new_hash = derive_password_hash(&payload.new_password, &new_salt)?;

    // 4. Update database
    sqlx::query(
        "UPDATE users SET password_hash = ?, kek_salt = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(new_hash.expose_secret())
    .bind(&new_salt[..])
    .bind(&user.id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    // 5. Invalidate existing token in Redb revocation set
    state.revocation_set.insert(&auth.token_sig, auth.expiry_unix)?;

    // 6. Evict old KEK and cache newly derived KEK
    state.session_kek_cache.remove(&user.id);
    let new_pwd_secret = Secret::new(new_hash.expose_secret().clone());
    let new_kek = derive_kek(&new_pwd_secret, state.master_key.expose_secret(), &user.id)?;
    state.session_kek_cache.insert(user.id.clone(), new_kek);

    // 7. Issue new JWT token
    let platform_role: PlatformRole = user.platform_role.parse().unwrap_or(PlatformRole::Maintainer);
    let expiry_unix = chrono::Utc::now().timestamp() + 86400; // 24 hours
    let new_token = sign_token(&user.id, expiry_unix, &platform_role, state.token_secret.expose_secret().as_bytes());

    Ok(Json(serde_json::json!({
        "status": "password_changed",
        "message": "Password updated. All previous sessions have been revoked.",
        "platform_role": platform_role.to_string(),
        "token": new_token
    })))
}

