//! BL1580: the sidebar ordering file (docs/design/settings-host.md section 5).
//!
//! `data/sidebar-order.toml` declares the sections and the panes in them. Adding a pane means naming it there; a pane
//! named nowhere still appears in the catch-all section. One section may be alphabetically sorted; every other
//! section keeps the file's order.

use super::declaration::{Declaration, PaneSet};
use super::resolve::resolve;
use toml_edit::DocumentMut;

pub const BUILTIN_ORDER_TOML: &str = include_str!("../../data/sidebar-order.toml");

/// Name of the catch-all section the host appends.
pub const CATCH_ALL: &str = "Other";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub panes: Vec<String>,
    pub sorted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderError {
    pub field: String,
    pub message: String,
}

impl std::fmt::Display for OrderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sidebar order: field `{}`: {}", self.field, self.message)
    }
}

fn oerr(field: &str, message: impl Into<String>) -> OrderError {
    OrderError { field: field.to_string(), message: message.into() }
}

#[derive(Debug, Clone)]
pub struct Ordering {
    pub sections: Vec<Section>,
    pub hidden: Vec<String>,
}

/// A section as laid out against a set of installed panes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaidSection {
    pub name: String,
    pub catch_all: bool,
    /// Pane identities (current) in display order.
    pub panes: Vec<String>,
}

fn string_list(item: &toml_edit::Item, field: &str) -> Result<Vec<String>, OrderError> {
    let arr = item.as_array().ok_or_else(|| oerr(field, "must be a list of pane identities"))?;
    arr.iter()
        .map(|v| v.as_str().map(|s| s.to_string()).ok_or_else(|| oerr(field, "entries must be strings")))
        .collect()
}

impl Ordering {
    pub fn parse(src: &str) -> Result<Ordering, OrderError> {
        let doc: DocumentMut = src.parse().map_err(|e| oerr("toml", format!("{e}")))?;
        for (k, _) in doc.iter() {
            if k != "section" && k != "hidden" {
                return Err(oerr(k, "not an ordering field (section, hidden)"));
            }
        }
        let hidden = match doc.get("hidden") {
            Some(i) => string_list(i, "hidden")?,
            None => Vec::new(),
        };
        let mut sections: Vec<Section> = Vec::new();
        let mut seen: Vec<String> = hidden.clone();
        if let Some(item) = doc.get("section") {
            let tables = item.as_array_of_tables().ok_or_else(|| oerr("section", "must be [[section]] tables"))?;
            for t in tables.iter() {
                for (k, _) in t.iter() {
                    if !["name", "panes", "sorted"].contains(&k) {
                        return Err(oerr(k, "not a section field (name, panes, sorted)"));
                    }
                }
                let name = t.get("name").and_then(|i| i.as_str()).filter(|s| !s.trim().is_empty()).ok_or_else(|| oerr("name", "missing or empty"))?.to_string();
                if sections.iter().any(|s| s.name == name) {
                    return Err(oerr("name", format!("section name \"{name}\" is repeated")));
                }
                // BL10034: a section named like the catch-all gives the catch-all its curated order, so nothing may follow it
                if sections.last().is_some_and(|s| s.name == CATCH_ALL) {
                    return Err(oerr("name", format!("section \"{name}\" follows \"{CATCH_ALL}\", which is always the last one")));
                }
                let panes = string_list(t.get("panes").ok_or_else(|| oerr("panes", format!("missing in section \"{name}\"")))?, "panes")?;
                for p in &panes {
                    if seen.contains(p) {
                        return Err(oerr("panes", format!("pane \"{p}\" is listed more than once (section \"{name}\")")));
                    }
                    seen.push(p.clone());
                }
                let sorted = match t.get("sorted") {
                    None => false,
                    Some(i) => i.as_bool().ok_or_else(|| oerr("sorted", "must be true or false"))?,
                };
                sections.push(Section { name, panes, sorted });
            }
        }
        if sections.iter().filter(|s| s.sorted).count() > 1 {
            return Err(oerr("sorted", "at most one section may be sorted"));
        }
        Ok(Ordering { sections, hidden })
    }

    pub fn builtin() -> Ordering {
        Ordering::parse(BUILTIN_ORDER_TOML).unwrap_or_else(|e| panic!("built-in sidebar order is invalid: {e}"))
    }

