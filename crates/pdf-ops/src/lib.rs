//! PDF operations for `kniff-pdf`, a facade over pdfcraft (organize, optimize, create, render).
//! The only place in kniff that talks to pdfcraft, so API changes there stay here.

mod export;
mod pages;
mod params;
mod presets;
mod scan;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kniff_core::job::{Done, FileCtx};
use kniff_core::output::{OutputRule, target_path, write_atomic};
use pdfcraft_cos::{Document, SaveOptions, write_full};

pub use pages::parse_pages;
pub use params::{Action, CompressPreset, ImageFormat, PdfParams, ScanMode};
pub use presets::{APP_ICON, GROUPS, Group, MENU_TITLE, default_presets, mime_types, msgids, service_menu};

pub type PdfPreset = kniff_core::preset::Preset<PdfParams>;
pub type PdfPresetFile = kniff_core::preset::PresetFile<PdfParams>;

/// Tool id: config file `~/.config/kniff/pdf.toml`, translation domain `pdf`.
pub const TOOL: &str = "pdf";

/// Messages shown to the user (msgids, translated by the caller).
pub const SKIPPED_NOT_SMALLER: &str = "Already well compressed — the result would not be smaller";
pub const SKIPPED_NO_SCANS: &str = "No scanned pages found — pages with text are left as they are";
pub const SKIPPED_NO_IMAGES: &str = "The document contains no images";
pub const SKIPPED_NO_TEXT: &str = "The document contains no text (scanned pages need OCR first)";
pub const MSG_ENCRYPTED: &str = "The document is password-protected.";
pub const MSG_NEED_TWO: &str = "Select at least two PDF files to merge.";

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{}", MSG_ENCRYPTED)]
    Encrypted,
    #[error("{}", MSG_NEED_TWO)]
    NeedTwo,
    #[error("{0}")]
    Pdf(String),
    #[error("cancelled")]
    Cancelled,
}

impl PdfError {
    /// The msgid to translate, if the message is one of ours.
    pub fn msgid(&self) -> Option<&'static str> {
        match self {
            PdfError::Encrypted => Some(MSG_ENCRYPTED),
            PdfError::NeedTwo => Some(MSG_NEED_TWO),
            _ => None,
        }
    }
}

fn pdf_err(e: impl std::fmt::Display) -> PdfError {
    PdfError::Pdf(e.to_string())
}

/// Opens a PDF. Encrypted files that need a password are refused.
pub fn open(path: &Path) -> Result<Document, PdfError> {
    let bytes = fs::read(path)?;
    let doc = Document::open(Arc::new(bytes)).map_err(|e| {
        let msg = e.to_string();
        if msg.to_lowercase().contains("password") { PdfError::Encrypted } else { pdf_err(msg) }
    })?;
    Ok(doc)
}

/// Serialises a document (full save with object streams: compact and readable everywhere).
pub fn to_bytes(doc: &Document) -> Result<Vec<u8>, PdfError> {
    write_full(doc, &SaveOptions::default()).map_err(pdf_err)
}

fn save(doc: &Document, out: &Path) -> Result<(), PdfError> {
    write_atomic(out, &to_bytes(doc)?)?;
    Ok(())
}

pub fn page_count(doc: &Document) -> Result<usize, PdfError> {
    pdfcraft_organize::page_count(doc).map_err(pdf_err)
}

/// Target for the `n`-th of `total` files made from `input`: `name<suffix><tag>-001.ext`.
pub(crate) fn numbered(input: &Path, rule: &OutputRule, tag: &str, n: usize, total: usize, ext: &str) -> PathBuf {
    let width = total.to_string().len().max(2);
    let r = OutputRule { suffix: format!("{}{tag}-{n:0width$}", rule.suffix), ..rule.clone() };
    target_path(input, ext, &r)
}

