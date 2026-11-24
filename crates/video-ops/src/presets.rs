//! Built-in presets, groups and the service menu of kniff-video.

use kniff_core::output::OutputRule;
use kniff_core::preset::Preset;
use kniff_core::servicemenu::{Label, MenuEntry, MenuGroup, ServiceMenu};

use crate::params::{Codec, Level, Mode, VideoParams};
use crate::{TOOL, VideoPreset, VideoPresetFile};

/// A task group: a section of the "Video tools" submenu.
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
    Group { id: "compress", title: "Compress video", icon: "video-x-generic", custom: Some(("Compress…", "document-edit")) },
    Group { id: "convert", title: "Convert video", icon: "document-export", custom: None },
    Group { id: "audio", title: "Audio track", icon: "audio-x-generic", custom: None },
];

/// Title of the single submenu (default layout).
pub const MENU_TITLE: &str = "Video tools";
/// The tool's own icon.
pub const APP_ICON: &str = "de.colorcube.kniff.video";

/// Formats offered in the context menu (`MimeType=`).
pub fn mime_types() -> Vec<String> {
    [
        "video/mp4",
        "video/quicktime",
        "video/x-matroska",
        "video/webm",
        "video/x-msvideo",
        "video/mpeg",
        "video/mp2t",
        "video/3gpp",
        "video/3gpp2",
        "video/x-m4v",
        "video/ogg",
        "video/x-ms-wmv",
        "video/x-flv",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn preset(id: &str, group: &str, name: &str, icon: &str, params: VideoParams, suffix: &str) -> VideoPreset {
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

pub fn default_presets() -> VideoPresetFile {
    let p = vec![
        preset(
            "share",
            "compress",
            "Compress for sharing (720p, small)",
            "document-send",
            VideoParams {
                mode: Mode::Quality { level: Level::Small },
                max_size: Some(720),
                max_fps: Some(30),
                audio_kbps: 96,
                ..VideoParams::default()
            },
            "_share",
        ),
        preset(
            "balanced",
            "compress",
            "Compress, good quality (1080p)",
            "video-x-generic",
            VideoParams { mode: Mode::Quality { level: Level::Medium }, max_size: Some(1080), ..VideoParams::default() },
            "_1080p",
        ),
        preset(
            "size-25",
            "compress",
            "Compress to 25 MB",
            "mail-attachment",
            VideoParams {
                mode: Mode::TargetSize { megabytes: 25.0 },
                max_size: Some(720),
                max_fps: Some(30),
                audio_kbps: 96,
                ..VideoParams::default()
            },
            "_25MB",
        ),
        preset(
            "size-10",
            "compress",
            "Compress to 10 MB",
            "smartphone",
            VideoParams {
                mode: Mode::TargetSize { megabytes: 10.0 },
                max_size: Some(720),
                max_fps: Some(30),
                audio_kbps: 64,
                ..VideoParams::default()
            },
            "_10MB",
        ),
        preset(
            "hevc",
            "compress",
            "Compress with H.265 (1080p, half the size)",
            "video-mp4",
            VideoParams {
                mode: Mode::Quality { level: Level::Medium },
                max_size: Some(1080),
                codec: Codec::H265,
                ..VideoParams::default()
            },
            "_h265",
        ),
        preset(
            "to-mp4",
            "convert",
            "Convert to MP4 (plays everywhere)",
            "video-mp4",
            VideoParams { mode: Mode::Quality { level: Level::High }, ..VideoParams::default() },
            "",
        ),
        preset(
            "remove-audio",
            "audio",
            "Remove audio",
            "audio-volume-muted",
            VideoParams { mode: Mode::RemoveAudio, ..VideoParams::default() },
            "_noaudio",
        ),
        preset(
            "extract-audio",
            "audio",
            "Extract audio",
            "audio-x-generic",
            VideoParams { mode: Mode::ExtractAudio, ..VideoParams::default() },
            "",
        ),
    ];
    VideoPresetFile::new(p)
}

/// The Dolphin service menu for `presets`. `executable` is the GUI binary (`kniff-video`).
pub fn service_menu(presets: &VideoPresetFile, executable: &str) -> ServiceMenu {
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

fn action_id(preset_id: &str) -> String {
    let id: String = preset_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    format!("p-{id}")
}

/// Every msgid used on the Rust side (for `po/video/kniff-video.pot`).
pub fn msgids() -> Vec<String> {
    let mut ids: Vec<String> = vec![MENU_TITLE.to_owned()];
    ids.extend(GROUPS.iter().map(|g| g.title.to_owned()));
    ids.extend(default_presets().presets.into_iter().map(|p| p.name));
    ids.extend(GROUPS.iter().filter_map(|g| g.custom).map(|(label, _)| label.to_owned()));
    ids.push("Settings…".into());
    ids.extend(
        [
            crate::SKIPPED_NOT_SMALLER,
            crate::SKIPPED_ALREADY_SMALL,
            crate::MSG_NO_AUDIO,
            crate::MSG_TARGET_TOO_SMALL,
            crate::MSG_FFMPEG_MISSING,
            crate::MSG_NO_ENCODER,
        ]
        .map(str::to_owned),
    );
    ids
}
