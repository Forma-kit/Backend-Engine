// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Embedded database subsystem (SQLite WAL via sqlx).

pub mod inference;
pub mod models;
pub mod pool;
pub mod prompts;
pub mod settings;

pub use pool::Driver;
