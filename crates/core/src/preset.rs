//! User-editable presets, stored as TOML in `~/.config/kniff/<tool>.toml`.
//!
//! Every tool defines its own parameter type `P`; this module handles the common parts:
//! identity, display name, menu group, visibility in the service menu and the output rule.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::i18n::Translator;
use crate::output::OutputRule;
use crate::paths;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset<P> {
    /// Stable id used on the command line (`--preset resize-1280`).
    pub id: String,
    /// Menu group id (`resize`, `compress`, …), defined by the tool.
    pub group: String,
    /// Display name. For built-in presets this is an English msgid that gets translated.
    pub name: String,
    /// `true`: `name` is a msgid from the catalog (built-in); `false`: user text, shown as is.
    #[serde(default)]
    pub translate_name: bool,
    /// Icon name from the icon theme (e.g. `transform-scale`); `None` uses the group's icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Shown in the Dolphin service menu.
    #[serde(default = "yes")]
    pub in_menu: bool,
    pub params: P,
    #[serde(default)]
    pub output: OutputRule,
}

fn yes() -> bool {
    true
}

impl<P> Preset<P> {
    pub fn display_name(&self, tr: &Translator) -> String {
        if self.translate_name { tr.tr(&self.name) } else { self.name.clone() }
    }
}

/// How the service menu is laid out in Dolphin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MenuLayout {
    /// One submenu for the whole tool (`Image ▸ …`), tasks separated by lines.
    #[default]
    Single,
    /// One submenu per group (`Resize image ▸ …`).
    Submenus,
    /// All entries directly in the context menu, groups separated by lines. Workaround for
    /// KIO bug 524239 (Plasma 6.7 hides service menus that use `X-KDE-Submenu`).
    Flat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetFile<P> {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub menu_layout: MenuLayout,
    /// Show the menus directly in the context menu instead of under "Actions".
    #[serde(default = "yes")]
    pub top_level: bool,
    pub presets: Vec<Preset<P>>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("invalid preset file {path}: {message}")]
    Parse { path: String, message: String },
    #[error("cannot serialise presets: {0}")]
    Serialise(String),
}

impl<P: Serialize + DeserializeOwned + Clone> PresetFile<P> {
    pub fn new(presets: Vec<Preset<P>>) -> Self {
        PresetFile { version: 1, menu_layout: MenuLayout::default(), top_level: true, presets }
    }

    pub fn path(tool: &str) -> PathBuf {
        paths::config_dir().join(format!("{tool}.toml"))
    }

    /// `true` once the user saved presets (otherwise the packaged service menu is used).
    pub fn is_customised(tool: &str) -> bool {
        Self::path(tool).exists()
    }

    /// Loads the user's presets, or `defaults` when there is no file yet.
    pub fn load_or(tool: &str, defaults: impl FnOnce() -> Self) -> Result<Self, PresetError> {
        let path = Self::path(tool);
        match fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).map_err(|message| PresetError::Parse { path: path.display().to_string(), message }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(defaults()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, tool: &str) -> Result<PathBuf, PresetError> {
        let path = Self::path(tool);
        let text = self.to_toml()?;
        crate::output::write_atomic(&path, text.as_bytes())?;
        Ok(path)
    }

    /// Deletes the user's file so the defaults apply again.
    pub fn reset(tool: &str) -> Result<(), PresetError> {
        match fs::remove_file(Self::path(tool)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn to_toml(&self) -> Result<String, PresetError> {
        toml::to_string_pretty(self).map_err(|e| PresetError::Serialise(e.to_string()))
    }

    pub fn find(&self, id: &str) -> Option<&Preset<P>> {
        self.presets.iter().find(|p| p.id == id)
    }
}
