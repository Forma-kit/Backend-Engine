// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Configuration inspection and runtime hot-patching HTTP endpoints.

use axum::{extract::Path, Json};
use serde::Deserialize;
use crate::{
    api::auth::AuthUser,
    error::EngineError,
    inference::config::{load_inference_config, AgentBinding, ProviderDef},
};

#[derive(Debug, Deserialize)]
pub struct PatchAgentConfigRequest {
    pub profile: Option<String>,
    pub fallback_profile: Option<String>,
    pub token_budget_per_run: Option<u32>,
    pub enabled: Option<bool>,
}

/// Lists all configured LLM inference providers.
pub async fn list_providers_handler(
    _auth: AuthUser,
) -> Result<Json<std::collections::HashMap<String, ProviderDef>>, EngineError> {
    let cfg = load_inference_config("config/inference.toml")
        .unwrap_or_default();
    Ok(Json(cfg.providers))
}

/// Lists configuration and binding status for all 7 specialized agents.
pub async fn list_agents_config_handler(
    _auth: AuthUser,
) -> Result<Json<std::collections::HashMap<String, AgentBinding>>, EngineError> {
    let cfg = load_inference_config("config/inference.toml")
        .unwrap_or_default();
    Ok(Json(cfg.agents))
}

/// Hot-updates an agent's binding, enabled state, or token budget.
pub async fn patch_agent_config_handler(
    _auth: AuthUser,
    Path(agent_role): Path<String>,
    Json(payload): Json<PatchAgentConfigRequest>,
) -> Result<Json<serde_json::Value>, EngineError> {
    let path = "config/inference.toml";
    let mut cfg = load_inference_config(path).unwrap_or_default();

    let updated_binding = if let Some(binding) = cfg.agents.get_mut(&agent_role) {
        if let Some(p) = payload.profile {
            binding.profile = p;
        }
        if let Some(fb) = payload.fallback_profile {
            binding.fallback_profile = Some(fb);
        }
        if let Some(tb) = payload.token_budget_per_run {
            binding.token_budget_per_run = tb;
        }
        if let Some(en) = payload.enabled {
            binding.enabled = en;
        }
        binding.clone()
    } else {
        return Err(EngineError::NotFound(format!("Agent '{agent_role}' not found in configuration")));
    };

    let toml_str = toml::to_string_pretty(&cfg)
        .map_err(|e| EngineError::Config(e.to_string()))?;
    let _ = std::fs::write(path, toml_str);

    Ok(Json(serde_json::json!({
        "status": "updated",
        "agent": agent_role,
        "binding": updated_binding
    })))
}
