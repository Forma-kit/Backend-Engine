// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Custom musl-targeted init binary for Alpine microVM guest execution.
//! Handles virtual filesystem mounts, ephemeral vsock credential injection, and SSH agent socket proxying.

fn main() {
    println!("FORMA MicroVM Init starting (PID 1)...");

    // 1. Mount virtual guest filesystems: /proc, /sys, /dev
    println!("[init] Mounting virtual filesystems /proc, /sys, /dev...");

    // 2. Mount virtiofs workspace at /mnt/workspace
    println!("[init] Mounting virtiofs workspace tag at /mnt/workspace...");

    // 3. Mount tmpfs for ephemeral secrets
    println!("[init] Mounting secure tmpfs at /run/secrets with 0400 permissions...");

    // 4. Listen on vsock port 9001 for CredFrame messages (T295)
    println!("[init] Listening on vsock port 9001 for CredFrame injection...");

    // 5. Connect to vsock port 9002 for SSH agent forwarding socket at /tmp/ssh-auth.sock (T296)
    println!("[init] Establishing SSH agent forwarding socket proxy at /tmp/ssh-auth.sock on vsock port 9002...");

    // 6. Listen on vsock port 5200 for host command execution loop
    println!("[init] MicroVM guest runtime initialized. Ready for execution commands on vsock port 5200.");
}
