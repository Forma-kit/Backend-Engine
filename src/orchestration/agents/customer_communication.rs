// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Customer Communication Agent translating natural language dialogue and presentation.

use crate::{
    db::models::AgentRole,
    error::EngineError,
    orchestration::broker::AgentBroker,
};

pub struct CustomerCommunicationAgent;

impl CustomerCommunicationAgent {
    /// Translates raw natural language user intent into structured architecture goals.
    pub async fn process_intent(
        broker: &AgentBroker,
        session_id: &str,
        raw_intent: &str,
    ) -> Result<String, EngineError> {
        let task = format!("Extract structured technical goals and requirements from: {}", raw_intent);
        let res = broker.dispatch(session_id, AgentRole::CustomerComm, &task).await?;
        Ok(res.content)
    }

    /// Formats an infrastructure proposal for presentation to the user.
    pub async fn present_proposal(
        broker: &AgentBroker,
        session_id: &str,
        plan_summary: &str,
    ) -> Result<String, EngineError> {
        let task = format!("Create a clear, executive summary for the user based on: {}", plan_summary);
        let res = broker.dispatch(session_id, AgentRole::CustomerComm, &task).await?;
        Ok(res.content)
    }
}
