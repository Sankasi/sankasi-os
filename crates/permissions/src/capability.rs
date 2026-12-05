//! D4: the capability grammar. A capability names an object, an action and an expiry; the signed manifest is the
//! ceiling; any denial in force wins.
//!
//! Text form: `<object>.<action>[@<expiry>]`.
//! - `<object>.<action>` is a SEC2 grant ([`crate::parse`]): the action is `read` or `write`.
//! - `<expiry>` is `once` (one use), `session:<id>` (until that session ends) or `until:<unix seconds>`. With none, it
//!   lasts until it is revoked.
//!
//! The signed manifest's `permissions` is the ceiling: a list of grants with no expiry, signed with the code. A runtime
//! capability (the person's yes or no, a picker's choice) sits under it:
//! - a yes is only ever made [`within`] the ceiling;
//! - [`decide`] refuses anything outside the ceiling whatever else is said;
//! - a no in force wins over every yes, whatever order they were given in and whichever is narrower;
//! - an expired capability, or one of another session, counts for nothing.
//!
//! One decision for every host: the consent book (`consent.rs`) and the Python bridge (`ciy/permissions.py`) both use
//! it, and both pass `tests/capability_vectors.json`.
use serde_json::{json, Value};

use crate::{allows, parse, Access, Grant};

/// How long a capability lasts. A prompt always says which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expiry {
    Once,
    Session(String),
    Until(u64),
    UntilRevoked,
}

fn session_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

impl Expiry {
    pub fn to_json(&self) -> Value {
        match self {
            Expiry::Once => json!({"kind": "once"}),
            Expiry::Session(s) => json!({"kind": "session", "session": s}),
            Expiry::Until(t) => json!({"kind": "until", "until": t}),
            Expiry::UntilRevoked => json!({"kind": "until_revoked"}),
        }
    }

    pub fn from_json(v: &Value) -> Result<Expiry, String> {
        match v["kind"].as_str() {
            Some("once") => Ok(Expiry::Once),
            Some("session") => match v["session"].as_str() {
                Some(s) if !s.is_empty() => Ok(Expiry::Session(s.into())),
                _ => Err("a session decision names its session".into()),
            },
            Some("until") => v["until"]
                .as_u64()
                .map(Expiry::Until)
                .ok_or_else(|| "an until decision names its time".into()),
            Some("until_revoked") => Ok(Expiry::UntilRevoked),
            _ => Err("how long is once, session, until or until_revoked".into()),
        }
    }

    /// The words on the prompt.
    pub fn words(&self, now: u64) -> String {
        match self {
            Expiry::Once => "just this once".into(),
            Expiry::Session(_) => "until you sign out".into(),
            Expiry::Until(t) => {
                let mins = t.saturating_sub(now).div_ceil(60).max(1);
                match mins {
                    1 => "for 1 minute".into(),
                    m if m < 120 => format!("for {m} minutes"),
                    m if m < 2880 => format!("for {} hours", m / 60),
                    m => format!("for {} days", m / 1440),
                }
            }
            Expiry::UntilRevoked => "until you turn it off in Settings".into(),
        }
    }

    /// Does it still hold, in this session, at this time? A once capability holds until it is used up, which its keeper
    /// records.
    pub fn in_force(&self, session: &str, now: u64) -> bool {
        match self {
            Expiry::Once | Expiry::UntilRevoked => true,
            Expiry::Session(s) => s == session,
            Expiry::Until(t) => now < *t,
        }
    }
}

/// An object, an action and an expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capability {
    pub grant: Grant,
    pub expiry: Expiry,
}

impl std::fmt::Display for Capability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.grant)?;
        match &self.expiry {
            Expiry::Once => write!(f, "@once"),
            Expiry::Session(s) => write!(f, "@session:{s}"),
            Expiry::Until(t) => write!(f, "@until:{t}"),
            Expiry::UntilRevoked => Ok(()),
        }
    }
}

