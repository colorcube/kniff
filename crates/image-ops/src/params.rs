use craft_image_codecs::Format;
use serde::{Deserialize, Serialize};

/// What a preset does. Every field is optional, so one preset can combine steps
/// (e.g. "1600 px + quality 80 + no metadata").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageParams {
    pub resize: Option<ResizeMode>,
    /// Never enlarge smaller images (default).
    pub allow_upscale: bool,
    pub transform: Option<Transform>,
    pub format: OutFormat,
    /// 1–100 for JPEG, lossy WebP and AVIF. `None`: keep the source's JPEG quality, else 90.
    pub quality: Option<u8>,
    /// Progressive JPEG.
    pub progressive: bool,
    /// Remove Exif, XMP, IPTC, comments and text chunks.
    pub strip_metadata: bool,
    /// Keep the colour profile when stripping metadata (recommended: colours stay correct).
    pub keep_icc: bool,
    /// Remove the location (GPS) and keep the other metadata. Implied by `strip_metadata`.
    pub remove_gps: bool,
    /// Never re-encode lossily: JPEG keeps its compressed data, PNG is only recompressed.
    /// Size, rotation, format and quality are ignored.
    pub lossless: bool,
}

impl Default for ImageParams {
    fn default() -> Self {
        ImageParams {
            resize: None,
            allow_upscale: false,
            transform: None,
            format: OutFormat::Keep,
            quality: None,
            progressive: false,
            strip_metadata: false,
            keep_icc: true,
            remove_gps: false,
            lossless: false,
        }
    }
}

impl ImageParams {
    /// Re-encoding without changing pixels or format: the result is only useful if smaller.
    pub fn is_compression_only(&self) -> bool {
        self.resize.is_none() && self.transform.is_none() && self.format == OutFormat::Keep
    }

    /// Only metadata removal, so a lossless path can be used.
    pub fn only_strips_metadata(&self) -> bool {
        self.strip_metadata
            && self.resize.is_none()
            && self.transform.is_none()
            && self.format == OutFormat::Keep
            && self.quality.is_none()
            && !self.progressive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum ResizeMode {
    /// Longer side becomes `px`.
    LongEdge { px: u32 },
    /// Both sides scaled by `percent`.
    Percent { percent: u32 },
    /// Fit inside `width`×`height`, keeping the aspect ratio.
    Fit { width: u32, height: u32 },
    /// Fill exactly `width`×`height`, cropping the overhang (centred).
    Cover { width: u32, height: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transform {
    /// Turn upright according to the Exif orientation (and write orientation 1).
    Auto,
    Rotate90,
    Rotate180,
    Rotate270,
    FlipHorizontal,
    FlipVertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutFormat {
    /// Same format as the input (formats kniff cannot write become JPEG or, with alpha, PNG).
    #[default]
    Keep,
    /// JPEG for photos; PNG for images with transparency and for graphics (few colours).
    Auto,
    Jpeg,
    Png,
    Webp,
    Avif,
}

impl OutFormat {
    /// `transparent`: the image uses its alpha channel; `graphic`: a lossless source with few
    /// colours (screenshot, diagram, logo).
    pub fn resolve(self, source: Format, transparent: bool, graphic: bool) -> Format {
        match self {
            OutFormat::Auto if transparent || graphic => Format::Png,
            OutFormat::Auto => Format::Jpeg,
            OutFormat::Jpeg => Format::Jpeg,
            OutFormat::Png => Format::Png,
            OutFormat::Webp => Format::WebP,
            OutFormat::Avif => Format::Avif,
            OutFormat::Keep => match source {
                Format::Jpeg | Format::Png | Format::WebP | Format::Avif | Format::Tiff | Format::Bmp => source,
                _ if transparent => Format::Png,
                _ => Format::Jpeg,
            },
        }
    }
}
