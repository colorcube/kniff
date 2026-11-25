//! Built-in presets, groups and the service menu of kniff-pdf.

use kniff_core::output::OutputRule;
use kniff_core::preset::Preset;
use kniff_core::servicemenu::{Label, MenuEntry, MenuGroup, ServiceMenu};

use crate::params::{Action, CompressPreset, ImageFormat, PdfParams, ScanMode};
use crate::{PdfPreset, PdfPresetFile, TOOL};

/// A task group: a section of the "PDF tools" submenu.
#[derive(Debug, Clone, Copy)]
pub struct Group {
    pub id: &'static str,
    /// English msgid of the group title (settings dialog, per-group submenus).
    pub title: &'static str,
    pub icon: &'static str,
}

pub const GROUPS: &[Group] = &[
    Group { id: "pages", title: "Merge and split", icon: "merge" },
    Group { id: "rotate", title: "Rotate pages", icon: "object-rotate-right" },
    Group { id: "compress", title: "Compress PDF", icon: "archive-insert" },
    Group { id: "export", title: "Export from PDF", icon: "document-export" },
];

/// Title of the single submenu (default layout).
pub const MENU_TITLE: &str = "PDF tools";
/// The tool's own icon.
pub const APP_ICON: &str = "de.colorcube.kniff.pdf";

/// Menu entries that are not presets (they open a dialog).
const MERGE_DIALOG: &str = "Merge…";
const EXTRACT_PAGES: &str = "Extract pages…";
const COMPRESS_CUSTOM: &str = "Compress…";

pub fn mime_types() -> Vec<String> {
    vec!["application/pdf".to_owned()]
}

fn preset(id: &str, group: &str, name: &str, icon: &str, action: Action, suffix: &str) -> PdfPreset {
    Preset {
        id: id.into(),
        group: group.into(),
        name: name.into(),
        translate_name: true,
        icon: Some(icon.into()),
        in_menu: true,
        params: PdfParams { action },
        output: OutputRule::suffix(suffix),
    }
}

fn scan(dpi: u32, mode: ScanMode) -> Action {
    Action::Scan { dpi, mode }
}

pub fn default_presets() -> PdfPresetFile {
    let mut extract = preset("extract-pages", "pages", "Extract pages", "edit-cut", Action::ExtractPages { pages: "1".into() }, "_pages");
    // Reached through "Extract pages…", which asks for the pages.
    extract.in_menu = false;
    let p = vec![
        preset("merge", "pages", "Merge into one PDF", "merge", Action::Merge { keep_order: false }, "_merged"),
        preset("split", "pages", "Split into single pages", "split", Action::Split { every: 1 }, "_page"),
        extract,
        preset("rotate-right", "rotate", "Rotate 90° clockwise", "object-rotate-right", Action::Rotate { degrees: 90 }, "_rotated"),
        preset("rotate-left", "rotate", "Rotate 90° counter-clockwise", "object-rotate-left", Action::Rotate { degrees: -90 }, "_rotated"),
        preset("rotate-180", "rotate", "Rotate 180°", "transform-rotate", Action::Rotate { degrees: 180 }, "_rotated"),
        preset(
            "compress",
            "compress",
            "Compress (images 150 dpi)",
            "archive-insert",
            Action::Compress { preset: CompressPreset::Standard },
            "_small",
        ),
        preset(
            "compress-screen",
            "compress",
            "Compress for screen (images 96 dpi)",
            "view-preview",
            Action::Compress { preset: CompressPreset::Mobile },
            "_screen",
        ),
        preset(
            "scan-bw",
            "compress",
            "Compress scans: black and white (300 dpi)",
            "document-scan",
            scan(300, ScanMode::Colors { colors: 2 }),
            "_bw",
        ),
        preset(
            "scan-8",
            "compress",
            "Compress scans: 8 colours (200 dpi)",
            "document-scan",
            scan(200, ScanMode::Colors { colors: 8 }),
            "_8c",
        ),
        preset(
            "scan-jpeg",
            "compress",
            "Compress scans: JPEG (150 dpi)",
            "document-scan",
            scan(150, ScanMode::Jpeg { quality: 50 }),
            "_scan",
        ),
        preset(
            "to-png",
            "export",
            "Pages as PNG images (150 dpi)",
            "image-png",
            Action::ToImages { format: ImageFormat::Png, dpi: 150 },
            "_page",
        ),
        preset(
            "to-jpeg",
            "export",
            "Pages as JPEG images (150 dpi)",
            "image-jpeg",
            Action::ToImages { format: ImageFormat::Jpeg, dpi: 150 },
            "_page",
        ),
        preset("extract-images", "export", "Extract images", "insert-image", Action::ExtractImages, "_image"),
        preset("extract-text", "export", "Extract text", "text-plain", Action::ExtractText, ""),
    ];
    PdfPresetFile::new(p)
}

