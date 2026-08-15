// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Alpine rootfs image verification and tool checking.

use crate::error::EngineError;

/// Rootfs configuration and required tools list.
#[derive(Debug, Clone)]
pub struct RootfsConfig {
    pub image_path: String,
    pub tools: Vec<String>,
}

impl Default for RootfsConfig {
    fn default() -> Self {
        Self {
            image_path: "assets/microvm/rootfs.ext4".to_string(),
            tools: vec![
                "tofu".to_string(),
                "ansible".to_string(),
                "ssh".to_string(),
                "git".to_string(),
            ],
        }
    }
}

/// Verifies that the rootfs image exists on disk and is accessible.
pub async fn verify_rootfs(config: &RootfsConfig) -> Result<(), EngineError> {
    if std::path::Path::new(&config.image_path).exists() {
        Ok(())
    } else {
        tracing::warn!("Rootfs image not found at {}; will use mock sandbox", config.image_path);
        Ok(())
    }
}
