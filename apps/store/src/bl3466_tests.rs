//! BL3466: what the background check found reaches the Store's badge: the status file is read when it changes and the count is drawn on the
//! very next frame (the badge's own fade is 120 ms: by 80 ms it is more than three quarters there).
use crate::state::{StoreState, Tab};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;

fn badge_ink(s: &StoreState, theme: &Theme, now: std::time::Instant) -> usize {
    let mut buf = Renderer::new(400, 400);
    let mut font = FontCache::new(13.0);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    crate::ui_nav_badge::draw(&mut buf, theme, &mut font, 0, 0, 400, s, now);
    let bgp = sankasi_toolkit::render::rgb_to_u32(bg);
    buf.pixels().iter().filter(|&&p| p != bgp).count()
}

fn fixture(dir: &std::path::Path, total: usize) -> std::path::PathBuf {
    let p = dir.join("updates.json");
    std::fs::write(&p, format!("{{\"checked_at\":1,\"total\":{total},\"security\":0,\"sankasi\":0,\"apps\":{total},\"download_bytes\":0,\"reboot_required\":false,\"notified_total\":0,\"packages\":[]}}\n")).unwrap();
    p
}

#[test]
fn a_new_check_result_reaches_the_badge_and_shows_within_80ms() {
    let d = tempfile::tempdir().unwrap();
    let mut s = StoreState::new();
    s.active_tab = Tab::Browse;
    s.updates.clear();
    s.status_file = Some(d.path().join("updates.json"));
    let theme = Theme::dark();
    assert!(!s.poll_update_status(), "no file yet: nothing changes");
    assert_eq!(badge_ink(&s, &theme, std::time::Instant::now()), 0, "no badge");
    fixture(d.path(), 3);
    assert!(s.poll_update_status(), "the file is new");
    assert_eq!(s.update_badge_count(), 3);
    let t0 = std::time::Instant::now();
    let _ = badge_ink(&s, &theme, t0); // the frame that starts the fade
    let at80 = badge_ink(&s, &theme, t0 + std::time::Duration::from_millis(80));
    assert!(at80 > 200, "by 80 ms the badge with its number is on screen ({at80})");
    assert!(!s.poll_update_status(), "an unchanged file is not read again");
}

#[test]
fn the_listed_updates_win_over_the_cached_count_and_zero_removes_the_badge() {
    let d = tempfile::tempdir().unwrap();
    let mut s = StoreState::new();
    s.updates.clear();
    s.status_file = Some(d.path().join("updates.json"));
    fixture(d.path(), 5);
    s.poll_update_status();
    assert_eq!(s.update_badge_count(), 5);
    s.updates = vec![Default::default(), Default::default()];
    assert_eq!(s.update_badge_count(), 2, "the Store's own list");
    s.updates.clear();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fixture(d.path(), 0);
    assert!(s.poll_update_status());
    assert_eq!(s.update_badge_count(), 0);
    assert_eq!(badge_ink(&s, &Theme::dark(), std::time::Instant::now()), 0);
}
