// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Task chat thread lifecycle, conversation message streaming, and log inspection handlers.

use std::{collections::HashMap, path::Path as StdPath};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    api::{auth::AuthUser, projects::project_member_guard},
    db::models::{ChatMessage, ProjectRole, TaskChat},
    error::EngineError,
    AppState,
};

// ---------------------------------------------------------------------------
// Request / Response DTOs
// ---------------------------------------------------------------------------

/// Request payload for creating a new task chat within a project.
#[derive(Debug, Deserialize)]
pub struct CreateTaskRequest {
    /// Human-readable title of the task (1-256 characters).
    pub title: String,
    /// Optional summary of the task objective.
    pub objective_summary: Option<String>,
}

/// Request payload for updating task metadata or lifecycle status.
#[derive(Debug, Deserialize)]
pub struct UpdateTaskRequest {
    /// Optional updated title.
    pub title: Option<String>,
    /// Optional updated objective summary.
    pub objective_summary: Option<String>,
    /// Optional updated lifecycle status (active, paused, completed, failed, archived).
    pub status: Option<String>,
}

/// Response payload for paginated task chat listing.
#[derive(Debug, Serialize)]
pub struct TaskListResponse {
    pub tasks: Vec<TaskChat>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

/// Request payload for appending a message to a task chat.
#[derive(Debug, Deserialize)]
pub struct AppendMessageRequest {
    /// Message sender role (user, assistant, system, tool_call, tool_result, agent_step).
    pub sender_role: String,
    /// Textual or structured content of the message.
    pub content: String,
    /// Optional structured JSON metadata.
    pub metadata_json: Option<serde_json::Value>,
}

/// Response payload for paginated conversation history retrieval.
#[derive(Debug, Serialize)]
pub struct MessageListResponse {
    pub messages: Vec<ChatMessage>,
    pub has_more: bool,
    pub next_cursor: Option<i64>,
}

/// Information about a single execution trace log file in a task log directory.
#[derive(Debug, Serialize)]
pub struct LogFileEntry {
    pub filename: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

/// Response payload for task execution log directory listing.
#[derive(Debug, Serialize)]
pub struct LogListResponse {
    pub log_directory: String,
    pub files: Vec<LogFileEntry>,
}

// ---------------------------------------------------------------------------
// Path & Storage Helpers
// ---------------------------------------------------------------------------

/// Derives the standard sandboxed log directory path for a task chat.
pub(crate) fn provision_log_directory(
    storage_root: &str,
    owner_id: &str,
    project_id: &str,
    task_id: &str,
) -> String {
    format!("{storage_root}/tenants/{owner_id}/projects/{project_id}/tasks/{task_id}/logs")
}

/// Creates the log directory hierarchy on disk.
pub(crate) async fn create_log_dir_on_disk(path: &str) -> Result<(), EngineError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(|e| EngineError::Storage(format!("Failed to create task log directory '{path}': {e}")))
}

/// Validates that a path does not contain relative traversal segments (`..`)
/// and strictly resides within the configured storage root.
pub(crate) fn validate_log_path(path: &str, project_storage_root: &str) -> Result<(), EngineError> {
    let p = StdPath::new(path);
    for component in p.components() {
        if component.as_os_str() == ".." {
            return Err(EngineError::Forbidden("Relative path traversal rejected in log path".into()));
        }
    }

    let norm_path = path.replace('\\', "/");
    let norm_root = project_storage_root.replace('\\', "/");

    if !norm_path.starts_with(&norm_root) {
        return Err(EngineError::Forbidden(
            "Log path escapes authorized storage hierarchy boundary".into(),
        ));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Task Chat CRUD Handlers (User Story 1 & 5)
// ---------------------------------------------------------------------------

/// Creates a new task chat in a project (Owner or Maintainer only).
pub async fn create_task(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
    Json(body): Json<CreateTaskRequest>,
) -> Result<(StatusCode, Json<TaskChat>), EngineError> {
    let pool = state.db.pool();

    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot create new tasks".into()));
    }

    let title = body.title.trim().to_string();
    if title.is_empty() || title.len() > 256 {
        return Err(EngineError::Unprocessable(
            "Task title must be between 1 and 256 characters".into(),
        ));
    }

    let owner_id: String = sqlx::query_scalar(
        "SELECT COALESCE(owner_id, user_id) FROM project_workspaces WHERE id = ?",
    )
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Project {project_id} not found")))?;

    let task_id = Uuid::new_v4().to_string();
    let log_dir = provision_log_directory(&state.config.storage.root_dir, &owner_id, &project_id, &task_id);
    create_log_dir_on_disk(&log_dir).await?;

    sqlx::query(
        r#"
        INSERT INTO task_chats (
            id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, 'active', ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        "#,
    )
    .bind(&task_id)
    .bind(&project_id)
    .bind(&auth.user_id)
    .bind(&title)
    .bind(&body.objective_summary)
    .bind(&log_dir)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    let task = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ?",
    )
    .bind(&task_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((StatusCode::CREATED, Json(task)))
}

/// Lists all task chats in a project (Owner, Maintainer, or Guest).
pub async fn list_tasks(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<TaskListResponse>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let status_filter = params.get("status").map(|s| s.trim().to_string());
    let limit = params
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(1, 200);
    let offset = params
        .get("offset")
        .and_then(|o| o.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);

    let (tasks, total) = match status_filter {
        Some(status) => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM task_chats WHERE project_id = ? AND status = ?",
            )
            .bind(&project_id)
            .bind(&status)
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, TaskChat>(
                r#"
                SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at
                FROM task_chats
                WHERE project_id = ? AND status = ?
                ORDER BY updated_at DESC
                LIMIT ? OFFSET ?
                "#,
            )
            .bind(&project_id)
            .bind(&status)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?;

            (rows, total)
        }
        None => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM task_chats WHERE project_id = ?",
            )
            .bind(&project_id)
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, TaskChat>(
                r#"
                SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at
                FROM task_chats
                WHERE project_id = ?
                ORDER BY updated_at DESC
                LIMIT ? OFFSET ?
                "#,
            )
            .bind(&project_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?;

            (rows, total)
        }
    };

