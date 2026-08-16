// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Axum Router assembly, CORS policy enforcement, and request routing middleware pipeline.

use axum::{
    http::{header, HeaderValue, Method},
    routing::{delete, get, patch, post},
    Json, Router,
};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::{
    api::{
        audit::get_deployment_audit_handler,
        auth::{login, logout},
        config::{list_agents_config_handler, list_providers_handler, patch_agent_config_handler},
        deployments::{
            approve_deployment_handler, create_deployment_handler, get_deployment_handler,
            get_token_usage_handler, list_deployments_handler, reject_deployment_handler,
        },
        projects::{create_project_handler, delete_project_handler, list_projects_handler},
        vault::{delete_vault_secret_handler, list_vault_secrets_handler, store_vault_secret_handler},
        ws::ws_session_handler,
    },
    AppState,
};

/// Builds the complete Axum application router with restrictive CORS and telemetry middleware.
///
/// # Parameters
/// - `state`: Initialized application state with DB pool, config, KEK cache, and token secrets.
///
/// # Returns
/// Fully configured Axum `Router` instance.
///
/// # Example
/// ```rust,no_run
/// # use backend_engine::{create_router, AppState, EngineConfig};
/// # async fn doc() -> Result<(), Box<dyn std::error::Error>> {
/// let config = EngineConfig::default();
/// let state = AppState::new(config).await?;
/// let app = create_router(state);
/// # Ok(())
/// # }
/// ```
pub fn create_router(state: AppState) -> Router {
    let origins: Vec<HeaderValue> = state
        .config
        .server
        .cors_allowed_origins
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();

    let cors = if origins.is_empty() {
        CorsLayer::new()
            .allow_origin([
                "http://localhost:3000".parse().unwrap(),
                "http://localhost:5173".parse().unwrap(),
            ])
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
            .allow_credentials(true)
    } else {
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
            .allow_credentials(true)
    };

    Router::new()
        // Health endpoint
        .route("/api/v1/health", get(health_handler))
        // Auth routes
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        // Project Workspace routes
        .route("/api/v1/projects", get(list_projects_handler).post(create_project_handler))
        .route("/api/v1/projects/:project_id", delete(delete_project_handler))
        // Secret Vault routes
        .route("/api/v1/vault", get(list_vault_secrets_handler).post(store_vault_secret_handler))
        .route("/api/v1/vault/:entry_id", delete(delete_vault_secret_handler))
        // Deployment Lifecycle routes
        .route("/api/v1/deployments", get(list_deployments_handler).post(create_deployment_handler))
        .route("/api/v1/deployments/:deployment_id", get(get_deployment_handler))
        .route("/api/v1/deployments/:deployment_id/approve", post(approve_deployment_handler))
        .route("/api/v1/deployments/:deployment_id/reject", post(reject_deployment_handler))
        .route("/api/v1/deployments/:deployment_id/audit", get(get_deployment_audit_handler))
        .route("/api/v1/deployments/:deployment_id/token-usage", get(get_token_usage_handler))
        // Configuration inspection & hot-patching
        .route("/api/v1/config/providers", get(list_providers_handler))
        .route("/api/v1/config/agents", get(list_agents_config_handler))
        .route("/api/v1/config/agents/:agent_role", patch(patch_agent_config_handler))
        // WebSocket Relay
        .route("/ws/sessions/:session_id", get(ws_session_handler))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Health check endpoint returning backend engine status and version.
pub async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "version": "0.1.0"
    }))
}
