// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Multi-user project workspace management HTTP endpoints with granular RBAC.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    api::auth::{AuthUser, ProjectMemberAuth},
    db::models::{ProjectDetail, ProjectMemberDetail, ProjectRole, ProjectWithRole},
    error::EngineError,
    storage::encryption::{generate_dek, wrap_dek},
    AppState,
};

/// Request payload for initializing a new encrypted project workspace.
#[derive(Debug, Deserialize)]
pub struct CreateProjectRequest {
    /// The unique name of the project.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Optional private git repository path.
    pub git_repo_path: Option<String>,
}

/// Response payload returned after creating an encrypted project workspace.
#[derive(Debug, Serialize)]
pub struct CreateProjectResponse {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    pub git_repo_path: Option<String>,
    pub storage_mount_path: Option<String>,
    pub vault_path: Option<String>,
}

/// Request payload for updating project workspace metadata.
#[derive(Debug, Deserialize)]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// Request payload for adding or updating a collaborator on a project.
#[derive(Debug, Deserialize)]
pub struct AddProjectMemberRequest {
    pub user_id: String,
    pub project_role: String,
}

/// Request payload for transferring project ownership.
#[derive(Debug, Deserialize)]
pub struct TransferOwnershipRequest {
    pub new_owner_id: String,
}

type ProjectWithRoleDbRow = (
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    chrono::DateTime<chrono::Utc>,
);

type ProjectDetailDbRow = (
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    chrono::DateTime<chrono::Utc>,
    chrono::DateTime<chrono::Utc>,
);

/// Lists all workspaces where the authenticated user is Owner, Maintainer, or Guest.
pub async fn list_projects_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProjectWithRole>>, EngineError> {
    let pool = state.db.pool();

    let rows: Vec<ProjectWithRoleDbRow> = sqlx::query_as(
        r#"
        SELECT 
            pw.id,
            pw.owner_id,
            pw.name,
            pw.description,
            pw.git_repo_path,
            pw.storage_mount_path,
            CASE 
                WHEN pw.owner_id = ? OR pw.user_id = ? THEN 'owner'
                ELSE COALESCE(pm.project_role, 'guest')
            END as my_role,
            pw.created_at
        FROM project_workspaces pw
        LEFT JOIN project_members pm ON pm.project_id = pw.id AND pm.user_id = ?
        WHERE pw.owner_id = ? OR pw.user_id = ? OR pm.user_id = ?
        ORDER BY pw.created_at DESC
        "#
    )
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let projects = rows
        .into_iter()
        .map(|(id, owner_id, name, description, git_repo_path, storage_mount_path, my_role, created_at)| {
            ProjectWithRole {
                id,
                owner_id,
                name,
                description,
                git_repo_path,
                storage_mount_path,
                my_role,
                created_at,
            }
        })
        .collect();

    Ok(Json(projects))
}

