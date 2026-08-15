// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Configurable generic HTTP template driver for custom or self-hosted LLM endpoints.

use async_trait::async_trait;
use serde_json::json;
use crate::inference::provider::{
    InferenceProvider, InferenceRequest, InferenceResponse, ProviderError,
};

pub struct GenericHttpDriver {
    client: reqwest::Client,
    api_base: String,
    api_key: Option<String>,
    model: String,
    provider_name: String,
}

impl GenericHttpDriver {
    pub fn new(
        api_base: String,
        api_key: Option<String>,
        model: String,
        provider_name: String,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_base,
            api_key,
            model,
            provider_name,
        }
    }
}

#[async_trait]
impl InferenceProvider for GenericHttpDriver {
    async fn chat(&self, request: InferenceRequest) -> Result<InferenceResponse, ProviderError> {
        let url = self.api_base.clone();

        let mut req = self.client.post(&url).header("content-type", "application/json");

        if let Some(ref key) = self.api_key {
            req = req.header("authorization", format!("Bearer {}", key));
        }

        let body = json!({
            "model": self.model,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.7),
        });

        let resp = req
            .json(&body)
            .send()
            .await
            .map_err(|e| ProviderError::NetworkError(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(ProviderError::Unavailable(format!(
                "HTTP error: {}",
                resp.status()
            )));
        }

        let res_json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::ParseError(e.to_string()))?;

        let content = if let Some(c) = res_json["choices"][0]["message"]["content"].as_str() {
            c.to_string()
        } else if let Some(t) = res_json["text"].as_str() {
            t.to_string()
        } else if let Some(r) = res_json["response"].as_str() {
            r.to_string()
        } else {
            res_json.to_string()
        };

        Ok(InferenceResponse {
            content,
            tokens_input: 0,
            tokens_output: 0,
            model: self.model.clone(),
        })
    }

    fn provider_id(&self) -> &str {
        &self.provider_name
    }
}
