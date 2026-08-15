#!/bin/sh
# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

set -e

# Determine repository root
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$REPO_ROOT"

OUTPUT_DIR="${REPO_ROOT}/wiki-dist"
echo "==> Generating Forma Backend Engine Wiki Documentation in '${OUTPUT_DIR}'..."

# Ensure clean output directory
rm -rf "$OUTPUT_DIR"
mkdir -p "$OUTPUT_DIR"

# ------------------------------------------------------------------------------
# 1. _sidebar.md - Persistent Sidebar Navigation
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/_sidebar.md"
<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

### [Forma Engine Home](home)

* **[Architecture Overview](architecture)**
  * [Core Subsystems](architecture#subsystems)
  * [Execution Flow](architecture#execution-flow)
* **[API Reference](api-reference)**
  * [REST Endpoints](api-reference#rest-api)
  * [WebSocket Streams](api-reference#websocket-events)
* **[Security & Sandboxing](security-and-sandboxing)**
  * [MicroVM Isolation](security-and-sandboxing#microvm-isolation)
  * [Zero-Knowledge Vault](security-and-sandboxing#vault-and-cryptography)
  * [QC Quality Gate](security-and-sandboxing#qc-quality-gate)
* **[Development Guide](development-guide)**
  * [Local Setup](development-guide#local-setup)
  * [Testing & Checks](development-guide#testing-and-checks)
  * [Git Hooks](development-guide#git-hooks-workflow)
* **[Licensing & Compliance](licensing-and-compliance)**
  * [GNU AGPLv3](licensing-and-compliance#gnu-agplv3-license)
  * [Contributor License Agreement](licensing-and-compliance#contributor-license-agreement-cla)
  * [Developer Sign-off (DCO)](licensing-and-compliance#developer-certificate-of-origin-dco)
  * [Third-Party Licenses](licensing-and-compliance#third-party-licenses)
EOF

# ------------------------------------------------------------------------------
# 2. home.md - Wiki Landing Page
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/home.md"
# Forma Backend Engine

Welcome to the **Forma Backend Engine** official project wiki.

The **Forma Backend Engine** is an industrial-grade, high-performance execution runtime and orchestration platform built in Rust. It powers multi-agent code execution, automated quality control (QC) verification gates, encrypted credential vaults, and fully isolated microVM execution environments.

---

## 🧭 Documentation Index

| Section | Description |
| :--- | :--- |
| **[Architecture Overview](architecture)** | Detailed breakdown of the 6 core subsystems and system data flows. |
| **[API Reference](api-reference)** | Complete specification of REST endpoints, WebSocket streams, and payload models. |
| **[Security & Sandboxing](security-and-sandboxing)** | Deep dive into hardware microVM isolation (`/dev/kvm`), Zero-Knowledge Vault, and tamper-evident audit chains. |
| **[Development Guide](development-guide)** | Build instructions, test suites, git hooks workflow, and code standards. |
| **[Licensing & Compliance](licensing-and-compliance)** | GNU AGPLv3 terms, Harmony CLA agreement, DCO sign-offs, and third-party SBOM. |

---

## 🏛️ System Architecture at a Glance

```
                                  ┌───────────────────────────┐
                                  │      Client / UI / CLI    │
                                  └─────────────┬─────────────┘
                                                │ REST / WebSockets
                                                ▼
┌─────────────────────────────────────────────────────────────────────────────────────────┐
│                                 Forma Backend Engine                                    │
│                                                                                         │
│  ┌───────────────────────┐   ┌───────────────────────┐   ┌───────────────────────────┐  │
│  │   API & WebSockets    │──▶│  Deploy Orchestrator  │──▶│      QC Quality Gate      │  │
│  │  (Axum / Tokio / SSE) │   │ (Async State Machine) │   │ (AST & AST-grep / Linters)│  │
│  └───────────────────────┘   └───────────┬───────────┘   └─────────────┬─────────────┘  │
│                                          │                             │                │
│                                          ▼                             ▼                │
│  ┌───────────────────────┐   ┌───────────────────────┐   ┌───────────────────────────┐  │
│  │ Zero-Knowledge Vault  │   │  MicroVM / Jailer     │   │ Tamper-Evident Hash Chain │  │
│  │(ChaCha20-Poly1305/KDF)│   │ (KVM / QEMU / Chroot) │   │ (SHA-256 Ledger Audit Log)│  │
│  └───────────────────────┘   └───────────────────────┘   └───────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 🚀 Quick Links
* **Repository**: [Source Code](file:///../)
* **License**: [GNU AGPLv3](licensing-and-compliance#gnu-agplv3-license)
* **Author**: Lukáš Havel `<havel.lukas@live.com>`
EOF

# ------------------------------------------------------------------------------
# 3. architecture.md - Deep Dive into Subsystems
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/architecture.md"
# Architecture Overview

The Forma Backend Engine is structured into six independent, decoupled subsystems designed for maximum reliability, low-latency execution, and zero trust.

---

## <a name="subsystems"></a> Core Subsystems

### 1. Orchestration & State Machine Engine
* **Role**: Coordinates asynchronous deployment lifecycles, health evaluations, and agent state transitions.
* **State Flow**: `Pending` ➔ `Preparing` ➔ `Compiling` ➔ `Testing` ➔ `Deploying` ➔ `Healthy` / `Degraded` / `Failed` ➔ `RolledBack`.
* **Reliability**: Any fatal condition during execution automatically triggers a deterministic atomic rollback to the previous known good state.

### 2. QC Quality Gate
* **Role**: Enforces automated code quality and security verification prior to runtime promotion.
* **Rule Engine**: Evaluates AST structure, complexity metrics, forbidden pattern lints, and test coverage thresholds.
* **Non-Bypassable**: Deployments cannot reach `Deploying` status without a passing QC validation certificate.

### 3. Sandboxing & MicroVM Isolation Subsystem
* **Role**: Spawns isolated execution environments for untrusted agent-generated code.
* **Isolation Levels**:
  * **MicroVM (Level 3)**: Dedicated hardware virtualization via `/dev/kvm` (Firecracker / QEMU).
  * **OS Chroot Jail (Level 2)**: Linux namespaces, cgroups, `chroot`, read-only bind mounts, and memory/CPU limits.
  * **Process-level Sandbox (Level 1)**: Ephemeral working directories with restricted environment variables.

### 4. Zero-Knowledge Cryptographic Vault
* **Role**: Secure storage and retrieval of secrets, API credentials, and runtime tokens.
* **Cryptographic Architecture**:
  * **Master Key (KEK)**: Derived via Argon2id from user credentials with unique salt.
  * **Data Encryption Keys (DEKs)**: Ephemeral per-secret 256-bit keys wrapped using ChaCha20-Poly1305.
  * **Zero-Knowledge**: Secrets are encrypted at rest in Redb / SQLite and never touch logs or disk in plaintext.

### 5. Deployment & Atomic Rollback Engine
* **Role**: Manages multi-version deployments, blue/green traffic shifting, and snapshot rollbacks.
* **Rollback Guarantees**: Instant snapshot restoration with automatic cleanup of failed instances and state synchronization.

### 6. High-Performance API & WebSocket Dispatcher
* **Role**: Exposes asynchronous RESTful endpoints and real-time WebSocket / SSE telemetry streams.
* **Stack**: Built on Axum 0.7, Tokio async runtime, and Tower middleware.

---

## <a name="execution-flow"></a> Execution Flow

```mermaid
sequenceDiagram
    participant Client
    participant API as API Subsystem
    participant Orch as Orchestrator
    participant QC as QC Quality Gate
    participant Box as MicroVM Sandbox
    participant Vault as Crypto Vault

    Client->>API: POST /api/v1/deployments
    API->>Vault: Retrieve Decrypted DEKs (ChaCha20)
    API->>Orch: Initialize Deployment (State: Preparing)
    Orch->>QC: Submit Artifact for Analysis
    QC-->>Orch: Validation Passed
    Orch->>Box: Provision MicroVM Sandbox (/dev/kvm)
    Box-->>Orch: Sandbox Executed Cleanly
    Orch->>API: Transition to Healthy
    API-->>Client: 200 OK (Deployment Active)
```
EOF

# ------------------------------------------------------------------------------
# 4. api-reference.md - API Specification
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/api-reference.md"
# API Reference

The Forma Backend Engine provides high-performance RESTful APIs and real-time WebSocket feeds.

---

## Base URL & Authentication

* **Base URL**: `http://localhost:8080/api/v1`
* **Authentication**: Bearer Token / API Key header:
  ```http
  Authorization: Bearer <your-jwt-or-api-key>
  ```

---

## <a name="rest-api"></a> REST Endpoints

### 1. Health & Readiness

#### `GET /api/v1/health`
Returns the status of all internal subsystems (Database, Vault, Sandbox daemon, Orchestrator).

* **Response (`200 OK`)**:
  ```json
  {
    "status": "healthy",
    "subsystems": {
      "database": "connected",
      "vault": "unlocked",
      "sandbox_daemon": "ready",
      "orchestrator": "active"
    },
    "uptime_seconds": 3600
  }
  ```

---

### 2. Authentication

#### `POST /api/v1/auth/login`
Authenticates a user session and unlocks the local cryptographic vault KEK.

* **Request**:
  ```json
  {
    "username": "admin",
    "password": "SecurePassword123!"
  }
  ```
* **Response (`200 OK`)**:
  ```json
  {
    "token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9...",
    "expires_in": 86400
  }
  ```

---

### 3. Deployments

#### `POST /api/v1/deployments`
Triggers an automated deployment pipeline for an artifact.

* **Request**:
  ```json
  {
    "name": "payment-agent-v2",
    "version": "1.2.0",
    "environment": "production",
    "source_archive": "base64_encoded_tarball...",
    "qc_profile": "strict"
  }
  ```
* **Response (`202 Accepted`)**:
  ```json
  {
    "deployment_id": "dep_01HX9ABC123",
    "status": "Preparing",
    "created_at": "2026-08-15T00:00:00Z"
  }
  ```

#### `GET /api/v1/deployments/:id`
Queries the live status and audit hash of a deployment.

#### `POST /api/v1/deployments/:id/rollback`
Forces an immediate rollback to the previous stable snapshot.

---

### 4. Sandbox Management

#### `POST /api/v1/sandboxes`
Provisions an ephemeral microVM sandbox.

* **Request**:
  ```json
  {
    "isolation_level": "microvm",
    "memory_mb": 512,
    "vcpus": 2,
    "timeout_seconds": 60
  }
  ```
* **Response (`201 Created`)**:
  ```json
  {
    "sandbox_id": "sbx_9981a2",
    "status": "Running",
    "socket_path": "/tmp/forma-sbx-9981a2.sock"
  }
  ```

---

## <a name="websocket-events"></a> WebSocket Streams

Connect to real-time event streams:
```text
ws://localhost:8080/api/v1/events/ws
```

### Event Payload Schema
```json
{
  "event_type": "deployment_state_changed",
  "deployment_id": "dep_01HX9ABC123",
  "old_state": "Compiling",
  "new_state": "Testing",
  "timestamp": 1786752000,
  "audit_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```
EOF

# ------------------------------------------------------------------------------
# 5. security-and-sandboxing.md - Security & Sandboxing Deep Dive
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/security-and-sandboxing.md"
# Security & Sandboxing Architecture

Forma is designed with a defense-in-depth security model to execute untrusted, multi-agent AI workloads safely.

---

## <a name="microvm-isolation"></a> MicroVM Isolation

* **Virtualization Backend**: Direct Linux KVM (`/dev/kvm`) virtualization utilizing Firecracker and QEMU microVMs.
* **Kernel & Rootfs Isolation**: Every agent task executes inside an ephemeral guest kernel instance with a copy-on-write overlay filesystem.
* **Resource Limits**: Hard memory ceilings, cgroup CPU quota allocation, and execution timeouts.
* **Network Jails**: Virtual network interfaces (TUN/TAP) restricted by nftables/iptables firewall rules with strict outbound egress whitelisting.

---

## <a name="vault-and-cryptography"></a> Zero-Knowledge Cryptographic Vault

All sensitive parameters, master API keys, and connection credentials are protected using an envelope encryption model:

1. **Key Derivation (Argon2id)**:
   * Master user secret is fed into Argon2id with a unique 128-bit cryptographic salt.
   * Derives the **Key Encryption Key (KEK)** in volatile memory only.
2. **Envelope Encryption (ChaCha20-Poly1305)**:
   * Each secret is encrypted with a unique 256-bit **Data Encryption Key (DEK)**.
   * DEKs are wrapped with the KEK using authenticated ChaCha20-Poly1305.
3. **Memory Safety**:
   * All cryptographic keys implement Rust zeroization traits (`zeroize::ZeroizeOnDrop`) to wipe plaintext key buffers immediately upon deallocation.

---

## <a name="qc-quality-gate"></a> Non-Bypassable QC Quality Gate

The Quality Control subsystem acts as a mandatory validation gate before any deployment can proceed:

* **AST Linting**: Scans code for dangerous patterns, unauthorized system calls, memory leaks, and vulnerabilities.
* **Audit Ledger**: Every QC evaluation produces a SHA-256 hash that is cryptographically chained to the deployment ledger.
* **Tamper Evident**: If any record in the deployment sequence is altered, the entire hash chain fails validation and execution is halted immediately.
EOF

# ------------------------------------------------------------------------------
# 6. development-guide.md - Local Setup and Workflow
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/development-guide.md"
# Development Guide

This guide covers local development, testing, and contribution workflows for the Forma Backend Engine.

---

## <a name="local-setup"></a> Local Setup

### Prerequisites
* **Rust 1.78+**: `rustup default stable`
* **Cargo**: Included with Rust toolchain
* **Git**: With `sh` / Bash available

### Build Commands
```bash
# Check syntax and types across crate and tests
cargo check --lib --tests

# Build development binary
cargo build

# Run local engine server
cargo run
```

---

## <a name="testing-and-checks"></a> Testing and Verification

```bash
# Run all unit and integration tests
cargo test

# Run linter checks with strict warning enforcement
cargo clippy -- -D warnings

# Build documentation locally
cargo doc --no-deps

# Verify SPDX copyright and license headers
sh scripts/check-spdx-headers.sh
```

---

## <a name="git-hooks-workflow"></a> Git Hooks Workflow

The repository includes optimized client-side Git hooks in `.githooks/`.

### Installing Hooks
```bash
sh .githooks/install-hooks.sh
```

### Pre-Commit Validation (`.githooks/pre-commit`)
Before any commit is created, the hook automatically:
1. **Stashes** any unstaged changes to ensure only committed code is verified.
2. Runs **`cargo check --lib --tests`** (incremental syntax check).
3. Runs **`cargo test --quiet`** (incremental test suite).
4. Runs **`cargo doc --no-deps --lib`** (docstring integrity).
5. Verifies third-party licenses with **`cargo-about`**.
6. Audits **SPDX license headers**.

### Commit Sign-Off (DCO)
All commits must include the Developer Certificate of Origin sign-off line:
```bash
git commit -s -m "feat(vault): implement ChaCha20-Poly1305 key rotation"
```
EOF

# ------------------------------------------------------------------------------
# 7. licensing-and-compliance.md - Legal, CLA & SBOM
# ------------------------------------------------------------------------------
cat << 'EOF' > "${OUTPUT_DIR}/licensing-and-compliance.md"
# Licensing & Compliance

The Forma Backend Engine is published under a transparent, copyleft open-source license with a standardized Contributor License Agreement (CLA) and strict SPDX provenance tracking.

---

## <a name="gnu-agplv3-license"></a> GNU AGPLv3 License

This program is free software: you can redistribute it and/or modify it under the terms of the **GNU Affero General Public License** as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.

* **SPDX License Identifier**: `AGPL-3.0-only`
* **Copyright**: `2026 Lukáš Havel <havel.lukas@live.com>`

---

## <a name="contributor-license-agreement-cla"></a> Contributor License Agreement (CLA)

Contributions are governed by the **Harmony Contributor License Agreement (Option 5: Broad Outbound License Grant)**.

* Under this agreement, contributors retain full copyright ownership of their contributions while granting the project steward (Lukáš Havel) a comprehensive, perpetual license to use, sublicense, relicense, and commercially monetize the combined software.
* Agreement with the CLA is certified by adding your name to [CONTRIBUTORS.md](file:///../CONTRIBUTORS.md) and including a DCO sign-off trailer on all commits.

---

## <a name="developer-certificate-of-origin-dco"></a> Developer Certificate of Origin (DCO)

All commits to this repository must carry a DCO sign-off line in the commit message:
```text
Signed-off-by: Your Name <your.email@example.com>
```
You can generate this automatically with:
```bash
git commit -s -m "your commit message"
```

---

## <a name="third-party-licenses"></a> Third-Party Licenses

Below is the automated bill of materials of direct third-party dependencies utilized in the engine:

EOF

# Append THIRD_PARTY_LICENSES.md content if present
if [ -f "${REPO_ROOT}/THIRD_PARTY_LICENSES.md" ]; then
    cat "${REPO_ROOT}/THIRD_PARTY_LICENSES.md" >> "${OUTPUT_DIR}/licensing-and-compliance.md"
else
    echo "*(No third-party license summary found; run 'cargo-about' to generate.)*" >> "${OUTPUT_DIR}/licensing-and-compliance.md"
fi

echo "==> Wiki documentation generated successfully in '${OUTPUT_DIR}'."
ls -la "${OUTPUT_DIR}"