    Ok(Json(TaskListResponse {
        tasks,
        total,
        limit,
        offset,
    }))
}

/// Retrieves single task chat details.
pub async fn get_task(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
) -> Result<Json<TaskChat>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let task = sqlx::query_as::<_, TaskChat>(
        r#"
        SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at
        FROM task_chats
        WHERE id = ? AND project_id = ?
        "#,
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Task {task_id} not found")))?;

    Ok(Json(task))
}

/// Updates task metadata or lifecycle status (Owner or Maintainer only).
pub async fn update_task(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
    Json(body): Json<UpdateTaskRequest>,
) -> Result<Json<TaskChat>, EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot update tasks".into()));
    }

    let existing = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Task {task_id} not found")))?;

    let status = if let Some(ref s) = body.status {
        let s_lower = s.to_lowercase();
        if !["active", "paused", "completed", "failed", "archived"].contains(&s_lower.as_str()) {
            return Err(EngineError::Unprocessable(format!("Invalid status '{s}'")));
        }
        s_lower
    } else {
        existing.status
    };

    let title = body.title.unwrap_or(existing.title);
    let objective_summary = body.objective_summary.or(existing.objective_summary);

    sqlx::query(
        r#"
        UPDATE task_chats
        SET title = ?, objective_summary = ?, status = ?, updated_at = CURRENT_TIMESTAMP
        WHERE id = ? AND project_id = ?
        "#,
    )
    .bind(&title)
    .bind(&objective_summary)
    .bind(&status)
    .bind(&task_id)
    .bind(&project_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    let updated = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(updated))
}

