// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for dynamic LLM inference governance and agent configuration.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use backend_engine::{
    create_router,
    db::models::{mask_api_key, AgentRole},
    inference::registry::resolve_credentials_for_dispatch,
    AppState, EngineConfig,
};
use secrecy::ExposeSecret;
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn test_table_driven_api_key_masking() {
    struct TestCase {
        input: &'static str,
        expected: &'static str,
    }

    let test_cases = vec![
        TestCase {
            input: "sk-ant-api03-123456789Ab3X",
            expected: "sk-...Ab3X",
        },
        TestCase {
            input: "sk-proj-99887766554433221100Xy9Z",
            expected: "sk-...Xy9Z",
        },
        TestCase {
            input: "abcd",
            expected: "sk-...abcd",
        },
        TestCase {
            input: "12",
            expected: "sk-...12",
        },
        TestCase {
            input: "",
            expected: "",
        },
        TestCase {
            input: "   ",
            expected: "",
        },
    ];

    for tc in test_cases {
        let actual = mask_api_key(tc.input);
        assert_eq!(
            actual, tc.expected,
            "Masking '{}' should yield '{}' but got '{}'",
            tc.input, tc.expected, actual
        );
    }
}

#[tokio::test]
async fn test_three_tier_credential_resolution_cascade() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_inference.db");
    let redb_path = tmp.path().join("test_inference.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let pool = state.db.pool();
    let master_key = state.master_key.expose_secret();

    // Seed admin user and project
    let admin_id = "admin-1";
    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role) VALUES (?, 'admin', 'admin@forma.dev', 'hash', X'00', 'admin')")
        .bind(admin_id)
        .execute(pool)
        .await
        .unwrap();

    let project_id = "project-alpha-1";
    sqlx::query("INSERT INTO project_workspaces (id, user_id, owner_id, name, dek_encrypted, dek_nonce) VALUES (?, ?, ?, 'Alpha', X'00', X'00')")
        .bind(project_id)
        .bind(admin_id)
        .bind(admin_id)
        .execute(pool)
        .await
        .unwrap();

    // 1. Initially without DB providers -> resolves to TOML fallback
    let res1 = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Orchestrator).await;
    assert!(res1.is_ok(), "Fallback to TOML should succeed when DB is empty");
    let r1 = res1.unwrap();
    assert_eq!(r1.source, "toml_fallback");

    // 2. Add global provider (Tier 3)
    let (enc_global, nonce_global) = backend_engine::storage::kdf::encrypt_api_key(master_key, "sk-global-key-1234").unwrap();
    let global_provider = backend_engine::db::models::GlobalInferenceProvider {
        id: "gp-1".into(),
        provider_tag: "openai".into(),
        driver: "openai".into(),
        api_base_url: None,
        api_key_encrypted: Some(enc_global),
        api_key_nonce: Some(nonce_global),
        api_version: None,
        default_model_id: Some("gpt-4o-global".into()),
        is_enabled: true,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        created_by_user_id: admin_id.into(),
    };
    backend_engine::db::inference::insert_global_provider(pool, &global_provider).await.unwrap();

    let res2 = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Orchestrator).await.unwrap();
    assert_eq!(res2.source, "global_default");
    assert_eq!(res2.model_id, "gpt-4o-global");
    assert_eq!(res2.api_key.as_ref().unwrap().expose_secret(), "sk-global-key-1234");

    // 3. Add project-wide override (Tier 2)
    let (enc_proj, nonce_proj) = backend_engine::storage::kdf::encrypt_api_key(master_key, "sk-project-key-5678").unwrap();
    let project_override = backend_engine::db::models::ProjectInferenceOverride {
        id: "po-1".into(),
        project_id: project_id.into(),
        agent_role: None,
        provider_tag: "anthropic".into(),
        api_base_url: None,
        api_key_encrypted: Some(enc_proj),
        api_key_nonce: Some(nonce_proj),
        model_id: Some("claude-3-7-sonnet-project".into()),
        temperature: Some(0.5),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        updated_by_user_id: admin_id.into(),
    };
    backend_engine::db::inference::upsert_project_inference_override(pool, &project_override).await.unwrap();

    let res3 = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Orchestrator).await.unwrap();
    assert_eq!(res3.source, "project_override");
    assert_eq!(res3.model_id, "claude-3-7-sonnet-project");
    assert_eq!(res3.api_key.as_ref().unwrap().expose_secret(), "sk-project-key-5678");

    // 4. Add agent-specific override for Design agent (Tier 1)
    let (enc_agent, nonce_agent) = backend_engine::storage::kdf::encrypt_api_key(master_key, "sk-design-agent-9999").unwrap();
    let agent_override = backend_engine::db::models::ProjectInferenceOverride {
        id: "ao-1".into(),
        project_id: project_id.into(),
        agent_role: Some("design".into()),
        provider_tag: "gemini".into(),
        api_base_url: None,
        api_key_encrypted: Some(enc_agent),
        api_key_nonce: Some(nonce_agent),
        model_id: Some("gemini-2.0-flash-agent".into()),
        temperature: Some(0.2),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        updated_by_user_id: admin_id.into(),
    };
    backend_engine::db::inference::upsert_project_inference_override(pool, &agent_override).await.unwrap();

    // Design agent gets Tier 1
    let res_design = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Design).await.unwrap();
    assert_eq!(res_design.source, "agent_override");
    assert_eq!(res_design.model_id, "gemini-2.0-flash-agent");
    assert_eq!(res_design.api_key.as_ref().unwrap().expose_secret(), "sk-design-agent-9999");

    // Orchestrator still gets Tier 2 (project override)
    let res_orch = resolve_credentials_for_dispatch(pool, master_key, Some(project_id), AgentRole::Orchestrator).await.unwrap();
    assert_eq!(res_orch.source, "project_override");
    assert_eq!(res_orch.model_id, "claude-3-7-sonnet-project");

    // Other project gets Tier 3 (global default)
    let other_project_id = "project-beta-2";
    sqlx::query("INSERT INTO project_workspaces (id, user_id, owner_id, name, dek_encrypted, dek_nonce) VALUES (?, ?, ?, 'Beta', X'00', X'00')")
        .bind(other_project_id)
        .bind(admin_id)
        .bind(admin_id)
        .execute(pool)
        .await
        .unwrap();

    let res_other = resolve_credentials_for_dispatch(pool, master_key, Some(other_project_id), AgentRole::Design).await.unwrap();
    assert_eq!(res_other.source, "global_default");
    assert_eq!(res_other.model_id, "gpt-4o-global");
}

