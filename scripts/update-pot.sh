#!/usr/bin/env bash
# Regenerates the translation templates and merges them into the existing .po files.
#
#   po/common/kniff-common.pot   strings of qt-shell/common (shared by all tools)
#   po/image/kniff-image.pot     strings of kniff-image (Rust presets/menus + qt-shell/image)
#
# Usage: scripts/update-pot.sh      (needs gettext: xgettext, msgmerge, msgcat)
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

xgettext_qt() { # out, files...
    local out=$1; shift
    xgettext --from-code=UTF-8 --language=C++ --keyword=T --keyword=trf --keyword=tr \
        --no-wrap --sort-by-file --package-name=kniff --msgid-bugs-address=https://github.com/colorcube/kniff/issues \
        -o "$out" "$@"
}

rust_msgids_pot() { # cli package, out
    {
        printf 'msgid ""\nmsgstr ""\n"Content-Type: text/plain; charset=UTF-8\\n"\n\n'
        cargo run -q -p "$1" -- msgids | while IFS= read -r id; do
            esc=${id//\\/\\\\}
            esc=${esc//\"/\\\"}
            printf '#: %s\nmsgid "%s"\nmsgstr ""\n\n' "$1" "$esc"
        done
    } >"$2"
}

update_domain() { # domain, pot
    local domain=$1 pot=$2
    mkdir -p "po/$domain"
    cp "$pot" "po/$domain/kniff-$domain.pot"
    for po in po/"$domain"/*.po; do
        [ -e "$po" ] || continue
        msgmerge --quiet --update --backup=none --no-wrap "$po" "$pot"
    done
    echo "po/$domain/kniff-$domain.pot: $(grep -c '^msgid "[^"]' "$pot") strings"
}

# common
xgettext_qt "$tmp/common.pot" qt-shell/common/*.cpp qt-shell/common/*.h
update_domain common "$tmp/common.pot"

# image
xgettext_qt "$tmp/image-qt.pot" qt-shell/image/*.cpp
rust_msgids_pot kniff-image-cli "$tmp/image-rs.pot"
msgcat --use-first --no-wrap -o "$tmp/image.pot" "$tmp/image-rs.pot" "$tmp/image-qt.pot"
update_domain image "$tmp/image.pot"
