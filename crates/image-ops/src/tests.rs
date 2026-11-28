use std::path::{Path, PathBuf};

use super::*;

fn gradient(w: u32, h: u32, layout: ChannelLayout) -> Image {
    let ch = layout.channels();
    let mut data = Vec::with_capacity((w * h) as usize * ch);
    for y in 0..h {
        for x in 0..w {
            for c in 0..ch {
                data.push(((x * 7 + y * 3 + c as u32 * 50) % 256) as u8);
            }
        }
    }
    Image::from_u8(w, h, layout, data).unwrap()
}

fn write(dir: &Path, name: &str, img: &Image, format: Format) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, codecs::encode(img, format, &EncodeOptions::default()).unwrap()).unwrap();
    p
}

fn written(r: Result<Done, ImageError>) -> PathBuf {
    match r.unwrap() {
        Done::Written(p) => p,
        Done::Skipped(s) => panic!("skipped: {s}"),
        Done::WrittenMany(v) => v[0].clone(),
    }
}

#[test]
fn compress_never_grows_a_file() {
    let dir = tempfile::tempdir().unwrap();
    // A flat image compresses extremely well as PNG; "best" compression cannot beat it by much,
    // but a high-quality JPEG source re-encoded at 100 grows.
    let input = write(dir.path(), "e.jpg", &gradient(64, 64, ChannelLayout::Rgb), Format::Jpeg);
    let r = process(&input, &ImageParams { quality: Some(100), ..ImageParams::default() }, &OutputRule::suffix("_q")).unwrap();
    assert_eq!(r, Done::Skipped(SKIPPED_NOT_SMALLER.to_owned()));
    assert!(!dir.path().join("e_q.jpg").exists());
}

fn dims(p: &Path) -> (u32, u32) {
    codecs::decode(&fs::read(p).unwrap()).unwrap().dimensions()
}

#[test]
fn resize_long_edge_writes_suffixed_copy() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "a.jpg", &gradient(400, 200, ChannelLayout::Rgb), Format::Jpeg);
    let params = ImageParams { resize: Some(ResizeMode::LongEdge { px: 100 }), ..ImageParams::default() };
    let out = written(process(&input, &params, &OutputRule::suffix("_100")));
    assert_eq!(out.file_name().unwrap(), "a_100.jpg");
    assert_eq!(dims(&out), (100, 50));
    assert_eq!(dims(&input), (400, 200), "original untouched");
}

#[test]
fn convert_png_with_alpha_to_jpeg_and_webp() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "b.png", &gradient(64, 32, ChannelLayout::Rgba), Format::Png);
    let jpg = written(process(&input, &ImageParams { format: OutFormat::Jpeg, ..ImageParams::default() }, &OutputRule::default()));
    assert_eq!(jpg.extension().unwrap(), "jpg");
    assert_eq!(codecs::detect(&fs::read(&jpg).unwrap()), Some(Format::Jpeg));
    let webp = written(process(
        &input,
        &ImageParams { format: OutFormat::Webp, quality: Some(80), ..ImageParams::default() },
        &OutputRule::default(),
    ));
    assert_eq!(codecs::detect(&fs::read(&webp).unwrap()), Some(Format::WebP));
    assert_eq!(dims(&webp), (64, 32));
}

#[test]
fn rotate_swaps_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "c.png", &gradient(30, 10, ChannelLayout::Rgb), Format::Png);
    let out = written(process(
        &input,
        &ImageParams { transform: Some(Transform::Rotate90), ..ImageParams::default() },
        &OutputRule::suffix("_r"),
    ));
    assert_eq!(dims(&out), (10, 30));
}

#[test]
fn strip_png_is_lossless() {
    let dir = tempfile::tempdir().unwrap();
    let mut img = gradient(16, 16, ChannelLayout::Rgb);
    img.meta.text.push(("Author".into(), "someone".into()));
    let input = write(dir.path(), "d.png", &img, Format::Png);
    assert!(fs::read(&input).unwrap().windows(6).any(|w| w == b"Author"));
    let out = written(process(&input, &ImageParams { strip_metadata: true, ..ImageParams::default() }, &OutputRule::suffix("_clean")));
    let bytes = fs::read(&out).unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"Author"));
    assert_eq!(codecs::decode(&bytes).unwrap().data(), codecs::decode(&fs::read(&input).unwrap()).unwrap().data());
}

#[test]
fn default_presets_roundtrip_toml_and_render_menu() {
    let presets = default_presets();
    let text = presets.to_toml().unwrap();
    let back = ImagePresetFile::from_toml(&text).unwrap();
    assert_eq!(back, presets);
    let files = service_menu(&presets, "kniff-image").render();
    assert_eq!(files.len(), 1 + GROUPS.len());
    let (name, main) = &files[0];
    assert_eq!(name, "kniff-image.desktop");
    assert!(main.contains("X-KDE-Submenu=Image tools\n"));
    assert!(main.contains("[Desktop Action 02-p-resize-1280]\nName=Resize to 1280 px\n"));
    assert!(main.contains("Icon=transform-scale\nExec=kniff-image --preset resize-1280 %F"));
    assert!(main.contains("Exec=kniff-image --custom resize %F"));
    assert!(main.contains("Exec=kniff-image --settings %F"));
    assert!(main.contains("Icon=exifinfo\nExec=kniff-image --show-metadata %F"));
    // Every action has an icon.
    assert_eq!(main.matches("[Desktop Action").count(), main.matches("\nIcon=").count() - 1);
}

