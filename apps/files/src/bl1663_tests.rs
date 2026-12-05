//! BL1663 / BL1664: links and inodes on real temp files, driven through the real keys.
use crate::batch2_harness::*;
use crate::links::*;
use std::fs;
use std::os::unix::fs::symlink;
use std::time::{Duration, Instant};

#[test]
fn a_valid_dangling_looping_and_relative_link_are_told_apart() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    fs::write(p.join("real.txt"), "x").unwrap();
    fs::create_dir(p.join("sub")).unwrap();
    symlink(p.join("real.txt"), p.join("abs")).unwrap();
    symlink("real.txt", p.join("rel")).unwrap();
    symlink("../real.txt", p.join("sub/up")).unwrap();
    symlink("missing.txt", p.join("dangling")).unwrap();
    symlink("loop-b", p.join("loop-a")).unwrap();
    symlink("loop-a", p.join("loop-b")).unwrap();

    let abs = link_info(&p.join("abs")).unwrap();
    assert_eq!((abs.state.clone(), abs.stored.as_str()), (LinkState::Ok, p.join("real.txt").to_str().unwrap()));
    assert_eq!(abs.resolved.as_deref(), Some(p.join("real.txt").as_path()));
    let rel = link_info(&p.join("rel")).unwrap();
    assert_eq!(rel.stored, "real.txt", "the stored text is shown as written");
    assert_eq!(rel.resolved.as_deref(), Some(p.join("real.txt").as_path()));
    assert!(rel.lines().contains(&"Link target: real.txt".to_string()));
    let up = link_info(&p.join("sub/up")).unwrap();
    assert_eq!((up.state, up.stored.as_str()), (LinkState::Ok, "../real.txt"));
    let dang = link_info(&p.join("dangling")).unwrap();
    assert_eq!(dang.state, LinkState::Dangling);
    assert_eq!(dang.resolved, None);
    assert!(dang.badge().unwrap().contains("broken link"));
    assert!(dang.lines().iter().any(|l| l.contains("Broken link")));
    assert!(link_info(&p.join("real.txt")).is_none(), "a plain file is not a link");
    // a loop is detected, and quickly
    let t = Instant::now();
    let lp = link_info(&p.join("loop-a")).unwrap();
    assert_eq!(lp.state, LinkState::Loop);
    assert!(lp.hops > MAX_HOPS && t.elapsed() < Duration::from_secs(2));
    assert!(lp.badge().unwrap().contains("loop"));
    // a chain of exactly 40 hops still resolves, one more is a loop
    fs::write(p.join("end"), "e").unwrap();
    let mut prev = "end".to_string();
    for i in 0..45 {
        let name = format!("c{i}");
        symlink(&prev, p.join(&name)).unwrap();
        prev = name;
    }
    assert_eq!(link_info(&p.join("c38")).unwrap().state, LinkState::Ok); // 39 hops
    assert_eq!(link_info(&p.join("c44")).unwrap().state, LinkState::Loop); // 45 hops
}

#[test]
fn make_link_creates_a_relative_link_through_the_real_key_and_edit_target_repoints_it() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("a.txt"), "aaa").unwrap();
    fs::write(d.path().join("b.txt"), "bbb").unwrap();
    let mut w = Win::new(d.path());
    w.select("a.txt");
    w.key(KEY_M, false, true, true); // Ctrl+Shift+M
    let link = d.path().join("Link to a.txt");
    assert_eq!(fs::read_link(&link).unwrap().to_str(), Some("a.txt"));
    assert_eq!(fs::read_to_string(&link).unwrap(), "aaa");
    assert!(w.model.entries().iter().any(|e| e.name == "Link to a.txt"), "the listing shows it");
    w.select("a.txt");
    w.key(KEY_M, false, true, true);
    assert!(fs::symlink_metadata(d.path().join("Link to a (2).txt")).is_ok(), "a second press makes a second name, never replaces");
    assert_eq!(fs::read_link(&link).unwrap().to_str(), Some("a.txt"));
    // Edit target
    w.select("Link to a.txt");
    w.model.retarget_selected_link("b.txt").unwrap();
    assert_eq!(fs::read_to_string(&link).unwrap(), "bbb");
    assert!(w.model.retarget_selected_link("x").is_ok());
    assert_eq!(link_info(&link).unwrap().state, LinkState::Dangling);
    // not a link: refused
    w.select("a.txt");
    assert!(w.model.retarget_selected_link("b.txt").is_err());
    assert_eq!(fs::read_to_string(d.path().join("a.txt")).unwrap(), "aaa");
}

#[test]
fn advanced_properties_through_ctrl_alt_i_show_the_target_and_the_broken_state() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("real.txt"), "x").unwrap();
    symlink("real.txt", d.path().join("good")).unwrap();
    symlink("nowhere", d.path().join("bad")).unwrap();
    let mut w = Win::new(d.path());
    w.select("good");
    w.key(CTRL_ALT_I, true, true, false);
    let lines = w.dialog_lines();
    assert!(lines.iter().any(|l| l == "Link target: real.txt"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("Resolves to: ") && l.ends_with("real.txt")));
    assert!(w.registered(&crate::controls::Act::InfoClose));
    assert!(w.click(&crate::controls::Act::InfoClose));
    assert!(w.model.active_dialog.is_none());
    w.select("bad");
    w.key(CTRL_ALT_I, true, true, false);
    let lines = w.dialog_lines();
    assert!(lines.iter().any(|l| l.contains("Broken link")), "{lines:?}");
}