/// Processes one PDF (every action except [`Action::Merge`], see [`merge`]).
pub fn process(input: &Path, params: &PdfParams, rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, PdfError> {
    match &params.action {
        Action::Merge { .. } => merge(&[input.to_path_buf()], rule, ctx),
        Action::Split { every } => {
            let doc = open(input)?;
            let parts =
                pdfcraft_organize::split(&doc, &pdfcraft_organize::SplitBy::PageCount((*every).max(1) as usize)).map_err(pdf_err)?;
            let total = parts.len();
            let mut written = Vec::with_capacity(total);
            for (i, part) in parts.iter().enumerate() {
                if ctx.is_cancelled() {
                    return Err(PdfError::Cancelled);
                }
                let out = numbered(input, rule, "", i + 1, total, "pdf");
                save(part, &out)?;
                written.push(out);
                ctx.set_fraction((i + 1) as f64 / total as f64);
            }
            Ok(Done::WrittenMany(written))
        }
        Action::ExtractPages { pages } => {
            let doc = open(input)?;
            let selected = parse_pages(pages, page_count(&doc)?).map_err(PdfError::Pdf)?;
            let part = pdfcraft_organize::extract_pages(&doc, &selected).map_err(pdf_err)?;
            let out = target_path(input, "pdf", rule);
            save(&part, &out)?;
            Ok(Done::Written(out))
        }
        Action::Rotate { degrees } => {
            let mut doc = open(input)?;
            let all: Vec<usize> = (0..page_count(&doc)?).collect();
            pdfcraft_organize::rotate_pages(&mut doc, &all, *degrees).map_err(pdf_err)?;
            let out = target_path(input, "pdf", rule);
            save(&doc, &out)?;
            Ok(Done::Written(out))
        }
        Action::Compress { preset } => {
            let mut doc = open(input)?;
            let p = match preset {
                CompressPreset::Standard => pdfcraft_optimize::Preset::Standard,
                CompressPreset::Mobile => pdfcraft_optimize::Preset::Mobile,
            };
            let settings = p.settings();
            pdfcraft_optimize::optimize(&mut doc, &settings).map_err(pdf_err)?;
            let bytes = write_full(&doc, &SaveOptions { object_streams: settings.effective_object_streams(), ..SaveOptions::default() })
                .map_err(pdf_err)?;
            write_if_smaller(input, rule, &bytes)
        }
        Action::Scan { dpi, mode } => {
            let mut doc = open(input)?;
            let changed = scan::compress_scans(&mut doc, input, *dpi, *mode, ctx)?;
            if changed == 0 {
                return Ok(Done::Skipped(SKIPPED_NO_SCANS.to_owned()));
            }
            write_if_smaller(input, rule, &to_bytes(&doc)?)
        }
        Action::ToImages { format, dpi } => export::pages_to_images(input, *format, *dpi, rule, ctx),
        Action::ExtractImages => export::extract_images(input, rule, ctx),
        Action::ExtractText => export::extract_text(input, rule, ctx),
    }
}

fn write_if_smaller(input: &Path, rule: &OutputRule, bytes: &[u8]) -> Result<Done, PdfError> {
    if bytes.len() as u64 >= fs::metadata(input)?.len() {
        return Ok(Done::Skipped(SKIPPED_NOT_SMALLER.to_owned()));
    }
    let out = target_path(input, "pdf", rule);
    write_atomic(&out, bytes)?;
    Ok(Done::Written(out))
}

/// Merges `files` in the given order into one PDF named after the first file.
pub fn merge(files: &[PathBuf], rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, PdfError> {
    if files.len() < 2 {
        return Err(PdfError::NeedTwo);
    }
    let mut docs = Vec::with_capacity(files.len());
    for (i, f) in files.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        docs.push(open(f)?);
        ctx.set_fraction(0.8 * (i + 1) as f64 / files.len() as f64);
    }
    let titles: Vec<String> = files.iter().map(|f| f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).collect();
    let sources: Vec<(&str, &Document)> = titles.iter().map(String::as_str).zip(docs.iter()).collect();
    let merged = pdfcraft_organize::combine(&sources).map_err(pdf_err)?;
    let out = target_path(&files[0], "pdf", rule);
    save(&merged, &out)?;
    Ok(Done::Written(out))
}

/// Sorts files for merging the way a file manager shows them: by name, numbers in order
/// ("2" before "10"), case-insensitive.
pub fn natural_sort(files: &mut [PathBuf]) {
    fn key(p: &Path) -> Vec<(u8, u128, String)> {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut out = Vec::new();
        let mut digits = String::new();
        let mut text = String::new();
        for c in name.chars() {
            if c.is_ascii_digit() {
                if !text.is_empty() {
                    out.push((1, 0, std::mem::take(&mut text)));
                }
                digits.push(c);
            } else {
                if !digits.is_empty() {
                    out.push((0, digits.parse().unwrap_or(u128::MAX), std::mem::take(&mut digits)));
                }
                text.push(c);
            }
        }
        if !digits.is_empty() {
            out.push((0, digits.parse().unwrap_or(u128::MAX), digits));
        }
        if !text.is_empty() {
            out.push((1, 0, text));
        }
        out
    }
    files.sort_by_cached_key(|p| key(p));
}

#[cfg(test)]
mod tests;