#[tokio::test]
async fn test_table_driven_provider_crud_and_cascade_check() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_crud.db");
    let redb_path = tmp.path().join("test_crud.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    // Register admin user
    let salt = backend_engine::storage::kdf::generate_salt();
    let hashed = backend_engine::storage::kdf::derive_password_hash("AdminPass123!", &salt).unwrap();
    let admin_id = "admin-crud-1";

    sqlx::query(
        "INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'superadmin', 'admin@forma.dev', ?, ?, 'admin', 1)"
    )
    .bind(admin_id)
    .bind(hashed.expose_secret())
    .bind(&salt[..])
    .execute(state.db.pool())
    .await
    .unwrap();

    // Login as admin
    let login_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"superadmin","password":"AdminPass123!"}"#))
        .unwrap();

    let login_resp = app.clone().oneshot(login_req).await.unwrap();
    let body_bytes = axum::body::to_bytes(login_resp.into_body(), usize::MAX).await.unwrap();
    let login_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let token = login_json["token"].as_str().unwrap();

    // 1. Create global provider via POST /api/v1/admin/inference/providers
    let create_req = Request::builder()
        .method("POST")
        .uri("/api/v1/admin/inference/providers")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "provider_tag": "anthropic_global",
            "driver": "anthropic",
            "api_key": "sk-ant-test-supersecretkey1234",
            "default_model_id": "claude-3-7-sonnet-20250219",
            "is_enabled": true
        }"#))
        .unwrap();

    let create_resp = app.clone().oneshot(create_req).await.unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let create_bytes = axum::body::to_bytes(create_resp.into_body(), usize::MAX).await.unwrap();
    let create_json: Value = serde_json::from_slice(&create_bytes).unwrap();

    let provider_id = create_json["id"].as_str().unwrap();
    assert_eq!(create_json["provider_tag"], "anthropic_global");
    assert_eq!(create_json["api_key_preview"], "sk-...1234");
    assert!(create_json.get("api_key").is_none(), "Raw API key must NEVER be in response");

    // 2. Duplicate provider_tag returns 409 Conflict
    let dup_req = Request::builder()
        .method("POST")
        .uri("/api/v1/admin/inference/providers")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "provider_tag": "anthropic_global",
            "driver": "anthropic"
        }"#))
        .unwrap();
    let dup_resp = app.clone().oneshot(dup_req).await.unwrap();
    assert_eq!(dup_resp.status(), StatusCode::CONFLICT);

    // 3. List providers via GET /api/v1/admin/inference/providers
    let list_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/inference/providers")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let list_resp = app.clone().oneshot(list_req).await.unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_bytes = axum::body::to_bytes(list_resp.into_body(), usize::MAX).await.unwrap();
    let list_json: Value = serde_json::from_slice(&list_bytes).unwrap();
    let list_arr = list_json.as_array().unwrap();
    assert!(!list_arr.is_empty());
    assert_eq!(list_arr[0]["api_key_preview"], "sk-...1234");

    // 4. Update provider via PATCH
    let patch_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/admin/inference/providers/{provider_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"default_model_id":"claude-3-5-haiku-20241022"}"#))
        .unwrap();
    let patch_resp = app.clone().oneshot(patch_req).await.unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patch_bytes = axum::body::to_bytes(patch_resp.into_body(), usize::MAX).await.unwrap();
    let patch_json: Value = serde_json::from_slice(&patch_bytes).unwrap();
    assert_eq!(patch_json["default_model_id"], "claude-3-5-haiku-20241022");

    // 5. Delete provider via DELETE
    let delete_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/admin/inference/providers/{provider_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let delete_resp = app.clone().oneshot(delete_req).await.unwrap();
    assert_eq!(delete_resp.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn test_agent_prompt_customization_and_rbac() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_agent_prompts.db");
    let redb_path = tmp.path().join("test_agent_prompts.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());
    let pool = state.db.pool();

    // 1. Seed Owner and Guest users
    let salt = backend_engine::storage::kdf::generate_salt();
    let hashed = backend_engine::storage::kdf::derive_password_hash("Password123!", &salt).unwrap();
    let owner_id = "owner-uuid-1";
    let guest_id = "guest-uuid-2";

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'owner_alice', 'alice@forma.dev', ?, ?, 'maintainer', 1)")
        .bind(owner_id)
        .bind(hashed.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'guest_bob', 'bob@forma.dev', ?, ?, 'guest', 1)")
        .bind(guest_id)
        .bind(hashed.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    let project_id = "project-custom-prompts-1";
    sqlx::query("INSERT INTO project_workspaces (id, user_id, owner_id, name, dek_encrypted, dek_nonce) VALUES (?, ?, ?, 'PromptProject', X'00', X'00')")
        .bind(project_id)
        .bind(owner_id)
        .bind(owner_id)
        .execute(pool)
        .await
        .unwrap();

    // Add Bob as Guest member
    sqlx::query("INSERT INTO project_members (project_id, user_id, project_role, granted_by_user_id) VALUES (?, ?, 'guest', ?)")
        .bind(project_id)
        .bind(guest_id)
        .bind(owner_id)
        .execute(pool)
        .await
        .unwrap();

    // Login Alice (Owner)
    let login_alice = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"owner_alice","password":"Password123!"}"#))
        .unwrap();
    let resp_alice = app.clone().oneshot(login_alice).await.unwrap();
    let alice_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_alice.into_body(), usize::MAX).await.unwrap()).unwrap();
    let alice_token = alice_json["token"].as_str().unwrap();

    // Login Bob (Guest)
    let login_bob = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"guest_bob","password":"Password123!"}"#))
        .unwrap();
    let resp_bob = app.clone().oneshot(login_bob).await.unwrap();
    let bob_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_bob.into_body(), usize::MAX).await.unwrap()).unwrap();
    let bob_token = bob_json["token"].as_str().unwrap();

    // 2. List all 7 agents on project (GET /api/v1/projects/:id/agents)
    let list_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/agents"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let list_resp = app.clone().oneshot(list_req).await.unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_json: Value = serde_json::from_slice(&axum::body::to_bytes(list_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    let agents_arr = list_json.as_array().unwrap();
    assert_eq!(agents_arr.len(), 7);
    assert_eq!(agents_arr[0]["prompt_source"], "platform_default");

    // 3. Guest patches agent prompt -> 403 Forbidden
    let guest_patch = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"custom_prompt":"Unauthorized change"}"#))
        .unwrap();
    let guest_resp = app.clone().oneshot(guest_patch).await.unwrap();
    assert_eq!(guest_resp.status(), StatusCode::FORBIDDEN);

    // 4. Validation: Prompt > 64 KiB -> 422
    let large_prompt = "A".repeat(70000);
    let large_body = serde_json::json!({ "custom_prompt": large_prompt });
    let large_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(large_body.to_string()))
        .unwrap();
    let large_resp = app.clone().oneshot(large_req).await.unwrap();
    assert_eq!(large_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 5. Validation: Temperature outside [0.0, 2.0] -> 422
    let temp_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"temperature":2.5}"#))
        .unwrap();
    let temp_resp = app.clone().oneshot(temp_req).await.unwrap();
    assert_eq!(temp_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Owner customizes Design agent prompt and temperature
    let valid_patch = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "custom_prompt": "You are a specialized Cloud Infrastructure Architect for Bare-Metal.",
            "model_id": "claude-3-7-sonnet-20250219",
            "temperature": 0.4,
            "is_active": true
        }"#))
        .unwrap();
    let patch_resp = app.clone().oneshot(valid_patch).await.unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patch_json: Value = serde_json::from_slice(&axum::body::to_bytes(patch_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(patch_json["prompt_source"], "custom");
    assert_eq!(patch_json["is_active"], true);
    assert_eq!(patch_json["temperature"], 0.4);

    // 7. Get single agent config with full effective prompt
    let get_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}")) // Guest CAN read
        .body(Body::empty())
        .unwrap();
    let get_resp = app.clone().oneshot(get_req).await.unwrap();
    assert_eq!(get_resp.status(), StatusCode::OK);
    let get_json: Value = serde_json::from_slice(&axum::body::to_bytes(get_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(get_json["prompt_source"], "custom");
    assert_eq!(get_json["effective_prompt"], "You are a specialized Cloud Infrastructure Architect for Bare-Metal.");

    // 8. Reset prompt back to platform default
    let reset_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/projects/{project_id}/agents/design/prompt"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let reset_resp = app.clone().oneshot(reset_req).await.unwrap();
    assert_eq!(reset_resp.status(), StatusCode::OK);
    let reset_json: Value = serde_json::from_slice(&axum::body::to_bytes(reset_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(reset_json["status"], "reset");
    assert_eq!(reset_json["prompt_source"], "platform_default");

    // 9. Verify single agent reverted to platform default
    let get_revert_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/agents/design"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let get_revert_resp = app.clone().oneshot(get_revert_req).await.unwrap();
    assert_eq!(get_revert_resp.status(), StatusCode::OK);
    let revert_json: Value = serde_json::from_slice(&axum::body::to_bytes(get_revert_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(revert_json["prompt_source"], "platform_default");
    assert!(revert_json["effective_prompt"].as_str().unwrap().contains("Design Agent"));
}

