// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Database query operations for global inference providers and project inference overrides.

use sqlx::SqlitePool;
use crate::{
    db::models::{GlobalInferenceProvider, ProjectInferenceOverride},
    error::EngineError,
};

/// Inserts a new global inference provider into the database.
///
/// # Errors
/// Returns `EngineError::Database` on failure or duplicate constraint violation.
pub async fn insert_global_provider(
    pool: &SqlitePool,
    provider: &GlobalInferenceProvider,
) -> Result<(), EngineError> {
    sqlx::query(
        r#"
        INSERT INTO global_inference_providers (
            id, provider_tag, driver, api_base_url,
            api_key_encrypted, api_key_nonce, api_version,
            default_model_id, is_enabled, created_at, updated_at, created_by_user_id
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#
    )
    .bind(&provider.id)
    .bind(&provider.provider_tag)
    .bind(&provider.driver)
    .bind(&provider.api_base_url)
    .bind(&provider.api_key_encrypted)
    .bind(&provider.api_key_nonce)
    .bind(&provider.api_version)
    .bind(&provider.default_model_id)
    .bind(provider.is_enabled)
    .bind(provider.created_at)
    .bind(provider.updated_at)
    .bind(&provider.created_by_user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}

/// Retrieves all global inference providers ordered by creation date ascending.
pub async fn list_global_providers(
    pool: &SqlitePool,
) -> Result<Vec<GlobalInferenceProvider>, EngineError> {
    sqlx::query_as::<_, GlobalInferenceProvider>(
        r#"
        SELECT id, provider_tag, driver, api_base_url,
               api_key_encrypted, api_key_nonce, api_version,
               default_model_id, is_enabled, created_at, updated_at, created_by_user_id
        FROM global_inference_providers
        ORDER BY created_at ASC
        "#
    )
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)
}

/// Retrieves a global inference provider by its unique UUID.
pub async fn get_global_provider_by_id(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<GlobalInferenceProvider>, EngineError> {
    sqlx::query_as::<_, GlobalInferenceProvider>(
        r#"
        SELECT id, provider_tag, driver, api_base_url,
               api_key_encrypted, api_key_nonce, api_version,
               default_model_id, is_enabled, created_at, updated_at, created_by_user_id
        FROM global_inference_providers
        WHERE id = ?
        "#
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)
}

/// Retrieves a global inference provider by its provider tag (e.g. `openai`, `anthropic`).
pub async fn get_global_provider_by_tag(
    pool: &SqlitePool,
    tag: &str,
) -> Result<Option<GlobalInferenceProvider>, EngineError> {
    sqlx::query_as::<_, GlobalInferenceProvider>(
        r#"
        SELECT id, provider_tag, driver, api_base_url,
               api_key_encrypted, api_key_nonce, api_version,
               default_model_id, is_enabled, created_at, updated_at, created_by_user_id
        FROM global_inference_providers
        WHERE provider_tag = ?
        "#
    )
    .bind(tag)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)
}

/// Updates an existing global inference provider.
pub async fn update_global_provider(
    pool: &SqlitePool,
    provider: &GlobalInferenceProvider,
) -> Result<(), EngineError> {
    sqlx::query(
        r#"
        UPDATE global_inference_providers
        SET provider_tag = ?,
            driver = ?,
            api_base_url = ?,
            api_key_encrypted = ?,
            api_key_nonce = ?,
            api_version = ?,
            default_model_id = ?,
            is_enabled = ?,
            updated_at = ?
        WHERE id = ?
        "#
    )
    .bind(&provider.provider_tag)
    .bind(&provider.driver)
    .bind(&provider.api_base_url)
    .bind(&provider.api_key_encrypted)
    .bind(&provider.api_key_nonce)
    .bind(&provider.api_version)
    .bind(&provider.default_model_id)
    .bind(provider.is_enabled)
    .bind(provider.updated_at)
    .bind(&provider.id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}

/// Counts how many project inference overrides reference a specific provider tag.
pub async fn count_project_overrides_referencing_tag(
    pool: &SqlitePool,
    provider_tag: &str,
) -> Result<i64, EngineError> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM project_inference_overrides WHERE provider_tag = ?"
    )
    .bind(provider_tag)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(row.0)
}

