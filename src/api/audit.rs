// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Audit Diary query and hash verification HTTP endpoints.

use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use crate::{
    api::auth::AuthUser,
    db::models::AuditDiaryEntry,
    error::EngineError,
    orchestration::diary::{list_entries, verify_chain},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    pub limit: Option<i64>,
    pub before_id: Option<i64>,
    pub verify: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct AuditResponse {
    pub entries: Vec<AuditDiaryEntry>,
    pub chain_verified: Option<bool>,
}

/// Retrieves the paginated immutable audit diary for a deployment, optionally validating SHA-256 chain integrity.
pub async fn get_deployment_audit_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(deployment_id): Path<String>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<AuditResponse>, EngineError> {
    let pool = state.db.pool();

    let session_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM orchestrator_sessions WHERE deployment_request_id = ? ORDER BY opened_at DESC LIMIT 1"
    )
    .bind(&deployment_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let session_id = session_id.ok_or_else(|| EngineError::NotFound(format!("No session found for deployment {deployment_id}")))?;

    let limit = query.limit.unwrap_or(50);
    let entries = list_entries(pool, &session_id, limit, query.before_id).await?;

    let chain_verified = if query.verify.unwrap_or(false) {
        Some(verify_chain(pool, &session_id).await?)
    } else {
        None
    };

    Ok(Json(AuditResponse {
        entries,
        chain_verified,
    }))
}
