//! "Show metadata": the readable fields of a photo, grouped into translated sections.
//! Reading and interpreting Exif/IPTC/XMP is done by craft-metadata.

use std::fs;
use std::path::Path;

use craft_image_codecs as codecs;
use craft_metadata as meta;
use kniff_core::i18n::Translator;
use serde::Serialize;

use crate::ImageError;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Section {
    pub title: String,
    /// `(label, value)`, both translated/formatted for display.
    pub rows: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Gps {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ImageInfo {
    pub sections: Vec<Section>,
    pub gps: Option<Gps>,
    /// `true` if the file carries Exif, XMP or IPTC at all.
    pub has_metadata: bool,
}

/// Every msgid used here (for the translation template).
pub(crate) const MSGIDS: &[&str] = &[
    "File",
    "Name",
    "Size",
    "Format",
    "Dimensions",
    "Megapixels",
    "Colour profile",
    "Camera",
    "Lens",
    "Serial number",
    "Software",
    "Recording",
    "Date taken",
    "Exposure time",
    "Aperture",
    "ISO",
    "Focal length",
    "35 mm equivalent",
    "Exposure compensation",
    "Flash",
    "fired",
    "not fired",
    "Location",
    "Coordinates",
    "Altitude",
    "Place",
    "Description",
    "Title",
    "Caption",
    "Keywords",
    "Rating",
    "Rights",
    "Author",
    "Copyright",
    "Usage terms",
    "embedded",
    "This file contains no metadata.",
];

/// Reads `path` and returns its metadata for display.
pub fn image_info(path: &Path, tr: &Translator) -> Result<ImageInfo, ImageError> {
    let bytes = fs::read(path)?;
    let format = codecs::detect(&bytes);

    let mut embedded = meta::embedded(&bytes);
    // Containers craft-metadata does not open itself (HEIF/AVIF): take the blocks from the decoder.
    let mut decoded_size = None;
    if embedded.exif.is_none()
        && embedded.xmp.is_none()
        && matches!(format, Some(codecs::Format::Heif | codecs::Format::Avif))
        && let Ok(img) = codecs::decode(&bytes)
    {
        decoded_size = Some(img.dimensions());
        embedded.exif = img.meta.exif.clone();
        embedded.xmp = img.meta.xmp.clone();
        embedded.icc = img.icc.clone();
    }
    let m = meta::from_embedded(&embedded);
    let has_metadata = embedded.exif.is_some() || embedded.xmp.is_some() || embedded.iptc.is_some();

    let t = |s: &str| tr.tr(s);
    let mut sections = Vec::new();

    // File
    let mut file = Vec::new();
    if let Some(name) = path.file_name() {
        file.push((t("Name"), name.to_string_lossy().into_owned()));
    }
    file.push((t("Size"), human_size(bytes.len() as u64)));
    if let Some(f) = format {
        file.push((t("Format"), format_name(f)));
    }
    if let Some((w, h)) = decoded_size.or_else(|| codecs::probe_size(&bytes).ok()) {
        file.push((t("Dimensions"), format!("{w} × {h} px")));
        file.push((t("Megapixels"), format!("{:.1}", f64::from(w) * f64::from(h) / 1_000_000.0)));
    }
    if embedded.icc.is_some() {
        file.push((t("Colour profile"), t("embedded")));
    }
    sections.push(Section { title: t("File"), rows: file });

    // Camera
    let mut cam = Vec::new();
    push(&mut cam, t("Camera"), camera_name(m.make.as_deref(), m.model.as_deref()));
    push(&mut cam, t("Lens"), camera_name(m.lens_make.as_deref(), m.lens_model.as_deref()));
    push(&mut cam, t("Serial number"), m.serial_number.clone());
    push(&mut cam, t("Software"), m.software.clone());
    sections.push(Section { title: t("Camera"), rows: cam });

    // Recording
    let mut rec = Vec::new();
    push(&mut rec, t("Date taken"), m.capture_time.map(format_date));
    push(&mut rec, t("Exposure time"), m.exposure_time.and_then(meta::format_exposure_time).map(|s| format!("{s} s")));
    push(&mut rec, t("Aperture"), m.f_number.map(|f| format!("f/{}", trim_float(f, 1))));
    push(&mut rec, t("ISO"), m.iso.map(|i| i.to_string()));
    push(&mut rec, t("Focal length"), m.focal_length.map(|f| format!("{} mm", trim_float(f, 1))));
    push(&mut rec, t("35 mm equivalent"), m.focal_length_35mm.map(|f| format!("{} mm", trim_float(f, 0))));
    push(&mut rec, t("Exposure compensation"), m.exposure_bias.filter(|b| *b != 0.0).map(|b| format!("{b:+.1} EV")));
    push(&mut rec, t("Flash"), m.flash.map(|f| if f.fired { t("fired") } else { t("not fired") }));
    sections.push(Section { title: t("Recording"), rows: rec });

    // Location
    let mut loc = Vec::new();
    let gps = m.gps.as_ref().map(|g| Gps { latitude: g.latitude, longitude: g.longitude });
    if let Some(g) = &m.gps {
        loc.push((t("Coordinates"), format_coordinates(g.latitude, g.longitude)));
        push(&mut loc, t("Altitude"), g.altitude.map(|a| format!("{a:.0} m")));
    }
    let place: Vec<&str> =
        [&m.sublocation, &m.city, &m.state, &m.country].into_iter().filter_map(|s| s.as_deref()).filter(|s| !s.is_empty()).collect();
    if !place.is_empty() {
        loc.push((t("Place"), place.join(", ")));
    }
    sections.push(Section { title: t("Location"), rows: loc });

    // Description
    let mut desc = Vec::new();
    push(&mut desc, t("Title"), m.title.clone());
    push(&mut desc, t("Caption"), m.caption.clone());
    if !m.keywords.is_empty() {
        desc.push((t("Keywords"), m.keywords.join(", ")));
    }
    push(&mut desc, t("Rating"), m.rating.filter(|r| *r > 0).map(|r| "★".repeat(usize::try_from(r).unwrap_or(0))));
    sections.push(Section { title: t("Description"), rows: desc });

    // Rights
    let mut rights = Vec::new();
    push(&mut rights, t("Author"), m.artist.clone());
    push(&mut rights, t("Copyright"), m.copyright.clone());
    push(&mut rights, t("Usage terms"), m.usage_terms.clone());
    sections.push(Section { title: t("Rights"), rows: rights });

    sections.retain(|s| !s.rows.is_empty());
    Ok(ImageInfo { sections, gps, has_metadata })
}

fn push(rows: &mut Vec<(String, String)>, label: String, value: Option<String>) {
    // "x-default" is the language tag of an empty XMP alternative, not a value.
    if let Some(v) = value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty() && v != "x-default") {
        rows.push((label, v));
    }
}

/// "Canon EOS R6" instead of "Canon Canon EOS R6".
fn camera_name(make: Option<&str>, model: Option<&str>) -> Option<String> {
    let make = make.map(str::trim).filter(|s| !s.is_empty());
    let model = model.map(str::trim).filter(|s| !s.is_empty());
    match (make, model) {
        (Some(mk), Some(md)) if md.to_lowercase().starts_with(&mk.split_whitespace().next().unwrap_or(mk).to_lowercase()) => {
            Some(md.to_owned())
        }
        (Some(mk), Some(md)) => Some(format!("{mk} {md}")),
        (Some(x), None) | (None, Some(x)) => Some(x.to_owned()),
        (None, None) => None,
    }
}

fn format_date(d: meta::DateTime) -> String {
    match d.precision {
        meta::DatePrecision::Month => format!("{:04}-{:02}", d.year, d.month),
        meta::DatePrecision::Full => format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute, d.second),
        _ => format!("{:04}", d.year),
    }
}

