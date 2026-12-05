//! BL571: real Settings controls and persisted package-check timestamp pixels.
use crate::{panels::hits, state::SettingsState};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn open(label: &str) -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some(label)).expect("pane exists"));
    redraw(&state);
    state
}
fn redraw(state: &SettingsState) {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1280, 1600);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    state.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 976);
}

#[test]
fn bl571_updates_controls_save_the_policy_consumed_by_the_background_timer() {
    let mut s = open("Updates");
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    let path = home.join(".config/sankasi/auto-updates.json");
    // BL3466: every 4 hours, every 6, every 12, daily or manual (weekly is no longer offered)
    for (value, wire) in [("hours4", "4h"), ("hours12", "12h"), ("manual", "manual"), ("daily", "daily"), ("hours6", "6h")] {
        redraw(&s);
        let hit = hits::all().into_iter().find(|h| format!("{:?}", h.act).to_lowercase().contains(&format!("updateschedule({value})")))
            .unwrap_or_else(|| panic!("missing {value} schedule control"));
        s.handle_click(hit.x + hit.w / 2, hit.y + hit.h / 2);
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["schedule"], wire);
    }
}

#[test]
fn bl571_updates_shows_the_persisted_successful_check_timestamp() {
    let s = open("Updates");
    let panel = crate::state::PANELS[s.active_panel_index()];
    let render = || {
        let theme = Theme::dark();
        let mut buf = Renderer::new(960, 640);
        buf.clear(theme.bg);
        panel.draw(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 624);
        buf.pixels().to_vec()
    };
    let before = render();
    assert_eq!(crate::update_preferences::last_checked(), None);
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    let status = home.join(".local/state/sankasi/updates.json");
    std::fs::create_dir_all(status.parent().unwrap()).unwrap();
    std::fs::write(status, "{\"checked_at\":1700000000}").unwrap();
    redraw(&s);
    assert_eq!(crate::update_preferences::last_checked_label(), "2023-11-14 22:13 UTC");
    assert_ne!(before, render(), "a successful check must change the rendered timestamp");
}
