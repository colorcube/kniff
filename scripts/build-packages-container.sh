#!/usr/bin/env bash
# Builds the release packages in a Debian 12 container (podman or docker), like the release
# workflow does. Packages land in dist/. Arguments are passed on as environment, e.g.
#   scripts/build-packages-container.sh KNIFF_TOOLS=image
set -euo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ENGINE="${ENGINE:-$(command -v podman || command -v docker)}"
IMAGE=kniff-build:debian12

"${ENGINE}" build -t "${IMAGE}" -f "${PROJECT_DIR}/packaging/Containerfile" "${PROJECT_DIR}/scripts"
env_args=()
for kv in "$@"; do
    env_args+=(-e "${kv}")
done
# Cargo's download cache survives between runs in a named volume.
"${ENGINE}" run --rm \
    -v "${PROJECT_DIR}:/src:Z" -v kniff-cargo-registry:/root/.cargo/registry -v kniff-cargo-git:/root/.cargo/git \
    -w /src -e BUILD_DIR=/src/build-pkg-debian12 -e DIST_DIR=/src/dist "${env_args[@]}" \
    "${IMAGE}" scripts/build-packages.sh
