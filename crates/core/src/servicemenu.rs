//! Generates the Dolphin service menu files from the presets.
//!
//! How KIO treats service menus (kfileitemactions.cpp), which shapes this generator:
//! * a `.desktop` file has at most one submenu (`X-KDE-Submenu`); submenus cannot be nested,
//! * between two `_SEPARATOR_`s KIO sorts the actions by their *action id*, not by file order,
//!   so ids get a running number (`03-resize-1280`) to keep our order,
//! * the submenu shows the icon of its first action,
//! * one file per file name wins, user directories first.
//!
//! The set of file names never depends on the layout: `kniff-<tool>.desktop` plus one file per
//! group, unused ones written with an empty `Actions=`. That way the user's files in
//! `~/.local/share/kio/servicemenus/` always shadow every packaged file of the tool.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::i18n::{Translator, languages};
use crate::preset::MenuLayout;

/// Text that is either a catalog msgid (translated into every language) or user text.
#[derive(Debug, Clone)]
pub enum Label {
    Msgid(String),
    Literal(String),
}

#[derive(Debug, Clone)]
pub struct MenuEntry {
    /// Action id (letters, digits, `-`); a running number is prepended when rendering.
    pub id: String,
    pub label: Label,
    pub icon: Option<String>,
    /// Arguments after the executable; `%F` is appended.
    pub args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct MenuGroup {
    pub id: String,
    pub title: Label,
    pub icon: String,
    /// The group's entries in menu order.
    pub entries: Vec<MenuEntry>,
}

#[derive(Debug, Clone)]
pub struct ServiceMenu {
    /// Translation domain and file prefix, e.g. `image` → `kniff-image.desktop`.
    pub tool: String,
    /// Title of the one submenu in [`MenuLayout::Single`] (e.g. "Image").
    pub title: Label,
    pub icon: String,
    pub executable: String,
    pub mime_types: Vec<String>,
    pub layout: MenuLayout,
    pub top_level: bool,
    pub groups: Vec<MenuGroup>,
    /// Last entry ("Settings…"). With per-group submenus it is repeated in every submenu, with
    /// the group id appended to its arguments.
    pub settings: MenuEntry,
}

/// Bumped whenever the generated format changes; stale user files get regenerated.
pub const GENERATOR_VERSION: u32 = 2;

struct Localizer {
    en: Translator,
    langs: Vec<(String, Translator)>,
}

impl Localizer {
    fn new(tool: &str) -> Self {
        let langs = languages(tool).into_iter().filter(|l| l != "en").map(|l| (l.clone(), Translator::new(tool, Some(&l)))).collect();
        Localizer { en: Translator::new(tool, None), langs }
    }

    fn write(&self, key: &str, label: &Label, out: &mut String) {
        match label {
            Label::Literal(s) => out.push_str(&format!("{key}={}\n", escape(s))),
            Label::Msgid(id) => {
                out.push_str(&format!("{key}={}\n", escape(&self.en.tr(id))));
                for (lang, tr) in &self.langs {
                    let t = tr.tr(id);
                    if t != *id {
                        out.push_str(&format!("{key}[{lang}]={}\n", escape(&t)));
                    }
                }
            }
        }
    }
}

impl ServiceMenu {
    pub fn main_file_name(&self) -> String {
        format!("kniff-{}.desktop", self.tool)
    }

    pub fn group_file_name(&self, group: &MenuGroup) -> String {
        format!("kniff-{}-{}.desktop", self.tool, group.id)
    }

    fn all_file_names(&self) -> Vec<String> {
        std::iter::once(self.main_file_name()).chain(self.groups.iter().map(|g| self.group_file_name(g))).collect()
    }