#[test]
fn hard_links_share_an_inode_and_the_sibling_is_listed() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.txt"), d.path().join("sub/b.txt"));
    fs::create_dir(d.path().join("sub")).unwrap();
    fs::write(&a, "data").unwrap();
    create_hard_link(&a, &b, &real_dev).unwrap();
    let ia = inode_info(&a, d.path(), SIBLING_BUDGET).unwrap();
    let ib = inode_info(&b, d.path(), SIBLING_BUDGET).unwrap();
    assert_eq!(ia.ino, ib.ino);
    assert_eq!(ia.nlink, 2);
    assert_eq!(ia.siblings, vec![b.clone()]);
    assert_eq!(ib.siblings, vec![a.clone()]);
    assert!(ia.complete);
    assert!(ia.delete_explanation().contains("keeps the data") && ia.delete_explanation().contains("1 other name still"));
    // a file with one name says the data goes
    fs::write(d.path().join("solo"), "x").unwrap();
    let solo = inode_info(&d.path().join("solo"), d.path(), SIBLING_BUDGET).unwrap();
    assert_eq!(solo.nlink, 1);
    assert!(solo.delete_explanation().contains("removes the data"));
    // the budget is honoured
    let tight = inode_info(&a, d.path(), Duration::ZERO).unwrap();
    assert!(!tight.complete);
}

#[test]
fn a_hard_link_across_filesystems_fails_with_a_plain_reason_and_creates_nothing() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a.txt");
    fs::write(&a, "x").unwrap();
    fs::create_dir(d.path().join("usb")).unwrap();
    // pretend the "usb" folder is another drive
    let fake = |p: &std::path::Path| -> std::io::Result<u64> { Ok(if p.ends_with("usb") { 99 } else { 1 }) };
    let err = create_hard_link(&a, &d.path().join("usb/a.txt"), &fake).unwrap_err();
    let LinkError::CrossDevice(msg) = err else { panic!("{err:?}") };
    assert!(msg.contains("same filesystem") && msg.contains("symbolic link instead"), "{msg}");
    assert!(!d.path().join("usb/a.txt").exists());
    // folders have no hard links
    fs::create_dir(d.path().join("dir")).unwrap();
    assert!(matches!(create_hard_link(&d.path().join("dir"), &d.path().join("dir2"), &real_dev), Err(LinkError::IsFolder(_))));
    // an existing name is not replaced
    fs::write(d.path().join("taken"), "t").unwrap();
    assert!(matches!(create_hard_link(&a, &d.path().join("taken"), &real_dev), Err(LinkError::Failed(_))));
    assert_eq!(fs::read_to_string(d.path().join("taken")).unwrap(), "t");
}

#[test]
fn advanced_properties_for_a_hard_linked_file_show_inode_links_device_and_the_other_name() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("one.txt"), "x").unwrap();
    fs::hard_link(d.path().join("one.txt"), d.path().join("two.txt")).unwrap();
    let mut w = Win::new(d.path());
    w.select("one.txt");
    w.key(CTRL_ALT_I, true, true, false);
    let lines = w.dialog_lines();
    assert!(lines.iter().any(|l| l.starts_with("Inode: ")), "{lines:?}");
    assert!(lines.iter().any(|l| l == "Links: 2"));
    assert!(lines.iter().any(|l| l.starts_with("Device: ")));
    assert!(lines.iter().any(|l| l.starts_with("Also linked as: ") && l.ends_with("two.txt")));
    assert!(lines.iter().any(|l| l.contains("keeps the data")));
}

/// Pixels inside `(x, y, w, h)` that are the warning red (text edges are blended, so the test is on a red-dominant colour).
fn red_pixels(w: &Win, r: (i32, i32, i32, i32)) -> usize {
    let mut n = 0;
    for y in r.1.max(0)..(r.1 + r.3).min(H as i32) {
        for x in r.0.max(0)..(r.0 + r.2).min(W as i32) {
            let p = w.pixels()[(y as u32 * W + x as u32) as usize];
            let (rr, gg, bb) = ((p >> 16) & 0xff, (p >> 8) & 0xff, p & 0xff);
            if rr > 200 && gg < 170 && bb < 175 && rr > gg + 60 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_broken_link_row_carries_the_warning_badge_in_list_and_grid_and_a_good_one_does_not() {
    use crate::view::ViewMode;
    for mode in [ViewMode::List, ViewMode::Grid] {
        // the same fixture twice: once the link is broken, once its target exists
        let (bad, good) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for d in [&bad, &good] {
            fs::write(d.path().join("real.txt"), "x").unwrap();
            symlink("target.txt", d.path().join("link")).unwrap();
        }
        fs::write(good.path().join("target.txt"), "t").unwrap();
        let area = |w: &mut Win| {
            w.content.set_mode(mode);
            w.draw();
            let (ox, oy, pw, ph) = w.content.painted_rect().unwrap();
            (ox, oy, pw, ph)
        };
        let mut wb = Win::new(bad.path());
        let rb = area(&mut wb);
        let mut wg = Win::new(good.path());
        let rg = area(&mut wg);
        let red_bad = red_pixels(&wb, rb);
        let red_good = red_pixels(&wg, rg);
        assert!(red_bad > 30, "{mode:?}: the broken link row shows the red warning badge ({red_bad} pixels)");
        assert_eq!(red_good, 0, "{mode:?}: a working link has no badge");
        // text as well as colour: the glyph and the words
        assert_eq!(crate::links::row_badge(&bad.path().join("link")), Some("\u{26A0} broken link"));
        assert_eq!(crate::links::row_badge(&good.path().join("link")), None);
        assert_eq!(crate::links::row_badge(&bad.path().join("real.txt")), None);
    }
}
