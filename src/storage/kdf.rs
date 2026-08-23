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

/// Verifies a candidate plaintext password against an existing Argon2id PHC password hash string.
///
/// # Parameters
/// - `password`: Plaintext candidate password provided during login.
/// - `stored_hash`: Encoded Argon2id password hash string retrieved from the database.
///
/// # Returns
/// `Ok(true)` if valid, `Ok(false)` if mismatched password, or `EngineError::Crypto` if hash is corrupted.
pub fn verify_password_hash(
    password: &str,
    stored_hash: &str,
) -> Result<bool, EngineError> {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};

    let parsed_hash = PasswordHash::new(stored_hash)
        .map_err(|e| EngineError::Crypto(format!("Invalid password hash format: {e}")))?;

    let argon2 = Argon2::default();
    match argon2.verify_password(password.as_bytes(), &parsed_hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(e) => Err(EngineError::Crypto(format!("Password verification failed: {e}"))),
    }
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

/// Encrypts an API key or sensitive token using AES-256-GCM envelope encryption with a 256-bit key.
///
/// # Parameters
/// - `key`: 256-bit encryption key (e.g. engine master key or project DEK).
/// - `api_key`: Plaintext API key or credential string.
///
/// # Returns
/// A tuple of `(ciphertext, nonce)` byte vectors on success.
///
/// # Errors
/// Returns `EngineError::Crypto` if encryption fails.
pub fn encrypt_api_key(
    key: &[u8; 32],
    api_key: &str,
) -> Result<(Vec<u8>, Vec<u8>), EngineError> {
    let chunk = crate::storage::encryption::encrypt_chunk(key, api_key.as_bytes(), b"FORMA_API_KEY")?;
    Ok((chunk.ciphertext, chunk.nonce.to_vec()))
}

/// Decrypts an AES-256-GCM envelope-encrypted API key or sensitive token.
///
/// # Parameters
/// - `key`: 256-bit encryption key (e.g. engine master key or project DEK).
/// - `ciphertext`: Encrypted ciphertext byte slice.
/// - `nonce`: 12-byte initialization vector / nonce slice.
///
/// # Returns
/// A `Secret<String>` containing the decrypted plaintext API key.
///
/// # Errors
/// Returns `EngineError::Crypto` if nonce is invalid, authentication fails, or decrypted bytes are not valid UTF-8.
pub fn decrypt_api_key(
    key: &[u8; 32],
    ciphertext: &[u8],
    nonce: &[u8],
) -> Result<Secret<String>, EngineError> {
    if nonce.len() != 12 {
        return Err(EngineError::Crypto("Invalid nonce length: expected 12 bytes".into()));
    }
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes.copy_from_slice(nonce);

    let chunk = crate::storage::encryption::EncryptedChunk {
        ciphertext: ciphertext.to_vec(),
        nonce: nonce_bytes,
        aad: b"FORMA_API_KEY".to_vec(),
    };

    let decrypted = crate::storage::encryption::decrypt_chunk(key, &chunk)?;
    let plaintext = String::from_utf8(decrypted)
        .map_err(|e| EngineError::Crypto(format!("Decrypted API key is not valid UTF-8: {e}")))?;
    Ok(Secret::new(plaintext))
}

