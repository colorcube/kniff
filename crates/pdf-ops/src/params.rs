use serde::{Deserialize, Serialize};

/// What a PDF preset does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfParams {
    pub action: Action,
}

impl Default for PdfParams {
    fn default() -> Self {
        PdfParams { action: Action::Compress { preset: CompressPreset::Standard } }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Action {
    /// All selected files into one: sorted by name (numbers in order), or in the order given
    /// when `keep_order` is set (the "Merge…" dialog).
    Merge {
        #[serde(default)]
        keep_order: bool,
    },
    /// Into parts of `every` pages (1 = single pages).
    Split { every: u32 },
    /// Keep these pages: "1-3, 5, 8-", "odd", "even", "last".
    ExtractPages { pages: String },
    /// Turn every page (90 = clockwise, -90 = counter-clockwise, 180). Lossless: only the
    /// page's /Rotate entry changes.
    Rotate { degrees: i64 },
    /// pdfcraft's Reduce File Size.
    Compress { preset: CompressPreset },
    /// Scanned pages (pages without text) are resampled to `dpi` and stored with few colours or
    /// as strong JPEG. Pages with text are left as they are.
    Scan { dpi: u32, mode: ScanMode },
    /// Every page as an image file.
    ToImages { format: ImageFormat, dpi: u32 },
    /// The embedded pictures as files.
    ExtractImages,
    /// The text of all pages as a .txt file.
    ExtractText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompressPreset {
    /// Images to 150 ppi, JPEG medium.
    Standard,
    /// Images to 96 ppi, for reading on a screen.
    Mobile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ScanMode {
    /// Indexed colours: 2 (black and white), 4, 8 or 16.
    Colors { colors: u8 },
    /// JPEG with this quality (colour kept).
    Jpeg { quality: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
}