/// Deletes a task chat and its conversation history (Project Owner only).
pub async fn delete_task(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
) -> Result<StatusCode, EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only project Owners can delete tasks".into()));
    }

    let task = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Task {task_id} not found")))?;

    let _ = validate_log_path(&task.log_directory, &state.config.storage.root_dir);

    sqlx::query("DELETE FROM task_chats WHERE id = ? AND project_id = ?")
        .bind(&task_id)
        .bind(&project_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

    let _ = tokio::fs::remove_dir_all(&task.log_directory).await;

    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Conversation History & Messages Handlers (User Story 2)
// ---------------------------------------------------------------------------

/// Retrieves paginated conversation history for a task.
pub async fn list_messages(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<MessageListResponse>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let task_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    if task_exists == 0 {
        return Err(EngineError::NotFound(format!("Task {task_id} not found")));
    }

    let limit = params
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(1, 200);

    let after_seq = params.get("after_seq").and_then(|s| s.parse::<i64>().ok());
    let before_seq = params.get("before_seq").and_then(|s| s.parse::<i64>().ok());

    let mut rows: Vec<ChatMessage> = match (after_seq, before_seq) {
        (Some(after), _) => {
            sqlx::query_as(
                r#"
                SELECT id, task_id, sender_role, sender_id, content, metadata_json, sequence_number, created_at
                FROM chat_messages
                WHERE task_id = ? AND sequence_number > ?
                ORDER BY sequence_number ASC
                LIMIT ?
                "#,
            )
            .bind(&task_id)
            .bind(after)
            .bind(limit + 1)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?
        }
        (None, Some(before)) => {
            sqlx::query_as(
                r#"
                SELECT id, task_id, sender_role, sender_id, content, metadata_json, sequence_number, created_at
                FROM chat_messages
                WHERE task_id = ? AND sequence_number < ?
                ORDER BY sequence_number ASC
                LIMIT ?
                "#,
            )
            .bind(&task_id)
            .bind(before)
            .bind(limit + 1)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?
        }
        (None, None) => {
            sqlx::query_as(
                r#"
                SELECT id, task_id, sender_role, sender_id, content, metadata_json, sequence_number, created_at
                FROM chat_messages
                WHERE task_id = ?
                ORDER BY sequence_number ASC
                LIMIT ?
                "#,
            )
            .bind(&task_id)
            .bind(limit + 1)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?
        }
    };

    let has_more = rows.len() > limit as usize;
    if has_more {
        rows.truncate(limit as usize);
    }

    let next_cursor = rows.last().map(|m| m.sequence_number);

    Ok(Json(MessageListResponse {
        messages: rows,
        has_more,
        next_cursor,
    }))
}

/// Appends a new message to an active task chat (Owner or Maintainer only).
pub async fn append_message(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
    Json(body): Json<AppendMessageRequest>,
) -> Result<(StatusCode, Json<ChatMessage>), EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot post messages".into()));
    }

    let task = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Task {task_id} not found")))?;

    if task.status != "active" {
        return Err(EngineError::Conflict(format!(
            "Cannot append message to task with status '{}'",
            task.status
        )));
    }

    let valid_roles = ["user", "assistant", "system", "tool_call", "tool_result", "agent_step"];
    if !valid_roles.contains(&body.sender_role.as_str()) {
        return Err(EngineError::Unprocessable(format!(
            "Invalid sender_role '{}'",
            body.sender_role
        )));
    }

    let content = body.content.trim().to_string();
    if content.is_empty() || content.len() > 1_048_576 {
        return Err(EngineError::Unprocessable(
            "Message content must be non-empty and under 1 MiB".into(),
        ));
    }

    let metadata_str = body.metadata_json.map(|v| v.to_string());
    let message_id = Uuid::new_v4().to_string();

    let seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(sequence_number), 0) + 1 FROM chat_messages WHERE task_id = ?",
    )
    .bind(&task_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    sqlx::query(
        r#"
        INSERT INTO chat_messages (
            id, task_id, sender_role, sender_id, content, metadata_json, sequence_number, created_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
        "#,
    )
    .bind(&message_id)
    .bind(&task_id)
    .bind(&body.sender_role)
    .bind(&auth.user_id)
    .bind(&content)
    .bind(&metadata_str)
    .bind(seq)
    .execute(pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            EngineError::Conflict("Concurrent message sequence collision, please retry".into())
        } else {
            EngineError::Database(e)
        }
    })?;

    // Touch task updated_at
    let _ = sqlx::query("UPDATE task_chats SET updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(&task_id)
        .execute(pool)
        .await;

    let created = sqlx::query_as::<_, ChatMessage>(
        "SELECT id, task_id, sender_role, sender_id, content, metadata_json, sequence_number, created_at FROM chat_messages WHERE id = ?",
    )
    .bind(&message_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((StatusCode::CREATED, Json(created)))
}

/// Lists files in a task execution log directory.
pub async fn list_logs(
    State(state): State<AppState>,
    Path((project_id, task_id)): Path<(String, String)>,
    auth: AuthUser,
) -> Result<Json<LogListResponse>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let task = sqlx::query_as::<_, TaskChat>(
        "SELECT id, project_id, created_by_user_id, title, objective_summary, status, log_directory, created_at, updated_at FROM task_chats WHERE id = ? AND project_id = ?",
    )
    .bind(&task_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Task {task_id} not found")))?;

    validate_log_path(&task.log_directory, &state.config.storage.root_dir)?;

    let mut files = Vec::new();
    if let Ok(mut dir) = tokio::fs::read_dir(&task.log_directory).await {
        while let Ok(Some(entry)) = dir.next_entry().await {
            if let Ok(meta) = entry.metadata().await {
                if meta.is_file() {
                    let filename = entry.file_name().to_string_lossy().to_string();
                    let size_bytes = meta.len();
                    let modified_at = meta
                        .modified()
                        .ok()
                        .and_then(|t| {
                            chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339().into()
                        })
                        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());

                    files.push(LogFileEntry {
                        filename,
                        size_bytes,
                        modified_at,
                    });
                }
            }
        }
    }

    Ok(Json(LogListResponse {
        log_directory: task.log_directory,
        files,
    }))
}
