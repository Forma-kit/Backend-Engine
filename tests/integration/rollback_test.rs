// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::{
    orchestration::{agents::execution::ExecutionAgent, session::create_session},
    storage::staging::create_staging,
    DbPool,
};
use uuid::Uuid;

#[tokio::test]
async fn test_deployment_failure_triggers_clean_rollback() {
    let pool = DbPool::new("sqlite::memory:", backend_engine::db::Driver::Sqlite).await.unwrap();
    pool.run_migrations().await.unwrap();

    let user_id = "test-rollback-user";
    let dep_id = Uuid::new_v4().to_string();

    // 0. Seed user
    sqlx::query("INSERT INTO users (id, username, password_hash, kek_salt) VALUES (?, 'rollback_user', 'hash', X'00')")
        .bind(user_id)
        .execute(pool.pool())
        .await
        .unwrap();

    // 1. Create deployment request
    sqlx::query(
        r#"
        INSERT INTO deployment_requests (id, user_id, title, user_intent_raw, state)
        VALUES (?, ?, 'Flawed Deployment', 'Invalid subnets', 'Executing')
        "#
    )
    .bind(&dep_id)
    .bind(user_id)
    .execute(pool.pool())
    .await
    .unwrap();

    let session = create_session(pool.pool(), user_id, Some(&dep_id)).await.unwrap();
    let staging = create_staging(pool.pool(), &dep_id, "./storage_root").await.unwrap();

    // Trigger rollback on execution failure
    ExecutionAgent::rollback(pool.pool(), &dep_id, &staging.id, &session.id)
        .await
        .unwrap();

    let final_state: String = sqlx::query_scalar(
        "SELECT state FROM deployment_requests WHERE id = ?"
    )
    .bind(&dep_id)
    .fetch_one(pool.pool())
    .await
    .unwrap();

    assert_eq!(final_state, "RolledBack");
}
