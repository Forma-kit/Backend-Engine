// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Unit test suite entry point.

#[path = "unit/encryption_test.rs"]
mod encryption_test;

#[path = "unit/kdf_test.rs"]
mod kdf_test;

#[path = "unit/fsm_test.rs"]
mod fsm_test;

#[path = "unit/inference_config_test.rs"]
mod inference_config_test;
