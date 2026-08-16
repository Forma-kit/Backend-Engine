<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# API Reference

The **Forma Backend Engine** exposes a high-performance RESTful API and bi-directional real-time WebSocket event streams for multi-agent infrastructure orchestration.

---

## Base URL & Authentication

* **Base URL**: `http://localhost:8080/api/v1`
* **WebSocket Base URL**: `ws://localhost:8080/ws`
* **Authentication Scheme**: Signed Bearer session token
  ```http
  Authorization: Bearer forma_token.<user_id_b64>.<expiry_unix>.<signature_b64>
  ```

---

## <a name="rest-api"></a> REST API Endpoints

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

### 2. Authentication & Session Management

#### `POST /api/v1/auth/login`
Authenticates a user, provisions the account if new, dynamically derives the per-user Key Encryption Key (KEK) into memory, and returns an HMAC-SHA256 signed session token.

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
    "token": "forma_token.b3BlcmF0b3I.1786886400.x8K_9j4mL...",
    "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
    "username": "operator"
  }
  ```
* **Error Responses**:
  * `401 Unauthorized`: Password verification failure or invalid credentials.

#### `POST /api/v1/auth/logout`
Revokes the calling user's active session token in the `redb` revocation store and evicts their cached KEK from memory.

* **Headers**: `Authorization: Bearer <token>`
* **Response (`200 OK`)**

---

### 3. Project Workspaces

#### `GET /api/v1/projects`
Retrieves all encrypted project workspaces belonging to the authenticated user.

* **Headers**: `Authorization: Bearer <token>`
* **Response (`200 OK`)**:
  ```json
  [
    {
      "id": "e3a89e47-5d28-4444-93aa-c081e7d0f91b",
      "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
      "name": "production-infrastructure",
      "last_committed_at": "2026-08-16T18:30:00Z",
      "created_at": "2026-08-15T12:00:00Z"
    }
  ]
  ```

#### `POST /api/v1/projects`
Generates a new Data Encryption Key (DEK), wraps it with the user's active session KEK, and initializes an encrypted workspace root on disk.

* **Request Body**:
  ```json
  {
    "name": "production-infrastructure"
  }
  ```
* **Response (`201 Created`)**:
  ```json
  {
    "id": "e3a89e47-5d28-4444-93aa-c081e7d0f91b",
    "name": "production-infrastructure"
  }
  ```
* **Error Responses**:
  * `409 Conflict`: A workspace with this name already exists for the user.

#### `DELETE /api/v1/projects/:project_id`
Deletes an encrypted workspace from disk and database. Rejects deletion if active deployment requests are running.

* **Response (`200 OK`)**
* **Error Responses**:
  * `409 Conflict`: Cannot delete project workspace while active deployments are in progress.
  * `404 Not Found`: Project workspace ID does not exist.

---

### 4. Secret Vault

#### `GET /api/v1/vault`
Lists metadata for all secrets stored by the user without exposing ciphertext or plaintext payloads.

* **Response (`200 OK`)**:
  ```json
  [
    {
      "id": "11a2b3c4-5d6e-7f8a-9b0c-1d2e3f4a5b6c",
      "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
      "label": "aws-production-api-key",
      "secret_type": "api_key",
      "provider_tag": "aws",
      "created_at": "2026-08-16T10:00:00Z",
      "last_used_at": "2026-08-16T18:45:00Z"
    }
  ]
  ```

#### `POST /api/v1/vault`
Encrypts a plaintext credential using AES-256-GCM envelope encryption wrapped by the session KEK and saves it to the vault table.

* **Request Body**:
  ```json
  {
    "label": "aws-production-api-key",
    "secret_type": "api_key",
    "provider_tag": "aws",
    "payload": "AKIAIOSFODNN7EXAMPLE:wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
  }
  ```
* **Response (`201 Created`)**:
  ```json
  {
    "id": "11a2b3c4-5d6e-7f8a-9b0c-1d2e3f4a5b6c",
    "label": "aws-production-api-key"
  }
  ```

#### `DELETE /api/v1/vault/:entry_id`
Removes an encrypted secret from the vault.

* **Response (`200 OK`)**

---

### 5. Deployment Lifecycle & Orchestration

#### `POST /api/v1/deployments`
Initiates a new deployment pipeline in `Discovery` state and creates an associated `OrchestratorSession`.

* **Request Body**:
  ```json
  {
    "title": "Deploy High-Availability PostgreSQL Cluster",
    "user_intent": "Provision 3-node PostgreSQL cluster with streaming replication on AWS",
    "project_id": "e3a89e47-5d28-4444-93aa-c081e7d0f91b",
    "autonomy_tier": 2
  }
  ```
* **Response (`201 Created`)**:
  ```json
  {
    "deployment_id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
    "session_id": "sess_01HX9ABC123",
    "state": "Discovery"
  }
  ```

#### `GET /api/v1/deployments`
Lists all deployment requests for the authenticated user ordered by creation timestamp.

* **Response (`200 OK`)**:
  ```json
  [
    {
      "id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
      "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
      "project_id": "e3a89e47-5d28-4444-93aa-c081e7d0f91b",
      "title": "Deploy High-Availability PostgreSQL Cluster",
      "user_intent_raw": "Provision 3-node PostgreSQL cluster with streaming replication on AWS",
      "state": "PendingApproval",
      "autonomy_tier": 2,
      "created_at": "2026-08-16T18:00:00Z",
      "updated_at": "2026-08-16T18:05:00Z",
      "completed_at": null,
      "locked_by": null
    }
  ]
  ```

#### `GET /api/v1/deployments/:deployment_id`
Fetches complete lifecycle status, associated project, and current state of a deployment.

#### `POST /api/v1/deployments/:deployment_id/approve`
Mandatory operator approval gate: acquires an exclusive execution lock (`locked_by`) and advances the finite state machine from `PendingApproval` to `Executing`.

* **Response (`200 OK`)**:
  ```json
  {
    "status": "approved",
    "deployment_id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
    "new_state": "Executing"
  }
  ```

#### `POST /api/v1/deployments/:deployment_id/reject`
Rejects the proposal, transitions state to `Rejected`, releases execution locks, and halts the deployment workflow.

* **Response (`200 OK`)**:
  ```json
  {
    "status": "rejected",
    "deployment_id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
    "new_state": "Rejected"
  }
  ```

#### `GET /api/v1/deployments/:deployment_id/audit`
Retrieves chronological audit diary entries. Supports `?verify=true` to cryptographically validate the SHA-256 hash chain against tamper attempts.

* **Query Parameters**:
  * `verify=true` (optional): Validates SHA-256 link integrity across all diary records.
* **Response (`200 OK`)**:
  ```json
  {
    "deployment_id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
    "chain_valid": true,
    "entries": [
      {
        "id": "aud_01",
        "entry_type": "state_transition",
        "summary": "Transitioned from Discovery to Designing",
        "hash": "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4",
        "prev_hash": "0000000000000000000000000000000000000000000000000000000000000000",
        "created_at": "2026-08-16T18:00:01Z"
      }
    ]
  }
  ```

#### `GET /api/v1/deployments/:deployment_id/token-usage`
Returns token consumption metrics across all 7 agent roles and calculates estimated USD cost.

* **Response (`200 OK`)**:
  ```json
  {
    "deployment_id": "d748f2c0-8a19-4b6e-bcf3-194fa82e9b01",
    "total_prompt_tokens": 14250,
    "total_completion_tokens": 3820,
    "total_tokens": 18070,
    "estimated_cost_usd": 0.0845,
    "by_agent": {
      "orchestrator": { "tokens": 4200, "cost_usd": 0.021 },
      "design": { "tokens": 8950, "cost_usd": 0.0447 },
      "quality_control": { "tokens": 4920, "cost_usd": 0.0188 }
    }
  }
  ```

---

### 6. Inference Configuration & Hot-Patching

#### `GET /api/v1/config/providers`
Lists configured LLM inference providers (`openai`, `anthropic`, `gemini`, etc.).

#### `GET /api/v1/config/agents`
Lists agent roles, model profile bindings, fallback profiles, token limits, and enablement status.

#### `PATCH /api/v1/config/agents/:agent_role`
Hot-patches an agent's model profile or token budget without restarting the backend engine.

* **Path Parameter**: `agent_role` (`orchestrator`, `customer_comm`, `design`, `quality_control`, `execution`, `monitoring`, `cost_intelligence`)
* **Request Body**:
  ```json
  {
    "profile": "claude-3-7-sonnet",
    "fallback_profile": "gpt-4o",
    "token_budget_per_run": 50000,
    "enabled": true
  }
  ```
* **Response (`200 OK`)**:
  ```json
  {
    "status": "updated",
    "agent": "design",
    "binding": {
      "profile": "claude-3-7-sonnet",
      "fallback_profile": "gpt-4o",
      "token_budget_per_run": 50000,
      "enabled": true
    }
  }
  ```

---

## <a name="websocket-events"></a> WebSocket Stream Relay

Connect to full-duplex session streams:
```text
ws://localhost:8080/ws/sessions/:session_id
```

### Client Messages (Sent to Server)
```json
{
  "type": "user_message",
  "payload": {
    "content": "Add multi-AZ failover to the PostgreSQL configuration"
  }
}
```

### Server Telemetry Messages (Streamed to Client)
```json
{
  "type": "agent_chunk",
  "payload": {
    "agent_role": "CustomerComm",
    "delta": "I am updating the OpenTofu module with an additional standby node in us-east-1b."
  }
}
```
