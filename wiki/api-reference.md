<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# API Reference

The **Forma Backend Engine** exposes a high-performance RESTful API and bi-directional real-time WebSocket event streams for multi-agent infrastructure orchestration, multi-user project workspace collaboration with granular Role-Based Access Control (RBAC), central memory hubs, task chat streams, and dynamic multi-tier LLM inference governance.

---

## Base URL & Authentication

* **Base URL**: `http://localhost:8080/api/v1`
* **WebSocket Base URL**: `ws://localhost:8080/ws`
* **Authentication Scheme**: Signed Bearer session token
  ```http
  Authorization: Bearer forma_token.<user_id_b64>.<expiry_unix>.<role_b64>.<signature_b64>
  ```
* **Project RBAC Matrix**:
  * **Owner (`owner`)**: Full administrative rights over the project, members, secrets, tasks, documents, memory, and deletion.
  * **Maintainer (`maintainer`)**: Read/write access to tasks, messages, central memory, documents, deployments, and inference overrides. Cannot delete project, transfer ownership, or manage project membership.
  * **Guest (`guest`)**: Read-only access to project metadata, task listings, message streams, central memory, and documents. Cannot post messages, modify documents, or trigger tasks.
  * **Non-Member**: Receives `404 Not Found` across all project-scoped routes (strict IDOR protection).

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
Creates a new user profile with Argon2id password hashing. If the optional one-time `bootstrap_key` matches the container startup initialization secret, the user is elevated to Platform Administrator (`admin`).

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

* **Response (`200 OK`)**: Empty body.

#### `GET /api/v1/auth/me`
Retrieves the authenticated user's profile information.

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
Rotates the user's password, invalidates all existing session tokens in the Redb revocation set, evicts cached KEKs, and issues a fresh session token.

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
Updates a user's platform role (`admin`, `maintainer`, `guest`). Protected by the last-admin guard.

#### `PATCH /api/v1/admin/users/:user_id/deactivate`
Deactivates a user account, preventing future logins and revoking active sessions. Protected by the last-admin guard.

#### `GET /api/v1/admin/projects`
Lists all project workspaces platform-wide, including owner identities and collaborator counts.

#### `GET /api/v1/admin/telemetry`
Lists locally recorded, anonymized stack telemetry records with optional `execution_outcome`, `limit`, and `offset` filtering.

* **Response (`200 OK`)**:
  ```json
  {
    "records": [
      {
        "id": "e4f014e3-3b16-43b2-9d33-4f95e26ec091",
        "stack_archetype": "Axum + SQLite Microservice",
        "component_types_json": "[\"microservice\",\"database\",\"cache\"]",
        "autonomy_tier": 2,
        "execution_outcome": "Success",
        "duration_seconds": 45,
        "sanitized_blueprint_summary": "3-node deployment with automated health check",
        "recorded_at": "2026-08-23T14:00:00Z"
      }
    ],
    "total": 1
  }
  ```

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
Updates persistent runtime engine settings (CORS allowed origins, microVM timeout, storage root dir, log level, telemetry toggle) with live in-memory propagation.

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

* **Request Body**:
  ```json
  {
    "name": "ecommerce-platform",
    "description": "Production e-commerce infrastructure workspace",
    "git_repo_path": "/srv/repos/ecommerce.git"
  }
  ```
* **Response (`201 Created`)**: Created project summary.

#### `PATCH /api/v1/projects/:project_id`
Modifies project name or description (Owner only).

#### `POST /api/v1/projects/:project_id/members`
Invites or updates a collaborator's project role (`maintainer` or `guest`) (Owner only).

* **Request Body**:
  ```json
  {
    "user_id": "8a3deb4d-2b7d-4bad-9bdd-2b0d7b3dcb6e",
    "project_role": "maintainer"
  }
  ```
* **Response (`201 Created`)**: Collaborator membership confirmation.

#### `DELETE /api/v1/projects/:project_id/members/:user_id`
Removes a collaborator from the project (Owner only).

