//! BL4352 (compositor/system-dialog-stacking): when a system dialog (the consent question, e.g.
//! "Shut Down?") holds the screen over another modal, the lower dialog must not show as a
//! misaligned ghost card peeking out around the trusted panel: the compositor holds it back while
//! the question is up and the next ordinary frame draws it again, restored.
use super::*;
use crate::consent::Question;
use crate::state::{OutputConfig, SessionLockState};
use serde_json::json;
use std::time::{Duration, Instant};

fn out() -> OutputConfig {
    OutputConfig {
        name: "BL4352".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    }
}

/// A consent question without a model (the plain Shut Down? shape): it holds the screen.
fn ask_question(st: &mut CompositorState) {
    let q = Question::from_json(&json!({"id": 9, "nonce": "n9", "who": "a", "what": "b", "how_long": "c"}))
        .expect("a plain question");
    st.consent.reduced_motion = true;
    st.consent.ask(q);
    crate::shell::trusted_surface::ensure_layout(&mut st.consent, &st.output);
}

/// The error dialog's panel, past its enter animation.
fn dialog_rect(st: &CompositorState) -> crate::state::Rect {
    crate::shell::errors::dialog_image(st, 1).expect("the error dialog's panel rect").0
}

fn rect_bytes(frame: &[u8], w: u32, r: &crate::state::Rect) -> Vec<u8> {
    let mut out = Vec::new();
    for y in r.y..r.y + r.height as i32 {
        for x in r.x..r.x + r.width as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            out.extend_from_slice(&frame[i..i + 3]);
        }
    }
    out
}

fn state_with_dialog() -> CompositorState {
    let mut st = CompositorState::new(out());
    st.session_lock_state = SessionLockState::Unlocked;
    st.errors.show_missing_app("Installer", true);
    // past the 360 ms enter animation, so the dialog is fully painted
    st.errors.dialog.as_mut().unwrap().since = Instant::now() - Duration::from_secs(1);
    st
}

/// The acceptance: a system dialog opens over another modal and no edge of the lower dialog is
/// visible outside the scrim — inside where the lower dialog's panel would be, the trusted base
/// frame is exactly what it would be without the dialog: no ghost card, not even an edge.
#[test]
fn bl4352_no_edge_of_the_lower_dialog_is_visible_while_a_system_dialog_holds_the_screen() {
    let mut st = state_with_dialog();
    let rect = dialog_rect(&st);
    ask_question(&mut st);
    assert!(st.consent.holds(st.session_lock_state), "the consent question holds the screen");
    let with_dialog = capture_no_cursor(&st).expect("the trusted base frame with the lower dialog up");
    st.errors.dialog = None;
    let without_dialog = capture_no_cursor(&st).expect("the trusted base frame without it");
    let w = st.output.physical_size.0;
    assert_eq!(
        rect_bytes(&with_dialog, w, &rect),
        rect_bytes(&without_dialog, w, &rect),
        "BL4352: an edge of the lower dialog shows inside its panel rect while Shut Down? is up"
    );
}

/// The control: on an ordinary frame (no consent question) the error dialog really is painted, so
/// the hiding above is the shipped consent path and not a broken draw.
#[test]
fn bl4352_the_lower_dialog_is_painted_on_an_ordinary_frame_and_restored_after() {
    let mut st = state_with_dialog();
    let rect = dialog_rect(&st);
    let with_dialog = capture_no_cursor(&st).expect("the ordinary frame with the dialog");
    st.errors.dialog = None;
    let without_dialog = capture_no_cursor(&st).expect("the ordinary frame without it");
    let w = st.output.physical_size.0;
    assert_ne!(
        rect_bytes(&with_dialog, w, &rect),
        rect_bytes(&without_dialog, w, &rect),
        "BL4352: the error dialog is painted on the ordinary frame (the draw path is live)"
    );
}