/// Parse `<object>.<action>[@<expiry>]`, or say plainly what is wrong.
pub fn parse_capability(text: &str) -> Result<Capability, String> {
    let (grant, expiry) = match text.split_once('@') {
        None => (text, None),
        Some((g, e)) => (g, Some(e)),
    };
    let grant = parse(grant)?;
    let expiry = match expiry {
        None => Expiry::UntilRevoked,
        Some("once") => Expiry::Once,
        Some(e) => match e.split_once(':') {
            Some(("session", s)) if session_ok(s) => Expiry::Session(s.into()),
            Some(("session", _)) => {
                return Err(format!(
                    "{text:?}: a session is 1 to 64 letters, digits, _, - and ."
                ))
            }
            Some(("until", t)) if !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit()) => {
                Expiry::Until(
                    t.parse()
                        .map_err(|_| format!("{text:?}: the time is too large"))?,
                )
            }
            _ => {
                return Err(format!(
                    "{text:?}: the expiry is once, session:<id> or until:<unix seconds>"
                ))
            }
        },
    };
    Ok(Capability { grant, expiry })
}

/// A runtime capability is made only under the ceiling: a yes the signed manifest does not cover is refused here, before
/// anyone keeps it.
pub fn within(ceiling: &[Grant], cap: &Capability) -> Result<(), String> {
    if allows(ceiling, &cap.grant.object, cap.grant.access) {
        Ok(())
    } else {
        Err(format!(
            "{} is not in the app's signed manifest, so nothing can grant it",
            cap.grant
        ))
    }
}

/// A capability given: a yes or a no.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub allow: bool,
    pub cap: Capability,
}

/// The answer, and what it rests on (an index into the rules).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allowed(usize),
    /// outside the signed manifest
    NotInCeiling,
    /// a no in force that covers the request
    Denied(usize),
    /// nothing in force says either way
    Unset,
}

