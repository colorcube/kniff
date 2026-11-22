//! Embeds every `po/<domain>/<lang>.po` of the repository into the binary, so the CLI, the GUI
//! and the service menu generator share one translation catalog without runtime files.

use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let po_root = Path::new(&manifest).join("../../po");
    println!("cargo:rerun-if-changed={}", po_root.display());

    let mut entries: Vec<(String, String, String)> = Vec::new();
    if let Ok(domains) = fs::read_dir(&po_root) {
        for domain in domains.flatten() {
            let dpath = domain.path();
            if !dpath.is_dir() {
                continue;
            }
            println!("cargo:rerun-if-changed={}", dpath.display());
            let dname = domain.file_name().to_string_lossy().into_owned();
            if let Ok(files) = fs::read_dir(&dpath) {
                for f in files.flatten() {
                    let p = f.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("po") {
                        continue;
                    }
                    println!("cargo:rerun-if-changed={}", p.display());
                    let lang = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let abs = fs::canonicalize(&p).unwrap_or(p);
                    entries.push((dname.clone(), lang, abs.display().to_string()));
                }
            }
        }
    }
    entries.sort();

    let mut out = String::from("pub(crate) static EMBEDDED_CATALOGS: &[(&str, &str, &str)] = &[\n");
    for (d, l, p) in &entries {
        let _ = writeln!(out, "    ({d:?}, {l:?}, include_str!({p:?})),");
    }
    out.push_str("];\n");
    let out_dir = env::var("OUT_DIR").unwrap_or_default();
    let _ = fs::write(Path::new(&out_dir).join("catalogs.rs"), out);
}
