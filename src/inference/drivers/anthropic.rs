// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Anthropic Messages API native driver.

use async_trait::async_trait;
use serde_json::json;
use crate::inference::provider::{
    InferenceProvider, InferenceRequest, InferenceResponse, ProviderError,
};

pub struct AnthropicDriver {
    client: reqwest::Client,
    api_base: String,
    api_key: String,
    api_version: String,
    model: String,
    provider_name: String,
}

impl AnthropicDriver {
    pub fn new(
        api_base: Option<String>,
        api_key: Option<String>,
        api_version: Option<String>,
        model: String,
        provider_name: String,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_base: api_base.unwrap_or_else(|| "https://api.anthropic.com".to_string()),
            api_key: api_key.unwrap_or_default(),
            api_version: api_version.unwrap_or_else(|| "2023-06-01".to_string()),
            model,
            provider_name,
        }
    }
}

#[async_trait]
impl InferenceProvider for AnthropicDriver {
    async fn chat(&self, request: InferenceRequest) -> Result<InferenceResponse, ProviderError> {
        let url = format!("{}/v1/messages", self.api_base.trim_end_matches('/'));

        let mut system_prompt = String::new();
        let mut messages = Vec::new();

        for msg in request.messages {
            if msg.role == "system" {
                if !system_prompt.is_empty() {
                    system_prompt.push_str("\n\n");
                }
                system_prompt.push_str(&msg.content);
            } else {
                let role = if msg.role == "assistant" { "assistant" } else { "user" };
                messages.push(json!({ "role": role, "content": msg.content }));
            }
        }

        let mut body = json!({
            "model": self.model,
            "messages": messages,
            "max_tokens": request.max_tokens.unwrap_or(4096),
        });

        if !system_prompt.is_empty() {
            body["system"] = json!(system_prompt);
        }
        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }

        let resp = self
            .client
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", &self.api_version)
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| ProviderError::NetworkError(e.to_string()))?;

        let status = resp.status();
        if status.as_u16() == 429 {
            return Err(ProviderError::RateLimit("Anthropic rate limit exceeded".into()));
        }
        if status.as_u16() == 401 {
            return Err(ProviderError::AuthFailure("Invalid Anthropic API key".into()));
        }

        let res_json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::ParseError(e.to_string()))?;

        let content = res_json["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let tokens_input = res_json["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32;
        let tokens_output = res_json["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32;

        Ok(InferenceResponse {
            content,
            tokens_input,
            tokens_output,
            model: self.model.clone(),
        })
    }

    fn provider_id(&self) -> &str {
        &self.provider_name
    }
}
