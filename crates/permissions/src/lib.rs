//! SEC2: permissions are scoped lists signed into the manifest, naming the object, with read and write separate.
//!
//! A manifest's `permissions` is a list of strings `<object>.<access>`:
//! - `<access>` is `read` or `write`. They are separate: `write` does not let an app read, nor `read` write.
//! - `<object>` names what is read or written, in lower-case dotted segments (`files`, `metadata.layout`,
//!   `calendar`). A grant on an object covers the objects under it: `metadata.write` covers `metadata.layout`.
//! - Nothing else: no bare names (`files`), no other verbs, no wildcards, no `admin`, `all`, `any` or `root`
//!   object, and no `admin: true` anywhere in the manifest.
//!
//! The manifest is one of the files the package's signature covers (devkit's packer), so the list is signed with
//! the code: a host reads it from the verified manifest only. The same rules are in `ciy/permissions.py`; both
//! are tested against `tests/vectors.json`.
use serde_json::Value;

pub mod capability;
#[cfg(feature = "service")]
pub mod consent;
pub mod peer;
#[cfg(feature = "service")]
pub mod first_use;
pub mod mic_input;
#[cfg(feature = "service")]
pub mod portal;
#[cfg(feature = "service")]
pub mod service;
pub mod transfer;

/// Read or write, never both in one grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access {
    Read,
    Write,
}

impl Access {
    pub fn as_str(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Write => "write",
        }
    }
}

/// One scoped permission: an object and an access.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Grant {
    pub object: String,
    pub access: Access,
}

impl std::fmt::Display for Grant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.object, self.access.as_str())
    }
}

/// Object names that would stand for everything; a manifest may not ask for them.
pub const FORBIDDEN_OBJECTS: &[&str] = &["admin", "all", "any", "root", "everything", "*"];

fn segment_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// Parse one entry, or say plainly what is wrong with it.
pub fn parse(entry: &str) -> Result<Grant, String> {
    if entry.len() > 96 {
        return Err(format!("{entry:?} is longer than 96 characters"));
    }
    let Some((object, access)) = entry.rsplit_once('.') else {
        return Err(format!(
            "{entry:?} does not say read or write: ask for {entry}.read or {entry}.write"
        ));
    };
    let access = match access {
        "read" => Access::Read,
        "write" => Access::Write,
        other => {
            return Err(format!(
                "{entry:?}: the access is read or write, not {other:?}"
            ))
        }
    };
    for seg in object.split('.') {
        if FORBIDDEN_OBJECTS.contains(&seg) {
            return Err(format!(
                "{entry:?}: {seg:?} does not name an object; ask for what the app reads or writes"
            ));
        }
        if !segment_ok(seg) {
            return Err(format!(
                "{entry:?}: an object is lower-case letters, digits, _ and -, in dotted parts"
            ));
        }
    }
    Ok(Grant {
        object: object.to_string(),
        access,
    })
}

/// `admin: true` (or `"true"`) anywhere in a manifest, as a JSON pointer.
pub fn admin_flag(v: &Value) -> Option<String> {
    fn walk(v: &Value, at: &str) -> Option<String> {
        match v {
            Value::Object(m) => m.iter().find_map(|(k, x)| {
                let here = format!("{at}/{k}");
                let on = matches!(x, Value::Bool(true)) || x.as_str() == Some("true");
                if k.eq_ignore_ascii_case("admin") && on {
                    Some(here)
                } else {
                    walk(x, &here)
                }
            }),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .find_map(|(i, x)| walk(x, &format!("{at}/{i}"))),
            _ => None,
        }
    }
    walk(v, "")
}

