//! Scan compression: the page picture of a scanned page (a page without text) is resampled to
//! a target resolution and stored with a few indexed colours (Flate) or as strong JPEG.
//!
//! Only pages without text are touched, so nothing that can be searched or copied is lost. An
//! OCR layer (invisible text) does not count as text and stays on the page. A picture counts as
//! the page's scan when its aspect ratio matches the page's; logos and small pictures stay.

use std::path::Path;
use std::sync::Arc;

use codecs::{ChannelLayout, EncodeOptions, Image, SampleType};
use craft_image_codecs as codecs;
use fast_image_resize::images::Image as FrImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use kniff_core::job::FileCtx;
use pdfcraft_cos::{Dict, Document, ObjRef, Object, Stream};
use pdfcraft_render::text::TextFilter;
use pdfcraft_render::{PageRenderer, RenderConfig};

use crate::params::ScanMode;
use crate::{PdfError, pdf_err};

/// Compresses the scans in `doc`; returns how many pictures were replaced.
pub(crate) fn compress_scans(doc: &mut Document, input: &Path, dpi: u32, mode: ScanMode, ctx: &FileCtx<'_>) -> Result<usize, PdfError> {
    let pages = pdfcraft_organize::pages(doc).map_err(pdf_err)?;
    let mut renderer = PageRenderer::new(Arc::new(std::fs::read(input)?), RenderConfig::default());
    // Invisible text (an OCR layer) is not the page's own text.
    let filter = TextFilter { images: true, ..TextFilter::default() };
    let mut replaced = 0;
    let total = pages.len().max(1);
    for (i, page) in pages.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        let has_text = renderer.filtered_text(i, filter.clone()).map(|t| !t.is_empty()).unwrap_or(true);
        if !has_text {
            for image in page_scans(doc, page.obj) {
                if let Some(stream) = recompress(doc, image.obj, image.page_width_pt, dpi, mode)? {
                    doc.set(image.obj, Object::Stream(stream));
                    replaced += 1;
                }
            }
        }
        ctx.set_fraction((i + 1) as f64 / total as f64);
    }
    Ok(replaced)
}

struct ScanImage {
    obj: ObjRef,
    /// Width of the page the picture covers, in points (the axis the picture's width runs along).
    page_width_pt: f64,
}

/// Inheritable page attribute (`/Resources`, `/MediaBox`): own entry or a parent's.
fn inherited(doc: &Document, page: ObjRef, key: &[u8]) -> Option<Object> {
    let mut current = Some(page);
    for _ in 0..32 {
        let r = current?;
        let obj = doc.get(r);
        let dict = obj.as_dict()?;
        if let Some(v) = dict.get(key) {
            return Some((*doc.resolve(v)).clone());
        }
        current = dict.reference(b"Parent");
    }
    None
}

/// Pictures on `page` that look like the page's scan (same aspect ratio as the page).
fn page_scans(doc: &Document, page: ObjRef) -> Vec<ScanImage> {
    let Some(media) = inherited(doc, page, b"MediaBox") else { return vec![] };
    let Some(b) = media.as_array().filter(|a| a.len() == 4) else { return vec![] };
    let n: Vec<f64> = b.iter().filter_map(|v| doc.resolve(v).as_f64()).collect();
    if n.len() != 4 {
        return vec![];
    }
    let (pw, ph) = ((n[2] - n[0]).abs(), (n[3] - n[1]).abs());
    if pw <= 0.0 || ph <= 0.0 {
        return vec![];
    }
    let Some(resources) = inherited(doc, page, b"Resources") else { return vec![] };
    let Some(xobjects) = resources.as_dict().and_then(|d| d.get(b"XObject")).map(|x| doc.resolve(x)) else { return vec![] };
    let Some(xobjects) = xobjects.as_dict() else { return vec![] };

    let mut out = Vec::new();
    for (_, v) in xobjects.iter() {
        let Some(r) = v.as_ref() else { continue };
        let obj = doc.get(r);
        let Object::Stream(s) = &*obj else { continue };
        let d = &s.dict;
        if d.name(b"Subtype") != Some(b"Image") || d.contains(b"SMask") || d.contains(b"Mask") || d.get(b"ImageMask").is_some() {
            continue;
        }
        let (Some(w), Some(h)) = (d.int(b"Width"), d.int(b"Height")) else { continue };
        if w < 300 || h < 300 {
            continue;
        }
        let ratio = w as f64 / h as f64;
        // Upright, or turned a quarter (scanners and /Rotate).
        if (ratio - pw / ph).abs() / (pw / ph) < 0.1 {
            out.push(ScanImage { obj: r, page_width_pt: pw });
        } else if (ratio - ph / pw).abs() / (ph / pw) < 0.1 {
            out.push(ScanImage { obj: r, page_width_pt: ph });
        }
    }
    out
}

