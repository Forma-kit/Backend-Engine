// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Configuration inspection, project inference overrides, and agent prompt customization HTTP endpoints.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use secrecy::ExposeSecret;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    api::auth::ProjectMemberAuth,
    db::models::{
        AgentEffectiveConfig, AgentPromptCustomization, ProjectInferenceOverride,
        ProjectInferenceOverridePublic, ProjectRole,
    },
    error::EngineError,
    AppState,
};

/// Normalizes and validates agent role string identifiers.
pub fn normalize_agent_role(role: &str) -> Result<String, EngineError> {
    let normalized = role.trim().to_lowercase();
    match normalized.as_str() {
        "orchestrator" => Ok("orchestrator".into()),
        "customer_comm" | "customer_communication" => Ok("customer_comm".into()),
        "design" => Ok("design".into()),
        "quality_control" => Ok("quality_control".into()),
        "execution" => Ok("execution".into()),
        "monitoring" => Ok("monitoring".into()),
        "cost_intelligence" => Ok("cost_intelligence".into()),
        other => Err(EngineError::Unprocessable(format!(
            "Invalid agent role '{other}'. Supported roles: orchestrator, customer_comm, design, quality_control, execution, monitoring, cost_intelligence"
        ))),
    }
}

/// Helper converting a database `ProjectInferenceOverride` into a safe public DTO with masked key preview.
pub fn to_project_override_public(
    entry: &ProjectInferenceOverride,
    master_key: &[u8; 32],
) -> ProjectInferenceOverridePublic {
    let api_key_preview = match (&entry.api_key_encrypted, &entry.api_key_nonce) {
        (Some(enc), Some(nonce)) => {
            crate::storage::kdf::decrypt_api_key(master_key, enc, nonce)
                .ok()
                .map(|decrypted| crate::db::models::mask_api_key(decrypted.expose_secret()))
        }
        _ => None,
    };

    ProjectInferenceOverridePublic {
        id: entry.id.clone(),
        project_id: entry.project_id.clone(),
        agent_role: entry.agent_role.clone(),
        provider_tag: entry.provider_tag.clone(),
        api_base_url: entry.api_base_url.clone(),
        api_key_preview,
        model_id: entry.model_id.clone(),
        temperature: entry.temperature,
        updated_at: entry.updated_at,
    }
}

/// Request payload for creating or replacing project-level or agent-level inference override.
#[derive(Debug, Deserialize)]
pub struct SetProjectInferenceOverrideRequest {
    pub provider_tag: String,
    pub api_base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_id: Option<String>,
    pub temperature: Option<f64>,
}

/// Lists all inference overrides (project-wide and per-agent) for a project workspace.
pub async fn list_project_inference_overrides_handler(
    State(state): State<AppState>,
    _member: ProjectMemberAuth,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<ProjectInferenceOverridePublic>>, EngineError> {
    let rows = crate::db::inference::list_project_inference_overrides(state.db.pool(), &project_id).await?;
    let master_key = state.master_key.expose_secret();

    let dtos = rows
        .into_iter()
        .map(|r| to_project_override_public(&r, master_key))
        .collect();

    Ok(Json(dtos))
}

/// Sets or replaces the project-wide inference override.
pub async fn put_project_inference_override_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path(project_id): Path<String>,
    Json(payload): Json<SetProjectInferenceOverrideRequest>,
) -> Result<Json<ProjectInferenceOverridePublic>, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify project configuration".into()));
    }

    let provider_tag = payload.provider_tag.trim().to_lowercase();
    if provider_tag.is_empty() {
        return Err(EngineError::Unprocessable("provider_tag cannot be empty".into()));
    }

    if let Some(t) = payload.temperature {
        if !(0.0..=2.0).contains(&t) {
            return Err(EngineError::Unprocessable("temperature must be between 0.0 and 2.0".into()));
        }
    }

    let (api_key_encrypted, api_key_nonce) = match payload.api_key {
        Some(ref key) if !key.trim().is_empty() => {
            let (enc, nonce) = crate::storage::kdf::encrypt_api_key(
                state.master_key.expose_secret(),
                key.trim(),
            )?;
            (Some(enc), Some(nonce))
        }
        _ => (None, None),
    };

    let now = chrono::Utc::now();
    let override_entry = ProjectInferenceOverride {
        id: Uuid::new_v4().to_string(),
        project_id: project_id.clone(),
        agent_role: None,
        provider_tag,
        api_base_url: payload.api_base_url,
        api_key_encrypted,
        api_key_nonce,
        model_id: payload.model_id,
        temperature: payload.temperature,
        created_at: now,
        updated_at: now,
        updated_by_user_id: member.auth.user_id,
    };

    crate::db::inference::upsert_project_inference_override(state.db.pool(), &override_entry).await?;

    let saved = crate::db::inference::get_project_wide_inference_override(state.db.pool(), &project_id)
        .await?
        .unwrap_or(override_entry);

    Ok(Json(to_project_override_public(&saved, state.master_key.expose_secret())))
}

