<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Architecture Overview

The Forma Backend Engine is structured into six independent, decoupled subsystems designed for zero data loss, low-latency execution, dynamic multi-tier inference governance, and zero-trust security.

---

## <a name="subsystems"></a> Core Subsystems

### 1. Core Engine & HTTP API (`src/api/`)
* **Role**: Axum 0.7 HTTP server exposing RESTful endpoints, WebSocket session relays, and live dynamic CORS allow-listing.
* **Authentication & RBAC**: HMAC-SHA256 signed session tokens with Redb-backed instant revocation, user self-service profile/password rotation, and multi-user workspace RBAC (`Owner`, `Maintainer`, `Guest`).
* **Collaboration & Knowledge Management**: Multi-task execution threads with monotonic conversation message history, server-provisioned log isolation, project central memory hubs, and optimistic-concurrency-controlled document catalogues.
* **Telemetry**: Anonymized, PII-sanitized architectural telemetry recording and administrative reporting.

### 2. Orchestration & Agent Broker (`src/orchestration/`)
* **Role**: Coordinates the `DeploymentRequest` finite state machine (`Discovery → Designing → Auditing → PendingApproval → Executing → Verifying → Committed → Completed`).
* **Context Isolation**: Dispatches requests to 7 specialized agents (Orchestrator, CustomerComm, Design, QualityControl, Execution, Monitoring, CostIntelligence) with strictly isolated conversation context windows and customizable system prompts (with filesystem defaults).

### 3. MicroVM Sandbox Runtime (`src/sandbox/`)
* **Role**: Spawns isolated, ephemeral Alpine Linux microVM instances using Cloud Hypervisor and virtiofsd.
* **Access Modes**:
  * **Audit / Inspection Mode**: Read-only filesystem mounts preventing write operations or mutating binaries.
  * **Privileged Execution Mode**: Read-write staged workspace mount with dynamic vsock credential injection for OpenTofu and Ansible.

### 4. Dynamic Multi-Tier LLM Inference Layer (`src/inference/`)
* **Role**: Pluggable LLM provider abstraction supporting OpenAI-compatible streaming endpoints, Anthropic Messages API, Google Gemini, and generic HTTP drivers.
* **Three-Tier Credential Resolution Cascade**:
  1. **Tier 1 (Agent Override)**: Project-specific and agent-role-specific model/key/temperature overrides in `project_inference_overrides`.
  2. **Tier 2 (Project Override)**: Workspace-wide model/key/temperature overrides in `project_inference_overrides`.
  3. **Tier 3 (Platform Global Provider)**: Admin-configured global inference providers in `global_inference_providers`.
  4. **Fallback**: Local filesystem TOML configuration (`config/inference.toml`).
* **Agent System Prompts**: Dynamic prompt customization per project in `agent_prompt_customizations` with inheritance from platform default Markdown templates (`config/prompts/<role>.md`).

### 5. Encrypted Storage & Secret Vault (`src/storage/`)
* **Role**: Secure envelope encryption for workspace files and credentials.
* **Key Derivation**: Argon2id KDF and HKDF-Expand dynamically derive Key Encryption Keys (KEKs) and wrap ephemeral Data Encryption Keys (DEKs) via AES-256-GCM with zero hardcoded key constants.

### 6. Embedded Database Subsystem (`src/db/`)
* **Role**: SQLite WAL mode persistence via SQLx with idempotent schema version tracking, monotonic message sequencing, and SHA-256 cryptographic hash chaining for tamper-evident audit logs.
* **Session Store**: Embedded `redb` database for fast session revocation tracking.
* **Runtime Settings**: Persistent engine settings table (`runtime_engine_settings`) with restart recovery and in-memory dynamic propagation.

---

## <a name="execution-flow"></a> Execution Flow

```mermaid
sequenceDiagram
    participant Client as Operator / Console
    participant API as Axum HTTP API
    participant Orch as Orchestrator Agent
    participant QC as QC Quality Gate
    participant Box as MicroVM Sandbox
    participant Vault as Encrypted Vault

    Client->>API: POST /api/v1/deployments (User Intent)
    API->>Orch: Open Orchestrator Session (Discovery)
    Orch->>QC: Submit Infrastructure Plan
    QC-->>Orch: Compliance Certified (Audit Pass)
    Orch->>Client: Present Design Proposal
    Client->>API: POST /api/v1/deployments/:id/approve
    API->>Orch: Acquire Execution Lock & Advance to Executing
    Orch->>Vault: Retrieve Decrypted Credentials
    Orch->>Box: Provision Alpine MicroVM & Inject via vsock
    Box->>Box: Run Preflight Checks, OpenTofu, Ansible & Postflight Tests
    Box-->>Orch: Verification Passed
    Orch->>Orch: Commit Staged Blueprint to Permanent Workspace
    Orch->>API: Transition to Completed
    API-->>Client: 200 OK (Deployment Live)
```
