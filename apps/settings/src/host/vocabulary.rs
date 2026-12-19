//! BL1579: search vocabulary files (docs/design/settings-host.md sections 3.3 and 8).
//!
//! Each pane declares a vocabulary file (`data/vocab/<pane>.toml`): pane-level `terms`, and one `[[section]]` per
//! section with its own term set, so a result lands inside the section. Terms are declared, not derived from titles.

use super::declaration::PaneSet;
#[cfg(feature = "panes")]
use super::declaration::id_of;
#[cfg(feature = "panes")]
use crate::panels::Panel;
use std::collections::HashMap;
use std::sync::OnceLock;
use toml_edit::DocumentMut;

/// The shipped vocabulary files, keyed by the path a declaration names.
pub const BUILTIN_VOCABULARY: &[(&str, &str)] = &[
    ("vocab/about.toml", include_str!("../../data/vocab/about.toml")),
    ("vocab/accessibility.toml", include_str!("../../data/vocab/accessibility.toml")),
    ("vocab/appearance.toml", include_str!("../../data/vocab/appearance.toml")),
    ("vocab/apps.toml", include_str!("../../data/vocab/apps.toml")),
    ("vocab/bluetooth.toml", include_str!("../../data/vocab/bluetooth.toml")),
    ("vocab/date-time.toml", include_str!("../../data/vocab/date-time.toml")),
    ("vocab/default-apps.toml", include_str!("../../data/vocab/default-apps.toml")),
    ("vocab/display.toml", include_str!("../../data/vocab/display.toml")),
    ("vocab/focus.toml", include_str!("../../data/vocab/focus.toml")),
    ("vocab/fonts.toml", include_str!("../../data/vocab/fonts.toml")),
    ("vocab/keyboard.toml", include_str!("../../data/vocab/keyboard.toml")),
    ("vocab/mouse-touchpad.toml", include_str!("../../data/vocab/mouse-touchpad.toml")),
    ("vocab/network.toml", include_str!("../../data/vocab/network.toml")),
    ("vocab/notifications.toml", include_str!("../../data/vocab/notifications.toml")),
    ("vocab/power.toml", include_str!("../../data/vocab/power.toml")),
    ("vocab/printers.toml", include_str!("../../data/vocab/printers.toml")),
    ("vocab/privacy-security.toml", include_str!("../../data/vocab/privacy-security.toml")),
    ("vocab/region-language.toml", include_str!("../../data/vocab/region-language.toml")),
    // BL10004: Lock Screen shipped the file and the declaration but not this registration (the BL9881
    // landmine): vocabulary::of panicked on the first walk of the table, which took the Storage section links down with it.
    ("vocab/lock-screen.toml", include_str!("../../data/vocab/lock-screen.toml")),
    ("vocab/sound.toml", include_str!("../../data/vocab/sound.toml")),
    ("vocab/startup.toml", include_str!("../../data/vocab/startup.toml")),
    // BL9900: the Trackpad pane's own vocabulary (the pane beside the combined Mouse & Touchpad row).
    ("vocab/trackpad.toml", include_str!("../../data/vocab/trackpad.toml")),
    ("vocab/desktop-dock.toml", include_str!("../../data/vocab/desktop-dock.toml")),
    ("vocab/biometrics.toml", include_str!("../../data/vocab/biometrics.toml")),
    // BL9891: the Spotlight page's vocabulary.
    ("vocab/spotlight.toml", include_str!("../../data/vocab/spotlight.toml")),
    // BL9914: the General hub's vocabulary.
    ("vocab/general.toml", include_str!("../../data/vocab/general.toml")),
    ("vocab/updates.toml", include_str!("../../data/vocab/updates.toml")),
    ("vocab/users.toml", include_str!("../../data/vocab/users.toml")),
    ("vocab/wallpaper.toml", include_str!("../../data/vocab/wallpaper.toml")),
    // BL9881: the panes added after this table was written (their rows shipped the vocabulary file and the
    // declaration but not the registration) made `all()` panic on the first `search_panels` call: Settings search,
    // the index and anything else that walked the vocabulary died with "no vocabulary file vocab/sankasi-assistant.toml".
    ("vocab/airdrop-handoff.toml", include_str!("../../data/vocab/airdrop-handoff.toml")),
    ("vocab/autofill-passwords.toml", include_str!("../../data/vocab/autofill-passwords.toml")),
    ("vocab/backups.toml", include_str!("../../data/vocab/backups.toml")),
    ("vocab/sankasi-assistant.toml", include_str!("../../data/vocab/sankasi-assistant.toml")),
    ("vocab/screen-time.toml", include_str!("../../data/vocab/screen-time.toml")),
    ("vocab/sharing.toml", include_str!("../../data/vocab/sharing.toml")),
    ("vocab/startup-disk.toml", include_str!("../../data/vocab/startup-disk.toml")),
    // BL10004: the Storage pane's own vocabulary (its declaration and binding joined the built-ins).
    ("vocab/storage.toml", include_str!("../../data/vocab/storage.toml")),
    ("vocab/transfer-reset.toml", include_str!("../../data/vocab/transfer-reset.toml")),
    // BL9909: the Login Items & Extensions pane's own vocabulary.
    ("vocab/login-items.toml", include_str!("../../data/vocab/login-items.toml")),
    // BL9883: Wi-Fi with its own pane.
    ("vocab/wifi.toml", include_str!("../../data/vocab/wifi.toml")),
    ("vocab/lock-screen.toml", include_str!("../../data/vocab/lock-screen.toml")),
    // BL10090: the Paired Computers pane's vocabulary. Without this registration `all()` panics on the first
    // search, which is the failure BL9881 recorded for the panes shipped after this table was written.
    ("vocab/paired-computers.toml", include_str!("../../data/vocab/paired-computers.toml")),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabSection {
    pub name: String,
    pub terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vocabulary {
    pub terms: Vec<String>,
    pub sections: Vec<VocabSection>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabError {
    pub file: String,
    pub field: String,
    pub message: String,
}

impl std::fmt::Display for VocabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "vocabulary {}: field `{}`: {}", self.file, self.field, self.message)
    }
}

