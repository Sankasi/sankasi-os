/// BL1175: Lock screen media controls — playing media shows artist/title with
/// play/pause indicator on lock screen. Headless tests assert the media widget
/// renders when MPRIS metadata is present and omits it when absent.
// BL2621-BL2625 (docs/design/lock-screen.md): the media row sits under the 340 px card and the notification area, at about y = 618 on a
// 600 px high frame it fell off the bottom, so these tests use a 1080p frame.
use crate::state::{CompositorState, OutputConfig};
use crate::shell::lock_frame;

fn make_lock_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    })
}

/// BL1175 §1: lock frame differs when MPRIS media metadata is present vs
/// absent, proving the media widget is rendered on the lock screen.
#[test]
fn bl1175_media_widget_renders_when_mpris_active() {
    let mut state = make_lock_state();
    state.active_user = "robin".into();
    let (w, h) = (1920u32, 1080u32);

    // Baseline: no media active.
    state.mpris_title = String::new();
    state.mpris_artist = String::new();
    state.mpris_playback_status = String::new();
    let f_off = lock_frame(&state, w, h, 1);

    // Media active: playing a track.
    state.mpris_title = "Test Song".into();
    state.mpris_artist = "Test Artist".into();
    state.mpris_playback_status = "Playing".into();
    let f_on = lock_frame(&state, w, h, 1);

    assert_ne!(f_off, f_on,
        "BL1175: lock frame must differ when media widget is active vs inactive");

    // Count changed pixels in the lower half of the frame (below the card,
    // where the media widget is rendered).
    let mid_y = h / 2;
    let stride = w as usize * 4;
    let start = mid_y as usize * stride;
    let changed = f_off[start..].iter().zip(f_on[start..].iter())
        .filter(|(a, b)| a != b).count();
    assert!(changed > 200,
        "BL1175: media widget region must have visible pixel changes (found {})", changed);
}

/// BL1175 §2: the media widget renders visible non-background pixels in its
/// region when media is active, proving the play/pause indicator and text
/// are drawn. Compares the widget area against a no-media baseline.
#[test]
fn bl1175_media_widget_has_visible_pixels_when_active() {
    let mut state = make_lock_state();
    state.active_user = "robin".into();
    let (w, h) = (1920u32, 1080u32);

    // Baseline: no media.
    state.mpris_title = String::new();
    state.mpris_artist = String::new();
    state.mpris_playback_status = String::new();
    let f_off = lock_frame(&state, w, h, 1);

    // Media active.
    state.mpris_title = "Test Song".into();
    state.mpris_artist = "Test Artist".into();
    state.mpris_playback_status = "Playing".into();
    let f_on = lock_frame(&state, w, h, 1);

    // Count non-zero pixel differences in the bottom half where the
    // media widget renders (below y=350).
    let stride = w as usize * 4;
    let start = 350usize * stride;
    let mut diff_bytes = 0usize;
    for (a, b) in f_off[start..].iter().zip(f_on[start..].iter()) {
        if a != b {
            diff_bytes += 1;
        }
    }
    assert!(diff_bytes > 100,
        "BL1175: media widget must produce visible pixels when active (found {} differing bytes)", diff_bytes);
}

/// BL1175 §3: media widget does not render when title is empty even if
/// playback status is set, preventing phantom widgets from stale state.
#[test]
fn bl1175_no_widget_without_title() {
    let mut state = make_lock_state();
    state.active_user = "robin".into();
    let (w, h) = (1920u32, 1080u32);

    // No media at all.
    state.mpris_title = String::new();
    state.mpris_artist = String::new();
    state.mpris_playback_status = String::new();
    let f_none = lock_frame(&state, w, h, 1);

    // Status set but no title — should match the no-media frame.
    state.mpris_playback_status = "Playing".into();
    let f_status_only = lock_frame(&state, w, h, 1);

    assert_eq!(f_none, f_status_only,
        "BL1175: media widget must not render without a title");
}