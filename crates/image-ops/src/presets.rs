//! Built-in presets, menu groups and the service menu of kniff-image.

use kniff_core::output::OutputRule;
use kniff_core::preset::Preset;
use kniff_core::servicemenu::{Label, MenuEntry, MenuGroup, ServiceMenu};

use crate::params::{ImageParams, OutFormat, ResizeMode, Transform};
use crate::{ImagePreset, ImagePresetFile, TOOL};

/// A task group: a section of the "Image" submenu (or its own submenu, see `MenuLayout`).
#[derive(Debug, Clone, Copy)]
pub struct Group {
    pub id: &'static str,
    /// English msgid of the group title (settings dialog, per-group submenus).
    pub title: &'static str,
    pub icon: &'static str,
    /// `(msgid, icon)` of the group's "custom" entry, which asks for the options.
    pub custom: Option<(&'static str, &'static str)>,
}

pub const GROUPS: &[Group] = &[
    Group { id: "resize", title: "Resize image", icon: "transform-scale", custom: Some(("Resize…", "document-edit")) },
    Group { id: "optimize", title: "Optimise image", icon: "archive-insert", custom: Some(("Optimise…", "document-edit")) },
    Group { id: "convert", title: "Convert image", icon: "document-export", custom: Some(("Convert to…", "document-edit")) },
    Group { id: "rotate", title: "Rotate image", icon: "object-rotate-right", custom: None },
    Group { id: "metadata", title: "Image metadata", icon: "exifinfo", custom: None },
];

/// Title of the single submenu (default layout).
pub const MENU_TITLE: &str = "Image tools";
/// Menu entry that opens the metadata viewer.
pub const SHOW_METADATA: &str = "Show metadata";
/// The tool's own icon.
pub const APP_ICON: &str = "de.colorcube.kniff.image";

