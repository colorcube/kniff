//! Image operations for `kniff-image`.
//!
//! A preset is one pipeline: decode (turned upright by its Exif orientation) → rotate/mirror →
//! resize → encode. Stripping metadata alone is done losslessly for JPEG and PNG.
//!
//! This crate is the only place that talks to craft-image-codecs, so API changes there stay here.

mod gps;
mod info;
mod params;
mod presets;
mod resize;
mod strip;

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use codecs::{ChannelLayout, EncodeOptions, Format, Image, JpegFormat, Metadata, PngCompression, SampleType};
use craft_image_codecs as codecs;
use kniff_core::job::Done;
use kniff_core::output::{OutputRule, target_path, write_atomic};
use strip::Strip;

pub use info::{Gps, ImageInfo, Section, image_info};
pub use params::{ImageParams, OutFormat, ResizeMode, Transform};
pub use presets::{APP_ICON, GROUPS, Group, MENU_TITLE, default_presets, mime_types, msgids, service_menu};

pub type ImagePreset = kniff_core::preset::Preset<ImageParams>;
pub type ImagePresetFile = kniff_core::preset::PresetFile<ImageParams>;

/// Tool id: config file `~/.config/kniff/image.toml`, translation domain `image`.
pub const TOOL: &str = "image";

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Codec(#[from] codecs::CodecError),
    #[error("unrecognised image format")]
    UnknownFormat,
    #[error("resize failed: {0}")]
    Resize(String),
}

/// Why a file was left alone; shown to the user.
pub const SKIPPED_NOT_SMALLER: &str = "Already well compressed — the result would not be smaller";
pub const SKIPPED_LOSSLESS_FORMAT: &str = "Lossless optimisation is only possible for JPEG and PNG";

/// Processes one file.
pub fn process(input: &Path, params: &ImageParams, rule: &OutputRule) -> Result<Done, ImageError> {
    let bytes = fs::read(input)?;
    let src_format = codecs::detect(&bytes).ok_or(ImageError::UnknownFormat)?;

    if params.lossless {
        return lossless(input, params, rule, src_format, &bytes);
    }
    // Lossless metadata removal: nothing else to do and the container supports it.
    if params.only_strips_metadata()
        && let Some(stripped) = strip::lossless(src_format, &bytes, Strip::All)
    {
        return write(input, rule, src_format, &stripped);
    }

    let mut img = codecs::decode(&bytes)?;
    let source_dims = img.dimensions();
    let transparent = img.layout().has_alpha() && uses_alpha(&img);
    let graphic = params.format == OutFormat::Auto && !transparent && is_lossless(src_format) && few_colours(&img, 256);
    let out_format = params.format.resolve(src_format, transparent, graphic);

    if let Some(t) = params.transform {
        img = transform(img, t)?;
    }
    if let Some(mode) = params.resize {
        img = resize::resize(img, mode, params.allow_upscale)?;
    }
    apply_metadata(&mut img, params);
    if out_format == Format::Jpeg && img.layout().has_alpha() {
        img = flatten_on_white(&img)?;
    }

    let opts = encode_options(params, src_format, &bytes);
    let encoded = codecs::encode(&img, out_format, &opts)?;
    // Same pixels, same format: a re-encode must never produce a larger file. When metadata
    // had to go, the lossless removal takes its place, or the larger file is written anyway.
    let same_pixels = params.transform.is_none() && img.dimensions() == source_dims && out_format == src_format;
    if same_pixels && encoded.len() >= bytes.len() {
        match metadata_change(params) {
            None => return Ok(Done::Skipped(SKIPPED_NOT_SMALLER.to_owned())),
            Some(what) => {
                if let Some(stripped) = strip::lossless(src_format, &bytes, what) {
                    return write(input, rule, src_format, &stripped);
                }
            }
        }
    }
    write(input, rule, out_format, &encoded)
}

fn write(input: &Path, rule: &OutputRule, format: Format, bytes: &[u8]) -> Result<Done, ImageError> {
    let out = target_path(input, &extension_for(format, input), rule);
    write_atomic(&out, bytes)?;
    Ok(Done::Written(out))
}

fn metadata_change(params: &ImageParams) -> Option<Strip> {
    if params.strip_metadata {
        Some(Strip::All)
    } else if params.remove_gps {
        Some(Strip::Location)
    } else {
        None
    }
}

fn apply_metadata(img: &mut Image, params: &ImageParams) {
    if params.strip_metadata {
        img.meta = Metadata::default();
        if !params.keep_icc {
            img.icc = None;
        }
    } else if params.remove_gps {
        gps::remove_location(&mut img.meta);
    }
}