fn verr(file: &str, field: &str, message: impl Into<String>) -> VocabError {
    VocabError { file: file.to_string(), field: field.to_string(), message: message.into() }
}

fn terms_list(file: &str, item: Option<&toml_edit::Item>, field: &str) -> Result<Vec<String>, VocabError> {
    let arr = item.ok_or_else(|| verr(file, field, "missing"))?.as_array().ok_or_else(|| verr(file, field, "must be a list of strings"))?;
    let mut out = Vec::new();
    for v in arr.iter() {
        let s = v.as_str().ok_or_else(|| verr(file, field, "entries must be strings"))?.trim();
        if s.is_empty() {
            return Err(verr(file, field, "empty term"));
        }
        out.push(s.to_string());
    }
    Ok(out)
}

impl Vocabulary {
    pub fn parse(file: &str, src: &str) -> Result<Vocabulary, VocabError> {
        let doc: DocumentMut = src.parse().map_err(|e| verr(file, "toml", format!("{e}")))?;
        for (k, _) in doc.iter() {
            if k != "terms" && k != "section" {
                return Err(verr(file, k, "not a vocabulary field (terms, section)"));
            }
        }
        let terms = terms_list(file, doc.get("terms"), "terms")?;
        let mut sections: Vec<VocabSection> = Vec::new();
        if let Some(item) = doc.get("section") {
            let tables = item.as_array_of_tables().ok_or_else(|| verr(file, "section", "must be [[section]] tables"))?;
            for t in tables.iter() {
                for (k, _) in t.iter() {
                    if k != "name" && k != "terms" {
                        return Err(verr(file, k, "not a section field (name, terms)"));
                    }
                }
                let name = t.get("name").and_then(|i| i.as_str()).filter(|s| !s.trim().is_empty()).ok_or_else(|| verr(file, "name", "section name missing or empty"))?;
                if sections.iter().any(|s| s.name == name) {
                    return Err(verr(file, "name", format!("section \"{name}\" declared twice")));
                }
                sections.push(VocabSection { name: name.to_string(), terms: terms_list(file, t.get("terms"), "terms")? });
            }
        }
        Ok(Vocabulary { terms, sections })
    }
}

/// Source of the vocabulary file at `path`, from the shipped set.
pub fn builtin_source(path: &str) -> Option<&'static str> {
    BUILTIN_VOCABULARY.iter().find(|(p, _)| *p == path).map(|(_, s)| *s)
}

/// A pane's vocabulary leaked to `'static` so the search code can hold plain `&'static str` terms.
pub struct PaneVocabulary {
    pub terms: &'static [&'static str],
    pub sections: &'static [(&'static str, &'static [&'static str])],
}

fn leak_strs(v: &[String]) -> &'static [&'static str] {
    let leaked: Vec<&'static str> = v.iter().map(|s| &*Box::leak(s.clone().into_boxed_str())).collect();
    Box::leak(leaked.into_boxed_slice())
}

