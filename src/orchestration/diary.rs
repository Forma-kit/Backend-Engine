// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Immutable Audit Diary with SHA-256 cryptographic hash chaining.

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use crate::{
    db::models::{AuditDiaryEntry, AuditEntryType},
    error::EngineError,
};

/// Computes a SHA-256 digest of serialized entry data.
pub fn compute_entry_hash(entry_bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(entry_bytes);
    hasher.finalize().into()
}

/// Generates deterministic genesis hash for a session from its ID.
pub fn get_genesis_hash(session_id: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(format!("FORMA_GENESIS:{}", session_id).as_bytes());
    hasher.finalize().into()
}

/// Retrieves the latest entry's hash or computes the genesis hash if empty.
pub async fn get_latest_hash(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<[u8; 32], EngineError> {
    let last_entry: Option<AuditDiaryEntry> = sqlx::query_as(
        r#"
        SELECT id, orchestrator_session_id, entry_type, actor, description,
               payload_ref, recorded_at, prev_hash
        FROM audit_diary_entries
        WHERE orchestrator_session_id = ?
        ORDER BY id DESC
        LIMIT 1
        "#
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    if let Some(entry) = last_entry {
        let mut hasher = Sha256::new();
        hasher.update(entry.id.to_be_bytes());
        hasher.update(entry.entry_type.as_bytes());
        hasher.update(entry.actor.as_bytes());
        hasher.update(entry.description.as_bytes());
        if let Some(ref p) = entry.payload_ref {
            hasher.update(p.as_bytes());
        }
        hasher.update(&entry.prev_hash);
        Ok(hasher.finalize().into())
    } else {
        Ok(get_genesis_hash(session_id))
    }
}

/// Appends a new immutable entry to the session's audit diary with hash chaining.
pub async fn append_entry(
    pool: &SqlitePool,
    session_id: &str,
    entry_type: AuditEntryType,
    actor: &str,
    description: &str,
    payload_ref: Option<&str>,
) -> Result<i64, EngineError> {
    let prev_hash = get_latest_hash(pool, session_id).await?;

    let type_str = match entry_type {
        AuditEntryType::StateTransition => "state_transition",
        AuditEntryType::AgentDispatch => "agent_dispatch",
        AuditEntryType::AgentResponse => "agent_response",
        AuditEntryType::UserDecision => "user_decision",
        AuditEntryType::ExecutionEvent => "execution_event",
        AuditEntryType::SecurityEvent => "security_event",
        AuditEntryType::Error => "error",
    };

    let id: i64 = sqlx::query_scalar(
        r#"
        INSERT INTO audit_diary_entries (
            orchestrator_session_id, entry_type, actor, description,
            payload_ref, recorded_at, prev_hash
        )
        VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, ?)
        RETURNING id
        "#
    )
    .bind(session_id)
    .bind(type_str)
    .bind(actor)
    .bind(description)
    .bind(payload_ref)
    .bind(prev_hash.as_slice())
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(id)
}

/// Verifies cryptographic hash continuity across all entries in a session diary.
pub async fn verify_chain(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<bool, EngineError> {
    let entries: Vec<AuditDiaryEntry> = sqlx::query_as(
        r#"
        SELECT id, orchestrator_session_id, entry_type, actor, description,
               payload_ref, recorded_at, prev_hash
        FROM audit_diary_entries
        WHERE orchestrator_session_id = ?
        ORDER BY id ASC
        "#
    )
    .bind(session_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let mut current_expected_prev = get_genesis_hash(session_id);

    for entry in entries {
        if entry.prev_hash != current_expected_prev {
            return Ok(false);
        }

        let mut hasher = Sha256::new();
        hasher.update(entry.id.to_be_bytes());
        hasher.update(entry.entry_type.as_bytes());
        hasher.update(entry.actor.as_bytes());
        hasher.update(entry.description.as_bytes());
        if let Some(ref p) = entry.payload_ref {
            hasher.update(p.as_bytes());
        }
        hasher.update(&entry.prev_hash);
        current_expected_prev = hasher.finalize().into();
    }

    Ok(true)
}

/// Queries paginated audit diary entries for a session.
pub async fn list_entries(
    pool: &SqlitePool,
    session_id: &str,
    limit: i64,
    before_id: Option<i64>,
) -> Result<Vec<AuditDiaryEntry>, EngineError> {
    let entries: Vec<AuditDiaryEntry> = if let Some(bid) = before_id {
        sqlx::query_as(
            r#"
            SELECT id, orchestrator_session_id, entry_type, actor, description,
                   payload_ref, recorded_at, prev_hash
            FROM audit_diary_entries
            WHERE orchestrator_session_id = ? AND id < ?
            ORDER BY id DESC
            LIMIT ?
            "#
        )
        .bind(session_id)
        .bind(bid)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(EngineError::Database)?
    } else {
        sqlx::query_as(
            r#"
            SELECT id, orchestrator_session_id, entry_type, actor, description,
                   payload_ref, recorded_at, prev_hash
            FROM audit_diary_entries
            WHERE orchestrator_session_id = ?
            ORDER BY id DESC
            LIMIT ?
            "#
        )
        .bind(session_id)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(EngineError::Database)?
    };

    Ok(entries)
}
