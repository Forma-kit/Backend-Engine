// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Design Agent generating OpenTofu and Ansible infrastructure definitions.

use crate::{
    db::models::AgentRole,
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct DesignAgent;

impl DesignAgent {
    /// Generates infrastructure code and deployment architecture plans.
    pub async fn generate_plan(
        broker: &AgentBroker,
        session_id: &str,
        intent_summary: &str,
    ) -> Result<String, EngineError> {
        let task = format!("Generate OpenTofu and Ansible architecture plan for: {}", intent_summary);
        let res = broker.dispatch(session_id, AgentRole::Design, &task).await?;
        Ok(res.content)
    }
}