/// The new picture, or `None` if it would not be smaller (or cannot be read).
fn recompress(doc: &Document, obj: ObjRef, page_width_pt: f64, dpi: u32, mode: ScanMode) -> Result<Option<Stream>, PdfError> {
    let old_len = match &*doc.get(obj) {
        Object::Stream(s) => s.raw.len(),
        _ => return Ok(None),
    };
    let Ok((_, file)) = pdfcraft_create::image_file(doc, obj) else { return Ok(None) };
    let Ok(img) = codecs::decode(&file) else { return Ok(None) };
    let rgb = img.convert(ChannelLayout::Rgb, SampleType::U8);
    let (w, h) = rgb.dimensions();

    // Resample to the target resolution (never up).
    let current_dpi = f64::from(w) / (page_width_pt / 72.0);
    let scale = (f64::from(dpi) / current_dpi).min(1.0);
    let (nw, nh) = (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1));
    let pixels = if (nw, nh) == (w, h) { rgb.into_data() } else { resize_rgb(rgb.into_data(), (w, h), (nw, nh))? };

    let stream = match mode {
        // Scanner noise would survive as speckles that compress badly; a median keeps edges.
        ScanMode::Colors { colors } => indexed_stream(&median3(&pixels, nw as usize, nh as usize), nw, nh, colors.clamp(2, 16)),
        ScanMode::Jpeg { quality } => {
            let gray = is_gray(&pixels);
            let image = if gray {
                let g: Vec<u8> = pixels.as_chunks::<3>().0.iter().map(|p| p[0]).collect();
                Image::from_u8(nw, nh, ChannelLayout::Gray, g).map_err(pdf_err)?
            } else {
                Image::from_u8(nw, nh, ChannelLayout::Rgb, pixels).map_err(pdf_err)?
            };
            let opts =
                EncodeOptions { jpeg_quality: quality.clamp(1, 100), embed_metadata: false, embed_icc: false, ..EncodeOptions::default() };
            let jpeg = codecs::encode(&image, codecs::Format::Jpeg, &opts).map_err(pdf_err)?;
            let mut d = image_dict(nw, nh, 8);
            d.set(b"ColorSpace".to_vec(), Object::name(if gray { "DeviceGray" } else { "DeviceRGB" }));
            d.set(b"Filter".to_vec(), Object::name("DCTDecode"));
            Stream::from_raw(d, jpeg)
        }
    };
    Ok((stream.raw.len() < old_len).then_some(stream))
}

fn image_dict(w: u32, h: u32, bits: u8) -> Dict {
    let mut d = Dict::new();
    d.set(b"Type".to_vec(), Object::name("XObject"));
    d.set(b"Subtype".to_vec(), Object::name("Image"));
    d.set(b"Width".to_vec(), Object::Int(i64::from(w)));
    d.set(b"Height".to_vec(), Object::Int(i64::from(h)));
    d.set(b"BitsPerComponent".to_vec(), Object::Int(i64::from(bits)));
    d
}

fn resize_rgb(data: Vec<u8>, (w, h): (u32, u32), (nw, nh): (u32, u32)) -> Result<Vec<u8>, PdfError> {
    let src = FrImage::from_vec_u8(w, h, data, PixelType::U8x3).map_err(pdf_err)?;
    let mut dst = FrImage::new(nw, nh, PixelType::U8x3);
    // Area averaging keeps thin strokes of text legible when shrinking a scan.
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Box));
    Resizer::new().resize(&src, &mut dst, &opts).map_err(pdf_err)?;
    Ok(dst.into_vec())
}

