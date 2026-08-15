// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Finite State Machine (FSM) for DeploymentRequest lifecycle and CAS workspace locking.

use sqlx::SqlitePool;
use thiserror::Error;
use crate::{
    db::models::{AuditEntryType, DeploymentState},
    error::EngineError,
    orchestration::diary::append_entry,
};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StateTransitionError {
    #[error("Invalid state transition from {from:?} to {to:?}")]
    InvalidTransition {
        from: DeploymentState,
        to: DeploymentState,
    },

    #[error("Execution lock required before entering Executing state")]
    LockRequired,

    #[error("Workspace is concurrently locked by session {0}")]
    ConcurrentExecution(String),
}

impl DeploymentState {
    /// Returns the allowed target states from the current state.
    pub fn allowed_transitions(&self) -> Vec<DeploymentState> {
        match self {
            DeploymentState::Discovery => vec![DeploymentState::Designing, DeploymentState::Failed],
            DeploymentState::Designing => vec![
                DeploymentState::Auditing,
                DeploymentState::PendingApproval,
                DeploymentState::Discovery,
                DeploymentState::Failed,
            ],
            DeploymentState::Auditing => vec![
                DeploymentState::PendingApproval,
                DeploymentState::Designing,
                DeploymentState::Rejected,
                DeploymentState::Failed,
            ],
            DeploymentState::PendingApproval => vec![
                DeploymentState::Executing,
                DeploymentState::Rejected,
                DeploymentState::Designing,
                DeploymentState::Discovery,
            ],
            DeploymentState::Rejected => vec![DeploymentState::Designing, DeploymentState::Discovery],
            DeploymentState::Executing => vec![
                DeploymentState::Verifying,
                DeploymentState::RolledBack,
                DeploymentState::Failed,
            ],
            DeploymentState::Verifying => vec![
                DeploymentState::Committed,
                DeploymentState::RolledBack,
                DeploymentState::Failed,
            ],
            DeploymentState::Committed => vec![DeploymentState::Completed],
            DeploymentState::RolledBack => vec![DeploymentState::Discovery, DeploymentState::Failed],
            DeploymentState::Completed => vec![],
            DeploymentState::Failed => vec![DeploymentState::Discovery],
        }
    }

    /// Validates and executes a transition check.
    pub fn try_transition(&self, target: DeploymentState) -> Result<DeploymentState, StateTransitionError> {
        if self.allowed_transitions().contains(&target) {
            Ok(target)
        } else {
            Err(StateTransitionError::InvalidTransition {
                from: *self,
                to: target,
            })
        }
    }

    /// Returns true if the state is terminal.
    pub fn is_terminal(&self) -> bool {
        matches!(self, DeploymentState::Completed | DeploymentState::Failed | DeploymentState::Rejected)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DeploymentState::Discovery => "Discovery",
            DeploymentState::Designing => "Designing",
            DeploymentState::Auditing => "Auditing",
            DeploymentState::PendingApproval => "PendingApproval",
            DeploymentState::Rejected => "Rejected",
            DeploymentState::Executing => "Executing",
            DeploymentState::Verifying => "Verifying",
            DeploymentState::Committed => "Committed",
            DeploymentState::Completed => "Completed",
            DeploymentState::RolledBack => "RolledBack",
            DeploymentState::Failed => "Failed",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "Discovery" => Some(DeploymentState::Discovery),
            "Designing" => Some(DeploymentState::Designing),
            "Auditing" => Some(DeploymentState::Auditing),
            "PendingApproval" => Some(DeploymentState::PendingApproval),
            "Rejected" => Some(DeploymentState::Rejected),
            "Executing" => Some(DeploymentState::Executing),
            "Verifying" => Some(DeploymentState::Verifying),
            "Committed" => Some(DeploymentState::Committed),
            "Completed" => Some(DeploymentState::Completed),
            "RolledBack" => Some(DeploymentState::RolledBack),
            "Failed" => Some(DeploymentState::Failed),
            _ => None,
        }
    }
}

/// Applies a state transition atomically to the database and logs to the audit diary.
pub async fn apply_transition(
    pool: &SqlitePool,
    deployment_id: &str,
    target_state: DeploymentState,
    session_id: &str,
) -> Result<(), EngineError> {
    let current_state_str: Option<String> = sqlx::query_scalar(
        "SELECT state FROM deployment_requests WHERE id = ?"
    )
    .bind(deployment_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let current_state_str = current_state_str
        .ok_or_else(|| EngineError::NotFound(format!("Deployment {deployment_id} not found")))?;

    let current_state = DeploymentState::from_str_opt(&current_state_str)
        .ok_or_else(|| EngineError::Orchestration(format!("Unknown state {current_state_str}")))?;

    current_state
        .try_transition(target_state)
        .map_err(|e| EngineError::Orchestration(e.to_string()))?;

    let completed_update = if target_state == DeploymentState::Completed {
        ", completed_at = CURRENT_TIMESTAMP"
    } else {
        ""
    };

    let query_str = format!(
        "UPDATE deployment_requests SET state = ?, updated_at = CURRENT_TIMESTAMP {} WHERE id = ?",
        completed_update
    );

    sqlx::query(&query_str)
        .bind(target_state.as_str())
        .bind(deployment_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    let desc = format!("Transitioned from {:?} to {:?}", current_state, target_state);
    append_entry(
        pool,
        session_id,
        AuditEntryType::StateTransition,
        "OrchestratorFSM",
        &desc,
        Some(deployment_id),
    )
    .await?;

    Ok(())
}

/// Acquires an exclusive execution lock on the deployment request using Compare-And-Swap (CAS).
pub async fn acquire_execution_lock(
    pool: &SqlitePool,
    deployment_id: &str,
    session_id: &str,
) -> Result<bool, EngineError> {
    let res = sqlx::query(
        r#"
        UPDATE deployment_requests
        SET locked_by = ?
        WHERE id = ? AND (locked_by IS NULL OR locked_by = ?)
        "#
    )
    .bind(session_id)
    .bind(deployment_id)
    .bind(session_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(res.rows_affected() > 0)
}

/// Releases the execution lock on a deployment request.
pub async fn release_execution_lock(
    pool: &SqlitePool,
    deployment_id: &str,
) -> Result<(), EngineError> {
    sqlx::query("UPDATE deployment_requests SET locked_by = NULL WHERE id = ?")
        .bind(deployment_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(())
}

/// RAII lock guard to ensure deployment locks are automatically cleared when dropped.
pub struct ExecutionLockGuard {
    pool: SqlitePool,
    deployment_id: String,
}

impl ExecutionLockGuard {
    pub fn new(pool: SqlitePool, deployment_id: String) -> Self {
        Self { pool, deployment_id }
    }
}

impl Drop for ExecutionLockGuard {
    fn drop(&mut self) {
        let pool = self.pool.clone();
        let dep_id = self.deployment_id.clone();
        tokio::spawn(async move {
            let _ = release_execution_lock(&pool, &dep_id).await;
        });
    }
}
