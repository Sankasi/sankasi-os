//! BL9770: bar tests never change the session's real speaker. The bar's wpctl reads were stubbed in test builds but its
//! writes ran for real, so a `cargo test` on PC5 could leave the owner's sink muted or at 0 / 100 %.
use crate::dbus::{set_wpctl_stream_volume, set_wpctl_volume, toggle_wpctl_mute, toggle_wpctl_stream_mute, WPCTL_CALLS};

#[test]
fn bl9770_sink_and_stream_writes_are_recorded_not_run_in_tests() {
    WPCTL_CALLS.with(|c| c.borrow_mut().clear());
    assert_eq!(set_wpctl_volume(130), Ok(()));
    assert_eq!(toggle_wpctl_mute(), Ok(false));
    assert_eq!(set_wpctl_stream_volume("77", 40), Ok(()));
    assert_eq!(toggle_wpctl_stream_mute("77"), Ok(false));
    let calls = WPCTL_CALLS.with(|c| c.borrow().clone());
    assert_eq!(
        calls,
        vec![
            "set-volume @DEFAULT_AUDIO_SINK@ 100%".to_string(),
            "set-mute @DEFAULT_AUDIO_SINK@ toggle".to_string(),
            "set-volume 77 40%".to_string(),
            "set-mute 77 toggle".to_string(),
        ]
    );
}

/// The glyph half of BL9770: a muted sink at a normal level reads as muted in the bar (the speaker with the cross), the
/// same glyph as 0 %, never the level bars.
#[test]
fn bl9770_a_muted_sink_at_80_percent_shows_the_muted_glyph() {
    assert_eq!(crate::status_buttons::volume_glyphs(80, true), ("volume-x", "audio-volume-muted-symbolic"));
    assert_eq!(crate::status_buttons::volume_glyphs(80, false).0, "volume-2");
}
