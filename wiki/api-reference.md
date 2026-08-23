<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# API Reference

The **Forma Backend Engine** exposes a high-performance RESTful API and bi-directional real-time WebSocket event streams for multi-agent infrastructure orchestration with granular multi-user Role-Based Access Control (RBAC) and dynamic multi-tier LLM inference governance.

---

## Base URL & Authentication

* **Base URL**: `http://localhost:8080/api/v1`
* **WebSocket Base URL**: `ws://localhost:8080/ws`
* **Authentication Scheme**: Signed Bearer session token
  ```http
  Authorization: Bearer forma_token.<user_id_b64>.<expiry_unix>.<role_b64>.<signature_b64>
  ```

---

## REST API Endpoints

### 1. System Health

#### `GET /api/v1/health`
Returns runtime engine status and semantic version. Does not require authentication.

* **Response (`200 OK`)**:
  ```json
  {
    "status": "ok",
    "version": "0.1.0"
  }
  ```

---

### 2. Authentication & User Profile Management

#### `POST /api/v1/auth/register`
Creates a new user profile with Argon2id password hashing. If the optional one-time `bootstrap_key` is supplied and matches the container startup initialization secret, the user is elevated to Platform Administrator (`admin`).

* **Request Body**:
  ```json
  {
    "username": "operator",
    "email": "operator@forma.dev",
    "password": "SecurePassword123!",
    "bootstrap_key": "64_character_hex_key_optional"
  }
  ```
* **Response (`201 Created`)**:
  ```json
  {
    "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
    "username": "operator",
    "platform_role": "admin"
  }
  ```

#### `POST /api/v1/auth/login`
Authenticates a user, verifies the Argon2id password hash, derives the user's Key Encryption Key (KEK) into session memory, and returns an HMAC-SHA256 signed session token.

* **Request Body**:
  ```json
  {
    "username": "operator",
    "password": "SecurePassword123!"
  }
  ```
* **Response (`200 OK`)**:
  ```json
  {
    "token": "forma_token.b3BlcmF0b3I.1786886400.YWRtaW4.x8K_9j4mL...",
    "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
    "username": "operator",
    "platform_role": "admin"
  }
  ```

#### `POST /api/v1/auth/logout`
Revokes the calling user's session token by writing its signature to the `redb` revocation store and evicts their cached KEK.

* **Response (`200 OK`)**: Empty response body.

#### `GET /api/v1/auth/me`
Retrieves the authenticated user's self-service profile information.

* **Response (`200 OK`)**:
  ```json
  {
    "id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
    "username": "operator",
    "email": "operator@forma.dev",
    "platform_role": "maintainer",
    "is_active": true,
    "created_at": "2026-08-20T12:00:00Z",
    "updated_at": "2026-08-23T01:00:00Z",
    "last_active_at": "2026-08-23T03:00:00Z"
  }
  ```

#### `PATCH /api/v1/auth/me`
Updates the authenticated user's email address with format and uniqueness validation.

* **Request Body**:
  ```json
  {
    "email": "operator.new@forma.dev"
  }
  ```
* **Response (`200 OK`)**: Updated profile response object.

#### `POST /api/v1/auth/me/password`
Rotates the authenticated user's password, invalidates all existing JWT session tokens in the Redb revocation set, evicts cached KEKs, and issues a fresh session token.

* **Request Body**:
  ```json
  {
    "current_password": "OldPassword123!",
    "new_password": "NewPassword2026!"
  }
  ```
* **Response (`200 OK`)**:
  ```json
  {
    "status": "password_changed",
    "message": "Password updated. All previous sessions have been revoked.",
    "platform_role": "maintainer",
    "token": "forma_token.<new_signature>"
  }
  ```

---

### 3. Platform Administration & Global Governance (Admin Only)

#### `GET /api/v1/admin/users`
Lists all registered users on the platform.

#### `GET /api/v1/admin/users/:user_id`
Retrieves detailed profile metadata for a specific user.

#### `PATCH /api/v1/admin/users/:user_id/role`
Updates a user's platform role (`admin`, `maintainer`, `guest`). Enforces the last-admin guard (returns `422` if attempting to demote the platform's last active admin).

#### `PATCH /api/v1/admin/users/:user_id/deactivate`
Deactivates a user account, preventing future logins and revoking active sessions. Protected by the last-admin guard.

