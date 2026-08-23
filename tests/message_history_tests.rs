// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven integration tests for Message sequence monotonicity, cursor pagination, and chat access controls.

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
async fn test_message_sequence_numbers_and_pagination() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_messages.db");
    let redb_path = tmp.path().join("test_messages_session.redb");
    let storage_dir = tmp.path().join("storage");

    let mut config = EngineConfig::default();
    config.database.url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());
    config.database.redb_path = redb_path.to_str().unwrap().to_string();
    config.storage.root_dir = storage_dir.to_str().unwrap().to_string();

    let state = AppState::new(config).await.expect("AppState initialized");
    let app = create_router(state.clone());

    let (_alice_id, alice_token) = register_and_login(&app, "alice_msg", "alice_msg@forma.dev").await;
    let (_carol_id, carol_token) = register_and_login(&app, "carol_msg", "carol_msg@forma.dev").await;

    // Alice creates a project
    let create_proj_req = Request::builder()
        .method("POST")
        .uri("/api/v1/projects")
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"name":"msg-proj"}"#))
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

    // Alice creates a task
    let create_task_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/tasks"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"title":"Message Test Task"}"#))
        .unwrap();
    let res = app.clone().oneshot(create_task_req).await.unwrap();
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let task_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let task_id = task_json["id"].as_str().unwrap();

    // 1. Insert 5 messages sequentially and verify sequence_numbers 1..=5
    for i in 1..=5 {
        let msg_req = Request::builder()
            .method("POST")
            .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages"))
            .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(
                r#"{{"sender_role":"user","content":"Turn {i} content","metadata_json":{{"turn":{i}}}}}"#
            )))
            .unwrap();
        let res = app.clone().oneshot(msg_req).await.unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
        let msg_json: Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(msg_json["sequence_number"], i);
    }

    // 2. Fetch page 1 with limit=3 -> has_more=true, 3 items, sequence_numbers 1,2,3
    let page1_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages?limit=3"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(page1_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let list_json: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(list_json["has_more"], true);
    let msgs = list_json["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[0]["sequence_number"], 1);
    assert_eq!(msgs[2]["sequence_number"], 3);

    // 3. Fetch page 2 using after_seq=3 -> has_more=false, 2 items, sequence_numbers 4,5
    let page2_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages?limit=3&after_seq=3"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(page2_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 64).await.unwrap();
    let list_json2: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(list_json2["has_more"], false);
    let msgs2 = list_json2["messages"].as_array().unwrap();
    assert_eq!(msgs2.len(), 2);
    assert_eq!(msgs2[0]["sequence_number"], 4);
    assert_eq!(msgs2[1]["sequence_number"], 5);

    // 4. Carol (Guest) can read messages -> 200 OK
    let guest_read_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(guest_read_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 5. Carol (Guest) cannot post messages -> 403 Forbidden
    let guest_post_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages"))
        .header(header::AUTHORIZATION, format!("Bearer {carol_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"sender_role":"user","content":"Guest attempt"}"#))
        .unwrap();
    let res = app.clone().oneshot(guest_post_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 6. Complete task then attempt to post message -> 409 Conflict
    let complete_task_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"status":"completed"}"#))
        .unwrap();
    let res = app.clone().oneshot(complete_task_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let post_completed_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/projects/{project_id}/tasks/{task_id}/messages"))
        .header(header::AUTHORIZATION, format!("Bearer {alice_token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"sender_role":"user","content":"Post to completed task"}"#))
        .unwrap();
    let res = app.clone().oneshot(post_completed_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
}
