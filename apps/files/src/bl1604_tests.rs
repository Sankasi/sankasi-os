//! BL1604: permissions on real temp files.
use crate::perms::*;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

#[test]
fn mode_rw_r_dashes_renders_as_three_bit_groups_with_text_and_glyphs() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f.txt");
    fs::write(&p, "x").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let v = view(&p, &Who::current()).unwrap();
    assert_eq!(mode_string(v.mode), "rw-r-----");
    let rows = rows(v.mode, v.is_dir);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().map(|r| r.bits.as_str()).collect::<Vec<_>>(), ["rw-", "r--", "---"]);
    assert_eq!(rows[0].scope.label(), "Owner");
    let owner = &rows[0].cells;
    assert_eq!((owner[0].label, owner[0].glyph, owner[0].state_text), ("Read", "\u{2713}", "allowed"));
    assert_eq!((owner[2].label, owner[2].glyph, owner[2].state_text), ("Run", "\u{2715}", "not allowed"));
    assert!(rows[2].cells.iter().all(|c| !c.granted && c.glyph == "\u{2715}" && c.state_text == "not allowed"));
    // folders use folder words
    assert_eq!(super::perms::rows(0o755, true)[0].cells[2].label, "Open");
    assert_eq!(parse_mode_string("rw-r-----"), Some(0o640));
    assert_eq!(parse_mode_string("rwxrwxrwx"), Some(0o777));
    assert_eq!(parse_mode_string("rw-r----"), None);
    assert_eq!(parse_mode_string("wr-r-----"), None);
}

#[test]
fn effective_access_is_shown_before_editing_and_follows_owner_group_others() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f.txt");
    fs::write(&p, "x").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let m = fs::metadata(&p).unwrap();
    let me = view(&p, &Who { uid: m.uid(), gids: vec![m.gid()] }).unwrap();
    if m.uid() != 0 {
        assert_eq!(me.access.sentence(false), "You can read and write (as owner).");
    }
    let group = Who { uid: m.uid() + 4242, gids: vec![m.gid()] };
    let a = effective_access(0o640, m.uid(), m.gid(), &group, false);
    assert_eq!((a.read, a.write, a.execute, a.via), (true, false, false, Scope::Group));
    assert_eq!(a.sentence(false), "You can read (through the group).");
    let other = Who { uid: m.uid() + 4242, gids: vec![m.gid() + 1] };
    let a = effective_access(0o640, m.uid(), m.gid(), &other, false);
    assert_eq!(a.sentence(false), "You have no access (as someone else).");
    // the owner bits win even when the group would allow more
    let a = effective_access(0o070, 1000, 50, &Who { uid: 1000, gids: vec![50] }, false);
    assert!(!a.read);
    // root keeps read and write, and run only where something is executable (or a folder)
    let root = Who { uid: 0, gids: vec![0] };
    assert!(effective_access(0o600, 1, 1, &root, false).write);
    assert!(!effective_access(0o600, 1, 1, &root, false).execute);
    assert!(effective_access(0o600, 1, 1, &root, true).execute);
}

#[test]
fn editing_to_0644_calls_chmod_and_the_bits_round_trip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f.txt");
    fs::write(&p, "x").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(set_mode(&p, 0o644), Ok(0o644));
    assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o7777, 0o644);
    assert_eq!(mode_string(view(&p, &Who::current()).unwrap().mode), "rw-r--r--");
    // toggling single bits through the helpers and back
    let m = with_bit(0o644, Scope::Others, Bit::Write, true);
    assert_eq!(m, 0o646);
    set_mode(&p, m).unwrap();
    assert!(has(view(&p, &Who::current()).unwrap().mode, Scope::Others, Bit::Write));
    set_mode(&p, with_bit(m, Scope::Others, Bit::Write, false)).unwrap();
    assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o644);
    for mode in [0o000, 0o400, 0o755, 0o777, 0o2750, 0o1777] {
        assert_eq!(set_mode(&p, mode), Ok(mode), "{mode:o}");
    }
    assert!(set_mode(&p, 0o10000).is_err());
    assert!(set_mode(&d.path().join("missing"), 0o644).is_err());
}