#### `GET /api/v1/admin/projects`
Lists all project workspaces platform-wide, including owner identities and collaborator counts.

#### `GET /api/v1/admin/inference/providers`
Lists all globally configured LLM inference providers with masked API key previews (`sk-...XXXX`).

#### `POST /api/v1/admin/inference/providers`
Registers a new global LLM inference provider with AES-256-GCM envelope encryption.

* **Request Body**:
  ```json
  {
    "provider_tag": "openai_global",
    "driver": "openai",
    "api_base_url": "https://api.openai.com/v1",
    "api_key": "sk-proj-...",
    "default_model_id": "gpt-4o",
    "is_enabled": true
  }
  ```
* **Response (`201 Created`)**: Global provider public record with `api_key_preview`.

#### `PATCH /api/v1/admin/inference/providers/:provider_id`
Updates global inference provider properties (API key, default model, base URL, enabled state).

#### `DELETE /api/v1/admin/inference/providers/:provider_id`
Deletes a global inference provider with cascade protection (returns `409 Conflict` if referenced by active project overrides).

#### `GET /api/v1/admin/config/settings`
Retrieves all effective persistent runtime engine settings.

#### `PATCH /api/v1/admin/config/settings`
Updates persistent runtime engine settings (CORS allowed origins, microVM timeout, storage root dir, log level) with live in-memory propagation.

#### `GET /api/v1/admin/config/engine`
Retrieves complete effective engine runtime configuration with masked sensitive values.

---

### 4. Project Workspace Collaboration & RBAC

#### `GET /api/v1/projects`
Lists all projects where the authenticated user is Owner, Maintainer, or Guest.

#### `GET /api/v1/projects/:project_id`
Retrieves project details. Returns `404 Not Found` for non-members (strict IDOR protection).

#### `POST /api/v1/projects`
Provisions an encrypted workspace, dynamically generates a Data Encryption Key (DEK) wrapped by the user's session KEK, and designates the caller as Owner.

#### `PATCH /api/v1/projects/:project_id`
Modifies project name or description (Owner only).

#### `POST /api/v1/projects/:project_id/members`
Invites or updates a collaborator's project role (`maintainer` or `guest`) (Owner only).

#### `DELETE /api/v1/projects/:project_id/members/:user_id`
Removes a collaborator from the project (Owner only).

#### `POST /api/v1/projects/:project_id/transfer`
Transfers project ownership to another registered user (Owner only).

#### `DELETE /api/v1/projects/:project_id`
Deletes the workspace, its secrets, and associated repositories (Owner only).

---

### 5. Project LLM Inference Governance & Agent Customization

#### `GET /api/v1/projects/:project_id/inference`
Lists all inference overrides (workspace-wide and per-agent) configured for a project.

#### `PUT /api/v1/projects/:project_id/inference`
Sets or replaces workspace-wide LLM inference credentials with project DEK encryption (Owner/Maintainer only).

#### `DELETE /api/v1/projects/:project_id/inference`
Removes workspace-wide inference override.

#### `PUT /api/v1/projects/:project_id/inference/agents/:agent_role`
Sets or replaces agent-role-specific LLM inference credentials (Tier 1 override) (Owner/Maintainer only).

#### `DELETE /api/v1/projects/:project_id/inference/agents/:agent_role`
Removes agent-role-specific inference override.

#### `GET /api/v1/projects/:project_id/agents`
Lists effective configuration summaries for all 7 specialized agent roles (`orchestrator`, `customer_comm`, `design`, `quality_control`, `execution`, `monitoring`, `cost_intelligence`).

#### `GET /api/v1/projects/:project_id/agents/:agent_role`
Retrieves single agent detailed configuration including full effective system prompt text.

#### `PATCH /api/v1/projects/:project_id/agents/:agent_role`
Customizes agent system prompt (up to 64 KiB), model ID, or temperature [0.0, 2.0] (Owner/Maintainer only).

#### `DELETE /api/v1/projects/:project_id/agents/:agent_role/prompt`
Resets agent prompt to platform filesystem default (`config/prompts/<role>.md`).

---

### 6. WebSocket Real-Time Relay

#### `GET /ws/sessions/:session_id?token=<forma_token>`
Establishes a bi-directional WebSocket connection for interactive agent streaming. Requires a valid token query parameter and verifies that the authenticated user is an authorized member (Owner or Maintainer) of the session's project.
