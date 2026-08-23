// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::{
    db::models::DeploymentState,
    orchestration::{
        diary::verify_chain,
        fsm::{acquire_execution_lock, apply_transition, release_execution_lock},
        session::create_session,
    },
    DbPool,
};
use uuid::Uuid;

#[tokio::test]
async fn test_deployment_lifecycle_and_audit_hash_chain() {
    let pool = DbPool::new("sqlite::memory:", backend_engine::db::Driver::Sqlite).await.unwrap();
    pool.run_migrations().await.unwrap();

    let user_id = "test-user-fsm";
    let dep_id = Uuid::new_v4().to_string();

    // 0. Seed user
    sqlx::query("INSERT INTO users (id, username, password_hash, kek_salt) VALUES (?, 'fsm_user', 'hash', X'00')")
        .bind(user_id)
        .execute(pool.pool())
        .await
        .unwrap();

    // 1. Create deployment request
    sqlx::query(
        r#"
        INSERT INTO deployment_requests (id, user_id, title, user_intent_raw, state)
        VALUES (?, ?, 'Deploy VPC', 'Need 3 AZ VPC with NAT', 'Discovery')
        "#
    )
    .bind(&dep_id)
    .bind(user_id)
    .execute(pool.pool())
    .await
    .unwrap();

    // 2. Open session referencing deployment request
    let session = create_session(pool.pool(), user_id, Some(&dep_id)).await.unwrap();

    // Discovery -> Designing
    apply_transition(pool.pool(), &dep_id, DeploymentState::Designing, &session.id)
        .await
        .unwrap();

    // Designing -> PendingApproval
    apply_transition(pool.pool(), &dep_id, DeploymentState::PendingApproval, &session.id)
        .await
        .unwrap();

    // Acquire lock
    let locked = acquire_execution_lock(pool.pool(), &dep_id, &session.id)
        .await
        .unwrap();
    assert!(locked);

    // PendingApproval -> Executing
    apply_transition(pool.pool(), &dep_id, DeploymentState::Executing, &session.id)
        .await
        .unwrap();

    // Executing -> Verifying
    apply_transition(pool.pool(), &dep_id, DeploymentState::Verifying, &session.id)
        .await
        .unwrap();

    // Verifying -> Committed
    apply_transition(pool.pool(), &dep_id, DeploymentState::Committed, &session.id)
        .await
        .unwrap();

    // Committed -> Completed
    apply_transition(pool.pool(), &dep_id, DeploymentState::Completed, &session.id)
        .await
        .unwrap();

    release_execution_lock(pool.pool(), &dep_id).await.unwrap();

    // Verify SHA-256 Hash Chain Integrity
    let is_valid = verify_chain(pool.pool(), &session.id).await.unwrap();
    assert!(is_valid, "Audit diary hash chain must be mathematically continuous");
}