    /// `(file name, content)` for every file of the tool.
    pub fn render(&self) -> Vec<(String, String)> {
        let loc = Localizer::new(&self.tool);
        let empty = |name: &Label, icon: &str| self.file(&loc, name, None, icon, &[]);
        let mut files = Vec::new();
        match self.layout {
            MenuLayout::Single | MenuLayout::Flat => {
                let mut sections: Vec<Vec<MenuEntry>> = self.groups.iter().map(|g| g.entries.clone()).collect();
                sections.push(vec![self.settings.clone()]);
                let submenu = (self.layout == MenuLayout::Single).then_some(&self.title);
                files.push((self.main_file_name(), self.file(&loc, &self.title, submenu, &self.icon, &sections)));
                for g in &self.groups {
                    files.push((self.group_file_name(g), empty(&g.title, &g.icon)));
                }
            }
            MenuLayout::Submenus => {
                files.push((self.main_file_name(), empty(&self.title, &self.icon)));
                for g in &self.groups {
                    let mut settings = self.settings.clone();
                    settings.args.push(g.id.clone());
                    let sections = if g.entries.is_empty() { vec![] } else { vec![g.entries.clone(), vec![settings]] };
                    files.push((self.group_file_name(g), self.file(&loc, &g.title, Some(&g.title), &g.icon, &sections)));
                }
            }
        }
        files
    }

    fn file(&self, loc: &Localizer, name: &Label, submenu: Option<&Label>, icon: &str, sections: &[Vec<MenuEntry>]) -> String {
        // Running numbers keep our order, because KIO sorts by action id between separators.
        let mut n = 0;
        let mut numbered: Vec<Vec<(String, &MenuEntry)>> = Vec::new();
        for sec in sections.iter().filter(|s| !s.is_empty()) {
            numbered.push(
                sec.iter()
                    .map(|e| {
                        n += 1;
                        (format!("{n:02}-{}", e.id), e)
                    })
                    .collect(),
            );
        }
        let actions: Vec<String> = numbered.iter().map(|sec| sec.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>().join(";")).collect();

        let mut s = String::new();
        s.push_str("# Generated by kniff — change the presets in the tool's settings instead.\n");
        s.push_str("[Desktop Entry]\nType=Service\n");
        s.push_str(&format!("X-Kniff-Generator={GENERATOR_VERSION}\n"));
        s.push_str("X-KDE-ServiceTypes=KonqPopupMenu/Plugin\n");
        s.push_str(&format!("MimeType={};\n", self.mime_types.join(";")));
        s.push_str(&format!("Icon={icon}\n"));
        if self.top_level {
            s.push_str("X-KDE-Priority=TopLevel\n");
        }
        loc.write("Name", name, &mut s);
        if let Some(sub) = submenu {
            loc.write("X-KDE-Submenu", sub, &mut s);
        }
        let list = actions.join(";_SEPARATOR_;");
        s.push_str(&format!("Actions={}\n", if list.is_empty() { String::new() } else { format!("{list};") }));

        for (id, entry) in numbered.iter().flatten() {
            s.push_str(&format!("\n[Desktop Action {id}]\n"));
            loc.write("Name", &entry.label, &mut s);
            if let Some(icon) = &entry.icon {
                s.push_str(&format!("Icon={icon}\n"));
            }
            let args: Vec<String> = entry.args.iter().map(|a| quote_exec(a)).collect();
            s.push_str(&format!("Exec={} {} %F\n", self.executable, args.join(" ")));
        }
        s
    }

    /// Writes the files to `dir` (normally [`crate::paths::user_servicemenu_dir`]), executable
    /// as KIO requires for service menus outside system directories.
    pub fn install(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        fs::create_dir_all(dir)?;
        let mut written = Vec::new();
        for (name, content) in self.render() {
            let path = dir.join(&name);
            crate::output::write_atomic(&path, content.as_bytes())?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
            written.push(path);
        }
        Ok(written)
    }

