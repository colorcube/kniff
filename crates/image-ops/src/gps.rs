//! Removing the location from an image's metadata while keeping the rest (camera, lens,
//! exposure, date, copyright).

use craft_image_codecs::Metadata;

/// IFD0's pointer to the GPS directory.
const TAG_GPS_IFD: u16 = 0x8825;

/// Drops the GPS position from `meta`. Exif loses its GPS directory (the whole block when it
/// cannot be parsed); XMP and the IPTC/Photoshop block are dropped when they name a place,
/// because a partial edit of them could leave coordinates behind.
pub(crate) fn remove_location(meta: &mut Metadata) {
    meta.exif = meta.exif.take().and_then(|e| exif_without_gps(&e));
    if meta.xmp.as_deref().is_some_and(xmp_names_place) {
        meta.xmp = None;
    }
    meta.photoshop_resources = None;
}

pub(crate) fn xmp_names_place(xmp: &str) -> bool {
    craft_metadata::parse_xmp(xmp).map_or(true, |d| d.properties_truncated || d.has_location_metadata())
}

/// `exif` (TIFF structure without the `Exif\0\0` prefix) without its GPS directory, at the same
/// length: the pointer entry leaves IFD0 and the directory with its values is zeroed, so every
/// other offset stays valid. `None` when the block is malformed.
pub(crate) fn exif_without_gps(exif: &[u8]) -> Option<Vec<u8>> {
    let le = match exif.get(..4)? {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let mut b = exif.to_vec();
    let ifd0 = usize::try_from(u32_at(&b, 4, le)?).ok()?;
    let n = usize::from(u16_at(&b, ifd0, le)?);
    let entries = ifd0.checked_add(2)?;
    // End of IFD0 including the next-IFD pointer.
    let end = entries.checked_add(n.checked_mul(12)?)?.checked_add(4)?;
    b.get(ifd0..end)?;
    let Some(i) = (0..n).find(|&i| u16_at(&b, entries + i * 12, le) == Some(TAG_GPS_IFD)) else {
        return Some(b);
    };
    let at = entries + i * 12;
    let gps = usize::try_from(u32_at(&b, at + 8, le)?).ok()?;
    zero_ifd(&mut b, gps, le)?;
    // Close the gap: the later entries and the next-IFD pointer move up one slot.
    b.copy_within(at + 12..end, at);
    b.get_mut(end - 12..end)?.fill(0);
    let count = u16::try_from(n - 1).ok()?;
    b.get_mut(ifd0..ifd0 + 2)?.copy_from_slice(&if le { count.to_le_bytes() } else { count.to_be_bytes() });
    Some(b)
}

/// Zeroes the directory at `at` and the values it stores outside its entries.
fn zero_ifd(b: &mut [u8], at: usize, le: bool) -> Option<()> {
    let n = usize::from(u16_at(b, at, le)?);
    let end = at.checked_add(2)?.checked_add(n.checked_mul(12)?)?.checked_add(4)?;
    b.get(at..end)?;
    for i in 0..n {
        let e = at + 2 + i * 12;
        let size = type_size(u16_at(b, e + 2, le)?)?.checked_mul(usize::try_from(u32_at(b, e + 4, le)?).ok()?)?;
        if size > 4 {
            let off = usize::try_from(u32_at(b, e + 8, le)?).ok()?;
            b.get_mut(off..off.checked_add(size)?)?.fill(0);
        }
    }
    b.get_mut(at..end)?.fill(0);
    Some(())
}

fn type_size(ty: u16) -> Option<usize> {
    match ty {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

fn u16_at(b: &[u8], at: usize, le: bool) -> Option<u16> {
    let v: [u8; 2] = b.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(if le { u16::from_le_bytes(v) } else { u16::from_be_bytes(v) })
}

fn u32_at(b: &[u8], at: usize, le: bool) -> Option<u32> {
    let v: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        craft_metadata::write_exif(&craft_metadata::Metadata {
            make: Some("Kniffcam".into()),
            model: Some("K1".into()),
            gps: Some(craft_metadata::Gps { latitude: 52.52, longitude: 13.405, altitude: Some(34.0) }),
            ..Default::default()
        })
    }

    #[test]
    fn gps_goes_camera_stays() {
        let exif = sample();
        assert!(craft_metadata::read_exif(&exif).gps.is_some());
        let out = exif_without_gps(&exif).unwrap();
        assert_eq!(out.len(), exif.len());
        let m = craft_metadata::read_exif(&out);
        assert_eq!(m.gps, None);
        assert_eq!(m.make.as_deref(), Some("Kniffcam"));
        assert_eq!(m.model.as_deref(), Some("K1"));
        // Without GPS nothing changes.
        assert_eq!(exif_without_gps(&out).unwrap(), out);
    }

    #[test]
    fn malformed_exif_is_refused() {
        assert_eq!(exif_without_gps(b"II*\0\xff\xff\xff\xff"), None);
        assert_eq!(exif_without_gps(b"nonsense"), None);
    }
}
