#![allow(clippy::cloned_ref_to_slice_refs)]

use std::fs;
use std::path::{Path, PathBuf};

use craft_image_codecs as codecs;
use kniff_core::job::{Done, Silent, run_batch_sequential};

use super::*;

const A4: (f64, f64) = (595.0, 842.0);

fn write_doc(dir: &Path, name: &str, doc: &Document) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, to_bytes(doc).unwrap()).unwrap();
    p
}

fn blank(dir: &Path, name: &str, pages: usize) -> PathBuf {
    write_doc(dir, name, &pdfcraft_create::blank(A4.0, A4.1, pages).unwrap())
}

fn text_pdf(dir: &Path, name: &str, text: &str) -> PathBuf {
    write_doc(dir, name, &pdfcraft_create::from_text("t", text, A4, 12.0).unwrap())
}

/// An A4 "scan" at 300 dpi: white paper with dark bars (text lines) and a light grey stain.
fn scan_pdf(dir: &Path, name: &str) -> PathBuf {
    let (w, h) = (2480u32, 3508u32);
    let mut rgb = vec![250u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            let line = (y / 40) % 3 == 0 && (200..2280).contains(&x) && (y % 40) < 18;
            let noise = ((x * 7 + y * 13) % 17) as u8;
            let v = if line {
                30 + noise
            } else if (1500..1900).contains(&y) && x < 600 {
                200 + noise
            } else {
                245 + noise / 4
            };
            rgb[i..i + 3].copy_from_slice(&[v, v, v.saturating_sub(5)]);
        }
    }
    let img = codecs::Image::from_u8(w, h, codecs::ChannelLayout::Rgb, rgb).unwrap();
    let png = codecs::encode(&img, codecs::Format::Png, &codecs::EncodeOptions::default()).unwrap();
    let doc =
        pdfcraft_create::from_images_with_resolution(&[("scan.png".into(), png)], pdfcraft_create::ImageResolution::Dpi(300.0)).unwrap();
    write_doc(dir, name, &doc)
}

fn run(files: &[PathBuf], action: Action, suffix: &str) -> Result<Done, String> {
    let params = PdfParams { action };
    let rule = OutputRule::suffix(suffix);
    let first = vec![files[0].clone()];
    let mut report = run_batch_sequential(&first, &Silent, |p, ctx| {
        if matches!(params.action, Action::Merge { .. }) { merge(files, &rule, ctx) } else { process(p, &params, &rule, ctx) }
            .map_err(|e| e.to_string())
    });
    report.outcomes.pop().map(|o| o.result).unwrap_or(Err("no outcome".into()))
}

fn pages_of(p: &Path) -> usize {
    page_count(&open(p).unwrap()).unwrap()
}

#[test]
fn merge_split_extract_rotate() {
    let dir = tempfile::tempdir().unwrap();
    let a = blank(dir.path(), "a.pdf", 2);
    let b = blank(dir.path(), "b.pdf", 3);

    let Done::Written(merged) = run(&[a.clone(), b.clone()], Action::Merge { keep_order: true }, "_merged").unwrap() else { panic!() };
    assert_eq!(merged.file_name().unwrap(), "a_merged.pdf");
    assert_eq!(pages_of(&merged), 5);

    let Done::WrittenMany(parts) = run(&[merged.clone()], Action::Split { every: 1 }, "_p").unwrap() else { panic!() };
    assert_eq!(parts.len(), 5);
    assert_eq!(parts[0].file_name().unwrap(), "a_merged_p-01.pdf");
    assert!(parts.iter().all(|p| pages_of(p) == 1));

    let Done::Written(ex) = run(&[merged.clone()], Action::ExtractPages { pages: "2-3, last".into() }, "_x").unwrap() else { panic!() };
    assert_eq!(pages_of(&ex), 3);

    let Done::Written(rot) = run(&[a.clone()], Action::Rotate { degrees: 90 }, "_r").unwrap() else { panic!() };
    assert_eq!(pdfcraft_organize::page_rotations(&open(&rot).unwrap()).unwrap(), vec![90, 90]);

    assert_eq!(run(&[a], Action::Merge { keep_order: true }, "_m").unwrap_err(), MSG_NEED_TWO);
}

