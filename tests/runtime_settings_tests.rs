// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for dynamic runtime engine settings and CORS hot-reload.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use backend_engine::{
    create_router, AppState, EngineConfig,
};
use secrecy::ExposeSecret;
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn test_runtime_settings_lifecycle_and_restart_overlay() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_runtime.db");
    let redb_path = tmp.path().join("test_runtime.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config.clone()).await.expect("AppState initialized");
    let app = create_router(state.clone());
    let pool = state.db.pool();

    // 1. Seed admin and non-admin users
    let salt = backend_engine::storage::kdf::generate_salt();
    let hashed = backend_engine::storage::kdf::derive_password_hash("AdminPass123!", &salt).unwrap();
    let admin_id = "admin-settings-1";
    let user_id = "user-settings-2";

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'admin_user', 'admin@forma.dev', ?, ?, 'admin', 1)")
        .bind(admin_id)
        .bind(hashed.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'regular_user', 'user@forma.dev', ?, ?, 'maintainer', 1)")
        .bind(user_id)
        .bind(hashed.expose_secret())
        .bind(&salt[..])
        .execute(pool)
        .await
        .unwrap();

    // Login Admin
    let login_admin = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"admin_user","password":"AdminPass123!"}"#))
        .unwrap();
    let resp_admin = app.clone().oneshot(login_admin).await.unwrap();
    let admin_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_admin.into_body(), usize::MAX).await.unwrap()).unwrap();
    let admin_token = admin_json["token"].as_str().unwrap();

    // Login Non-Admin
    let login_user = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"regular_user","password":"AdminPass123!"}"#))
        .unwrap();
    let resp_user = app.clone().oneshot(login_user).await.unwrap();
    let user_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_user.into_body(), usize::MAX).await.unwrap()).unwrap();
    let user_token = user_json["token"].as_str().unwrap();

    // 2. Non-admin accessing settings -> 403 Forbidden
    let forbidden_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/config/settings")
        .header(header::AUTHORIZATION, format!("Bearer {user_token}"))
        .body(Body::empty())
        .unwrap();
    let forbidden_resp = app.clone().oneshot(forbidden_req).await.unwrap();
    assert_eq!(forbidden_resp.status(), StatusCode::FORBIDDEN);

    // 3. Admin reads default runtime settings
    let get_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/config/settings")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .body(Body::empty())
        .unwrap();
    let get_resp = app.clone().oneshot(get_req).await.unwrap();
    assert_eq!(get_resp.status(), StatusCode::OK);
    let get_json: Value = serde_json::from_slice(&axum::body::to_bytes(get_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(get_json["microvm.default_timeout_secs"], 300);

    // 4. Validation boundaries testing (Table-driven)
    struct ValidationTestCase {
        name: &'static str,
        payload: &'static str,
        expected_status: StatusCode,
    }

    let validation_cases = vec![
        ValidationTestCase {
            name: "Invalid CORS URI",
            payload: r#"{"server.cors_allowed_origins": ["ftp://invalid-cors", "bad origin"]}"#,
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
        ValidationTestCase {
            name: "Zero microvm timeout",
            payload: r#"{"microvm.default_timeout_secs": 0}"#,
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
        ValidationTestCase {
            name: "Excessive microvm timeout (> 86400)",
            payload: r#"{"microvm.default_timeout_secs": 999999}"#,
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
        ValidationTestCase {
            name: "Invalid logging level",
            payload: r#"{"logging.level": "extreme"}"#,
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
        ValidationTestCase {
            name: "Empty storage root dir",
            payload: r#"{"storage.root_dir": "  "}"#,
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
    ];

    for tc in validation_cases {
        let req = Request::builder()
            .method("PATCH")
            .uri("/api/v1/admin/config/settings")
            .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(tc.payload))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(
            resp.status(),
            tc.expected_status,
            "Validation case '{}' failed: expected {}, got {}",
            tc.name,
            tc.expected_status,
            resp.status()
        );
    }

    // 5. Valid PATCH settings update
    let valid_patch = Request::builder()
        .method("PATCH")
        .uri("/api/v1/admin/config/settings")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "server.cors_allowed_origins": ["https://console.forma.cloud", "https://app.forma.cloud"],
            "microvm.default_timeout_secs": 900,
            "storage.root_dir": "/mnt/forma/custom_storage",
            "logging.level": "debug"
        }"#))
        .unwrap();
    let patch_resp = app.clone().oneshot(valid_patch).await.unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patch_json: Value = serde_json::from_slice(&axum::body::to_bytes(patch_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(patch_json["microvm.default_timeout_secs"], 900);
    assert_eq!(patch_json["storage.root_dir"], "/mnt/forma/custom_storage");
    assert_eq!(patch_json["logging.level"], "debug");

    // Verify in-memory dynamic CORS updated immediately
    let current_cors = state.dynamic_cors_origins.read().await.clone();
    assert_eq!(current_cors, vec!["https://console.forma.cloud", "https://app.forma.cloud"]);

    // 6. Test GET /api/v1/admin/config/engine
    let engine_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/config/engine")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .body(Body::empty())
        .unwrap();
    let engine_resp = app.clone().oneshot(engine_req).await.unwrap();
    assert_eq!(engine_resp.status(), StatusCode::OK);
    let engine_json: Value = serde_json::from_slice(&axum::body::to_bytes(engine_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(engine_json["microvm"]["default_timeout_secs"], 900);
    assert_eq!(engine_json["storage"]["root_dir"], "/mnt/forma/custom_storage");

    // 7. Simulate restart by initializing a fresh AppState on the same database
    drop(app);
    drop(state);
    let restarted_state = AppState::new(config).await.expect("Restarted AppState initialized");
    assert_eq!(restarted_state.config.microvm.default_timeout_secs, 900, "Timeout should survive restart");
    assert_eq!(restarted_state.config.storage.root_dir, "/mnt/forma/custom_storage", "Storage root should survive restart");
    assert_eq!(
        *restarted_state.dynamic_cors_origins.read().await,
        vec!["https://console.forma.cloud", "https://app.forma.cloud"],
        "CORS allowed origins should survive restart"
    );
}
