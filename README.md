# kniff

Small tools for Dolphin's context menu (KDE Plasma 6). Instead of shell scripts that call ImageMagick
and friends, every menu entry runs a small native program: a Rust core with a Qt6 shell.

Every tool is a separate package, so you install only what you need:

| Package | What it does | Status |
|---|---|---|
| `kniff-image` | optimise for e-mail, sharing, websites and online galleries (with or without location), shrink losslessly, resize, convert (JPEG, PNG, WebP, AVIF), rotate, show and remove metadata | first version |
| `kniff-pdf` | merge (sorted or in your order), split, extract and rotate pages, compress (incl. scans to a few colours), export pages/images/text | first version |
| `kniff-video` | compress (by quality or to a file size), convert to MP4, remove/extract audio — uses ffmpeg | first version |

![Settings of kniff-image: presets grouped by task, each with its own icon](docs/screenshots/image-settings.png)

## Installation

Many service menus are hard to install because of their dependencies. kniff comes as ready-made
packages that pull in everything they need. Download them from the
[releases](https://github.com/colorcube/kniff/releases) page:

```sh
sudo apt install ./kniff-image_*_amd64.deb                          # Debian 12+, Ubuntu 24.04+
sudo dnf install ./kniff-image-*.x86_64.rpm                         # Fedora 44+
sudo zypper install --allow-unsigned-rpm ./kniff-image-*.x86_64.rpm # openSUSE Tumbleweed, Leap 16
```

The same goes for `kniff-pdf` and `kniff-video`; aarch64 packages are there too. The entries
show up in Dolphin's context menu right away (or after restarting Dolphin).

kniff-video uses the distribution's ffmpeg. Fedora's `ffmpeg-free` and openSUSE's ffmpeg work; the
full ffmpeg from RPM Fusion or Packman (with x264) gives smaller files at the same quality.

Packages for your distribution missing? Please [open an issue](https://github.com/colorcube/kniff/issues).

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
* Presets live in `~/.config/kniff/` (`image.toml`, `pdf.toml`, `video.toml`).

| A preset run with options (here "Optimise…") | Merging PDFs in your own order |
|---|---|
| ![Optimise dialog: size, automatic format, quality, metadata](docs/screenshots/image-optimise.png) | ![Merge dialog with a reorderable file list](docs/screenshots/pdf-merge.png) |

Command line (scripts, tests):

```sh
kniff-image-cli presets
kniff-image-cli run --preset resize-1280 *.jpg
kniff-image-cli run --resize 1600 --quality 80 --strip --suffix _small *.jpg
kniff-image-cli run --resize 1200x630! --format webp photo.png      # fill & crop
kniff-image-cli info photo.jpg                                       # camera, date, location, …
kniff-pdf-cli run --preset scan-bw scan.pdf                          # scans → black and white, 300 dpi
kniff-pdf-cli merge --keep-order c.pdf a.pdf b.pdf
kniff-pdf-cli run --pages "1-3, last" report.pdf
kniff-video-cli run --preset share clip.mp4
kniff-video-cli run --size 25 --max 720 clip.mov                     # aim for 25 MB
```

kniff-video needs `ffmpeg`/`ffprobe`. It prefers libx264; with Fedora's `ffmpeg-free` it falls
back to libopenh264 (bitrate-based). H.265 needs libx265, AV1 libsvtav1 or libaom.

## Building

Requirements: Rust ≥ 1.95, CMake ≥ 3.22, Qt 6 (Core, Gui, Widgets, DBus), a C++20 compiler; ffmpeg for
kniff-video's tests and runtime.

```sh
cmake -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
scripts/smoke-test.sh build
scripts/install-local.sh          # into ~/.local (needs ~/.local/bin in PATH)
```

Single tools: `-DKNIFF_BUILD_IMAGE=OFF`, `-DKNIFF_BUILD_VIDEO=OFF`, `-DKNIFF_BUILD_PDF=OFF`.

### Packages

```sh
scripts/build-packages-container.sh   # one .deb and .rpm per tool into dist/, built in Debian 12
scripts/test-packages.sh              # install them on Debian, Ubuntu, Fedora, openSUSE and run the smoke test
```

The packages are built on the oldest supported system (Debian 12: glibc 2.36, Qt 6.4), so one
.deb fits Debian 12+ and Ubuntu 24.04+, and one .rpm fits Fedora and openSUSE (it names its
libraries by soname). They are made with [nfpm](https://nfpm.goreleaser.com/), which
`scripts/build-packages.sh` downloads if needed. The release workflow does the same for x86_64
and aarch64 and publishes a GitHub release for a `v*` tag.

### craft-libs and pdfcraft

Image decoding and encoding use [craft-libs](https://github.com/storytold/craft-libs), PDF work uses
the crates of [pdfcraft](https://github.com/storytold/pdfcraft) (pinned to a `main` commit that uses
the same craft-libs rev as kniff, so each craft crate exists once). pdfcraft patches a few
crates.io crates (hayro, lopdf, vello); patches only apply in the root workspace, so kniff's
`Cargo.toml` repeats them under `[patch.crates-io]`. Keep them in step when moving the pin. It has no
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
crates/video-ops   video pipeline (drives ffmpeg/ffprobe)
crates/pdf-ops     PDF operations (facade over pdfcraft) + scan compression to indexed colours
crates/ffi-core    shared C ABI: strings, i18n, preset/menu plumbing, jobs
crates/ffi-<tool>  one static library per tool (JSON + callbacks), linked into its Qt shell
apps/*-cli         headless command line tools
qt-shell/common    start-up, settings dialog, preset form base, progress, notifications (shared)
qt-shell/<tool>    the tool's preset form and extras (image: metadata viewer, pdf: merge order dialog)
po/<domain>/       translations; scripts/update-pot.sh refreshes the templates
```

## Translations

`po/common/*.po` holds strings shared by all tools, `po/image`, `po/video` and `po/pdf` the tools'
own strings. The
catalogs are compiled into the binaries and also used for the context menu entries
(`Name[xx]=`). After changing strings run `scripts/update-pot.sh`.

## License

GPL-3.0-or-later
