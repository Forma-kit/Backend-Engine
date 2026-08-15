// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Encrypted secret vault operations.

use secrecy::{ExposeSecret, Secret};
use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{
    db::models::{SecretType, SecretVaultEntry},
    error::EngineError,
    storage::encryption::{decrypt_chunk, encrypt_chunk, EncryptedChunk},
};

/// Stores an encrypted secret in the database vault.
pub async fn store_secret(
    pool: &SqlitePool,
    user_id: &str,
    label: &str,
    secret_type: SecretType,
    provider_tag: &str,
    plaintext_payload: &Secret<Vec<u8>>,
    vault_dek: &[u8; 32],
) -> Result<Uuid, EngineError> {
    let secret_id = Uuid::new_v4();
    let aad = format!("{}:{}", user_id, label).into_bytes();
    let enc_chunk = encrypt_chunk(vault_dek, plaintext_payload.expose_secret(), &aad)?;

    let secret_type_str = match secret_type {
        SecretType::ApiKey => "api_key",
        SecretType::SshPrivateKey => "ssh_private_key",
        SecretType::SshCertificate => "ssh_certificate",
    };

    sqlx::query(
        r#"
        INSERT INTO secret_vault_entries (
            id, user_id, label, secret_type, provider_tag,
            payload_encrypted, payload_nonce, created_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
        "#
    )
    .bind(secret_id.to_string())
    .bind(user_id)
    .bind(label)
    .bind(secret_type_str)
    .bind(provider_tag)
    .bind(enc_chunk.ciphertext)
    .bind(enc_chunk.nonce.as_slice())
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(secret_id)
}

/// Lists all vault secret metadata for a user (payloads remain encrypted).
pub async fn list_secrets(
    pool: &SqlitePool,
    user_id: &str,
) -> Result<Vec<SecretVaultEntry>, EngineError> {
    let entries: Vec<SecretVaultEntry> = sqlx::query_as(
        r#"
        SELECT id, user_id, label, secret_type, provider_tag,
               payload_encrypted, payload_nonce, created_at, last_used_at
        FROM secret_vault_entries
        WHERE user_id = ?
        ORDER BY created_at DESC
        "#
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(entries)
}

/// Retrieves and decrypts a specific secret payload from the vault.
pub async fn retrieve_secret(
    pool: &SqlitePool,
    user_id: &str,
    entry_id: &str,
    vault_dek: &[u8; 32],
) -> Result<Secret<Vec<u8>>, EngineError> {
    let entry: Option<SecretVaultEntry> = sqlx::query_as(
        r#"
        SELECT id, user_id, label, secret_type, provider_tag,
               payload_encrypted, payload_nonce, created_at, last_used_at
        FROM secret_vault_entries
        WHERE id = ? AND user_id = ?
        "#
    )
    .bind(entry_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let entry = entry.ok_or_else(|| EngineError::NotFound(format!("Secret {entry_id} not found")))?;

    let mut nonce = [0u8; 12];
    if entry.payload_nonce.len() != 12 {
        return Err(EngineError::Crypto("Invalid nonce length in vault entry".into()));
    }
    nonce.copy_from_slice(&entry.payload_nonce);

    let aad = format!("{}:{}", user_id, entry.label).into_bytes();
    let chunk = EncryptedChunk {
        ciphertext: entry.payload_encrypted,
        nonce,
        aad,
    };

    let plaintext = decrypt_chunk(vault_dek, &chunk)?;

    // Update last_used_at
    let _ = sqlx::query("UPDATE secret_vault_entries SET last_used_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(entry_id)
        .execute(pool)
        .await;

    Ok(Secret::new(plaintext))
}

/// Deletes a secret entry from the vault.
pub async fn delete_secret(
    pool: &SqlitePool,
    user_id: &str,
    entry_id: &str,
) -> Result<(), EngineError> {
    let res = sqlx::query("DELETE FROM secret_vault_entries WHERE id = ? AND user_id = ?")
        .bind(entry_id)
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    if res.rows_affected() == 0 {
        return Err(EngineError::NotFound(format!("Secret {entry_id} not found")));
    }

    Ok(())
}
