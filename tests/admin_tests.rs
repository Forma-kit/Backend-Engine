// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for platform administration and last-admin guard.

use backend_engine::{
    create_router, AppState, EngineConfig,
};
use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use secrecy::ExposeSecret;
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn test_admin_governance_and_last_admin_guard() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_admin.db");
    let redb_path = tmp.path().join("test_admin_session.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    // 1. Fetch the generated bootstrap key from DB
    let _bootstrap_row: (String,) = sqlx::query_as("SELECT key_hash FROM bootstrap_keys WHERE is_claimed = 0")
        .fetch_one(state.db.pool())
        .await
        .expect("Fetch bootstrap key");

    // Manually register an admin user
    let salt = backend_engine::storage::kdf::generate_salt();
    let hashed = backend_engine::storage::kdf::derive_password_hash("AdminPass123!", &salt).unwrap();
    let admin_id = "admin-user-uuid-1";

    sqlx::query(
        "INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, ?, ?, ?, ?, 'admin', 1)"
    )
    .bind(admin_id)
    .bind("superadmin")
    .bind("admin@forma.dev")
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

    let res = app.clone().oneshot(login_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let login_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let admin_token = login_json["token"].as_str().unwrap();

    // 2. Register standard user
    let reg_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"alice","email":"alice@example.com","password":"AlicePassword123!"}"#))
        .unwrap();

    let res = app.clone().oneshot(reg_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let reg_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let alice_id = reg_json["user_id"].as_str().unwrap();

    // Login as Alice (Maintainer)
    let alice_login_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"alice","password":"AlicePassword123!"}"#))
        .unwrap();

    let res = app.clone().oneshot(alice_login_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let alice_login_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let alice_token = alice_login_json["token"].as_str().unwrap();

    // 3. Alice attempts to query admin endpoint -> expect 403 Forbidden
    let forbidden_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/users")
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(forbidden_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 4. Admin queries admin endpoint -> expect 200 OK
    let admin_list_req = Request::builder()
        .method("GET")
        .uri("/api/v1/admin/users")
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(admin_list_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 5. Demoting sole admin -> expect 422 Unprocessable Entity (last-admin guard)
    let demote_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/admin/users/{admin_id}/role"))
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"platform_role":"guest"}"#))
        .unwrap();

    let res = app.clone().oneshot(demote_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Promote Alice to Admin
    let promote_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/admin/users/{alice_id}/role"))
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"platform_role":"admin"}"#))
        .unwrap();

    let res = app.clone().oneshot(promote_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 7. Now demoting original admin succeeds because Alice is also an active admin
    let demote_again_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/admin/users/{admin_id}/role"))
        .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"platform_role":"maintainer"}"#))
        .unwrap();

    let res = app.clone().oneshot(demote_again_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
