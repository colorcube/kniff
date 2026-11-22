# kniff

Small tools for Dolphin's context menu (KDE Plasma 6). Instead of shell scripts that call ImageMagick
and friends, every menu entry runs a small native program: a Rust core with a Qt6 shell.

Every tool is a separate package:

| Package | What it does | Status |
|---|---|---|
| `kniff-image` | resize, compress, convert (JPEG, PNG, WebP, AVIF), rotate, show and remove metadata | first version |
| `kniff-pdf` | merge, split, compress (incl. scans), extract | planned |
| `kniff-video` | compress for sharing (via ffmpeg) | planned |

## How it works

* All functions of a tool sit in one context submenu (e.g. **Image tools ▸**), grouped by separators,
  each entry with its own icon. Alternatives in the settings: one submenu per task, or all
  entries directly in the context menu.
* A click in the context menu runs a **preset** right away. A progress window appears only if the
  run takes a moment. At the end a notification offers "Show in folder".
* **Originals are never overwritten.** Results get a suffix (`photo_1280.jpg`), or go into a
  subfolder, or replace the original only if a preset says so.
* All entries are presets you can edit. Start the tool without arguments, or use
  **Settings…** at the bottom of a submenu. Saving writes your own service menu into
  `~/.local/share/kio/servicemenus/`, which replaces the packaged one. "Restore defaults" removes it.
* Presets live in `~/.config/kniff/image.toml`.

Command line (scripts, tests):

```sh
kniff-image-cli presets
kniff-image-cli run --preset resize-1280 *.jpg
kniff-image-cli run --resize 1600 --quality 80 --strip --suffix _small *.jpg
kniff-image-cli run --resize 1200x630! --format webp photo.png      # fill & crop
kniff-image-cli info photo.jpg                                       # camera, date, location, …
```

## Building

Requirements: Rust ≥ 1.95, CMake ≥ 3.22, Qt 6 (Core, Gui, Widgets, DBus), a C++20 compiler.

```sh
cmake -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
scripts/smoke-test.sh build
scripts/install-local.sh          # into ~/.local (needs ~/.local/bin in PATH)
scripts/build-packages.sh         # one .deb/.rpm per tool into dist/ (needs dpkg-deb / rpmbuild)
```

Single tools: `-DKNIFF_BUILD_IMAGE=OFF` etc.

### craft-libs

Image decoding and encoding use [craft-libs](https://github.com/storytold/craft-libs). It has no
releases yet, so `Cargo.toml` pins a commit (`rev = …`). To develop against a local checkout:

```sh
scripts/dev-patch.sh on [/path/to/craft-libs]   # writes the git-ignored .cargo/config.toml
scripts/dev-patch.sh off                        # back to the pinned commit
```

Don't commit `Cargo.lock` while the patch is on. To move to a newer craft-libs: update `rev`
in `Cargo.toml`, run `cargo test --workspace`, commit.

## Layout

```
crates/core        presets (TOML), output naming, parallel jobs, i18n (.po), service menu generator
crates/image-ops   image pipeline (the only crate that uses craft-libs)
crates/ffi         C ABI for the Qt shells (JSON + callbacks)
apps/*-cli         headless command line tools
qt-shell/common    progress window, notifications, job runner (shared, linked statically)
qt-shell/image     kniff-image: preset editor, "Custom…" dialog
po/<domain>/       translations; scripts/update-pot.sh refreshes the templates
```

## Translations

`po/common/*.po` holds strings shared by all tools, `po/image/*.po` holds kniff-image. The
catalogs are compiled into the binaries and also used for the context menu entries
(`Name[xx]=`). After changing strings run `scripts/update-pot.sh`.

## License

GPL-3.0-or-later
