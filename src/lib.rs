// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! FORMA Autonomous Backend Engine Core Library.

pub mod api;
pub mod auth;
pub mod db;
pub mod error;
pub mod inference;
pub mod orchestration;
pub mod sandbox;
pub mod storage;

pub use api::router::create_router;
pub use db::pool::{DbPool, Driver};
pub use error::EngineError;
pub use main_defs::*;

mod main_defs {
    use super::*;
    use dashmap::DashMap;
    use rand::RngCore;
    use secrecy::Secret;
    use serde::{Deserialize, Serialize};
    use std::sync::Arc;
    use crate::auth::bootstrap::BootstrapKeyStore;
    use crate::db::pool::Driver;

    /// Concurrent cache mapping user ID strings to dynamically derived Key Encryption Keys (KEKs).
    pub type SessionKekCache = DashMap<String, Secret<[u8; 32]>>;

    /// Top-level configuration for FORMA engine.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EngineConfig {
        pub server: ServerConfig,
        pub database: DatabaseConfig,
        pub storage: StorageConfig,
        pub microvm: MicrovmConfig,
    }

    /// Server network and CORS configuration.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ServerConfig {
        pub host: String,
        pub port: u16,
        #[serde(default = "default_cors_origins")]
        pub cors_allowed_origins: Vec<String>,
    }

    fn default_cors_origins() -> Vec<String> {
        vec![
            "http://localhost:3000".to_string(),
            "http://localhost:5173".to_string(),
        ]
    }

    /// Database and embedded session store configuration.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DatabaseConfig {
        #[serde(default)]
        pub driver: Driver,
        pub url: String,
        pub redb_path: String,
    }

    /// Persistent encrypted blob storage configuration.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct StorageConfig {
        pub root_dir: String,
    }

    /// MicroVM sandbox hypervisor and guest image configuration.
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
                    cors_allowed_origins: default_cors_origins(),
                },
                database: DatabaseConfig {
                    driver: Driver::Sqlite,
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
        /// Loads engine configuration from a TOML file with environment variable overrides.
        pub fn load(path: &str) -> Result<Self, error::EngineError> {
            let builder = config::Config::builder()
                .add_source(config::File::with_name(path).required(false))
                .add_source(config::Environment::with_prefix("FORMA").separator("__"));

            let cfg = builder.build().map_err(|e| error::EngineError::Config(e.to_string()))?;
            cfg.try_deserialize().map_err(|e| error::EngineError::Config(e.to_string()))
        }
    }

    /// Global shared application state.
    #[derive(Clone)]
    pub struct AppState {
        pub db: db::pool::DbPool,
        pub config: EngineConfig,
        pub session_kek_cache: Arc<SessionKekCache>,
        pub master_key: Secret<[u8; 32]>,
        pub token_secret: Secret<String>,
        pub redb: Arc<redb::Database>,
        pub revocation_set: api::auth::RedbRevocationSet,
        pub bootstrap_keys: BootstrapKeyStore,
        pub dynamic_cors_origins: Arc<tokio::sync::RwLock<Vec<String>>>,
    }

    impl AppState {
        /// Initializes all backend engine subsystems, connection pool, migrations, bootstrap keys, and redb store.
        pub async fn new(mut config: EngineConfig) -> Result<Self, error::EngineError> {
            let db = db::pool::DbPool::new(&config.database.url, config.database.driver).await?;
            db.run_migrations().await?;

            // Overlay persisted runtime engine settings from DB onto configuration (FR-014, SC-006)
            if let Ok(settings) = crate::db::settings::get_all_runtime_settings(db.pool()).await {
                for (key, val) in settings {
                    match key.as_str() {
                        crate::db::models::runtime_setting_keys::SERVER_CORS_ALLOWED_ORIGINS => {
                            if let Ok(origins) = serde_json::from_str::<Vec<String>>(&val) {
                                config.server.cors_allowed_origins = origins;
                            }
                        }
                        crate::db::models::runtime_setting_keys::MICROVM_DEFAULT_TIMEOUT_SECS => {
                            if let Ok(timeout) = val.parse::<u64>() {
                                config.microvm.default_timeout_secs = timeout;
                            }
                        }
                        crate::db::models::runtime_setting_keys::STORAGE_ROOT_DIR => {
                            config.storage.root_dir = val;
                        }
                        _ => {}
                    }
                }
            }

            let bootstrap_keys = BootstrapKeyStore;
            if let Some(key) = BootstrapKeyStore::generate_and_store(db.pool()).await? {
                println!("\n==================================================");
                println!("=== FORMA INITIAL ADMIN BOOTSTRAP KEY ===");
                println!("  Key: {key}");
                println!("  Use this key during initial /auth/register to claim Admin privileges.");
                println!("==================================================\n");
                tracing::warn!(bootstrap_key = %key, "Generated initial administrator one-time bootstrap key");
            }

            let redb_db = if config.database.redb_path.ends_with(".redb") {
                redb::Database::create(&config.database.redb_path)
                    .or_else(|_| redb::Database::open(&config.database.redb_path))
                    .map_err(|e| error::EngineError::Database(sqlx::Error::Configuration(e.into())))?
            } else {
                let temp_path = format!("temp_session_{}.redb", uuid::Uuid::new_v4());
                redb::Database::create(&temp_path)
                    .map_err(|e| error::EngineError::Database(sqlx::Error::Configuration(e.into())))?
            };
            let redb = Arc::new(redb_db);
            let revocation_set = api::auth::RedbRevocationSet::new(redb.clone())?;

            // Dynamic master key handling with zero static/hardcoded keys (FR-019, SC-009)
            let master_key = match std::env::var("FORMA_MASTER_KEY") {
                Ok(v) if !v.trim().is_empty() => {
                    let mut key = [0u8; 32];
                    let bytes = v.as_bytes();
                    let len = bytes.len().min(32);
                    key[..len].copy_from_slice(&bytes[..len]);
                    Secret::new(key)
                }
                _ => {
                    #[cfg(not(debug_assertions))]
                    {
                        return Err(error::EngineError::Config(
                            "FORMA_MASTER_KEY environment variable is required in release mode".into(),
                        ));
                    }
                    #[cfg(debug_assertions)]
                    {
                        let mut key = [0u8; 32];
                        rand::thread_rng().fill_bytes(&mut key);
                        tracing::warn!("Generated dynamic ephemeral master key for development/test session");
                        Secret::new(key)
                    }
                }
            };

            let token_secret = match std::env::var("FORMA_TOKEN_SECRET") {
                Ok(v) if !v.trim().is_empty() => Secret::new(v),
                _ => {
                    #[cfg(not(debug_assertions))]
                    {
                        return Err(error::EngineError::Config(
                            "FORMA_TOKEN_SECRET environment variable is required in release mode".into(),
                        ));
                    }
                    #[cfg(debug_assertions)]
                    {
                        let mut token_bytes = [0u8; 32];
                        rand::thread_rng().fill_bytes(&mut token_bytes);
                        let ephemeral_token_secret = token_bytes.iter().map(|b| format!("{:02x}", b)).collect::<String>();
                        tracing::warn!("Generated dynamic ephemeral token secret for development/test session");
                        Secret::new(ephemeral_token_secret)
                    }
                }
            };

            let session_kek_cache = Arc::new(DashMap::new());
            let dynamic_cors_origins = Arc::new(tokio::sync::RwLock::new(config.server.cors_allowed_origins.clone()));

            Ok(Self {
                db,
                config,
                session_kek_cache,
                master_key,
                token_secret,
                redb,
                revocation_set,
                bootstrap_keys,
                dynamic_cors_origins,
            })
        }
    }
}
