// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Provider trait abstractions and data structures for generic inference.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Message structure for conversational LLM requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// Request payload sent to an inference provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceRequest {
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

/// Normalized response returned by an inference provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceResponse {
    pub content: String,
    pub tokens_input: u32,
    pub tokens_output: u32,
    pub model: String,
}

/// Specific failure modes in LLM inference operations.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("Rate limit exceeded: {0}")]
    RateLimit(String),

    #[error("Inference request timed out: {0}")]
    Timeout(String),

    #[error("Authentication failed: {0}")]
    AuthFailure(String),

    #[error("Context length overflow: {0}")]
    ContextOverflow(String),

    #[error("Network error: {0}")]
    NetworkError(String),

    #[error("Failed to parse provider response: {0}")]
    ParseError(String),

    #[error("Provider unavailable: {0}")]
    Unavailable(String),
}

/// Pluggable asynchronous inference provider interface.
#[async_trait]
pub trait InferenceProvider: Send + Sync {
    /// Executes a chat completion against the underlying LLM driver.
    async fn chat(&self, request: InferenceRequest) -> Result<InferenceResponse, ProviderError>;

    /// Returns the provider identifier name.
    fn provider_id(&self) -> &str;
}
