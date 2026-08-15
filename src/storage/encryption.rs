// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! AES-256-GCM envelope encryption and chunked file security.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use secrecy::{ExposeSecret, Secret};
use crate::error::EngineError;

/// Encrypted chunk representation containing ciphertext, nonce, and associated authenticated data.
#[derive(Debug, Clone)]
pub struct EncryptedChunk {
    pub ciphertext: Vec<u8>,
    pub nonce: [u8; 12],
    pub aad: Vec<u8>,
}

/// Envelope header storing wrapped DEK and metadata.
#[derive(Debug, Clone)]
pub struct EnvelopeHeader {
    pub encrypted_dek: Vec<u8>,
    pub dek_nonce: [u8; 12],
    pub kek_salt: [u8; 16],
}

/// Generates a cryptographically random 256-bit Data Encryption Key (DEK).
pub fn generate_dek() -> Secret<[u8; 32]> {
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    Secret::new(key)
}

/// Encrypts an arbitrary payload chunk with AES-256-GCM.
pub fn encrypt_chunk(
    key: &[u8; 32],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<EncryptedChunk, EngineError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| EngineError::Crypto(e.to_string()))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let payload = aes_gcm::aead::Payload {
        msg: plaintext,
        aad,
    };

    let ciphertext = cipher
        .encrypt(nonce, payload)
        .map_err(|e| EngineError::Crypto(format!("Encryption error: {e}")))?;

    Ok(EncryptedChunk {
        ciphertext,
        nonce: nonce_bytes,
        aad: aad.to_vec(),
    })
}

/// Decrypts an encrypted chunk with AES-256-GCM.
pub fn decrypt_chunk(
    key: &[u8; 32],
    chunk: &EncryptedChunk,
) -> Result<Vec<u8>, EngineError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| EngineError::Crypto(e.to_string()))?;

    let nonce = Nonce::from_slice(&chunk.nonce);
    let payload = aes_gcm::aead::Payload {
        msg: &chunk.ciphertext,
        aad: &chunk.aad,
    };

    cipher
        .decrypt(nonce, payload)
        .map_err(|e| EngineError::Crypto(format!("Decryption authentication failed: {e}")))
}

/// Wraps (encrypts) a DEK using a Key Encryption Key (KEK).
pub fn wrap_dek(
    kek: &[u8; 32],
    dek: &Secret<[u8; 32]>,
    kek_salt: [u8; 16],
) -> Result<EnvelopeHeader, EngineError> {
    let chunk = encrypt_chunk(kek, dek.expose_secret(), b"FORMA_DEK_WRAP")?;
    Ok(EnvelopeHeader {
        encrypted_dek: chunk.ciphertext,
        dek_nonce: chunk.nonce,
        kek_salt,
    })
}

/// Unwraps (decrypts) a DEK using a Key Encryption Key (KEK).
pub fn unwrap_dek(
    kek: &[u8; 32],
    header: &EnvelopeHeader,
) -> Result<Secret<[u8; 32]>, EngineError> {
    let chunk = EncryptedChunk {
        ciphertext: header.encrypted_dek.clone(),
        nonce: header.dek_nonce,
        aad: b"FORMA_DEK_WRAP".to_vec(),
    };

    let decrypted = decrypt_chunk(kek, &chunk)?;
    if decrypted.len() != 32 {
        return Err(EngineError::Crypto("Invalid unwrapped DEK length".into()));
    }

    let mut dek_bytes = [0u8; 32];
    dek_bytes.copy_from_slice(&decrypted);
    Ok(Secret::new(dek_bytes))
}

const CHUNK_SIZE: usize = 64 * 1024; // 64 KiB blocks

/// Encrypts file content into sequential authenticated chunks.
pub fn encrypt_file(
    dek: &[u8; 32],
    plaintext: &[u8],
) -> Result<Vec<EncryptedChunk>, EngineError> {
    let mut chunks = Vec::new();
    let total_chunks = plaintext.len().div_ceil(CHUNK_SIZE);

    for (seq, chunk) in plaintext.chunks(CHUNK_SIZE).enumerate() {
        let aad = format!("seq:{seq};total:{total_chunks}").into_bytes();
        let enc = encrypt_chunk(dek, chunk, &aad)?;
        chunks.push(enc);
    }

    Ok(chunks)
}

/// Reassembles and decrypts sequential authenticated chunks back into plaintext.
pub fn decrypt_file(
    dek: &[u8; 32],
    chunks: &[EncryptedChunk],
) -> Result<Vec<u8>, EngineError> {
    let mut result = Vec::new();
    let total_chunks = chunks.len();

    for (seq, chunk) in chunks.iter().enumerate() {
        let expected_aad = format!("seq:{seq};total:{total_chunks}").into_bytes();
        if chunk.aad != expected_aad {
            return Err(EngineError::Crypto(format!("Chunk sequence mismatch at index {seq}")));
        }
        let decrypted = decrypt_chunk(dek, chunk)?;
        result.extend_from_slice(&decrypted);
    }

    Ok(result)
}
