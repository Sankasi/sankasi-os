//! BL1654, BL1655 and BL1656 on the live desktop model: the same `Desktop` the Wayland client drives, with a real temp
//! folder, a real inotify watch and a real Files thumbnail cache directory. Pointer events in, state out.

use sankasi_desktop_actions::sheaf::cost::{thread_cpu_ns, UNFURL_BUDGET_NS};
use sankasi_desktop_actions::sheaf::desktop::SheafId;
use sankasi_desktop_actions::sheaf::menu::{Action, PresentAs};
use sankasi_desktop_actions::sheaf::state::SheafState;
use sankasi_desktop_actions::sheaf::thumbs::{CardFace, Priority};
use sankasi_desktop::model::{Button, Desktop};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// HOME (the thumbnail cache location) is process-wide: the tests that set it take turns.
static HOME: Mutex<()> = Mutex::new(());

fn folder_desktop(files: &[&str]) -> (tempfile::TempDir, Desktop, SheafId) {
    let root = tempfile::tempdir().unwrap();
    let desk = root.path().join("Desktop");
    let proj = desk.join("Projects");
    std::fs::create_dir_all(&proj).unwrap();
    for f in files {
        std::fs::write(proj.join(f), b"x").unwrap();
    }
    let mut d = Desktop::new(desk, (1280.0, 800.0), None);
    d.scan(false);
    let id = d.items.iter().find(|i| i.name == "Projects").expect("the folder tile").id;
    d.apply_menu_action(Action::Present(PresentAs::Sheaf), Some(id));
    (root, d, id)
}

fn click_tablet(d: &mut Desktop, id: SheafId, now: u64) {
    let r = d.tile_rect(id).expect("tile");
    d.pointer_move((r.x + r.w / 2.0) as f32, (r.y + r.h / 2.0) as f32);
    d.button(Button::Left, true, now);
    d.button(Button::Left, false, now + 40);
}

fn settle(d: &mut Desktop, ms: u32) {
    for _ in 0..ms / 16 {
        d.tick(16);
    }
}

fn write_png(path: &Path, rgb: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(file, 8, 8);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&rgb.repeat(64)).unwrap();
}

#[test]
fn bl1656_unfurl_reads_nothing_and_a_file_created_outside_refreshes_the_open_sheaf_in_place() {
    let (_root, mut d, id) = folder_desktop(&["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]);
    assert_eq!(d.folder_reads(id), Some(1), "the folder was read once, when it became a sheaf");
    click_tablet(&mut d, id, 1000);
    settle(&mut d, 700);
    assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled));
    assert_eq!(d.folder_reads(id), Some(1), "unfurling did not read the folder");
    assert_eq!(d.sheaves.item_count(id), Some(5));

    // a rescan of the desktop does not read the sheaf folder again either
    d.scan(false);
    assert_eq!(d.folder_reads(id), Some(1));

    std::fs::write(d.item(id).unwrap().path.join("f.txt"), b"x").unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while d.sheaves.item_count(id) != Some(6) && Instant::now() < end {
        d.rescan_if_changed();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(d.sheaves.item_count(id), Some(6), "the card count becomes n + 1 within one inotify cycle");
    assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled), "the sheaf stayed open");
    assert!(!d.is_animating(), "no flicker: no transition ran");
    assert_eq!(d.sheaves.hit_model(id).unwrap().n_cards(), 6, "the arc is laid out at the new count");
    assert_eq!(d.sheaves.items(id).unwrap().len(), 6, "the tablet count badge reads the same list");
    assert_eq!(d.folder_reads(id), Some(2), "one read, caused by the change");
}

#[test]
fn bl1655_thumbnail_priorities_follow_the_card_index_and_gather_cancels_background() {
    let _g = HOME.lock().unwrap_or_else(|e| e.into_inner());
    let (root, mut d, id) = folder_desktop(&["a0.png", "a1.png", "a2.png", "a3.png", "a4.png", "a5.png"]);
    let old_home = std::env::var_os("HOME");
    std::env::set_var("HOME", root.path());
    let proj = d.item(id).unwrap().path.clone();
    // Files has cached cards 0, 1 (interactive) and 5 (background); 2, 3 and 4 have no thumbnail yet
    for i in [0, 1, 5] {
        write_png(&sankasi_desktop::thumb::cache_path(&proj.join(format!("a{i}.png"))).unwrap(), [200, 40, 40]);
    }
    click_tablet(&mut d, id, 1000);
    d.tick(16);

    let log: Vec<_> = d.thumbnailer.log.iter().map(|(p, pr)| (p.file_name().unwrap().to_string_lossy().to_string(), *pr)).collect();
    assert_eq!(log.len(), 6);
    for (i, (name, pr)) in log.iter().enumerate() {
        assert_eq!(name, &format!("a{i}.png"));
        assert_eq!(*pr, if i < 4 { Priority::Interactive } else { Priority::Background }, "card {i}");
    }
    assert!(matches!(d.card_face(id, 0), Some(CardFace::Thumbnail(_))), "interactive card 0 arrived at once");
    assert!(matches!(d.card_face(id, 1), Some(CardFace::Thumbnail(_))));
    let glyph2 = d.card_face(id, 2);
    assert!(matches!(glyph2, Some(CardFace::KindGlyph(_))), "no thumbnail yet: the kind glyph");
    for _ in 0..20 {
        d.tick(16);
        assert_eq!(d.card_face(id, 2), glyph2, "the glyph does not change from frame to frame");
    }
    assert!(matches!(d.card_face(id, 5), Some(CardFace::Thumbnail(_))), "the background card arrived on a later service");

    // gather: the background request still outstanding (card 4) is cancelled; interactive ones are left alone
    click_tablet(&mut d, id, 3000);
    settle(&mut d, 400);
    assert_eq!(d.sheaves.state(id), Some(SheafState::Gathered));
    assert_eq!(d.thumbnailer.cancelled.len(), 1, "exactly the one outstanding background request");

    match old_home {
        Some(h) => std::env::set_var("HOME", h),
        None => std::env::remove_var("HOME"),
    }
}

#[test]
fn bl1654_unfurl_start_is_inside_the_main_thread_budget_with_one_index_rebuild_and_no_rescan() {
    let (_root, mut d, id) = folder_desktop(&["a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt", "g.txt", "h.txt", "i.txt", "j.txt", "k.txt", "l.txt"]);
    assert_eq!(d.sheaves.hit_model(id).unwrap().n_cards(), 12);
    // warm up: one full unfurl and gather first, so the measured unfurl is the steady state (no first-use costs)
    click_tablet(&mut d, id, 100);
    settle(&mut d, 700);
    click_tablet(&mut d, id, 900);
    settle(&mut d, 700);
    assert_eq!(d.sheaves.state(id), Some(SheafState::Gathered));
    let (scans, rebuilds) = (d.scans, d.sheaves.hit_model(id).unwrap().grid_rebuilds());
    let t0 = thread_cpu_ns();
    click_tablet(&mut d, id, 2000);
    let cost = thread_cpu_ns() - t0;
    assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurling));
    assert!(cost < UNFURL_BUDGET_NS, "main-thread CPU time {cost} ns to start the unfurl, budget {UNFURL_BUDGET_NS} ns");
    settle(&mut d, 700);
    assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled));
    assert_eq!(d.sheaves.hit_model(id).unwrap().grid_rebuilds() - rebuilds, 1, "the spatial index is rebuilt once per transition");
    assert_eq!(d.scans, scans, "no desktop relayout (folder scan) during the transition");
}
