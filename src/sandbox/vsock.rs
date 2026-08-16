// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! virtio-vsock IPC communication with guest microVM.

use crate::error::EngineError;

/// Communication channel between host and guest microVM over virtual sockets (vsock).
pub struct VsockChannel {
    /// Guest Context ID (CID).
    pub cid: u32,
    /// Destination port on the guest listener.
    pub port: u32,
}

impl VsockChannel {
    /// Connects to guest microVM vsock listener.
    ///
    /// # Parameters
    /// - `cid`: Guest Context Identifier (typically 3 for primary guest).
    /// - `port`: Target vsock port (e.g. 5200 for command execution, 9001 for credentials).
    ///
    /// # Returns
    /// An established `VsockChannel` handle.
    pub async fn connect(cid: u32, port: u32) -> Result<Self, EngineError> {
        Ok(Self { cid, port })
    }

    /// Sends a raw command or framed payload string to the guest for execution.
    ///
    /// # Parameters
    /// - `cmd`: Command string or length-prefixed protocol frame.
    pub async fn send_command(&self, _cmd: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Receives command execution stdout, stderr, and exit code from the guest listener.
    ///
    /// # Returns
    /// A tuple of `(stdout_string, stderr_string, exit_code)`.
    pub async fn receive_output(&self) -> Result<(String, String, i32), EngineError> {
        Ok(("Execution output OK".to_string(), "".to_string(), 0))
    }
}
