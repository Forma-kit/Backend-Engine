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

/// Fully resolved runtime inference configuration for an agent dispatch.
#[derive(Debug, Clone)]
pub struct ResolvedInferenceConfig {
    pub provider_tag: String,
    pub driver: String,
    pub api_base_url: Option<String>,
    pub api_key: Option<secrecy::Secret<String>>,
    pub api_version: Option<String>,
    pub model_id: String,
    pub temperature: Option<f64>,
    pub source: String,
}

/// Resolves inference configuration and credentials using the dynamic 3-tier cascade:
/// 1. Agent-level project override
/// 2. Project-level project override
/// 3. Platform global provider
/// 4. TOML configuration fallback
///
/// # Errors
/// Returns `EngineError::Inference` if no provider can be resolved.
pub async fn resolve_credentials_for_dispatch(
    pool: &sqlx::SqlitePool,
    master_key: &[u8; 32],
    project_id: Option<&str>,
    role: AgentRole,
) -> Result<ResolvedInferenceConfig, EngineError> {
    let role_key = match role {
        AgentRole::Orchestrator => "orchestrator",
        AgentRole::CustomerComm => "customer_comm",
        AgentRole::Design => "design",
        AgentRole::QualityControl => "quality_control",
        AgentRole::Execution => "execution",
        AgentRole::Monitoring => "monitoring",
        AgentRole::CostIntelligence => "cost_intelligence",
    };

    if let Some(pid) = project_id {
        // Tier 1: Agent-role specific project override
        let agent_override = crate::db::inference::get_agent_inference_override(pool, pid, role_key).await?;
        if let Some(ov) = agent_override {
            return build_resolved_from_override(pool, master_key, ov, "agent_override").await;
        }

        // Alias check for customer_communication
        if role == AgentRole::CustomerComm {
            if let Some(ov) = crate::db::inference::get_agent_inference_override(pool, pid, "customer_communication").await? {
                return build_resolved_from_override(pool, master_key, ov, "agent_override").await;
            }
        }

        // Tier 2: Project-wide override (agent_role IS NULL)
        let project_override = crate::db::inference::get_project_wide_inference_override(pool, pid).await?;
        if let Some(ov) = project_override {
            return build_resolved_from_override(pool, master_key, ov, "project_override").await;
        }
    }

    // Tier 3: Global platform providers (first enabled provider or default)
    let global_providers = crate::db::inference::list_global_providers(pool).await?;
    if let Some(gp) = global_providers.into_iter().find(|p| p.is_enabled) {
        let api_key = match (&gp.api_key_encrypted, &gp.api_key_nonce) {
            (Some(enc), Some(nonce)) => {
                crate::storage::kdf::decrypt_api_key(master_key, enc, nonce).ok()
            }
            _ => None,
        };

        let model_id = gp.default_model_id.unwrap_or_else(|| "default-model".to_string());

        return Ok(ResolvedInferenceConfig {
            provider_tag: gp.provider_tag,
            driver: gp.driver,
            api_base_url: gp.api_base_url,
            api_key,
            api_version: gp.api_version,
            model_id,
            temperature: None,
            source: "global_default".to_string(),
        });
    }

    // Tier 4: Filesystem TOML configuration fallback
    let toml_path = "config/inference.toml";
    if let Ok(toml_cfg) = crate::inference::config::load_inference_config(toml_path) {
        let agent_key = match role {
            AgentRole::CustomerComm => "customer_communication",
            _ => role_key,
        };
        if let Some(agent_binding) = toml_cfg.agents.get(agent_key) {
            if agent_binding.enabled {
                if let Some(profile) = toml_cfg.profiles.get(&agent_binding.profile) {
                    if let Some(pdef) = toml_cfg.providers.get(&profile.provider) {
                        if pdef.enabled {
                            let api_key = pdef
                                .api_key_env
                                .as_ref()
                                .and_then(|env_var| std::env::var(env_var).ok())
                                .map(secrecy::Secret::new);

                            return Ok(ResolvedInferenceConfig {
                                provider_tag: profile.provider.clone(),
                                driver: pdef.driver.clone(),
                                api_base_url: pdef.api_base.clone(),
                                api_key,
                                api_version: pdef.api_version.clone(),
                                model_id: profile.model.clone(),
                                temperature: profile.temperature.map(|t| t as f64),
                                source: "toml_fallback".to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Tier 5: Error
    Err(EngineError::Inference("No inference credentials configured".into()))
}

async fn build_resolved_from_override(
    pool: &sqlx::SqlitePool,
    master_key: &[u8; 32],
    ov: crate::db::models::ProjectInferenceOverride,
    source: &str,
) -> Result<ResolvedInferenceConfig, EngineError> {
    let global_match = crate::db::inference::get_global_provider_by_tag(pool, &ov.provider_tag).await?;

    let api_key = match (&ov.api_key_encrypted, &ov.api_key_nonce) {
        (Some(enc), Some(nonce)) => {
            crate::storage::kdf::decrypt_api_key(master_key, enc, nonce).ok()
        }
        _ => {
            global_match.as_ref().and_then(|g| {
                match (&g.api_key_encrypted, &g.api_key_nonce) {
                    (Some(enc), Some(nonce)) => {
                        crate::storage::kdf::decrypt_api_key(master_key, enc, nonce).ok()
                    }
                    _ => None,
                }
            })
        }
    };

    let driver = global_match
        .as_ref()
        .map(|g| g.driver.clone())
        .unwrap_or_else(|| ov.provider_tag.clone());

    let api_base_url = ov.api_base_url.or_else(|| global_match.as_ref().and_then(|g| g.api_base_url.clone()));
    let api_version = global_match.as_ref().and_then(|g| g.api_version.clone());
    let model_id = ov.model_id
        .or_else(|| global_match.as_ref().and_then(|g| g.default_model_id.clone()))
        .unwrap_or_else(|| "default-model".to_string());

    Ok(ResolvedInferenceConfig {
        provider_tag: ov.provider_tag,
        driver,
        api_base_url,
        api_key,
        api_version,
        model_id,
        temperature: ov.temperature,
        source: source.to_string(),
    })
}

