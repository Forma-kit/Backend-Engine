// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Inference provider and model profile registry with fallback logic.

use std::{collections::HashMap, sync::Arc};
use crate::{
    db::models::AgentRole,
    error::EngineError,
    inference::{
        config::InferenceConfigFile,
        drivers::{
            anthropic::AnthropicDriver, gemini::GeminiDriver, generic_http::GenericHttpDriver,
            openai::OpenAiDriver,
        },
        provider::InferenceProvider,
    },
};

/// Thread-safe registry maintaining instantiated inference providers and agent mappings.
#[derive(Clone)]
pub struct ProviderRegistry {
    providers: Arc<HashMap<String, Box<dyn InferenceProvider>>>,
    config: InferenceConfigFile,
}

impl ProviderRegistry {
    /// Builds the registry from a validated configuration structure.
    pub fn from_config(config: InferenceConfigFile) -> Result<Self, EngineError> {
        let mut map: HashMap<String, Box<dyn InferenceProvider>> = HashMap::new();

        for (provider_id, pdef) in &config.providers {
            if !pdef.enabled {
                continue;
            }

            let api_key = pdef
                .api_key_env
                .as_ref()
                .and_then(|env_var| std::env::var(env_var).ok());

            // Default model name placeholder if profile specifies model per request
            let default_model = "default".to_string();

            let provider: Box<dyn InferenceProvider> = match pdef.driver.as_str() {
                "openai" => Box::new(OpenAiDriver::new(
                    pdef.api_base.clone(),
                    api_key,
                    default_model,
                    provider_id.clone(),
                )),
                "anthropic" => Box::new(AnthropicDriver::new(
                    pdef.api_base.clone(),
                    api_key,
                    pdef.api_version.clone(),
                    default_model,
                    provider_id.clone(),
                )),
                "gemini" => Box::new(GeminiDriver::new(
                    pdef.api_base.clone(),
                    api_key,
                    default_model,
                    provider_id.clone(),
                )),
                "generic_http" => Box::new(GenericHttpDriver::new(
                    pdef.api_base.clone().unwrap_or_default(),
                    api_key,
                    default_model,
                    provider_id.clone(),
                )),
                other => {
                    return Err(EngineError::Config(format!(
                        "Unknown driver '{}' for provider '{}'",
                        other, provider_id
                    )));
                }
            };

            map.insert(provider_id.clone(), provider);
        }

        Ok(Self {
            providers: Arc::new(map),
            config,
        })
    }

    fn role_to_key(role: AgentRole) -> &'static str {
        match role {
            AgentRole::Orchestrator => "orchestrator",
            AgentRole::CustomerComm => "customer_communication",
            AgentRole::Design => "design",
            AgentRole::QualityControl => "quality_control",
            AgentRole::Execution => "execution",
            AgentRole::Monitoring => "monitoring",
            AgentRole::CostIntelligence => "cost_intelligence",
        }
    }

    /// Resolves the primary inference provider for a given agent role.
    pub fn get_provider_for_agent(&self, role: AgentRole) -> Result<&dyn InferenceProvider, EngineError> {
        let key = Self::role_to_key(role);
        let binding = self.config.agents.get(key).ok_or_else(|| {
            EngineError::Inference(format!("No agent binding found for '{key}'"))
        })?;

        if !binding.enabled {
            return Err(EngineError::Inference(format!("Agent '{key}' is disabled")));
        }

        let profile = self.config.profiles.get(&binding.profile).ok_or_else(|| {
            EngineError::Inference(format!("Profile '{}' not found", binding.profile))
        })?;

        self.providers
            .get(&profile.provider)
            .map(|p| p.as_ref())
            .ok_or_else(|| {
                EngineError::Inference(format!("Provider '{}' not active", profile.provider))
            })
    }

    /// Resolves the optional fallback inference provider for a given agent role.
    pub fn get_fallback_for_agent(
        &self,
        role: AgentRole,
    ) -> Result<Option<&dyn InferenceProvider>, EngineError> {
        let key = Self::role_to_key(role);
        let binding = match self.config.agents.get(key) {
            Some(b) => b,
            None => return Ok(None),
        };

        if let Some(ref fallback_name) = binding.fallback_profile {
            let profile = self.config.profiles.get(fallback_name).ok_or_else(|| {
                EngineError::Inference(format!("Fallback profile '{fallback_name}' not found"))
            })?;

            let provider = self
                .providers
                .get(&profile.provider)
                .map(|p| p.as_ref())
                .ok_or_else(|| {
                    EngineError::Inference(format!("Fallback provider '{}' not active", profile.provider))
                })?;

            Ok(Some(provider))
        } else {
            Ok(None)
        }
    }

    /// Access underlying configuration.
    pub fn config(&self) -> &InferenceConfigFile {
        &self.config
    }
}
