#!/bin/sh
# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

set -e

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

COPYRIGHT_HOLDER="2026 Lukáš Havel <havel.lukas@live.com>"
LICENSE_ID="AGPL-3.0-only"

echo "Applying SPDX license headers to backend-engine source files..."

apply_header() {
    file="$1"
    style="$2"

    [ ! -f "$file" ] && return 0

    # Check if SPDX headers already exist in the first 10 lines
    if head -n 10 "$file" | grep -q "SPDX-License-Identifier"; then
        return 0
    fi

    echo "  Adding SPDX header: $file"

    tmp_file="${file}.spdx.tmp"

    case "$style" in
        double_slash)
            c1="// SPDX-FileCopyrightText: ${COPYRIGHT_HOLDER}"
            c2="// SPDX-License-Identifier: ${LICENSE_ID}"
            ;;
        hash)
            c1="# SPDX-FileCopyrightText: ${COPYRIGHT_HOLDER}"
            c2="# SPDX-License-Identifier: ${LICENSE_ID}"
            ;;
        dash_dash)
            c1="-- SPDX-FileCopyrightText: ${COPYRIGHT_HOLDER}"
            c2="-- SPDX-License-Identifier: ${LICENSE_ID}"
            ;;
        *)
            c1="// SPDX-FileCopyrightText: ${COPYRIGHT_HOLDER}"
            c2="// SPDX-License-Identifier: ${LICENSE_ID}"
            ;;
    esac

    # Check for shebang
    first_line="$(head -n 1 "$file" 2>/dev/null || true)"
    case "$first_line" in
        \#!*)
            echo "$first_line" > "$tmp_file"
            echo "$c1" >> "$tmp_file"
            echo "$c2" >> "$tmp_file"
            echo "" >> "$tmp_file"
            tail -n +2 "$file" >> "$tmp_file"
            ;;
        *)
            echo "$c1" > "$tmp_file"
            echo "$c2" >> "$tmp_file"
            echo "" >> "$tmp_file"
            cat "$file" >> "$tmp_file"
            ;;
    esac

    mv "$tmp_file" "$file"
}

# 1. Rust files (.rs)
for d in src assets tests; do
    if [ -d "$d" ]; then
        find "$d" -type f -name "*.rs" 2>/dev/null | while IFS= read -r f; do
            apply_header "$f" double_slash
        done
    fi
done

# 2. SQL migrations (.sql)
if [ -d "src/db/migrations" ]; then
    find src/db/migrations -type f -name "*.sql" 2>/dev/null | while IFS= read -r f; do
        apply_header "$f" dash_dash
    done
fi

# 3. Shell scripts and hooks
for d in scripts .githooks server-hooks; do
    if [ -d "$d" ]; then
        find "$d" -type f \( -name "*.sh" -o -name "pre-commit" -o -name "post-commit" -o -name "pre-receive" \) 2>/dev/null | while IFS= read -r f; do
            apply_header "$f" hash
        done
    fi
done

# 4. Configuration and build files
[ -f "Cargo.toml" ] && apply_header "Cargo.toml" hash
[ -f "Dockerfile" ] && apply_header "Dockerfile" hash
[ -f "config/engine.toml" ] && apply_header "config/engine.toml" hash
[ -f "config/inference.toml" ] && apply_header "config/inference.toml" hash
[ -f "assets/microvm/alpine-init/Cargo.toml" ] && apply_header "assets/microvm/alpine-init/Cargo.toml" hash

echo "SPDX header application completed successfully."