/// 52.5200° N, 13.4050° E
fn format_coordinates(lat: f64, lon: f64) -> String {
    let ns = if lat >= 0.0 { 'N' } else { 'S' };
    let ew = if lon >= 0.0 { 'E' } else { 'W' };
    format!("{:.5}° {ns}, {:.5}° {ew}", lat.abs(), lon.abs())
}

fn trim_float(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s }
}

fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1024.0 {
        format!("{bytes} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.0} kB", b / 1024.0)
    } else {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    }
}

fn format_name(f: codecs::Format) -> String {
    match f {
        codecs::Format::Jpeg => "JPEG".into(),
        codecs::Format::Png => "PNG".into(),
        codecs::Format::WebP => "WebP".into(),
        codecs::Format::Avif => "AVIF".into(),
        codecs::Format::Heif => "HEIF/HEIC".into(),
        codecs::Format::Tiff => "TIFF".into(),
        codecs::Format::Gif => "GIF".into(),
        codecs::Format::Bmp => "BMP".into(),
        other => format!("{other:?}").to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(camera_name(Some("Canon"), Some("Canon EOS R6")), Some("Canon EOS R6".into()));
        assert_eq!(camera_name(Some("OLYMPUS IMAGING CORP."), Some("E-M1")), Some("OLYMPUS IMAGING CORP. E-M1".into()));
        assert_eq!(camera_name(Some("NIKON CORPORATION"), Some("NIKON D750")), Some("NIKON D750".into()));
        assert_eq!(trim_float(2.80, 1), "2.8");
        assert_eq!(trim_float(4.0, 1), "4");
        assert_eq!(format_coordinates(52.52, -13.405), "52.52000° N, 13.40500° W");
    }

    #[test]
    fn plain_png_has_file_section_only() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.png");
        let img = codecs::Image::from_u8(4, 2, codecs::ChannelLayout::Rgb, vec![0; 24]).unwrap();
        let opts = codecs::EncodeOptions { embed_metadata: false, ..Default::default() };
        fs::write(&p, codecs::encode(&img, codecs::Format::Png, &opts).unwrap()).unwrap();
        let info = image_info(&p, &Translator::new("image", None)).unwrap();
        assert!(!info.has_metadata);
        assert_eq!(info.sections.len(), 1);
        assert!(info.sections[0].rows.contains(&("Dimensions".into(), "4 × 2 px".into())));
    }
}
