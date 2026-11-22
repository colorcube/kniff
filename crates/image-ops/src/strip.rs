//! Lossless metadata removal by dropping container segments, without touching pixel data.

use craft_image_codecs::Format;

/// Returns the stripped file, or `None` when this format (or this file) needs a re-encode.
pub(crate) fn lossless(format: Format, bytes: &[u8]) -> Option<Vec<u8>> {
    match format {
        Format::Jpeg => jpeg(bytes),
        Format::Png => png(bytes),
        _ => None,
    }
}

/// Drops APP1 (Exif, XMP), APP13 (IPTC/Photoshop), COM and other APPn segments; keeps JFIF
/// (APP0), the ICC profile (APP2 `ICC_PROFILE`) and Adobe (APP14, needed for CMYK colours).
/// Returns `None` if the image is not upright (the Exif orientation would be lost) or the file
/// structure is unexpected.
fn jpeg(b: &[u8]) -> Option<Vec<u8>> {
    if b.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut out = Vec::with_capacity(b.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut i = 2;
    loop {
        // Skip fill bytes.
        while b.get(i) == Some(&0xFF) && b.get(i + 1) == Some(&0xFF) {
            i += 1;
        }
        if *b.get(i)? != 0xFF {
            return None;
        }
        let marker = *b.get(i + 1)?;
        if marker == 0xDA {
            // Start of scan: the rest is entropy-coded data, copied verbatim.
            out.extend_from_slice(b.get(i..)?);
            return Some(out);
        }
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            return Some(out);
        }
        let len = usize::from(u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]));
        if len < 2 {
            return None;
        }
        let seg = b.get(i..i + 2 + len)?;
        let payload = &seg[4..];
        let keep = match marker {
            0xE0 => payload.starts_with(b"JFIF\0"),
            0xE2 => payload.starts_with(b"ICC_PROFILE\0"),
            0xEE => payload.starts_with(b"Adobe"),
            0xE1 => {
                if payload.starts_with(b"Exif\0\0") && orientation(&payload[6..]) > 1 {
                    return None;
                }
                false
            }
            0xE3..=0xED | 0xEF | 0xFE => false,
            _ => true,
        };
        if keep {
            out.extend_from_slice(seg);
        }
        i += 2 + len;
    }
}

fn orientation(tiff: &[u8]) -> u16 {
    craft_image_codecs::exif_orientation(tiff)
}

/// Keeps only chunks needed to display the image correctly; drops text, Exif and time chunks.
fn png(b: &[u8]) -> Option<Vec<u8>> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if b.get(..8)? != SIG {
        return None;
    }
    let mut out = Vec::with_capacity(b.len());
    out.extend_from_slice(&SIG);
    let mut i = 8;
    while i < b.len() {
        let len = usize::try_from(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)).ok()?;
        let ty: [u8; 4] = b.get(i + 4..i + 8)?.try_into().ok()?;
        let end = i.checked_add(12)?.checked_add(len)?;
        let chunk = b.get(i..end)?;
        let drop = matches!(&ty, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME");
        if !drop {
            out.extend_from_slice(chunk);
        }
        i = end;
        if &ty == b"IEND" {
            break;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_drops_text_chunks() {
        let mut f = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let chunk = |ty: &[u8; 4], data: &[u8]| {
            let mut c = (data.len() as u32).to_be_bytes().to_vec();
            c.extend_from_slice(ty);
            c.extend_from_slice(data);
            c.extend_from_slice(&[0, 0, 0, 0]);
            c
        };
        f.extend(chunk(b"IHDR", &[0; 13]));
        f.extend(chunk(b"tEXt", b"Author\0me"));
        f.extend(chunk(b"IDAT", &[1, 2, 3]));
        f.extend(chunk(b"IEND", &[]));
        let out = png(&f).unwrap();
        assert!(!out.windows(4).any(|w| w == b"tEXt"));
        assert!(out.windows(4).any(|w| w == b"IDAT"));
        assert_eq!(out.len(), f.len() - (12 + 9));
    }

    #[test]
    fn jpeg_drops_app1_and_com() {
        let mut f = vec![0xFF, 0xD8];
        f.extend([0xFF, 0xE0, 0, 7]);
        f.extend(b"JFIF\0");
        f.extend([0xFF, 0xFE, 0, 5, b'h', b'i', b'!']);
        f.extend([0xFF, 0xE1, 0, 6, b'h', b't', b't', b'p']);
        f.extend([0xFF, 0xDA, 0, 2, 9, 9, 0xFF, 0xD9]);
        let out = jpeg(&f).unwrap();
        assert!(out.windows(2).any(|w| w == [0xFF, 0xE0]));
        assert!(!out.windows(2).any(|w| w == [0xFF, 0xFE]));
        assert!(!out.windows(2).any(|w| w == [0xFF, 0xE1]));
        assert!(out.ends_with(&[0xFF, 0xDA, 0, 2, 9, 9, 0xFF, 0xD9]));
    }
}