#[test]
fn scan_compression_reduces_to_few_colours() {
    let dir = tempfile::tempdir().unwrap();
    let scan = scan_pdf(dir.path(), "scan.pdf");
    let before = fs::metadata(&scan).unwrap().len();

    for (mode, dpi, bits) in
        [(ScanMode::Colors { colors: 2 }, 150, 1), (ScanMode::Colors { colors: 4 }, 150, 2), (ScanMode::Colors { colors: 8 }, 100, 4)]
    {
        let Done::Written(out) = run(&[scan.clone()], Action::Scan { dpi, mode }, &format!("_{bits}")).unwrap() else { panic!("skipped") };
        let after = fs::metadata(&out).unwrap().len();
        assert!(after < before / 2, "{mode:?}: {before} → {after}");
        // The page picture is now indexed with `bits` bits and the target resolution.
        let doc = open(&out).unwrap();
        let images = scan::tests_page_images(&doc);
        assert_eq!(images.len(), 1);
        let (w, bpc, indexed) = images[0];
        assert_eq!(bpc, bits);
        assert!(indexed);
        assert!((i64::from(dpi) * 595 / 72 - w).abs() <= 2, "width {w}");
    }

    let Done::Written(jpeg) = run(&[scan.clone()], Action::Scan { dpi: 150, mode: ScanMode::Jpeg { quality: 50 } }, "_j").unwrap() else {
        panic!()
    };
    assert!(fs::metadata(&jpeg).unwrap().len() < before);
}

#[test]
fn scan_compression_leaves_text_pages_alone() {
    let dir = tempfile::tempdir().unwrap();
    let text = text_pdf(dir.path(), "text.pdf", "Hello kniff");
    let r = run(&[text], Action::Scan { dpi: 150, mode: ScanMode::Colors { colors: 2 } }, "_s").unwrap();
    assert_eq!(r, Done::Skipped(SKIPPED_NO_SCANS.into()));
}

#[test]
fn export_text_and_pages() {
    let dir = tempfile::tempdir().unwrap();
    let text = text_pdf(dir.path(), "doc.pdf", "Hello kniff\nSecond line");
    let Done::Written(txt) = run(&[text.clone()], Action::ExtractText, "").unwrap() else { panic!() };
    let s = fs::read_to_string(&txt).unwrap();
    assert!(s.contains("Hello kniff") && s.contains("Second line"), "{s}");

    let Done::WrittenMany(pngs) = run(&[text.clone()], Action::ToImages { format: ImageFormat::Png, dpi: 72 }, "_page").unwrap() else {
        panic!()
    };
    assert_eq!(pngs.len(), 1);
    let img = codecs::decode(&fs::read(&pngs[0]).unwrap()).unwrap();
    assert_eq!(img.dimensions(), (595, 842));

    let blank_doc = blank(dir.path(), "blank.pdf", 1);
    assert_eq!(run(&[blank_doc.clone()], Action::ExtractImages, "_i").unwrap(), Done::Skipped(SKIPPED_NO_IMAGES.into()));
    assert_eq!(run(&[blank_doc], Action::ExtractText, "").unwrap(), Done::Skipped(SKIPPED_NO_TEXT.into()));

    let scan = scan_pdf(dir.path(), "scan.pdf");
    let Done::WrittenMany(images) = run(&[scan], Action::ExtractImages, "_img").unwrap() else { panic!() };
    assert_eq!(images.len(), 1);
}

#[test]
fn natural_order_for_merging() {
    let mut v: Vec<PathBuf> = ["Teil 10.pdf", "teil 2.pdf", "Teil 1.pdf", "Anhang.pdf"].iter().map(PathBuf::from).collect();
    natural_sort(&mut v);
    let names: Vec<_> = v.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["Anhang.pdf", "Teil 1.pdf", "teil 2.pdf", "Teil 10.pdf"]);
}

#[test]
fn presets_roundtrip_and_menu() {
    let presets = default_presets();
    assert_eq!(PdfPresetFile::from_toml(&presets.to_toml().unwrap()).unwrap(), presets);
    let main = &service_menu(&presets, "kniff-pdf").render()[0].1;
    assert!(main.contains("X-KDE-Submenu=PDF tools\n"));
    assert!(main.contains("Exec=kniff-pdf --merge-dialog %F"));
    assert!(main.contains("Exec=kniff-pdf --custom extract-pages %F"));
    assert!(main.contains("MimeType=application/pdf;"));
    // "Merge…" comes right after "Merge into one PDF".
    let merge = main.find("Name=Merge into one PDF").unwrap();
    let dialog = main.find("Name=Merge…").unwrap();
    let split = main.find("Name=Split into single pages").unwrap();
    assert!(merge < dialog && dialog < split);
}
