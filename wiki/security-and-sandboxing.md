<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Security & Sandboxing Architecture

Forma is engineered with a strict zero-trust, defense-in-depth security model to execute infrastructure deployments and untrusted agent actions safely.

---

## <a name="microvm-isolation"></a> Ephemeral MicroVM Sandboxing

* **Virtualization Runtime**: Cloud Hypervisor microVM instances utilizing Linux KVM (`/dev/kvm`).
* **Ephemeral Lifecycle**: A fresh microVM is provisioned per execution task and destroyed immediately upon completion or rollback.
* **Role-Based Mounts**:
  * **Audit Mode (QC, Monitoring, Design)**: Repository mounted strictly read-only (`virtiofsd --readonly`) to permit inspection commands while preventing file modifications.
  * **Execution Mode (Execution Agent)**: Staged workspace mounted read-write with dynamic vsock credential injection.
* **Vsock Credential Injection (`CredFrame`)**:
  * Decrypted credentials are piped directly into guest `tmpfs` under `/run/secrets/` (mode `0400`) over virtual sockets without ever being written to host disk.
  * SSH agent operations are proxied over vsock (port 9002) so private key material remains securely in host memory.

---

## <a name="vault-and-cryptography"></a> Envelope Encryption & Dynamic Key Derivation

All workspace files and vault secrets are protected via envelope encryption:

1. **Argon2id KDF & HKDF-Expand**:
   * User password and per-user salt are hashed via Argon2id.
   * `derive_kek(password_hash, system_master_key, user_id)` derives a unique 256-bit Key Encryption Key (KEK).
   * No static or hardcoded key constants exist in the binary.
2. **AES-256-GCM Envelope Encryption**:
   * Each project workspace and vault secret receives a unique Data Encryption Key (DEK).
   * The DEK is encrypted with the user's KEK and stored alongside the encrypted payload.
3. **In-Memory Zeroization**:
   * Memory buffers wrap sensitive keys with `secrecy::Secret` and implement deterministic zeroization on drop.

---

## <a name="signed-session-tokens"></a> Signed Session Tokens & Container Hardening

* **HMAC-SHA256 Session Tokens**: `forma_token.<user_id_b64>.<expiry_unix>.<sig_b64>` prevents identity spoofing.
* **Revocation List**: Logged-out tokens are stored in `redb` and immediately rejected.
* **Non-Root Container**: Dockerfile executes as unprivileged `USER forma`.
* **CORS Allow-listing**: Configurable origin allow-listing protects against cross-origin API abuse.

---

## <a name="qc-quality-gate"></a> Quality Control & Tamper-Evident Audit Diary

* **Mandatory QC Gate**: Infrastructure blueprints must pass compliance auditing against codified rules before reaching the operator agreement phase.
* **SHA-256 Hash Chained Diary**: Every state transition, routing decision, and execution step is recorded in SQLite WAL mode with a cryptographic SHA-256 hash linking to the preceding entry, ensuring tamper-evident auditability.
