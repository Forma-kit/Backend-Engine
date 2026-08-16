// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Encrypted secret vault HTTP endpoints with dynamic per-user KEK resolution.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use secrecy::{ExposeSecret, Secret};
use serde::{Deserialize, Serialize};

use crate::{
    api::auth::AuthUser,
    db::models::{SecretType, SecretVaultEntry},
    error::EngineError,
    storage::vault::{delete_secret, list_secrets, store_secret},
    AppState,
};

/// Request body for securely depositing a secret into the vault.
#[derive(Debug, Deserialize)]
pub struct StoreSecretRequest {
    /// Human-readable identifier/alias for the credential.
    pub label: String,
    /// Secret type category (`api_key`, `ssh_private_key`, `ssh_certificate`).
    pub secret_type: String,
    /// Provider classification tag (e.g., `aws`, `digitalocean`, `github`).
    pub provider_tag: String,
    /// Plaintext credential payload to be encrypted at rest.
    pub payload: String,
}

/// Response body returned after persisting an encrypted vault secret.
#[derive(Debug, Serialize)]
pub struct StoreSecretResponse {
    /// The unique UUID string of the newly created vault entry.
    pub id: String,
    /// The human-readable label of the secret.
    pub label: String,
}

/// Lists all vault secrets metadata for the authenticated user without exposing plaintext payloads.
///
/// # Parameters
/// - `state`: Shared application state containing database pool.
/// - `auth`: Extracted verified user identity.
///
/// # Returns
/// JSON array of `SecretVaultEntry` metadata records.
///
/// # Example
/// ```bash
/// curl -H "Authorization: Bearer forma_token..." http://localhost:8080/api/v1/vault
/// ```
pub async fn list_vault_secrets_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SecretVaultEntry>>, EngineError> {
    let list = list_secrets(state.db.pool(), &auth.user_id).await?;
    Ok(Json(list))
}

/// Encrypts and securely stores a new credential in the vault using the user's active KEK.
///
/// # Parameters
/// - `state`: Shared application state containing DB pool and session KEK cache.
/// - `auth`: Extracted authenticated user.
/// - `payload`: JSON body containing secret label, type, tag, and plaintext payload.
///
/// # Returns
/// HTTP 201 Created with the generated secret entry UUID.
pub async fn store_vault_secret_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<StoreSecretRequest>,
) -> Result<(StatusCode, Json<StoreSecretResponse>), EngineError> {
    let stype = match payload.secret_type.as_str() {
        "ssh_private_key" => SecretType::SshPrivateKey,
        "ssh_certificate" => SecretType::SshCertificate,
        _ => SecretType::ApiKey,
    };

    let kek_entry = state
        .session_kek_cache
        .get(&auth.user_id)
        .ok_or_else(|| EngineError::Auth("Active session KEK not found in cache. Please re-authenticate.".into()))?;
    let vault_dek = kek_entry.value().expose_secret();

    let secret_bytes = Secret::new(payload.payload.into_bytes());

    let entry_id = store_secret(
        state.db.pool(),
        &auth.user_id,
        &payload.label,
        stype,
        &payload.provider_tag,
        &secret_bytes,
        vault_dek,
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(StoreSecretResponse {
            id: entry_id.to_string(),
            label: payload.label,
        }),
    ))
}

/// Deletes a secret from the user's vault.
///
/// # Parameters
/// - `state`: Shared application state.
/// - `auth`: Authenticated user context.
/// - `entry_id`: UUID string of the secret to delete.
///
/// # Returns
/// HTTP 204 No Content upon deletion.
pub async fn delete_vault_secret_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(entry_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    delete_secret(state.db.pool(), &auth.user_id, &entry_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
