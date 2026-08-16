# Forma — Autonomous Backend Engine Core

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.78%2B-orange.svg)](https://www.rust-lang.org/)
[![Docker](https://img.shields.io/badge/Docker-Alpine_musl-2496ED.svg)](./Dockerfile)

**Forma Backend Engine** is a high-performance, containerized Rust service that orchestrates specialized AI agents to automate cloud infrastructure provisioning, verification, and lifecycle management with strict security boundaries and zero-data-loss persistence.

---

## Key Capabilities & Architectural Pillars

1. **Hardware-Isolated MicroVM Sandboxes**: All infrastructure-as-code execution (OpenTofu, Ansible) and shell commands run inside ephemeral, lightweight Alpine Linux microVMs via Cloud Hypervisor and `virtiofsd`. Host and container shells are never directly exposed.
2. **Role-Based Text Shells**: Quality Control, Monitoring, and Design agents receive kernel-enforced **read-only** microVM text shells for syntax auditing and inspection; mutating operations and raw secrets are strictly isolated to the Execution Agent during approved runs.
3. **Four-Phase Safety Gate**: Infrastructure state transitions strictly follow `Design Proposal → Discussion → Agreement → Execution`. No mutating action begins without explicit, cryptographically recorded operator approval.
4. **Multi-Tenant Envelope Encryption**: Per-user encrypted directories, per-project Data Encryption Keys (DEKs), and encrypted secret vaults (API keys, SSH certificates) powered by AES-256-GCM and Argon2id KDF.
5. **Generic Multi-Provider Inference Layer**: Pluggable LLM runtime supporting OpenAI-compatible endpoints, Anthropic Messages, Google Gemini, and generic HTTP REST/SSE APIs with hot-reloadable configuration.
6. **Zero-Data-Loss & Tamper-Evident Audit Diary**: Relational state backed by embedded SQLite (WAL mode) with SHA-256 cryptographic hash chaining on every state transition and routing decision.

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
│   ├── orchestration/          # FSM, Agent Broker, and Hash-Chained Audit Diary
│   ├── sandbox/                # MicroVM lifecycle, virtiofsd, vsock IPC
│   ├── inference/              # Multi-provider LLM abstraction layer and drivers
│   ├── storage/                # AES-256-GCM envelope encryption, KDF, vault
│   ├── db/                     # Embedded SQLite pool and migrations
│   └── error.rs                # Typed error handling (thiserror)
├── assets/microvm/alpine-init/ # Custom lightweight musl guest init binary
├── scripts/                    # Platform-agnostic shell automation scripts
├── .githooks/                  # Pre-commit, post-commit hooks and installers
└── tests/                      # Unit and integration test suites
```

---

## Build & Development Guide

### Prerequisites
- **Rust Toolchain**: Rust 1.78+ (Edition 2021) with `cargo`
- **C Compiler & musl target** (for Alpine target compilation):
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
cargo clippy -- -D warnings

# Build enterprise rustdoc documentation
cargo doc --no-deps --open
```

---

## Docker Container Build & Run

The backend engine is engineered to run in a minimal Alpine Linux container with KVM hardware virtualization passthrough for ephemeral microVM sandboxes:

```bash
# Build multi-stage Alpine Docker image
docker build -t forma-backend-engine:latest .

# Run container with /dev/kvm passthrough and persisted data volumes
docker run -d \
  --name forma-backend \
  --device /dev/kvm:/dev/kvm \
  -p 8080:8080 \
  -v /var/lib/forma/data:/var/lib/forma/data \
  -v /var/lib/forma/vault:/var/lib/forma/vault \
  forma-backend-engine:latest
```

---

## Git Hooks & Developer Workflow

This repository includes platform-agnostic client-side Git hooks that automate repository health, documentation generation, and SPDX license enforcement:

```bash
# Enable repository Git hooks
sh .githooks/install-hooks.sh
```

- **`pre-commit`**: Stashes uncommitted modifications, detects staged file types, runs `cargo check`, `cargo test`, `cargo doc`, and `cargo-about` only for code/dependency changes (skipping compilation stages for documentation-only commits for fast workflows), and verifies SPDX header compliance.
- **`post-commit`**: Restores any uncommitted modifications stashed during `pre-commit`.

---

## Contributing & CLA

We welcome contributions to Forma! All contributors must agree to the [Contributor License Agreement (CLA)](./CLA.md) and certify their commits using the Developer Certificate of Origin (DCO):

```bash
git commit -s -m "feat(sandbox): add configurable vsock buffer limits"
```

Please see [CONTRIBUTING.md](./CONTRIBUTING.md) for current maintainer listings and contribution procedures.

---

## License & Commercial Inquiries

* **Open Source License**: This project is licensed under the **GNU Affero General Public License Version 3 (GNU AGPLv3)**. See [LICENSE](./LICENSE) for the full license text.

Copyright (C) 2026 Lukáš Havel. All rights reserved.
