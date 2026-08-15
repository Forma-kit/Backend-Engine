// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Monitoring Agent detecting configuration drift and verifying backup integrity.

use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{
    db::models::{AgentRole, MonitoringReport},
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct MonitoringAgent;

impl MonitoringAgent {
    /// Inspects deployed infrastructure to detect configuration drift.
    pub async fn detect_drift(
        broker: &AgentBroker,
        session_id: &str,
        project_id: &str,
    ) -> Result<Option<MonitoringReport>, EngineError> {
        let task = format!("Analyze infrastructure drift against recorded state for project {}", project_id);
        let res = broker.dispatch(session_id, AgentRole::Monitoring, &task).await?;

        if res.content.to_lowercase().contains("drift detected") {
            Ok(Some(MonitoringReport {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                report_type: "drift_detection".to_string(),
                findings_summary: res.content,
                severity: "Warning".to_string(),
                generated_at: chrono::Utc::now(),
                associated_plan_id: None,
            }))
        } else {
            Ok(None)
        }
    }

    /// Persists monitoring report to database.
    pub async fn persist_report(
        pool: &SqlitePool,
        report: &MonitoringReport,
    ) -> Result<String, EngineError> {
        sqlx::query(
            r#"
            INSERT INTO monitoring_reports (
                id, project_id, report_type, findings_summary, severity, generated_at, associated_plan_id
            )
            VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, ?)
            "#
        )
        .bind(&report.id)
        .bind(&report.project_id)
        .bind(&report.report_type)
        .bind(&report.findings_summary)
        .bind(&report.severity)
        .bind(&report.associated_plan_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

        Ok(report.id.clone())
    }
}
