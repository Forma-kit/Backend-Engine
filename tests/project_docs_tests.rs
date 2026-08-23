// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven integration tests for Central Memory lazy-init, Document CRUD, and optimistic concurrency locking.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use backend_engine::{create_router, AppState, EngineConfig};
use serde_json::Value;
use tempfile::tempdir;
use tower::ServiceExt;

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

#[tokio::test]
async fn test_memory_lazy_init_and_doc_optimistic_locking() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_docs.db");
    let redb_path = tmp.path().join("test_docs_session.redb");
    let storage_dir = tmp.path().join("storage");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();
    config.storage.root_dir = storage_dir.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    let (_alice_id, alice_token) = register_and_login(&app, "alice_doc", "alice_doc@forma.dev").await;
    let (_carol_id, carol_token) = register_and_login(&app, "carol_doc", "carol_doc@forma.dev").await;

    // Alice creates project
    let create_proj_req = Request::builder()
        .method("POST")
        .uri("/api/v1/projects")
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"name":"doc-proj"}"#))
        .unwrap();
    let res = app.clone().oneshot(create_proj_req).await.unwrap();
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let proj_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let project_id = proj_json["id"].as_str().unwrap();

    // Alice adds Carol as Guest
    let add_carol_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"user_id":"{_carol_id}","project_role":"guest"}}"#)))
        .unwrap();
    let _ = app.clone().oneshot(add_carol_req).await.unwrap();

    // 1. Memory GET on project with no rows -> 200 OK with nulls (not 404)
    let get_mem_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/memory"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(get_mem_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let mem_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert!(mem_json["id"].is_null());

    // 2. Memory PATCH creates / upserts memory
    let patch_mem_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/memory"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"architecture_summary":"Axum + SQLite WAL microservice"}"#))
        .unwrap();
    let res = app.clone().oneshot(patch_mem_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let updated_mem_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(updated_mem_json["architecture_summary"], "Axum + SQLite WAL microservice");

    // 3. Document creation -> version=1
    let create_doc_body = serde_json::json!({
        "title": "System Architecture",
        "slug": "arch-overview",
        "doc_type": "architecture_spec",
        "content_markdown": "# System Architecture\nInitial version."
    });
    let create_doc_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/docs"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(create_doc_body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(create_doc_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let doc_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let doc_id = doc_json["id"].as_str().unwrap();
    assert_eq!(doc_json["version"], 1);

    // 4. Duplicate slug -> 409 Conflict
    let dup_doc_body = serde_json::json!({
        "title": "Another Doc",
        "slug": "arch-overview",
        "doc_type": "general_doc",
        "content_markdown": "Duplicate slug test"
    });
    let dup_doc_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/docs"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(dup_doc_body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(dup_doc_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);

    // 5. Update doc with matching expected_version=1 -> version increments to 2
    let update_doc_body = serde_json::json!({
        "content_markdown": "# System Architecture\nUpdated version 2.",
        "expected_version": 1
    });
    let update_doc_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/docs/{doc_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(update_doc_body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(update_doc_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let doc_v2: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(doc_v2["version"], 2);

    // 6. Update doc with stale expected_version=1 -> 409 Conflict
    let stale_update_body = serde_json::json!({
        "content_markdown": "Stale update attempt",
        "expected_version": 1
    });
    let stale_update_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/docs/{doc_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(stale_update_body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(stale_update_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);

    // 7. Carol (Guest) can read doc -> 200 OK
    let guest_get_doc_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/docs/{doc_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(guest_get_doc_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 8. Carol (Guest) cannot create doc -> 403 Forbidden
    let guest_create_doc_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/docs"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{
            "title": "Guest Doc",
            "slug": "guest-doc",
            "doc_type": "general_doc",
            "content_markdown": "forbidden"
        }"#))
        .unwrap();
    let res = app.clone().oneshot(guest_create_doc_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}