/// The permissions of a manifest, checked: every entry scoped, none twice, no `admin: true`. A manifest without
/// `permissions` asks for nothing.
pub fn of_manifest(m: &Value) -> Result<Vec<Grant>, Vec<String>> {
    let mut errors = vec![];
    if let Some(at) = admin_flag(m) {
        errors.push(format!(
            "{at}: admin: true is not a permission; list what the app reads and writes"
        ));
    }
    let mut out: Vec<Grant> = vec![];
    match m.get("permissions") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => {
            for e in list {
                match e.as_str().map(parse) {
                    Some(Ok(g)) if out.contains(&g) => errors.push(format!("{g} is listed twice")),
                    Some(Ok(g)) => out.push(g),
                    Some(Err(why)) => errors.push(why),
                    None => errors.push(format!(
                        "{e} is not a permission: each is a string <object>.read or <object>.write"
                    )),
                }
            }
        }
        Some(_) => errors.push("permissions is a list of <object>.read and <object>.write".into()),
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// Does a set of grants allow `access` to `object`? A grant on the object or on one above it does; the other
/// access never does.
pub fn allows(grants: &[Grant], object: &str, access: Access) -> bool {
    grants.iter().any(|g| {
        g.access == access
            && (g.object == object
                || (object.len() > g.object.len()
                    && object.starts_with(g.object.as_str())
                    && object.as_bytes()[g.object.len()] == b'.'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The shared cases (`tests/vectors.json`), which `ciy/permissions.py` passes too.
    #[test]
    fn the_shared_vectors() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/vectors.json")).expect("vectors.json");
        for c in v["parse"].as_array().unwrap() {
            let entry = c["entry"].as_str().unwrap();
            match (parse(entry), c["ok"].as_bool().unwrap()) {
                (Ok(g), true) => assert_eq!(g.to_string(), entry),
                (Err(_), false) => {}
                (r, _) => panic!("{entry}: {r:?}"),
            }
        }
        for c in v["allows"].as_array().unwrap() {
            let grants: Vec<Grant> = c["grants"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| parse(g.as_str().unwrap()).unwrap())
                .collect();
            let access = if c["access"] == "read" {
                Access::Read
            } else {
                Access::Write
            };
            assert_eq!(
                allows(&grants, c["object"].as_str().unwrap(), access),
                c["allowed"].as_bool().unwrap(),
                "{c}"
            );
        }
        for c in v["manifests"].as_array().unwrap() {
            assert_eq!(
                of_manifest(&c["manifest"]).is_ok(),
                c["ok"].as_bool().unwrap(),
                "{c}"
            );
        }
    }

    #[test]
    fn messages_say_what_to_ask_for() {
        let e = parse("files").unwrap_err();
        assert!(e.contains("files.read or files.write"), "{e}");
        let e = of_manifest(&json!({"roles": [{"name": "x", "admin": true}]})).unwrap_err();
        assert!(e[0].starts_with("/roles/0/admin"), "{e:?}");
    }

    #[test]
    fn admin_flag_finds_true_at_any_depth() {
        // top-level admin: true
        assert_eq!(admin_flag(&json!({"admin": true})), Some("/admin".into()));
        // nested in object
        assert_eq!(
            admin_flag(&json!({"roles": [{"name": "x", "admin": true}]})),
            Some("/roles/0/admin".into())
        );
        // string "true" also counts
        assert_eq!(
            admin_flag(&json!({"config": {"admin": "true"}})),
            Some("/config/admin".into())
        );
        // false is not flagged
        assert!(admin_flag(&json!({"admin": false})).is_none());
        // absent
        assert!(admin_flag(&json!({"name": "x"})).is_none());
        // case-insensitive key
        assert_eq!(admin_flag(&json!({"Admin": true})), Some("/Admin".into()));
    }

    // -- Edge and error path tests --

    #[test]
    fn access_as_str_both_variants() {
        assert_eq!(Access::Read.as_str(), "read");
        assert_eq!(Access::Write.as_str(), "write");
    }

    #[test]
    fn grant_display_format() {
        let g = Grant {
            object: "files".into(),
            access: Access::Read,
        };
        assert_eq!(g.to_string(), "files.read");
        let g2 = Grant {
            object: "metadata.layout".into(),
            access: Access::Write,
        };
        assert_eq!(g2.to_string(), "metadata.layout.write");
    }

    #[test]
    fn forbidden_objects_constant_contents() {
        assert!(FORBIDDEN_OBJECTS.contains(&"admin"));
        assert!(FORBIDDEN_OBJECTS.contains(&"all"));
        assert!(FORBIDDEN_OBJECTS.contains(&"any"));
        assert!(FORBIDDEN_OBJECTS.contains(&"root"));
        assert!(FORBIDDEN_OBJECTS.contains(&"everything"));
        assert!(FORBIDDEN_OBJECTS.contains(&"*"));
        assert_eq!(FORBIDDEN_OBJECTS.len(), 6);
    }

    #[test]
    fn parse_segment_over_32_chars_rejected() {
        let long_seg = "a".repeat(33);
        let entry = format!("{long_seg}.read");
        assert!(parse(&entry).is_err());
    }

    #[test]
    fn parse_segment_exactly_32_chars_accepted() {
        let seg = "a".repeat(32);
        let entry = format!("{seg}.read");
        assert!(parse(&entry).is_ok());
    }

    #[test]
    fn parse_entry_over_96_chars_rejected() {
        let entry = "a".repeat(97);
        assert!(parse(&entry).is_err());
    }

    #[test]
    fn parse_uppercase_segment_rejected() {
        assert!(parse("Files.read").is_err());
        assert!(parse("files.Read").is_err());
    }

    #[test]
    fn parse_invalid_access_verb() {
        let err = parse("files.execute").unwrap_err();
        assert!(err.contains("read or write"));
        assert!(err.contains("execute"));
    }

    #[test]
    fn of_manifest_non_array_permissions_rejected() {
        let errs = of_manifest(&json!({"permissions": "files.read"})).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("list")));
    }

    #[test]
    fn of_manifest_null_permissions_is_empty() {
        let grants = of_manifest(&json!({"permissions": null})).unwrap();
        assert!(grants.is_empty());
    }

    #[test]
    fn of_manifest_missing_permissions_is_empty() {
        let grants = of_manifest(&json!({"name": "app"})).unwrap();
        assert!(grants.is_empty());
    }

    #[test]
    fn of_manifest_duplicate_grant_rejected() {
        let errs = of_manifest(&json!({"permissions": ["files.read", "files.read"]})).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("listed twice")));
    }

    #[test]
    fn of_manifest_non_string_in_list_rejected() {
        let errs = of_manifest(&json!({"permissions": [42]})).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("not a permission")));
    }

    #[test]
    fn allows_prefix_must_be_dotted_child() {
        let grants = vec![parse("files.read").unwrap()];
        // "files_extra" starts with "files" but is not a dotted child
        assert!(!allows(&grants, "files_extra", Access::Read));
        // "files.sub" is a dotted child
        assert!(allows(&grants, "files.sub", Access::Read));
        // exact match
        assert!(allows(&grants, "files", Access::Read));
    }

    #[test]
    fn allows_wrong_access_never_matches() {
        let grants = vec![parse("files.read").unwrap()];
        assert!(!allows(&grants, "files", Access::Write));
        assert!(!allows(&grants, "files.sub", Access::Write));
    }

    #[test]
    fn allows_empty_grants_denies_everything() {
        assert!(!allows(&[], "files", Access::Read));
        assert!(!allows(&[], "anything", Access::Write));
    }

    #[test]
    fn admin_flag_empty_object_returns_none() {
        assert!(admin_flag(&json!({})).is_none());
    }

    #[test]
    fn admin_flag_array_without_admin_returns_none() {
        assert!(admin_flag(&json!([1, 2, 3])).is_none());
    }

    #[test]
    fn admin_flag_admin_false_string_not_flagged() {
        assert!(admin_flag(&json!({"admin": "false"})).is_none());
        assert!(admin_flag(&json!({"admin": 0})).is_none());
    }
}
