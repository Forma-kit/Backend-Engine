// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Table-driven unit tests for authentication, password hashing, token validation, and bootstrap keys.

use backend_engine::{
    api::auth::{sign_token, verify_token, RedbRevocationSet},
    auth::bootstrap::BootstrapKeyStore,
    db::models::PlatformRole,
    storage::kdf::{derive_password_hash, generate_salt, verify_password_hash},
    DbPool,
};
use secrecy::ExposeSecret;
use std::sync::Arc;
use tempfile::tempdir;

#[tokio::test]
async fn test_table_driven_password_hashing_and_verification() {
    struct TestCase {
        name: &'static str,
        password: &'static str,
        candidate: &'static str,
        expected_match: bool,
    }

    let test_cases = vec![
        TestCase {
            name: "matching standard password",
            password: "SecurePassword123!",
            candidate: "SecurePassword123!",
            expected_match: true,
        },
        TestCase {
            name: "mismatched case",
            password: "SecurePassword123!",
            candidate: "securepassword123!",
            expected_match: false,
        },
        TestCase {
            name: "wrong password completely",
            password: "SecurePassword123!",
            candidate: "CompletelyDifferent999@",
            expected_match: false,
        },
        TestCase {
            name: "empty password string",
            password: "ValidPass1!",
            candidate: "",
            expected_match: false,
        },
    ];

    for tc in test_cases {
        let salt = generate_salt();
        let hash_secret = derive_password_hash(tc.password, &salt).expect("Hash derivation failed");
        let is_valid = verify_password_hash(tc.candidate, hash_secret.expose_secret())
            .expect("Verification execution failed");

        assert_eq!(
            is_valid, tc.expected_match,
            "Test case '{}' failed: expected match = {}",
            tc.name, tc.expected_match
        );
    }
}

#[tokio::test]
async fn test_table_driven_token_signing_and_verification() {
    let tmp = tempdir().unwrap();
    let redb_path = tmp.path().join("test_revocation.redb");
    let redb = Arc::new(redb::Database::create(redb_path).unwrap());
    let revocation_set = RedbRevocationSet::new(redb).unwrap();

    let secret = b"super-secret-forma-signing-key-32-bytes";

    struct TokenTestCase {
        name: &'static str,
        user_id: &'static str,
        role: PlatformRole,
        expiry_offset: i64,
        tamper_sig: bool,
        expected_success: bool,
    }

    let cases = vec![
        TokenTestCase {
            name: "valid admin token",
            user_id: "user-admin-uuid-1234",
            role: PlatformRole::Admin,
            expiry_offset: 3600,
            tamper_sig: false,
            expected_success: true,
        },
        TokenTestCase {
            name: "valid maintainer token",
            user_id: "user-maint-uuid-5678",
            role: PlatformRole::Maintainer,
            expiry_offset: 3600,
            tamper_sig: false,
            expected_success: true,
        },
        TokenTestCase {
            name: "expired token",
            user_id: "user-maint-uuid-5678",
            role: PlatformRole::Maintainer,
            expiry_offset: -3600, // in the past
            tamper_sig: false,
            expected_success: false,
        },
        TokenTestCase {
            name: "tampered signature",
            user_id: "user-admin-uuid-1234",
            role: PlatformRole::Admin,
            expiry_offset: 3600,
            tamper_sig: true,
            expected_success: false,
        },
    ];

    for tc in cases {
        let now = chrono::Utc::now().timestamp();
        let expiry = now + tc.expiry_offset;
        let mut token = sign_token(tc.user_id, expiry, &tc.role, secret);

        if tc.tamper_sig {
            token.push_str("corrupted");
        }

        let verify_result = verify_token(&token, secret, &revocation_set);

        if tc.expected_success {
            assert!(
                verify_result.is_ok(),
                "Case '{}' failed: expected token verification success, got {:?}",
                tc.name,
                verify_result.err()
            );
            let (uid, role, _, exp) = verify_result.unwrap();
            assert_eq!(uid, tc.user_id);
            assert_eq!(role, tc.role);
            assert_eq!(exp, expiry);
        } else {
            assert!(
                verify_result.is_err(),
                "Case '{}' should have failed verification but succeeded",
                tc.name
            );
        }
    }
}

#[tokio::test]
async fn test_table_driven_bootstrap_key_lifecycle() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test_bootstrap.db");
    let db_url = format!("sqlite:{}?mode=rwc", db_path.to_str().unwrap());

    let pool = DbPool::new(&db_url, backend_engine::db::pool::Driver::Sqlite)
        .await
        .expect("Pool creation");
    pool.run_migrations().await.expect("Migrations");

    // Seed test users for FK
    sqlx::query("INSERT INTO users (id, username, password_hash, kek_salt) VALUES ('user-1', 'user1', 'hash1', X'00'), ('user-2', 'user2', 'hash2', X'00')")
        .execute(pool.pool())
        .await
        .expect("Seed users");

    // 1. Initial run: generate bootstrap key
    let key1 = BootstrapKeyStore::generate_and_store(pool.pool())
        .await
        .expect("Key generation");
    assert!(key1.is_some(), "First run should generate a bootstrap key");
    let raw_key = key1.unwrap();

    // 2. Second run without claiming: should return None (already generated)
    let key2 = BootstrapKeyStore::generate_and_store(pool.pool())
        .await
        .expect("Key generation");
    assert!(key2.is_none(), "Second run without claim should return None");

    // 3. Claim with wrong key -> false
    let claim_wrong = BootstrapKeyStore::try_claim(pool.pool(), "invalid-fake-key", "user-1")
        .await
        .expect("Claim execution");
    assert!(!claim_wrong, "Invalid key must not succeed");

    // 4. Claim with valid key -> true
    let claim_valid = BootstrapKeyStore::try_claim(pool.pool(), &raw_key, "user-1")
        .await
        .expect("Claim execution");
    assert!(claim_valid, "Valid key must succeed");

    // 5. Claim again with same valid key -> false (already claimed)
    let claim_again = BootstrapKeyStore::try_claim(pool.pool(), &raw_key, "user-2")
        .await
        .expect("Claim execution");
    assert!(!claim_again, "Already claimed key must be rejected");
}
