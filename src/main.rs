// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! FORMA Autonomous Backend Engine Core Entrypoint.

use backend_engine::{create_router, AppState, EngineConfig};

/// Initializes structured logging with JSON formatting and tracing subscriber.
pub fn init_tracing() {
    use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "backend_engine=info,tower_http=debug".into());

    tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer().json())
        .init();
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing();
    tracing::info!("Starting FORMA Autonomous Backend Engine...");

    // Validate essential cryptographic secrets from environment
    if std::env::var("FORMA_MASTER_KEY").is_err() {
        tracing::warn!("FORMA_MASTER_KEY environment variable is not set; using development fallback key");
    }
    if std::env::var("FORMA_TOKEN_SECRET").is_err() {
        tracing::warn!("FORMA_TOKEN_SECRET environment variable is not set; using development fallback signing secret");
    }

    let config = EngineConfig::load("config/engine.toml").unwrap_or_default();
    let state = AppState::new(config.clone()).await?;

    let app = create_router(state);

    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Engine HTTP API listening on {}", addr);

    axum::serve(listener, app).await?;
    Ok(())
}
