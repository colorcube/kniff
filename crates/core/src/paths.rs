//! XDG locations used by kniff.

use std::env;
use std::path::PathBuf;

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match env::var_os(var) {
        Some(v) if !v.is_empty() && PathBuf::from(&v).is_absolute() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

/// `~/.config/kniff`
pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("kniff")
}

/// `~/.local/share/kio/servicemenus` — user service menus. A file here shadows a system file
/// with the same name (KIO deduplicates service menus by file name, user dirs first).
pub fn user_servicemenu_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("kio/servicemenus")
}
