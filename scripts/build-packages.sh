#!/usr/bin/env bash
# Builds one .deb and/or .rpm per tool (kniff-image, ...) into dist/.
set -euo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-${PROJECT_DIR}/build-pkg}"
DIST_DIR="${DIST_DIR:-${PROJECT_DIR}/dist}"

cmake -S "${PROJECT_DIR}" -B "${BUILD_DIR}" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr \
    -DKNIFF_CARGO_OFFLINE="${KNIFF_CARGO_OFFLINE:-OFF}"
cmake --build "${BUILD_DIR}" -j "$(nproc)"
mkdir -p "${DIST_DIR}"

generators=()
command -v dpkg-deb >/dev/null && generators+=(DEB) || echo "[skip] dpkg-deb not found: no .deb"
command -v rpmbuild >/dev/null && generators+=(RPM) || echo "[skip] rpmbuild not found: no .rpm"
for g in "${generators[@]}"; do
    cpack --config "${BUILD_DIR}/CPackConfig.cmake" -G "$g" -B "${DIST_DIR}"
done
rm -rf "${DIST_DIR}/_CPack_Packages"
(cd "${DIST_DIR}" && shopt -s nullglob && f=(*.deb *.rpm) && ((${#f[@]})) && sha256sum "${f[@]}" >SHA256SUMS || true)
ls -lh "${DIST_DIR}"
