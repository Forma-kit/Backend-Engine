// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Project central memory hub and internal document catalogue management handlers.

use std::collections::HashMap;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    api::{auth::AuthUser, projects::project_member_guard},
    db::models::{ProjectCentralMemory, ProjectDocument, ProjectDocumentSummary, ProjectRole},
    error::EngineError,
    AppState,
};

// ---------------------------------------------------------------------------
// Request / Response DTOs
// ---------------------------------------------------------------------------

/// Request payload for updating project central memory hub.
#[derive(Debug, Deserialize)]
pub struct UpdateMemoryRequest {
    /// Free-text architecture overview summary.
    pub architecture_summary: Option<String>,
    /// Structured JSON stack topology outline.
    pub stack_outline_json: Option<serde_json::Value>,
    /// Structured JSON environment and configuration defaults.
    pub config_defaults_json: Option<serde_json::Value>,
}

/// Request payload for creating a new project document.
#[derive(Debug, Deserialize)]
pub struct CreateDocRequest {
    /// Human-readable document title.
    pub title: String,
    /// URL-safe slug identifier (unique per project).
    pub slug: String,
    /// Document category (architecture_spec, stack_blueprint, guidelines, config_schema, general_doc).
    pub doc_type: String,
    /// UTF-8 markdown content of the document (max 128 KiB).
    pub content_markdown: String,
}

/// Request payload for updating a project document with optimistic concurrency control.
#[derive(Debug, Deserialize)]
pub struct UpdateDocRequest {
    /// Optional updated title.
    pub title: Option<String>,
    /// Optional updated document category.
    pub doc_type: Option<String>,
    /// Optional updated markdown content.
    pub content_markdown: Option<String>,
    /// Expected document version for optimistic concurrency check.
    pub expected_version: i64,
}

/// Response payload for paginated document catalogue listing.
#[derive(Debug, Serialize)]
pub struct DocListResponse {
    pub documents: Vec<ProjectDocumentSummary>,
    pub total: i64,
}

// ---------------------------------------------------------------------------
// Validation Helpers
// ---------------------------------------------------------------------------

/// Validates that a document slug is URL-safe (`[a-z0-9][a-z0-9_-]{0,127}`).
pub(crate) fn validate_slug(slug: &str) -> Result<(), EngineError> {
    let trimmed = slug.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(EngineError::Unprocessable(
            "Slug must be between 1 and 128 characters long".into(),
        ));
    }

    let first = trimmed.chars().next().unwrap();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(EngineError::Unprocessable(
            "Slug must start with a lowercase alphanumeric character".into(),
        ));
    }

    for c in trimmed.chars() {
        if !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '_' && c != '-' {
            return Err(EngineError::Unprocessable(
                "Slug may only contain lowercase alphanumeric characters, underscores, and hyphens".into(),
            ));
        }
    }

    Ok(())
}

