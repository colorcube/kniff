//! Getting things out of a PDF: pages as images, embedded pictures, text.

use std::path::Path;
use std::sync::Arc;

use codecs::{ChannelLayout, EncodeOptions, Image};
use craft_image_codecs as codecs;
use kniff_core::job::{Done, FileCtx};
use kniff_core::output::{OutputRule, target_path, write_atomic};
use pdfcraft_render::text::TextFilter;
use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind};

use crate::params::ImageFormat;
use crate::{PdfError, SKIPPED_NO_IMAGES, SKIPPED_NO_TEXT, numbered, open, page_count, pdf_err};

fn renderer(input: &Path) -> Result<PageRenderer, PdfError> {
    // Opening through cos first gives the clear "password-protected" error.
    open(input)?;
    Ok(PageRenderer::new(Arc::new(std::fs::read(input)?), RenderConfig::default()))
}

/// Every page rendered at `dpi`, as PNG or JPEG.
pub(crate) fn pages_to_images(input: &Path, format: ImageFormat, dpi: u32, rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, PdfError> {
    let mut r = renderer(input)?;
    let count = r.page_count();
    let scale = dpi.clamp(36, 1200) as f32 / 72.0;
    let (fmt, ext) = match format {
        ImageFormat::Png => (codecs::Format::Png, "png"),
        ImageFormat::Jpeg => (codecs::Format::Jpeg, "jpg"),
    };
    let opts = EncodeOptions { jpeg_quality: 90, embed_metadata: false, ..EncodeOptions::default() };
    let mut written = Vec::with_capacity(count);
    for page in 0..count {
        if ctx.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        let out = r.render(RenderRequest { page, kind: RequestKind::Pixels, scale, ..RenderRequest::default() });
        if let Some(e) = out.error {
            return Err(PdfError::Pdf(format!("page {}: {e}", page + 1)));
        }
        // Premultiplied RGBA words → RGB on white.
        let mut rgb = Vec::with_capacity(out.width as usize * out.height as usize * 3);
        for word in out.rgba.into_words() {
            let [r, g, b, a] = word.to_ne_bytes();
            let white = 255 - a;
            rgb.extend_from_slice(&[r.saturating_add(white), g.saturating_add(white), b.saturating_add(white)]);
        }
        let mut img = Image::from_u8(out.width, out.height, ChannelLayout::Rgb, rgb).map_err(pdf_err)?;
        img.meta.dpi = Some((dpi as f32, dpi as f32));
        let bytes = codecs::encode(&img, fmt, &opts).map_err(pdf_err)?;
        let path = numbered(input, rule, "", page + 1, count, ext);
        write_atomic(&path, &bytes)?;
        written.push(path);
        ctx.set_fraction((page + 1) as f64 / count.max(1) as f64);
    }
    Ok(Done::WrittenMany(written))
}

/// The pictures embedded in the pages, in their own format where possible (JPEG stays JPEG).
pub(crate) fn extract_images(input: &Path, rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, PdfError> {
    let doc = open(input)?;
    let pages: Vec<usize> = (0..page_count(&doc)?).collect();
    // Skip tiny pictures (bullets, rules, icons).
    let export = pdfcraft_create::extract_images(&doc, &pages, 32);
    if export.images.is_empty() {
        return Ok(Done::Skipped(SKIPPED_NO_IMAGES.to_owned()));
    }
    let total = export.images.len();
    let mut written = Vec::with_capacity(total);
    for (i, img) in export.images.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        let path = numbered(input, rule, "", i + 1, total, img.extension);
        write_atomic(&path, &img.data)?;
        written.push(path);
        ctx.set_fraction((i + 1) as f64 / total as f64);
    }
    Ok(Done::WrittenMany(written))
}

/// The text of all pages as UTF-8, pages separated by a form feed (like pdftotext).
pub(crate) fn extract_text(input: &Path, rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, PdfError> {
    let mut r = renderer(input)?;
    let count = r.page_count();
    let mut pages = Vec::with_capacity(count);
    for page in 0..count {
        if ctx.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        let text = r.filtered_text(page, TextFilter::default()).map(|t| t.plain_text()).unwrap_or_default();
        pages.push(text.trim_end().to_owned());
        ctx.set_fraction((page + 1) as f64 / count.max(1) as f64);
    }
    if pages.iter().all(String::is_empty) {
        return Ok(Done::Skipped(SKIPPED_NO_TEXT.to_owned()));
    }
    let out = target_path(input, "txt", rule);
    write_atomic(&out, (pages.join("\n\x0c\n") + "\n").as_bytes())?;
    Ok(Done::Written(out))
}
