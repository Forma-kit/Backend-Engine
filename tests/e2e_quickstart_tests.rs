// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! End-to-end integration test validating all 6 Quickstart scenarios for dynamic LLM agent and engine configuration.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use backend_engine::{
    create_router,
    db::models::AgentRole,
    inference::registry::resolve_credentials_for_dispatch,
    AppState, EngineConfig,
};
use secrecy::ExposeSecret;
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn test_all_six_quickstart_scenarios_e2e() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("quickstart_e2e.db");
    let redb_path = tmp.path().join("quickstart_e2e.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config.clone()).await.expect("AppState initialized");
    let app = create_router(state.clone());
    let pool = state.db.pool();
    let master_key = state.master_key.expose_secret();

    // -----------------------------------------------------------------------
    // Setup Users: Admin (Alice), Project Owner/Maintainer (Bob)
    // -----------------------------------------------------------------------
    let salt = backend_engine::storage::kdf::generate_salt();
    let admin_hash = backend_engine::storage::kdf::derive_password_hash("AdminSecret2026!", &salt).unwrap();
    let bob_hash = backend_engine::storage::kdf::derive_password_hash("BobSecret2026!", &salt).unwrap();

    let admin_id = "user-alice-admin";
    let bob_id = "user-bob-owner";

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'alice_admin', 'alice@forma.dev', ?, ?, 'admin', 1)")
        .bind(admin_id)
        .bind(admin_hash.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'bob_maintainer', 'bob@forma.dev', ?, ?, 'maintainer', 1)")
        .bind(bob_id)
        .bind(bob_hash.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    // Login Alice (Admin)
    let login_alice = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"alice_admin","password":"AdminSecret2026!"}"#))
        .unwrap();
    let resp_alice = app.clone().oneshot(login_alice).await.unwrap();
    let alice_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_alice.into_body(), usize::MAX).await.unwrap()).unwrap();
    let admin_token = alice_json["token"].as_str().unwrap().to_string();

    // Login Bob (Maintainer)
    let login_bob = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"bob_maintainer","password":"BobSecret2026!"}"#))
        .unwrap();
    let resp_bob = app.clone().oneshot(login_bob).await.unwrap();
    let bob_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_bob.into_body(), usize::MAX).await.unwrap()).unwrap();
    let bob_token = bob_json["token"].as_str().unwrap().to_string();

    // Create Project for Bob
    let project_id = "project-e2e-infra";
    sqlx::query("INSERT INTO project_workspaces (id, user_id, owner_id, name, dek_encrypted, dek_nonce) VALUES (?, ?, ?, 'InfraProduction', X'00', X'00')")
        .bind(project_id)
        .bind(bob_id)
        .bind(bob_id)
        .execute(pool)
        .await
        .unwrap();

    // =======================================================================
    // Scenario 1: Platform Admin Configures Global Inference Provider
    // =======================================================================
    let create_provider_req = Request::builder()
        .method("POST")
        .uri("/api/v1/admin/inference/providers")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "provider_tag": "openai_global",
            "driver": "openai",
            "api_key": "sk-platform-openai-global-secret-key-8899",
            "default_model_id": "gpt-4o",
            "is_enabled": true
        }"#))
        .unwrap();
    let create_provider_resp = app.clone().oneshot(create_provider_req).await.unwrap();
    assert_eq!(create_provider_resp.status(), StatusCode::CREATED);
    let create_provider_json: Value = serde_json::from_slice(&axum::body::to_bytes(create_provider_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(create_provider_json["provider_tag"], "openai_global");
    assert_eq!(create_provider_json["api_key_preview"], "sk-...8899");

    // =======================================================================
    // Scenario 2: Project Owner Configures Workspace-Wide Inference Override
    // =======================================================================
    let put_proj_override_req = Request::builder()
        .method("PUT")
        .uri(format!("/api/v1/projects/{project_id}/inference"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "provider_tag": "anthropic_project",
            "api_key": "sk-ant-project-workspace-key-7766",
            "model_id": "claude-3-7-sonnet-20250219",
            "temperature": 0.3
        }"#))
        .unwrap();
    let put_proj_override_resp = app.clone().oneshot(put_proj_override_req).await.unwrap();
    assert_eq!(put_proj_override_resp.status(), StatusCode::OK);
    let put_proj_override_json: Value = serde_json::from_slice(&axum::body::to_bytes(put_proj_override_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(put_proj_override_json["provider_tag"], "anthropic_project");
    assert_eq!(put_proj_override_json["api_key_preview"], "sk-...7766");
    assert_eq!(put_proj_override_json["temperature"], 0.3);

    // =======================================================================
    // Scenario 3: Maintainer Customizes Agent System Prompt & Temperature
    // =======================================================================
    let patch_agent_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "custom_prompt": "You are a specialized Kubernetes bare-metal automation expert.",
            "temperature": 0.2,
            "is_active": true
        }"#))
        .unwrap();
    let patch_agent_resp = app.clone().oneshot(patch_agent_req).await.unwrap();
    assert_eq!(patch_agent_resp.status(), StatusCode::OK);
    let patch_agent_json: Value = serde_json::from_slice(&axum::body::to_bytes(patch_agent_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(patch_agent_json["prompt_source"], "custom");
    assert_eq!(patch_agent_json["is_active"], true);

    // Verify GET single agent returns full prompt
    let get_agent_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .body(Body::empty())
        .unwrap();
    let get_agent_resp = app.clone().oneshot(get_agent_req).await.unwrap();
    assert_eq!(get_agent_resp.status(), StatusCode::OK);
    let get_agent_json: Value = serde_json::from_slice(&axum::body::to_bytes(get_agent_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(get_agent_json["effective_prompt"], "You are a specialized Kubernetes bare-metal automation expert.");

    // =======================================================================
    // Scenario 4: Platform Admin Adjusts Persistent Runtime Settings
    // =======================================================================
    let patch_settings_req = Request::builder()
        .method("PATCH")
        .uri("/api/v1/admin/config/settings")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "server.cors_allowed_origins": ["https://console.forma.cloud"],
            "microvm.default_timeout_secs": 600,
            "logging.level": "warn"
        }"#))
        .unwrap();
    let patch_settings_resp = app.clone().oneshot(patch_settings_req).await.unwrap();
    assert_eq!(patch_settings_resp.status(), StatusCode::OK);
    let patch_settings_json: Value = serde_json::from_slice(&axum::body::to_bytes(patch_settings_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(patch_settings_json["microvm.default_timeout_secs"], 600);
    assert_eq!(patch_settings_json["logging.level"], "warn");

    // =======================================================================
    // Scenario 5: User Updates Email and Rotates Password
    // =======================================================================
    // 5a. Patch email
    let patch_email_req = Request::builder()
        .method("PATCH")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"email":"bob.architect@forma.dev"}"#))
        .unwrap();
    let patch_email_resp = app.clone().oneshot(patch_email_req).await.unwrap();
    assert_eq!(patch_email_resp.status(), StatusCode::OK);
    let patch_email_json: Value = serde_json::from_slice(&axum::body::to_bytes(patch_email_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(patch_email_json["email"], "bob.architect@forma.dev");

    // 5b. Change password
    let change_pwd_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/me/password")
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "current_password": "BobSecret2026!",
            "new_password": "BobBrandNewSecret2026!"
        }"#))
        .unwrap();
    let change_pwd_resp = app.clone().oneshot(change_pwd_req).await.unwrap();
    assert_eq!(change_pwd_resp.status(), StatusCode::OK);
    let change_pwd_json: Value = serde_json::from_slice(&axum::body::to_bytes(change_pwd_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    let bob_new_token = change_pwd_json["token"].as_str().unwrap().to_string();

    // 5c. Old token is rejected
    let test_old_tok = Request::builder()
        .method("GET")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .body(Body::empty())
        .unwrap();
    let test_old_resp = app.clone().oneshot(test_old_tok).await.unwrap();
    assert_eq!(test_old_resp.status(), StatusCode::UNAUTHORIZED);

    // 5d. New token is accepted
    let test_new_tok = Request::builder()
        .method("GET")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {bob_new_token}"))
        .body(Body::empty())
        .unwrap();
    let test_new_resp = app.clone().oneshot(test_new_tok).await.unwrap();
    assert_eq!(test_new_resp.status(), StatusCode::OK);

    // =======================================================================
    // Scenario 6: Full 3-Tier Credential Resolution & Failover Cascade
    // =======================================================================
    // Tier 1: Agent override (put agent override for Orchestrator)
    let put_agent_override_req = Request::builder()
        .method("PUT")
        .uri(format!("/api/v1/projects/{project_id}/inference/agents/orchestrator"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_new_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "provider_tag": "gemini_specialized",
            "api_key": "sk-gemini-orchestrator-key-1122",
            "model_id": "gemini-2.0-flash",
            "temperature": 0.1
        }"#))
        .unwrap();
    let put_agent_override_resp = app.clone().oneshot(put_agent_override_req).await.unwrap();
    assert_eq!(put_agent_override_resp.status(), StatusCode::OK);

    // Orchestrator resolves to Tier 1 (Agent override)
    let res_orch = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Orchestrator).await.unwrap();
    assert_eq!(res_orch.source, "agent_override");
    assert_eq!(res_orch.model_id, "gemini-2.0-flash");
    assert_eq!(res_orch.api_key.as_ref().unwrap().expose_secret(), "sk-gemini-orchestrator-key-1122");

    // Execution agent (has no agent override) resolves to Tier 2 (Project override)
    let res_exec = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Execution).await.unwrap();
    assert_eq!(res_exec.source, "project_override");
    assert_eq!(res_exec.model_id, "claude-3-7-sonnet-20250219");
    assert_eq!(res_exec.api_key.as_ref().unwrap().expose_secret(), "sk-ant-project-workspace-key-7766");

    // Other project workspace (has no project overrides) resolves to Tier 3 (Global provider)
    let other_proj = "project-other-corp";
    sqlx::query("INSERT INTO project_workspaces (id, user_id, owner_id, name, dek_encrypted, dek_nonce) VALUES (?, ?, ?, 'OtherCorp', X'00', X'00')")
        .bind(other_proj)
        .bind(admin_id)
        .bind(admin_id)
        .execute(pool)
        .await
        .unwrap();

    let res_other = resolve_credentials_for_dispatch(pool, master_key, Some(other_proj), AgentRole::CustomerComm).await.unwrap();
    assert_eq!(res_other.source, "global_default");
    assert_eq!(res_other.model_id, "gpt-4o");
    assert_eq!(res_other.api_key.as_ref().unwrap().expose_secret(), "sk-platform-openai-global-secret-key-8899");
}