/// Without touching the pixels: JPEG keeps its compressed data and loses metadata segments, PNG
/// is recompressed as tightly as possible.
fn lossless(input: &Path, params: &ImageParams, rule: &OutputRule, src: Format, bytes: &[u8]) -> Result<Done, ImageError> {
    let what = metadata_change(params);
    let out = match src {
        Format::Jpeg => what.and_then(|w| strip::lossless(src, bytes, w)),
        Format::Png => {
            let mut img = codecs::decode(bytes)?;
            apply_metadata(&mut img, params);
            let opts = EncodeOptions {
                png_compression: PngCompression::Best,
                embed_metadata: !params.strip_metadata,
                embed_icc: !params.strip_metadata || params.keep_icc,
                ..EncodeOptions::default()
            };
            let encoded = codecs::encode(&img, Format::Png, &opts)?;
            // Dropping chunks may beat recompressing (an indexed PNG stays indexed that way).
            let stripped = what.and_then(|w| strip::lossless(src, bytes, w)).filter(|s| s.len() < encoded.len());
            Some(stripped.unwrap_or(encoded))
        }
        _ => return Ok(Done::Skipped(SKIPPED_LOSSLESS_FORMAT.to_owned())),
    };
    match out {
        // Removing metadata counts even when the file does not get smaller.
        Some(out) if out != bytes && (what.is_some() || out.len() < bytes.len()) => write(input, rule, src, &out),
        _ => Ok(Done::Skipped(SKIPPED_NOT_SMALLER.to_owned())),
    }
}

/// Whether any pixel is not fully opaque.
fn uses_alpha(img: &Image) -> bool {
    let rgba = img.convert(ChannelLayout::Rgba, SampleType::U8);
    rgba.data().as_chunks::<4>().0.iter().any(|px| px[3] != 255)
}

/// At most `max` distinct colours: a screenshot, diagram or logo rather than a photo.
fn few_colours(img: &Image, max: usize) -> bool {
    let rgb = img.convert(ChannelLayout::Rgb, SampleType::U8);
    let mut seen = HashSet::new();
    for px in rgb.data().as_chunks::<3>().0 {
        if seen.insert(*px) && seen.len() > max {
            return false;
        }
    }
    true
}

/// Formats that store pixels exactly, so few colours really mean a graphic.
fn is_lossless(f: Format) -> bool {
    matches!(f, Format::Png | Format::Gif | Format::Bmp | Format::Qoi | Format::Pnm | Format::Tga | Format::Tiff)
}

fn encode_options(params: &ImageParams, src: Format, src_bytes: &[u8]) -> EncodeOptions {
    // Without an explicit quality, a JPEG keeps roughly the quality it had.
    let source_quality = if src == Format::Jpeg { codecs::jpeg_quality(src_bytes) } else { None };
    let quality = params.quality.or(source_quality).unwrap_or(90).clamp(1, 100);
    let mut o = EncodeOptions {
        jpeg_quality: quality,
        webp_quality: quality,
        // A quality setting means lossy WebP; a plain conversion of a lossless source stays lossless.
        webp_lossless: params.quality.is_none() && src != Format::Jpeg && !(src == Format::WebP && source_quality.is_some()),
        embed_metadata: !params.strip_metadata,
        embed_icc: !params.strip_metadata || params.keep_icc,
        ..EncodeOptions::default()
    };
    if params.progressive {
        o.jpeg_format = JpegFormat::Progressive;
        o.png_interlaced = false;
    }
    if params.quality.is_some() || params.progressive {
        o.png_compression = PngCompression::Best;
    }
    o
}

/// File extension for `format`; keeps the input's spelling when the format did not change
/// (`.jpeg` stays `.jpeg`).
fn extension_for(format: Format, input: &Path) -> String {
    let input_ext = input.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if codecs::from_extension(&input_ext) == Some(format) {
        return input.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or(input_ext);
    }
    match format {
        Format::Jpeg => "jpg",
        Format::Png => "png",
        Format::WebP => "webp",
        Format::Avif => "avif",
        Format::Tiff => "tif",
        Format::Bmp => "bmp",
        Format::Gif => "gif",
        _ => "img",
    }
    .to_owned()
}

fn transform(img: Image, t: Transform) -> Result<Image, ImageError> {
    // EXIF orientation numbers: 6 = turn 90° clockwise, 3 = 180°, 8 = 90° counter-clockwise,
    // 2 = mirror left/right, 4 = mirror top/bottom. The decoder already applied the file's own
    // orientation, so `Auto` has nothing left to do.
    let o = match t {
        Transform::Auto => return Ok(img),
        Transform::Rotate90 => 6,
        Transform::Rotate180 => 3,
        Transform::Rotate270 => 8,
        Transform::FlipHorizontal => 2,
        Transform::FlipVertical => 4,
    };
    Ok(img.oriented(o)?)
}

/// JPEG has no alpha: composite onto white.
fn flatten_on_white(img: &Image) -> Result<Image, ImageError> {
    let rgba = img.convert(ChannelLayout::Rgba, SampleType::U8);
    let data = rgba.data();
    let mut rgb = Vec::with_capacity(data.len() / 4 * 3);
    for px in data.as_chunks::<4>().0 {
        let a = u32::from(px[3]);
        for &c in &px[..3] {
            let v = (u32::from(c) * a + 255 * (255 - a) + 127) / 255;
            rgb.push(u8::try_from(v).unwrap_or(255));
        }
    }
    let out = Image::from_u8(img.width(), img.height(), ChannelLayout::Rgb, rgb)?;
    Ok(out.with_icc(img.icc.clone()).with_meta(img.meta.clone()))
}

#[cfg(test)]
mod tests;