    /// Lay the installed panes out. References resolve by current then previous identity; a reference to a pane that
    /// is not installed is skipped (its row is absent); an installed pane named nowhere goes to the catch-all, which is
    /// always the last section. `title` gives a pane's display title for the sorted section.
    pub fn lay_out(&self, set: &PaneSet, title: &dyn Fn(&Declaration) -> String) -> Vec<LaidSection> {
        let mut placed: Vec<String> = Vec::new();
        for h in &self.hidden {
            if let Some(r) = resolve(set, h) {
                placed.push(r.pane.id.clone());
            }
        }
        let mut out = Vec::new();
        for s in &self.sections {
            let mut ids: Vec<String> = Vec::new();
            for r in &s.panes {
                if let Some(res) = resolve(set, r) {
                    if !placed.contains(&res.pane.id) {
                        placed.push(res.pane.id.clone());
                        ids.push(res.pane.id.clone());
                    }
                }
            }
            if s.sorted {
                ids.sort_by_key(|id| set.get(id).map(|d| title(d).to_lowercase()).unwrap_or_default());
            }
            out.push(LaidSection { name: s.name.clone(), catch_all: false, panes: ids });
        }
        let rest = set.panes().iter().filter(|d| !placed.contains(&d.id)).map(|d| d.id.clone());
        match out.last_mut().filter(|s| s.name == CATCH_ALL) {
            Some(other) => {
                other.catch_all = true;
                other.panes.extend(rest);
            }
            None => out.push(LaidSection { name: CATCH_ALL.to_string(), catch_all: true, panes: rest.collect() }),
        }
        out
    }

