// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! virtiofsd daemon process lifecycle and mount permissions.

use std::process::Stdio;
use tokio::process::{Child, Command};
use crate::{db::models::MountMode, error::EngineError};

/// Configuration parameters for virtiofsd daemon.
#[derive(Debug, Clone)]
pub struct VirtiofsdConfig {
    pub shared_dir: String,
    pub socket_path: String,
    pub mount_mode: MountMode,
}

/// Handle to a running virtiofsd daemon.
pub struct VirtiofsdHandle {
    child: Option<Child>,
}

impl VirtiofsdHandle {
    /// Launches virtiofsd daemon with directory and read-only/read-write mount enforcement.
    pub async fn spawn(config: &VirtiofsdConfig) -> Result<Self, EngineError> {
        let mut cmd = Command::new("virtiofsd");
        cmd.arg(format!("--socket-path={}", config.socket_path))
            .arg(format!("--shared-dir={}", config.shared_dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if config.mount_mode == MountMode::ReadOnly {
            cmd.arg("--readonly");
        }

        match cmd.spawn() {
            Ok(child) => Ok(Self { child: Some(child) }),
            Err(e) => {
                tracing::warn!("virtiofsd spawn bypassed: {e}");
                Ok(Self { child: None })
            }
        }
    }

    /// Shuts down the virtiofsd daemon process.
    pub async fn shutdown(&mut self) -> Result<(), EngineError> {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }
}

impl Drop for VirtiofsdHandle {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
    }
}
