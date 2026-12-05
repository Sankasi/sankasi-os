//! BL1586 (docs/design/settings-host.md sections 6.4 and 10): what a search result is. It names the pane and the section and opens
//! at that section; a result for a pane that was removed is shown as unavailable and never opens a blank detail area; ranking is per
//! pane, so a pane cannot take the first ten results by listing synonyms; and when the index process is gone, search says so while
//! browsing carries on.

use super::declaration::PaneSet;
use std::collections::BTreeMap;

/// The most results one pane may contribute to a search (its best match and one more): its other matches only break ties.
pub const MAX_PER_PANE: usize = 2;

/// One line of the index: a pane (or one of its sections) and the terms that find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub pane_id: String,
    pub pane_title: String,
    pub section: Option<String>,
    pub terms: Vec<String>,
}

/// One result: the pane, the section it lands in, and whether the pane is still installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub pane_id: String,
    pub pane_title: String,
    pub section: Option<String>,
    pub available: bool,
}

impl Hit {
    /// "Display > Night Light": the pane, and the section when the result is one.
    pub fn name(&self) -> String {
        match &self.section {
            Some(s) => format!("{} > {s}", self.pane_title),
            None => self.pane_title.clone(),
        }
    }

    /// Where opening it goes: the pane and the section. A result for a removed pane goes nowhere (no blank detail area).
    pub fn open(&self) -> Result<(String, Option<String>), String> {
        if self.available {
            Ok((self.pane_id.clone(), self.section.clone()))
        } else {
            Err(format!("{} is no longer installed", self.pane_title))
        }
    }
}

/// The index process. Killed, it answers nothing and says so.
#[derive(Debug, Clone)]
pub struct IndexProcess {
    entries: Vec<IndexEntry>,
    alive: bool,
}

impl IndexProcess {
    pub fn new(entries: Vec<IndexEntry>) -> IndexProcess {
        IndexProcess { entries, alive: true }
    }

    pub fn kill(&mut self) {
        self.alive = false;
    }

