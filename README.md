# Forma — Autonomous Backend Engine Core

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.97%2B-orange.svg)](https://www.rust-lang.org/)
[![Docker](https://img.shields.io/badge/Docker-Alpine_musl-2496ED.svg)](./Dockerfile)

**Forma Backend Engine** is a containerized Rust service that orchestrates specialized AI agents to automate cloud infrastructure provisioning, verification, and lifecycle management with strict security boundaries, multi-user Role-Based Access Control, dynamic multi-tier LLM inference governance, and zero-data-loss persistence.

---

## Key Capabilities & Architectural Pillars

1. **Hardware-Isolated MicroVM Sandboxes**: All infrastructure-as-code execution (OpenTofu, Ansible) and shell commands run inside ephemeral, lightweight Alpine Linux microVMs via Cloud Hypervisor and `virtiofsd`. Host and container shells are never directly exposed.
2. **Multi-User Role-Based Access Control**: Fine-grained access control across platform (`Admin`, `Maintainer`, `Guest`) and project collaboration (`Owner`, `Maintainer`, `Guest`) tiers with complete IDOR protection.
3. **Dynamic Multi-Tier LLM Inference Governance**: Three-tier resolution cascade resolving credentials and model parameters from (1) Agent-specific project overrides, (2) Workspace-wide project overrides, (3) Admin-configured global providers with AES-256-GCM envelope encryption, and (4) local TOML fallback.
4. **Granular Agent System Prompt Customization**: Project owners and maintainers can customize system prompts (up to 64 KiB) and parameters for all 7 specialized agents, inheriting from platform default Markdown templates.
5. **Four-Phase Safety Gate**: Infrastructure state transitions strictly follow `Design Proposal → Discussion → Agreement → Execution`. No mutating action begins without explicit, cryptographically recorded operator approval.
6. **Zero-Data-Loss & Tamper-Evident Audit Diary**: Relational state backed by embedded SQLite (WAL mode) with idempotent schema migrations and SHA-256 cryptographic hash chaining on every state transition and routing decision.

---

## Environment Variables & Configuration

| Variable | Description | Default |
|---|---|---|
| `FORMA_MASTER_KEY` | 32-byte master encryption key (hex or raw string) | Generated ephemerally in dev |
| `FORMA_TOKEN_SECRET` | Secret key used for HMAC-SHA256 session token signatures | Generated ephemerally in dev |
| `FORMA__DATABASE__DRIVER` | Active database driver (`sqlite` or `mysql`) | `sqlite` |
| `FORMA__DATABASE__URL` | Database connection DSN or SQLite URL | `sqlite:forma.db?mode=rwc` |

---

## Repository Layout

```text
backend-engine/
├── Cargo.toml                  # Workspace dependencies and package metadata
├── Dockerfile                  # Alpine multi-stage musl container build
├── config/
│   ├── engine.toml             # Host, database, and microVM configuration
│   ├── inference.toml          # LLM provider profiles and agent bindings
│   └── prompts/                # Dedicated agent system instruction templates
├── src/
│   ├── main.rs                 # Tokio runtime entry point and server startup
│   ├── api/                    # Axum HTTP REST and WebSocket session relay
│   ├── auth/                   # Bootstrap key management and elevation
│   ├── orchestration/          # FSM, Agent Broker, and Hash-Chained Audit Diary
│   ├── sandbox/                # MicroVM lifecycle, virtiofsd, vsock IPC
│   ├── inference/              # Multi-provider LLM abstraction layer and drivers
│   ├── storage/                # AES-256-GCM envelope encryption, KDF, vault
│   ├── db/                     # SQLite pool and multi-driver schema migrations
│   └── error.rs                # Typed error handling (thiserror)
├── assets/microvm/alpine-init/ # Custom lightweight musl guest init binary
├── scripts/                    # Platform-agnostic shell automation scripts
├── .githooks/                  # Pre-commit, post-commit hooks and installers
├── wiki/                       # Comprehensive documentation reference
└── tests/                      # Table-driven unit and integration test suites
```

---

## Build & Development Guide

### Prerequisites
- **Rust Toolchain**: `cargo` with `clippy`, `cargo-about`
- **C Compiler & musl target**:
  ```bash
  rustup target add x86_64-unknown-linux-musl
  ```
- **Git**

### Local Build & Testing

```bash
# Check code compilation
cargo check

# Run all unit and integration test suites
cargo test

# Run strict clippy analysis
cargo clippy

# Build enterprise rustdoc documentation
cargo doc --no-deps --open
```

---

## Docker Container Build & Run

The backend engine is engineered to run in a minimal Alpine Linux container with KVM hardware virtualization passthrough:

```bash
# Build multi-stage Alpine Docker image
docker build -t forma-backend-engine:latest .

# Run container with /dev/kvm passthrough and persisted data volumes
docker run -d \
  --name forma-backend \
  --device /dev/kvm:/dev/kvm \
  -p 8080:8080 \
  -e FORMA_MASTER_KEY="your-32-byte-master-key-here" \
  -e FORMA_TOKEN_SECRET="your-32-byte-token-secret-here" \
  -v /var/lib/forma/data:/var/lib/forma/data \
  -v /var/lib/forma/vault:/var/lib/forma/vault \
  forma-backend-engine:latest
```

---

## License & Commercial Inquiries

* This project is licensed under the **GNU Affero General Public License Version 3 (GNU AGPLv3)**. See [LICENSE](./LICENSE) for the full license text.

Copyright (C) 2026 Lukáš Havel. All rights reserved.
