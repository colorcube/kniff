#!/usr/bin/env bash
# Builds one .deb and one .rpm per tool (kniff-image, kniff-video, kniff-pdf) into dist/.
#
# Build on the oldest supported system (Debian 12: glibc 2.36, Qt 6.4; see
# scripts/build-packages-container.sh): the packages then run on newer Debian and Ubuntu,
# Fedora and openSUSE as well. The .rpm names its libraries by soname, so one file fits
# every RPM distribution. Packages are made with nfpm, which is downloaded if missing.
#
#   KNIFF_TOOLS="image pdf"   only these tools
#   KNIFF_MAINTAINER          "Name <address>" for the package metadata (default: colorcube)
#   BUILD_DIR, DIST_DIR       where to build and where the packages go
set -euo pipefail
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_DIR="${BUILD_DIR:-${PROJECT_DIR}/build-pkg}"
DIST_DIR="${DIST_DIR:-${PROJECT_DIR}/dist}"
MAINTAINER="${KNIFF_MAINTAINER:-colorcube}"
read -r -a TOOLS <<<"${KNIFF_TOOLS:-image video pdf}"
NFPM_VERSION=2.48.0
declare -A NFPM_SHA256=(
    [x86_64]=6d7f9a28b2f397934403950fcbba83f598b08d02edbe79a0815b3b4897341750
    [arm64]=a9a75213763783b7669719e505474c748c5ad7dc66591a195619deb50f85c2f4
)

VERSION="$(sed -n 's/^project(kniff VERSION \([0-9.]*\).*/\1/p' "${PROJECT_DIR}/CMakeLists.txt")"
case "$(uname -m)" in
    x86_64) ARCH=amd64 NFPM_ARCH=x86_64 ;;
    aarch64) ARCH=arm64 NFPM_ARCH=arm64 ;;
    *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

nfpm_bin() {
    if command -v nfpm >/dev/null; then
        command -v nfpm
        return
    fi
    local dir="${BUILD_DIR}/nfpm-${NFPM_VERSION}"
    if [[ ! -x "${dir}/nfpm" ]]; then
        local tgz="nfpm_${NFPM_VERSION}_Linux_${NFPM_ARCH}.tar.gz"
        mkdir -p "${dir}"
        curl -fsSL -o "${dir}/${tgz}" "https://github.com/goreleaser/nfpm/releases/download/v${NFPM_VERSION}/${tgz}"
        echo "${NFPM_SHA256[$NFPM_ARCH]}  ${dir}/${tgz}" | sha256sum -c - >&2
        tar -xzf "${dir}/${tgz}" -C "${dir}" nfpm
    fi
    echo "${dir}/nfpm"
}
NFPM="$(nfpm_bin)"

# --- build -------------------------------------------------------------------------------
generator=()
command -v ninja >/dev/null && generator=(-G Ninja)
flags=()
for t in image video pdf; do
    on=OFF
    [[ " ${TOOLS[*]} " == *" ${t} "* ]] && on=ON
    flags+=("-DKNIFF_BUILD_${t^^}=${on}")
done
cmake -S "${PROJECT_DIR}" -B "${BUILD_DIR}" "${generator[@]}" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr \
    -DKNIFF_CARGO_OFFLINE="${KNIFF_CARGO_OFFLINE:-OFF}" "${flags[@]}"
cmake --build "${BUILD_DIR}" -j "$(nproc)"

# --- package -----------------------------------------------------------------------------
# Libraries every tool links (see `readelf -d`): Qt 6 (>= 6.4) and GL dispatch via Qt Gui.
DEB_DEPENDS=(
    "libc6 (>= 2.36)" "libgcc-s1" "libstdc++6 (>= 12)"
    "libqt6core6 (>= 6.4)" "libqt6gui6 (>= 6.4)" "libqt6widgets6 (>= 6.4)" "libqt6dbus6 (>= 6.4)"
    "libopengl0" "libglx0"
)
RPM_DEPENDS=(
    "libQt6Core.so.6()(64bit)" "libQt6Gui.so.6()(64bit)" "libQt6Widgets.so.6()(64bit)" "libQt6DBus.so.6()(64bit)"
    "libOpenGL.so.0()(64bit)" "libGLX.so.0()(64bit)"
)

