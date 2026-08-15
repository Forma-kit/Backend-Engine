// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Encrypted secret vault HTTP endpoints.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use secrecy::Secret;
use serde::{Deserialize, Serialize};
use crate::{
    api::auth::AuthUser,
    db::models::{SecretType, SecretVaultEntry},
    error::EngineError,
    storage::vault::{delete_secret, list_secrets, store_secret},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct StoreSecretRequest {
    pub label: String,
    pub secret_type: String,
    pub provider_tag: String,
    pub payload: String,
}

#[derive(Debug, Serialize)]
pub struct StoreSecretResponse {
    pub id: String,
    pub label: String,
}

/// Lists all vault secrets metadata for the authenticated user without exposing plaintext payloads.
pub async fn list_vault_secrets_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SecretVaultEntry>>, EngineError> {
    let list = list_secrets(state.db.pool(), &auth.user_id).await?;
    Ok(Json(list))
}

/// Encrypts and securely stores a new credential in the vault.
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

    let vault_dek = [0x55u8; 32];
    let secret_bytes = Secret::new(payload.payload.into_bytes());

    let entry_id = store_secret(
        state.db.pool(),
        &auth.user_id,
        &payload.label,
        stype,
        &payload.provider_tag,
        &secret_bytes,
        &vault_dek,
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

/// Deletes a secret from the vault.
pub async fn delete_vault_secret_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(entry_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    delete_secret(state.db.pool(), &auth.user_id, &entry_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
