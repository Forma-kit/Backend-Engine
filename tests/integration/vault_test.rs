// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::{
    db::models::SecretType,
    storage::vault::{delete_secret, list_secrets, retrieve_secret, store_secret},
    DbPool,
};
use secrecy::{ExposeSecret, Secret};

#[tokio::test]
async fn test_vault_crud_lifecycle() {
    let pool = DbPool::new("sqlite::memory:", backend_engine::db::Driver::Sqlite).await.unwrap();
    pool.run_migrations().await.unwrap();

    let user_id = "test-user-001";
    let vault_dek = [0x77u8; 32];
    let secret_payload = Secret::new(b"ghp_testgithubtoken123456789".to_vec());

    // 0. Seed user
    sqlx::query("INSERT INTO users (id, username, password_hash, kek_salt) VALUES (?, 'vault_user', 'hash', X'00')")
        .bind(user_id)
        .execute(pool.pool())
        .await
        .unwrap();

    // 1. Store secret
    let secret_id = store_secret(
        pool.pool(),
        user_id,
        "github_token",
        SecretType::ApiKey,
        "github",
        &secret_payload,
        &vault_dek,
    )
    .await
    .unwrap();

    // 2. List secrets (metadata only)
    let list = list_secrets(pool.pool(), user_id).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].label, "github_token");

    // 3. Retrieve and decrypt
    let retrieved = retrieve_secret(pool.pool(), user_id, &secret_id.to_string(), &vault_dek)
        .await
        .unwrap();
    assert_eq!(retrieved.expose_secret(), secret_payload.expose_secret());

    // 4. Delete secret
    delete_secret(pool.pool(), user_id, &secret_id.to_string())
        .await
        .unwrap();

    let list_after = list_secrets(pool.pool(), user_id).await.unwrap();
    assert_eq!(list_after.len(), 0);
}
