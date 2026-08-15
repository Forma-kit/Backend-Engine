// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Project workspace management HTTP endpoints.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use secrecy::Secret;
use crate::{
    api::auth::AuthUser,
    db::models::ProjectWorkspace,
    error::EngineError,
    storage::workspace::{create_workspace, delete_workspace, list_workspaces},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct CreateProjectResponse {
    pub id: String,
    pub name: String,
}

/// Lists all workspaces belonging to the authenticated user.
pub async fn list_projects_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProjectWorkspace>>, EngineError> {
    let list = list_workspaces(state.db.pool(), &auth.user_id).await?;
    Ok(Json(list))
}

/// Creates a new encrypted project workspace.
pub async fn create_project_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<CreateProjectResponse>), EngineError> {
    let dummy_kek = Secret::new([0x33u8; 32]);
    let project_id = create_workspace(state.db.pool(), &auth.user_id, &payload.name, &dummy_kek).await?;

    Ok((
        StatusCode::CREATED,
        Json(CreateProjectResponse {
            id: project_id.to_string(),
            name: payload.name,
        }),
    ))
}

/// Deletes an existing project workspace, checking for active deployment conflicts.
pub async fn delete_project_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(project_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    delete_workspace(state.db.pool(), &auth.user_id, &project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
