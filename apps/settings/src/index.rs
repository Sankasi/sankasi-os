//! The Settings search index as a file other programs read: `settings-index.json`, an array of `{label, keywords, panel}`
//! (the launcher's "search everything" matches it the same way Settings' own search does). Installed to
//! `/usr/share/sankasi/settings-index.json` (a user copy in `~/.local/share/sankasi/` wins). It is generated from the same
//! vocabulary files the in-app search uses (`sankasi-settings --print-index`), and a test keeps the committed copy in sync.

use crate::host::declaration::{id_of, PaneSet};
use crate::host::link::{slug, SCHEME};
use crate::host::ordering::Ordering;
use crate::host::vocabulary;
use crate::state::{keywords_of, options_of, PANELS};

/// One entry per pane (its label, its keywords) and one per option inside a pane (the option label, the pane's keywords
/// plus the pane's name), as pretty JSON with a trailing newline. BL3117: each entry also carries `link` (the `sankasi-settings://`
/// deep link that opens the pane, or the pane and the section for an option), `category` (the sidebar section the pane is in) and
/// `symbol` (the pane's mark), so the launcher can show the pane's icon and where it lives and open it without guessing.
pub fn index_json() -> String {
    let mut out = Vec::new();
    let set = PaneSet::builtin();
    let laid = Ordering::builtin().lay_out(&set, &|d| d.id.clone());
    for p in PANELS {
        let id = id_of(*p);
        let category = laid.iter().find(|s| s.panes.iter().any(|x| *x == id)).map(|s| s.name.clone()).unwrap_or_default();
        let symbol = set.get(&id).map(|d| d.symbol.clone()).unwrap_or_default();
        let kw: Vec<serde_json::Value> = keywords_of(p).iter().map(|k| serde_json::Value::String(k.to_string())).collect();
        out.push(serde_json::json!({"label": p.label(), "keywords": kw, "panel": p.label(), "link": format!("{SCHEME}{id}"), "category": category, "symbol": symbol}));
        for opt in options_of(p) {
            // an option that is a section of the pane's vocabulary links to it; any other opens the pane
            let in_vocab = vocabulary::of(p).sections.iter().any(|(n, _)| *n == opt);
            let link = if in_vocab { format!("{SCHEME}{id}/{}", slug(opt)) } else { format!("{SCHEME}{id}") };
            let mut k: Vec<serde_json::Value> = vec![serde_json::Value::String(p.label().to_lowercase())];
            k.extend(kw.iter().cloned());
            k.extend(vocabulary::of(p).sections.iter().filter(|(n, _)| *n == opt).flat_map(|(_, t)| t.iter()).map(|t| serde_json::Value::String(t.to_string())));
            out.push(serde_json::json!({"label": opt, "keywords": k, "panel": p.label(), "link": link, "category": category, "symbol": symbol}));
        }
    }
    serde_json::to_string_pretty(&out).unwrap() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_index_matches_the_panes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/settings-index.json");
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        assert_eq!(
            on_disk,
            index_json(),
            "apps/settings/settings-index.json is out of date: run `sankasi-settings --print-index > apps/settings/settings-index.json`"
        );
    }

    #[test]
    fn every_pane_and_every_option_is_in_the_index() {
        let v: Vec<serde_json::Value> = serde_json::from_str(&index_json()).unwrap();
        for p in PANELS {
            assert!(v.iter().any(|e| e["label"] == p.label() && e["panel"] == p.label()), "pane {} missing", p.label());
            for o in options_of(p) {
                assert!(v.iter().any(|e| e["label"] == *o && e["panel"] == p.label()), "option {o} of {} missing", p.label());
            }
        }
        for e in &v {
            assert!(e["keywords"].is_array() && e["label"].is_string() && e["panel"].is_string());
        }
    }

    /// BL3117: every link in the index is one the Settings host opens: the pane, and for an option its section.
    #[test]
    fn every_entry_has_a_link_that_resolves_with_its_category_and_symbol() {
        let v: Vec<serde_json::Value> = serde_json::from_str(&index_json()).unwrap();
        let set = PaneSet::builtin();
        for e in &v {
            let link = e["link"].as_str().unwrap_or_else(|| panic!("{e} has no link"));
            let t = crate::host::link::open(&set, link).unwrap_or_else(|err| panic!("{link}: {err}"));
            assert_eq!(t.pane, link.trim_start_matches(SCHEME).split('/').next().unwrap());
            assert!(!e["category"].as_str().unwrap_or("").is_empty(), "{e} has no category");
            assert!(!e["symbol"].as_str().unwrap_or("").is_empty(), "{e} has no symbol");
        }
    }

    #[test]
    fn night_light_is_a_section_of_the_display_pane() {
        let v: Vec<serde_json::Value> = serde_json::from_str(&index_json()).unwrap();
        let e = v.iter().find(|e| e["label"] == "Night Light" && e["panel"] == "Display").expect("Display -> Night Light");
        assert_eq!(e["link"], "sankasi-settings://display/night-light");
        assert_eq!(e["category"], "Displays");
    }

    #[test]
    fn the_index_never_says_linux() {
        assert!(!index_json().to_lowercase().contains("linux"));
    }
}