/// Deletes a global inference provider by its unique UUID.
pub async fn delete_global_provider(
    pool: &SqlitePool,
    id: &str,
) -> Result<bool, EngineError> {
    let result = sqlx::query("DELETE FROM global_inference_providers WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(result.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Project Inference Overrides
// ---------------------------------------------------------------------------

/// Lists all inference overrides for a specific project (both project-wide and role-specific).
pub async fn list_project_inference_overrides(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<Vec<ProjectInferenceOverride>, EngineError> {
    sqlx::query_as::<_, ProjectInferenceOverride>(
        r#"
        SELECT id, project_id, agent_role, provider_tag,
               api_base_url, api_key_encrypted, api_key_nonce,
               model_id, temperature, created_at, updated_at, updated_by_user_id
        FROM project_inference_overrides
        WHERE project_id = ?
        ORDER BY agent_role ASC
        "#
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)
}

/// Retrieves the project-wide inference override (`agent_role IS NULL`).
pub async fn get_project_wide_inference_override(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<Option<ProjectInferenceOverride>, EngineError> {
    sqlx::query_as::<_, ProjectInferenceOverride>(
        r#"
        SELECT id, project_id, agent_role, provider_tag,
               api_base_url, api_key_encrypted, api_key_nonce,
               model_id, temperature, created_at, updated_at, updated_by_user_id
        FROM project_inference_overrides
        WHERE project_id = ? AND agent_role IS NULL
        "#
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)
}

/// Retrieves the agent-role-specific inference override.
pub async fn get_agent_inference_override(
    pool: &SqlitePool,
    project_id: &str,
    agent_role: &str,
) -> Result<Option<ProjectInferenceOverride>, EngineError> {
    sqlx::query_as::<_, ProjectInferenceOverride>(
        r#"
        SELECT id, project_id, agent_role, provider_tag,
               api_base_url, api_key_encrypted, api_key_nonce,
               model_id, temperature, created_at, updated_at, updated_by_user_id
        FROM project_inference_overrides
        WHERE project_id = ? AND agent_role = ?
        "#
    )
    .bind(project_id)
    .bind(agent_role)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)
}

/// Upserts a project-level or agent-level inference override.
pub async fn upsert_project_inference_override(
    pool: &SqlitePool,
    override_entry: &ProjectInferenceOverride,
) -> Result<(), EngineError> {
    sqlx::query(
        r#"
        INSERT INTO project_inference_overrides (
            id, project_id, agent_role, provider_tag,
            api_base_url, api_key_encrypted, api_key_nonce,
            model_id, temperature, created_at, updated_at, updated_by_user_id
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(project_id, agent_role) DO UPDATE SET
            provider_tag = excluded.provider_tag,
            api_base_url = excluded.api_base_url,
            api_key_encrypted = COALESCE(excluded.api_key_encrypted, project_inference_overrides.api_key_encrypted),
            api_key_nonce = COALESCE(excluded.api_key_nonce, project_inference_overrides.api_key_nonce),
            model_id = excluded.model_id,
            temperature = excluded.temperature,
            updated_at = excluded.updated_at,
            updated_by_user_id = excluded.updated_by_user_id
        "#
    )
    .bind(&override_entry.id)
    .bind(&override_entry.project_id)
    .bind(&override_entry.agent_role)
    .bind(&override_entry.provider_tag)
    .bind(&override_entry.api_base_url)
    .bind(&override_entry.api_key_encrypted)
    .bind(&override_entry.api_key_nonce)
    .bind(&override_entry.model_id)
    .bind(override_entry.temperature)
    .bind(override_entry.created_at)
    .bind(override_entry.updated_at)
    .bind(&override_entry.updated_by_user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}

/// Deletes the project-wide inference override (`agent_role IS NULL`).
pub async fn delete_project_wide_inference_override(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<bool, EngineError> {
    let res = sqlx::query(
        "DELETE FROM project_inference_overrides WHERE project_id = ? AND agent_role IS NULL"
    )
    .bind(project_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(res.rows_affected() > 0)
}

/// Deletes an agent-role-specific inference override.
pub async fn delete_agent_inference_override(
    pool: &SqlitePool,
    project_id: &str,
    agent_role: &str,
) -> Result<bool, EngineError> {
    let res = sqlx::query(
        "DELETE FROM project_inference_overrides WHERE project_id = ? AND agent_role = ?"
    )
    .bind(project_id)
    .bind(agent_role)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(res.rows_affected() > 0)
}