#### `POST /api/v1/projects/:project_id/transfer`
Transfers project ownership to another registered user (Owner only).

#### `DELETE /api/v1/projects/:project_id`
Deletes the workspace, its secrets, documents, task chats, and logs (Owner only).

---

### 5. Task Chats, Message Stream & Logs

#### `GET /api/v1/projects/:project_id/tasks`
Lists all task chats in a project workspace (Owner, Maintainer, Guest).

* **Query Parameters**:
  * `status` *(optional)*: Filter by status (`active`, `paused`, `completed`, `failed`, `archived`).
  * `limit` *(optional, default 50, max 200)*: Maximum items to return.
  * `offset` *(optional, default 0)*: Pagination offset.
* **Response (`200 OK`)**:
  ```json
  {
    "tasks": [
      {
        "id": "7b8849b2-302a-4a24-9b2f-2d9c15814be1",
        "project_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
        "created_by_user_id": "operator",
        "title": "Deploy Cluster",
        "objective_summary": "Deploy 3-node HA Redis cluster",
        "status": "active",
        "log_directory": "storage/tenants/admin/projects/proj-1/tasks/task-1/logs",
        "created_at": "2026-08-23T14:10:00Z",
        "updated_at": "2026-08-23T14:15:00Z"
      }
    ],
    "total": 1,
    "limit": 50,
    "offset": 0
  }
  ```

#### `POST /api/v1/projects/:project_id/tasks`
Creates a new task chat and provisions an isolated server-side log directory (Owner or Maintainer only).

* **Request Body**:
  ```json
  {
    "title": "Deploy Cluster",
    "objective_summary": "Deploy 3-node HA Redis cluster"
  }
  ```
* **Response (`201 Created`)**: Created `TaskChat` entity.

#### `GET /api/v1/projects/:project_id/tasks/:task_id`
Retrieves single task chat metadata (Owner, Maintainer, Guest).

#### `PATCH /api/v1/projects/:project_id/tasks/:task_id`
Updates task title, objective summary, or lifecycle status (`active`, `paused`, `completed`, `failed`, `archived`) (Owner or Maintainer only).

* **Request Body**:
  ```json
  {
    "title": "Deploy Cluster (Updated)",
    "status": "completed"
  }
  ```
* **Response (`200 OK`)**: Updated `TaskChat` entity.

#### `DELETE /api/v1/projects/:project_id/tasks/:task_id`
Permanently deletes a task chat, its messages, and its on-disk log directory (Owner only).

* **Response (`204 No Content`)**: Empty body.

#### `GET /api/v1/projects/:project_id/tasks/:task_id/messages`
Retrieves paginated, sequentially-ordered conversation messages for a task chat.

* **Query Parameters**:
  * `limit` *(optional, default 50, max 200)*: Maximum messages to return.
  * `after_seq` *(optional)*: Fetch messages with `sequence_number > after_seq`.
  * `before_seq` *(optional)*: Fetch messages with `sequence_number < before_seq`.
* **Response (`200 OK`)**:
  ```json
  {
    "messages": [
      {
        "id": "3d9ef961-d11e-450a-8bf7-10c0cf91fbe3",
        "task_id": "7b8849b2-302a-4a24-9b2f-2d9c15814be1",
        "sender_role": "user",
        "sender_id": "operator",
        "content": "Please generate the OpenTofu blueprint for Redis.",
        "metadata_json": "{\"turn\":1}",
        "sequence_number": 1,
        "created_at": "2026-08-23T14:12:00Z"
      }
    ],
    "has_more": false,
    "next_cursor": 1
  }
  ```

#### `POST /api/v1/projects/:project_id/tasks/:task_id/messages`
Appends a message or agent execution step to an active task chat with guaranteed monotonic sequence numbering (Owner or Maintainer only).

