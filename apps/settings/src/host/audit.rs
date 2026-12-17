//! BL2134: the pane registry audit (docs/design/settings-host.md sections 3.2, 3.3, 3.4, 11). One pass over the declared panes that
//! names, for every violation, the pane and the field: a written key with no roam class (or one the pane did not declare), an
//! icon file shipped beside the pane, a missing or empty search vocabulary, and a section with no usable anchor.
use super::declaration::PaneSet;
use super::declaration::RoamClass;
use super::roam::{classify as classify_key, RoamClass as KeyClass};

/// The class of `key` in the declaration's terms.
fn classify(key: &str) -> Option<RoamClass> {
    classify_key(key).map(|c| match c {
        KeyClass::Preference => RoamClass::Preference,
        KeyClass::MachineFact => RoamClass::MachineFact,
        KeyClass::Secret => RoamClass::Secret,
    })
}
use super::vocabulary::Vocabulary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub pane: String,
    pub field: String,
    pub why: String,
}

fn v(pane: &str, field: &str, why: impl Into<String>) -> Violation {
    Violation { pane: pane.to_string(), field: field.to_string(), why: why.into() }
}

/// Audit `set`. `written` gives the settings keys a pane writes; `vocabulary` reads a declared vocabulary file; `shipped` lists the
/// files shipped for a pane (its own data, apart from the declared vocabulary).
pub fn audit(set: &PaneSet, written: &dyn Fn(&str) -> Vec<String>, vocabulary: &dyn Fn(&str) -> Option<String>, shipped: &dyn Fn(&str) -> Vec<String>) -> Vec<Violation> {
    let mut out = Vec::new();
    for d in set.panes() {
        // 3.2: every value the pane writes is classified, and the pane declares the class
        for key in written(&d.id) {
            match classify(&key) {
                None => out.push(v(&d.id, &key, "written key has no roam class")),
                Some(RoamClass::Secret) => out.push(v(&d.id, &key, "a secret is never a settings value")),
                Some(class) if !d.roam.contains(&class) => out.push(v(&d.id, &key, format!("class {class:?} is not in the pane's roam list"))),
                Some(_) => {}
            }
        }
        // 3.4 and 11: a pane declares a symbol; it never ships an icon file
        if d.symbol.is_empty() {
            out.push(v(&d.id, "symbol", "no symbol declared"));
        }
        for f in shipped(&d.id) {
            let lower = f.to_lowercase();
            if [".svg", ".png", ".ico", ".xpm", ".jpg"].iter().any(|e| lower.ends_with(e)) {
                out.push(v(&d.id, "symbol", format!("ships an icon file ({f})")));
            }
        }
        // 3.3: a search vocabulary that exists, parses and has terms
        match vocabulary(&d.vocabulary) {
            None => out.push(v(&d.id, "vocabulary", format!("{} is missing", d.vocabulary))),
            Some(src) => match Vocabulary::parse(&d.vocabulary, &src) {
                Err(e) => out.push(v(&d.id, "vocabulary", e.to_string())),
                Ok(voc) => {
                    if voc.terms.is_empty() {
                        out.push(v(&d.id, "vocabulary", "no search terms"));
                    }
                    // 7: a section is reached by its link form: it needs a unique, well-formed anchor
                    let mut seen = std::collections::HashSet::new();
                    for s in &voc.sections {
                        let anchor = super::link::slug(&s.name);
                        if anchor.is_empty() {
                            out.push(v(&d.id, &s.name, "section has no anchor"));
                        } else if !seen.insert(anchor.clone()) {
                            out.push(v(&d.id, &s.name, format!("anchor {anchor} is used by another section")));
                        }
                    }
                }
            },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
    }

    fn files_of(pane: &str) -> Vec<String> {
        // anything under data/ named for the pane that is not its vocabulary file
        let mut out = Vec::new();
        fn walk(p: &std::path::Path, pane: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, pane, out);
                } else if path.file_stem().is_some_and(|s| s.to_string_lossy() == pane) && !path.to_string_lossy().ends_with(".toml") {
                    out.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        walk(&dir(), pane, &mut out);
        out
    }

    /// The real registry: every declared pane, the vocabulary files on disk, the keys the settings model can write.
    #[test]
    fn bl2134_the_real_pane_registry_has_no_violations() {
        let set = PaneSet::builtin();
        // The settings model's keys are written through its panes; each must be classified, and the registry as a whole must
        // declare every class its keys use. Per-key violations name the registry as the pane.
        let mut found: Vec<Violation> = audit(&set, &|_| Vec::new(), &|f| std::fs::read_to_string(dir().join(f)).ok(), &files_of);
        let declared: Vec<RoamClass> = set.panes().iter().flat_map(|d| d.roam.iter().copied()).collect();
        for key in crate::host::roam::ALL_KEYS {
            match classify(key) {
                None => found.push(v("(registry)", key, "written key has no roam class")),
                Some(c) if c != RoamClass::Secret && !declared.contains(&c) => found.push(v("(registry)", key, format!("no pane declares class {c:?}"))),
                _ => {}
            }
        }
        assert!(found.is_empty(), "pane registry violations:\n{}", found.iter().map(|x| format!("  {} / {}: {}", x.pane, x.field, x.why)).collect::<Vec<_>>().join("\n"));
        assert_eq!(set.len(), 36, "the audit ran over every built-in pane (BL9900 added Trackpad, BL9940 added Desktop & Dock, BL3526 added Biometrics, BL2780 Focus, BL9891 Spotlight, plus the BL9896-BL9969 panes)");
    }

    /// A fixture pane with an unclassified key, an icon file, no vocabulary and a duplicate section anchor: each fails by name.
    #[test]
    fn bl2134_a_fixture_pane_fails_naming_each_field() {
        let set = PaneSet::parse("[[pane]]\nid = \"fixture\"\nroam = [\"preference\"]\nvocabulary = \"vocab/fixture.toml\"\nsymbol = \"desktop\"\n").unwrap();
        let bad_vocab = "terms = [\"x\"]\n\n[[section]]\nname = \"Layout\"\nterms = []\n\n[[section]]\nname = \"layout\"\nterms = []\n";
        let got = audit(&set, &|_| vec!["fixture_unclassified_key".into(), "display_scale".into()], &|_| Some(bad_vocab.into()), &|_| vec!["fixture.svg".into()]);
        let has = |field: &str| got.iter().any(|x| x.pane == "fixture" && x.field == field);
        assert!(has("fixture_unclassified_key"), "{got:?}");
        assert!(has("display_scale"), "a machine-fact key the pane did not declare: {got:?}");
        assert!(has("symbol"), "the icon file: {got:?}");
        assert!(got.iter().any(|x| x.field.eq_ignore_ascii_case("layout") && x.why.contains("another section")), "{got:?}");
        let none = audit(&set, &|_| vec![], &|_| None, &|_| vec![]);
        assert!(none.iter().any(|x| x.field == "vocabulary" && x.why.contains("missing")), "{none:?}");
        let clean = audit(&set, &|_| vec!["theme_mode".into()], &|_| Some("terms = [\"x\"]\n".into()), &|_| vec![]);
        assert!(clean.is_empty(), "{clean:?}");
    }
}
