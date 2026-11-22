//! Translations from gettext `.po` files embedded at build time (see `build.rs`).
//!
//! Catalogs live in `po/<domain>/<lang>.po`. The domain `common` holds strings shared by all
//! tools; every tool has its own domain (`image`, `pdf`, …). Lookup order: tool domain, then
//! `common`, then the English msgid itself.

use std::collections::HashMap;
use std::env;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

type Catalog = HashMap<String, String>;

fn catalogs() -> &'static HashMap<(String, String), Catalog> {
    static CELL: OnceLock<HashMap<(String, String), Catalog>> = OnceLock::new();
    CELL.get_or_init(|| {
        EMBEDDED_CATALOGS.iter().map(|(domain, lang, text)| (((*domain).to_owned(), (*lang).to_owned()), parse_po(text))).collect()
    })
}

/// Languages that have a catalog for `domain` (plus English, the source language), sorted.
pub fn languages(domain: &str) -> Vec<String> {
    let mut langs: Vec<String> = catalogs().keys().filter(|(d, _)| d == domain).map(|(_, l)| l.clone()).collect();
    langs.push("en".to_owned());
    langs.sort();
    langs.dedup();
    langs
}

/// Translator for one tool domain and one language.
#[derive(Debug, Clone)]
pub struct Translator {
    domain: String,
    lang: Option<String>,
}

impl Translator {
    /// `lang` is a catalog language such as `de`, `pt_BR` or `sr@latin`; `None` or an unknown
    /// language translates to English.
    pub fn new(domain: &str, lang: Option<&str>) -> Self {
        let lang = lang.and_then(|l| resolve_language(domain, l));
        Translator { domain: domain.to_owned(), lang }
    }

    /// Translator for the user's UI language (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`).
    pub fn from_env(domain: &str) -> Self {
        let lang = ui_languages().into_iter().find_map(|l| resolve_language(domain, &l));
        Translator { domain: domain.to_owned(), lang }
    }

    pub fn language(&self) -> &str {
        self.lang.as_deref().unwrap_or("en")
    }

    pub fn tr(&self, msgid: &str) -> String {
        let Some(lang) = &self.lang else {
            return msgid.to_owned();
        };
        let cats = catalogs();
        for domain in [self.domain.as_str(), "common"] {
            if let Some(s) = cats.get(&(domain.to_owned(), lang.clone())).and_then(|c| c.get(msgid)) {
                return s.clone();
            }
        }
        msgid.to_owned()
    }

    /// Translates `msgid` and replaces `{0}`, `{1}`, … with `args`.
    pub fn trf(&self, msgid: &str, args: &[&str]) -> String {
        let mut s = self.tr(msgid);
        for (i, a) in args.iter().enumerate() {
            s = s.replace(&format!("{{{i}}}"), a);
        }
        s
    }
}

/// Languages from the environment in priority order, normalised (`de_DE.UTF-8` → `de_DE`).
pub fn ui_languages() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(list) = env::var("LANGUAGE") {
        out.extend(list.split(':').filter(|s| !s.is_empty()).map(normalise));
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = env::var(var)
            && !v.is_empty()
        {
            out.push(normalise(&v));
            break;
        }
    }
    out.retain(|l| l != "C" && l != "POSIX");
    out
}

fn normalise(locale: &str) -> String {
    // de_DE.UTF-8@euro → de_DE@euro ; sr_RS@latin → sr_RS@latin
    let (base, modifier) = match locale.split_once('@') {
        Some((b, m)) => (b, Some(m)),
        None => (locale, None),
    };
    let base = base.split('.').next().unwrap_or(base);
    match modifier {
        Some(m) => format!("{base}@{m}"),
        None => base.to_owned(),
    }
}

/// Maps a locale to an available catalog: exact, then without territory (`pt_BR` → `pt`),
/// keeping a script modifier (`sr_RS@latin` → `sr@latin`).
fn resolve_language(domain: &str, locale: &str) -> Option<String> {
    let locale = normalise(locale);
    if locale == "en" || locale.starts_with("en_") {
        return None;
    }
    let available = languages(domain);
    let (base, modifier) = match locale.split_once('@') {
        Some((b, m)) => (b.to_owned(), Some(m.to_owned())),
        None => (locale.clone(), None),
    };
    let lang_only = base.split('_').next().unwrap_or(&base).to_owned();
    let mut candidates = vec![locale.clone()];
    if let Some(m) = &modifier {
        candidates.push(format!("{lang_only}@{m}"));
    }
    candidates.push(base.clone());
    candidates.push(lang_only);
    candidates.into_iter().find(|c| available.iter().any(|a| a == c))
}

/// Minimal `.po` parser: msgid/msgstr pairs with continued string lines; skips fuzzy entries,
/// plural forms and the header.
fn parse_po(text: &str) -> Catalog {
    #[derive(PartialEq)]
    enum Field {
        None,
        Ctx,
        Id,
        Str,
        Other,
    }
    let mut map = Catalog::new();
    let (mut id, mut s, mut fuzzy) = (String::new(), String::new(), false);
    let mut field = Field::None;
    let mut flush = |id: &mut String, s: &mut String, fuzzy: &mut bool| {
        if !id.is_empty() && !s.is_empty() && !*fuzzy {
            map.insert(std::mem::take(id), std::mem::take(s));
        }
        id.clear();
        s.clear();
        *fuzzy = false;
    };
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            flush(&mut id, &mut s, &mut fuzzy);
            field = Field::None;
        } else if let Some(flags) = line.strip_prefix("#,") {
            fuzzy = flags.contains("fuzzy");
        } else if line.starts_with('#') {
        } else if let Some(rest) = line.strip_prefix("msgctxt ") {
            field = Field::Ctx;
            let _ = rest;
        } else if let Some(rest) = line.strip_prefix("msgid ") {
            if field == Field::Str {
                flush(&mut id, &mut s, &mut fuzzy);
            }
            field = Field::Id;
            id = unquote(rest);
        } else if line.starts_with("msgid_plural") || line.starts_with("msgstr[") {
            field = Field::Other;
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            field = Field::Str;
            s = unquote(rest);
        } else if line.starts_with('"') {
            match field {
                Field::Id => id.push_str(&unquote(line)),
                Field::Str => s.push_str(&unquote(line)),
                _ => {}
            }
        }
    }
    flush(&mut id, &mut s, &mut fuzzy);
    map
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let inner = s.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(s);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_po() {
        let po = "msgid \"\"\nmsgstr \"Content-Type: text/plain\\n\"\n\nmsgid \"Resize\"\nmsgstr \"Verkleinern\"\n\n#, fuzzy\nmsgid \"Old\"\nmsgstr \"Alt\"\n\nmsgid \"A \"\n\"b\"\nmsgstr \"X\"\n";
        let c = parse_po(po);
        assert_eq!(c.get("Resize").map(String::as_str), Some("Verkleinern"));
        assert!(!c.contains_key("Old"));
        assert_eq!(c.get("A b").map(String::as_str), Some("X"));
        assert!(!c.contains_key(""));
    }

    #[test]
    fn normalises_locales() {
        assert_eq!(normalise("de_DE.UTF-8"), "de_DE");
        assert_eq!(normalise("sr_RS.UTF-8@latin"), "sr_RS@latin");
    }
}