* **Validation Rules**:
  * Task status must be `active` (returns `409 Conflict` if paused, completed, or failed).
  * Sender role must be one of `user`, `assistant`, `system`, `tool_call`, `tool_result`, `agent_step`.
  * Content must be non-empty and ≤ 1 MiB.
* **Request Body**:
  ```json
  {
    "sender_role": "user",
    "content": "Please generate the OpenTofu blueprint for Redis.",
    "metadata_json": { "turn": 1 }
  }
  ```
* **Response (`201 Created`)**: Created `ChatMessage` entity with assigned `sequence_number`.

#### `GET /api/v1/projects/:project_id/tasks/:task_id/logs`
Lists execution trace log files in the task's sandboxed log directory.

* **Response (`200 OK`)**:
  ```json
  {
    "log_directory": "storage/tenants/admin/projects/proj-1/tasks/task-1/logs",
    "files": [
      {
        "filename": "execution.log",
        "size_bytes": 4096,
        "modified_at": "2026-08-23T14:15:30Z"
      }
    ]
  }
  ```

---

### 6. Project Central Memory & Document Catalogue

#### `GET /api/v1/projects/:project_id/memory`
Retrieves the project central memory hub. Lazy-initialized (returns null values rather than 404 if not yet populated).

* **Response (`200 OK`)**:
  ```json
  {
    "id": "c89b21f3-10e1-4c6e-a398-e7c6b9071c12",
    "project_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
    "architecture_summary": "Distributed microservice architecture with Axum and SQLite WAL",
    "stack_outline_json": "{\"services\":[\"backend-engine\",\"worker\"],\"database\":\"sqlite\"}",
    "config_defaults_json": "{\"log_level\":\"info\",\"max_concurrency\":16}",
    "updated_at": "2026-08-23T14:20:00Z",
    "updated_by_user_id": "operator"
  }
  ```

#### `PATCH /api/v1/projects/:project_id/memory`
Updates or initializes project central memory via atomic upsert (Owner or Maintainer only).

* **Request Body**:
  ```json
  {
    "architecture_summary": "Distributed microservice architecture with Axum and SQLite WAL",
    "stack_outline_json": { "services": ["backend-engine", "worker"], "database": "sqlite" },
    "config_defaults_json": { "log_level": "info", "max_concurrency": 16 }
  }
  ```
* **Response (`200 OK`)**: Updated `ProjectCentralMemory` entity.

#### `GET /api/v1/projects/:project_id/docs`
Lists document summaries in the project central memory catalogue (omits large `content_markdown` payloads).

* **Query Parameters**:
  * `doc_type` *(optional)*: Filter by category (`architecture_spec`, `stack_blueprint`, `guidelines`, `config_schema`, `general_doc`).
  * `limit` *(optional, default 50, max 200)*.
  * `offset` *(optional, default 0)*.
* **Response (`200 OK`)**:
  ```json
  {
    "documents": [
      {
        "id": "5fa23d11-419b-4b1d-872e-83d81b8319f0",
        "project_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
        "title": "System Architecture Specification",
        "slug": "arch-spec",
        "doc_type": "architecture_spec",
        "version": 2,
        "updated_at": "2026-08-23T14:22:00Z",
        "updated_by_user_id": "operator"
      }
    ],
    "total": 1
  }
  ```

#### `POST /api/v1/projects/:project_id/docs`
Creates a new document in project central memory (Owner or Maintainer only).

* **Validation Rules**:
  * Slug must match `^[a-z0-9][a-z0-9_-]{0,127}$` and be unique within the project (returns `409 Conflict` on duplicate).
  * Category must be one of `architecture_spec`, `stack_blueprint`, `guidelines`, `config_schema`, `general_doc`.
  * Content markdown must be ≤ 128 KiB.
* **Request Body**:
  ```json
  {
    "title": "System Architecture Specification",
    "slug": "arch-spec",
    "doc_type": "architecture_spec",
    "content_markdown": "# System Architecture\nInitial overview."
  }
  ```
* **Response (`201 Created`)**: Created `ProjectDocument` entity with initial `version = 1`.

