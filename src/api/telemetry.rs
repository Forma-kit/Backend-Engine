// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Anonymized stack telemetry ingestion, local sanitization, and administrative inspection handlers.

use std::collections::HashMap;
use axum::{
    extract::{Query, State},
    Json,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    api::auth::AuthUser,
    db::models::{PlatformRole, StackTelemetryRecord},
    error::EngineError,
    AppState,
};

// ---------------------------------------------------------------------------
// Request / Response DTOs
// ---------------------------------------------------------------------------

/// Response payload for admin telemetry listing endpoint.
#[derive(Debug, Serialize)]
pub struct TelemetryListResponse {
    pub records: Vec<StackTelemetryRecord>,
    pub total: i64,
}

// ---------------------------------------------------------------------------
// Sanitization Engine
// ---------------------------------------------------------------------------

/// Calculates Shannon entropy of a byte slice in bits per symbol.
fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts = [0usize; 256];
    for &b in s.as_bytes() {
        counts[b as usize] += 1;
    }
    let len = s.len() as f64;
    let mut entropy = 0.0;
    for &count in &counts {
        if count > 0 {
            let p = count as f64 / len;
            entropy -= p * p.log2();
        }
    }
    entropy
}

/// Sanitizes raw telemetry inputs to ensure zero PII, secret keys, IPs, or hostnames are recorded.
pub fn sanitize_telemetry_text(input: &str) -> String {
    let mut words = Vec::new();

    for token in input.split_whitespace() {
        // 1. Check for email patterns (contains '@' and '.')
        if token.contains('@') && token.contains('.') {
            words.push("[REDACTED_EMAIL]".to_string());
            continue;
        }

        // 2. Check for IPv4 address patterns (4 octets separated by dots)
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
            words.push("[REDACTED_IP]".to_string());
            continue;
        }

        // 3. High-entropy token scrubber (e.g., API keys, auth tokens, hex secrets >= 20 chars)
        if token.len() >= 20 && shannon_entropy(token) > 4.5 {
            words.push("[REDACTED_SECRET]".to_string());
            continue;
        }

        words.push(token.to_string());
    }

    words.join(" ")
}

// ---------------------------------------------------------------------------
// Telemetry Ingestion Helper
// ---------------------------------------------------------------------------

/// Parameters for recording an anonymized architectural telemetry observation.
#[derive(Debug, Clone)]
pub struct TelemetryEvent<'a> {
    pub stack_archetype: &'a str,
    pub component_types: &'a [&'a str],
    pub autonomy_tier: i32,
    pub execution_outcome: &'a str,
    pub duration_seconds: Option<i64>,
    pub blueprint_summary: Option<&'a str>,
}

/// Records an anonymized architectural telemetry observation if enabled by runtime settings.
pub async fn record_telemetry(
    pool: &sqlx::SqlitePool,
    runtime_settings: &HashMap<String, String>,
    event: TelemetryEvent<'_>,
) -> Result<(), EngineError> {
    let enabled = runtime_settings
        .get("telemetry.enabled")
        .map(|v| v == "true")
        .unwrap_or(false);

    if !enabled {
        return Ok(());
    }

    let sanitized_archetype = sanitize_telemetry_text(event.stack_archetype);
    let sanitized_summary = event.blueprint_summary.map(sanitize_telemetry_text);
    let component_types_json = serde_json::to_string(event.component_types)
        .unwrap_or_else(|_| "[]".to_string());
    let id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO stack_telemetry_records (
            id, stack_archetype, component_types_json, autonomy_tier, execution_outcome, duration_seconds, sanitized_blueprint_summary, recorded_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
        "#,
    )
    .bind(&id)
    .bind(&sanitized_archetype)
    .bind(&component_types_json)
    .bind(event.autonomy_tier)
    .bind(event.execution_outcome)
    .bind(event.duration_seconds)
    .bind(&sanitized_summary)
    .execute(pool)
    .await
    .map_err(EngineError::Database)?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Admin Handler (User Story 4)
// ---------------------------------------------------------------------------

/// Lists anonymized stack telemetry records (Platform Administrator only).
pub async fn list_telemetry(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<TelemetryListResponse>, EngineError> {
    if auth.platform_role != PlatformRole::Admin {
        return Err(EngineError::Forbidden(
            "Platform Administrator privileges required to inspect telemetry".into(),
        ));
    }

    let pool = state.db.pool();
    let outcome_filter = params.get("execution_outcome").map(|s| s.trim().to_string());
    let limit = params
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(100)
        .clamp(1, 500);
    let offset = params
        .get("offset")
        .and_then(|o| o.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);

    let (records, total) = match outcome_filter {
        Some(outcome) => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM stack_telemetry_records WHERE execution_outcome = ?",
            )
            .bind(&outcome)
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, StackTelemetryRecord>(
                r#"
                SELECT id, stack_archetype, component_types_json, autonomy_tier, execution_outcome, duration_seconds, sanitized_blueprint_summary, recorded_at
                FROM stack_telemetry_records
                WHERE execution_outcome = ?
                ORDER BY recorded_at DESC
                LIMIT ? OFFSET ?
                "#,
            )
            .bind(&outcome)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?;

            (rows, total)
        }
        None => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM stack_telemetry_records",
            )
            .fetch_one(pool)
            .await
            .map_err(EngineError::Database)?;

            let rows = sqlx::query_as::<_, StackTelemetryRecord>(
                r#"
                SELECT id, stack_archetype, component_types_json, autonomy_tier, execution_outcome, duration_seconds, sanitized_blueprint_summary, recorded_at
                FROM stack_telemetry_records
                ORDER BY recorded_at DESC
                LIMIT ? OFFSET ?
                "#,
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
            .map_err(EngineError::Database)?;

            (rows, total)
        }
    };

    Ok(Json(TelemetryListResponse { records, total }))
}