describe() {
    case "$1" in
        image)
            SECTION=graphics GROUP="Applications/Multimedia"
            SUMMARY="Image tools for Dolphin's context menu"
            DETAILS="Optimise images for e-mail, sharing, websites and online galleries, resize, convert (JPEG, PNG, WebP, AVIF), rotate, show and remove metadata, with presets you can edit. No ImageMagick needed."
            EXTRA_DEB=() EXTRA_RPM=()
            ;;
        video)
            SECTION=video GROUP="Applications/Multimedia"
            SUMMARY="Video tools for Dolphin's context menu"
            DETAILS="Compress videos for sharing (by quality or to a file size), convert to MP4, remove or extract the audio track, with presets you can edit. Uses ffmpeg."
            EXTRA_DEB=("ffmpeg") EXTRA_RPM=("/usr/bin/ffmpeg" "/usr/bin/ffprobe")
            ;;
        pdf)
            SECTION=text GROUP="Applications/Publishing"
            SUMMARY="PDF tools for Dolphin's context menu"
            DETAILS="Merge (sorted or in your order), split, extract and rotate pages, compress (including scans reduced to a few colours), export pages, images and text, with presets you can edit."
            EXTRA_DEB=() EXTRA_RPM=()
            ;;
    esac
}

yaml_list() {
    local indent="$1"
    shift
    local item
    for item in "$@"; do
        printf '%s- "%s"\n' "${indent}" "${item}"
    done
}

mkdir -p "${DIST_DIR}"
for tool in "${TOOLS[@]}"; do
    name="kniff-${tool}"
    stage="${BUILD_DIR}/stage/${tool}"
    rm -rf "${stage}"
    DESTDIR="${stage}" cmake --install "${BUILD_DIR}" --component "${tool}" --strip >/dev/null
    describe "${tool}"
    config="${BUILD_DIR}/nfpm-${name}.yaml"
    {
        cat <<EOF
name: ${name}
arch: ${ARCH}
platform: linux
version: ${VERSION}
release: 1
section: ${SECTION}
priority: optional
maintainer: "${MAINTAINER}"
vendor: colorcube
homepage: https://github.com/colorcube/kniff
license: GPL-3.0-or-later
description: |-
  ${SUMMARY}
  ${DETAILS}
rpm:
  summary: ${SUMMARY}
  group: ${GROUP}
contents:
EOF
        # Files only: directory entries would claim /usr/bin & co. in the RPM database.
        (cd "${stage}" && find . -type f | sort) | while read -r f; do
            printf '  - src: "%s"\n    dst: "%s"\n' "${stage}/${f#./}" "/${f#./}"
        done
        cat <<EOF
  - src: "${PROJECT_DIR}/LICENSE"
    dst: "/usr/share/doc/${name}/copyright"
    packager: deb
  - src: "${PROJECT_DIR}/LICENSE"
    dst: "/usr/share/licenses/${name}/LICENSE"
    packager: rpm
    type: license
overrides:
  deb:
    depends:
EOF
        yaml_list "      " "${DEB_DEPENDS[@]}" "${EXTRA_DEB[@]}"
        echo "    recommends:"
        yaml_list "      " "dolphin"
        echo "  rpm:"
        echo "    depends:"
        yaml_list "      " "${RPM_DEPENDS[@]}" "${EXTRA_RPM[@]}"
        echo "    recommends:"
        yaml_list "      " "dolphin"
    } >"${config}"
    for packager in deb rpm; do
        "${NFPM}" package --config "${config}" --packager "${packager}" --target "${DIST_DIR}/"
    done
done

(cd "${DIST_DIR}" && shopt -s nullglob && f=(*.deb *.rpm) && ((${#f[@]})) && sha256sum "${f[@]}" >SHA256SUMS || true)
ls -lh "${DIST_DIR}"