struct Mock {
    allow: Option<(String, Vec<(String, String)>)>,
    asked: RefCell<Vec<(String, Vec<(String, String)>)>>,
}

impl Authorizer for Mock {
    fn authorize(&self, action_id: &str, details: &[(String, String)]) -> bool {
        self.asked.borrow_mut().push((action_id.to_string(), details.to_vec()));
        matches!(&self.allow, Some((a, d)) if a == action_id && d.as_slice() == details)
    }
}

#[test]
fn chown_goes_through_a_polkit_check_naming_the_exact_operation_and_is_denied_without_it() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f.txt");
    fs::write(&p, "x").unwrap();
    let m = fs::metadata(&p).unwrap();
    let req = ChownRequest { path: p.clone(), new_uid: Some(m.uid()), new_gid: Some(m.gid()) };
    assert_eq!(req.action_id(), "org.sankasi.files.change-owner-and-group");
    // no authorisation: denied, the check named the exact operation
    let deny = Mock { allow: None, asked: RefCell::new(vec![]) };
    assert_eq!(chown(&req, &deny), Err(ChownError::Denied));
    let asked = deny.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "org.sankasi.files.change-owner-and-group");
    assert!(asked[0].1.contains(&("path".to_string(), p.to_string_lossy().to_string())));
    assert!(asked[0].1.contains(&("new_uid".to_string(), m.uid().to_string())));
    assert!(asked[0].1.contains(&("new_gid".to_string(), m.gid().to_string())));
    drop(asked);
    // authorised for exactly this operation: it goes through
    let ok = Mock { allow: Some((req.action_id().to_string(), req.details())), asked: RefCell::new(vec![]) };
    assert_eq!(chown(&req, &ok), Ok(()));
    // an authorisation for a different operation (other group, or only the owner) does not carry over
    let other_gid = ChownRequest { path: p.clone(), new_uid: Some(m.uid()), new_gid: Some(m.gid() + 1) };
    assert_eq!(chown(&other_gid, &ok), Err(ChownError::Denied));
    let only_owner = ChownRequest { path: p.clone(), new_uid: Some(m.uid()), new_gid: None };
    assert_eq!(only_owner.action_id(), "org.sankasi.files.change-owner");
    assert_eq!(chown(&only_owner, &ok), Err(ChownError::Denied));
    let only_group = ChownRequest { path: p.clone(), new_uid: None, new_gid: Some(m.gid()) };
    assert_eq!(only_group.action_id(), "org.sankasi.files.change-group");
    // ownership untouched by the denied attempts
    assert_eq!(fs::metadata(&p).unwrap().uid(), m.uid());
    assert_eq!(fs::metadata(&p).unwrap().gid(), m.gid());
}

#[test]
fn permission_and_destructive_actions_carry_text_and_an_icon_name() {
    for a in ["chmod", "chown", "chgrp", "recursive"] {
        let (text, icon) = action_label(a).unwrap();
        assert!(!text.is_empty() && !icon.is_empty(), "{a}");
    }
    assert!(action_label("chown").unwrap().0.contains("authorisation"));
    assert_eq!(action_label("nope"), None);
}

/// A directory holding a fake `pkcheck` that logs its arguments and exits with `code`.
fn mock_pkcheck(code: i32) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let script = d.path().join("pkcheck");
    fs::write(&script, format!("#!/bin/sh\necho \"$@\" >> \"${{0%/*}}/args.log\"\nexit {code}\n")).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    d
}

fn polkit_request(dir: &std::path::Path) -> (ChownRequest, std::path::PathBuf) {
    let p = dir.join("f.txt");
    fs::write(&p, "x").unwrap();
    let m = fs::metadata(&p).unwrap();
    (ChownRequest { path: p.clone(), new_uid: Some(m.uid()), new_gid: Some(m.gid()) }, p)
}

