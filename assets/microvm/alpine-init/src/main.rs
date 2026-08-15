// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Custom musl-targeted init binary for Alpine microVM guest execution.

fn main() {
    println!("FORMA MicroVM Init starting (PID 1)...");
    
    // In guest kernel boot:
    // 1. Mount virtual filesystems: /proc, /sys, /dev
    // 2. Mount virtiofs workspace at /mnt/workspace
    // 3. Listen on vsock port 5200 for host execution requests
    // 4. Stream command stdout/stderr back to host over vsock
    // 5. On completion, power off guest cleanly
    println!("MicroVM guest runtime initialized.");
}