/// 3×3 median per channel (edges keep their pixels): removes scanner noise, keeps text sharp.
fn median3(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    if w < 3 || h < 3 {
        return rgb.to_vec();
    }
    let mut out = rgb.to_vec();
    let mut win = [0u8; 9];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            for c in 0..3 {
                let mut k = 0;
                for dy in [y - 1, y, y + 1] {
                    let row = dy * w;
                    for dx in [x - 1, x, x + 1] {
                        win[k] = rgb[(row + dx) * 3 + c];
                        k += 1;
                    }
                }
                let (_, m, _) = win.select_nth_unstable(4);
                out[(y * w + x) * 3 + c] = *m;
            }
        }
    }
    out
}

/// True if (nearly) every pixel is grey.
fn is_gray(rgb: &[u8]) -> bool {
    let n = rgb.len() / 3;
    let coloured = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| {
            let (mx, mn) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
            mx - mn > 24
        })
        .count();
    coloured * 200 < n.max(1)
}

/// An indexed picture with at most `colors` colours: 1, 2 or 4 bits per pixel, Flate.
fn indexed_stream(rgb: &[u8], w: u32, h: u32, colors: u8) -> Stream {
    let (palette, indices) = if colors == 2 { black_and_white(rgb) } else { median_cut(rgb, usize::from(colors)) };
    let bits: u8 = match palette.len() {
        0..=2 => 1,
        3..=4 => 2,
        _ => 4,
    };
    let packed = pack(&indices, w as usize, h as usize, bits);
    let mut d = image_dict(w, h, bits);
    let table: Vec<u8> = palette.iter().flatten().copied().collect();
    d.set(
        b"ColorSpace".to_vec(),
        Object::Array(vec![
            Object::name("Indexed"),
            Object::name("DeviceRGB"),
            Object::Int(palette.len() as i64 - 1),
            Object::String(pdfcraft_cos::PdfString::literal(table)),
        ]),
    );
    Stream::flate(d, &packed)
}

/// Otsu threshold on luminance: white paper and dark ink.
fn black_and_white(rgb: &[u8]) -> (Vec<[u8; 3]>, Vec<u8>) {
    let lum: Vec<u8> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8)
        .collect();
    let mut hist = [0u64; 256];
    for &l in &lum {
        hist[usize::from(l)] += 1;
    }
    let total = lum.len() as f64;
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best, mut threshold) = (0.0, 0.0, 0.0, 128usize);
    for (t, &c) in hist.iter().enumerate() {
        w_b += c as f64;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += t as f64 * c as f64;
        let (m_b, m_f) = (sum_b / w_b, (sum - sum_b) / w_f);
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            threshold = t;
        }
    }
    let indices = lum.iter().map(|&l| u8::from(usize::from(l) > threshold)).collect();
    (vec![[0, 0, 0], [255, 255, 255]], indices)
}

/// Median cut to `n` colours, then each pixel to its nearest palette colour.
fn median_cut(rgb: &[u8], n: usize) -> (Vec<[u8; 3]>, Vec<u8>) {
    // Build the palette from a sample: a scan has millions of pixels with few distinct colours.
    let step = (rgb.len() / 3 / 200_000).max(1);
    let sample: Vec<[u8; 3]> = rgb.as_chunks::<3>().0.iter().step_by(step).copied().collect();
    let mut boxes: Vec<Vec<[u8; 3]>> = vec![sample];
    while boxes.len() < n {
        // Split the box with the widest channel range.
        let Some((bi, ch, _)) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .flat_map(|(i, b)| {
                (0..3).map(move |c| {
                    let (mn, mx) = b.iter().fold((255u8, 0u8), |(mn, mx), p| (mn.min(p[c]), mx.max(p[c])));
                    (i, c, mx - mn)
                })
            })
            .max_by_key(|&(_, _, range)| range)
        else {
            break;
        };
        let mut b = boxes.swap_remove(bi);
        b.sort_unstable_by_key(|p| p[ch]);
        let upper = b.split_off(b.len() / 2);
        boxes.push(b);
        boxes.push(upper);
    }
    let mut palette: Vec<[u8; 3]> = boxes
        .iter()
        .filter(|b| !b.is_empty())
        .map(|b| {
            let s = b.iter().fold([0u64; 3], |a, p| [a[0] + u64::from(p[0]), a[1] + u64::from(p[1]), a[2] + u64::from(p[2])]);
            let len = b.len() as u64;
            [(s[0] / len) as u8, (s[1] / len) as u8, (s[2] / len) as u8]
        })
        .collect();
    // Light to dark, so the paper is entry 0 in most scans.
    palette.sort_by_key(|c| std::cmp::Reverse(u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2])));
    palette.dedup();
    let indices = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            palette
                .iter()
                .enumerate()
                .min_by_key(|(_, c)| {
                    let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
                    d(p[0], c[0]) + d(p[1], c[1]) + d(p[2], c[2])
                })
                .map_or(0, |(i, _)| i as u8)
        })
        .collect();
    (palette, indices)
}

