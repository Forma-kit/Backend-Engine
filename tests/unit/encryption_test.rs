// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::storage::encryption::{
    decrypt_chunk, decrypt_file, encrypt_chunk, encrypt_file, generate_dek, unwrap_dek, wrap_dek,
};
use secrecy::ExposeSecret;

#[test]
fn test_encrypt_decrypt_chunk() {
    let key = [0x42u8; 32];
    let plaintext = b"Hello, FORMA secure envelope!";
    let aad = b"test_aad";

    let enc = encrypt_chunk(&key, plaintext, aad).expect("encryption should succeed");
    assert_ne!(enc.ciphertext, plaintext);

    let decrypted = decrypt_chunk(&key, &enc).expect("decryption should succeed");
    assert_eq!(decrypted, plaintext);
}

#[test]
fn test_wrap_unwrap_dek() {
    let kek = [0xAAu8; 32];
    let dek = generate_dek();
    let salt = [0x11u8; 16];

    let header = wrap_dek(&kek, &dek, salt).expect("wrap should succeed");
    let unwrapped = unwrap_dek(&kek, &header).expect("unwrap should succeed");

    assert_eq!(dek.expose_secret(), unwrapped.expose_secret());
}

#[test]
fn test_chunked_file_encryption() {
    let dek = [0x99u8; 32];
    let large_payload = vec![0x55u8; 200 * 1024]; // 200 KB

    let chunks = encrypt_file(&dek, &large_payload).expect("encrypt_file should succeed");
    assert!(chunks.len() >= 4);

    let decrypted = decrypt_file(&dek, &chunks).expect("decrypt_file should succeed");
    assert_eq!(decrypted, large_payload);
}
