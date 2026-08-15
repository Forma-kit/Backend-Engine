// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! OpenAI-compatible wire format driver.

use async_trait::async_trait;
use serde_json::json;
use crate::inference::provider::{
    InferenceProvider, InferenceRequest, InferenceResponse, ProviderError,
};

pub struct OpenAiDriver {
    client: reqwest::Client,
    api_base: String,
    api_key: String,
    model: String,
    provider_name: String,
}

impl OpenAiDriver {
    pub fn new(
        api_base: Option<String>,
        api_key: Option<String>,
        model: String,
        provider_name: String,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_base: api_base.unwrap_or_else(|| "https://api.openai.com/v1".to_string()),
            api_key: api_key.unwrap_or_default(),
            model,
            provider_name,
        }
    }
}

#[async_trait]
impl InferenceProvider for OpenAiDriver {
    async fn chat(&self, request: InferenceRequest) -> Result<InferenceResponse, ProviderError> {
        let url = format!("{}/chat/completions", self.api_base.trim_end_matches('/'));

        let messages_json: Vec<serde_json::Value> = request
            .messages
            .into_iter()
            .map(|m| json!({ "role": m.role, "content": m.content }))
            .collect();

        let mut body = json!({
            "model": self.model,
            "messages": messages_json,
        });

        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(m) = request.max_tokens {
            body["max_tokens"] = json!(m);
        }

        let resp = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await
            .map_err(|e| ProviderError::NetworkError(e.to_string()))?;

        let status = resp.status();
        if status.as_u16() == 429 {
            return Err(ProviderError::RateLimit("OpenAI rate limit hit".into()));
        }
        if status.as_u16() == 401 {
            return Err(ProviderError::AuthFailure("Invalid OpenAI API key".into()));
        }

        let res_json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::ParseError(e.to_string()))?;

        let content = res_json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let tokens_input = res_json["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
        let tokens_output = res_json["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;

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
