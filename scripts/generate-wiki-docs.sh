#!/bin/sh
# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

set -e

# Determine repository root
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$REPO_ROOT"

SOURCE_DIR="${REPO_ROOT}/wiki"
OUTPUT_DIR="${REPO_ROOT}/wiki-dist"

echo "==> Packaging Forma Backend Engine Wiki Documentation from '${SOURCE_DIR}' into '${OUTPUT_DIR}'..."

# Ensure clean output directory
rm -rf "$OUTPUT_DIR"
mkdir -p "$OUTPUT_DIR"

# Copy all static wiki markdown pages
if [ -d "$SOURCE_DIR" ]; then
    cp -r "$SOURCE_DIR"/* "$OUTPUT_DIR"/
else
    echo "ERROR: Source wiki directory '${SOURCE_DIR}' not found!"
    exit 1
fi

# Append automated THIRD_PARTY_LICENSES.md to licensing-and-compliance.md if present
if [ -f "${REPO_ROOT}/THIRD_PARTY_LICENSES.md" ]; then
    echo "" >> "${OUTPUT_DIR}/licensing-and-compliance.md"
    cat "${REPO_ROOT}/THIRD_PARTY_LICENSES.md" >> "${OUTPUT_DIR}/licensing-and-compliance.md"
fi

echo "==> Wiki documentation packaged successfully in '${OUTPUT_DIR}'."
ls -la "${OUTPUT_DIR}"
