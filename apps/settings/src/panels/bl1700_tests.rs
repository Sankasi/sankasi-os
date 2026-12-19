//! BL1700: the Power pane shows idle timers in round steps, describes Restore
//! session, and its session-action tiles span the card's inner width. BL5302 loop #95 removed the idle note
//! ("locking never happens before the screen blanks"); the timing rule now lives only in the Inactivity timeline
//! header — cumulative elapsed times since loop #131.
use super::*;

#[test]
fn bl1700_a_305_second_lock_reads_5_minutes_with_the_note_the_restore_description_and_full_width_tiles() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::desktop_config::update(|c| {
        c.dim_timeout_secs = 120;
        c.dpms_timeout_secs = 300;
        c.idle_lock_timeout_secs = 305;
        c.suspend_timeout_secs = 900;
    })
    .unwrap();
    let theme = Theme::dark();
    let (x, w) = (272, 700u32);
    let mut buf = Renderer::new(1100, 1000);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_power(&mut buf, &theme, &mut FontCache::new(13.0), x, 36, w);
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(!texts.iter().any(|t| t.contains("5 seconds")), "no 5 seconds anywhere: {texts:?}");
    // BL4393: label renamed from "Lock after idle" to "Lock after inactivity".
    let lock = texts.iter().position(|t| t == "Lock after inactivity").expect("the Lock row");
    assert_eq!(texts[lock + 1], "5 minutes", "305 s reads as the round step");
    // BL5302 loop #95: the Lock/Screen-blank note is gone; the timeline header still states the
    // sequencing rule (cumulative elapsed times since loop #131), so it is on screen exactly once.
    let joined = texts.join(" ");
    assert!(!joined.contains("locking never happens before the screen blanks"), "the note is gone: {texts:?}");
    assert!(joined.contains("the times are cumulative, not per step"), "the timeline header states the timing rule");
    assert!(texts.iter().any(|t| t.starts_with("Reopen the apps")), "Restore session has its description");
    // the session tiles span the card's inner width
    let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Session(_))).collect();
    assert_eq!(tiles.len(), 3);
    assert_eq!(tiles.first().unwrap().x, x + 12, "the first tile starts at the card's inner left");
    assert_eq!(tiles.last().unwrap().x + tiles.last().unwrap().w, x + w as i32 - 12, "the last tile ends at the card's inner right");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
