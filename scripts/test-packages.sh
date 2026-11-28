#!/usr/bin/env bash
# Installs the packages from dist/ into fresh containers of each supported distribution with
# its own package manager (so every dependency must resolve) and runs the smoke test against
# the installed files. Usage: scripts/test-packages.sh [distro...]
#   distros: debian:12 debian:13 ubuntu:24.04 ubuntu:26.04 fedora:44 fedora:45
#            opensuse/tumbleweed opensuse/leap:16.0 (default: all)
set -uo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${DIST_DIR:-${PROJECT_DIR}/dist}"
ENGINE="${ENGINE:-$(command -v podman || command -v docker)}"
DISTROS=("$@")
((${#DISTROS[@]})) || DISTROS=(debian:12 debian:13 ubuntu:24.04 ubuntu:26.04 fedora:44 fedora:45 opensuse/tumbleweed opensuse/leap:16.0)
case "$(uname -m)" in
    x86_64) DEB_ARCH=amd64 RPM_ARCH=x86_64 ;;
    aarch64) DEB_ARCH=arm64 RPM_ARCH=aarch64 ;;
esac

install_cmd() {
    case "$1" in
        debian:* | ubuntu:*)
            echo "export DEBIAN_FRONTEND=noninteractive; apt-get update -qq && apt-get install -y -qq python3 ./dist/*_${DEB_ARCH}.deb >/dev/null" ;;
        fedora:*)
            echo "dnf install -y -q python3 ./dist/*.${RPM_ARCH}.rpm" ;;
        opensuse/*)
            echo "zypper -n -q install --allow-unsigned-rpm python3 ./dist/*.${RPM_ARCH}.rpm" ;;
    esac
}

failed=()
for distro in "${DISTROS[@]}"; do
    echo "=== ${distro}"
    image="docker.io/${distro}"
    [[ "${distro}" == */* ]] || image="docker.io/library/${distro}"
    if "${ENGINE}" run --rm -v "${DIST_DIR}:/work/dist:ro,Z" -v "${PROJECT_DIR}/scripts:/work/scripts:ro,Z" -w /work "${image}" \
        bash -c "set -e; export QT_QPA_PLATFORM=offscreen; $(install_cmd "${distro}"); for t in image video pdf; do kniff-\$t --version; done; scripts/smoke-test.sh --installed"; then
        echo "ok: ${distro}"
    else
        failed+=("${distro}")
    fi
done
if ((${#failed[@]})); then
    echo "FAILED: ${failed[*]}"
    exit 1
fi
echo "all distributions passed"
