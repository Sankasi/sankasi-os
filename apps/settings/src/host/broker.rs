//! BL1588: the Settings host's broker profile (docs/design/settings-host.md sections 4.2 and 9).
//!
//! The host is a broker: it enumerates bundles that declare a pane, loads a pane, reads declarations and asks for a pane's
//! index to be rebuilt. It holds no pane capability, has no namespace-wide read and runs with runtime hardening on. The
//! profile is data (`data/host-profile.toml`), read and checked here; a profile that asks for more is refused.

use toml_edit::DocumentMut;

pub const BUILTIN_PROFILE_TOML: &str = include_str!("../../data/host-profile.toml");

/// The four things a broker does, and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BrokerOp {
    EnumerateBundles,
    LoadPane,
    ReadDeclarations,
    RebuildIndex,
}

impl BrokerOp {
    pub const ALL: [BrokerOp; 4] =
        [BrokerOp::EnumerateBundles, BrokerOp::LoadPane, BrokerOp::ReadDeclarations, BrokerOp::RebuildIndex];

    pub fn name(self) -> &'static str {
        match self {
            BrokerOp::EnumerateBundles => "enumerate-bundles",
            BrokerOp::LoadPane => "load-pane",
            BrokerOp::ReadDeclarations => "read-declarations",
            BrokerOp::RebuildIndex => "rebuild-index",
        }
    }

    fn parse(s: &str) -> Option<BrokerOp> {
        BrokerOp::ALL.into_iter().find(|o| o.name() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostProfile {
    pub operations: Vec<BrokerOp>,
    pub runtime_hardening: bool,
}

/// Parse and check a profile. Refused: an operation outside the four, a missing one, hardening off, any capability held
/// on behalf of a pane, namespace-wide read, scripting of other applications, or any key the profile does not define.
pub fn parse(text: &str) -> Result<HostProfile, String> {
    let doc: DocumentMut = text.parse().map_err(|e| format!("host profile: {e}"))?;
    let host = doc.get("host").and_then(|h| h.as_table()).ok_or("host profile: no [host] table")?;
    let known = ["operations", "runtime_hardening", "pane_capabilities", "namespace_read", "scripts_applications", "changes_security_policy"];
    for (k, _) in host.iter() {
        if !known.contains(&k) {
            return Err(format!("host profile: {k} is not part of a broker profile"));
        }
    }
    let flag = |k: &str| host.get(k).and_then(|v| v.as_bool()).ok_or(format!("host profile: {k} must be true or false"));
    if flag("runtime_hardening")? != true {
        return Err("host profile: runtime hardening must be on".into());
    }
    for k in ["namespace_read", "scripts_applications", "changes_security_policy"] {
        if flag(k)? {
            return Err(format!("host profile: a broker does not have {k}"));
        }
    }
    let held = host.get("pane_capabilities").and_then(|v| v.as_array()).ok_or("host profile: pane_capabilities must be a list")?;
    if !held.is_empty() {
        return Err("host profile: the host holds no pane capability".into());
    }
    let ops = host.get("operations").and_then(|v| v.as_array()).ok_or("host profile: operations must be a list")?;
    let mut operations = vec![];
    for o in ops.iter() {
        let s = o.as_str().ok_or("host profile: an operation is a name")?;
        operations.push(BrokerOp::parse(s).ok_or(format!("host profile: {s} is not a broker operation"))?);
    }
    operations.sort();
    operations.dedup();
    if operations != BrokerOp::ALL {
        return Err("host profile: the host's operations are exactly the four broker operations".into());
    }
    Ok(HostProfile { operations, runtime_hardening: true })
}

/// The profile this build ships, checked.
pub fn builtin() -> Result<HostProfile, String> {
    parse(BUILTIN_PROFILE_TOML)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_profile_lists_only_the_four_broker_operations_with_hardening_on() {
        let p = builtin().expect("the shipped host profile is valid");
        assert_eq!(p.operations, BrokerOp::ALL);
        assert_eq!(p.operations.len(), 4);
        assert!(p.runtime_hardening);
        // and the file says so itself, so a reader of the manifest sees the same four
        for op in BrokerOp::ALL {
            assert!(BUILTIN_PROFILE_TOML.contains(op.name()), "{}", op.name());
        }
    }

    fn with(edit: impl Fn(&str) -> String) -> Result<HostProfile, String> {
        parse(&edit(BUILTIN_PROFILE_TOML))
    }

    #[test]
    fn a_profile_that_asks_for_more_is_refused() {
        assert!(with(|t| t.replace("runtime_hardening = true", "runtime_hardening = false")).unwrap_err().contains("hardening"));
        assert!(with(|t| t.replace("namespace_read = false", "namespace_read = true")).unwrap_err().contains("namespace_read"));
        assert!(with(|t| t.replace("pane_capabilities = []", "pane_capabilities = [\"camera.read\"]")).unwrap_err().contains("no pane capability"));
        assert!(with(|t| t.replace("\"rebuild-index\"", "\"rebuild-index\", \"write-files\"")).unwrap_err().contains("write-files"));
        assert!(with(|t| t.replace("\"rebuild-index\"", "")).is_err(), "all four are required");
        assert!(with(|t| t.replace("[host]", "[host]\nextra = 1")).unwrap_err().contains("extra"));
    }
}
