// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Generic LLM inference provider layer.

pub mod config;
pub mod drivers;
pub mod provider;
pub mod registry;

use crate::error::EngineError;

/// Loads the platform default system prompt template for a given agent role from the filesystem.
///
/// Looks for `config/prompts/<role>.md` or aliases like `customer_communication.md` / `customer_comm.md`.
pub fn load_platform_default_prompt(role: &str) -> Result<String, EngineError> {
    let filename = match role.trim().to_lowercase().as_str() {
        "customer_comm" => "customer_comm.md",
        "orchestrator" => "orchestrator.md",
        "design" => "design.md",
        "quality_control" => "quality_control.md",
        "execution" => "execution.md",
        "monitoring" => "monitoring.md",
        "cost_intelligence" => "cost_intelligence.md",
        other => return Err(EngineError::NotFound(format!("Unknown agent role '{other}'"))),
    };

    let path = std::path::Path::new("config/prompts").join(filename);
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            return Ok(content);
        }
    }

    // Embedded fallback defaults
    let fallback = match role.trim().to_lowercase().as_str() {
        "orchestrator" => "# Orchestrator Agent System Prompt\nYou are the Orchestrator Agent for FORMA.",
        "customer_comm" => "# Customer Communication Agent System Prompt\nYou are the Customer Communication Agent for FORMA.",
        "design" => "# Design Agent System Prompt\nYou are the Design Agent for FORMA.",
        "quality_control" => "# Quality Control Agent System Prompt\nYou are the Quality Control Agent for FORMA.",
        "execution" => "# Execution Agent System Prompt\nYou are the Execution Agent for FORMA.",
        "monitoring" => "# Monitoring Agent System Prompt\nYou are the Monitoring Agent for FORMA.",
        "cost_intelligence" => "# Cost Intelligence Agent System Prompt\nYou are the Cost Intelligence Agent for FORMA.",
        _ => "# Agent Prompt\nYou are a specialized FORMA agent.",
    };

    Ok(fallback.to_string())
}
