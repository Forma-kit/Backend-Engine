// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Project workspace management HTTP endpoints with dynamic envelope key derivation.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};

use crate::{
    api::auth::AuthUser,
    db::models::ProjectWorkspace,
    error::EngineError,
    storage::workspace::{create_workspace, delete_workspace, list_workspaces},
    AppState,
};

/// Request payload for initializing a new encrypted project workspace.
#[derive(Debug, Deserialize)]
pub struct CreateProjectRequest {
    /// The unique name of the project within the user's tenant space.
    pub name: String,
}

/// Response payload returned after creating an encrypted project workspace.
#[derive(Debug, Serialize)]
pub struct CreateProjectResponse {
    /// The unique UUID string of the created project workspace.
    pub id: String,
    /// The name of the created project workspace.
    pub name: String,
}

/// Lists all workspaces belonging to the authenticated user.
///
/// # Parameters
/// - `state`: Application state containing database connection pool.
/// - `auth`: Extracted authenticated user identity.
///
/// # Returns
/// JSON list of `ProjectWorkspace` records.
pub async fn list_projects_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProjectWorkspace>>, EngineError> {
    let list = list_workspaces(state.db.pool(), &auth.user_id).await?;
    Ok(Json(list))
}

/// Creates a new encrypted project workspace using the user's active session KEK.
///
/// # Parameters
/// - `state`: Application state containing database pool and session KEK cache.
/// - `auth`: Extracted authenticated user identity.
/// - `payload`: JSON body containing project name.
///
/// # Returns
/// HTTP 201 Created with project workspace UUID and name.
pub async fn create_project_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<CreateProjectResponse>), EngineError> {
    let kek_entry = state
        .session_kek_cache
        .get(&auth.user_id)
        .ok_or_else(|| EngineError::Auth("Active session KEK not found in cache. Please re-authenticate.".into()))?;
    
    let project_id = create_workspace(state.db.pool(), &auth.user_id, &payload.name, kek_entry.value()).await?;

    Ok((
        StatusCode::CREATED,
        Json(CreateProjectResponse {
            id: project_id.to_string(),
            name: payload.name,
        }),
    ))
}

/// Deletes an existing project workspace, checking for active deployment conflicts.
///
/// # Parameters
/// - `state`: Application state.
/// - `auth`: Authenticated user context.
/// - `project_id`: UUID string of the project workspace to delete.
///
/// # Returns
/// HTTP 204 No Content upon deletion.
pub async fn delete_project_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(project_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    delete_workspace(state.db.pool(), &auth.user_id, &project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
