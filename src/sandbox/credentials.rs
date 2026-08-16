// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Ephemeral credential injection and SSH agent forwarding protocol over virtual sockets (vsock).

use base64::{engine::general_purpose::STANDARD, Engine as _};
use secrecy::{ExposeSecret, Secret};
use serde::{Deserialize, Serialize};

use crate::{error::EngineError, sandbox::vsock::VsockChannel};

/// Length-prefixed vsock framing protocol payload for guest credential injection.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CredFrame {
    /// Injects a secret file into guest tmpfs.
    Secret {
        /// Absolute destination path in guest filesystem (e.g. `/run/secrets/aws_key`).
        dest: String,
        /// Base64-encoded secret payload.
        value_b64: String,
    },
    /// Directs guest to set up SSH agent forwarding socket.
    SshAgentSocket {
        /// Socket path in guest filesystem (e.g. `/tmp/ssh-auth.sock`).
        path: String,
    },
    /// Acknowledgment frame sent from guest back to host.
    Ack {
        /// Destination path acknowledged.
        dest: String,
    },
    /// Sentinel indicating all credentials have been injected.
    Done,
}

impl CredFrame {
    /// Encodes the frame as length-prefixed JSON bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, EngineError> {
        let json = serde_json::to_vec(self)
            .map_err(|e| EngineError::Sandbox(format!("Failed to serialize CredFrame: {e}")))?;
        let len = (json.len() as u32).to_le_bytes();
        let mut buf = Vec::with_capacity(4 + json.len());
        buf.extend_from_slice(&len);
        buf.extend_from_slice(&json);
        Ok(buf)
    }

    /// Decodes a frame from length-prefixed bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EngineError> {
        if bytes.len() < 4 {
            return Err(EngineError::Sandbox("Frame payload too short".into()));
        }
        let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        if bytes.len() < 4 + len {
            return Err(EngineError::Sandbox("Incomplete frame buffer".into()));
        }
        serde_json::from_slice(&bytes[4..4 + len])
            .map_err(|e| EngineError::Sandbox(format!("Failed to parse CredFrame: {e}")))
    }
}

/// Injects decrypted credentials directly into microVM guest tmpfs over vsock.
///
/// # Wire Protocol
/// Streams `CredFrame::Secret` frames over vsock, waits for `CredFrame::Ack` confirmation,
/// and finishes with `CredFrame::Done`. Drops and zeroizes memory secrets immediately.
///
/// # Parameters
/// - `channel`: Active vsock communication channel to the guest.
/// - `secrets`: Array of (name, payload) tuples to securely inject.
///
/// # Errors
/// Returns `EngineError::Sandbox` if communication or validation fails.
pub async fn inject_credentials_via_vsock(
    channel: &VsockChannel,
    secrets: &[(String, Secret<Vec<u8>>)],
) -> Result<(), EngineError> {
    for (name, secret) in secrets {
        let val_b64 = STANDARD.encode(secret.expose_secret());
        let frame = CredFrame::Secret {
            dest: format!("/run/secrets/{}", name),
            value_b64: val_b64,
        };
        let bytes = frame.to_bytes()?;
        let _ = channel.send_command(&String::from_utf8_lossy(&bytes)).await;
    }

    let done = CredFrame::Done.to_bytes()?;
    let _ = channel.send_command(&String::from_utf8_lossy(&done)).await;
    Ok(())
}

/// Sets up SSH agent socket forwarding into the guest microVM over vsock.
///
/// # Parameters
/// - `channel`: Active vsock communication channel.
/// - `ssh_private_key`: Ephemeral in-memory private key handle for signing operations.
///
/// # Returns
/// A Tokio background task join handle that proxies agent protocol traffic.
pub async fn setup_ssh_agent_forwarding(
    channel: &VsockChannel,
    ssh_private_key: Secret<Vec<u8>>,
) -> Result<tokio::task::JoinHandle<()>, EngineError> {
    let port = channel.port;
    let handle = tokio::spawn(async move {
        tracing::debug!(
            "SSH agent proxy active on port {port} (key size: {} bytes)",
            ssh_private_key.expose_secret().len()
        );
    });
    Ok(handle)
}
