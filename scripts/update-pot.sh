#!/usr/bin/env bash
# Regenerates the translation templates and merges them into the existing .po files.
#
#   po/common/kniff-common.pot   strings of qt-shell/common (shared by all tools)
#   po/image/kniff-image.pot     strings of kniff-image (Rust presets/menus + qt-shell/image)
#   po/video/kniff-video.pot     strings of kniff-video (Rust presets/menus + qt-shell/video)
#   po/pdf/kniff-pdf.pot         strings of kniff-pdf (Rust presets/menus + qt-shell/pdf)
#
# Usage: scripts/update-pot.sh      (needs gettext: xgettext, msgmerge, msgcat)
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

xgettext_qt() { # out, files...
    local out=$1; shift
    xgettext --from-code=UTF-8 --language=C++ --keyword=TR --keyword=N_ --keyword=trf --keyword=tr \
        --no-wrap --sort-by-file --package-name=kniff --msgid-bugs-address=https://github.com/colorcube/kniff/issues \
        -o "$out" "$@" 2> >(grep -v '^vc-mtime:' >&2)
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
        # Reuse translations from the other catalogs (strings that moved between domains).
        local lang compendia=()
        lang=$(basename "$po" .po)
        for other in po/*/"$lang".po; do
            [ "$other" != "$po" ] && compendia+=(--compendium "$other")
        done
        msgmerge --quiet --update --backup=none --no-wrap "${compendia[@]}" "$po" "$pot"
        # Strings that moved to another domain are not kept as obsolete "#~" entries.
        msgattrib --no-obsolete --no-wrap -o "$po" "$po"
    done
    echo "po/$domain/kniff-$domain.pot: $(grep -c '^msgid "[^"]' "$pot") strings"
}

# common
xgettext_qt "$tmp/common.pot" qt-shell/common/*.cpp qt-shell/common/*.h
update_domain common "$tmp/common.pot"

# tools: Rust msgids (presets, menus, messages) + the tool's Qt code
for tool in image video pdf; do
    xgettext_qt "$tmp/$tool-qt.pot" qt-shell/"$tool"/*.cpp
    rust_msgids_pot "kniff-$tool-cli" "$tmp/$tool-rs.pot"
    msgcat --use-first --no-wrap -o "$tmp/$tool.pot" "$tmp/$tool-rs.pot" "$tmp/$tool-qt.pot"
    # Strings that are already in "common" need no second translation per tool:
    # shared = tool ∩ common, then tool − shared (shared ⊂ tool, so --unique leaves the rest).
    msgcomm --more-than=1 --no-wrap -o "$tmp/$tool-shared.pot" "$tmp/$tool.pot" po/common/kniff-common.pot
    if [ -s "$tmp/$tool-shared.pot" ]; then
        msgcomm --unique --no-wrap -o "$tmp/$tool-only.pot" "$tmp/$tool.pot" "$tmp/$tool-shared.pot"
    else
        cp "$tmp/$tool.pot" "$tmp/$tool-only.pot"
    fi
    update_domain "$tool" "$tmp/$tool-only.pot"
done
