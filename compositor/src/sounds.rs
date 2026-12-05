//! The compositor's event sounds (volume tick, screenshot shutter, login, logout) through `sankasi_sound::play_event`, which
//! honours the sound-effects setting. In test builds every call is silent on its own thread unless the test turns sound on with
//! [`tests_enable`] (cargo runs each test on its own thread), so the many tests that press volume keys or take screenshots
//! never start a player; the tests that check the sounds use the fake player.

use std::time::Duration;

#[cfg(test)]
thread_local! {
    static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test builds only: sounds on for the calling thread until the guard drops.
#[cfg(test)]
pub fn tests_enable() -> impl Drop {
    struct G;
    impl Drop for G {
        fn drop(&mut self) {
            ENABLED.with(|e| e.set(false));
        }
    }
    ENABLED.with(|e| e.set(true));
    G
}

fn allowed() -> bool {
    #[cfg(test)]
    {
        ENABLED.with(|e| e.get())
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// A held volume key ticks at most this often.
pub const TICK_GAP: Duration = Duration::from_millis(90);

/// The volume tick (`audio-volume-change`), rate limited.
pub fn volume_tick() -> bool {
    allowed() && sankasi_sound::play_event_min_gap("audio-volume-change", TICK_GAP)
}

/// BL2480: audible tick when a slow key is accepted after the delay.
/// Uses the same rate-limited volume-change sound so it doesn't stack
/// during rapid held-key acceptance.
pub fn slow_keys_tick() -> bool {
    allowed() && sankasi_sound::play_event_min_gap("audio-volume-change", TICK_GAP)
}

/// BL3023: audible beep when Sticky Keys latches or unlatches a modifier.
/// Uses the bell sound to distinguish from the slow-keys tick.
pub fn sticky_keys_beep() -> bool {
    allowed() && sankasi_sound::play_event("bell")
}

/// The shutter (`screen-capture`) for a screenshot that was taken. Silent for an automated run (`SANKASI_HEADLESS=1`).
pub fn shutter() -> bool {
    if std::env::var("SANKASI_HEADLESS").is_ok_and(|v| v == "1") {
        return false;
    }
    allowed() && sankasi_sound::play_event("screen-capture")
}

/// The system alerts (BL2647) and the sound theme's file for each (`/usr/share/sounds/Sankasi/stereo/<name>.wav`): the theme has no question
/// sound of its own, so a question uses the informational one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Question,
    Warning,
    Error,
    Bell,
}

pub fn alert_event(a: Alert) -> &'static str {
    match a {
        Alert::Question => "dialog-information",
        Alert::Warning => "dialog-warning",
        Alert::Error => "dialog-error",
        Alert::Bell => "bell",
    }
}

/// An alert: its sound at the alert volume, or, when event sounds are off (or the alert volume is zero), the visual bell: a 2 px accent border for 100 ms.
/// True when a sound was started.
pub fn alert(state: &mut crate::state::CompositorState, a: Alert) -> bool {
    // BL2630: with Visual alerts on, an alert that has its sound flashes as well
    if state.visual_alerts_on && sankasi_sound::alert_audible() {
        state.visual_bell = Some(std::time::Instant::now());
        state.wayland_dirty = true;
    }
    if !sankasi_sound::alert_audible() {
        state.visual_bell = Some(std::time::Instant::now());
        state.wayland_dirty = true;
        return false;
    }
    allowed() && sankasi_sound::play_alert(alert_event(a))
}

/// The login sound (`desktop-login`) once the session's desktop is up.
pub fn login() -> bool {
    allowed() && sankasi_sound::play_event("desktop-login")
}

/// The logout sound (`desktop-logout`) as a logout starts.
pub fn logout() -> bool {
    allowed() && sankasi_sound::play_event("desktop-logout")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_sound::{testing::FakePlayer, SoundSettings};

    #[test]
    #[serial_test::serial]
    fn each_compositor_event_plays_its_own_sound_and_honours_the_setting() {
        let fp = FakePlayer::install();
        // silent unless a test turns sounds on (so the other compositor tests never start a player)
        assert!(!login() && !logout() && !shutter() && !volume_tick());
        assert!(fp.played().is_empty());
        let _on = tests_enable();
        assert!(login());
        assert!(shutter());
        std::thread::sleep(Duration::from_millis(100));
        assert!(logout());
        assert!(volume_tick());
        let mut p = fp.played_n(4, Duration::from_secs(3));
        p.sort();
        assert_eq!(p, ["0.70 audio-volume-change.wav", "0.70 desktop-login.wav", "0.70 desktop-logout.wav", "0.70 screen-capture.wav"]);
        fp.set(SoundSettings { enabled: false, volume: 0.7 });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!login() && !logout() && !shutter() && !volume_tick());
    }

    /// BL2647: each alert plays the sound theme's file for it at the alert volume (`alert_volume`, not the event volume); with event sounds off, or the alert volume
    /// at zero, no sound plays and the visual bell is up: a 2 px accent border for 100 ms.
    #[test]
    #[serial_test::serial]
    fn bl2647_each_alert_plays_its_file_at_the_alert_volume_and_off_gives_the_visual_bell() {
        use sankasi_sound::testing::FakePlayer;
        let fp = FakePlayer::install();
        let _on = tests_enable();
        for a in [Alert::Question, Alert::Warning, Alert::Error, Alert::Bell, ] {
            assert!(sankasi_sound::find_sound(alert_event(a)).is_some(), "the theme has a file for {a:?}");
        }
        fp.set_alerts(true, 0.7, 0.4);
        let mut st = crate::state::CompositorState::new(crate::state::OutputConfig { name: "BL2647".into(), physical_size: (640, 360), scale: 1.0, ..Default::default() });
        // a desktop to draw over (a frame with nothing on it is not composed)
        crate::layer_shell::register_layer_surface(&mut st, crate::state::ShellSurfaceId(1), crate::state::ShellKind::DesktopSurface, crate::state::Rect { x: 0, y: 0, width: 640, height: 360 }, 0, 0, None, "wp".into());
        crate::layer_shell::set_layer_buffer(&mut st, crate::state::ShellSurfaceId(1), crate::state::ClientBufferPixels { width: 640, height: 360, scale: 1, pixels: vec![20, 20, 20, 255].repeat(640 * 360) });
        for a in [Alert::Question, Alert::Warning, Alert::Error, Alert::Bell] {
            assert!(alert(&mut st, a), "{a:?} plays");
        }
        // four players start together, so the log's order is theirs: compare as sets
        let mut played = fp.played_n(4, Duration::from_secs(3));
        played.sort();
        let mut want: Vec<String> = ["0.40 dialog-information.wav", "0.40 dialog-warning.wav", "0.40 dialog-error.wav", "0.40 bell.wav"].map(String::from).to_vec();
        want.sort();
        assert_eq!(played, want, "the file of each alert, at the alert volume 0.40 (the event volume is 0.70)");
        assert!(st.visual_bell.is_none());
        // event sounds off: silence and the visual bell
        fp.set_alerts(false, 0.7, 0.4);
        assert!(!alert(&mut st, Alert::Error));
        let at = st.visual_bell.expect("the visual bell");
        let accent = sankasi_ui::theme::Theme::dark().accent;
        let frame = crate::shell::capture_screenshot(&st).unwrap();
        let px = |x: u32, y: u32| { let i = ((y * 640 + x) * 4) as usize; [frame[i], frame[i + 1], frame[i + 2]] };
        for (x, y) in [(0, 100), (1, 100), (638, 100), (639, 100), (300, 0), (300, 1), (300, 358), (300, 359)] {
            assert_eq!(px(x, y), accent, "the 2 px border is accent at ({x},{y})");
        }
        assert_ne!(px(2, 100), accent, "and only 2 px of it");
        // 100 ms later it is gone
        st.visual_bell = Some(at - Duration::from_millis(101));
        let later = crate::shell::capture_screenshot(&st).unwrap();
        assert_ne!([later[(100 * 640 * 4) as usize], later[(100 * 640 * 4) as usize + 1], later[(100 * 640 * 4) as usize + 2]], accent, "no border after 100 ms");
        assert_eq!(fp.played().len(), 4, "nothing more was played");
        // an alert volume of zero is also silence
        st.visual_bell = None;
        fp.set_alerts(true, 0.7, 0.0);
        assert!(!alert(&mut st, Alert::Bell) && st.visual_bell.is_some(), "alert volume 0: the visual bell");
    }

    /// BL2648: the screenshot sound is the theme's screen-capture, and an automated run (`SANKASI_HEADLESS=1`) is silent.
    #[test]
    #[serial_test::serial]
    fn bl2648_the_screenshot_sound_is_silent_for_an_automated_run() {
        use sankasi_sound::testing::FakePlayer;
        let fp = FakePlayer::install();
        let _on = tests_enable();
        std::env::set_var("SANKASI_HEADLESS", "1");
        assert!(!shutter(), "SANKASI_HEADLESS=1: silence");
        std::env::remove_var("SANKASI_HEADLESS");
        assert_eq!(fp.played().len(), 0);
        assert!(shutter());
        assert_eq!(fp.played_n(1, Duration::from_secs(3)), ["0.70 screen-capture.wav"]);
    }
}
