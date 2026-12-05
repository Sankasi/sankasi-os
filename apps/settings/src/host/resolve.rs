//! BL1577: two identities (docs/design/settings-host.md section 3.1).
//!
//! A reference (an external link, saved last-pane state) resolves by current identity first, then by previous
//! identity. There is one previous identity, never a chain. Both reach the same entry point.

use super::declaration::{Declaration, PaneSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Current,
    Previous,
}

#[derive(Debug, Clone, Copy)]
pub struct Resolved<'a> {
    pub pane: &'a Declaration,
    pub via: Via,
}

/// Resolve `reference` to a pane: current identity, then previous identity.
pub fn resolve<'a>(set: &'a PaneSet, reference: &str) -> Option<Resolved<'a>> {
    if let Some(pane) = set.panes().iter().find(|d| d.id == reference) {
        return Some(Resolved { pane, via: Via::Current });
    }
    set.panes()
        .iter()
        .find(|d| d.previous.as_deref() == Some(reference))
        .map(|pane| Resolved { pane, via: Via::Previous })
}

/// Position in the set of the pane a saved last-pane reference names (by either identity).
pub fn resolve_saved(set: &PaneSet, saved: &str) -> Option<usize> {
    let r = resolve(set, saved)?;
    set.panes().iter().position(|d| d.id == r.pane.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RENAMED: &str = r#"
[[pane]]
id = "sound"
roam = []
vocabulary = "v/sound.toml"
symbol = "volume-high"

[[pane]]
id = "displays"
previous = "display-layout"
roam = ["machine-fact"]
vocabulary = "v/displays.toml"
symbol = "desktop"
"#;

    #[test]
    fn renamed_pane_resolves_from_both_identities_to_the_same_pane() {
        let set = PaneSet::parse(RENAMED).unwrap();
        let new = resolve(&set, "displays").unwrap();
        let old = resolve(&set, "display-layout").unwrap();
        assert_eq!(new.pane.id, "displays");
        assert_eq!(old.pane.id, "displays");
        assert_eq!(new.via, Via::Current);
        assert_eq!(old.via, Via::Previous);
        assert!(resolve(&set, "nonesuch").is_none());
    }

    #[test]
    fn pane_with_no_previous_identity_is_valid() {
        let set = PaneSet::parse(RENAMED).unwrap();
        assert!(set.get("sound").unwrap().previous.is_none());
        assert_eq!(resolve(&set, "sound").unwrap().via, Via::Current);
    }

    #[test]
    fn previous_of_previous_is_rejected_naming_the_field() {
        let src = format!("{RENAMED}\n[[pane]]\nid = \"c\"\nprevious = \"b\"\nprevious_of_previous = \"a\"\nroam = []\nvocabulary = \"v/c.toml\"\nsymbol = \"star\"\n");
        let e = PaneSet::parse(&src).unwrap_err();
        assert_eq!(e.field, "previous_of_previous");
        // and a chain written as a list is refused too
        let src = "[[pane]]\nid = \"c\"\nprevious = [\"b\", \"a\"]\nroam = []\nvocabulary = \"v/c.toml\"\nsymbol = \"star\"\n";
        assert_eq!(PaneSet::parse(src).unwrap_err().field, "previous");
    }

    #[test]
    fn saved_last_pane_keyed_by_the_old_id_still_opens_the_pane() {
        let set = PaneSet::parse(RENAMED).unwrap();
        assert_eq!(resolve_saved(&set, "display-layout"), Some(1));
        assert_eq!(resolve_saved(&set, "displays"), Some(1));
        assert_eq!(resolve_saved(&set, "gone"), None);
    }

    #[test]
    fn a_previous_identity_may_not_shadow_another_panes_current_identity() {
        let src = format!("{RENAMED}\n[[pane]]\nid = \"x\"\nprevious = \"sound\"\nroam = []\nvocabulary = \"v/x.toml\"\nsymbol = \"star\"\n");
        assert_eq!(PaneSet::parse(&src).unwrap_err().field, "previous");
    }
}
