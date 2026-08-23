// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::{create_router, AppState, EngineConfig};
use axum::{body::Body, http::{Request, StatusCode}};
use tower::ServiceExt;

#[tokio::test]
async fn test_auth_login_and_health_endpoints() {
    let tmp = tempfile::tempdir().unwrap();
    let redb_path = tmp.path().join("test_auth.redb");

    let config = EngineConfig {
        database: backend_engine::DatabaseConfig {
            driver: backend_engine::db::Driver::Sqlite,
            url: "sqlite::memory:".to_string(),
            redb_path: redb_path.to_str().unwrap().to_string(),
        },
        ..Default::default()
    };

    let state = AppState::new(config).await.expect("AppState init");
    let app = create_router(state);

    // 1. Health check
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);

    // 2. Register user
    let reg_body = serde_json::json!({
        "username": "admin",
        "email": "admin@forma.dev",
        "password": "Password123!"
    });

    let reg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&reg_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(reg_resp.status(), StatusCode::CREATED);

    // 3. Login
    let login_body = serde_json::json!({
        "username": "admin",
        "password": "Password123!"
    });

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&login_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
}
