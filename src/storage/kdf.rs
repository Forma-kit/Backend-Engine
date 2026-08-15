// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! Argon2id and HKDF-Expand key derivation functions for per-user KEK.

use argon2::{
    password_hash::{PasswordHasher, SaltString},
    Algorithm, Argon2, Params, Version,
};
use hkdf::Hkdf;
use rand::RngCore;
use secrecy::{ExposeSecret, Secret};
use sha2::Sha256;
use crate::error::EngineError;

/// Argon2id tuning parameters.
#[derive(Debug, Clone)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            memory_kib: 65536, // 64 MiB
            iterations: 3,
            parallelism: 4,
        }
    }
}

/// Generates a random 16-byte cryptographic salt.
pub fn generate_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

/// Derives an Argon2id password hash for user credential verification and KEK base material.
pub fn derive_password_hash(
    password: &str,
    salt: &[u8; 16],
) -> Result<Secret<String>, EngineError> {
    let params = Params::new(65536, 3, 4, Some(32))
        .map_err(|e| EngineError::Crypto(e.to_string()))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let salt_str = SaltString::encode_b64(salt)
        .map_err(|e| EngineError::Crypto(e.to_string()))?;

    let password_hash = argon2
        .hash_password(password.as_bytes(), &salt_str)
        .map_err(|e| EngineError::Crypto(e.to_string()))?
        .to_string();

    Ok(Secret::new(password_hash))
}

/// Derives a 256-bit Key Encryption Key (KEK) using HKDF-Expand with system master key and user ID.
pub fn derive_kek(
    password_hash: &Secret<String>,
    system_master_key: &[u8; 32],
    user_id: &str,
) -> Result<Secret<[u8; 32]>, EngineError> {
    let ikm = password_hash.expose_secret().as_bytes();
    let hk = Hkdf::<Sha256>::new(Some(system_master_key), ikm);

    let info = format!("FORMA_KEK_v1:{}", user_id).into_bytes();
    let mut okm = [0u8; 32];
    hk.expand(&info, &mut okm)
        .map_err(|e| EngineError::Crypto(format!("HKDF expand error: {e}")))?;

    Ok(Secret::new(okm))
}
