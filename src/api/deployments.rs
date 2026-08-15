// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Deployment lifecycle and orchestration HTTP endpoints.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::{
    api::auth::AuthUser,
    db::models::{DeploymentRequest, DeploymentState},
    error::EngineError,
    orchestration::{
        fsm::{acquire_execution_lock, apply_transition},
        session::create_session,
    },
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct CreateDeploymentRequest {
    pub title: String,
    pub user_intent: String,
    pub project_id: Option<String>,
    pub autonomy_tier: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CreateDeploymentResponse {
    pub deployment_id: String,
    pub session_id: String,
    pub state: String,
}

/// Creates a new DeploymentRequest in Discovery state and initializes an OrchestratorSession.
pub async fn create_deployment_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateDeploymentRequest>,
) -> Result<(StatusCode, Json<CreateDeploymentResponse>), EngineError> {
    let pool = state.db.pool();
    let deployment_id = Uuid::new_v4().to_string();

    let session = create_session(pool, &auth.user_id, Some(&deployment_id)).await?;

    let tier = payload.autonomy_tier.unwrap_or(1);

    sqlx::query(
        r#"
        INSERT INTO deployment_requests (
            id, user_id, project_id, title, user_intent_raw, state, autonomy_tier, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, 'Discovery', ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        "#
    )
    .bind(&deployment_id)
    .bind(&auth.user_id)
    .bind(&payload.project_id)
    .bind(&payload.title)
    .bind(&payload.user_intent)
    .bind(tier)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((
        StatusCode::CREATED,
        Json(CreateDeploymentResponse {
            deployment_id,
            session_id: session.id,
            state: "Discovery".to_string(),
        }),
    ))
}

/// Lists all deployment requests created by the authenticated user.
pub async fn list_deployments_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DeploymentRequest>>, EngineError> {
    let list: Vec<DeploymentRequest> = sqlx::query_as(
        r#"
        SELECT id, user_id, project_id, title, user_intent_raw, state,
               autonomy_tier, created_at, updated_at, completed_at, locked_by
        FROM deployment_requests
        WHERE user_id = ?
        ORDER BY created_at DESC
        "#
    )
    .bind(&auth.user_id)
    .fetch_all(state.db.pool())
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(list))
}

/// Retrieves complete status and metadata for a specific deployment request.
pub async fn get_deployment_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(deployment_id): Path<String>,
) -> Result<Json<DeploymentRequest>, EngineError> {
    let dep: Option<DeploymentRequest> = sqlx::query_as(
        r#"
        SELECT id, user_id, project_id, title, user_intent_raw, state,
               autonomy_tier, created_at, updated_at, completed_at, locked_by
        FROM deployment_requests
        WHERE id = ? AND user_id = ?
        "#
    )
    .bind(&deployment_id)
    .bind(&auth.user_id)
    .fetch_optional(state.db.pool())
    .await
    .map_err(EngineError::Database)?;

    let dep = dep.ok_or_else(|| EngineError::NotFound(format!("Deployment {deployment_id} not found")))?;

    Ok(Json(dep))
}

/// User approval gate: acquires execution lock and advances FSM to Executing state.
pub async fn approve_deployment_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(deployment_id): Path<String>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();

    let dep_exists: Option<String> = sqlx::query_scalar(
        "SELECT id FROM deployment_requests WHERE id = ? AND user_id = ?"
    )
    .bind(&deployment_id)
    .bind(&auth.user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    if dep_exists.is_none() {
        return Err(EngineError::NotFound(format!("Deployment {deployment_id} not found")));
    }

    let session_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM orchestrator_sessions WHERE deployment_request_id = ? ORDER BY opened_at DESC LIMIT 1"
    )
    .bind(&deployment_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let session_id = session_id.ok_or_else(|| EngineError::Orchestration("No active orchestrator session found".into()))?;

    let locked = acquire_execution_lock(pool, &deployment_id, &session_id).await?;
    if !locked {
        return Err(EngineError::Conflict("Failed to acquire workspace execution lock".into()));
    }

    apply_transition(pool, &deployment_id, DeploymentState::Executing, &session_id).await?;

    Ok(Json(serde_json::json!({
        "status": "approved",
        "deployment_id": deployment_id,
        "new_state": "Executing"
    })))
}

/// User rejection handler: transitions deployment to Rejected state.
pub async fn reject_deployment_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(deployment_id): Path<String>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();

    let session_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM orchestrator_sessions WHERE deployment_request_id = ? ORDER BY opened_at DESC LIMIT 1"
    )
    .bind(&deployment_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let session_id = session_id.ok_or_else(|| EngineError::Orchestration("No active orchestrator session found".into()))?;

    apply_transition(pool, &deployment_id, DeploymentState::Rejected, &session_id).await?;

    Ok(Json(serde_json::json!({
        "status": "rejected",
        "deployment_id": deployment_id,
        "new_state": "Rejected"
    })))
}

#[derive(sqlx::FromRow)]
struct TokenUsageRow {
    agent_role: String,
    total_in: Option<i64>,
    total_out: Option<i64>,
    total_cost: Option<f64>,
}

/// Returns aggregated token usage statistics across agents for a deployment session.
pub async fn get_token_usage_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(deployment_id): Path<String>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();

    let session_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM orchestrator_sessions WHERE deployment_request_id = ? ORDER BY opened_at DESC LIMIT 1"
    )
    .bind(&deployment_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    let session_id = session_id.ok_or_else(|| EngineError::NotFound(format!("No session found for deployment {deployment_id}")))?;

    let rows: Vec<TokenUsageRow> = sqlx::query_as(
        r#"
        SELECT agent_role,
               SUM(tokens_input) as total_in,
               SUM(tokens_output) as total_out,
               SUM(cost_usd_estimate) as total_cost
        FROM agent_session_contexts
        WHERE orchestrator_session_id = ?
        GROUP BY agent_role
        "#
    )
    .bind(&session_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let usage: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "agent_role": r.agent_role,
                "tokens_input": r.total_in.unwrap_or(0),
                "tokens_output": r.total_out.unwrap_or(0),
                "cost_usd": r.total_cost.unwrap_or(0.0),
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "deployment_id": deployment_id,
        "session_id": session_id,
        "agent_usage": usage
    })))
}