/// Formats kniff-image can read (for `MimeType=`).
pub fn mime_types() -> Vec<String> {
    [
        "image/jpeg",
        "image/png",
        "image/webp",
        "image/avif",
        "image/heif",
        "image/heic",
        "image/tiff",
        "image/bmp",
        "image/gif",
        "image/x-tga",
        "image/x-portable-anymap",
        "image/x-portable-bitmap",
        "image/x-portable-graymap",
        "image/x-portable-pixmap",
        "image/qoi",
        "image/x-qoi",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn preset(id: &str, group: &str, name: &str, icon: &str, params: ImageParams, suffix: &str) -> ImagePreset {
    Preset {
        id: id.into(),
        group: group.into(),
        name: name.into(),
        translate_name: true,
        icon: Some(icon.into()),
        in_menu: true,
        params,
        output: OutputRule::suffix(suffix),
    }
}

fn long_edge(px: u32) -> ImageParams {
    ImageParams { resize: Some(ResizeMode::LongEdge { px }), ..ImageParams::default() }
}

/// Which metadata a purpose preset keeps.
enum Meta {
    None,
    NoLocation,
    All,
}

fn purpose(px: u32, format: OutFormat, quality: u8, meta: Meta) -> ImageParams {
    ImageParams {
        resize: Some(ResizeMode::LongEdge { px }),
        format,
        quality: Some(quality),
        progressive: true,
        strip_metadata: matches!(meta, Meta::None),
        remove_gps: matches!(meta, Meta::NoLocation),
        ..ImageParams::default()
    }
}

fn format(f: OutFormat, q: Option<u8>) -> ImageParams {
    ImageParams { format: f, quality: q, ..ImageParams::default() }
}

fn turn(t: Transform) -> ImageParams {
    ImageParams { transform: Some(t), ..ImageParams::default() }
}

pub fn default_presets() -> ImagePresetFile {
    let p = vec![
        // Resize
        preset("resize-800", "resize", "Resize to 800 px", "transform-scale", long_edge(800), "_800"),
        preset("resize-1280", "resize", "Resize to 1280 px", "transform-scale", long_edge(1280), "_1280"),
        preset("resize-1920", "resize", "Resize to 1920 px", "transform-scale", long_edge(1920), "_1920"),
        preset(
            "resize-50",
            "resize",
            "Resize to 50 %",
            "zoom-out",
            ImageParams { resize: Some(ResizeMode::Percent { percent: 50 }), ..ImageParams::default() },
            "_50",
        ),
        preset(
            "resize-social",
            "resize",
            "Resize for social media (1200 × 630)",
            "view-preview",
            ImageParams { resize: Some(ResizeMode::Cover { width: 1200, height: 630 }), ..ImageParams::default() },
            "_1200x630",
        ),
        // Optimise for a purpose: size, format, quality and metadata together.
        preset(
            "optimize-email",
            "optimize",
            "Optimise for e-mail",
            "mail-attachment",
            purpose(1600, OutFormat::Auto, 80, Meta::None),
            "_email",
        ),
        preset(
            "optimize-share",
            "optimize",
            "Optimise for sharing",
            "document-send",
            purpose(2048, OutFormat::Auto, 82, Meta::None),
            "_share",
        ),
        preset("optimize-web", "optimize", "Optimise for websites", "globe", purpose(1920, OutFormat::Webp, 80, Meta::None), "_web"),
        preset(
            "optimize-gallery",
            "optimize",
            "Optimise for online galleries",
            "camera-photo",
            purpose(2560, OutFormat::Auto, 88, Meta::All),
            "_gallery",
        ),
        preset(
            "optimize-gallery-private",
            "optimize",
            "Optimise for online galleries (without location)",
            "camera-photo",
            purpose(2560, OutFormat::Auto, 88, Meta::NoLocation),
            "_gallery_nogps",
        ),
        preset(
            "optimize-lossless",
            "optimize",
            "Shrink losslessly",
            "archive-insert",
            ImageParams { lossless: true, strip_metadata: true, ..ImageParams::default() },
            "_small",
        ),
        // Convert
        preset("convert-jpeg", "convert", "Convert to JPEG", "image-jpeg", format(OutFormat::Jpeg, None), ""),
        preset("convert-png", "convert", "Convert to PNG", "image-png", format(OutFormat::Png, None), ""),
        preset("convert-webp", "convert", "Convert to WebP", "image-x-generic", format(OutFormat::Webp, Some(85)), ""),
        preset("convert-avif", "convert", "Convert to AVIF", "image-x-generic", format(OutFormat::Avif, Some(70)), ""),
        // Rotate
        preset("rotate-90", "rotate", "Rotate 90° clockwise", "object-rotate-right", turn(Transform::Rotate90), "_rotated"),
        preset("rotate-270", "rotate", "Rotate 90° counter-clockwise", "object-rotate-left", turn(Transform::Rotate270), "_rotated"),
        preset("rotate-180", "rotate", "Rotate 180°", "transform-rotate", turn(Transform::Rotate180), "_rotated"),
        preset("flip-h", "rotate", "Mirror horizontally", "object-flip-horizontal", turn(Transform::FlipHorizontal), "_mirrored"),
        preset("flip-v", "rotate", "Mirror vertically", "object-flip-vertical", turn(Transform::FlipVertical), "_mirrored"),
        preset("rotate-auto", "rotate", "Straighten using Exif orientation", "rotation-allowed", turn(Transform::Auto), "_upright"),
        // Metadata
        preset(
            "strip-all",
            "metadata",
            "Remove all metadata",
            "edit-clear-all",
            ImageParams { strip_metadata: true, ..ImageParams::default() },
            "_clean",
        ),
    ];
    ImagePresetFile::new(p)
}

/// The Dolphin service menu for `presets`. `executable` is the GUI binary (`kniff-image`).
pub fn service_menu(presets: &ImagePresetFile, executable: &str) -> ServiceMenu {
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
            // Viewing needs no preset, so it is always there.
            if g.id == "metadata" {
                entries.insert(
                    0,
                    MenuEntry {
                        id: "show-metadata".into(),
                        label: Label::Msgid(SHOW_METADATA.into()),
                        icon: Some("exifinfo".into()),
                        args: vec!["--show-metadata".into()],
                    },
                );
            }
            // A group the user emptied disappears completely, including its "custom" entry.
            if let Some((label, icon)) = g.custom.filter(|_| !entries.is_empty()) {
                entries.push(MenuEntry {
                    id: format!("{}-custom", g.id),
                    label: Label::Msgid(label.into()),
                    icon: Some(icon.into()),
                    args: vec!["--custom".into(), g.id.into()],
                });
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

/// Desktop action ids allow letters, digits and `-`; preset ids are user-editable.
fn action_id(preset_id: &str) -> String {
    let id: String = preset_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    format!("p-{id}")
}

/// Every msgid used on the Rust side (for `po/image/kniff-image.pot`).
pub fn msgids() -> Vec<String> {
    let mut ids: Vec<String> = vec![MENU_TITLE.to_owned()];
    ids.extend(GROUPS.iter().map(|g| g.title.to_owned()));
    ids.extend(default_presets().presets.into_iter().map(|p| p.name));
    ids.extend(GROUPS.iter().filter_map(|g| g.custom).map(|(label, _)| label.to_owned()));
    ids.push(SHOW_METADATA.into());
    ids.extend(crate::info::MSGIDS.iter().map(|s| (*s).to_owned()));
    ids.push("Settings…".into());
    ids.push(crate::SKIPPED_NOT_SMALLER.into());
    ids.push(crate::SKIPPED_LOSSLESS_FORMAT.into());
    ids
}
