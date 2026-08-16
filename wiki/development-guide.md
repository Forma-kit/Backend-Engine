<!-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com> -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Development Guide

This guide covers local development, testing, and contribution workflows for the Forma Backend Engine.

---

## <a name="local-setup"></a> Local Setup

### Prerequisites
* **Rust 1.78+**: `rustup default stable`
* **Cargo**: Included with Rust toolchain
* **Git**: Version 2.20+ with `.githooks` support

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

# Update third-party license disclosures
cargo-about generate about.hbs -o THIRD_PARTY_LICENSES.md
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
2. Checks staged files for code vs. documentation-only changes.
3. For Rust code/dependency modifications: runs **`cargo check`**, **`cargo test`**, **`cargo doc`**, and **`cargo-about`**.
4. For documentation/wiki/non-code modifications: skips heavy compilation and test stages for near-instant commits.
5. Audits **SPDX license headers** across the repository.

### Commit Signing
All commits must be cryptographically signed:
```bash
git commit -S -m "feat(module): descriptive commit message"
```
