//! BL3429: the disk fills during an update: the update stops and the Store shows the failure modal (installer-and-notifications.md §4: popover
//! material, code, message, two buttons) with "Free space and retry" and "Roll back"; Roll back sets the rollback that the restart carries out
//! (the restore itself is tested in crates/sankasi-updates/tests/bl3428_rollback.rs); Retry refuses while the disk is still full.
use crate::disk_full::{self, Focus, Phase, Space};
use crate::state::{ClickAction, StoreState, WorkerEvent};
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct FakeSpace {
    used: Cell<u8>,
    avail: Cell<u64>,
}

impl Space for FakeSpace {
    fn used_percent(&self) -> u8 {
        self.used.get()
    }
    fn available(&self) -> u64 {
        self.avail.get()
    }
}

fn state(used: u8) -> (StoreState, Rc<FakeSpace>) {
    let mut s = StoreState::new();
    let space = Rc::new(FakeSpace { used: Cell::new(used), avail: Cell::new(48 * 1024 * 1024) });
    s.space = space.clone();
    (s, space)
}

fn full_state() -> (StoreState, Rc<FakeSpace>) {
    let (mut s, sp) = state(99);
    s.apply_worker_event(WorkerEvent::Done { op: crate::state::TxOp::UpdateAll, pkg: String::new(), result: Err("dpkg: error processing archive bigpkg.deb: cannot copy extracted data: No space left on device".into()) });
    (s, sp)
}

fn frame(s: &StoreState, at: Instant, reduce: bool) -> Renderer {
    let mut theme = Theme::dark();
    theme.reduce_motion = reduce;
    let mut buf = Renderer::new(1100, 760);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::draw_frame_at(&mut buf, &theme, &mut font, s, at);
    buf
}

fn settled(s: &StoreState) -> Renderer {
    frame(s, s.disk_full.as_ref().unwrap().since + Duration::from_millis(600), false)
}

