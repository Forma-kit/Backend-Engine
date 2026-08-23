// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Database query operations for persistent runtime engine settings.

use std::collections::HashMap;
use sqlx::SqlitePool;
use crate::{
    db::models::RuntimeEngineSetting,
    error::EngineError,
};

/// Retrieves all persisted runtime engine settings as a key-value map.
pub async fn get_all_runtime_settings(
    pool: &SqlitePool,
) -> Result<HashMap<String, String>, EngineError> {
    let rows: Vec<RuntimeEngineSetting> = sqlx::query_as(
        "SELECT setting_key, setting_value, updated_at, updated_by_user_id FROM runtime_engine_settings"
    )
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let map = rows
        .into_iter()
        .map(|r| (r.setting_key, r.setting_value))
        .collect();

    Ok(map)
}

/// Retrieves a single runtime engine setting value by its key.
pub async fn get_runtime_setting(
    pool: &SqlitePool,
    key: &str,
) -> Result<Option<String>, EngineError> {
    let val: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM runtime_engine_settings WHERE setting_key = ?"
    )
    .bind(key)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(val)
}

/// Inserts or updates a persisted runtime engine setting key-value pair.
pub async fn upsert_runtime_setting(
    pool: &SqlitePool,
    key: &str,
    value: &str,
    user_id: Option<&str>,
) -> Result<(), EngineError> {
    sqlx::query(
        r#"
        INSERT INTO runtime_engine_settings (setting_key, setting_value, updated_at, updated_by_user_id)
        VALUES (?, ?, CURRENT_TIMESTAMP, ?)
        ON CONFLICT(setting_key) DO UPDATE SET
            setting_value = excluded.setting_value,
            updated_at = CURRENT_TIMESTAMP,
            updated_by_user_id = excluded.updated_by_user_id
        "#
    )
    .bind(key)
    .bind(value)
    .bind(user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}
