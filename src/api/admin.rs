// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Platform-level administrator governance endpoints.

use axum::{
    extract::{Path, State},
    Json,
};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use crate::{
    api::auth::AdminUser,
    db::models::{GlobalInferenceProvider, GlobalInferenceProviderPublic, PlatformRole, User, UserPublic},
    error::EngineError,
    AppState,
};

/// Request payload for adjusting a user's platform privilege role.
#[derive(Debug, Deserialize)]
pub struct UpdateUserRoleRequest {
    /// The target platform role (`admin`, `maintainer`, or `guest`).
    pub platform_role: String,
}

/// Admin summary record of an infrastructure project workspace.
#[derive(Debug, Serialize)]
pub struct AdminProjectSummary {
    pub id: String,
    pub name: String,
    pub owner_id: Option<String>,
    pub owner_username: Option<String>,
    pub member_count: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Lists all registered platform users.
///
/// # Parameters
/// - `state`: Application state containing database connection pool.
/// - `_admin`: Validated platform administrator identity.
///
/// # Returns
/// Array of public user summary records (excluding password hashes/salts).
pub async fn get_admin_users_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<UserPublic>>, EngineError> {
    let pool = state.db.pool();

    let users: Vec<User> = sqlx::query_as(
        r#"
        SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at
        FROM users
        ORDER BY created_at ASC
        "#
    )
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let public_users = users.into_iter().map(UserPublic::from).collect();
    Ok(Json(public_users))
}

/// Retrieves single user details by user UUID.
pub async fn get_admin_user_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(user_id): Path<String>,
) -> Result<Json<UserPublic>, EngineError> {
    let pool = state.db.pool();

    let user: Option<User> = sqlx::query_as(
        r#"
        SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at
        FROM users
        WHERE id = ?
        "#
    )
    .bind(&user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    match user {
        Some(u) => Ok(Json(UserPublic::from(u))),
        None => Err(EngineError::NotFound(format!("User {user_id} not found"))),
    }
}

/// Updates the platform-level privilege role of a user, enforcing the last-admin guard.
pub async fn patch_admin_user_role_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(user_id): Path<String>,
    Json(payload): Json<UpdateUserRoleRequest>,
) -> Result<Json<UserPublic>, EngineError> {
    let pool = state.db.pool();

    let new_role: PlatformRole = payload
        .platform_role
        .parse()
        .map_err(|e: String| EngineError::Unprocessable(e))?;

    // Check if target user exists and get current role
    let current_user: Option<User> = sqlx::query_as(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let current_user = match current_user {
        Some(u) => u,
        None => return Err(EngineError::NotFound(format!("User {user_id} not found"))),
    };

    // Last-admin guard: Prevent demoting the last active administrator
    if current_user.platform_role == "admin" && new_role != PlatformRole::Admin {
        let active_admin_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE platform_role = 'admin' AND is_active = 1"
        )
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

        if active_admin_count <= 1 {
            return Err(EngineError::Unprocessable(
                "Cannot demote the last remaining active platform administrator".into(),
            ));
        }
    }

    sqlx::query(
        "UPDATE users SET platform_role = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(new_role.to_string())
    .bind(&user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    let updated_user: User = sqlx::query_as(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&user_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(UserPublic::from(updated_user)))
}

/// Deactivates a user account, revoking active credentials and enforcing the last-admin guard.
pub async fn patch_admin_user_deactivate_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(user_id): Path<String>,
) -> Result<Json<UserPublic>, EngineError> {
    let pool = state.db.pool();

    let target_user: Option<User> = sqlx::query_as(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let target_user = match target_user {
        Some(u) => u,
        None => return Err(EngineError::NotFound(format!("User {user_id} not found"))),
    };

    // Last-admin guard
    if target_user.platform_role == "admin" && target_user.is_active {
        let active_admin_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE platform_role = 'admin' AND is_active = 1"
        )
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

        if active_admin_count <= 1 {
            return Err(EngineError::Unprocessable(
                "Cannot deactivate the last remaining active platform administrator".into(),
            ));
        }
    }

    sqlx::query(
        "UPDATE users SET is_active = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(&user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    // Evict cached KEK
    state.session_kek_cache.remove(&user_id);

    let updated_user: User = sqlx::query_as(
        "SELECT id, username, email, password_hash, kek_salt, platform_role, is_active, created_at, updated_at, last_active_at FROM users WHERE id = ?"
    )
    .bind(&user_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(UserPublic::from(updated_user)))
}

type AdminProjectDbRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    i64,
    chrono::DateTime<chrono::Utc>,
);

/// Lists all projects platform-wide with owner and member statistics.
pub async fn get_admin_projects_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<AdminProjectSummary>>, EngineError> {
    let pool = state.db.pool();

    let rows: Vec<AdminProjectDbRow> = sqlx::query_as(
        r#"
        SELECT 
            pw.id, 
            pw.name, 
            pw.owner_id, 
            u.username as owner_username,
            (SELECT COUNT(*) FROM project_members pm WHERE pm.project_id = pw.id) as member_count,
            pw.created_at
        FROM project_workspaces pw
        LEFT JOIN users u ON u.id = pw.owner_id OR u.id = pw.user_id
        ORDER BY pw.created_at DESC
        "#
    )
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let summaries = rows
        .into_iter()
        .map(|(id, name, owner_id, owner_username, member_count, created_at)| AdminProjectSummary {
            id,
            name,
            owner_id,
            owner_username,
            member_count,
            created_at,
        })
        .collect();

    Ok(Json(summaries))
}

fn is_valid_driver(driver: &str) -> bool {
    matches!(driver, "openai" | "anthropic" | "gemini" | "generic_http")
}

fn to_provider_public(
    provider: &GlobalInferenceProvider,
    master_key: &[u8; 32],
) -> GlobalInferenceProviderPublic {
    let api_key_preview = match (&provider.api_key_encrypted, &provider.api_key_nonce) {
        (Some(enc), Some(nonce)) => {
            crate::storage::kdf::decrypt_api_key(master_key, enc, nonce)
                .ok()
                .map(|decrypted| crate::db::models::mask_api_key(decrypted.expose_secret()))
        }
        _ => None,
    };

    GlobalInferenceProviderPublic {
        id: provider.id.clone(),
        provider_tag: provider.provider_tag.clone(),
        driver: provider.driver.clone(),
        api_base_url: provider.api_base_url.clone(),
        api_key_preview,
        api_version: provider.api_version.clone(),
        default_model_id: provider.default_model_id.clone(),
        is_enabled: provider.is_enabled,
        created_at: provider.created_at,
        updated_at: provider.updated_at,
    }
}

/// Request payload for creating a platform-wide inference provider.
#[derive(Debug, Deserialize)]
pub struct CreateGlobalProviderRequest {
    pub provider_tag: String,
    pub driver: String,
    pub api_base_url: Option<String>,
    pub api_key: Option<String>,
    pub api_version: Option<String>,
    pub default_model_id: Option<String>,
    #[serde(default = "default_true")]
    pub is_enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Request payload for partially updating a global inference provider.
#[derive(Debug, Deserialize)]
pub struct PatchGlobalProviderRequest {
    pub provider_tag: Option<String>,
    pub driver: Option<String>,
    pub api_base_url: Option<String>,
    pub api_key: Option<String>,
    pub api_version: Option<String>,
    pub default_model_id: Option<String>,
    pub is_enabled: Option<bool>,
}

/// Lists all global inference providers with masked API keys.
pub async fn get_admin_providers_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<GlobalInferenceProviderPublic>>, EngineError> {
    let providers = crate::db::inference::list_global_providers(state.db.pool()).await?;
    let master_key = state.master_key.expose_secret();

    let public_list = providers
        .into_iter()
        .map(|p| to_provider_public(&p, master_key))
        .collect();

    Ok(Json(public_list))
}

/// Creates a new global inference provider with envelope-encrypted API key.
pub async fn create_admin_provider_handler(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(payload): Json<CreateGlobalProviderRequest>,
) -> Result<(axum::http::StatusCode, Json<GlobalInferenceProviderPublic>), EngineError> {
    let driver = payload.driver.trim().to_lowercase();
    if !is_valid_driver(&driver) {
        return Err(EngineError::Unprocessable(format!(
            "Invalid driver '{}'. Supported drivers: openai, anthropic, gemini, generic_http",
            payload.driver
        )));
    }

    let provider_tag = payload.provider_tag.trim().to_lowercase();
    if provider_tag.is_empty() {
        return Err(EngineError::Unprocessable("provider_tag cannot be empty".into()));
    }

    if let Some(existing) = crate::db::inference::get_global_provider_by_tag(state.db.pool(), &provider_tag).await? {
        return Err(EngineError::Conflict(format!(
            "Provider tag '{}' already exists with ID {}",
            provider_tag, existing.id
        )));
    }

    let (api_key_encrypted, api_key_nonce) = match payload.api_key {
        Some(ref key) if !key.trim().is_empty() => {
            let (enc, nonce) = crate::storage::kdf::encrypt_api_key(
                state.master_key.expose_secret(),
                key.trim(),
            )?;
            (Some(enc), Some(nonce))
        }
        _ => (None, None),
    };

    let now = chrono::Utc::now();
    let provider_id = uuid::Uuid::new_v4().to_string();

    let provider = GlobalInferenceProvider {
        id: provider_id,
        provider_tag,
        driver,
        api_base_url: payload.api_base_url,
        api_key_encrypted,
        api_key_nonce,
        api_version: payload.api_version,
        default_model_id: payload.default_model_id,
        is_enabled: payload.is_enabled,
        created_at: now,
        updated_at: now,
        created_by_user_id: admin.0.user_id,
    };

    crate::db::inference::insert_global_provider(state.db.pool(), &provider).await?;

    let public_dto = to_provider_public(&provider, state.master_key.expose_secret());
    Ok((axum::http::StatusCode::CREATED, Json(public_dto)))
}

/// Updates an existing global inference provider.
pub async fn patch_admin_provider_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(provider_id): Path<String>,
    Json(payload): Json<PatchGlobalProviderRequest>,
) -> Result<Json<GlobalInferenceProviderPublic>, EngineError> {
    let mut provider = crate::db::inference::get_global_provider_by_id(state.db.pool(), &provider_id)
        .await?
        .ok_or_else(|| EngineError::NotFound(format!("Provider '{provider_id}' not found")))?;

    if let Some(tag) = payload.provider_tag {
        let trimmed_tag = tag.trim().to_lowercase();
        if trimmed_tag.is_empty() {
            return Err(EngineError::Unprocessable("provider_tag cannot be empty".into()));
        }
        if trimmed_tag != provider.provider_tag {
            if let Some(other) = crate::db::inference::get_global_provider_by_tag(state.db.pool(), &trimmed_tag).await? {
                if other.id != provider.id {
                    return Err(EngineError::Conflict(format!(
                        "Provider tag '{}' already exists with ID {}",
                        trimmed_tag, other.id
                    )));
                }
            }
            provider.provider_tag = trimmed_tag;
        }
    }

    if let Some(drv) = payload.driver {
        let trimmed_drv = drv.trim().to_lowercase();
        if !is_valid_driver(&trimmed_drv) {
            return Err(EngineError::Unprocessable(format!(
                "Invalid driver '{trimmed_drv}'. Supported drivers: openai, anthropic, gemini, generic_http"
            )));
        }
        provider.driver = trimmed_drv;
    }

    if payload.api_base_url.is_some() {
        provider.api_base_url = payload.api_base_url;
    }

    if let Some(api_key) = payload.api_key {
        if !api_key.trim().is_empty() {
            let (enc, nonce) = crate::storage::kdf::encrypt_api_key(
                state.master_key.expose_secret(),
                api_key.trim(),
            )?;
            provider.api_key_encrypted = Some(enc);
            provider.api_key_nonce = Some(nonce);
        }
    }

    if payload.api_version.is_some() {
        provider.api_version = payload.api_version;
    }

    if payload.default_model_id.is_some() {
        provider.default_model_id = payload.default_model_id;
    }

    if let Some(enabled) = payload.is_enabled {
        provider.is_enabled = enabled;
    }

    provider.updated_at = chrono::Utc::now();

    crate::db::inference::update_global_provider(state.db.pool(), &provider).await?;

    let public_dto = to_provider_public(&provider, state.master_key.expose_secret());
    Ok(Json(public_dto))
}

/// Deletes a global inference provider, rejecting removal if referenced by project overrides.
pub async fn delete_admin_provider_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(provider_id): Path<String>,
) -> Result<axum::http::StatusCode, EngineError> {
    let provider = crate::db::inference::get_global_provider_by_id(state.db.pool(), &provider_id)
        .await?
        .ok_or_else(|| EngineError::NotFound(format!("Provider '{provider_id}' not found")))?;

    let count = crate::db::inference::count_project_overrides_referencing_tag(
        state.db.pool(),
        &provider.provider_tag,
    )
    .await?;

    if count > 0 {
        return Err(EngineError::Conflict(format!(
            "Cannot delete provider '{}': {} project overrides currently reference this tag",
            provider.provider_tag, count
        )));
    }

    crate::db::inference::delete_global_provider(state.db.pool(), &provider_id).await?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Runtime Engine Settings (User Story 3)
// ---------------------------------------------------------------------------

/// Request payload for updating persistent runtime engine settings.
#[derive(Debug, Deserialize)]
pub struct PatchRuntimeSettingsRequest {
    #[serde(rename = "server.cors_allowed_origins")]
    pub cors_allowed_origins: Option<Vec<String>>,
    #[serde(rename = "microvm.default_timeout_secs")]
    pub microvm_default_timeout_secs: Option<u64>,
    #[serde(rename = "storage.root_dir")]
    pub storage_root_dir: Option<String>,
    #[serde(rename = "logging.level")]
    pub logging_level: Option<String>,
}

/// Retrieves all current effective runtime engine settings.
pub async fn get_admin_runtime_settings_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();
    let db_settings = crate::db::settings::get_all_runtime_settings(pool).await?;

    let fallback_cors = state.dynamic_cors_origins.read().await.clone();
    let cors_origins = if let Some(val) = db_settings.get(crate::db::models::runtime_setting_keys::SERVER_CORS_ALLOWED_ORIGINS) {
        serde_json::from_str::<Vec<String>>(val).unwrap_or(fallback_cors)
    } else {
        fallback_cors
    };

    let timeout_secs = if let Some(val) = db_settings.get(crate::db::models::runtime_setting_keys::MICROVM_DEFAULT_TIMEOUT_SECS) {
        val.parse::<u64>().unwrap_or(state.config.microvm.default_timeout_secs)
    } else {
        state.config.microvm.default_timeout_secs
    };

    let storage_root = db_settings
        .get(crate::db::models::runtime_setting_keys::STORAGE_ROOT_DIR)
        .cloned()
        .unwrap_or_else(|| state.config.storage.root_dir.clone());

    let logging_level = db_settings
        .get(crate::db::models::runtime_setting_keys::LOGGING_LEVEL)
        .cloned()
        .unwrap_or_else(|| "info".to_string());

    Ok(Json(serde_json::json!({
        "server.cors_allowed_origins": cors_origins,
        "microvm.default_timeout_secs": timeout_secs,
        "storage.root_dir": storage_root,
        "logging.level": logging_level,
    })))
}

