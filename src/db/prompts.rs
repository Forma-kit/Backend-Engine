// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Database query operations for agent system prompt customizations.

use sqlx::SqlitePool;
use crate::{
    db::models::AgentPromptCustomization,
    error::EngineError,
};

/// Retrieves a specific agent role system prompt customization for a project.
pub async fn get_agent_prompt_customization(
    pool: &SqlitePool,
    project_id: &str,
    agent_role: &str,
) -> Result<Option<AgentPromptCustomization>, EngineError> {
    sqlx::query_as::<_, AgentPromptCustomization>(
        r#"
        SELECT id, project_id, agent_role, custom_prompt, is_active, updated_at, updated_by_user_id
        FROM agent_prompt_customizations
        WHERE project_id = ? AND agent_role = ?
        "#
    )
    .bind(project_id)
    .bind(agent_role)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)
}

/// Lists all prompt customizations for a project.
pub async fn list_agent_prompt_customizations(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<Vec<AgentPromptCustomization>, EngineError> {
    sqlx::query_as::<_, AgentPromptCustomization>(
        r#"
        SELECT id, project_id, agent_role, custom_prompt, is_active, updated_at, updated_by_user_id
        FROM agent_prompt_customizations
        WHERE project_id = ?
        "#
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)
}

/// Upserts an agent prompt customization row.
pub async fn upsert_agent_prompt_customization(
    pool: &SqlitePool,
    customization: &AgentPromptCustomization,
) -> Result<(), EngineError> {
    sqlx::query(
        r#"
        INSERT INTO agent_prompt_customizations (
            id, project_id, agent_role, custom_prompt, is_active, updated_at, updated_by_user_id
        )
        VALUES (?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(project_id, agent_role) DO UPDATE SET
            custom_prompt = excluded.custom_prompt,
            is_active = excluded.is_active,
            updated_at = excluded.updated_at,
            updated_by_user_id = excluded.updated_by_user_id
        "#
    )
    .bind(&customization.id)
    .bind(&customization.project_id)
    .bind(&customization.agent_role)
    .bind(&customization.custom_prompt)
    .bind(customization.is_active)
    .bind(customization.updated_at)
    .bind(&customization.updated_by_user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}

/// Deletes or resets an agent prompt customization row.
pub async fn delete_agent_prompt_customization(
    pool: &SqlitePool,
    project_id: &str,
    agent_role: &str,
) -> Result<bool, EngineError> {
    let res = sqlx::query(
        "DELETE FROM agent_prompt_customizations WHERE project_id = ? AND agent_role = ?"
    )
    .bind(project_id)
    .bind(agent_role)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(res.rows_affected() > 0)
}
