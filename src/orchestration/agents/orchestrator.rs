// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Central Orchestrator Agent coordinating multi-agent workflows.

use crate::{
    db::models::AgentRole,
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct OrchestratorAgent;

impl OrchestratorAgent {
    /// Evaluates user intent and decides next delegation path.
    pub async fn process_user_intent(
        broker: &AgentBroker,
        session_id: &str,
        intent: &str,
    ) -> Result<String, EngineError> {
        let task = format!("Analyze and plan next actions for user request: {}", intent);
        let res = broker.dispatch(session_id, AgentRole::Orchestrator, &task).await?;
        Ok(res.content)
    }
}