/// Packs palette indices into rows of `bits`-bit samples (rows start on a byte).
fn pack(indices: &[u8], w: usize, h: usize, bits: u8) -> Vec<u8> {
    let per_byte = 8 / usize::from(bits);
    let row_bytes = w.div_ceil(per_byte);
    let mut out = vec![0u8; row_bytes * h];
    for y in 0..h {
        for x in 0..w {
            let v = indices[y * w + x];
            let shift = 8 - usize::from(bits) * (x % per_byte + 1);
            out[y * row_bytes + x / per_byte] |= v << shift;
        }
    }
    out
}

/// For tests: `(width, bits per component, indexed)` of the scan pictures of the first page.
#[cfg(test)]
pub(crate) fn tests_page_images(doc: &Document) -> Vec<(i64, i64, bool)> {
    let pages = pdfcraft_organize::pages(doc).unwrap_or_default();
    let Some(first) = pages.first() else { return vec![] };
    page_scans(doc, first.obj)
        .iter()
        .filter_map(|s| match &*doc.get(s.obj) {
            Object::Stream(st) => Some((
                st.dict.int(b"Width").unwrap_or(0),
                st.dict.int(b"BitsPerComponent").unwrap_or(0),
                st.dict.get(b"ColorSpace").and_then(|c| c.as_array()).and_then(|a| a.first()).and_then(Object::as_name) == Some(b"Indexed"),
            )),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_removes_a_speck_but_keeps_a_line() {
        // 5×5 white with one dark speck (2,1) and a dark vertical line at x = 3.
        let mut rgb = vec![255u8; 5 * 5 * 3];
        let dark = |rgb: &mut Vec<u8>, x: usize, y: usize| rgb[(y * 5 + x) * 3..(y * 5 + x) * 3 + 3].copy_from_slice(&[0, 0, 0]);
        dark(&mut rgb, 1, 1);
        for y in 0..5 {
            dark(&mut rgb, 3, y);
            dark(&mut rgb, 4, y);
        }
        let m = median3(&rgb, 5, 5);
        assert_eq!(m[(5 + 1) * 3], 255, "speck removed");
        assert_eq!(m[(2 * 5 + 3) * 3], 0, "line kept");
    }

    #[test]
    fn packs_bits() {
        assert_eq!(pack(&[1, 0, 1, 1, 0, 0, 0, 1, 1], 9, 1, 1), vec![0b1011_0001, 0b1000_0000]);
        assert_eq!(pack(&[3, 2, 1, 0, 3], 5, 1, 2), vec![0b1110_0100, 0b1100_0000]);
        assert_eq!(pack(&[15, 1], 2, 1, 4), vec![0xF1]);
    }

    #[test]
    fn otsu_separates_ink_and_paper() {
        let rgb: Vec<u8> = [[250, 250, 245], [20, 20, 30], [240, 240, 240], [60, 60, 60]].iter().flatten().copied().collect();
        let (_, idx) = black_and_white(&rgb);
        assert_eq!(idx, vec![1, 0, 1, 0]);
    }

    #[test]
    fn median_cut_finds_the_colours() {
        let mut rgb = Vec::new();
        for c in [[255u8, 255, 255], [0, 0, 0], [200, 0, 0], [0, 0, 200]] {
            for _ in 0..100 {
                rgb.extend_from_slice(&c);
            }
        }
        let (palette, idx) = median_cut(&rgb, 4);
        assert_eq!(palette.len(), 4);
        assert_eq!(palette[0], [255, 255, 255]);
        assert!(palette.contains(&[200, 0, 0]) && palette.contains(&[0, 0, 200]));
        assert_eq!(palette[usize::from(idx[150])], [0, 0, 0]);
    }
}
