// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Unified engine error types for FORMA.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use thiserror::Error;

/// Top-level error enum encompassing all engine subsystem failures.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Crypto error: {0}")]
    Crypto(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Inference error: {0}")]
    Inference(String),

    #[error("Orchestration error: {0}")]
    Orchestration(String),

    #[error("Sandbox error: {0}")]
    Sandbox(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("Authentication error: {0}")]
    Auth(String),

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Unprocessable entity: {0}")]
    Unprocessable(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Resource not found: {0}")]
    NotFound(String),

    #[error("Conflict / lock error: {0}")]
    Conflict(String),
}

impl From<aes_gcm::Error> for EngineError {
    fn from(err: aes_gcm::Error) -> Self {
        EngineError::Crypto(format!("AES-GCM encryption failure: {err}"))
    }
}

#[derive(Serialize)]
struct ErrorResponseBody {
    error: String,
    detail: String,
}

impl IntoResponse for EngineError {
    fn into_response(self) -> Response {
        let (status, err_code) = match &self {
            EngineError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            EngineError::Auth(_) => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            EngineError::Forbidden(_) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            EngineError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            EngineError::Unprocessable(_) => (StatusCode::UNPROCESSABLE_ENTITY, "UNPROCESSABLE_ENTITY"),
            EngineError::Config(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            EngineError::Api(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            EngineError::Orchestration(_) => (StatusCode::UNPROCESSABLE_ENTITY, "ORCHESTRATION_ERROR"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR"),
        };

        let body = Json(ErrorResponseBody {
            error: err_code.to_string(),
            detail: self.to_string(),
        });

        (status, body).into_response()
    }
}