fn all() -> &'static HashMap<&'static str, PaneVocabulary> {
    static ALL: OnceLock<HashMap<&'static str, PaneVocabulary>> = OnceLock::new();
    ALL.get_or_init(|| {
        let set = PaneSet::builtin();
        let mut map = HashMap::new();
        for d in set.panes() {
            let src = builtin_source(&d.vocabulary).unwrap_or_else(|| panic!("no vocabulary file {} for pane {}", d.vocabulary, d.id));
            let v = Vocabulary::parse(&d.vocabulary, src).unwrap_or_else(|e| panic!("{e}"));
            let sections: Vec<(&'static str, &'static [&'static str])> =
                v.sections.iter().map(|s| (&*Box::leak(s.name.clone().into_boxed_str()), leak_strs(&s.terms))).collect();
            let id: &'static str = Box::leak(d.id.clone().into_boxed_str());
            map.insert(id, PaneVocabulary { terms: leak_strs(&v.terms), sections: Box::leak(sections.into_boxed_slice()) });
        }
        map
    })
}

#[cfg(feature = "panes")]
/// The built-in vocabulary of `panel`.
pub fn of(panel: &Panel) -> &'static PaneVocabulary {
    static EMPTY: PaneVocabulary = PaneVocabulary { terms: &[], sections: &[] };
    if matches!(panel, Panel::Contributed(_)) {
        return &EMPTY;
    }
    all().get(id_of(*panel)).expect("every built-in pane has a vocabulary")
}

#[cfg(feature = "panes")]
/// Pane-level terms of `panel`.
pub fn terms_of(panel: &Panel) -> &'static [&'static str] {
    of(panel).terms
}

#[cfg(feature = "panes")]
/// Section names of `panel`, in file order.
pub fn section_names_of(panel: &Panel) -> Vec<&'static str> {
    of(panel).sections.iter().map(|(n, _)| *n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::declaration::BUILTIN_BINDINGS;

    #[test]
    fn every_declared_vocabulary_file_ships_and_parses() {
        let set = PaneSet::builtin();
        for d in set.panes() {
            let src = builtin_source(&d.vocabulary).unwrap_or_else(|| panic!("{} has no shipped file", d.vocabulary));
            let v = Vocabulary::parse(&d.vocabulary, src).unwrap();
            assert!(!v.terms.is_empty(), "{} declares no terms", d.id);
            assert!(!v.sections.is_empty(), "{} declares no sections", d.id);
        }
        // and the table lists exactly the files on disk
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data/vocab");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| format!("vocab/{}", e.unwrap().file_name().to_string_lossy())).collect();
        on_disk.sort();
        let mut table: Vec<String> = BUILTIN_VOCABULARY.iter().map(|(p, _)| p.to_string()).collect();
        table.sort();
        assert_eq!(on_disk, table);
        assert_eq!(BUILTIN_BINDINGS.len(), set.len());
    }

    #[test]
    fn invalid_vocabulary_names_the_field() {
        assert_eq!(Vocabulary::parse("f", "[[section]]\nname = \"A\"\nterms = []\n").unwrap_err().field, "terms");
        assert_eq!(Vocabulary::parse("f", "terms = [1]\n").unwrap_err().field, "terms");
        assert_eq!(Vocabulary::parse("f", "terms = []\n[[section]]\nterms = []\n").unwrap_err().field, "name");
        assert_eq!(Vocabulary::parse("f", "terms = []\ntitle = \"x\"\n").unwrap_err().field, "title");
    }

    #[test]
    fn a_vocabulary_term_finds_a_pane_whose_title_lacks_it() {
        let hits = crate::state::SettingsState::search_panels("sleep");
        let power = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Power)).unwrap();
        assert!(!"power".contains("sleep"));
        assert!(hits.iter().any(|r| r.panel_index == power), "Power must be found by its vocabulary term");
    }

    #[test]
    fn a_section_only_term_returns_pane_and_section() {
        let hits = crate::state::SettingsState::search_panels("eye strain");
        let display = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Display)).unwrap();
        assert!(
            hits.iter().any(|r| r.panel_index == display && r.option_match == Some("Night Light")),
            "expected Display / Night Light, got {hits:?}"
        );
        // the term is not a pane-level term of Display
        assert!(!terms_of(&Panel::Display).iter().any(|t| t.contains("eye strain")));
    }

    #[test]
    fn index_json_comes_from_the_vocabulary_files() {
        let v: Vec<serde_json::Value> = serde_json::from_str(&crate::index::index_json()).unwrap();
        let night = v.iter().find(|e| e["label"] == "Night Light" && e["panel"] == "Display").unwrap();
        assert!(night["keywords"].as_array().unwrap().iter().any(|k| k == "eye strain"));
    }
}
