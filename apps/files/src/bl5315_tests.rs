//! BL5315 (screen defect 40-motion-window-open-settled, failing every loop): the opening capture and the settled capture
//! of the same maximized Files window showed the whole toolbar leading cluster (sidebar toggle, back, forward, up,
//! "Home") 36 px further left in the opening frame — the review could not establish its cause from the images.
//!
//! The cause: Files lays its unified header out around `layout::buttons_inset()`, which the window loop refreshes every
//! frame from `window.titlebar_buttons()`. Until the compositor's `buttons` event lands — and during a long first
//! enumeration the event pump can be busy — that returns the toolkit's `Buttons::default()`, which used to keep 96 px
//! clear while the compositor clamps and reports 132 px (`sankasi_titlebar_v1`'s floor, `ssd::UNIFIED_INSET`). Every
//! frame drawn in that window showed the row at 96 and then jumped to 132 once: the toolbar displacement between the
//! two captures. The default now IS the floor (one constant, re-exported by the compositor), so the fallback frame and
//! the confirmed frame lay the row out at the same x.

use sankasi_toolkit::titlebar::{self, Buttons, Side};

/// The row the compositor's `buttons` event reports for a unified window on this compositor.
fn event_buttons() -> Buttons {
    Buttons { side: Side::Left, inset: titlebar::UNIFIED_BUTTONS_INSET, row_height: 28 }
}

/// BL5315: the header row does not move when the `buttons` event lands — the pre-event fallback frame and the
/// post-event frame place the toolbar at the same x, at every width the motion captures use.
#[test]
fn bl5315_the_toolbar_does_not_jump_when_the_buttons_event_lands() {
    let saved_inset = title_buttons_inset();
    let saved_unified = crate::layout::unified();
    crate::layout::set_unified(true);
    for w in [1920u32, 1280, 1000] {
        crate::layout::set_window_w(w);
        // the frame drawn before the event: the window's titlebar_buttons() is still the toolkit default
        crate::layout::set_titlebar_buttons(Buttons::default());
        let before = crate::layout::toolbar_rect(w);
        // the frame after the compositor's buttons event lands
        crate::layout::set_titlebar_buttons(event_buttons());
        let after = crate::layout::toolbar_rect(w);
        assert_eq!(before, after, "{w}: the toolbar row moves when the buttons event lands");
        // and the row starts clear of the traffic lights in both (the button group plus its gap)
        assert!(after.0 >= 96 + 8, "{w}: the row starts under the traffic lights");
    }
    crate::layout::set_unified(saved_unified);
    restore_title_buttons(saved_inset);
}

/// BL5315: the fallback an app draws its first frame on is the floor the compositor clamps to and reports, so the
/// first frame is already where the event confirms it (the constant the compositor's `ssd::UNIFIED_INSET` re-exports).
#[test]
fn bl5315_the_pre_event_fallback_is_the_compositor_floor() {
    assert_eq!(Buttons::default().inset, titlebar::UNIFIED_BUTTONS_INSET);
    assert_eq!(titlebar::UNIFIED_BUTTONS_INSET, 132, "the compositor floor: buttons group 96 + gap 8 + pin target 28");
    // the row's content rectangle on the default starts at the floor, as the event's does
    let (l, _, _, _) = titlebar::content_rect(Buttons::default(), 1920, 12);
    let (r, _, _, _) = titlebar::content_rect(event_buttons(), 1920, 12);
    assert_eq!(l, r);
}

/// The Files-side inset the window loop refreshes from `window.titlebar_buttons()` each frame.
fn title_buttons_inset() -> u32 {
    crate::layout::title_buttons().0.inset
}

fn restore_title_buttons(inset: u32) {
    crate::layout::set_titlebar_buttons(Buttons { side: Side::Left, inset, row_height: 28 });
}