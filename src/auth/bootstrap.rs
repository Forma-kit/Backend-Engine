// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Cryptographic one-time administrator bootstrap key generator and claim tracker.

use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use crate::error::EngineError;

/// Manages container initialization secrets and administrator elevation.
#[derive(Clone, Default)]
pub struct BootstrapKeyStore;

impl BootstrapKeyStore {
    /// Computes the SHA-256 hex string for a given raw key string.
    pub fn hash_key(raw_key: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(raw_key.trim().as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Checks whether any platform administrator already exists in the database.
    pub async fn admin_exists(pool: &SqlitePool) -> Result<bool, EngineError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE platform_role = 'admin' AND is_active = 1"
        )
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

        Ok(count > 0)
    }

    /// Generates a single-use 32-byte CSPRNG hex bootstrap key if no active admins exist.
    ///
    /// # Parameters
    /// - `pool`: Reference to the SQL database pool.
    ///
    /// # Returns
    /// - `Ok(Some(raw_key))` if generated and persisted to `bootstrap_keys`.
    /// - `Ok(None)` if an admin already exists or a valid unclaimed key exists.
    pub async fn generate_and_store(pool: &SqlitePool) -> Result<Option<String>, EngineError> {
        if Self::admin_exists(pool).await? {
            return Ok(None);
        }

        // Check if there is already an unclaimed bootstrap key in the table
        let unclaimed_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM bootstrap_keys WHERE is_claimed = 0"
        )
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

        if unclaimed_count > 0 {
            // Unclaimed key already generated in previous run
            return Ok(None);
        }

        let mut key_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key_bytes);
        let raw_key = key_bytes.iter().map(|b| format!("{:02x}", b)).collect::<String>();
        let key_hash = Self::hash_key(&raw_key);

        sqlx::query(
            "INSERT INTO bootstrap_keys (key_hash, is_claimed, created_at) VALUES (?, 0, CURRENT_TIMESTAMP)"
        )
        .bind(&key_hash)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

        Ok(Some(raw_key))
    }

    /// Attempts to atomically claim the bootstrap key for a newly registered user.
    ///
    /// # Parameters
    /// - `pool`: Reference to the SQL database pool.
    /// - `raw_key`: Plaintext key provided by user during registration.
    /// - `user_id`: Target user UUID attempting to claim administrator role.
    ///
    /// # Returns
    /// `Ok(true)` if claimed successfully, `Ok(false)` if key was invalid, expired, or already claimed.
    pub async fn try_claim(
        pool: &SqlitePool,
        raw_key: &str,
        user_id: &str,
    ) -> Result<bool, EngineError> {
        let key_hash = Self::hash_key(raw_key);

        let res = sqlx::query(
            r#"
            UPDATE bootstrap_keys
            SET is_claimed = 1, claimed_by_user_id = ?
            WHERE key_hash = ? AND is_claimed = 0
            "#
        )
        .bind(user_id)
        .bind(&key_hash)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

        Ok(res.rows_affected() > 0)
    }
}
