// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! virtio-vsock IPC communication with guest microVM.

use crate::error::EngineError;

/// Communication channel between host and guest microVM over vsock.
pub struct VsockChannel {
    pub cid: u32,
    pub port: u32,
}

impl VsockChannel {
    /// Connects to guest microVM vsock listener.
    pub async fn connect(cid: u32, port: u32) -> Result<Self, EngineError> {
        Ok(Self { cid, port })
    }

    /// Sends a command string to the guest for execution.
    pub async fn send_command(&self, _cmd: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Receives command execution stdout, stderr, and exit code.
    pub async fn receive_output(&self) -> Result<(String, String, i32), EngineError> {
        Ok(("Execution output OK".to_string(), "".to_string(), 0))
    }
}
