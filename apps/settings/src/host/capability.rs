//! BL1588: pane capability over-declaration (docs/design/settings-host.md sections 9 and 10).
//!
//! A pane declares the capabilities it needs; it receives them independently of the host, which never holds them. A pane
//! that declares more than can be granted still loads: without that capability, and with the controls that depend on it
//! disabled and a reason to show. The failure is scoped to those controls, never to the pane or the host.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::OnceLock;
use toml_edit::DocumentMut;

/// Capabilities declared per pane, and what the platform can grant a built-in pane.
pub const BUILTIN_CAPABILITIES_TOML: &str = include_str!("../../data/pane-capabilities.toml");

/// A declared capability the pane did not receive, and why (shown beside the disabled control).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub capability: String,
    pub reason: String,
}

/// A pane as loaded: what it was granted and what it was not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedPane {
    pub id: String,
    pub granted: Vec<String>,
    pub withheld: Vec<Withheld>,
}

/// What a control that depends on a capability looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlState {
    Enabled,
    Disabled { reason: String },
}

impl LoadedPane {
    /// The state of a control that needs `capability`. A capability the pane never declared is not one it holds.
    pub fn control(&self, capability: &str) -> ControlState {
        if self.granted.iter().any(|g| g == capability) {
            return ControlState::Enabled;
        }
        let reason = self
            .withheld
            .iter()
            .find(|w| w.capability == capability)
            .map(|w| w.reason.clone())
            .unwrap_or_else(|| reason_for(capability, false));
        ControlState::Disabled { reason }
    }
}

fn words(capability: &str) -> String {
    let object = capability.rsplit_once('.').map_or(capability, |(o, _)| o);
    object.replace(['.', '_'], " ")
}

/// The line shown beside a disabled control.
pub fn reason_for(capability: &str, declared: bool) -> String {
    if declared {
        format!("Needs {} access, which has not been granted to this pane", words(capability))
    } else {
        // BL4662: never show developer diagnostics to users. An undeclared capability
        // reads as plain availability text, not as a pane/declaration report.
        "Only an administrator can change this setting".to_string()
    }
}

/// Load a pane: every declared capability the platform can grant is granted; the rest are withheld with a reason and the pane
/// loads anyway. The host passes `can_grant` and holds none of what it grants.
pub fn load_pane(id: &str, declared: &[String], can_grant: &dyn Fn(&str) -> bool) -> LoadedPane {
    let (mut granted, mut withheld) = (vec![], vec![]);
    for cap in declared {
        if can_grant(cap) {
            granted.push(cap.clone());
        } else {
            withheld.push(Withheld { capability: cap.clone(), reason: reason_for(cap, true) });
        }
    }
    LoadedPane { id: id.into(), granted, withheld }
}

/// The parsed capabilities file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// (pane id, capabilities it declares)
    pub declares: Vec<(String, Vec<String>)>,
    /// What the platform can grant to built-in panes.
    pub grantable: BTreeSet<String>,
}

pub fn parse(text: &str) -> Result<Table, String> {
    let doc: DocumentMut = text.parse().map_err(|e| format!("pane capabilities: {e}"))?;
    let list = |v: Option<&toml_edit::Item>| -> Vec<String> {
        v.and_then(|i| i.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let grantable = list(doc.get("grantable")).into_iter().collect();
    let mut declares = vec![];
    if let Some(panes) = doc.get("pane").and_then(|p| p.as_array_of_tables()) {
        for p in panes.iter() {
            let id = p.get("id").and_then(|i| i.as_str()).ok_or("pane capabilities: a pane has no id")?;
            declares.push((id.to_string(), list(p.get("declares"))));
        }
    }
    Ok(Table { declares, grantable })
}

fn builtin() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| parse(BUILTIN_CAPABILITIES_TOML).expect("data/pane-capabilities.toml is valid"))
}

thread_local! {
    /// Tests narrow what the platform can grant, to see a pane load with less than it declared.
    static GRANTABLE_OVERRIDE: RefCell<Option<BTreeSet<String>>> = const { RefCell::new(None) };
}

/// Test hook: the platform can grant exactly `caps` on this thread (None restores the table).
pub fn set_grantable_for_test(caps: Option<&[&str]>) {
    GRANTABLE_OVERRIDE.with(|o| *o.borrow_mut() = caps.map(|c| c.iter().map(|s| s.to_string()).collect()));
}

/// Load a built-in pane by id from the declarations table and the platform's grantable set.
pub fn load_builtin(id: &str) -> LoadedPane {
    let t = builtin();
    let declared: Vec<String> = t.declares.iter().find(|(p, _)| p == id).map(|(_, c)| c.clone()).unwrap_or_default();
    GRANTABLE_OVERRIDE.with(|o| match o.borrow().as_ref() {
        Some(set) => load_pane(id, &declared, &|c| set.contains(c)),
        None => load_pane(id, &declared, &|c| t.grantable.contains(c)),
    })
}

/// The state of the control of built-in pane `id` that needs `capability`.
pub fn control_state(id: &str, capability: &str) -> ControlState {
    load_builtin(id).control(capability)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_declaring_camera_that_is_not_granted_loads_with_camera_controls_disabled_and_the_reason_set() {
        let declared = vec!["camera.read".to_string(), "microphone.read".to_string()];
        let pane = load_pane("capture", &declared, &|c| c == "microphone.read");
        assert_eq!(pane.granted, ["microphone.read"], "the pane still loads, with what could be granted");
        assert_eq!(pane.withheld.len(), 1);
        assert_eq!(pane.withheld[0].capability, "camera.read");
        assert_eq!(pane.withheld[0].reason, "Needs camera access, which has not been granted to this pane");
        assert_eq!(
            pane.control("camera.read"),
            ControlState::Disabled { reason: "Needs camera access, which has not been granted to this pane".into() }
        );
        assert_eq!(pane.control("microphone.read"), ControlState::Enabled);
        assert!(matches!(pane.control("location.read"), ControlState::Disabled { .. }), "undeclared is not held");
    }

    #[test]
    fn the_builtin_table_parses_and_every_declared_pane_is_a_real_pane() {
        let t = parse(BUILTIN_CAPABILITIES_TOML).unwrap();
        let decls = crate::host::declaration::PaneSet::builtin();
        for (id, _) in &t.declares {
            assert!(decls.get(id).is_some(), "{id} is not a declared pane");
        }
    }
}
