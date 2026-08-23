// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for user self-service profile and credential management.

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
async fn test_user_profile_and_password_rotation_lifecycle() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_user_profile.db");
    let redb_path = tmp.path().join("test_user_profile.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());
    let pool = state.db.pool();

    // 1. Seed users: User Alice and User Bob
    let salt_alice = backend_engine::storage::kdf::generate_salt();
    let hash_alice = backend_engine::storage::kdf::derive_password_hash("OldPassword123!", &salt_alice).unwrap();
    let alice_id = "user-alice-1";

    let salt_bob = backend_engine::storage::kdf::generate_salt();
    let hash_bob = backend_engine::storage::kdf::derive_password_hash("BobPass123!", &salt_bob).unwrap();
    let bob_id = "user-bob-2";

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'alice', 'alice@forma.dev', ?, ?, 'maintainer', 1)")
        .bind(alice_id)
        .bind(hash_alice.expose_secret())
        .bind(&salt_alice[..])
        .execute(pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO users (id, username, email, password_hash, kek_salt, platform_role, is_active) VALUES (?, 'bob', 'bob@forma.dev', ?, ?, 'maintainer', 1)")
        .bind(bob_id)
        .bind(hash_bob.expose_secret())
        .bind(&salt_bob[..])
        .execute(pool)
        .await
        .unwrap();

    // Login Alice
    let login_alice = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"alice","password":"OldPassword123!"}"#))
        .unwrap();
    let resp_alice = app.clone().oneshot(login_alice).await.unwrap();
    let alice_json: Value = serde_json::from_slice(&axum::body::to_bytes(resp_alice.into_body(), usize::MAX).await.unwrap()).unwrap();
    let initial_token = alice_json["token"].as_str().unwrap().to_string();

    // 2. GET /api/v1/auth/me
    let me_req = Request::builder()
        .method("GET")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {initial_token}"))
        .body(Body::empty())
        .unwrap();
    let me_resp = app.clone().oneshot(me_req).await.unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);
    let me_json: Value = serde_json::from_slice(&axum::body::to_bytes(me_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(me_json["username"], "alice");
    assert_eq!(me_json["email"], "alice@forma.dev");

    // 3. Email update validation (Table-driven)
    struct EmailTestCase {
        name: &'static str,
        email: &'static str,
        expected_status: StatusCode,
    }

    let email_cases = vec![
        EmailTestCase {
            name: "Invalid email (no @)",
            email: "invalid-email-address",
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
        EmailTestCase {
            name: "Duplicate email (taken by bob)",
            email: "bob@forma.dev",
            expected_status: StatusCode::CONFLICT,
        },
        EmailTestCase {
            name: "Valid new email",
            email: "alice.new@forma.dev",
            expected_status: StatusCode::OK,
        },
    ];

    for tc in email_cases {
        let req = Request::builder()
            .method("PATCH")
            .uri("/api/v1/auth/me")
            .header(header::AUTHORIZATION, format!("Bearer {initial_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(r#"{{"email":"{}"}}"#, tc.email)))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(
            resp.status(),
            tc.expected_status,
            "Email test case '{}' failed: expected {}, got {}",
            tc.name,
            tc.expected_status,
            resp.status()
        );
    }

    // 4. Password rotation validation (Table-driven)
    struct PasswordTestCase {
        name: &'static str,
        current_password: &'static str,
        new_password: &'static str,
        expected_status: StatusCode,
    }

    let password_cases = vec![
        PasswordTestCase {
            name: "Wrong current password",
            current_password: "WrongPassword999!",
            new_password: "NewValidPassword123!",
            expected_status: StatusCode::UNAUTHORIZED,
        },
        PasswordTestCase {
            name: "Too short new password (< 8 chars)",
            current_password: "OldPassword123!",
            new_password: "short",
            expected_status: StatusCode::UNPROCESSABLE_ENTITY,
        },
    ];

    for tc in password_cases {
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/auth/change-password")
            .header(header::AUTHORIZATION, format!("Bearer {initial_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(
                r#"{{"current_password":"{}","new_password":"{}"}}"#,
                tc.current_password, tc.new_password
            )))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(
            resp.status(),
            tc.expected_status,
            "Password test case '{}' failed: expected {}, got {}",
            tc.name,
            tc.expected_status,
            resp.status()
        );
    }

    // 5. Successful password rotation
    let change_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/change-password")
        .header(header::AUTHORIZATION, format!("Bearer {initial_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "current_password": "OldPassword123!",
            "new_password": "BrandNewPassword2026!"
        }"#))
        .unwrap();
    let change_resp = app.clone().oneshot(change_req).await.unwrap();
    assert_eq!(change_resp.status(), StatusCode::OK);
    let change_json: Value = serde_json::from_slice(&axum::body::to_bytes(change_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(change_json["status"], "password_changed");
    let new_token = change_json["token"].as_str().unwrap().to_string();

    // 6. Old token MUST be revoked and rejected (401 Unauthorized)
    let old_token_req = Request::builder()
        .method("GET")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {initial_token}"))
        .body(Body::empty())
        .unwrap();
    let old_token_resp = app.clone().oneshot(old_token_req).await.unwrap();
    assert_eq!(old_token_resp.status(), StatusCode::UNAUTHORIZED);

    // 7. New token MUST succeed
    let new_token_req = Request::builder()
        .method("GET")
        .uri("/api/v1/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {new_token}"))
        .body(Body::empty())
        .unwrap();
    let new_token_resp = app.clone().oneshot(new_token_req).await.unwrap();
    assert_eq!(new_token_resp.status(), StatusCode::OK);

    // 8. Can login with new password
    let login_new = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"username":"alice","password":"BrandNewPassword2026!"}"#))
        .unwrap();
    let login_new_resp = app.clone().oneshot(login_new).await.unwrap();
    assert_eq!(login_new_resp.status(), StatusCode::OK);
}
