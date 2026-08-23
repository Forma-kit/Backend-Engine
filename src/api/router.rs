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
        admin::{
            create_admin_provider_handler, delete_admin_provider_handler,
            get_admin_effective_engine_config_handler, get_admin_projects_handler,
            get_admin_providers_handler, get_admin_runtime_settings_handler,
            get_admin_user_handler, get_admin_users_handler, patch_admin_provider_handler,
            patch_admin_runtime_settings_handler, patch_admin_user_deactivate_handler,
            patch_admin_user_role_handler,
        },
        audit::get_deployment_audit_handler,
        auth::{
            change_current_user_password_handler, get_current_user_profile_handler, login, logout,
            patch_current_user_profile_handler, register,
        },
        config::{
            delete_agent_inference_override_handler, delete_project_agent_prompt_handler,
            delete_project_inference_override_handler, get_project_agent_config_handler,
            list_project_agents_config_handler, list_project_inference_overrides_handler,
            patch_project_agent_config_handler, put_agent_inference_override_handler,
            put_project_inference_override_handler,
        },
        deployments::{
            approve_deployment_handler, create_deployment_handler, get_deployment_handler,
            get_token_usage_handler, list_deployments_handler, reject_deployment_handler,
        },
        project_docs::{
            create_doc, delete_doc, get_doc, get_memory, list_docs, update_doc, update_memory,
        },
        projects::{
            add_project_member_handler, create_project_handler, delete_project_handler,
            get_project_handler, list_projects_handler, remove_project_member_handler,
            transfer_project_ownership_handler, update_project_handler,
        },
        tasks::{
            append_message, create_task, delete_task, get_task, list_logs, list_messages,
            list_tasks, update_task,
        },
        telemetry::list_telemetry,
        vault::{delete_vault_secret_handler, list_vault_secrets_handler, store_vault_secret_handler},
        ws::ws_session_handler,
    },
    AppState,
};

/// Builds the complete Axum application router with restrictive CORS and telemetry middleware.
pub fn create_router(state: AppState) -> Router {
    let dynamic_cors = state.dynamic_cors_origins.clone();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            if let Ok(origin_str) = origin.to_str() {
                if let Ok(origins) = dynamic_cors.try_read() {
                    return origins.iter().any(|o| o == origin_str || o == "*");
                }
            }
            false
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
        .allow_credentials(true);

    Router::new()
        // Health endpoint
        .route("/api/v1/health", get(health_handler))
        // Auth routes
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route(
            "/api/v1/auth/me",
            get(get_current_user_profile_handler).patch(patch_current_user_profile_handler),
        )
        .route(
            "/api/v1/auth/me/password",
            post(change_current_user_password_handler),
        )
        .route(
            "/api/v1/auth/change-password",
            post(change_current_user_password_handler),
        )
        // Admin Platform Governance routes
        .route("/api/v1/admin/users", get(get_admin_users_handler))
        .route("/api/v1/admin/users/:user_id", get(get_admin_user_handler))
        .route("/api/v1/admin/users/:user_id/role", patch(patch_admin_user_role_handler))
        .route("/api/v1/admin/users/:user_id/deactivate", patch(patch_admin_user_deactivate_handler))
        .route("/api/v1/admin/projects", get(get_admin_projects_handler))
        .route("/api/v1/admin/telemetry", get(list_telemetry))
        .route(
            "/api/v1/admin/inference/providers",
            get(get_admin_providers_handler).post(create_admin_provider_handler),
        )
        .route(
            "/api/v1/admin/inference/providers/:provider_id",
            patch(patch_admin_provider_handler).delete(delete_admin_provider_handler),
        )
        .route(
            "/api/v1/admin/config/settings",
            get(get_admin_runtime_settings_handler).patch(patch_admin_runtime_settings_handler),
        )
        .route(
            "/api/v1/admin/config/engine",
            get(get_admin_effective_engine_config_handler),
        )
        // Project Workspace routes
        .route("/api/v1/projects", get(list_projects_handler).post(create_project_handler))
        .route("/api/v1/projects/:project_id", get(get_project_handler).patch(update_project_handler).delete(delete_project_handler))
        .route("/api/v1/projects/:project_id/members", post(add_project_member_handler))
        .route("/api/v1/projects/:project_id/members/:user_id", delete(remove_project_member_handler))
        .route("/api/v1/projects/:project_id/transfer", post(transfer_project_ownership_handler))
        // Task Chat & Conversation routes
        .route("/api/v1/projects/:project_id/tasks", get(list_tasks).post(create_task))
        .route("/api/v1/projects/:project_id/tasks/:task_id", get(get_task).patch(update_task).delete(delete_task))
        .route("/api/v1/projects/:project_id/tasks/:task_id/messages", get(list_messages).post(append_message))
        .route("/api/v1/projects/:project_id/tasks/:task_id/logs", get(list_logs))
        // Project Central Memory & Document routes
        .route("/api/v1/projects/:project_id/memory", get(get_memory).patch(update_memory))
        .route("/api/v1/projects/:project_id/docs", get(list_docs).post(create_doc))
        .route("/api/v1/projects/:project_id/docs/:doc_id", get(get_doc).patch(update_doc).delete(delete_doc))
        // Project Inference Override routes
        .route(
            "/api/v1/projects/:project_id/inference",
            get(list_project_inference_overrides_handler)
                .put(put_project_inference_override_handler)
                .delete(delete_project_inference_override_handler),
        )
        .route(
            "/api/v1/projects/:project_id/inference/agents/:agent_role",
            axum::routing::put(put_agent_inference_override_handler)
                .delete(delete_agent_inference_override_handler),
        )
        // Agent Prompt Customization routes
        .route("/api/v1/projects/:project_id/agents", get(list_project_agents_config_handler))
        .route(
            "/api/v1/projects/:project_id/agents/:agent_role",
            get(get_project_agent_config_handler).patch(patch_project_agent_config_handler),
        )
        .route(
            "/api/v1/projects/:project_id/agents/:agent_role/prompt",
            delete(delete_project_agent_prompt_handler),
        )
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
