// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Agent dispatch broker with context isolation, prompt loading, and token tracking.

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::HashMap;
use uuid::Uuid;
use crate::{
    db::models::{AgentRole, AuditEntryType},
    error::EngineError,
    inference::{
        provider::{ChatMessage, InferenceRequest},
        registry::ProviderRegistry,
    },
    orchestration::diary::append_entry,
};

/// Clean, isolated payload passed to an individual agent.
#[derive(Debug, Clone)]
pub struct AgentPayload {
    pub system_prompt: String,
    pub task_content: String,
}

/// Normalized output returned from an agent invocation.
#[derive(Debug, Clone)]
pub struct AgentResponse {
    pub content: String,
    pub tokens_input: u32,
    pub tokens_output: u32,
}

/// Central broker managing context isolation, prompt injection, and audit recording.
#[derive(Clone)]
pub struct AgentBroker {
    pool: SqlitePool,
    registry: ProviderRegistry,
    prompts_dir: String,
}

impl AgentBroker {
    pub fn new(pool: SqlitePool, registry: ProviderRegistry, prompts_dir: String) -> Self {
        Self {
            pool,
            registry,
            prompts_dir,
        }
    }

    /// Loads the authoritative system prompt template from disk for the specified role.
    pub fn load_system_prompt(&self, role: AgentRole) -> Result<String, EngineError> {
        let filename = match role {
            AgentRole::Orchestrator => "orchestrator.md",
            AgentRole::CustomerComm => "customer_communication.md",
            AgentRole::Design => "design.md",
            AgentRole::QualityControl => "quality_control.md",
            AgentRole::Execution => "execution.md",
            AgentRole::Monitoring => "monitoring.md",
            AgentRole::CostIntelligence => "cost_intelligence.md",
        };

        let path = format!("{}/{}", self.prompts_dir, filename);
        std::fs::read_to_string(&path)
            .or_else(|_| Ok(format!("# System Prompt for {:?}", role)))
    }

