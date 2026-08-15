#!/bin/sh
# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

set -e

# Base directory
HOOKS_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$HOOKS_DIR/.." && pwd)"
cd "$REPO_ROOT"

echo "Configuring Git hooks for Forma backend-engine repository..."

# Configure core.hooksPath to point to .githooks
git config core.hooksPath .githooks

# Set executable permissions on scripts and hooks
chmod +x .githooks/pre-commit 2>/dev/null || true
chmod +x .githooks/post-commit 2>/dev/null || true
chmod +x scripts/*.sh 2>/dev/null || true
chmod +x server-hooks/* 2>/dev/null || true

echo "✅ Git hooks installed successfully!"
echo "   Active hooks directory: $(git config core.hooksPath)"
exit 0
