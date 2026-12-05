//! BL1898 (docs/design/settings-host.md sections 6.2, 6.3 and 12.5): the pane index outside the window, kept fresh by exactly two
//! signals, and rebuilt over every installed pane at once.

use super::declaration::{Declaration, PaneSet};
use std::collections::BTreeMap;

/// The two events that invalidate the index, and only these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// A bundle was installed, removed or updated.
    PanesChanged,
    /// A pane's version or vocabulary changed, or a repair was requested.
    RebuildRequested,
}

/// BL2032: a pane bundle on disk: `pane.toml` (id, version) and `vocabulary.toml` (terms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub id: String,
    pub version: String,
    pub terms: Vec<String>,
}

/// Read the bundle in `dir`.
pub fn read_bundle(dir: &std::path::Path) -> Result<Bundle, String> {
    let decl: toml_edit::DocumentMut = std::fs::read_to_string(dir.join("pane.toml")).map_err(|e| e.to_string())?.parse().map_err(|e| format!("pane.toml: {e}"))?;
    let id = decl.get("id").and_then(|v| v.as_str()).ok_or("pane.toml: no id")?.to_string();
    let version = decl.get("version").and_then(|v| v.as_str()).unwrap_or("0").to_string();
    let vocab: toml_edit::DocumentMut = std::fs::read_to_string(dir.join("vocabulary.toml")).unwrap_or_default().parse().map_err(|e| format!("vocabulary.toml: {e}"))?;
    let terms = vocab.get("terms").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default();
    Ok(Bundle { id, version, terms })
}

/// BL2032: remembers each bundle's version and vocabulary and raises the index's signals when they change (settings-host.md 6.3): a new
/// or removed bundle is the set of panes changing; a changed version or vocabulary is a rebuild request, once however many changed.
#[derive(Debug, Default)]
pub struct BundleWatcher {
    seen: BTreeMap<String, Bundle>,
}

impl BundleWatcher {
    /// Look at the bundles in `dirs`; returns the signals raised on `index` by this scan (none when nothing changed).
    pub fn scan(&mut self, dirs: &[std::path::PathBuf], index: &mut PaneIndex) -> Vec<Signal> {
        let now: BTreeMap<String, Bundle> = dirs.iter().filter_map(|d| read_bundle(d).ok()).map(|b| (b.id.clone(), b)).collect();
        let mut raised = vec![];
        if now.keys().ne(self.seen.keys()) {
            raised.push(Signal::PanesChanged);
        }
        if now.iter().any(|(id, b)| self.seen.get(id).is_some_and(|old| old != b)) {
            raised.push(Signal::RebuildRequested);
        }
        for s in &raised {
            index.signal(*s);
        }
        self.seen = now;
        raised
    }

    /// The installed bundles as a pane set and their terms, for the index.
    pub fn panes(&self) -> (PaneSet, BTreeMap<String, Vec<String>>) {
        let mut src = String::new();
        for id in self.seen.keys() {
            src += &format!("[[pane]]\nid = \"{id}\"\nroam = []\nvocabulary = \"vocabulary.toml\"\nsymbol = \"star\"\n");
        }
        (PaneSet::parse(&src).expect("bundle ids are valid declarations"), self.seen.iter().map(|(k, b)| (k.clone(), b.terms.clone())).collect())
    }
}

/// The index: one entry per installed pane, its search terms. Out of process in the product; the model keeps its contract.
#[derive(Debug, Default)]
pub struct PaneIndex {
    entries: BTreeMap<String, Vec<String>>,
    stale: bool,
    rebuilds: u32,
}

impl PaneIndex {
    pub fn new() -> PaneIndex {
        PaneIndex { stale: true, ..PaneIndex::default() }
    }

    /// A signal arrived: the index is stale. Any number of signals before the next refresh cost one rebuild.
    pub fn signal(&mut self, _signal: Signal) {
        self.stale = true;
    }

    /// Rebuild when stale, over ALL installed panes, from each pane's declared terms. Returns whether it rebuilt.
    pub fn refresh(&mut self, set: &PaneSet, terms: &dyn Fn(&Declaration) -> Vec<String>) -> bool {
        if !self.stale {
            return false;
        }
        self.entries = set.panes().iter().map(|d| (d.id.clone(), terms(d))).collect();
        self.stale = false;
        self.rebuilds += 1;
        true
    }

    pub fn rebuilds(&self) -> u32 {
        self.rebuilds
    }

