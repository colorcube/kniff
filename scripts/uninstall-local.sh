#!/usr/bin/env bash
# Removes a local installation made by install-local.sh (uses CMake's install manifest).
set -euo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-${PROJECT_DIR}/build-local}"
manifest="${BUILD_DIR}/install_manifest.txt"
[ -f "$manifest" ] || { echo "no install manifest at $manifest"; exit 1; }
while IFS= read -r f; do
    [ -n "$f" ] && rm -fv -- "$f"
done <"$manifest"
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true