    /// The flat sidebar order: every section's panes in turn, the catch-all last.
    pub fn visible_order(&self, set: &PaneSet, title: &dyn Fn(&Declaration) -> String) -> Vec<String> {
        self.lay_out(set, title).into_iter().flat_map(|s| s.panes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::declaration::panel_for;

    fn title_of(d: &Declaration) -> String {
        panel_for(&d.id).map(|p| p.label().to_string()).unwrap_or_else(|| d.id.clone())
    }

    fn set_of(ids: &[&str]) -> PaneSet {
        let mut src = String::new();
        for i in ids {
            src += &format!("[[pane]]\nid = \"{i}\"\nroam = []\nvocabulary = \"v/{i}.toml\"\nsymbol = \"star\"\n");
        }
        PaneSet::parse(&src).unwrap()
    }

    #[test]
    fn the_shipped_file_defines_9_sections_and_one_sorted() {
        let o = Ordering::builtin();
        assert_eq!(o.sections.len(), 9);
        assert_eq!(o.sections.iter().filter(|s| s.sorted).count(), 1);
    }

    #[test]
    fn the_shipped_sorted_section_holds_eighteen_panes_and_renders_alphabetically() {
        let o = Ordering::builtin();
        assert_eq!(o.sections.len(), 9, "nine sections");
        assert_eq!(o.sections.iter().filter(|s| s.sorted).count(), 1, "exactly one sorted section");
        assert_eq!(o.sections.iter().find(|s| s.sorted).unwrap().panes.len(), 18, "holding eighteen panes (BL3717: Focus joined it; BL9891: Spotlight; BL10004: Storage, coordinator decisions)");
        let set = PaneSet::builtin();
        let laid = o.lay_out(&set, &title_of);
        let sorted = laid.iter().find(|s| o.sections.iter().any(|x| x.sorted && x.name == s.name)).unwrap();
        let titles: Vec<String> = sorted.panes.iter().map(|id| panel_for(id).unwrap().label().to_lowercase()).collect();
        let mut expect = titles.clone();
        expect.sort();
        assert_eq!(titles, expect, "alphabetical, case-insensitive");
        // every declared pane appears exactly once (region-language was withheld by `hidden` until BL1844 shipped its pane)
        let order = o.visible_order(&set, &title_of);
        let mut dedup = order.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(dedup.len(), order.len());
        assert_eq!(order.len(), set.len());
        // BL3717 (coordinator decision): Focus is in the sorted section, so nothing is left for the catch-all
        assert!(laid.last().unwrap().catch_all && laid.last().unwrap().panes.is_empty());
    }

    #[test]
    fn privacy_precedes_date_time_in_todays_order() {
        // guards the exact flat order of the old PANELS list around the Privacy pane (BL3526: Biometrics joined the Privacy section after it)
        let set = PaneSet::builtin();
        let order = Ordering::builtin().visible_order(&set, &title_of);
        let pos = |id: &str| order.iter().position(|x| x == id).unwrap();
        // BL9900: Trackpad sits beside Mouse & Touchpad at the end of Personalisation, before Privacy.
        assert!(pos("mouse-touchpad") + 2 == pos("trackpad") && pos("trackpad") + 1 == pos("privacy-security") && pos("privacy-security") + 1 == pos("lock-screen") && pos("lock-screen") + 1 == pos("biometrics") && pos("biometrics") + 1 == pos("sankasi-assistant") && pos("sankasi-assistant") + 1 == pos("date-time"));
    }

    #[test]
    fn a_pane_absent_from_every_section_lands_in_the_catch_all_and_is_reachable() {
        let set = set_of(&["alpha", "beta", "newcomer"]);
        let o = Ordering::parse("[[section]]\nname = \"One\"\npanes = [\"alpha\"]\n[[section]]\nname = \"Two\"\npanes = [\"beta\"]\n").unwrap();
        let laid = o.lay_out(&set, &title_of);
        let last = laid.last().unwrap();
        assert!(last.catch_all);
        assert_eq!(last.panes, vec!["newcomer".to_string()]);
        assert!(o.visible_order(&set, &title_of).contains(&"newcomer".to_string()));
        assert_eq!(laid.iter().filter(|s| s.catch_all).count(), 1);
    }

    #[test]
    fn the_sorted_section_sorts_case_insensitively_while_others_keep_file_order() {
        let set = set_of(&["zeta", "Alpha-x", "beta", "mid", "low"].map(|s| s.to_lowercase()).iter().map(|s| s.as_str()).collect::<Vec<_>>());
        // titles differ in case from ids to prove the sort ignores case
        let title = |d: &Declaration| match d.id.as_str() {
            "alpha-x" => "Alpha".to_string(),
            "beta" => "beta".to_string(),
            "zeta" => "Zeta".to_string(),
            other => other.to_string(),
        };
        let o = Ordering::parse(
            "[[section]]\nname = \"Curated\"\npanes = [\"mid\", \"low\"]\n[[section]]\nname = \"Toggles\"\nsorted = true\npanes = [\"zeta\", \"beta\", \"alpha-x\"]\n",
        )
        .unwrap();
        let laid = o.lay_out(&set, &title);
        assert_eq!(laid[0].panes, vec!["mid", "low"]);
        assert_eq!(laid[1].panes, vec!["alpha-x", "beta", "zeta"]);
    }

    #[test]
    fn a_reference_by_previous_identity_places_the_pane_and_a_missing_pane_is_skipped() {
        let set = PaneSet::parse("[[pane]]\nid = \"displays\"\nprevious = \"display-layout\"\nroam = []\nvocabulary = \"v.toml\"\nsymbol = \"s\"\n").unwrap();
        let o = Ordering::parse("[[section]]\nname = \"A\"\npanes = [\"ghost\", \"display-layout\"]\n").unwrap();
        let laid = o.lay_out(&set, &title_of);
        assert_eq!(laid[0].panes, vec!["displays"]);
        assert!(laid.last().unwrap().panes.is_empty());
    }

    #[test]
    fn bl10034_a_curated_other_section_is_the_catch_all_and_nothing_follows_it() {
        let set = set_of(&["alpha", "newcomer", "beta"]);
        let o = Ordering::parse("[[section]]\nname = \"One\"\npanes = [\"alpha\"]\n[[section]]\nname = \"Other\"\npanes = [\"beta\"]\n").unwrap();
        let laid = o.lay_out(&set, &title_of);
        assert_eq!(laid.iter().map(|s| (s.name.as_str(), s.catch_all)).collect::<Vec<_>>(), [("One", false), ("Other", true)]);
        assert_eq!(laid[1].panes, ["beta", "newcomer"], "the curated panes first, then the pane no section names");
        assert_eq!(Ordering::parse("[[section]]\nname = \"Other\"\npanes = []\n[[section]]\nname = \"A\"\npanes = []\n").unwrap_err().field, "name");
        assert_eq!(Ordering::parse("[[section]]\nname = \"A\"\npanes = []\n[[section]]\nname = \"A\"\npanes = []\n").unwrap_err().field, "name");
    }

    #[test]
    fn bl10034_the_shipped_order_parses_and_shows_every_pane_once() {
        let set = PaneSet::builtin();
        let mut order = Ordering::builtin().visible_order(&set, &title_of);
        assert_eq!(order.len(), set.len());
        order.sort();
        order.dedup();
        assert_eq!(order.len(), set.len());
    }

    #[test]
    fn invalid_ordering_names_the_field() {
        assert_eq!(Ordering::parse("[[section]]\npanes = []\n").unwrap_err().field, "name");
        assert_eq!(Ordering::parse("[[section]]\nname = \"A\"\n").unwrap_err().field, "panes");
        assert_eq!(Ordering::parse("[[section]]\nname = \"A\"\npanes = [\"x\"]\n[[section]]\nname = \"B\"\npanes = [\"x\"]\n").unwrap_err().field, "panes");
        assert_eq!(Ordering::parse("[[section]]\nname = \"A\"\npanes = []\nsorted = true\n[[section]]\nname = \"B\"\npanes = []\nsorted = true\n").unwrap_err().field, "sorted");
        assert_eq!(Ordering::parse("colour = 1\n").unwrap_err().field, "colour");
    }
}