#[test]
fn the_pkcheck_authoriser_handles_yes_no_and_cancel_from_a_mock_binary_on_path() {
    let work = tempfile::tempdir().unwrap();
    let (req, p) = polkit_request(work.path());
    let before = fs::metadata(&p).unwrap().uid();

    // yes: exit 0, the chown goes through and pkcheck was asked for the exact action and details
    let yes = mock_pkcheck(0);
    let auth = PolkitAuthorizer::with_path(yes.path());
    assert_eq!(auth.decide(req.action_id(), &req.details()), AuthDecision::Yes);
    assert_eq!(chown(&req, &auth), Ok(()));
    let log = fs::read_to_string(yes.path().join("args.log")).unwrap();
    assert!(log.contains("--action-id org.sankasi.files.change-owner-and-group"), "{log}");
    assert!(log.contains(&format!("--detail path {}", p.display())), "{log}");
    assert!(log.contains("--detail new_uid") && log.contains("--detail new_gid"), "{log}");
    assert!(log.contains("--allow-user-interaction"));

    // no: exit 1, refused, ownership untouched
    let no = mock_pkcheck(1);
    let auth = PolkitAuthorizer::with_path(no.path());
    assert_eq!(chown(&req, &auth), Err(ChownError::Denied));
    assert_eq!(fs::metadata(&p).unwrap().uid(), before);

    // cancel: the person dismissed the prompt (pkcheck exit 3), reported as cancelled, nothing changed
    let cancel = mock_pkcheck(3);
    let auth = PolkitAuthorizer::with_path(cancel.path());
    assert_eq!(chown(&req, &auth), Err(ChownError::Cancelled));
    assert_eq!(fs::metadata(&p).unwrap().uid(), before);

    // no pkcheck at all behaves as refusal, never as permission
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(chown(&req, &PolkitAuthorizer::with_path(empty.path())), Err(ChownError::Denied));
}

#[test]
fn chmod_on_someone_elses_item_needs_its_own_authorisation_but_not_on_your_own() {
    let work = tempfile::tempdir().unwrap();
    let (_, p) = polkit_request(work.path());
    // own file: no prompt at all (the mock would refuse)
    let no = mock_pkcheck(1);
    assert_eq!(chmod_authorised(&p, 0o600, &PolkitAuthorizer::with_path(no.path())), Ok(0o600));
    assert!(!no.path().join("args.log").exists(), "owners are not asked");
    assert_eq!(CHMOD_ACTION, "org.sankasi.files.change-permissions");
}

#[test]
fn the_polkit_policy_file_names_every_action_with_auth_admin_keep() {
    let policy = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/polkit/org.sankasi.files.policy")).unwrap();
    for id in ["org.sankasi.files.change-owner", "org.sankasi.files.change-group", "org.sankasi.files.change-owner-and-group", CHMOD_ACTION, crate::rootmode::ACTION] {
        assert!(policy.contains(&format!("<action id=\"{id}\">")), "{id}");
    }
    assert_eq!(policy.matches("<allow_active>auth_admin_keep</allow_active>").count(), 5, "the four ownership and permission actions and BL1992 browse-root");
    assert!(!policy.contains("<allow_any>yes") && !policy.contains("<allow_active>yes"));
    // every id the code can ask for is declared
    let asks = [
        ChownRequest { path: "/x".into(), new_uid: Some(1), new_gid: None },
        ChownRequest { path: "/x".into(), new_uid: None, new_gid: Some(1) },
        ChownRequest { path: "/x".into(), new_uid: Some(1), new_gid: Some(1) },
    ];
    for r in asks {
        assert!(policy.contains(&format!("\"{}\"", r.action_id())));
    }
    let deb = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/build-deb.sh")).unwrap();
    assert!(deb.contains("polkit/org.sankasi.files.policy\" \"$STG/usr/share/polkit-1/actions/org.sankasi.files.policy\""));
}
