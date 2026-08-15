// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::inference::config::{load_inference_config, validate_config};

#[test]
fn test_load_and_validate_inference_config() {
    let cfg = load_inference_config("config/inference.toml").expect("Valid inference config TOML");
    assert!(cfg.providers.contains_key("openai"));
    assert!(cfg.providers.contains_key("anthropic"));
    assert!(cfg.providers.contains_key("gemini"));
    assert!(cfg.agents.contains_key("orchestrator"));

    let val_res = validate_config(&cfg);
    assert!(val_res.is_ok());
}
