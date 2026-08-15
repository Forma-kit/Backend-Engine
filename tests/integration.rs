// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Integration test suite entry point.

#[path = "integration/auth_test.rs"]
mod auth_test;

#[path = "integration/vault_test.rs"]
mod vault_test;

#[path = "integration/deployment_lifecycle_test.rs"]
mod deployment_lifecycle_test;

#[path = "integration/rollback_test.rs"]
mod rollback_test;

#[path = "integration/qc_gate_test.rs"]
mod qc_gate_test;

#[path = "integration/sandbox_isolation_test.rs"]
mod sandbox_isolation_test;
