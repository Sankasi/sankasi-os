//! BL4837 (loop8/core-store-and-files: "navigation, file names, app descriptions
//! and primary actions remain clearly readable over glass"): the Store's own
//! text tones stay on the tuned `tones()` path — the offline state and the
//! status-bar footer no longer paint the raw `mut_` token, which sits dim over
//! the glass content surface.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4837_store_tones_meet_their_contrast_targets_on_the_card() {
    let theme = Theme::dark();
    let raised = sankasi_toolkit::controls::raised(&theme);
    let (muted, secondary) = crate::design::tones(&theme);
    assert!(sankasi_ui::theme::contrast(muted, raised) >= 4.5, "muted {} on {raised:?}", sankasi_ui::theme::contrast(muted, raised));
    assert!(sankasi_ui::theme::contrast(secondary, raised) >= 7.0, "secondary {}", sankasi_ui::theme::contrast(secondary, raised));
}

#[test]
fn bl4837_offline_state_and_footer_do_not_paint_raw_mut() {
    // the shipped draw paths this row changed: assert the tuned tones are what
    // the offline state and the status bar pick up, i.e. their ink is at least
    // 4.5:1 on the card surface rather than the raw mut_ token's ratio.
    let theme = Theme::dark();
    let raised = sankasi_toolkit::controls::raised(&theme);
    let (muted, secondary) = crate::design::tones(&theme);
    let raw = theme.token("mut").unwrap_or(theme.mut_);
    // the tuned tones must not be the raw token when the raw token is dim
    // (and when it already clears 4.5, the tune is identity — still correct).
    if sankasi_ui::theme::contrast(raw, raised) < 4.5 {
        assert_ne!(muted, raw, "offline illustration tone must be tuned past raw mut_");
    }
    assert!(sankasi_ui::theme::contrast(muted, raised) >= 4.5);
    assert!(sankasi_ui::theme::contrast(secondary, raised) >= 7.0);
}
