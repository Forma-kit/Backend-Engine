// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! FORMA Autonomous Backend Engine Core Library.

pub mod api;
pub mod db;
pub mod error;
pub mod inference;
pub mod orchestration;
pub mod sandbox;
pub mod storage;

pub use api::router::create_router;
pub use db::pool::DbPool;
pub use error::EngineError;
pub use main_defs::*;

mod main_defs {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EngineConfig {
        pub server: ServerConfig,
        pub database: DatabaseConfig,
        pub storage: StorageConfig,
        pub microvm: MicrovmConfig,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ServerConfig {
        pub host: String,
        pub port: u16,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DatabaseConfig {
        pub url: String,
        pub redb_path: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct StorageConfig {
        pub root_dir: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct MicrovmConfig {
        pub kernel_path: String,
        pub rootfs_path: String,
        pub default_timeout_secs: u64,
    }

    impl Default for EngineConfig {
        fn default() -> Self {
            Self {
                server: ServerConfig {
                    host: "0.0.0.0".to_string(),
                    port: 8080,
                },
                database: DatabaseConfig {
                    url: "sqlite:forma.db?mode=rwc".to_string(),
                    redb_path: "forma_sessions.redb".to_string(),
                },
                storage: StorageConfig {
                    root_dir: "./storage_root".to_string(),
                },
                microvm: MicrovmConfig {
                    kernel_path: "./assets/microvm/vmlinux".to_string(),
                    rootfs_path: "./assets/microvm/rootfs.ext4".to_string(),
                    default_timeout_secs: 300,
                },
            }
        }
    }

    impl EngineConfig {
        pub fn load(path: &str) -> Result<Self, error::EngineError> {
            let builder = config::Config::builder()
                .add_source(config::File::with_name(path).required(false))
                .add_source(config::Environment::with_prefix("FORMA").separator("__"));

            let cfg = builder.build().map_err(|e| error::EngineError::Config(e.to_string()))?;
            cfg.try_deserialize().map_err(|e| error::EngineError::Config(e.to_string()))
        }
    }

    #[derive(Clone)]
    pub struct AppState {
        pub db: db::pool::DbPool,
        pub config: EngineConfig,
    }

    impl AppState {
        pub async fn new(config: EngineConfig) -> Result<Self, error::EngineError> {
            let db = db::pool::DbPool::new(&config.database.url).await?;
            db.run_migrations().await?;
            Ok(Self { db, config })
        }
    }
}
