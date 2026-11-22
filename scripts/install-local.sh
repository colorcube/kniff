#!/usr/bin/env bash
# Builds and installs kniff into ${PREFIX:-~/.local} (binaries, service menus, icon, desktop file).
# Note: Dolphin finds service menus in ~/.local/share/kio/servicemenus; ~/.local/bin must be in
# PATH of the Plasma session for the menu entries to work.
set -euo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-${HOME}/.local}"
BUILD_DIR="${BUILD_DIR:-${PROJECT_DIR}/build-local}"

cmake -S "${PROJECT_DIR}" -B "${BUILD_DIR}" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="${PREFIX}"
cmake --build "${BUILD_DIR}" -j "$(nproc)"
cmake --install "${BUILD_DIR}"

command -v update-desktop-database >/dev/null && update-desktop-database "${PREFIX}/share/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo "kniff installed into ${PREFIX}"
if [[ ":${PATH}:" != *":${PREFIX}/bin:"* ]]; then
    echo "NOTE: ${PREFIX}/bin is not in PATH — the context menu entries need it."
fi
