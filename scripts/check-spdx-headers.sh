#!/bin/sh
# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

set -e

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

echo "Auditing SPDX headers in backend-engine source files..."

# Collect target directories
DIRS_TO_SCAN=""
for d in src assets tests config scripts .githooks server-hooks; do
    if [ -d "$d" ]; then
        DIRS_TO_SCAN="$DIRS_TO_SCAN $d"
    fi
done

# Find all relevant code and config files
FILES=$(find $DIRS_TO_SCAN -type f \( -name "*.rs" -o -name "*.sql" -o -name "*.sh" -o -name "pre-commit" -o -name "post-commit" -o -name "pre-receive" -o -name "*.toml" -o -name "Dockerfile" \) 2>/dev/null || true)

# Add root files
for root_file in Cargo.toml Dockerfile; do
    if [ -f "$root_file" ]; then
        FILES="$FILES $root_file"
    fi
done

# Fast single-pass check using grep -L
MISSING=$(grep -L "SPDX-License-Identifier: AGPL-3.0-only" $FILES 2>/dev/null || true)

if [ -n "$MISSING" ]; then
    echo "ERROR: The following files are missing valid SPDX-License-Identifier headers:"
    for f in $MISSING; do
        echo "  - $f"
    done
    echo ""
    echo "Run 'sh scripts/apply-spdx-headers.sh' to automatically insert missing headers."
    exit 1
fi

echo "SPDX audit passed: All checked source files carry valid SPDX headers."
exit 0
