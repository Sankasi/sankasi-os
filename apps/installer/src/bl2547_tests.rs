//! BL2547 (docs/design/installer-and-notifications.md section 4): the installation failure modal on rendered frames. A failed install step puts a
//! 420 px popover dialog over a scrim: the 32 px error icon, the mono error code, the message, and the Retry (accent, focused first) and
//! Save Log (ghost) buttons, right-aligned 12 px apart. Escape does not dismiss it, nothing underneath answers clicks, Retry keeps the
//! form and starts the run again from the failed step, Save Log writes the log and the dialog stays.
use super::*;
use crate::state::{DiskInfo, Step};

use crate::interact::{self, Hit, Outcome};
fn failed() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/sda2".into(), model: "Disk".into(), size_bytes: 500_000_000_000, is_removable: false,
        partitions: vec![], is_live_system: false, detected_oses: vec![],
    }];
    s.selected_disk = Some(0);
    s.user.username = "annie".into();
    s.user.full_name = "Annie Lee".into();
    s.step = Step::Progress;
    let names = crate::install::step_names();
    let steps = names.into_iter().enumerate().map(|(i, name)| crate::install::InstallStep {
        name,
        status: if i == 0 { crate::install::StepStatus::Done } else if i == 1 { crate::install::StepStatus::Failed("write error".into()) } else { crate::install::StepStatus::Pending },
    }).collect();
    s.apply_install_result(&crate::install::InstallResult { steps, failed_step_index: Some(1) });
    s
}
fn frame(state: &InstallerState) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, state);
    (buf, theme)
}
fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as usize) * 1920 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}
fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}
fn rect_of(hit: &Hit) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..1080 {
        for x in 0..1920 {
            if interact::hit_at(x, y).as_ref() == Some(hit) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 1, y1 - y0 + 1)
}

#[test]
fn bl2547_the_modal_is_420_wide_centred_with_the_code_the_message_and_two_buttons_right_aligned() {
    let s = failed();
    assert!(s.failure_modal_open());
    let (buf, theme) = frame(&s);
    let json = interact::dump_json("Progress", (0.0, 0.0));
    // BL4902: plain language — a short heading, no raw error code on screen.
    assert!(json.contains("Could not prepare the disk"), "the heading: {json}");
    assert!(json.contains("Writing to /dev/sda2 did not work. Check the disk for damage, then try again."), "the message: {json}");
    assert!(!json.contains("ERR_"), "no raw error code is shown: {json}");
    let (rx, ry, rw, rh) = rect_of(&Hit::Retry);
    let (sx, sy, sw, sh) = rect_of(&Hit::SaveLog);
    assert_eq!((rh, sh), (36, 36), "both buttons are 36 px tall");
    assert!(rw >= 100 && sw >= 100, "min width 100: {rw} {sw}");
    assert_eq!(ry, sy);
    assert_eq!(sx - (rx + rw), 12, "12 px between the buttons");
    // 420 px wide, centred in the 1920 px window: 750..1170; 24 px padding at the right
    assert_eq!(sx + sw, 1170 - 24, "Save Log's right edge is 24 px inside the dialog");
    // the dialog's own edge: a 1 px border 210 px each side of the centre, at the buttons' row
    let mid_y = ry + 18;
    let inside = px(&buf, 760, mid_y);
    let outside = px(&buf, 730, mid_y);
    assert!(!near(inside, outside, 6), "the popover surface differs from the scrim outside it: {inside:?} vs {outside:?}");
    assert!(near(px(&buf, 749, mid_y), outside, 40) || !near(px(&buf, 749, mid_y), inside, 2), "the dialog starts at x = 750");
    // the error icon: a 32 px danger disc, centred, 24 px below the dialog's top
    let top = (0..1080).find(|&y| near(px(&buf, 960, y), theme.danger, 25) || near(px(&buf, 960 - 12, y), theme.danger, 25)).expect("a danger disc");
    let disc_h = (top..top + 60).filter(|&y| near(px(&buf, 960 - 12, y), theme.danger, 25)).count();
    assert!((20..=34).contains(&(disc_h as i32)), "the disc is about 32 px: {disc_h}");
    // Retry: the accent fill; Save Log: ghost, no fill
    assert!(near(px(&buf, rx + 8, ry + 18), theme.accent, 12), "Retry is the accent fill");
    assert!(!near(px(&buf, sx + 8, sy + 18), theme.accent, 40), "Save Log is a ghost");
    assert!(!near(px(&buf, sx, sy + 18), px(&buf, sx + 6, sy + 18), 3), "Save Log has its 1 px border");
    // the dialog is at most 320 px high: 24 px above the icon to 24 px below the buttons
    let dialog_h = (sy + sh + 24) - (top - 24);
    assert!((150..=320).contains(&dialog_h), "max-height 320: {dialog_h}");
}