    /// The panes whose terms contain `query` (case-insensitive).
    pub fn search(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        self.entries.iter().filter(|(_, t)| t.iter().any(|t| t.to_lowercase().contains(&q))).map(|(id, _)| id.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::ordering::Ordering;

    fn hundred_panes() -> PaneSet {
        let mut src = String::new();
        for i in 0..100 {
            src += &format!("[[pane]]\nid = \"pane-{i:03}\"\nroam = []\nvocabulary = \"v/{i}.toml\"\nsymbol = \"star\"\n");
        }
        PaneSet::parse(&src).unwrap()
    }

    #[test]
    fn with_100_panes_and_40_unlisted_all_100_are_reachable_the_catch_all_holds_the_40_and_one_rebuild_makes_all_searchable() {
        let set = hundred_panes();
        // the ordering file lists the first 60 in two sections
        let list = |r: std::ops::Range<usize>| r.map(|i| format!("\"pane-{i:03}\"")).collect::<Vec<_>>().join(", ");
        let order = Ordering::parse(&format!("[[section]]\nname = \"One\"\npanes = [{}]\n[[section]]\nname = \"Two\"\npanes = [{}]\n", list(0..30), list(30..60))).unwrap();
        let title = |d: &Declaration| d.id.clone();
        let laid = order.lay_out(&set, &title);
        let catch = laid.last().unwrap();
        assert!(catch.catch_all);
        assert_eq!(catch.panes.len(), 40, "the catch-all holds exactly the 40 unlisted");
        assert_eq!(catch.panes, (60..100).map(|i| format!("pane-{i:03}")).collect::<Vec<_>>());
        let visible = order.visible_order(&set, &title);
        assert_eq!(visible.len(), 100, "all 100 are reachable from the sidebar");
        let unique: std::collections::BTreeSet<_> = visible.iter().collect();
        assert_eq!(unique.len(), 100, "none twice");

        // the index: several signals, one refresh, one rebuild covering every pane
        let mut index = PaneIndex::new();
        let terms = |d: &Declaration| vec![format!("term-{}", d.id)];
        index.signal(Signal::PanesChanged);
        index.signal(Signal::RebuildRequested);
        index.signal(Signal::PanesChanged);
        assert!(index.refresh(&set, &terms));
        assert_eq!(index.rebuilds(), 1, "a single rebuild");
        assert_eq!(index.len(), 100);
        for id in &visible {
            assert_eq!(index.search(&format!("term-{id}")), vec![id.clone()], "{id} is searchable after that one rebuild");
        }
        assert!(!index.refresh(&set, &terms), "no signal, no rebuild: no polling");
        assert_eq!(index.rebuilds(), 1);
    }

    // BL2032
    #[test]
    fn a_changed_pane_version_or_vocabulary_raises_one_rebuild_and_an_unchanged_bundle_none() {
        let root = tempfile::tempdir().unwrap();
        let bundle = root.path().join("fixture-pane");
        std::fs::create_dir_all(&bundle).unwrap();
        let install = |version: &str, terms: &str| {
            std::fs::write(bundle.join("pane.toml"), format!("id = \"fixture-pane\"\nversion = \"{version}\"\n")).unwrap();
            std::fs::write(bundle.join("vocabulary.toml"), format!("terms = [{terms}]\n")).unwrap();
        };
        let dirs = vec![bundle.clone()];
        let (mut watcher, mut index) = (BundleWatcher::default(), PaneIndex::new());
        let terms_of = |w: &BundleWatcher| {
            let (set, terms) = w.panes();
            (set, terms)
        };

        // version 1 appears: the set of panes changed (not a rebuild request)
        install("1", "\"alpha\"");
        assert_eq!(watcher.scan(&dirs, &mut index), [Signal::PanesChanged]);
        let (set, terms) = terms_of(&watcher);
        assert!(index.refresh(&set, &|d| terms[&d.id].clone()));
        assert_eq!(index.search("alpha"), ["fixture-pane"]);
        assert!(index.search("zebra").is_empty());
        let before = index.rebuilds();

        // reinstalling the same version raises nothing
        install("1", "\"alpha\"");
        assert!(watcher.scan(&dirs, &mut index).is_empty(), "unchanged bundle: no signal");
        let (set, terms) = terms_of(&watcher);
        assert!(!index.refresh(&set, &|d| terms[&d.id].clone()), "and no rebuild");
        assert_eq!(index.rebuilds(), before);

        // version 2 with new vocabulary: exactly one rebuild request, and the new term is searchable after it
        install("2", "\"alpha\", \"zebra\"");
        assert_eq!(watcher.scan(&dirs, &mut index), [Signal::RebuildRequested], "exactly one rebuild signal");
        let (set, terms) = terms_of(&watcher);
        assert!(index.refresh(&set, &|d| terms[&d.id].clone()));
        assert_eq!(index.rebuilds(), before + 1);
        assert_eq!(index.search("zebra"), ["fixture-pane"], "the new term is searchable");

        // reinstalling version 2 raises none
        install("2", "\"alpha\", \"zebra\"");
        assert!(watcher.scan(&dirs, &mut index).is_empty());
        let (set, terms) = terms_of(&watcher);
        assert!(!index.refresh(&set, &|d| terms[&d.id].clone()));
    }
}
