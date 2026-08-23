// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit and integration tests for Task Chat lifecycle and RBAC enforcement.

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
async fn test_task_status_transitions_and_rbac() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_tasks.db");
    let redb_path = tmp.path().join("test_tasks_session.redb");
    let storage_dir = tmp.path().join("storage");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();
    config.storage.root_dir = storage_dir.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    let (_alice_id, alice_token) = register_and_login(&app, "alice_task", "alice_task@forma.dev").await;
    let (bob_id, bob_token) = register_and_login(&app, "bob_task", "bob_task@forma.dev").await;
    let (_carol_id, carol_token) = register_and_login(&app, "carol_task", "carol_task@forma.dev").await;
    let (_dave_id, dave_token) = register_and_login(&app, "dave_task", "dave_task@forma.dev").await;

    // Alice creates a project
    let create_proj_req = Request::builder()
        .method("POST")
        .uri("/api/v1/projects")
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"name":"task-proj","description":"Task test project"}"#))
        .unwrap();
    let res = app.clone().oneshot(create_proj_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let proj_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let project_id = proj_json["id"].as_str().unwrap();

    // Alice adds Bob as Maintainer
    let add_bob_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"user_id":"{bob_id}","project_role":"maintainer"}}"#)))
        .unwrap();
    let res = app.clone().oneshot(add_bob_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // Alice adds Carol as Guest
    let add_carol_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"user_id":"{_carol_id}","project_role":"guest"}}"#)))
        .unwrap();
    let res = app.clone().oneshot(add_carol_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // 1. Bob (Maintainer) creates a task
    let create_task_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/tasks"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"title":"Deploy Cluster","objective_summary":"Deploy 3-node HA"}"#))
        .unwrap();
    let res = app.clone().oneshot(create_task_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let task_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let task_id = task_json["id"].as_str().unwrap();
    assert_eq!(task_json["status"], "active");
    assert!(task_json["log_directory"].as_str().unwrap().contains("tasks"));

    // 2. Carol (Guest) attempts to create a task -> 403 Forbidden
    let guest_create_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/tasks"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"title":"Unauthorized Task"}"#))
        .unwrap();
    let res = app.clone().oneshot(guest_create_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 3. Dave (Non-member) attempts to list tasks -> 404 Not Found (IDOR protection)
    let non_member_list_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/tasks"))
        .header(header::AUTHORIZATION, format!("Bearer {dave_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(non_member_list_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // 4. Carol (Guest) can list tasks -> 200 OK
    let guest_list_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/tasks"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(guest_list_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 5. Valid status transitions: active -> paused -> active -> completed
    struct TransitionTest {
        status: &'static str,
        expected_code: StatusCode,
    }
    let transitions = vec![
        TransitionTest { status: "paused", expected_code: StatusCode::OK },
        TransitionTest { status: "active", expected_code: StatusCode::OK },
        TransitionTest { status: "completed", expected_code: StatusCode::OK },
        TransitionTest { status: "invalid_status_xyz", expected_code: StatusCode::UNPROCESSABLE_ENTITY },
    ];

    for t in transitions {
        let patch_req = Request::builder()
            .method("PATCH")
            .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}"))
            .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(r#"{{"status":"{}"}}"#, t.status)))
            .unwrap();
        let res = app.clone().oneshot(patch_req).await.unwrap();
        assert_eq!(res.status(), t.expected_code);
    }

    // 6. Guest attempts to update status -> 403 Forbidden
    let guest_patch_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"status":"archived"}"#))
        .unwrap();
    let res = app.clone().oneshot(guest_patch_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 7. Maintainer attempts to delete task -> 403 Forbidden (Owner only)
    let maintainer_del_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {bob_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(maintainer_del_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 8. Owner deletes task -> 204 No Content
    let owner_del_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(owner_del_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}