#[test]
fn bl2547_retry_has_the_focus_first_tab_moves_it_and_escape_does_not_dismiss_the_dialog() {
    let mut s = failed();
    assert_eq!(s.modal_focus, 0, "Retry is focused when the dialog opens");
    let (buf, _t) = frame(&s);
    let (_rx, _ry, _, _) = rect_of(&Hit::Retry);
    let (_sx, _sy, _, _) = rect_of(&Hit::SaveLog);
    let mut other = failed();
    other.modal_focus = 1;
    let (buf_other, _) = frame(&other);
    let (rx, ry, _, _) = rect_of(&Hit::Retry);
    // BL3798, BL4446: the keyboard outline is outside the button (a 2 px gap, then 2 px black and 2 px white); scan
    // the left edge of the Retry button for ring pixels that differ between focused/unfocused.
    let mut ring_diff = 0u32;
    for dy in 0..36i32 {
        for dx in -7..4i32 {
            let a = px(&buf, rx + dx, ry + dy);
            let b = px(&buf_other, rx + dx, ry + dy);
            if !near(a, b, 6) { ring_diff += 1; }
        }
    }
    assert!(ring_diff > 20, "BL3798: focus ring must produce visible pixel differences on Retry edge (found {})", ring_diff);
    handle_key_mod(&mut s, 15, false); // Tab
    assert_eq!(s.modal_focus, 1, "Tab moves to Save Log");
    let (buf2, _) = frame(&s);
    let (sx, sy, _, _) = rect_of(&Hit::SaveLog);
    // BL3798, BL4446: same outline scan for Save Log.
    let mut sl_ring_diff = 0u32;
    for dy in 0..36i32 {
        for dx in -7..4i32 {
            let a = px(&buf2, sx + dx, sy + dy);
            let b = px(&buf, sx + dx, sy + dy);
            if !near(a, b, 6) { sl_ring_diff += 1; }
        }
    }
    assert!(sl_ring_diff > 20, "BL3798: focus ring must produce visible pixel differences on Save Log edge (found {})", sl_ring_diff);
    handle_key_mod(&mut s, 15, true);
    assert_eq!(s.modal_focus, 0);
    // Escape and Backspace do nothing: the dialog stays and the step does not change
    for key in [1u32, 14] {
        handle_key_mod(&mut s, key, false);
        assert!(s.failure_modal_open(), "key {key} must not dismiss the failure dialog");
        assert_eq!(s.step, Step::Progress);
    }
}

#[test]
fn bl2547_nothing_underneath_answers_clicks_and_the_scrim_dims_the_page() {
    let s = failed();
    let (buf, _) = frame(&s);
    // the footer's Back button was at the bottom left of the column: no hit there any more
    for y in (900..1060).step_by(4) {
        for x in (700..1300).step_by(4) {
            let h = interact::hit_at(x, y);
            assert!(h.is_none(), "a hit {h:?} under the modal at ({x},{y})");
        }
    }
    let mut ok = failed();
    ok.failed_step_index = None;
    ok.install_steps.clear();
    let (plain, _) = frame(&ok);
    let (a, b) = (px(&buf, 60, 60), px(&plain, 60, 60));
    assert!(a[0] < b[0] || a[1] < b[1] || a[2] < b[2], "the scrim dims the window: {a:?} vs {b:?}");
}

#[test]
fn bl2547_retry_keeps_the_form_and_resumes_from_the_failed_step_and_save_log_keeps_the_dialog_open() {
    let mut s = failed();
    let before = (s.user.username.clone(), s.user.full_name.clone(), s.selected_disk);
    assert_eq!(s.apply_hit(Hit::Retry), Outcome::Changed);
    assert!(!s.failure_modal_open(), "Retry closes the dialog");
    assert_eq!(s.retry_resume, Some(1), "the run starts again from the failed step");
    assert_eq!(s.install_steps[0].status, crate::state::StepLogStatus::Done, "the steps before it stay done");
    assert_eq!((s.user.username.clone(), s.user.full_name.clone(), s.selected_disk), before, "the form state is untouched");
    assert_eq!(s.step, Step::Progress);
    // Enter on the default focus is Retry too
    let mut t = failed();
    handle_key_mod(&mut t, 28, false);
    assert!(!t.failure_modal_open());
    assert_eq!(t.retry_resume, Some(1));
    // Save Log writes the log and the dialog stays
    let mut u = failed();
    let dir = std::env::temp_dir().join(format!("bl2547-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    u.save_log_in(&dir);
    assert!(u.failure_modal_open(), "the dialog remains open after Save Log");
    assert!(u.log_saved);
    // BL3267: the file is named sankasi-install-<timestamp>.log
    let saved = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("sankasi-install-")).expect("the log file");
    let text = std::fs::read_to_string(saved).unwrap();
    assert!(text.contains("FAILED: write error"), "the log has the failure: {text}");
    assert!(u.log_note.as_deref().unwrap_or("").starts_with("Log saved to"));
    let (_buf, _) = frame(&u);
    assert!(interact::dump_json("Progress", (0.0, 0.0)).len() > 0);
    let _ = std::fs::remove_dir_all(&dir);
}
