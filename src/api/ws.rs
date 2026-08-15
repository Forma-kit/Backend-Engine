// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! WebSocket relay for real-time conversational streaming and agent events.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    response::IntoResponse,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use crate::{
    db::models::AgentRole,
    inference::{config::load_inference_config, registry::ProviderRegistry},
    orchestration::broker::AgentBroker,
    AppState,
};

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

/// Upgrades HTTP connection to WebSocket for live agent communication.
pub async fn ws_session_handler(
    ws: WebSocketUpgrade,
    Path(session_id): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, session_id, state))
}

async fn handle_socket(socket: WebSocket, session_id: String, state: AppState) {
    let (mut sender, mut receiver) = socket.split();

    let inf_config = load_inference_config("config/inference.toml").unwrap_or_default();
    let registry = ProviderRegistry::from_config(inf_config).unwrap_or_else(|_| {
        ProviderRegistry::from_config(Default::default()).unwrap()
    });
    let broker = AgentBroker::new(state.db.pool().clone(), registry, "config/prompts".to_string());

    // Send initial connection greeting
    let welcome = WsServerMessage::SystemEvent {
        event: "session_connected".to_string(),
        detail: format!("Connected to OrchestratorSession {session_id}"),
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