/// Retrieves single project details, returning 404 for non-members (IDOR protection).
pub async fn get_project_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectDetail>, EngineError> {
    let pool = state.db.pool();

    let (id, owner_id, name, description, git_repo_path, storage_mount_path, created_at, updated_at): ProjectDetailDbRow = sqlx::query_as(
        r#"
        SELECT id, owner_id, name, description, git_repo_path, storage_mount_path, created_at, updated_at
        FROM project_workspaces
        WHERE id = ?
        "#
    )
    .bind(&project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    let member_rows: Vec<(String, String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        r#"
        SELECT pm.user_id, u.username, pm.project_role, pm.granted_at
        FROM project_members pm
        JOIN users u ON u.id = pm.user_id
        WHERE pm.project_id = ?
        ORDER BY pm.granted_at ASC
        "#
    )
    .bind(&project_id)
    .fetch_all(pool)
    .await
    .map_err(EngineError::Database)?;

    let members = member_rows
        .into_iter()
        .map(|(user_id, username, project_role, granted_at)| ProjectMemberDetail {
            user_id,
            username,
            project_role,
            granted_at,
        })
        .collect();

    Ok(Json(ProjectDetail {
        id,
        owner_id,
        name,
        description,
        git_repo_path,
        storage_mount_path,
        my_role: member_auth.role.to_string(),
        members,
        created_at,
        updated_at,
    }))
}

/// Creates a new encrypted project workspace with dynamically provisioned paths and DEK.
pub async fn create_project_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<CreateProjectResponse>), EngineError> {
    let kek_entry = state
        .session_kek_cache
        .get(&auth.user_id)
        .ok_or_else(|| EngineError::Auth("Active session KEK not found in cache. Please re-authenticate.".into()))?;

    let pool = state.db.pool();
    let project_id = Uuid::new_v4().to_string();

    let storage_root = &state.config.storage.root_dir;
    let git_repo_path = payload
        .git_repo_path
        .unwrap_or_else(|| format!("{storage_root}/repos/{project_id}.git"));
    let storage_mount_path = format!("{storage_root}/workspaces/{project_id}");
    let vault_path = format!("{storage_root}/vaults/{project_id}");

    let dek = generate_dek();
    let kek_salt = [0u8; 16];
    let header = wrap_dek(secrecy::ExposeSecret::expose_secret(kek_entry.value()), &dek, kek_salt)?;

    sqlx::query(
        r#"
        INSERT INTO project_workspaces (
            id, user_id, owner_id, name, description, git_repo_path, storage_mount_path, vault_path,
            dek_encrypted, dek_nonce, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        "#
    )
    .bind(&project_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&payload.name)
    .bind(&payload.description)
    .bind(&git_repo_path)
    .bind(&storage_mount_path)
    .bind(&vault_path)
    .bind(header.encrypted_dek)
    .bind(header.dek_nonce.as_slice())
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((
        StatusCode::CREATED,
        Json(CreateProjectResponse {
            id: project_id,
            name: payload.name,
            owner_id: auth.user_id,
            git_repo_path: Some(git_repo_path),
            storage_mount_path: Some(storage_mount_path),
            vault_path: Some(vault_path),
        }),
    ))
}

/// Updates workspace metadata (Owner only).
pub async fn update_project_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path(project_id): Path<String>,
    Json(payload): Json<UpdateProjectRequest>,
) -> Result<StatusCode, EngineError> {
    if member_auth.role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only the project Owner may modify project settings".into()));
    }

    let pool = state.db.pool();

    if let Some(name) = payload.name {
        sqlx::query("UPDATE project_workspaces SET name = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(name)
            .bind(&project_id)
            .execute(pool)
            .await
            .map_err(EngineError::Database)?;
    }

    if let Some(description) = payload.description {
        sqlx::query("UPDATE project_workspaces SET description = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(description)
            .bind(&project_id)
            .execute(pool)
            .await
            .map_err(EngineError::Database)?;
    }

    Ok(StatusCode::OK)
}

/// Adds a member to a project workspace (Owner only).
pub async fn add_project_member_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path(project_id): Path<String>,
    Json(payload): Json<AddProjectMemberRequest>,
) -> Result<StatusCode, EngineError> {
    if member_auth.role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only the project Owner may invite or manage members".into()));
    }

    let pool = state.db.pool();

    // Verify user exists and is active
    let user_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = ? AND is_active = 1")
        .bind(&payload.user_id)
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

    if user_exists == 0 {
        return Err(EngineError::NotFound(format!("Target user {} not found", payload.user_id)));
    }

    let target_role: ProjectRole = payload
        .project_role
        .parse()
        .map_err(|e: String| EngineError::Unprocessable(e))?;

    if target_role == ProjectRole::Owner {
        return Err(EngineError::Unprocessable("Cannot add an owner member; use ownership transfer instead".into()));
    }

    sqlx::query(
        r#"
        INSERT INTO project_members (project_id, user_id, project_role, granted_at, granted_by_user_id)
        VALUES (?, ?, ?, CURRENT_TIMESTAMP, ?)
        ON CONFLICT(project_id, user_id) DO UPDATE SET project_role = excluded.project_role
        "#
    )
    .bind(&project_id)
    .bind(&payload.user_id)
    .bind(target_role.to_string())
    .bind(&member_auth.auth.user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(StatusCode::CREATED)
}

