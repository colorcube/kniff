#!/usr/bin/env bash
# Installs what building kniff needs on Debian/Ubuntu (as root): compiler, CMake, Qt 6 and,
# if cargo is missing, Rust via rustup. Used by packaging/Containerfile and the release workflow.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
    ca-certificates curl git file cmake ninja-build g++ pkg-config \
    qt6-base-dev libgl-dev gettext
if ! command -v cargo >/dev/null; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
