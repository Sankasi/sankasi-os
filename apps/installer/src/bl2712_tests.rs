//! BL2712: the first account gets one of the sixteen default avatars at install (docs/design/avatars.md 3): a dry run says which motif and
//! for whom, a named motif is used as named, and the files an install writes (`~/.face` and the AccountsService icon) are a 256 px PNG
//! of that motif.
use crate::install::{avatar_files, run_with_progress, InstallConfig, Runner};

fn cfg(user: &str, avatar: &str) -> InstallConfig {
    InstallConfig { target_disk: "/dev/vda".into(), username: user.into(), full_name: "Ann Lee".into(), avatar: avatar.into(), ..Default::default() }
}

#[test]
fn bl2712_a_dry_run_names_the_motif_for_the_first_account_and_a_named_motif_is_used() {
    let mut r = Runner::new(true);
    let res = run_with_progress(&mut r, &cfg("ann", "cat"), None);
    assert!(res.failed_step_index.is_none(), "the dry run completes");
    let log = r.log().join("\n");
    assert!(log.contains("avatar: cat for ann"), "the named motif is the one given: {log}");
    // drawn at random: one of the sixteen
    let mut r = Runner::new(true);
    run_with_progress(&mut r, &cfg("bob", ""), None);
    let log = r.log().join("\n");
    let line = log.lines().find(|l| l.contains("avatar: ") && l.contains(" for bob")).expect("an avatar line");
    assert!(sankasi_avatars::NAMES.iter().any(|n| line.contains(&format!("avatar: {n} for bob"))), "{line}");
    // an OEM install (no account) draws none
    let mut r = Runner::new(true);
    run_with_progress(&mut r, &cfg("", ""), None);
    assert!(!r.log().join("\n").contains("avatar: "), "no account, no avatar");
}

#[test]
fn bl2712_the_install_writes_the_face_and_the_accountsservice_icon_as_png_of_the_motif() {
    let root = std::env::temp_dir().join(format!("bl2712-inst-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("home/ann")).unwrap();
    avatar_files(&root, "ann", "planet").unwrap();
    let png = sankasi_avatars::png_256("planet").unwrap();
    assert_eq!(std::fs::read(root.join("home/ann/.face")).unwrap(), png);
    assert_eq!(std::fs::read(root.join("var/lib/AccountsService/icons/ann")).unwrap(), png);
    let users = std::fs::read_to_string(root.join("var/lib/AccountsService/users/ann")).unwrap();
    assert!(users.contains("Icon=/var/lib/AccountsService/icons/ann"), "{users}");
    let _ = std::fs::remove_dir_all(&root);
}
