//! BL1700: the Power pane shows idle timers in round steps with a note on how Lock relates to Screen blank, describes Restore
//! session, and its session-action tiles span the card's inner width.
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
    // BL4198: the note wraps at 60 characters, so it is read across its lines
    let joined = texts.join(" ");
    // BL4393/BL4515 rewrote the idle note; the sequencing rule ships as this sentence.
    assert!(joined.contains("locking never happens before the screen blanks"), "the note on how Lock relates to Screen blank: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Reopen the apps")), "Restore session has its description");
    // the session tiles span the card's inner width
    let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Session(_))).collect();
    assert_eq!(tiles.len(), 3);
    assert_eq!(tiles.first().unwrap().x, x + 12, "the first tile starts at the card's inner left");
    assert_eq!(tiles.last().unwrap().x + tiles.last().unwrap().w, x + w as i32 - 12, "the last tile ends at the card's inner right");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
