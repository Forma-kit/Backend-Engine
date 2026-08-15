// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Staging artifact workspace lifecycle and ephemeral host isolation.

use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{db::models::StagingArtifactWorkspace, error::EngineError};

/// Creates a new ephemeral host directory and database record for staging deployment artifacts.
pub async fn create_staging(
    pool: &SqlitePool,
    deployment_request_id: &str,
    storage_root: &str,
) -> Result<StagingArtifactWorkspace, EngineError> {
    let staging_id = Uuid::new_v4().to_string();
    let host_path = format!("{}/staging/{}", storage_root, staging_id);

    tokio::fs::create_dir_all(&host_path)
        .await
        .map_err(|e| EngineError::Storage(format!("Failed to create staging directory: {e}")))?;

    sqlx::query(
        r#"
        INSERT INTO staging_artifact_workspaces (
            id, deployment_request_id, host_path, is_mounted_in_vm, mount_mode, created_at
        )
        VALUES (?, ?, ?, 0, 'ReadOnly', CURRENT_TIMESTAMP)
        "#
    )
    .bind(&staging_id)
    .bind(deployment_request_id)
    .bind(&host_path)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    let staging: StagingArtifactWorkspace = sqlx::query_as(
        r#"
        SELECT id, deployment_request_id, host_path, is_mounted_in_vm,
               mount_mode, created_at, finalized_at, discarded_at
        FROM staging_artifact_workspaces
        WHERE id = ?
        "#
    )
    .bind(&staging_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(staging)
}

/// Marks a staging workspace as finalized upon successful verification.
pub async fn finalize_staging(
    pool: &SqlitePool,
    staging_id: &str,
) -> Result<(), EngineError> {
    sqlx::query("UPDATE staging_artifact_workspaces SET finalized_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(staging_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(())
}

/// Discards a staging workspace and securely removes the ephemeral directory.
pub async fn discard_staging(
    pool: &SqlitePool,
    staging_id: &str,
) -> Result<(), EngineError> {
    let staging: Option<StagingArtifactWorkspace> = sqlx::query_as(
        r#"
        SELECT id, deployment_request_id, host_path, is_mounted_in_vm,
               mount_mode, created_at, finalized_at, discarded_at
        FROM staging_artifact_workspaces
        WHERE id = ?
        "#
    )
    .bind(staging_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let staging = staging.ok_or_else(|| EngineError::NotFound(format!("Staging {staging_id} not found")))?;

    // Remove host directory
    let _ = tokio::fs::remove_dir_all(&staging.host_path).await;

    sqlx::query("UPDATE staging_artifact_workspaces SET discarded_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(staging_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(())
}
