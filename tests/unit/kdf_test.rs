// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::storage::kdf::{derive_kek, derive_password_hash, generate_salt};
use secrecy::ExposeSecret;

#[test]
fn test_salt_generation_uniqueness() {
    let s1 = generate_salt();
    let s2 = generate_salt();
    assert_ne!(s1, s2);
}

#[test]
fn test_password_hash_and_kek_derivation() {
    let password = "SuperSecretAdminPassword123!";
    let salt = generate_salt();
    let master_key = [0x5Au8; 32];
    let user_id = "user-uuid-1234";

    let hash = derive_password_hash(password, &salt).expect("Argon2id hashing should succeed");
    assert!(!hash.expose_secret().is_empty());

    let kek1 = derive_kek(&hash, &master_key, user_id).expect("KEK derivation should succeed");
    let kek2 = derive_kek(&hash, &master_key, user_id).expect("KEK derivation should be deterministic");

    assert_eq!(kek1.expose_secret(), kek2.expose_secret());

    // Different user ID produces different KEK
    let kek_other = derive_kek(&hash, &master_key, "user-uuid-9999").unwrap();
    assert_ne!(kek1.expose_secret(), kek_other.expose_secret());
}