/// The one decision. In this order, so the order of the rules never matters:
/// 1. outside the ceiling: no;
/// 2. any no in force that covers the request: no;
/// 3. a yes in force that covers it: yes;
/// 4. otherwise undecided (a host that may ask, asks; one that may not, refuses).
pub fn decide(
    ceiling: &[Grant],
    rules: &[Rule],
    object: &str,
    access: Access,
    session: &str,
    now: u64,
) -> Decision {
    if !allows(ceiling, object, access) {
        return Decision::NotInCeiling;
    }
    let applies = |r: &Rule| {
        r.cap.expiry.in_force(session, now)
            && allows(std::slice::from_ref(&r.cap.grant), object, access)
    };
    if let Some(i) = rules.iter().position(|r| !r.allow && applies(r)) {
        return Decision::Denied(i);
    }
    match rules.iter().position(|r| r.allow && applies(r)) {
        Some(i) => Decision::Allowed(i),
        None => Decision::Unset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(v: &Value) -> Vec<Rule> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| Rule {
                allow: r["allow"].as_bool().unwrap(),
                cap: parse_capability(r["cap"].as_str().unwrap()).unwrap(),
            })
            .collect()
    }

    /// The shared cases, which `ciy/permissions.py` passes too.
    #[test]
    fn the_shared_capability_vectors() {
        let v: Value = serde_json::from_str(include_str!("../tests/capability_vectors.json"))
            .expect("capability_vectors.json");
        for c in v["parse"].as_array().unwrap() {
            let text = c["text"].as_str().unwrap();
            match (parse_capability(text), c["ok"].as_bool().unwrap()) {
                (Ok(cap), true) => assert_eq!(cap.to_string(), text, "round trip"),
                (Err(_), false) => {}
                (r, _) => panic!("{text}: {r:?}"),
            }
        }
        for c in v["within"].as_array().unwrap() {
            let ceiling: Vec<Grant> = c["ceiling"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| parse(g.as_str().unwrap()).unwrap())
                .collect();
            let cap = parse_capability(c["cap"].as_str().unwrap()).unwrap();
            assert_eq!(
                within(&ceiling, &cap).is_ok(),
                c["ok"].as_bool().unwrap(),
                "{c}"
            );
        }
        for c in v["decide"].as_array().unwrap() {
            let ceiling: Vec<Grant> = c["ceiling"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| parse(g.as_str().unwrap()).unwrap())
                .collect();
            let rules = caps(&c["rules"]);
            let want = parse(c["want"].as_str().unwrap()).unwrap();
            let got = decide(
                &ceiling,
                &rules,
                &want.object,
                want.access,
                c["session"].as_str().unwrap(),
                c["now"].as_u64().unwrap(),
            );
            let got = match got {
                Decision::Allowed(i) => format!("allowed:{i}"),
                Decision::NotInCeiling => "ceiling".into(),
                Decision::Denied(i) => format!("denied:{i}"),
                Decision::Unset => "unset".into(),
            };
            assert_eq!(got, c["decision"].as_str().unwrap(), "{c}");
        }
    }

    #[test]
    fn json_and_text_name_the_same_expiry() {
        for text in [
            "files.read",
            "files.read@once",
            "files.read@session:s1",
            "files.read@until:9",
        ] {
            let e = parse_capability(text).unwrap().expiry;
            assert_eq!(Expiry::from_json(&e.to_json()).unwrap(), e, "{text}");
        }
    }

    // ─── F05: Capability lifetime, delegation and revocation ────────────────
    // Revoking a grant (adding a deny rule) must stop access immediately,
    // even when an allow rule exists for the same object/action/session.
    #[test]
    fn f05_revocation_deny_rule_overrides_active_allow() {
        let ceiling = vec![parse("files.read").unwrap()];
        let rules = vec![
            Rule {
                allow: true,
                cap: parse_capability("files.read").unwrap(),
            },
            Rule {
                allow: false,
                cap: parse_capability("files.read").unwrap(),
            },
        ];
        let decision = decide(&ceiling, &rules, "files", Access::Read, "s1", 100);
        assert_eq!(
            decision,
            Decision::Denied(1),
            "deny rule must override active allow"
        );
    }

    #[test]
    fn f05_expired_deny_does_not_block() {
        let ceiling = vec![parse("files.read").unwrap()];
        let rules = vec![
            Rule {
                allow: true,
                cap: parse_capability("files.read").unwrap(),
            },
            Rule {
                allow: false,
                cap: parse_capability("files.read@until:50").unwrap(),
            },
        ];
        // At time 100, the deny rule expired at 50, so allow should win.
        let decision = decide(&ceiling, &rules, "files", Access::Read, "s1", 100);
        assert_eq!(
            decision,
            Decision::Allowed(0),
            "expired deny must not block"
        );
    }

    #[test]
    fn f05_session_scoped_revocation_only_applies_in_matching_session() {
        let ceiling = vec![parse("files.read").unwrap()];
        let rules = vec![
            Rule {
                allow: true,
                cap: parse_capability("files.read").unwrap(),
            },
            Rule {
                allow: false,
                cap: parse_capability("files.read@session:s2").unwrap(),
            },
        ];
        // In session s1, the deny is scoped to s2, so allow wins.
        let d1 = decide(&ceiling, &rules, "files", Access::Read, "s1", 100);
        assert_eq!(
            d1,
            Decision::Allowed(0),
            "deny in other session must not block"
        );
        // In session s2, the deny applies.
        let d2 = decide(&ceiling, &rules, "files", Access::Read, "s2", 100);
        assert_eq!(d2, Decision::Denied(1), "deny in same session must block");
    }

    // -- Edge and error path tests --

    #[test]
    fn expiry_words_boundary_values() {
        // 1 minute exactly
        assert_eq!(Expiry::Until(61).words(1), "for 1 minute");
        // 119 minutes (just under 2 hours)
        assert_eq!(Expiry::Until(1 + 119 * 60).words(1), "for 119 minutes");
        // 120 minutes = 2 hours
        assert_eq!(Expiry::Until(1 + 120 * 60).words(1), "for 2 hours");
        // 2879 minutes (just under 2 days)
        assert_eq!(Expiry::Until(1 + 2879 * 60).words(1), "for 47 hours");
        // 2880 minutes = 2 days
        assert_eq!(Expiry::Until(1 + 2880 * 60).words(1), "for 2 days");
        // Once and UntilRevoked
        assert_eq!(Expiry::Once.words(0), "just this once");
        assert_eq!(
            Expiry::UntilRevoked.words(0),
            "until you turn it off in Settings"
        );
        assert_eq!(Expiry::Session("s1".into()).words(0), "until you sign out");
    }

    #[test]
    fn expiry_in_force_session_mismatch() {
        assert!(!Expiry::Session("s1".into()).in_force("s2", 100));
        assert!(Expiry::Session("s1".into()).in_force("s1", 100));
    }

    #[test]
    fn expiry_in_force_until_boundary() {
        assert!(Expiry::Until(100).in_force("s", 99));
        assert!(!Expiry::Until(100).in_force("s", 100));
        assert!(!Expiry::Until(100).in_force("s", 101));
    }

    #[test]
    fn expiry_in_force_once_and_revoked_always_true() {
        assert!(Expiry::Once.in_force("", 0));
        assert!(Expiry::Once.in_force("any", u64::MAX));
        assert!(Expiry::UntilRevoked.in_force("", 0));
        assert!(Expiry::UntilRevoked.in_force("any", u64::MAX));
    }

    #[test]
    fn parse_capability_invalid_session_chars() {
        assert!(parse_capability("files.read@session:bad space").is_err());
        assert!(parse_capability("files.read@session:bad!char").is_err());
    }

    #[test]
    fn parse_capability_empty_session_rejected() {
        assert!(parse_capability("files.read@session:").is_err());
    }

    #[test]
    fn parse_capability_invalid_expiry_format() {
        assert!(parse_capability("files.read@invalid").is_err());
        assert!(parse_capability("files.read@until:abc").is_err());
        assert!(parse_capability("files.read@unknown:value").is_err());
    }

    #[test]
    fn parse_capability_no_expiry_defaults_to_until_revoked() {
        let cap = parse_capability("files.read").unwrap();
        assert_eq!(cap.expiry, Expiry::UntilRevoked);
    }

    #[test]
    fn capability_display_all_expiry_variants() {
        assert_eq!(
            Capability {
                grant: parse("files.read").unwrap(),
                expiry: Expiry::Once
            }
            .to_string(),
            "files.read@once"
        );
        assert_eq!(
            Capability {
                grant: parse("files.read").unwrap(),
                expiry: Expiry::Session("s1".into())
            }
            .to_string(),
            "files.read@session:s1"
        );
        assert_eq!(
            Capability {
                grant: parse("files.read").unwrap(),
                expiry: Expiry::Until(12345)
            }
            .to_string(),
            "files.read@until:12345"
        );
        assert_eq!(
            Capability {
                grant: parse("files.read").unwrap(),
                expiry: Expiry::UntilRevoked
            }
            .to_string(),
            "files.read"
        );
    }

    #[test]
    fn decision_variants_distinct() {
        assert_ne!(Decision::NotInCeiling, Decision::Unset);
        assert_ne!(Decision::Allowed(0), Decision::Denied(0));
        assert_ne!(Decision::Allowed(0), Decision::Unset);
        assert_ne!(Decision::Denied(0), Decision::NotInCeiling);
    }

    #[test]
    fn within_outside_ceiling_returns_error() {
        let ceiling = vec![parse("files.read").unwrap()];
        let cap = parse_capability("calendar.write").unwrap();
        assert!(within(&ceiling, &cap).is_err());
    }

    #[test]
    fn within_inside_ceiling_returns_ok() {
        let ceiling = vec![parse("files.read").unwrap(), parse("files.write").unwrap()];
        let cap = parse_capability("files.read").unwrap();
        assert!(within(&ceiling, &cap).is_ok());
    }

    #[test]
    fn decide_empty_rules_returns_unset() {
        let ceiling = vec![parse("files.read").unwrap()];
        assert_eq!(
            decide(&ceiling, &[], "files", Access::Read, "s", 100),
            Decision::Unset
        );
    }

    #[test]
    fn from_json_invalid_kind_returns_error() {
        assert!(Expiry::from_json(&json!({"kind": "invalid"})).is_err());
        assert!(Expiry::from_json(&json!({})).is_err());
        assert!(Expiry::from_json(&json!({"kind": "session"})).is_err()); // missing session field
        assert!(Expiry::from_json(&json!({"kind": "until"})).is_err()); // missing until field
    }
}