/// Removes a member from a project workspace (Owner only).
pub async fn remove_project_member_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path((project_id, user_id)): Path<(String, String)>,
) -> Result<StatusCode, EngineError> {
    if member_auth.role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only the project Owner may remove members".into()));
    }

    let pool = state.db.pool();

    sqlx::query("DELETE FROM project_members WHERE project_id = ? AND user_id = ?")
        .bind(&project_id)
        .bind(&user_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Transfers project ownership to another active platform user (Owner only).
pub async fn transfer_project_ownership_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path(project_id): Path<String>,
    Json(payload): Json<TransferOwnershipRequest>,
) -> Result<StatusCode, EngineError> {
    if member_auth.role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only the current project Owner may transfer ownership".into()));
    }

    let pool = state.db.pool();

    let target_user_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = ? AND is_active = 1")
        .bind(&payload.new_owner_id)
        .fetch_one(pool)
        .await
        .map_err(EngineError::Database)?;

    if target_user_exists == 0 {
        return Err(EngineError::NotFound(format!("New owner {} not found", payload.new_owner_id)));
    }

    // Set new owner
    sqlx::query("UPDATE project_workspaces SET owner_id = ?, user_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(&payload.new_owner_id)
        .bind(&payload.new_owner_id)
        .bind(&project_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    // Add old owner as maintainer in project_members
    sqlx::query(
        r#"
        INSERT INTO project_members (project_id, user_id, project_role, granted_at, granted_by_user_id)
        VALUES (?, ?, 'maintainer', CURRENT_TIMESTAMP, ?)
        ON CONFLICT(project_id, user_id) DO NOTHING
        "#
    )
    .bind(&project_id)
    .bind(&member_auth.auth.user_id)
    .bind(&payload.new_owner_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(StatusCode::OK)
}

/// Deletes an existing project workspace (Owner only).
pub async fn delete_project_handler(
    State(state): State<AppState>,
    member_auth: ProjectMemberAuth,
    Path(project_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    if member_auth.role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only the project Owner may delete the project".into()));
    }

    let pool = state.db.pool();

    let active_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) FROM deployment_requests
        WHERE project_id = ? AND state IN ('Designing', 'Auditing', 'PendingApproval', 'Executing', 'Verifying')
        "#
    )
    .bind(&project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    if active_count > 0 {
        return Err(EngineError::Conflict(
            "Cannot delete workspace with active deployment sessions in progress".into(),
        ));
    }

    sqlx::query("DELETE FROM project_workspaces WHERE id = ?")
        .bind(&project_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Helper to verify a user's membership and retrieve their role on a project workspace.
/// Returns NotFound (404) for non-members to prevent project existence enumeration (IDOR protection).
pub async fn project_member_guard(
    pool: &sqlx::SqlitePool,
    project_id: &str,
    user_id: &str,
) -> Result<ProjectRole, EngineError> {
    // 1. Check if user is the direct owner in project_workspaces
    let is_owner: Option<bool> = sqlx::query_scalar(
        "SELECT 1 FROM project_workspaces WHERE id = ? AND (owner_id = ? OR user_id = ?)"
    )
    .bind(project_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    if is_owner.is_some() {
        return Ok(ProjectRole::Owner);
    }

    // 2. Check project_members table
    let member_role: Option<String> = sqlx::query_scalar(
        "SELECT project_role FROM project_members WHERE project_id = ? AND user_id = ?"
    )
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    if let Some(role_str) = member_role {
        let role: ProjectRole = role_str
            .parse()
            .map_err(|_| EngineError::NotFound("Invalid role record".into()))?;
        return Ok(role);
    }

    Err(EngineError::NotFound(format!("Project {project_id} not found")))
}

