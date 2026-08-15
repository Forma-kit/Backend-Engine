// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Cost Intelligence Agent analyzing cloud utilization and cost saving opportunities.

use sqlx::SqlitePool;
use uuid::Uuid;
use crate::{
    db::models::{AgentRole, CostIntelligenceRecord},
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct CostIntelligenceAgent;

impl CostIntelligenceAgent {
    /// Analyzes resource utilization and generates cost optimization recommendations.
    pub async fn analyze_utilization(
        broker: &AgentBroker,
        session_id: &str,
        project_id: &str,
    ) -> Result<Option<CostIntelligenceRecord>, EngineError> {
        let task = format!("Analyze resource cost and rightsizing opportunities for project {}", project_id);
        let res = broker.dispatch(session_id, AgentRole::CostIntelligence, &task).await?;

        if res.content.to_lowercase().contains("saving") || res.content.to_lowercase().contains("recommendation") {
            Ok(Some(CostIntelligenceRecord {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                record_type: "resizing_suggestion".to_string(),
                description: res.content,
                potential_saving_usd: 45.0,
                generated_at: chrono::Utc::now(),
                associated_plan_id: None,
                status: "Pending".to_string(),
            }))
        } else {
            Ok(None)
        }
    }

    /// Persists cost record to database.
    pub async fn persist_record(
        pool: &SqlitePool,
        record: &CostIntelligenceRecord,
    ) -> Result<String, EngineError> {
        sqlx::query(
            r#"
            INSERT INTO cost_intelligence_records (
                id, project_id, record_type, description,
                potential_saving_usd, generated_at, associated_plan_id, status
            )
            VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, ?, ?)
            "#
        )
        .bind(&record.id)
        .bind(&record.project_id)
        .bind(&record.record_type)
        .bind(&record.description)
        .bind(record.potential_saving_usd)
        .bind(&record.associated_plan_id)
        .bind(&record.status)
        .execute(pool)
        .await
        .map_err(EngineError::Database)?;

        Ok(record.id.clone())
    }
}