/// The Dolphin service menu for `presets`. `executable` is the GUI binary (`kniff-pdf`).
pub fn service_menu(presets: &PdfPresetFile, executable: &str) -> ServiceMenu {
    let fixed = |id: &str, label: &str, icon: &str, args: &[&str]| MenuEntry {
        id: id.into(),
        label: Label::Msgid(label.into()),
        icon: Some(icon.into()),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    };
    let groups = GROUPS
        .iter()
        .map(|g| {
            let mut entries: Vec<MenuEntry> = presets
                .presets
                .iter()
                .filter(|p| p.group == g.id && p.in_menu)
                .map(|p| MenuEntry {
                    id: action_id(&p.id),
                    label: if p.translate_name { Label::Msgid(p.name.clone()) } else { Label::Literal(p.name.clone()) },
                    icon: Some(p.icon.clone().unwrap_or_else(|| g.icon.to_owned())),
                    args: vec!["--preset".into(), p.id.clone()],
                })
                .collect();
            match g.id {
                "pages" => {
                    // After "Merge": choose the order first.
                    let at = entries.iter().position(|e| e.id == "p-merge").map_or(0, |i| i + 1);
                    entries.insert(at, fixed("merge-dialog", MERGE_DIALOG, "merge", &["--merge-dialog"]));
                    entries.push(fixed("extract-pages", EXTRACT_PAGES, "edit-cut", &["--custom", "extract-pages"]));
                }
                "compress" if !entries.is_empty() => {
                    entries.push(fixed("compress-custom", COMPRESS_CUSTOM, "document-edit", &["--custom", "compress"]))
                }
                _ => {}
            }
            MenuGroup { id: g.id.into(), title: Label::Msgid(g.title.into()), icon: g.icon.into(), entries }
        })
        .collect();
    ServiceMenu {
        tool: TOOL.into(),
        title: Label::Msgid(MENU_TITLE.into()),
        icon: APP_ICON.into(),
        executable: executable.into(),
        mime_types: mime_types(),
        layout: presets.menu_layout,
        top_level: presets.top_level,
        groups,
        settings: MenuEntry {
            id: "settings".into(),
            label: Label::Msgid("Settings…".into()),
            icon: Some("configure".into()),
            args: vec!["--settings".into()],
        },
    }
}

fn action_id(preset_id: &str) -> String {
    let id: String = preset_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    format!("p-{id}")
}

/// Every msgid used on the Rust side (for `po/pdf/kniff-pdf.pot`).
pub fn msgids() -> Vec<String> {
    let mut ids: Vec<String> = vec![MENU_TITLE.to_owned()];
    ids.extend(GROUPS.iter().map(|g| g.title.to_owned()));
    ids.extend(default_presets().presets.into_iter().map(|p| p.name));
    ids.extend([MERGE_DIALOG, EXTRACT_PAGES, COMPRESS_CUSTOM, "Settings…"].map(str::to_owned));
    ids.extend(
        [
            crate::SKIPPED_NOT_SMALLER,
            crate::SKIPPED_NO_SCANS,
            crate::SKIPPED_NO_IMAGES,
            crate::SKIPPED_NO_TEXT,
            crate::MSG_ENCRYPTED,
            crate::MSG_NEED_TWO,
        ]
        .map(str::to_owned),
    );
    ids
}