/// Validates document category against the allowed enum set.
pub(crate) fn validate_doc_type(doc_type: &str) -> Result<(), EngineError> {
    let allowed = [
        "architecture_spec",
        "stack_blueprint",
        "guidelines",
        "config_schema",
        "general_doc",
    ];
    if !allowed.contains(&doc_type) {
        return Err(EngineError::Unprocessable(format!(
            "Invalid doc_type '{doc_type}'. Allowed types: {}",
            allowed.join(", ")
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Central Memory Handlers (User Story 3)
// ---------------------------------------------------------------------------

/// Retrieves the project central memory hub. Returns null fields if uninitialized (never 404s).
pub async fn get_memory(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
) -> Result<Json<serde_json::Value>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let memory = sqlx::query_as::<_, ProjectCentralMemory>(
        r#"
        SELECT id, project_id, architecture_summary, stack_outline_json, config_defaults_json, updated_at, updated_by_user_id
        FROM project_central_memories
        WHERE project_id = ?
        "#,
    )
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?;

    match memory {
        Some(m) => Ok(Json(serde_json::to_value(m).map_err(|e| EngineError::Api(e.to_string()))?)),
        None => Ok(Json(serde_json::json!({
            "id": null,
            "project_id": project_id,
            "architecture_summary": null,
            "stack_outline_json": null,
            "config_defaults_json": null,
            "updated_at": null,
            "updated_by_user_id": null
        }))),
    }
}

/// Updates the project central memory hub (Owner or Maintainer only).
pub async fn update_memory(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
    Json(body): Json<UpdateMemoryRequest>,
) -> Result<Json<ProjectCentralMemory>, EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot update central memory".into()));
    }

    let stack_str = body.stack_outline_json.map(|v| v.to_string());
    let config_str = body.config_defaults_json.map(|v| v.to_string());
    let memory_id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO project_central_memories (
            id, project_id, architecture_summary, stack_outline_json, config_defaults_json, updated_at, updated_by_user_id
        )
        VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, ?)
        ON CONFLICT(project_id) DO UPDATE SET
            architecture_summary = COALESCE(excluded.architecture_summary, project_central_memories.architecture_summary),
            stack_outline_json = COALESCE(excluded.stack_outline_json, project_central_memories.stack_outline_json),
            config_defaults_json = COALESCE(excluded.config_defaults_json, project_central_memories.config_defaults_json),
            updated_at = CURRENT_TIMESTAMP,
            updated_by_user_id = excluded.updated_by_user_id
        "#,
    )
    .bind(&memory_id)
    .bind(&project_id)
    .bind(&body.architecture_summary)
    .bind(&stack_str)
    .bind(&config_str)
    .bind(&auth.user_id)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    let updated = sqlx::query_as::<_, ProjectCentralMemory>(
        "SELECT id, project_id, architecture_summary, stack_outline_json, config_defaults_json, updated_at, updated_by_user_id FROM project_central_memories WHERE project_id = ?",
    )
    .bind(&project_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(updated))
}

// ---------------------------------------------------------------------------
// Document Catalogue Handlers (User Story 3)
// ---------------------------------------------------------------------------

/// Lists document summaries in a project's central memory.
pub async fn list_docs(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<DocListResponse>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let doc_type_filter = params.get("doc_type").map(|s| s.trim().to_string());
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

    let (documents, total) = match doc_type_filter {
        Some(doc_type) => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM project_documents WHERE project_id = ? AND doc_type = ?",
            )
            .bind(&project_id)
            .bind(&doc_type)
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, ProjectDocumentSummary>(
                r#"
                SELECT id, project_id, title, slug, doc_type, version, updated_at, updated_by_user_id
                FROM project_documents
                WHERE project_id = ? AND doc_type = ?
                ORDER BY updated_at DESC
                LIMIT ? OFFSET ?
                "#,
            )
            .bind(&project_id)
            .bind(&doc_type)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?;

            (rows, total)
        }
        None => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM project_documents WHERE project_id = ?",
            )
            .bind(&project_id)
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, ProjectDocumentSummary>(
                r#"
                SELECT id, project_id, title, slug, doc_type, version, updated_at, updated_by_user_id
                FROM project_documents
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

    Ok(Json(DocListResponse { documents, total }))
}

/// Creates a new document in the project central memory (Owner or Maintainer only).
pub async fn create_doc(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    auth: AuthUser,
    Json(body): Json<CreateDocRequest>,
) -> Result<(StatusCode, Json<ProjectDocument>), EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot create documents".into()));
    }

    validate_slug(&body.slug)?;
    validate_doc_type(&body.doc_type)?;

    let title = body.title.trim().to_string();
    if title.is_empty() || title.len() > 256 {
        return Err(EngineError::Unprocessable(
            "Document title must be between 1 and 256 characters".into(),
        ));
    }

    if body.content_markdown.len() > 131_072 {
        return Err(EngineError::Unprocessable(
            "Document content markdown exceeds 128 KiB limit".into(),
        ));
    }

    let doc_id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO project_documents (
            id, project_id, title, slug, doc_type, content_markdown, version, created_by_user_id, created_at, updated_at, updated_by_user_id
        )
        VALUES (?, ?, ?, ?, ?, ?, 1, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, ?)
        "#,
    )
    .bind(&doc_id)
    .bind(&project_id)
    .bind(&title)
    .bind(&body.slug)
    .bind(&body.doc_type)
    .bind(&body.content_markdown)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .execute(pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            EngineError::Conflict(format!("A document with slug '{}' already exists in this project", body.slug))
        } else {
            EngineError::Database(e)
        }
    })?;

    let doc = sqlx::query_as::<_, ProjectDocument>(
        "SELECT id, project_id, title, slug, doc_type, content_markdown, version, created_by_user_id, created_at, updated_at, updated_by_user_id FROM project_documents WHERE id = ?",
    )
    .bind(&doc_id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok((StatusCode::CREATED, Json(doc)))
}

