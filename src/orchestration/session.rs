// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! OrchestratorSession lifecycle and state summary management.

use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{db::models::OrchestratorSession, error::EngineError};

/// Opens a new OrchestratorSession for a user and optional deployment request.
pub async fn create_session(
    pool: &SqlitePool,
    user_id: &str,
    deployment_request_id: Option<&str>,
) -> Result<OrchestratorSession, EngineError> {
    let session_id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO orchestrator_sessions (
            id, user_id, deployment_request_id, state_summary, opened_at
        )
        VALUES (?, ?, ?, 'Session initialized', CURRENT_TIMESTAMP)
        "#
    )
    .bind(&session_id)
    .bind(user_id)
    .bind(deployment_request_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    get_session(pool, &session_id).await
}

/// Retrieves an existing OrchestratorSession by ID.
pub async fn get_session(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<OrchestratorSession, EngineError> {
    let session: Option<OrchestratorSession> = sqlx::query_as(
        r#"
        SELECT id, user_id, deployment_request_id, state_summary, opened_at, closed_at
        FROM orchestrator_sessions
        WHERE id = ?
        "#
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    session.ok_or_else(|| EngineError::NotFound(format!("Session {session_id} not found")))
}

/// Updates the working memory / state summary of the active session.
pub async fn update_state_summary(
    pool: &SqlitePool,
    session_id: &str,
    summary: &str,
) -> Result<(), EngineError> {
    sqlx::query("UPDATE orchestrator_sessions SET state_summary = ? WHERE id = ?")
        .bind(summary)
        .bind(session_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(())
}

/// Closes an active OrchestratorSession.
pub async fn close_session(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<(), EngineError> {
    sqlx::query("UPDATE orchestrator_sessions SET closed_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(session_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(())
}
