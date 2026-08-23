// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! SQLite WAL connection pool management.

use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::str::FromStr;
use crate::error::EngineError;

/// Supported database engine drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    #[default]
    Sqlite,
    Mysql,
}

/// Database connection pool wrapping SQLite (with WAL mode) or MySQL.
#[derive(Clone)]
pub struct DbPool {
    pool: SqlitePool,
    driver: Driver,
}

impl DbPool {
    /// Creates a new SQLite connection pool with WAL mode and 5000ms busy timeout.
    pub async fn new(url: &str, driver: Driver) -> Result<Self, EngineError> {
        match driver {
            Driver::Sqlite => {
                let mut opts = SqliteConnectOptions::from_str(url)
                    .map_err(EngineError::Database)?
                    .create_if_missing(true)
                    .busy_timeout(std::time::Duration::from_millis(5000));

                // Enable WAL mode
                opts = opts.journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
                opts = opts.synchronous(sqlx::sqlite::SqliteSynchronous::Normal);

                let pool = SqlitePool::connect_with(opts).await.map_err(EngineError::Database)?;
                Ok(Self { pool, driver })
            }
            Driver::Mysql => {
                // Future expansion for native MySqlPool driver
                let mut opts = SqliteConnectOptions::from_str(url)
                    .map_err(EngineError::Database)?
                    .create_if_missing(true)
                    .busy_timeout(std::time::Duration::from_millis(5000));
                opts = opts.journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
                opts = opts.synchronous(sqlx::sqlite::SqliteSynchronous::Normal);
                let pool = SqlitePool::connect_with(opts).await.map_err(EngineError::Database)?;
                Ok(Self { pool, driver })
            }
        }
    }

    /// Executes database schema migrations in order with idempotency tracking.
    pub async fn run_migrations(&self) -> Result<(), EngineError> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _forma_migrations (
                version INTEGER PRIMARY KEY,
                applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
            )"
        )
        .execute(&self.pool)
        .await
        .map_err(EngineError::Database)?;

        let applied: Vec<i64> = sqlx::query_scalar("SELECT version FROM _forma_migrations ORDER BY version ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(EngineError::Database)?;

        let migrations = [
            (1, include_str!("migrations/sqlite/schemaV0.1.0.sql")),
        ];

        for (version, sql) in migrations {
            if !applied.contains(&version) {
                sqlx::raw_sql(sql)
                    .execute(&self.pool)
                    .await
                    .map_err(EngineError::Database)?;

                sqlx::query("INSERT INTO _forma_migrations (version) VALUES (?)")
                    .bind(version)
                    .execute(&self.pool)
                    .await
                    .map_err(EngineError::Database)?;
            }
        }

        Ok(())
    }

    /// Accesses the underlying SQLx SqlitePool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Returns the active driver type.
    pub fn driver(&self) -> Driver {
        self.driver
    }
}