fn count_in(buf: &Renderer, r: (i32, i32, i32, i32), c: [u8; 3]) -> usize {
    let w = buf.size().0 as usize;
    let want = rgb_to_u32(c);
    let mut n = 0;
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            if buf.pixels()[y as usize * w + x as usize] == want {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn the_package_managers_words_for_a_full_disk_are_recognised() {
    for m in ["No space left on device", "dpkg: error: ENOSPC", "write error on /var/cache/apt/archives/x.deb", "E: You don't have enough free space in /var/cache/apt/archives/. disk full"] {
        assert!(disk_full::is_disk_full(m), "{m}");
    }
    for m in ["Network error: connection reset", "dependency conflict", "authentication cancelled", "write error: permission denied"] {
        assert!(!disk_full::is_disk_full(m), "{m}");
    }
}

#[test]
fn an_update_that_fails_on_a_full_disk_opens_the_dialog_and_not_the_generic_rollback_one() {
    let (s, _) = full_state();
    let d = s.disk_full.as_ref().expect("the disk-full dialog");
    assert_eq!(d.phase, Phase::Asking);
    assert!(!s.rollback.borrow().dialog_visible(), "the generic rollback dialog stays away");
}

#[test]
fn a_failure_with_room_on_the_disk_is_not_a_disk_full_failure() {
    let (mut s, _) = state(40);
    s.apply_worker_event(WorkerEvent::Done { op: crate::state::TxOp::UpdateAll, pkg: String::new(), result: Err("dependency conflict".into()) });
    assert!(s.disk_full.is_none());
    assert!(s.rollback.borrow().dialog_visible(), "the generic one, as before");
}

#[test]
fn a_disk_that_is_99_percent_full_counts_even_when_the_error_does_not_say_so() {
    let (mut s, _) = state(99);
    s.apply_worker_event(WorkerEvent::Done { op: crate::state::TxOp::Update, pkg: "foo".into(), result: Err("Could not unpack".into()) });
    assert!(s.disk_full.is_some());
}

#[test]
fn the_dialog_is_the_failure_modal_420_wide_over_a_scrim_with_the_code_message_and_two_buttons() {
    let (s, _) = full_state();
    let buf = settled(&s);
    let theme = Theme::dark();
    let g = s.disk_full_geo.borrow().clone().expect("drawn");
    assert_eq!(g.card.2, 420, "§4.1 width");
    assert!(g.card.3 <= 320, "§4.1 max height");
    assert_eq!((g.card.0 * 2 + g.card.2, buf.size().0 as i32), (1100, 1100), "centred");
    assert_eq!((g.primary.3, g.secondary.3), (36, 36), "§4.3 button height");
    assert!(g.primary.2 >= 100 && g.secondary.2 >= 100, "min 100 px");
    assert!(g.secondary.0 + g.secondary.2 + 12 == g.primary.0, "12 px gap, primary on the right");
    // the primary is the accent fill, the card is darker than the window around it (the scrim), the icon is the danger colour
    let p = g.primary;
    assert!(count_in(&buf, (p.0 + 2, p.1 + 2, p.2 - 4, 4), theme.accent) > 100, "accent fill");
    assert!(count_in(&buf, g.icon, theme.danger) > 400, "the 32 px danger circle");
    let outside = buf.pixels()[20 * 1100 + 20];
    assert_ne!(outside, rgb_to_u32(theme.token("bg").unwrap_or(theme.bg)), "the window behind is dimmed");
    // the labels
    let d = s.disk_full.as_ref().unwrap();
    assert_eq!(d.labels(), ("Free space and retry", "Roll back"));
    assert_eq!(disk_full::CODE, "SK-DISK-01");
    assert!(d.message().starts_with("There is not enough disk space"));
}

#[test]
fn it_enters_over_360_ms_scaling_and_fading_and_reduce_motion_skips_it() {
    let (s, _) = full_state();
    let d = s.disk_full.as_ref().unwrap();
    let t0 = d.since;
    assert_eq!(d.enter(t0, false), 0.0);
    assert!((d.enter(t0 + Duration::from_millis(180), false) - 0.5).abs() < 0.01);
    assert_eq!(d.enter(t0 + Duration::from_millis(360), false), 1.0);
    assert_eq!(d.enter(t0, true), 1.0, "Reduce Motion: there at once");
    assert!(d.animating(t0 + Duration::from_millis(100), false) && !d.animating(t0 + Duration::from_millis(400), false));
    assert!(s.is_animating(t0 + Duration::from_millis(100), false), "the loop keeps redrawing while it enters");
    // a frame mid-way differs from the settled one (the card is smaller and fainter)
    let mid = frame(&s, t0 + Duration::from_millis(120), false);
    let done = settled(&s);
    assert_ne!(mid.pixels(), done.pixels());
}

#[test]
fn free_space_and_retry_refuses_while_the_disk_is_still_full_and_says_how_much_there_is() {
    let (mut s, space) = full_state();
    let _ = settled(&s);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    let act = s.handle_click(g.primary.0 + 5, g.primary.1 + 5, 1100);
    assert_eq!(act, ClickAction::Redraw, "nothing is started");
    let d = s.disk_full.as_ref().expect("still open");
    assert!(d.error.starts_with("Still only 50.3 MB free (99% full)"), "{}", d.error);
    // the error line is drawn under the message in the danger colour
    let theme = Theme::dark();
    let buf = frame(&s, d.since + Duration::from_secs(2), false);
    let g2 = s.disk_full_geo.borrow().clone().unwrap();
    assert!(count_in(&buf, (g2.card.0 + 24, g2.error_y, 372, 18), theme.danger) > 20, "the inline error shows below the message");
    assert!(g2.card.3 > g.card.3, "the card grew for the line");
    // room again: Retry runs the update again
    space.used.set(80);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    let act = s.handle_click(g.primary.0 + 5, g.primary.1 + 5, 1100);
    assert_eq!(act, ClickAction::UpdateAll);
    assert!(s.disk_full.is_none(), "the dialog is gone");
    assert_eq!(s.update_all_progress, Some(0), "Update All is running again");
}

#[test]
fn roll_back_sets_the_rollback_then_offers_the_restart_that_carries_it_out() {
    let (mut s, _) = full_state();
    let _ = settled(&s);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    let act = s.handle_click(g.secondary.0 + 5, g.secondary.1 + 5, 1100);
    assert_eq!(act, ClickAction::DiskFullRollback);
    assert_eq!(s.disk_full.as_ref().unwrap().phase, Phase::RollingBack);
    // while it is being set the buttons do nothing
    let _ = settled(&s);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    assert_eq!(s.handle_click(g.primary.0 + 5, g.primary.1 + 5, 1100), ClickAction::Redraw);
    s.apply_worker_event(WorkerEvent::RollbackRequested(Ok(())));
    let d = s.disk_full.as_ref().unwrap();
    assert_eq!(d.phase, Phase::RestartNeeded);
    assert_eq!(d.labels(), ("Restart now", "Later"));
    assert!(d.message().contains("rolled back when you restart"));
    let _ = settled(&s);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    assert_eq!(s.handle_click(g.primary.0 + 5, g.primary.1 + 5, 1100), ClickAction::DiskFullRestart);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    s.handle_click(g.secondary.0 + 5, g.secondary.1 + 5, 1100);
    assert!(s.disk_full.is_none(), "Later closes it (the rollback still happens at the next restart)");
}

#[test]
fn a_rollback_that_could_not_be_set_goes_back_to_the_question_with_the_reason() {
    let (mut s, _) = full_state();
    let _ = settled(&s);
    let g = s.disk_full_geo.borrow().clone().unwrap();
    s.handle_click(g.secondary.0 + 5, g.secondary.1 + 5, 1100);
    s.apply_worker_event(WorkerEvent::RollbackRequested(Err("There is no update to roll back.".into())));
    let d = s.disk_full.as_ref().unwrap();
    assert_eq!(d.phase, Phase::Asking);
    assert_eq!(d.error, "There is no update to roll back.");
}

#[test]
fn escape_does_not_close_it_tab_moves_between_the_buttons_and_enter_presses_the_one_with_the_focus() {
    let (mut s, _) = full_state();
    assert_eq!(s.disk_full_key(1), ClickAction::Redraw);
    assert!(s.disk_full.is_some(), "Escape never dismisses (§4.4)");
    assert_eq!(s.disk_full.as_ref().unwrap().focus, Focus::Primary, "the primary has the focus first");
    s.disk_full_key(15);
    assert_eq!(s.disk_full.as_ref().unwrap().focus, Focus::Secondary);
    assert_eq!(s.disk_full_key(28), ClickAction::DiskFullRollback);
}

#[test]
fn the_keyboard_and_assistive_technology_see_two_buttons() {
    let (s, _) = full_state();
    let _ = settled(&s);
    let items = crate::focusnav::items(&s, 1100);
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Roll back", "Free space and retry"]);
}

#[test]
fn the_commands_are_pkexec_for_the_rollback_and_systemctl_for_the_restart() {
    assert_eq!(disk_full::rollback_command(), ["pkexec", "/usr/bin/sankasi-update-txn", "rollback"]);
    assert_eq!(disk_full::reboot_command(), ["systemctl", "reboot"]);
}

#[test]
fn an_update_that_stopped_on_a_full_disk_in_an_earlier_session_opens_the_dialog_at_start() {
    let dir = tempfile::tempdir().unwrap();
    let j = sankasi_updates::transaction::Journal {
        id: "pre-update-1".into(), started_at: 1, snapshot: "pre-update-1".into(), audit_clean_before: true, failed: true,
        reason: Some(sankasi_updates::transaction::Reason::DiskFull),
    };
    std::fs::write(sankasi_updates::transaction::journal_path(dir.path()), j.to_text()).unwrap();
    std::env::set_var("SANKASI_UPDATE_STATE_DIR", dir.path());
    let (mut s, _) = state(10);
    s.check_interrupted_update();
    std::env::remove_var("SANKASI_UPDATE_STATE_DIR");
    assert!(s.disk_full.is_some());
}
