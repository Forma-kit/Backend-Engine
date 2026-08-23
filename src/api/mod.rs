// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Axum HTTP and WebSocket API subsystem.

pub mod admin;
pub mod audit;
pub mod auth;
pub mod config;
pub mod deployments;
pub mod project_docs;
pub mod projects;
pub mod router;
pub mod tasks;
pub mod telemetry;
pub mod vault;
pub mod ws;
