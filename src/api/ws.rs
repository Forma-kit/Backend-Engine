// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! WebSocket relay for real-time conversational streaming with mandatory token authentication.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::StatusCode,
    response::{IntoResponse, Response},
};
use futures_util::{SinkExt, StreamExt};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};

use crate::{
    api::auth::verify_token,
    db::models::AgentRole,
    inference::{config::load_inference_config, registry::ProviderRegistry},
    orchestration::broker::AgentBroker,
    AppState,
};

/// Query parameters passed during WebSocket handshake upgrade.
#[derive(Debug, Deserialize)]
pub struct WsQueryParams {
    /// Signed Bearer session token.
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum WsClientMessage {
    #[serde(rename = "user_message")]
    UserMessage { content: String },
    #[serde(rename = "ping")]
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum WsServerMessage {
    #[serde(rename = "agent_message")]
    AgentMessage {
        agent_role: String,
        content: String,
    },
    #[serde(rename = "state_update")]
    StateUpdate { state: String },
    #[serde(rename = "system_event")]
    SystemEvent { event: String, detail: String },
    #[serde(rename = "pong")]
    Pong,
}

/// Upgrades HTTP connection to WebSocket after verifying Bearer token and session/project authorization.
pub async fn ws_session_handler(
    ws: WebSocketUpgrade,
    Path(session_id): Path<String>,
    Query(params): Query<WsQueryParams>,
    State(state): State<AppState>,
) -> Response {
    let token = match params.token {
        Some(t) if !t.trim().is_empty() => t,
        _ => return (StatusCode::UNAUTHORIZED, "Missing authentication token in query parameter").into_response(),
    };

    let (user_id, _role, _sig, _expiry) = match verify_token(
        &token,
        state.token_secret.expose_secret().as_bytes(),
        &state.revocation_set,
    ) {
        Ok(t) => t,
        Err(_) => return (StatusCode::UNAUTHORIZED, "Invalid or expired session token").into_response(),
    };

    let pool = state.db.pool();

    // 1. Verify session exists and get associated project
    let session_row: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT user_id, deployment_request_id FROM orchestrator_sessions WHERE id = ?"
    )
    .bind(&session_id)
    .fetch_optional(pool)
    .await
    .unwrap_or(None);

    let (session_owner, deployment_req_id) = match session_row {
        Some(row) => row,
        None => return (StatusCode::NOT_FOUND, "Orchestrator session not found").into_response(),
    };

    // If session owner matches user directly
    let mut is_authorized = session_owner == user_id;

    if !is_authorized {
        if let Some(ref req_id) = deployment_req_id {
            // Check project-level membership
            let project_id: Option<String> = sqlx::query_scalar(
                "SELECT project_id FROM deployment_requests WHERE id = ?"
            )
            .bind(req_id)
            .fetch_optional(pool)
            .await
            .unwrap_or(None);

            if let Some(pid) = project_id {
                let is_member: Option<bool> = sqlx::query_scalar(
                    r#"
                    SELECT 1 FROM project_workspaces pw
                    LEFT JOIN project_members pm ON pm.project_id = pw.id AND pm.user_id = ?
                    WHERE pw.id = ? AND (pw.owner_id = ? OR pw.user_id = ? OR pm.project_role = 'maintainer')
                    "#
                )
                .bind(&user_id)
                .bind(&pid)
                .bind(&user_id)
                .bind(&user_id)
                .fetch_optional(pool)
                .await
                .unwrap_or(None);

                if is_member.is_some() {
                    is_authorized = true;
                }
            }
        }
    }

    if !is_authorized {
        return (StatusCode::FORBIDDEN, "Not authorized to access this orchestrator session").into_response();
    }

    ws.on_upgrade(move |socket| handle_socket(socket, session_id, user_id, state)).into_response()
}

async fn handle_socket(socket: WebSocket, session_id: String, user_id: String, state: AppState) {
    let (mut sender, mut receiver) = socket.split();

    let inf_config = load_inference_config("config/inference.toml").unwrap_or_default();
    let registry = ProviderRegistry::from_config(inf_config).unwrap_or_else(|_| {
        ProviderRegistry::from_config(Default::default()).unwrap()
    });
    let broker = AgentBroker::new(state.db.pool().clone(), registry, "config/prompts".to_string());

    // Send initial connection greeting
    let welcome = WsServerMessage::SystemEvent {
        event: "session_connected".to_string(),
        detail: format!("Connected to OrchestratorSession {session_id} as user {user_id}"),
    };
    if let Ok(msg_text) = serde_json::to_string(&welcome) {
        let _ = sender.send(Message::Text(msg_text)).await;
    }

    while let Some(Ok(msg)) = receiver.next().await {
        if let Message::Text(text) = msg {
            if let Ok(client_msg) = serde_json::from_str::<WsClientMessage>(&text) {
                match client_msg {
                    WsClientMessage::Ping => {
                        let pong = WsServerMessage::Pong;
                        if let Ok(pong_str) = serde_json::to_string(&pong) {
                            let _ = sender.send(Message::Text(pong_str)).await;
                        }
                    }
                    WsClientMessage::UserMessage { content } => {
                        // Dispatch to Customer Communication Agent
                        match broker.dispatch(&session_id, AgentRole::CustomerComm, &content).await {
                            Ok(res) => {
                                let server_msg = WsServerMessage::AgentMessage {
                                     agent_role: "CustomerComm".to_string(),
                                    content: res.content,
                                };
                                if let Ok(s) = serde_json::to_string(&server_msg) {
                                    let _ = sender.send(Message::Text(s)).await;
                                }
                            }
                            Err(e) => {
                                let err_msg = WsServerMessage::SystemEvent {
                                    event: "error".to_string(),
                                    detail: e.to_string(),
                                };
                                if let Ok(s) = serde_json::to_string(&err_msg) {
                                    let _ = sender.send(Message::Text(s)).await;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