    /// Computes SHA-256 hexadecimal hash of the input payload.
    pub fn compute_payload_hash(payload: &AgentPayload) -> String {
        let mut hasher = Sha256::new();
        hasher.update(payload.system_prompt.as_bytes());
        hasher.update(b"||");
        hasher.update(payload.task_content.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Checks whether an agent is enabled in the configuration.
    pub fn is_agent_enabled(&self, role: AgentRole) -> bool {
        let key = match role {
            AgentRole::Orchestrator => "orchestrator",
            AgentRole::CustomerComm => "customer_communication",
            AgentRole::Design => "design",
            AgentRole::QualityControl => "quality_control",
            AgentRole::Execution => "execution",
            AgentRole::Monitoring => "monitoring",
            AgentRole::CostIntelligence => "cost_intelligence",
        };

        self.registry
            .config()
            .agents
            .get(key)
            .map(|b| b.enabled)
            .unwrap_or(true)
    }

    /// Checks if an invocation fits within the agent's configured token budget.
    pub fn check_token_budget(&self, role: AgentRole, estimated_tokens: u32) -> Result<(), EngineError> {
        let key = match role {
            AgentRole::Orchestrator => "orchestrator",
            AgentRole::CustomerComm => "customer_communication",
            AgentRole::Design => "design",
            AgentRole::QualityControl => "quality_control",
            AgentRole::Execution => "execution",
            AgentRole::Monitoring => "monitoring",
            AgentRole::CostIntelligence => "cost_intelligence",
        };

        if let Some(binding) = self.registry.config().agents.get(key) {
            if estimated_tokens > binding.token_budget_per_run {
                return Err(EngineError::Inference(format!(
                    "Token budget exceeded for agent {:?}: estimated {} > limit {}",
                    role, estimated_tokens, binding.token_budget_per_run
                )));
            }
        }

        Ok(())
    }

    /// Dispatches an isolated invocation to an agent, recording context and audit diary.
    pub async fn dispatch(
        &self,
        session_id: &str,
        role: AgentRole,
        task_content: &str,
    ) -> Result<AgentResponse, EngineError> {
        if !self.is_agent_enabled(role) {
            return Err(EngineError::Orchestration(format!("Agent {:?} is currently disabled", role)));
        }

        let system_prompt = self.load_system_prompt(role)?;
        let payload = AgentPayload {
            system_prompt: system_prompt.clone(),
            task_content: task_content.to_string(),
        };

        let payload_hash = Self::compute_payload_hash(&payload);
        let mut sys_hasher = Sha256::new();
        sys_hasher.update(system_prompt.as_bytes());
        let sys_hash = format!("{:x}", sys_hasher.finalize());

        let context_id = Uuid::new_v4().to_string();

        let req = InferenceRequest {
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt,
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: task_content.to_string(),
                },
            ],
            temperature: Some(0.2),
            max_tokens: Some(4096),
        };

        let provider = self.registry.get_provider_for_agent(role)?;
        let provider_id = provider.provider_id().to_string();

        let actor_name = format!("{:?}", role);
        append_entry(
            &self.pool,
            session_id,
            AuditEntryType::AgentDispatch,
            &actor_name,
            &format!("Dispatched task to {:?} (hash: {})", role, &payload_hash[..8]),
            Some(&payload_hash),
        )
        .await?;

        let inf_res = match provider.chat(req.clone()).await {
            Ok(res) => res,
            Err(e) => {
                if let Ok(Some(fallback)) = self.registry.get_fallback_for_agent(role) {
                    tracing::warn!("Primary provider failed with: {:?}. Attempting fallback...", e);
                    fallback
                        .chat(req)
                        .await
                        .map_err(|fb_err| EngineError::Inference(fb_err.to_string()))?
                } else {
                    return Err(EngineError::Inference(e.to_string()));
                }
            }
        };

        let cost_estimate = (inf_res.tokens_input as f64 * 0.000003) + (inf_res.tokens_output as f64 * 0.000015);

        sqlx::query(
            r#"
            INSERT INTO agent_session_contexts (
                id, orchestrator_session_id, agent_role, inference_provider_id, model_id,
                system_prompt_hash, input_payload_hash, tokens_input, tokens_output,
                cost_usd_estimate, invoked_at, completed_at, outcome
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'Success')
            "#
        )
        .bind(&context_id)
        .bind(session_id)
        .bind(&actor_name)
        .bind(&provider_id)
        .bind(&inf_res.model)
        .bind(&sys_hash)
        .bind(&payload_hash)
        .bind(inf_res.tokens_input as i64)
        .bind(inf_res.tokens_output as i64)
        .bind(cost_estimate)
        .execute(&self.pool)
        .await
        .map_err(EngineError::Database)?;

        append_entry(
            &self.pool,
            session_id,
            AuditEntryType::AgentResponse,
            &actor_name,
            &format!("Received response from {:?} (tokens in: {}, out: {})", role, inf_res.tokens_input, inf_res.tokens_output),
            Some(&context_id),
        )
        .await?;

        Ok(AgentResponse {
            content: inf_res.content,
            tokens_input: inf_res.tokens_input,
            tokens_output: inf_res.tokens_output,
        })
    }

    /// Dispatches multi-turn follow-up interactions.
    pub async fn dispatch_with_followup(
        &self,
        session_id: &str,
        role: AgentRole,
        initial_task: &str,
        max_turns: usize,
    ) -> Result<Vec<AgentResponse>, EngineError> {
        let mut responses = Vec::new();
        let mut current_task = initial_task.to_string();

        for _ in 0..max_turns {
            let res = self.dispatch(session_id, role, &current_task).await?;
            current_task = format!("Follow-up context based on previous output: {}", res.content);
            responses.push(res);
        }

        Ok(responses)
    }

    /// Compiles aggregated token usage report per agent for a session.
    pub async fn get_token_usage_report(
        &self,
        session_id: &str,
    ) -> Result<HashMap<String, (i64, i64, f64)>, EngineError> {
        #[derive(sqlx::FromRow)]
        struct TokenRow {
            agent_role: String,
            total_in: Option<i64>,
            total_out: Option<i64>,
            total_cost: Option<f64>,
        }

        let rows: Vec<TokenRow> = sqlx::query_as(
            r#"
            SELECT agent_role,
                   SUM(tokens_input) as total_in,
                   SUM(tokens_output) as total_out,
                   SUM(cost_usd_estimate) as total_cost
            FROM agent_session_contexts
            WHERE orchestrator_session_id = ?
            GROUP BY agent_role
            "#
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(EngineError::Database)?;

        let mut map = HashMap::new();
        for r in rows {
            map.insert(
                r.agent_role,
                (
                    r.total_in.unwrap_or(0),
                    r.total_out.unwrap_or(0),
                    r.total_cost.unwrap_or(0.0),
                ),
            );
        }

        Ok(map)
    }
}
