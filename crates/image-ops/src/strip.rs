//! Lossless metadata removal by dropping container segments, without touching pixel data.

use craft_image_codecs::Format;

/// What to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Strip {
    /// Everything except what is needed to show the image correctly.
    All,
    /// The location (GPS, and XMP/IPTC blocks that name a place); the rest stays.
    Location,
}

/// Returns the stripped file, or `None` when this format (or this file) needs a re-encode.
pub(crate) fn lossless(format: Format, bytes: &[u8], what: Strip) -> Option<Vec<u8>> {
    match (format, what) {
        (Format::Jpeg, _) => jpeg(bytes, what),
        (Format::Png, Strip::All) => png(bytes),
        _ => None,
    }
}

/// Drops APP1 (Exif, XMP), APP13 (IPTC/Photoshop), COM and other APPn segments; keeps JFIF
/// (APP0), the ICC profile (APP2 `ICC_PROFILE`) and Adobe (APP14, needed for CMYK colours).
/// An Exif orientation other than "upright" survives as a minimal Exif block. With
/// [`Strip::Location`] only the GPS directory, place-naming XMP and IPTC go.
/// Anything after the end of the image (MPF secondary images with their own Exif) is dropped.
/// `None` if the file structure is unexpected.
fn jpeg(b: &[u8], what: Strip) -> Option<Vec<u8>> {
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
            // Start of scan: the rest up to the end of the image is copied verbatim.
            let end = image_end(b, i)?;
            out.extend_from_slice(b.get(i..end)?);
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
        let all = what == Strip::All;
        match marker {
            0xE0 if !payload.starts_with(b"JFIF\0") && all => {}
            0xE2 if !payload.starts_with(b"ICC_PROFILE\0") => {}
            0xEE if !payload.starts_with(b"Adobe") && all => {}
            0xE1 if payload.starts_with(b"Exif\0\0") => {
                let tiff = &payload[6..];
                if all {
                    let o = orientation(tiff);
                    if o > 1 {
                        out.extend_from_slice(&orientation_segment(o));
                    }
                } else if let Some(clean) = crate::gps::exif_without_gps(tiff) {
                    out.extend_from_slice(&seg[..10]);
                    out.extend_from_slice(&clean);
                }
            }
            0xE1 if payload.starts_with(XMP) => {
                let keep = !all && std::str::from_utf8(&payload[XMP.len()..]).is_ok_and(|x| !crate::gps::xmp_names_place(x));
                if keep {
                    out.extend_from_slice(seg);
                }
            }
            // Extended XMP, IPTC: may name a place.
            0xE1 | 0xED => {}
            0xE3..=0xEC | 0xEF | 0xFE if all => {}
            _ => out.extend_from_slice(seg),
        }
        i += 2 + len;
    }
}

const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// The offset just past EOI, starting at the first SOS at `at`: entropy-coded data, with the
/// segments between progressive scans (DHT, SOS, DRI…) stepped over by their length.
fn image_end(b: &[u8], mut at: usize) -> Option<usize> {
    loop {
        // `at` is at a marker with a length (SOS or a table between scans).
        let len = usize::from(u16::from_be_bytes([*b.get(at + 2)?, *b.get(at + 3)?]));
        at = at.checked_add(2 + len)?;
        loop {
            if *b.get(at)? != 0xFF {
                at += 1;
                continue;
            }
            let next = *b.get(at + 1)?;
            match next {
                0x00 | 0xD0..=0xD7 | 0xFF => at += if next == 0xFF { 1 } else { 2 },
                0xD9 => return Some(at + 2),
                _ => break,
            }
        }
    }
}

/// An APP1 segment with an Exif block that holds only the orientation.
fn orientation_segment(o: u16) -> Vec<u8> {
    let mut s = vec![0xFF, 0xE1, 0, 34];
    s.extend_from_slice(b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
    s.extend_from_slice(&o.to_le_bytes());
    s.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    s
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
        let out = jpeg(&f, Strip::All).unwrap();
        assert!(out.windows(2).any(|w| w == [0xFF, 0xE0]));
        assert!(!out.windows(2).any(|w| w == [0xFF, 0xFE]));
        assert!(!out.windows(2).any(|w| w == [0xFF, 0xE1]));
        assert!(out.ends_with(&[0xFF, 0xDA, 0, 2, 9, 9, 0xFF, 0xD9]));
    }
}
