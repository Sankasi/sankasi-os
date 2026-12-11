//! BL1666: split view target awareness through the real frame and real clicks.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::panes::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn split_fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("a.bin"), vec![1u8; 2048]).unwrap();
    fs::write(src.join("b.bin"), vec![2u8; 4096]).unwrap();
    fs::write(src.join("c.bin"), vec![3u8; 1000]).unwrap();
    (t, src, dst)
}

fn open_split(src: &Path, dst: &Path) -> Win {
    let mut w = Win::new(src);
    w.model.toggle_split();
    w.model.navigate_split(dst.to_str().unwrap());
    w.draw();
    w
}

#[test]
fn a_read_only_fixture_shows_its_badge_and_a_writable_one_does_not() {
    let ro = PaneInfo::from_parts(Path::new("/media/usb"), true, true, Some(12 << 30), "vfat".into());
    assert!(ro.read_only);
    assert_eq!(ro.badges(), "\u{1F512} Read-only | 12.0 GB free | vfat");
    assert!(ro.read_only_reason.unwrap().contains("read-only"));
    let rw = PaneInfo::from_parts(Path::new("/home/me"), false, true, Some(1 << 30), "ext4".into());
    assert_eq!(rw.badges(), "1.0 GB free | ext4");
    let noperm = PaneInfo::from_parts(Path::new("/x"), false, false, None, "ext4".into());
    assert!(noperm.read_only && noperm.read_only_reason.unwrap().contains("permission"));
    // a real folder: type and free space come from the system
    let (_t, src, _d) = split_fixture();
    let real = PaneInfo::probe(&src);
    assert!(!real.fs_type.is_empty() && real.fs_type != "unknown");
    assert!(real.free.is_some() && !real.read_only);
}

#[test]
fn the_footer_summary_numbers_match_the_fixture() {
    let (_t, src, dst) = split_fixture();
    let mut w = open_split(&src, &dst);
    w.select("b.bin");
    let s = w.model.split_selection_summary();
    assert_eq!((s.count, s.bytes, s.checksum_available), (1, 4096, true));
    assert_eq!(s.text(), "Selected: 1 item | 4 KB | SHA-256 available");
    w.model.select_all();
    let s = w.model.split_selection_summary();
    assert_eq!((s.count, s.bytes), (3, 2048 + 4096 + 1000));
    assert_eq!(s.text(), "Selected: 3 items | 7 KB | SHA-256 available");
    // headers for both panes come from the real locations
    assert_eq!(w.model.split_pane_info(0).unwrap().path, src);
    assert_eq!(w.model.split_pane_info(1).unwrap().path, dst);
    assert!(w.model.split_pane_info(1).unwrap().badges().contains("free"));
}

#[test]
fn copy_is_disabled_with_a_reason_when_the_target_is_read_only() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (_t, src, dst) = split_fixture();
    fs::set_permissions(&dst, fs::Permissions::from_mode(0o555)).unwrap();
    let mut w = open_split(&src, &dst);
    w.select("a.bin");
    assert!(w.model.split_pane_info(1).unwrap().read_only);
    assert!(w.model.split_pane_info(1).unwrap().badges().contains("Read-only"));
    let reason = w.model.split_action_state().unwrap_err();
    assert!(reason.contains("read-only"), "{reason}");
    assert!(!w.registered(&Act::SplitCopy) && !w.registered(&Act::SplitMove), "the buttons are not live");
    w.model.split_transfer(true); // even asked directly it refuses
    assert!(fs::read_dir(&dst).unwrap().next().is_none());
    assert!(w.model.error_message.as_deref().unwrap_or("").contains("read-only"));
    fs::set_permissions(&dst, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn copy_and_move_buttons_do_real_work_from_the_active_pane_to_the_other() {
    let (_t, src, dst) = split_fixture();
    let mut w = open_split(&src, &dst);
    // nothing selected: disabled with a reason
    w.select("a.bin");
    assert!(w.model.split_action_state().is_ok());
    assert!(w.registered(&Act::SplitCopy) && w.registered(&Act::SplitMove));
    assert!(w.click(&Act::SplitCopy));
    assert_eq!(fs::read(dst.join("a.bin")).unwrap(), vec![1u8; 2048]);
    assert!(src.join("a.bin").exists(), "Copy keeps the original");
    assert!(w.model.op_notice.as_deref().unwrap_or("").starts_with("Copied 1 item"), "notice {:?} error {:?}", w.model.op_notice, w.model.error_message);
    // Move
    w.select("b.bin");
    assert!(w.click(&Act::SplitMove));
    assert_eq!(fs::read(dst.join("b.bin")).unwrap(), vec![2u8; 4096]);
    assert!(!src.join("b.bin").exists(), "Move takes it away");
    // an existing name is never overwritten
    fs::write(dst.join("c.bin"), "OLD").unwrap();
    w.select("c.bin");
    w.click(&Act::SplitCopy);
    assert_eq!(fs::read_to_string(dst.join("c.bin")).unwrap(), "OLD");
    assert!(w.model.error_message.is_some());
}

#[test]
fn nothing_selected_or_no_room_explains_itself() {
    let sel = SelectionSummary::of(&[]);
    let target = PaneInfo::from_parts(Path::new("/t"), false, true, Some(100), "ext4".into());
    assert!(action_state(&sel, &target).unwrap_err().contains("Select something"));
    let big = SelectionSummary::of(&[("/a".into(), false, 1000)]);
    assert!(action_state(&big, &target).unwrap_err().contains("only 100 B free"));
    let dirs = SelectionSummary::of(&[("/d".into(), true, 10)]);
    assert!(!dirs.checksum_available);
}

/// BL5322: split-pane footer badges include a pane label ("Left:" / "Right:")
/// so filesystem mount information explains its placement — not bare
/// "Home | 12 GB free | ext4" but "Left: Home | 12 GB free | ext4".
#[test]
fn bl5322_split_pane_footer_has_pane_label_prefix() {
    // Structural: the main.rs split-pane rendering loop prefixes each pane's
    // badges text with "Left:" or "Right:" before the folder name.
    let src = include_str!("main.rs");
    let split_block = src.find("BL5322: prefix pane label")
        .expect("BL5322: pane label prefix code must exist in main.rs");
    let after = &src[split_block..split_block + 400];
    assert!(after.contains("pane_label"), "BL5322: pane_label variable must be defined");
    assert!(after.contains("\"Left\"") && after.contains("\"Right\""),
        "BL5322: pane labels must be Left/Right");
    assert!(after.contains("{pane_label}: {name}"),
        "BL5322: format string must include pane_label prefix before name");
}
