// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for multi-user project RBAC and collaboration.

use backend_engine::{create_router, AppState, EngineConfig};
use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn test_table_driven_project_rbac_and_collaboration() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_rbac.db");
    let redb_path = tmp.path().join("test_rbac_session.redb");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    // 1. Register User A (Alice - Owner), User B (Bob - Maintainer), User C (Carol - Guest), User D (Dave - Unrelated)
    async fn register_and_login(app: &axum::Router, username: &str, email: &str) -> (String, String) {
        let reg_body = serde_json::json!({
            "username": username,
            "email": email,
            "password": "Password123!"
        });
        let reg_req = Request::builder()
            .method("POST")
            .uri("/api/v1/auth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(reg_body.to_string()))
            .unwrap();
        let res = app.clone().oneshot(reg_req).await.unwrap();
        let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
        let reg_json: Value = serde_json::from_slice(&body_bytes).unwrap();
        let user_id = reg_json["user_id"].as_str().unwrap().to_string();

        let login_body = serde_json::json!({
            "username": username,
            "password": "Password123!"
        });
        let login_req = Request::builder()
            .method("POST")
            .uri("/api/v1/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(login_body.to_string()))
            .unwrap();
        let res = app.clone().oneshot(login_req).await.unwrap();
        let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
        let login_json: Value = serde_json::from_slice(&body_bytes).unwrap();
        let token = login_json["token"].as_str().unwrap().to_string();

        (user_id, token)
    }

    let (_alice_id, alice_token) = register_and_login(&app, "alice_rbac", "alice_rbac@forma.dev").await;
    let (bob_id, bob_token) = register_and_login(&app, "bob_rbac", "bob_rbac@forma.dev").await;
    let (carol_id, carol_token) = register_and_login(&app, "carol_rbac", "carol_rbac@forma.dev").await;
    let (_dave_id, dave_token) = register_and_login(&app, "dave_rbac", "dave_rbac@forma.dev").await;

    // 2. Alice creates project "alpha"
    let create_proj_req = Request::builder()
        .method("POST")
        .uri("/api/v1/projects")
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"name":"alpha","description":"Test project alpha"}"#))
        .unwrap();

    let res = app.clone().oneshot(create_proj_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let proj_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let project_id = proj_json["id"].as_str().unwrap();

    // 3. Alice adds Bob as Maintainer and Carol as Guest
    let add_bob_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"user_id":"{bob_id}","project_role":"maintainer"}}"#)))
        .unwrap();

    let res = app.clone().oneshot(add_bob_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let add_carol_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"user_id":"{carol_id}","project_role":"guest"}}"#)))
        .unwrap();

    let res = app.clone().oneshot(add_carol_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // 4. Test Table: Access Matrix
    struct AccessCase {
        name: &'static str,
        token: String,
        method: &'static str,
        uri_suffix: &'static str,
        body: Option<&'static str>,
        expected_status: StatusCode,
    }

    let cases = vec![
        AccessCase {
            name: "Alice (Owner) can get project",
            token: alice_token.clone(),
            method: "GET",
            uri_suffix: "",
            body: None,
            expected_status: StatusCode::OK,
        },
        AccessCase {
            name: "Bob (Maintainer) can get project",
            token: bob_token.clone(),
            method: "GET",
            uri_suffix: "",
            body: None,
            expected_status: StatusCode::OK,
        },
        AccessCase {
            name: "Carol (Guest) can get project",
            token: carol_token.clone(),
            method: "GET",
            uri_suffix: "",
            body: None,
            expected_status: StatusCode::OK,
        },
        AccessCase {
            name: "Dave (Non-member) gets 404 on direct access (IDOR protection)",
            token: dave_token.clone(),
            method: "GET",
            uri_suffix: "",
            body: None,
            expected_status: StatusCode::NOT_FOUND,
        },
        AccessCase {
            name: "Bob (Maintainer) cannot delete project (Owner only)",
            token: bob_token.clone(),
            method: "DELETE",
            uri_suffix: "",
            body: None,
            expected_status: StatusCode::FORBIDDEN,
        },
        AccessCase {
            name: "Carol (Guest) cannot add members (Owner only)",
            token: carol_token.clone(),
            method: "POST",
            uri_suffix: "/members",
            body: Some(r#"{"user_id":"some-id","project_role":"guest"}"#),
            expected_status: StatusCode::FORBIDDEN,
        },
    ];

    for tc in cases {
        let uri = format!("/api/v1/projects/{project_id}{}", tc.uri_suffix);
        let mut builder = Request::builder()
            .method(tc.method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {}", tc.token));

        if tc.body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }

        let req = builder
            .body(tc.body.map(|b| Body::from(b)).unwrap_or(Body::empty()))
            .unwrap();

        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(
            res.status(),
            tc.expected_status,
            "Failed access case: '{}' expected {:?}, got {:?}",
            tc.name,
            tc.expected_status,
            res.status()
        );
    }
}