/// Sets or replaces an agent-role-specific inference override.
pub async fn put_agent_inference_override_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path((project_id, agent_role)): Path<(String, String)>,
    Json(payload): Json<SetProjectInferenceOverrideRequest>,
) -> Result<Json<ProjectInferenceOverridePublic>, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify project configuration".into()));
    }

    let role_norm = normalize_agent_role(&agent_role)?;

    let provider_tag = payload.provider_tag.trim().to_lowercase();
    if provider_tag.is_empty() {
        return Err(EngineError::Unprocessable("provider_tag cannot be empty".into()));
    }

    if let Some(t) = payload.temperature {
        if !(0.0..=2.0).contains(&t) {
            return Err(EngineError::Unprocessable("temperature must be between 0.0 and 2.0".into()));
        }
    }

    let (api_key_encrypted, api_key_nonce) = match payload.api_key {
        Some(ref key) if !key.trim().is_empty() => {
            let (enc, nonce) = crate::storage::kdf::encrypt_api_key(
                state.master_key.expose_secret(),
                key.trim(),
            )?;
            (Some(enc), Some(nonce))
        }
        _ => (None, None),
    };

    let now = chrono::Utc::now();
    let override_entry = ProjectInferenceOverride {
        id: Uuid::new_v4().to_string(),
        project_id: project_id.clone(),
        agent_role: Some(role_norm.clone()),
        provider_tag,
        api_base_url: payload.api_base_url,
        api_key_encrypted,
        api_key_nonce,
        model_id: payload.model_id,
        temperature: payload.temperature,
        created_at: now,
        updated_at: now,
        updated_by_user_id: member.auth.user_id,
    };

    crate::db::inference::upsert_project_inference_override(state.db.pool(), &override_entry).await?;

    let saved = crate::db::inference::get_agent_inference_override(state.db.pool(), &project_id, &role_norm)
        .await?
        .unwrap_or(override_entry);

    Ok(Json(to_project_override_public(&saved, state.master_key.expose_secret())))
}

/// Removes the project-wide inference override.
pub async fn delete_project_inference_override_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path(project_id): Path<String>,
) -> Result<StatusCode, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify project configuration".into()));
    }

    crate::db::inference::delete_project_wide_inference_override(state.db.pool(), &project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes an agent-role-specific inference override.
pub async fn delete_agent_inference_override_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path((project_id, agent_role)): Path<(String, String)>,
) -> Result<StatusCode, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify project configuration".into()));
    }

    let role_norm = normalize_agent_role(&agent_role)?;
    crate::db::inference::delete_agent_inference_override(state.db.pool(), &project_id, &role_norm).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Agent Prompt Customizations & Effective Config (User Story 2)
// ---------------------------------------------------------------------------

const ALL_AGENT_ROLES: [&str; 7] = [
    "orchestrator",
    "customer_comm",
    "design",
    "quality_control",
    "execution",
    "monitoring",
    "cost_intelligence",
];

/// Request payload for patching agent system prompt, model, or temperature.
#[derive(Debug, Deserialize)]
pub struct PatchProjectAgentConfigRequest {
    pub custom_prompt: Option<String>,
    pub model_id: Option<String>,
    pub temperature: Option<f64>,
    pub is_active: Option<bool>,
}