#### `GET /api/v1/projects/:project_id/docs/:doc_id`
Retrieves full document details including `content_markdown` by document ID or slug.

#### `PATCH /api/v1/projects/:project_id/docs/:doc_id`
Updates document content with optimistic concurrency control (Owner or Maintainer only).

* **Validation Rules**:
  * Must provide `expected_version` matching current database version. If version has changed, returns `409 Conflict` (`version_conflict`).
* **Request Body**:
  ```json
  {
    "content_markdown": "# System Architecture\nUpdated revision.",
    "expected_version": 1
  }
  ```
* **Response (`200 OK`)**: Updated `ProjectDocument` entity with incremented `version = 2`.

#### `DELETE /api/v1/projects/:project_id/docs/:doc_id`
Permanently deletes a document from project central memory (Owner only).

* **Response (`204 No Content`)**: Empty body.

---

### 7. Project LLM Inference Governance & Agent Customization

#### `GET /api/v1/projects/:project_id/inference`
Lists all inference overrides (workspace-wide and per-agent) configured for a project.

#### `PUT /api/v1/projects/:project_id/inference`
Sets or replaces workspace-wide LLM inference credentials with project DEK encryption (Owner or Maintainer only).

#### `DELETE /api/v1/projects/:project_id/inference`
Removes workspace-wide inference override.

#### `PUT /api/v1/projects/:project_id/inference/agents/:agent_role`
Sets or replaces agent-role-specific LLM inference credentials (Tier 1 override) (Owner or Maintainer only).

#### `DELETE /api/v1/projects/:project_id/inference/agents/:agent_role`
Removes agent-role-specific inference override.

#### `GET /api/v1/projects/:project_id/agents`
Lists effective configuration summaries for all 7 specialized agent roles (`orchestrator`, `customer_comm`, `design`, `quality_control`, `execution`, `monitoring`, `cost_intelligence`).

#### `GET /api/v1/projects/:project_id/agents/:agent_role`
Retrieves single agent detailed configuration including full effective system prompt text.

#### `PATCH /api/v1/projects/:project_id/agents/:agent_role`
Customizes agent system prompt (up to 64 KiB), model ID, or temperature [0.0, 2.0] (Owner or Maintainer only).

#### `DELETE /api/v1/projects/:project_id/agents/:agent_role/prompt`
Resets agent prompt to platform filesystem default (`config/prompts/<role>.md`).

---

### 8. Secret Vault

#### `GET /api/v1/vault`
Lists all encrypted secrets stored for the calling user.

#### `POST /api/v1/vault`
Encrypts and stores a new API key, SSH key, or certificate with AES-256-GCM using the user's derived KEK.

#### `DELETE /api/v1/vault/:entry_id`
Deletes a stored secret.

---

### 9. Deployment Lifecycle & Compliance Audit

#### `GET /api/v1/deployments`
Lists deployment requests for the caller or project.

#### `POST /api/v1/deployments`
Submits a new infrastructure deployment intent and initiates orchestrator discovery.

#### `GET /api/v1/deployments/:deployment_id`
Retrieves current deployment state and plan artifacts.

#### `POST /api/v1/deployments/:deployment_id/approve`
Approves a planned deployment for microVM execution.

#### `POST /api/v1/deployments/:deployment_id/reject`
Rejects a planned deployment.

#### `GET /api/v1/deployments/:deployment_id/audit`
Retrieves the immutable SHA-256 chained audit diary entries for the deployment session.

#### `GET /api/v1/deployments/:deployment_id/token-usage`
Retrieves token consumption metrics and estimated USD inference cost for the deployment.

---

### 10. WebSocket Real-Time Relay

#### `GET /ws/sessions/:session_id?token=<forma_token>`
Establishes a bi-directional WebSocket connection for interactive agent streaming. Requires a valid token query parameter and verifies that the authenticated user is an authorized member (Owner or Maintainer) of the session's project.