    /// Removes this tool's generated files from `dir`, so the packaged menu applies again.
    pub fn uninstall(&self, dir: &Path) -> io::Result<()> {
        for name in self.all_file_names() {
            match fs::remove_file(dir.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// `true` if user files exist but were written by an older generator (or are incomplete).
    pub fn user_files_outdated(&self, dir: &Path) -> bool {
        let present: Vec<Option<String>> = self.all_file_names().iter().map(|n| fs::read_to_string(dir.join(n)).ok()).collect();
        if present.iter().all(Option::is_none) {
            return false;
        }
        present.iter().any(|text| {
            text.as_ref().is_none_or(|t| {
                t.lines().find_map(|l| l.strip_prefix("X-Kniff-Generator=")).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0)
                    < GENERATOR_VERSION
            })
        })
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace(';', "\\;")
}

/// Quotes an `Exec=` argument per the Desktop Entry spec.
fn quote_exec(arg: &str) -> String {
    let plain = arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_.,:=/+".contains(c));
    if plain && !arg.is_empty() {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        if c == '%' {
            out.push('%');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, label: &str, icon: Option<&str>) -> MenuEntry {
        MenuEntry {
            id: id.into(),
            label: Label::Literal(label.into()),
            icon: icon.map(Into::into),
            args: vec!["--preset".into(), id.into()],
        }
    }

    fn menu(layout: MenuLayout) -> ServiceMenu {
        ServiceMenu {
            tool: "test".into(),
            title: Label::Msgid("Image".into()),
            icon: "img".into(),
            executable: "kniff-test".into(),
            mime_types: vec!["image/png".into()],
            layout,
            top_level: true,
            groups: vec![
                MenuGroup {
                    id: "a".into(),
                    title: Label::Msgid("Group A".into()),
                    icon: "x".into(),
                    entries: vec![entry("zeta", "Zeta", Some("z-icon")), entry("alpha", "Alpha", None)],
                },
                MenuGroup { id: "b".into(), title: Label::Literal("B".into()), icon: "y".into(), entries: vec![] },
            ],
            settings: MenuEntry {
                id: "settings".into(),
                label: Label::Msgid("Settings…".into()),
                icon: Some("configure".into()),
                args: vec!["--settings".into()],
            },
        }
    }

    #[test]
    fn single_submenu_keeps_order_and_icons() {
        let files = menu(MenuLayout::Single).render();
        assert_eq!(files.len(), 3, "main file + one per group, always");
        let (name, main) = &files[0];
        assert_eq!(name, "kniff-test.desktop");
        assert!(main.contains("X-KDE-Submenu=Image\n"));
        // Running numbers keep "zeta" before "alpha" although KIO sorts by id.
        assert!(main.contains("Actions=01-zeta;02-alpha;_SEPARATOR_;03-settings;\n"), "{main}");
        assert!(main.contains("[Desktop Action 01-zeta]\nName=Zeta\nIcon=z-icon\nExec=kniff-test --preset zeta %F\n"));
        assert!(main.contains("Exec=kniff-test --settings %F\n"));
        // Group files exist but are empty, so they shadow packaged ones.
        assert_eq!(files[1].0, "kniff-test-a.desktop");
        assert!(files[1].1.contains("Actions=\n"));
    }

    #[test]
    fn per_group_submenus() {
        let files = menu(MenuLayout::Submenus).render();
        assert!(files[0].1.contains("Actions=\n"));
        let a = &files[1].1;
        assert!(a.contains("X-KDE-Submenu=Group A\n"));
        assert!(a.contains("Actions=01-zeta;02-alpha;_SEPARATOR_;03-settings;\n"));
        assert!(a.contains("Exec=kniff-test --settings a %F\n"));
        assert!(files[2].1.contains("Actions=\n"), "empty group shows nothing");
    }

    #[test]
    fn flat_layout_has_no_submenu() {
        let main = &menu(MenuLayout::Flat).render()[0].1;
        assert!(!main.contains("X-KDE-Submenu"));
        assert!(main.contains("Actions=01-zeta;02-alpha;_SEPARATOR_;03-settings;\n"));
    }

    #[test]
    fn exec_quoting() {
        assert_eq!(quote_exec("a b"), "\"a b\"");
        assert_eq!(quote_exec("50%"), "\"50%%\"");
    }

    #[test]
    fn install_is_executable_and_uninstall_removes() {
        let dir = tempfile::tempdir().unwrap();
        let m = menu(MenuLayout::Single);
        let written = m.install(dir.path()).unwrap();
        assert_eq!(written.len(), 3);
        let mode = fs::metadata(&written[0]).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        assert!(!m.user_files_outdated(dir.path()));
        fs::remove_file(&written[2]).unwrap();
        assert!(m.user_files_outdated(dir.path()), "incomplete set gets regenerated");
        m.uninstall(dir.path()).unwrap();
        assert!(!written[0].exists());
        assert!(!m.user_files_outdated(dir.path()), "nothing installed: nothing to refresh");
    }
}
