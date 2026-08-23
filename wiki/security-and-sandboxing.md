<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Security, Key Derivation & RBAC Architecture

The **Forma Backend Engine** implements a defense-in-depth security model combining zero-trust multi-tenancy, dynamic envelope encryption, cryptographic identity tokens, multi-user Role-Based Access Control (RBAC), and enterprise-grade LLM inference credential governance.

---

## 1. Initial Administrator Bootstrap Lifecycle

Upon pristine container deployment when zero platform administrators exist:
1. The engine generates a cryptographically random, 32-byte CSPRNG hex secret.
2. A SHA-256 digest of the key is stored in the `bootstrap_keys` table.
3. The plaintext bootstrap key is emitted prominently to standard output/logs (similar to Portainer/Grafana setup patterns).
4. The first user to register via `POST /api/v1/auth/register` with this key claims the Platform Administrator (`admin`) role.
5. The key is permanently invalidated (`is_claimed = 1`) within an atomic database transaction. Subsequent registrations with the key receive standard `maintainer` privileges.

---

## 2. Dynamic Key Derivation & Zero Hardcoded Constants

FORMA derives all cryptographic keys dynamically at runtime:
* **Zero Static Keys**: The codebase strictly forbids hardcoded byte constants (such as `[0x55; 32]`, `[0x42; 32]`, `[0x33; 32]`).
* **Key Encryption Keys (KEKs)**: Derived on-demand during login via **Argon2id** (64 MiB RAM, 3 iterations, 4 lanes) combined with **HKDF-Expand (SHA-256)** and the user UUID.
* **Data Encryption Keys (DEKs)**: Unique AES-256-GCM keys generated per project workspace and wrapped with the owning user's KEK.

---

## 3. Platform & Project-Level RBAC

FORMA enforces access control across two distinct tiers:

### Platform Privilege Tiers
* **`Admin`**: Full governance over platform user directories, project visibility, account deactivation, global inference provider configuration, and system-wide persistent settings.
* **`Maintainer`**: Standard operational user capable of creating new projects and managing invited collaborators on owned projects.
* **`Guest`**: Restricted observer capable only of read-only participation in explicitly shared projects.

### Project Collaboration Roles
* **`Owner`**: Full administrative authority over the workspace (settings, deletion, ownership transfer, secret management, project inference overrides, agent prompt customizations, member invitations).
* **`Maintainer`**: Operational authority (configure project inference overrides, customize agent system prompts, propose infrastructure plans, trigger staging simulations). Cannot delete the project or remove the Owner.
* **`Guest`**: Read-only observation (view proposed designs, inspect agent configs and audit logs). Cannot mutate settings, customize prompts, or view raw secrets.
* **Non-Members**: Direct access returns `404 Not Found` to prevent project discovery or existence probing (IDOR protection).

---

## 4. LLM Inference Credential Envelope Encryption & Masking

FORMA safeguards third-party LLM inference credentials with rigorous cryptographic standards:
* **AES-256-GCM Envelope Encryption**: Provider API keys submitted via REST are encrypted at the application boundary using 96-bit CSPRNG nonces and Authenticated Additional Data (`FORMA_API_KEY`).
* **Zero Plaintext Secret Leakage**: Raw API keys are never stored in plaintext and are never serialized in API responses.
* **Public DTO Masking**: All read endpoints (`GET /admin/inference/providers`, `GET /projects/:id/inference`) return a masked preview string (`sk-...XXXX` displaying only the last 4 characters).
* **Cascade Deletion Integrity**: Deleting a global provider requires verifying that zero project overrides reference that provider's tag (`409 Conflict` guard).

---

## 5. WebSocket Authentication & Session Security

Real-time communication channels require explicit authorization:
* The client passes the Bearer session token via `?token=<forma_token>` query parameter during WebSocket handshake upgrade.
* The engine verifies token authenticity, timestamp validity, and revocation state.
* The engine validates that the authenticated caller is an Owner or Maintainer of the targeted orchestrator session before upgrading the connection.
