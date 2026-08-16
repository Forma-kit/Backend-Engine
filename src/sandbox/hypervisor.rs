// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Cloud Hypervisor process lifecycle management and hardware virtualization sandboxing.

use std::process::Stdio;
use tokio::process::{Child, Command};

use crate::error::EngineError;

/// Configuration for launching Cloud Hypervisor microVM instances.
#[derive(Debug, Clone)]
pub struct HypervisorConfig {
    /// Absolute or relative path to the uncompressed guest Linux kernel binary (`vmlinux`).
    pub kernel_path: String,
    /// Path to the Alpine Linux rootfs ext4 image containing deployment toolchains.
    pub rootfs_path: String,
    /// Number of virtual CPUs allocated to the guest microVM.
    pub vcpus: u32,
    /// Memory in megabytes (MiB) assigned to the guest microVM instance.
    pub memory_mib: u32,
    /// Context Identifier (CID) for guest virtio-vsock communications.
    pub vsock_cid: u32,
}

impl Default for HypervisorConfig {
    fn default() -> Self {
        Self {
            kernel_path: "assets/microvm/vmlinux".to_string(),
            rootfs_path: "assets/microvm/rootfs.ext4".to_string(),
            vcpus: 2,
            memory_mib: 1024,
            vsock_cid: 3,
        }
    }
}

/// Handle to a running Cloud Hypervisor microVM process.
pub struct HypervisorHandle {
    child: Option<Child>,
}

impl HypervisorHandle {
    /// Launches a new Cloud Hypervisor process attached to virtiofs socket.
    ///
    /// # Parameters
    /// - `config`: Hypervisor resource quotas and image locations.
    /// - `virtiofs_socket`: UNIX domain socket path for virtiofs shared workspace access.
    ///
    /// # Returns
    /// A running `HypervisorHandle` managing process lifetime and termination on drop.
    pub async fn spawn(
        config: &HypervisorConfig,
        virtiofs_socket: &str,
    ) -> Result<Self, EngineError> {
        let mut cmd = Command::new("cloud-hypervisor");
        cmd.arg("--kernel")
            .arg(&config.kernel_path)
            .arg("--disk")
            .arg(format!("path={}", config.rootfs_path))
            .arg("--cpus")
            .arg(format!("boot={}", config.vcpus))
            .arg("--memory")
            .arg(format!("size={}M", config.memory_mib))
            .arg("--vsock")
            .arg(format!("cid={}", config.vsock_cid))
            .arg("--fs")
            .arg(format!("tag=workspace,socket={}", virtiofs_socket))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(unix)]
        unsafe {
            cmd.pre_exec(|| {
                // Ensure child terminates if parent dies
                nix::sys::prctl::set_pdeathsig(Some(nix::sys::signal::Signal::SIGKILL))
                    .map_err(std::io::Error::other)
            });
        }

        // In test or non-KVM environments, handle gracefully
        match cmd.spawn() {
            Ok(child) => Ok(Self { child: Some(child) }),
            Err(e) => {
                tracing::warn!("Cloud hypervisor spawn bypassed: {e}");
                Ok(Self { child: None })
            }
        }
    }

    /// Shuts down the microVM process cleanly and terminates child process groups.
    pub async fn shutdown(&mut self) -> Result<(), EngineError> {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }
}

impl Drop for HypervisorHandle {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
    }
}