    /// Search `query`; results are ranked per pane against the panes `installed` now.
    pub fn search(&self, query: &str, installed: &PaneSet) -> Result<Vec<Hit>, String> {
        if !self.alive {
            return Err("Search is unavailable right now. You can still browse the sidebar.".into());
        }
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(vec![]);
        }
        // a pane's score is the quality of its BEST match, never the number of terms that match: synonyms add nothing
        let mut best: BTreeMap<&str, (u8, &IndexEntry)> = BTreeMap::new();
        let mut rest: Vec<(u8, &IndexEntry)> = vec![];
        for e in &self.entries {
            let title = e.pane_title.to_lowercase();
            let score = if e.section.is_none() && title == q {
                4
            } else if title.starts_with(&q) || e.section.as_deref().is_some_and(|s| s.to_lowercase().starts_with(&q)) {
                3
            } else if title.contains(&q) || e.section.as_deref().is_some_and(|s| s.to_lowercase().contains(&q)) {
                2
            } else if e.terms.iter().any(|t| t.to_lowercase().contains(&q)) {
                1
            } else {
                continue;
            };
            match best.get(e.pane_id.as_str()) {
                Some((s, _)) if *s >= score => rest.push((score, e)),
                Some(_) => {
                    let (old_score, old) = best.insert(e.pane_id.as_str(), (score, e)).unwrap();
                    rest.push((old_score, old));
                }
                None => {
                    best.insert(e.pane_id.as_str(), (score, e));
                }
            }
        }
        let hit = |e: &IndexEntry| Hit {
            pane_id: e.pane_id.clone(),
            pane_title: e.pane_title.clone(),
            section: e.section.clone(),
            available: installed.get(&e.pane_id).is_some(),
        };
        // one result per pane first, best pane first; the other sections of those panes follow them
        let mut firsts: Vec<(u8, &IndexEntry)> = best.into_values().collect();
        firsts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.pane_title.cmp(&b.1.pane_title)));
        rest.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.pane_title.cmp(&b.1.pane_title)));
        // a pane's further matches are a small bounded boost, not more rows: at most MAX_PER_PANE results come from one pane
        let mut per_pane: BTreeMap<&str, usize> = BTreeMap::new();
        let mut out = vec![];
        for (_, e) in firsts.into_iter().chain(rest) {
            let n = per_pane.entry(e.pane_id.as_str()).or_insert(0);
            if *n < MAX_PER_PANE {
                *n += 1;
                out.push(hit(e));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pane: &str, section: Option<&str>, terms: &[&str]) -> IndexEntry {
        IndexEntry { pane_id: pane.into(), pane_title: pane.to_uppercase(), section: section.map(String::from), terms: terms.iter().map(|t| t.to_string()).collect() }
    }

    fn installed(ids: &[&str]) -> PaneSet {
        let mut src = String::new();
        for i in ids {
            src += &format!("[[pane]]\nid = \"{i}\"\nroam = []\nvocabulary = \"v/{i}.toml\"\nsymbol = \"star\"\n");
        }
        PaneSet::parse(&src).unwrap()
    }

    #[test]
    fn a_pane_with_50_synonyms_takes_one_of_the_top_ten_a_removed_pane_is_unavailable_and_a_dead_index_leaves_browsing_alone() {
        // a greedy pane lists the query word as a synonym in 50 sections; twelve other panes match it once
        let mut entries: Vec<IndexEntry> = (0..50).map(|i| entry("greedy", Some(&format!("Section {i}")), &["bright", "glow"])).collect();
        entries.extend((0..12).map(|i| entry(&format!("pane{i:02}"), None, &["glow"])));
        entries.push(entry("gone", None, &["glow"]));
        let ids: Vec<String> = std::iter::once("greedy".to_string()).chain((0..12).map(|i| format!("pane{i:02}"))).collect();
        let installed = installed(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        let mut index = IndexProcess::new(entries);

        let hits = index.search("glow", &installed).unwrap();
        let top: Vec<&Hit> = hits.iter().take(10).collect();
        assert_eq!(top.iter().filter(|h| h.pane_id == "greedy").count(), 1, "50 synonyms take 1 of the top 10, not 10: {:?}", top.iter().map(|h| h.name()).collect::<Vec<_>>());
        let unique: std::collections::BTreeSet<_> = top.iter().map(|h| &h.pane_id).collect();
        assert_eq!(unique.len(), 10, "ten different panes");

        // a result names the pane and the section and opens at that section
        let section = hits.iter().find(|h| h.pane_id == "greedy").unwrap();
        assert!(section.name().starts_with("GREEDY > Section "), "{}", section.name());
        assert_eq!(section.open().unwrap().1, section.section, "it opens at its section");

        // the removed pane's result is flagged unavailable and opens nothing
        let gone = hits.iter().find(|h| h.pane_id == "gone").expect("still listed");
        assert!(!gone.available, "a removed pane's result is flagged unavailable");
        assert!(gone.open().unwrap_err().contains("no longer installed"), "and never opens a blank detail area");

        // killing the index process: search says so, the sidebar and pane navigation keep working
        index.kill();
        let err = index.search("glow", &installed).unwrap_err();
        assert!(err.contains("Search is unavailable") && err.contains("browse"), "{err}");
        let order = crate::host::ordering::Ordering::builtin().visible_order(&PaneSet::builtin(), &|d| d.id.clone());
        assert!(!order.is_empty(), "the sidebar still lays out");
        #[cfg(feature = "panes")]
        {
            let mut state = crate::state::SettingsState::new();
            let target = crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap();
            state.set_active_panel(target);
            assert_eq!(state.active_panel_index(), target, "pane navigation works without the index");
        }
    }

    // BL1678: the pane's rank is its best match; extra matches in the same pane change nothing, so 30 synonyms of one term cannot win
    #[test]
    fn a_pane_declaring_30_synonyms_takes_at_most_two_of_the_first_ten_and_every_other_matching_pane_appears() {
        let mut entries: Vec<IndexEntry> = (0..30).map(|i| entry("synonym-pane", Some(&format!("Variant {i}")), &["warmth", "tint"])).collect();
        entries.extend(["alpha", "beta", "gamma"].map(|p| entry(p, None, &["warmth"])));
        entries.push(entry("unrelated", None, &["volume"]));
        let installed = installed(&["synonym-pane", "alpha", "beta", "gamma", "unrelated"]);
        let hits = IndexProcess::new(entries).search("warmth", &installed).unwrap();
        let first_ten: Vec<&Hit> = hits.iter().take(10).collect();
        let synonym = first_ten.iter().filter(|h| h.pane_id == "synonym-pane").count();
        assert!(synonym <= 2, "the synonym pane takes {synonym} of the first 10");
        for other in ["alpha", "beta", "gamma"] {
            assert!(hits.iter().any(|h| h.pane_id == other), "{other} appears");
        }
        assert!(!hits.iter().any(|h| h.pane_id == "unrelated"));
        // the three single matches come before any second result of the synonym pane
        let second_synonym = hits.iter().enumerate().filter(|(_, h)| h.pane_id == "synonym-pane").nth(1).map(|(i, _)| i).unwrap();
        assert!(second_synonym >= 4, "extra matches do not outrank other panes: second synonym hit at {second_synonym}");
    }
}
