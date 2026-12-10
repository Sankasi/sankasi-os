//! BL5018 (ux/app-polish-installer, P1): installer macOS-parity polish pass.
//! Gaps fixed in shipped code, each with a test on the shipped draw path:
//! 1. the DiskSelect empty state is a centred message and a next action, not one faint left-aligned line;
//! 2. the Progress step's Details log shows a waiting message when no step has run yet, not a blank strip;
//! 3. the UserSetup step's header carries a one-line subtitle like every other step.

use super::*;
use crate::interact;
use crate::state::Step;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn drawn(state: &InstallerState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, state);
    buf
}

/// BL5018: with no disks, the empty state names the problem in full ink and a
/// hint that says what to do next; both lines are in the accessibility tree.
#[test]
fn bl5018_disk_select_empty_state_is_a_clear_message() {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.disks.clear();
    assert!(s.disks.is_empty());
    let buf = drawn(&s, 1280, 800);
    let json = interact::dump_json("DiskSelect", (0.0, 0.0));
    assert!(json.contains("No suitable disks found"), "BL5018: the empty state names the problem: {json}");
    assert!(json.contains("start the installer again"), "BL5018: the empty state names the next action: {json}");
    assert!(buf.pixels().iter().any(|&p| p != 0), "BL5018: the empty state rendered");
}

/// BL5018: an empty progress log (Details opened before the first step runs)
/// shows a waiting message, not a blank strip.
#[test]
fn bl5018_progress_log_empty_state_names_itself() {
    let mut s = InstallerState::new(true);
    s.step = Step::Progress;
    s.show_log = true;
    assert!(s.install_steps.is_empty());
    let _ = drawn(&s, 1280, 800);
    let json = interact::dump_json("Progress", (0.0, 0.0));
    assert!(json.contains("Waiting for the first step"), "BL5018: the empty log names itself: {json}");
}

/// BL5018: the UserSetup step carries a subtitle like every other step.
#[test]
fn bl5018_user_setup_has_a_subtitle() {
    assert!(!crate::look::subtitle(Step::UserSetup).is_empty(), "BL5018: UserSetup has a one-line subtitle");
}