/// Lists effective configuration summaries for all 7 specialized agent roles in a project.
pub async fn list_project_agents_config_handler(
    State(state): State<AppState>,
    _member: ProjectMemberAuth,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<AgentEffectiveConfig>>, EngineError> {
    let pool = state.db.pool();
    let customizations = crate::db::prompts::list_agent_prompt_customizations(pool, &project_id).await?;
    let overrides = crate::db::inference::list_project_inference_overrides(pool, &project_id).await?;
    let project_override = overrides.iter().find(|o| o.agent_role.is_none());

    let mut result = Vec::with_capacity(7);

    for role_name in ALL_AGENT_ROLES {
        let custom = customizations.iter().find(|c| c.agent_role == role_name);
        let role_override = overrides.iter().find(|o| o.agent_role.as_deref() == Some(role_name));

        let effective_override = role_override.or(project_override);

        let (prompt_source, custom_prompt_preview, is_active, updated_at) = match custom {
            Some(c) if c.is_active => {
                let preview = if c.custom_prompt.len() > 100 {
                    format!("{}...", &c.custom_prompt[..100])
                } else {
                    c.custom_prompt.clone()
                };
                ("custom".to_string(), Some(preview), true, Some(c.updated_at))
            }
            _ => ("platform_default".to_string(), None, false, None),
        };

        let model_id = effective_override.and_then(|o| o.model_id.clone());
        let provider_tag = effective_override.map(|o| o.provider_tag.clone());
        let temperature = effective_override.and_then(|o| o.temperature);

        result.push(AgentEffectiveConfig {
            agent_role: role_name.to_string(),
            model_id,
            provider_tag,
            temperature,
            prompt_source,
            custom_prompt_preview,
            effective_prompt: None,
            is_active,
            updated_at,
            updated_by: None,
        });
    }

    Ok(Json(result))
}

/// Retrieves single agent detailed effective configuration including the full prompt text.
pub async fn get_project_agent_config_handler(
    State(state): State<AppState>,
    _member: ProjectMemberAuth,
    Path((project_id, agent_role)): Path<(String, String)>,
) -> Result<Json<AgentEffectiveConfig>, EngineError> {
    let pool = state.db.pool();
    let role_norm = normalize_agent_role(&agent_role)?;

    let custom = crate::db::prompts::get_agent_prompt_customization(pool, &project_id, &role_norm).await?;
    let agent_override = crate::db::inference::get_agent_inference_override(pool, &project_id, &role_norm).await?;
    let project_override = crate::db::inference::get_project_wide_inference_override(pool, &project_id).await?;
    let effective_override = agent_override.or(project_override);

    let (prompt_source, effective_prompt, is_active, updated_at, updated_by) = match custom {
        Some(c) if c.is_active => (
            "custom".to_string(),
            Some(c.custom_prompt),
            true,
            Some(c.updated_at),
            Some(c.updated_by_user_id),
        ),
        _ => {
            let default_prompt = crate::inference::load_platform_default_prompt(&role_norm)?;
            ("platform_default".to_string(), Some(default_prompt), false, None, None)
        }
    };

    let model_id = effective_override.as_ref().and_then(|o| o.model_id.clone());
    let provider_tag = effective_override.as_ref().map(|o| o.provider_tag.clone());
    let temperature = effective_override.as_ref().and_then(|o| o.temperature);

    Ok(Json(AgentEffectiveConfig {
        agent_role: role_norm,
        model_id,
        provider_tag,
        temperature,
        prompt_source,
        custom_prompt_preview: None,
        effective_prompt,
        is_active,
        updated_at,
        updated_by,
    }))
}

/// Updates system prompt customization, model ID, or temperature for a project agent.
pub async fn patch_project_agent_config_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path((project_id, agent_role)): Path<(String, String)>,
    Json(payload): Json<PatchProjectAgentConfigRequest>,
) -> Result<Json<AgentEffectiveConfig>, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify agent configuration".into()));
    }

    let role_norm = normalize_agent_role(&agent_role)?;
    let pool = state.db.pool();

    // 1. Validate prompt length if provided (max 64 KiB / 65536 bytes)
    if let Some(ref prompt) = payload.custom_prompt {
        if prompt.len() > 65536 {
            return Err(EngineError::Unprocessable(
                "System prompt exceeds maximum allowed size of 65536 characters (64 KiB)".into(),
            ));
        }
    }

    // 2. Validate temperature
    if let Some(t) = payload.temperature {
        if !(0.0..=2.0).contains(&t) {
            return Err(EngineError::Unprocessable("temperature must be between 0.0 and 2.0".into()));
        }
    }

    let now = chrono::Utc::now();

    // 3. Upsert prompt customization if prompt or is_active provided
    if payload.custom_prompt.is_some() || payload.is_active.is_some() {
        let existing_prompt = crate::db::prompts::get_agent_prompt_customization(pool, &project_id, &role_norm).await?;
        let prompt_text = payload
            .custom_prompt
            .or_else(|| existing_prompt.as_ref().map(|p| p.custom_prompt.clone()))
            .unwrap_or_default();

        let is_active = payload
            .is_active
            .unwrap_or_else(|| existing_prompt.as_ref().map(|p| p.is_active).unwrap_or(true));

        let customization = AgentPromptCustomization {
            id: existing_prompt.as_ref().map(|p| p.id.clone()).unwrap_or_else(|| Uuid::new_v4().to_string()),
            project_id: project_id.clone(),
            agent_role: role_norm.clone(),
            custom_prompt: prompt_text,
            is_active,
            updated_at: now,
            updated_by_user_id: member.auth.user_id.clone(),
        };

        crate::db::prompts::upsert_agent_prompt_customization(pool, &customization).await?;
    }

    // 4. Upsert model/temperature overrides if provided
    if payload.model_id.is_some() || payload.temperature.is_some() {
        let existing_override = crate::db::inference::get_agent_inference_override(pool, &project_id, &role_norm).await?;
        let project_override = crate::db::inference::get_project_wide_inference_override(pool, &project_id).await?;

        let provider_tag = existing_override
            .as_ref()
            .map(|o| o.provider_tag.clone())
            .or_else(|| project_override.as_ref().map(|o| o.provider_tag.clone()))
            .unwrap_or_else(|| "openai".to_string());

        let model_id = payload
            .model_id
            .or_else(|| existing_override.as_ref().and_then(|o| o.model_id.clone()));

        let temperature = payload
            .temperature
            .or_else(|| existing_override.as_ref().and_then(|o| o.temperature));

        let override_entry = ProjectInferenceOverride {
            id: existing_override.as_ref().map(|o| o.id.clone()).unwrap_or_else(|| Uuid::new_v4().to_string()),
            project_id: project_id.clone(),
            agent_role: Some(role_norm.clone()),
            provider_tag,
            api_base_url: existing_override.as_ref().and_then(|o| o.api_base_url.clone()),
            api_key_encrypted: existing_override.as_ref().and_then(|o| o.api_key_encrypted.clone()),
            api_key_nonce: existing_override.as_ref().and_then(|o| o.api_key_nonce.clone()),
            model_id,
            temperature,
            created_at: existing_override.as_ref().map(|o| o.created_at).unwrap_or(now),
            updated_at: now,
            updated_by_user_id: member.auth.user_id.clone(),
        };

        crate::db::inference::upsert_project_inference_override(pool, &override_entry).await?;
    }

    // Return effective agent config
    let updated_custom = crate::db::prompts::get_agent_prompt_customization(pool, &project_id, &role_norm).await?;
    let updated_override = crate::db::inference::get_agent_inference_override(pool, &project_id, &role_norm).await?;

    let (prompt_source, effective_prompt, is_active) = match updated_custom {
        Some(c) if c.is_active => ("custom".to_string(), Some(c.custom_prompt), true),
        _ => {
            let def = crate::inference::load_platform_default_prompt(&role_norm)?;
            ("platform_default".to_string(), Some(def), false)
        }
    };

    Ok(Json(AgentEffectiveConfig {
        agent_role: role_norm,
        model_id: updated_override.as_ref().and_then(|o| o.model_id.clone()),
        provider_tag: updated_override.as_ref().map(|o| o.provider_tag.clone()),
        temperature: updated_override.as_ref().and_then(|o| o.temperature),
        prompt_source,
        custom_prompt_preview: None,
        effective_prompt,
        is_active,
        updated_at: Some(now),
        updated_by: Some(member.auth.username),
    }))
}

/// Resets agent prompt to platform filesystem default (deactivates custom prompt).
pub async fn delete_project_agent_prompt_handler(
    State(state): State<AppState>,
    member: ProjectMemberAuth,
    Path((project_id, agent_role)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, EngineError> {
    if member.role == ProjectRole::Guest {
        return Err(EngineError::Forbidden("Guests cannot modify agent configuration".into()));
    }

    let role_norm = normalize_agent_role(&agent_role)?;
    crate::db::prompts::delete_agent_prompt_customization(state.db.pool(), &project_id, &role_norm).await?;

    Ok(Json(serde_json::json!({
        "status": "reset",
        "agent_role": role_norm,
        "prompt_source": "platform_default"
    })))
}
