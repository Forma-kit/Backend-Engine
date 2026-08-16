// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Shell execution session lifecycle and role-based audit sandboxing.

use sqlx::SqlitePool;
use std::time::Duration;

use crate::{
    db::models::{AuditEntryType, MountMode},
    error::EngineError,
    orchestration::diary::append_entry,
    sandbox::{
        hypervisor::{HypervisorConfig, HypervisorHandle},
        virtiofsd::{VirtiofsdConfig, VirtiofsdHandle},
        vsock::VsockChannel,
    },
};

/// Active execution session inside an isolated microVM sandbox.
pub struct ShellSession {
    /// Running hypervisor process handle.
    pub hypervisor: Option<HypervisorHandle>,
    /// Running virtiofsd filesystem sharing daemon.
    pub virtiofsd: Option<VirtiofsdHandle>,
    /// Vsock IPC channel for command and credential delivery.
    pub vsock: VsockChannel,
    /// Filesystem mount permission mode (`ReadOnly` vs `ReadWrite`).
    pub mount_mode: MountMode,
    /// Maximum execution timeout before command termination.
    pub timeout: Duration,
}

impl ShellSession {
    /// Launches an ephemeral microVM session with the specified workspace mount mode.
    ///
    /// # Parameters
    /// - `staging_path`: Host filesystem path to mount into the microVM guest.
    /// - `mount_mode`: ReadOnly or ReadWrite filesystem permission.
    /// - `timeout_secs`: Execution timeout duration in seconds.
    pub async fn new_ephemeral(
        staging_path: &str,
        mount_mode: MountMode,
        timeout_secs: u64,
    ) -> Result<Self, EngineError> {
        let sock_path = format!("{}.sock", staging_path);
        let vfs_config = VirtiofsdConfig {
            shared_dir: staging_path.to_string(),
            socket_path: sock_path.clone(),
            mount_mode: mount_mode.clone(),
        };
        let virtiofsd = VirtiofsdHandle::spawn(&vfs_config).await?;

        let hyp_config = HypervisorConfig::default();
        let hypervisor = HypervisorHandle::spawn(&hyp_config, &sock_path).await?;
        let vsock = VsockChannel::connect(hyp_config.vsock_cid, 5200).await?;

        Ok(Self {
            hypervisor: Some(hypervisor),
            virtiofsd: Some(virtiofsd),
            vsock,
            mount_mode,
            timeout: Duration::from_secs(timeout_secs),
        })
    }

    /// Spawns a read-only inspection shell session for auditing.
    ///
    /// # Parameters
    /// - `workspace_path`: Path to the staged repository to inspect.
    /// - `timeout_secs`: Timeout in seconds for read operations.
    pub async fn new_readonly(workspace_path: &str, timeout_secs: u64) -> Result<Self, EngineError> {
        Self::new_ephemeral(workspace_path, MountMode::ReadOnly, timeout_secs).await
    }

    /// Executes a command in the microVM guest with timeout enforcement.
    ///
    /// # Parameters
    /// - `cmd`: Text shell command string.
    ///
    /// # Returns
    /// A tuple of `(stdout, stderr, exit_code)`.
    pub async fn execute(&self, cmd: &str) -> Result<(String, String, i32), EngineError> {
        self.vsock.send_command(cmd).await?;
        tokio::time::timeout(self.timeout, self.vsock.receive_output())
            .await
            .map_err(|_| EngineError::Sandbox(format!("Command execution timed out after {:?}", self.timeout)))?
    }

    /// Cleans up and shuts down all sandbox components.
    pub async fn destroy(mut self) -> Result<(), EngineError> {
        if let Some(mut hyp) = self.hypervisor.take() {
            let _ = hyp.shutdown().await;
        }
        if let Some(mut vfs) = self.virtiofsd.take() {
            let _ = vfs.shutdown().await;
        }
        Ok(())
    }
}

/// Audit-safe shell session enforcing command whitelisting and read-only traps.
pub struct AuditShellSession {
    session: ShellSession,
}

impl AuditShellSession {
    /// Spawns an audit-safe shell session attached to a read-only workspace mount.
    pub async fn new(workspace_path: &str, timeout_secs: u64) -> Result<Self, EngineError> {
        let session = ShellSession::new_readonly(workspace_path, timeout_secs).await?;
        Ok(Self { session })
    }

    /// Executes a safe read-only inspection command; rejects and logs mutating commands.
    ///
    /// # Parameters
    /// - `pool`: SQLite connection pool for audit logging.
    /// - `session_id`: Active OrchestratorSession UUID.
    /// - `cmd`: Inspection command to evaluate and run.
    pub async fn execute_read_command(
        &self,
        pool: &SqlitePool,
        session_id: &str,
        cmd: &str,
    ) -> Result<(String, String, i32), EngineError> {
        let trimmed = cmd.trim();
        let disallowed = [
            "rm ", "chmod", "chown", "mv ", "touch", "tee", "sed -i",
            "tofu apply", "terraform apply", "ansible-playbook",
        ];

        for bad in disallowed {
            if trimmed.contains(bad) {
                self.log_security_violation(pool, session_id, cmd).await?;
                return Err(EngineError::Sandbox(format!(
                    "Security violation: mutating command '{}' is forbidden in read-only audit mode",
                    cmd
                )));
            }
        }

        self.session.execute(cmd).await
    }

    /// Logs security violations to the immutable audit diary.
    pub async fn log_security_violation(
        &self,
        pool: &SqlitePool,
        session_id: &str,
        attempted_command: &str,
    ) -> Result<(), EngineError> {
        append_entry(
            pool,
            session_id,
            AuditEntryType::SecurityEvent,
            "AuditSandboxGuard",
            &format!("Blocked unauthorized mutating command: {}", attempted_command),
            None,
        )
        .await?;
        Ok(())
    }
}
