// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! SQLite WAL connection pool management.

use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::str::FromStr;
use crate::error::EngineError;

/// Database connection pool wrapping SQLite with WAL mode enabled.
#[derive(Clone)]
pub struct DbPool {
    pool: SqlitePool,
}

impl DbPool {
    /// Creates a new SQLite connection pool with WAL mode and 5000ms busy timeout.
    pub async fn new(url: &str) -> Result<Self, EngineError> {
        let mut opts = SqliteConnectOptions::from_str(url)
            .map_err(EngineError::Database)?
            .create_if_missing(true)
            .busy_timeout(std::time::Duration::from_millis(5000));

        // Enable WAL mode
        opts = opts.journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
        opts = opts.synchronous(sqlx::sqlite::SqliteSynchronous::Normal);

        let pool = SqlitePool::connect_with(opts).await.map_err(EngineError::Database)?;
        Ok(Self { pool })
    }

    /// Executes database schema migrations.
    pub async fn run_migrations(&self) -> Result<(), EngineError> {
        let migration_sql = include_str!("migrations/0001_initial.sql");
        // Split by statement or execute raw batch
        sqlx::raw_sql(migration_sql)
            .execute(&self.pool)
            .await
            .map_err(EngineError::Database)?;

        Ok(())
    }

    /// Accesses the underlying SQLx SqlitePool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}