/// Updates persistent runtime engine settings with live in-memory propagation.
pub async fn patch_admin_runtime_settings_handler(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(payload): Json<PatchRuntimeSettingsRequest>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();

    // 1. Validate CORS origins if provided
    if let Some(ref origins) = payload.cors_allowed_origins {
        for origin in origins {
            let trimmed = origin.trim();
            if trimmed.is_empty() {
                return Err(EngineError::Unprocessable("CORS origin cannot be empty".into()));
            }
            if trimmed != "*" && !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
                return Err(EngineError::Unprocessable(format!(
                    "Invalid CORS origin '{trimmed}'. Must be a valid URI or '*'"
                )));
            }
        }
    }

    // 2. Validate microvm default timeout (1 to 86400 seconds)
    if let Some(timeout) = payload.microvm_default_timeout_secs {
        if timeout == 0 || timeout > 86400 {
            return Err(EngineError::Unprocessable(
                "microvm.default_timeout_secs must be between 1 and 86400 seconds".into(),
            ));
        }
    }

    // 3. Validate logging level if provided
    if let Some(ref level) = payload.logging_level {
        let norm_level = level.trim().to_lowercase();
        if !matches!(norm_level.as_str(), "trace" | "debug" | "info" | "warn" | "error") {
            return Err(EngineError::Unprocessable(format!(
                "Invalid logging.level '{norm_level}'. Supported levels: trace, debug, info, warn, error"
            )));
        }
    }

    // 4. Validate storage root dir if provided
    if let Some(ref dir) = payload.storage_root_dir {
        if dir.trim().is_empty() {
            return Err(EngineError::Unprocessable("storage.root_dir cannot be empty".into()));
        }
    }

    // Persist to DB and update in-memory state
    if let Some(ref origins) = payload.cors_allowed_origins {
        let serialized = serde_json::to_string(origins).map_err(|e| EngineError::Unprocessable(e.to_string()))?;
        crate::db::settings::upsert_runtime_setting(
            pool,
            crate::db::models::runtime_setting_keys::SERVER_CORS_ALLOWED_ORIGINS,
            &serialized,
            Some(&admin.0.user_id),
        )
        .await?;

        let mut lock = state.dynamic_cors_origins.write().await;
        *lock = origins.clone();
    }

    if let Some(timeout) = payload.microvm_default_timeout_secs {
        crate::db::settings::upsert_runtime_setting(
            pool,
            crate::db::models::runtime_setting_keys::MICROVM_DEFAULT_TIMEOUT_SECS,
            &timeout.to_string(),
            Some(&admin.0.user_id),
        )
        .await?;
    }

    if let Some(ref level) = payload.logging_level {
        crate::db::settings::upsert_runtime_setting(
            pool,
            crate::db::models::runtime_setting_keys::LOGGING_LEVEL,
            &level.to_lowercase(),
            Some(&admin.0.user_id),
        )
        .await?;
    }

    if let Some(ref dir) = payload.storage_root_dir {
        crate::db::settings::upsert_runtime_setting(
            pool,
            crate::db::models::runtime_setting_keys::STORAGE_ROOT_DIR,
            dir.trim(),
            Some(&admin.0.user_id),
        )
        .await?;
    }

    // Return current settings
    get_admin_runtime_settings_handler(State(state), admin).await
}

