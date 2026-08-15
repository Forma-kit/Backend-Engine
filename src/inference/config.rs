// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! TOML configuration loader and schema validation for multi-provider inference.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::error::EngineError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalInferenceConfig {
    #[serde(default = "default_retry_count")]
    pub default_retry_count: u32,
    #[serde(default = "default_timeout")]
    pub default_timeout_seconds: u64,
    #[serde(default = "default_true")]
    pub enable_cost_tracking: bool,
}

fn default_retry_count() -> u32 { 3 }
fn default_timeout() -> u64 { 60 }
fn default_true() -> bool { true }

impl Default for GlobalInferenceConfig {
    fn default() -> Self {
        Self {
            default_retry_count: 3,
            default_timeout_seconds: 60,
            enable_cost_tracking: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDef {
    pub driver: String,
    pub api_base: Option<String>,
    pub api_key_env: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub extra_headers: HashMap<String, String>,
    pub api_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    pub provider: String,
    pub model: String,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub cost_per_1k_input_usd: f64,
    #[serde(default)]
    pub cost_per_1k_output_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentBinding {
    pub profile: String,
    pub fallback_profile: Option<String>,
    #[serde(default = "default_token_budget")]
    pub token_budget_per_run: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub system_prompt_path: Option<String>,
}

fn default_token_budget() -> u32 { 16384 }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InferenceConfigFile {
    #[serde(default)]
    pub global: GlobalInferenceConfig,
    #[serde(default)]
    pub providers: HashMap<String, ProviderDef>,
    #[serde(default)]
    pub profiles: HashMap<String, ModelProfile>,
    #[serde(default)]
    pub agents: HashMap<String, AgentBinding>,
}

/// Loads and parses the inference configuration TOML file.
pub fn load_inference_config(path: &str) -> Result<InferenceConfigFile, EngineError> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| EngineError::Config(format!("Failed to read inference config file {path}: {e}")))?;

    let config: InferenceConfigFile = toml::from_str(&content)
        .map_err(|e| EngineError::Config(format!("Failed to parse inference TOML: {e}")))?;

    validate_config(&config)?;
    Ok(config)
}

/// Validates referential integrity and configuration constraints.
pub fn validate_config(config: &InferenceConfigFile) -> Result<(), EngineError> {
    // 1. Validate all profile references point to valid, defined providers
    for (profile_name, profile) in &config.profiles {
        if !config.providers.contains_key(&profile.provider) {
            return Err(EngineError::Config(format!(
                "Profile '{}' references non-existent provider '{}'",
                profile_name, profile.provider
            )));
        }
    }

    // 2. Validate all agent bindings point to defined profiles
    for (agent_name, binding) in &config.agents {
        if !config.profiles.contains_key(&binding.profile) {
            return Err(EngineError::Config(format!(
                "Agent '{}' references non-existent profile '{}'",
                agent_name, binding.profile
            )));
        }

        if let Some(ref fallback) = binding.fallback_profile {
            if !config.profiles.contains_key(fallback) {
                return Err(EngineError::Config(format!(
                    "Agent '{}' references non-existent fallback profile '{}'",
                    agent_name, fallback
                )));
            }
        }
    }

    Ok(())
}
