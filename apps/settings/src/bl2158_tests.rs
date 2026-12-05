//! BL2158: the Power pane's Screen blank and Lock choices land in desktop.json as 60 and 120 seconds, the file the compositor's
//! idle ladder and idle lock read (its own test, bl2158, drives them from that file). The dim step comes first in the ladder, so
//! it is set to Never to leave room for a one minute blank.
use crate::desktop_config::{load, DesktopConfig};
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;

fn step_to(s: &mut crate::state::SettingsState, act: Act, done: impl Fn(&DesktopConfig) -> bool) {
    for _ in 0..10 {
        if done(&load()) {
            return;
        }
        redraw(s);
        assert!(click(s, &act));
    }
    assert!(done(&load()), "{act:?} reached the wanted step");
}

#[test]
fn bl2158_screen_blank_one_minute_and_lock_two_minutes_are_written_for_the_compositor() {
    let dir = std::env::temp_dir().join(format!("bl2158-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    let mut s = open("Power");
    step_to(&mut s, Act::DimCycle, |c| c.dim_timeout_secs == 0);
    step_to(&mut s, Act::ScreenBlankCycle, |c| c.dpms_timeout_secs == 60);
    step_to(&mut s, Act::IdleLockCycle, |c| c.idle_lock_timeout_secs == 120);
    let json = std::fs::read_to_string(dir.join("sankasi/desktop.json")).unwrap();
    assert!(json.contains("\"dpms_timeout_secs\": 60") && json.contains("\"idle_lock_timeout_secs\": 120"), "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}