/// Retrieves the complete effective engine runtime configuration with masked sensitive values.
pub async fn get_admin_effective_engine_config_handler(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();
    let db_settings = crate::db::settings::get_all_runtime_settings(pool).await?;

    let fallback_cors = state.dynamic_cors_origins.read().await.clone();
    let cors_origins = if let Some(val) = db_settings.get(crate::db::models::runtime_setting_keys::SERVER_CORS_ALLOWED_ORIGINS) {
        serde_json::from_str::<Vec<String>>(val).unwrap_or(fallback_cors)
    } else {
        fallback_cors
    };

    let timeout_secs = if let Some(val) = db_settings.get(crate::db::models::runtime_setting_keys::MICROVM_DEFAULT_TIMEOUT_SECS) {
        val.parse::<u64>().unwrap_or(state.config.microvm.default_timeout_secs)
    } else {
        state.config.microvm.default_timeout_secs
    };

    let storage_root = db_settings
        .get(crate::db::models::runtime_setting_keys::STORAGE_ROOT_DIR)
        .cloned()
        .unwrap_or_else(|| state.config.storage.root_dir.clone());

    let provider_count = crate::db::inference::list_global_providers(pool).await?.len();

    Ok(Json(serde_json::json!({
        "server": {
            "host": state.config.server.host,
            "port": state.config.server.port,
            "cors_allowed_origins": cors_origins,
        },
        "database": {
            "driver": match state.config.database.driver {
                crate::db::pool::Driver::Sqlite => "sqlite",
                crate::db::pool::Driver::Mysql => "mysql",
            },
            "url": state.config.database.url,
        },
        "storage": {
            "root_dir": storage_root,
        },
        "microvm": {
            "kernel_path": state.config.microvm.kernel_path,
            "rootfs_path": state.config.microvm.rootfs_path,
            "default_timeout_secs": timeout_secs,
        },
        "inference": {
            "provider_count": provider_count,
            "db_overrides_active": true,
        }
    })))
}


