<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Forma Backend Engine

Welcome to the **Forma Backend Engine** official project wiki.

The **Forma Backend Engine** is an industrial-grade, headless infrastructure orchestration runtime and agent broker built in Rust. It manages multi-agent conversational infrastructure workflows, automated quality control (QC) verification gates, encrypted credential vaults, and hardware-isolated Alpine Linux microVM execution sandboxes.

---

## 🧭 Documentation Index

| Section | Description |
| :--- | :--- |
| **[Architecture Overview](architecture)** | Detailed breakdown of the 6 core subsystems and system data flows. |
| **[API Reference](api-reference)** | Complete specification of REST endpoints, WebSocket streams, and payload models. |
| **[Security & Sandboxing](security-and-sandboxing)** | Deep dive into Cloud Hypervisor microVM isolation, envelope encryption, HMAC-SHA256 signed session tokens, and vsock credential injection. |
| **[Development Guide](development-guide)** | Build instructions, test suites, git hooks workflow, and code standards. |
| **[Licensing & Compliance](licensing-and-compliance)** | GNU AGPLv3 terms, Harmony CLA agreement, DCO sign-offs, and third-party SBOM. |

---

## 🏛️ System Architecture at a Glance

```
                                  ┌───────────────────────────┐
                                  │   Web Console / API / CLI │
                                  └─────────────┬─────────────┘
                                                │ REST / WebSockets
                                                ▼
┌─────────────────────────────────────────────────────────────────────────────────────────┐
│                                 Forma Backend Engine                                    │
│                                                                                         │
│  ┌───────────────────────┐   ┌───────────────────────┐   ┌───────────────────────────┐  │
│  │   Axum API & Router   │──▶│  Orchestrator Broker  │──▶│     Generic Inference     │  │
│  │ (REST / WebSocket WS) │   │ (FSM & Session Store) │   │ (OpenAI, Anthropic, etc.) │  │
│  └───────────────────────┘   └───────────┬───────────┘   └─────────────┬─────────────┘  │
│                                          │                             │                │
│                                          ▼                             ▼                │
│  ┌───────────────────────┐   ┌───────────────────────┐   ┌───────────────────────────┐  │
│  │   Encrypted Vault     │   │   MicroVM Sandbox     │   │ Immutable SQLite Audit    │  │
│  │(AES-256-GCM / Argon2id│   │(Cloud Hypervisor/Vsock│   │ (SHA-256 Chained Diary)   │  │
│  └───────────────────────┘   └───────────────────────┘   └───────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 🚀 Quick Links
* **Repository**: [Source Code](file:///../)
* **License**: [GNU AGPLv3](licensing-and-compliance#gnu-agplv3-license)
* **Author**: Lukáš Havel `<havel.lukas@live.com>`
