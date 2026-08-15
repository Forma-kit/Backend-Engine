// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Quality Control & Policy Compliance Agent.

use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{
    db::models::{AgentRole, ComplianceAuditReport, ComplianceViolation},
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct QualityControlAgent;

impl QualityControlAgent {
    /// Audits an infrastructure plan against compliance, security, and quality gates.
    pub async fn evaluate_plan(
        broker: &AgentBroker,
        session_id: &str,
        plan_id: &str,
        plan_content: &str,
    ) -> Result<(ComplianceAuditReport, Vec<ComplianceViolation>), EngineError> {
        let task = format!("Evaluate the following infrastructure plan against CIS/NIST compliance and safety rules:\n\n{}", plan_content);
        let res = broker.dispatch(session_id, AgentRole::QualityControl, &task).await?;

        let report_id = Uuid::new_v4().to_string();
        let violations = Self::parse_violations(&report_id, &res.content);
        let overall_result = if violations.iter().any(|v| v.severity == "Critical" || v.severity == "High") {
            "Rejected".to_string()
        } else {
            "Approved".to_string()
        };

        let report = ComplianceAuditReport {
            id: report_id,
            plan_id: plan_id.to_string(),
            overall_result,
            evaluated_at: chrono::Utc::now(),
            agent_session_id: Some(session_id.to_string()),
        };

        Ok((report, violations))
    }

    /// Parses structured violation items from LLM response text.
    pub fn parse_violations(report_id: &str, content: &str) -> Vec<ComplianceViolation> {
        let mut violations = Vec::new();
        for line in content.lines() {
            if line.contains("VIOLATION:") {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 4 {
                    violations.push(ComplianceViolation {
                        id: Uuid::new_v4().to_string(),
                        report_id: report_id.to_string(),
                        rule_id: parts.get(1).unwrap_or(&"RULE-001").trim().to_string(),
                        severity: parts.get(2).unwrap_or(&"Medium").trim().to_string(),
                        description: parts.get(3).unwrap_or(&"Violation detected").trim().to_string(),
                        affected_artifact: parts.get(4).unwrap_or(&"main.tf").trim().to_string(),
                        remediation_hint: parts.get(5).unwrap_or(&"Review parameters").trim().to_string(),
                    });
                }
            }
        }
        violations
    }

    /// Persists audit report and associated violations to database.
    pub async fn persist_report(
        pool: &SqlitePool,
        report: &ComplianceAuditReport,
        violations: &[ComplianceViolation],
    ) -> Result<String, EngineError> {
        sqlx::query(
            r#"
            INSERT INTO compliance_audit_reports (
                id, plan_id, overall_result, evaluated_at, agent_session_id
            )
            VALUES (?, ?, ?, CURRENT_TIMESTAMP, ?)
            "#
        )
        .bind(&report.id)
        .bind(&report.plan_id)
        .bind(&report.overall_result)
        .bind(&report.agent_session_id)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

        for v in violations {
            sqlx::query(
                r#"
                INSERT INTO compliance_violations (
                    id, report_id, rule_id, severity, description,
                    affected_artifact, remediation_hint
                )
                VALUES (?, ?, ?, ?, ?, ?, ?)
                "#
            )
            .bind(&v.id)
            .bind(&v.report_id)
            .bind(&v.rule_id)
            .bind(&v.severity)
            .bind(&v.description)
            .bind(&v.affected_artifact)
            .bind(&v.remediation_hint)
            .execute(pool)
            .await
            .map_err(EngineError::Database)?;
        }

        Ok(report.id.clone())
    }
}
