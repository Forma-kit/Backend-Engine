// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Encrypted project workspace management and blob storage.

use secrecy::Secret;
use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{
    db::models::ProjectWorkspace,
    error::EngineError,
    storage::encryption::{generate_dek, wrap_dek},
};

/// Creates a new encrypted project workspace with a unique DEK wrapped by user KEK.
pub async fn create_workspace(
    pool: &SqlitePool,
    user_id: &str,
    name: &str,
    kek: &Secret<[u8; 32]>,
) -> Result<Uuid, EngineError> {
    let project_id = Uuid::new_v4();
    let dek = generate_dek();
    let kek_salt = [0u8; 16];
    let header = wrap_dek(secrecy::ExposeSecret::expose_secret(kek), &dek, kek_salt)?;

    sqlx::query(
        r#"
        INSERT INTO project_workspaces (
            id, user_id, name, dek_encrypted, dek_nonce, created_at
        )
        VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
        "#
    )
    .bind(project_id.to_string())
    .bind(user_id)
    .bind(name)
    .bind(header.encrypted_dek)
    .bind(header.dek_nonce.as_slice())
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(project_id)
}

/// Lists all project workspaces for a user.
pub async fn list_workspaces(
    pool: &SqlitePool,
    user_id: &str,
) -> Result<Vec<ProjectWorkspace>, EngineError> {
    let workspaces: Vec<ProjectWorkspace> = sqlx::query_as(
        r#"
        SELECT id, user_id, name, dek_encrypted, dek_nonce,
               tree_manifest_enc, tree_nonce, last_committed_at, created_at
        FROM project_workspaces
        WHERE user_id = ?
        ORDER BY created_at DESC
        "#
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(workspaces)
}

/// Deletes a project workspace and ensures no active deployments conflict.
pub async fn delete_workspace(
    pool: &SqlitePool,
    user_id: &str,
    project_id: &str,
) -> Result<(), EngineError> {
    let active_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) FROM deployment_requests
        WHERE project_id = ? AND state IN ('Designing', 'Auditing', 'PendingApproval', 'Executing', 'Verifying')
        "#
    )
    .bind(project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    if active_count > 0 {
        return Err(EngineError::Conflict(
            "Cannot delete workspace with active deployment sessions in progress".into(),
        ));
    }

    let res = sqlx::query("DELETE FROM project_workspaces WHERE id = ? AND user_id = ?")
        .bind(project_id)
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    if res.rows_affected() == 0 {
        return Err(EngineError::NotFound(format!("Workspace {project_id} not found")));
    }

    Ok(())
}