/// Retrieves full document content and metadata.
pub async fn get_doc(
    State(state): State<AppState>,
    Path((project_id, doc_id)): Path<(String, String)>,
    auth: AuthUser,
) -> Result<Json<ProjectDocument>, EngineError> {
    let pool = state.db.pool();
    let _role = project_member_guard(pool, &project_id, &auth.user_id).await?;

    let doc = sqlx::query_as::<_, ProjectDocument>(
        r#"
        SELECT id, project_id, title, slug, doc_type, content_markdown, version, created_by_user_id, created_at, updated_at, updated_by_user_id
        FROM project_documents
        WHERE (id = ? OR slug = ?) AND project_id = ?
        "#,
    )
    .bind(&doc_id)
    .bind(&doc_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Document {doc_id} not found")))?;

    Ok(Json(doc))
}

/// Updates document content/metadata with optimistic concurrency control (version match required).
pub async fn update_doc(
    State(state): State<AppState>,
    Path((project_id, doc_id)): Path<(String, String)>,
    auth: AuthUser,
    Json(body): Json<UpdateDocRequest>,
) -> Result<Json<ProjectDocument>, EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot update documents".into()));
    }

    if let Some(ref dt) = body.doc_type {
        validate_doc_type(dt)?;
    }

    if let Some(ref content) = body.content_markdown {
        if content.len() > 131_072 {
            return Err(EngineError::Unprocessable(
                "Document content markdown exceeds 128 KiB limit".into(),
            ));
        }
    }

    let existing = sqlx::query_as::<_, ProjectDocument>(
        "SELECT id, project_id, title, slug, doc_type, content_markdown, version, created_by_user_id, created_at, updated_at, updated_by_user_id FROM project_documents WHERE (id = ? OR slug = ?) AND project_id = ?",
    )
    .bind(&doc_id)
    .bind(&doc_id)
    .bind(&project_id)
    .fetch_optional(pool)
    .await
    .map_err(EngineError::Database)?
    .ok_or_else(|| EngineError::NotFound(format!("Document {doc_id} not found")))?;

    let title = body.title.unwrap_or(existing.title);
    let doc_type = body.doc_type.unwrap_or(existing.doc_type);
    let content = body.content_markdown.unwrap_or(existing.content_markdown);

    let rows_affected = sqlx::query(
        r#"
        UPDATE project_documents
        SET title = ?, doc_type = ?, content_markdown = ?, version = version + 1, updated_at = CURRENT_TIMESTAMP, updated_by_user_id = ?
        WHERE id = ? AND project_id = ? AND version = ?
        "#,
    )
    .bind(&title)
    .bind(&doc_type)
    .bind(&content)
    .bind(&auth.user_id)
    .bind(&existing.id)
    .bind(&project_id)
    .bind(body.expected_version)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?
    .rows_affected();

    if rows_affected == 0 {
        return Err(EngineError::Conflict(
            "Document version conflict: document was modified by another user or version is stale".into(),
        ));
    }

    let updated = sqlx::query_as::<_, ProjectDocument>(
        "SELECT id, project_id, title, slug, doc_type, content_markdown, version, created_by_user_id, created_at, updated_at, updated_by_user_id FROM project_documents WHERE id = ?",
    )
    .bind(&existing.id)
    .fetch_one(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(Json(updated))
}

/// Deletes a document permanently (Project Owner only).
pub async fn delete_doc(
    State(state): State<AppState>,
    Path((project_id, doc_id)): Path<(String, String)>,
    auth: AuthUser,
) -> Result<StatusCode, EngineError> {
    let pool = state.db.pool();
    let role = project_member_guard(pool, &project_id, &auth.user_id).await?;
    if role != ProjectRole::Owner {
        return Err(EngineError::Forbidden("Only project Owners can delete documents".into()));
    }

    let rows = sqlx::query("DELETE FROM project_documents WHERE (id = ? OR slug = ?) AND project_id = ?")
        .bind(&doc_id)
        .bind(&doc_id)
        .bind(&project_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?
        .rows_affected();

    if rows == 0 {
        return Err(EngineError::NotFound(format!("Document {doc_id} not found")));
    }

    Ok(StatusCode::NO_CONTENT)
}
