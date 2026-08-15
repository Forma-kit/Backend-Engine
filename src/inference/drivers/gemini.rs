// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Google Gemini generateContent native driver.

use async_trait::async_trait;
use serde_json::json;
use crate::inference::provider::{
    InferenceProvider, InferenceRequest, InferenceResponse, ProviderError,
};

pub struct GeminiDriver {
    client: reqwest::Client,
    api_base: String,
    api_key: String,
    model: String,
    provider_name: String,
}

impl GeminiDriver {
    pub fn new(
        api_base: Option<String>,
        api_key: Option<String>,
        model: String,
        provider_name: String,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_base: api_base.unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string()),
            api_key: api_key.unwrap_or_default(),
            model,
            provider_name,
        }
    }
}

#[async_trait]
impl InferenceProvider for GeminiDriver {
    async fn chat(&self, request: InferenceRequest) -> Result<InferenceResponse, ProviderError> {
        let url = format!(
            "{}/v1beta/models/{}:generateContent?key={}",
            self.api_base.trim_end_matches('/'),
            self.model,
            self.api_key
        );

        let mut system_text = String::new();
        let mut contents = Vec::new();

        for msg in request.messages {
            if msg.role == "system" {
                if !system_text.is_empty() {
                    system_text.push_str("\n\n");
                }
                system_text.push_str(&msg.content);
            } else {
                let role = if msg.role == "assistant" { "model" } else { "user" };
                contents.push(json!({
                    "role": role,
                    "parts": [{ "text": msg.content }]
                }));
            }
        }

        let mut body = json!({
            "contents": contents,
        });

        if !system_text.is_empty() {
            body["systemInstruction"] = json!({
                "parts": [{ "text": system_text }]
            });
        }

        if let Some(t) = request.temperature {
            body["generationConfig"] = json!({ "temperature": t });
        }

        let resp = self
            .client
            .post(&url)
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| ProviderError::NetworkError(e.to_string()))?;

        let status = resp.status();
        if status.as_u16() == 429 {
            return Err(ProviderError::RateLimit("Gemini rate limit exceeded".into()));
        }
        if status.as_u16() == 400 || status.as_u16() == 403 {
            return Err(ProviderError::AuthFailure("Invalid Gemini API key or request".into()));
        }

        let res_json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::ParseError(e.to_string()))?;

        let content = res_json["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let tokens_input = res_json["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0) as u32;
        let tokens_output = res_json["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0) as u32;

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