fn exif_with_gps(orientation: Option<craft_metadata::Orientation>) -> Vec<u8> {
    craft_metadata::write_exif(&craft_metadata::Metadata {
        make: Some("Kniffcam".into()),
        orientation,
        gps: Some(craft_metadata::Gps { latitude: 52.52, longitude: 13.405, altitude: None }),
        ..Default::default()
    })
}

fn exif_of(p: &Path) -> craft_metadata::Metadata {
    craft_metadata::extract(&fs::read(p).unwrap())
}

/// Many colours, like a photo.
fn photo(w: u32, h: u32) -> Image {
    let data = (0..w * h).flat_map(|i| [(i % w) as u8, (i / w) as u8, ((i % w + i / w) / 2) as u8]).collect();
    Image::from_u8(w, h, ChannelLayout::Rgb, data).unwrap()
}

/// A JPEG whose Exif block is `exif` as given (the encoder would write orientation 1).
fn jpeg_with_exif(dir: &Path, name: &str, img: &Image, exif: &[u8]) -> PathBuf {
    let plain = codecs::encode(img, Format::Jpeg, &EncodeOptions::default()).unwrap();
    let mut f = plain[..2].to_vec();
    f.extend_from_slice(&[0xFF, 0xE1]);
    f.extend_from_slice(&u16::try_from(exif.len() + 8).unwrap().to_be_bytes());
    f.extend_from_slice(b"Exif\0\0");
    f.extend_from_slice(exif);
    f.extend_from_slice(&plain[2..]);
    let p = dir.join(name);
    fs::write(&p, f).unwrap();
    p
}

/// A flat drawing: few colours.
fn drawing(w: u32, h: u32) -> Image {
    let data = (0..w * h).flat_map(|i| if (i % w) < w / 2 { [20, 40, 200] } else { [255, 255, 255] }).collect();
    Image::from_u8(w, h, ChannelLayout::Rgb, data).unwrap()
}

#[test]
fn automatic_format_picks_jpeg_for_photos_and_png_for_graphics() {
    let dir = tempfile::tempdir().unwrap();
    let auto = ImageParams { format: OutFormat::Auto, quality: Some(80), ..ImageParams::default() };
    let photo = write(dir.path(), "photo.png", &photo(300, 200), Format::Png);
    assert_eq!(written(process(&photo, &auto, &OutputRule::default())).extension().unwrap(), "jpg");
    let graphic = write(dir.path(), "chart.png", &drawing(300, 200), Format::Png);
    assert_eq!(written(process(&graphic, &auto, &OutputRule::suffix("_a"))).extension().unwrap(), "png");
    let alpha = write(dir.path(), "logo.png", &gradient(300, 200, ChannelLayout::Rgba), Format::Png);
    assert_eq!(written(process(&alpha, &auto, &OutputRule::suffix("_a"))).extension().unwrap(), "png");
}

#[test]
fn gallery_without_location_keeps_the_camera() {
    let dir = tempfile::tempdir().unwrap();
    let mut img = gradient(400, 300, ChannelLayout::Rgb);
    img.meta.exif = Some(exif_with_gps(None));
    let input = write(dir.path(), "g.jpg", &img, Format::Jpeg);
    assert!(exif_of(&input).gps.is_some());

    let presets = default_presets();
    let params = |id: &str| presets.presets.iter().find(|p| p.id == id).unwrap().params.clone();
    let private = written(process(&input, &params("optimize-gallery-private"), &OutputRule::suffix("_p")));
    let m = exif_of(&private);
    assert_eq!(m.gps, None);
    assert_eq!(m.make.as_deref(), Some("Kniffcam"));
    let public = written(process(&input, &params("optimize-gallery"), &OutputRule::suffix("_g")));
    assert!(exif_of(&public).gps.is_some());
    let email = written(process(&input, &params("optimize-email"), &OutputRule::suffix("_e")));
    assert_eq!(exif_of(&email).make, None);
}

#[test]
fn lossless_jpeg_keeps_pixels_and_orientation() {
    let dir = tempfile::tempdir().unwrap();
    let img = gradient(64, 32, ChannelLayout::Rgb);
    let input = jpeg_with_exif(dir.path(), "o.jpg", &img, &exif_with_gps(Some(craft_metadata::Orientation::Rotate90)));
    let before = codecs::decode(&fs::read(&input).unwrap()).unwrap();
    assert_eq!(before.dimensions(), (32, 64), "decoder turns it upright");

    for (params, suffix) in [
        (ImageParams { lossless: true, strip_metadata: true, ..ImageParams::default() }, "_all"),
        (ImageParams { lossless: true, remove_gps: true, ..ImageParams::default() }, "_gps"),
    ] {
        let out = written(process(&input, &params, &OutputRule::suffix(suffix)));
        let after = codecs::decode(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(after.data(), before.data(), "{suffix}: same pixels, same orientation");
        let m = exif_of(&out);
        assert_eq!(m.gps, None, "{suffix}");
        assert_eq!(m.make.is_some(), suffix == "_gps");
    }

    let webp = write(dir.path(), "w.webp", &gradient(16, 16, ChannelLayout::Rgb), Format::WebP);
    let r = process(&webp, &ImageParams { lossless: true, strip_metadata: true, ..ImageParams::default() }, &OutputRule::suffix("_l"));
    assert_eq!(r.unwrap(), Done::Skipped(SKIPPED_LOSSLESS_FORMAT.to_owned()));
}
