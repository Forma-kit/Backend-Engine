// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Ephemeral credential injection and SSH agent forwarding over vsock.

use secrecy::Secret;
use crate::{error::EngineError, sandbox::vsock::VsockChannel};

/// Injects decrypted credentials directly into microVM guest tmpfs over vsock.
pub async fn inject_credentials_via_vsock(
    _channel: &VsockChannel,
    _secrets: &[(String, Secret<Vec<u8>>)],
) -> Result<(), EngineError> {
    Ok(())
}

/// Sets up SSH agent socket forwarding into the guest environment.
pub async fn setup_ssh_agent_forwarding(
    _channel: &VsockChannel,
) -> Result<(), EngineError> {
    Ok(())
}
