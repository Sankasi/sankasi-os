//! Actual Settings rendering/clicks wired to a private schedule file and a
//! mocked PackageKit timer using the real background checker's due policy.
use crate::{
    panels::hits::{self, Act},
    state::SettingsState,
    update_preferences as prefs,
};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use sankasi_updates::Schedule;

struct PrivateFiles {
    _dir: tempfile::TempDir,
    previous: Vec<(&'static str, Option<String>)>,
}
impl PrivateFiles {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let previous = ["HOME", "XDG_STATE_HOME"]
            .into_iter()
            .map(|key| (key, crate::tenv::var(key).ok()))
            .collect();
        crate::tenv::set_var("HOME", dir.path());
        crate::tenv::set_var("XDG_STATE_HOME", dir.path().join("state"));
        Self {
            _dir: dir,
            previous,
        }
    }
}
impl Drop for PrivateFiles {
    fn drop(&mut self) {
        for (key, value) in &self.previous {
            if let Some(value) = value {
                crate::tenv::set_var(key, value);
            } else {
                crate::tenv::remove_var(key);
            }
        }
    }
}

fn render(state: &SettingsState) -> Renderer {
    let mut pixels = Renderer::new(1280, 720);
    let theme = Theme::dark();
    pixels.clear(theme.bg);
    state.draw_active_panel(&mut pixels, &theme, &mut FontCache::new(13.0), 272, 16, 944);
    pixels
}
fn choose(state: &mut SettingsState, schedule: Schedule) {
    render(state);
    let action = Act::UpdateSchedule(schedule);
    let (x, y) = hits::centre_of(&action).expect("the drawn schedule has a real hit target");
    state.handle_click(x, y);
    assert_eq!(hits::performed().last(), Some(&action));
    let wire = std::fs::read_to_string(prefs::config_path().unwrap()).unwrap();
    assert_eq!(
        Schedule::from_config(&wire),
        schedule,
        "the checker reads the exact file written by a real click"
    );
    assert_eq!(prefs::load(), schedule);
}

#[derive(Default)]
struct PackageKitTimer {
    checks: usize,
}
impl PackageKitTimer {
    fn tick(&mut self, now: u64) {
        let wire = std::fs::read_to_string(prefs::config_path().unwrap()).unwrap();
        if sankasi_updates::check_due(Schedule::from_config(&wire), prefs::last_checked(), now) {
            self.checks += 1;
            let summary = sankasi_updates::Summary::of(&[], false);
            sankasi_updates::write_status(
                &prefs::status_path(),
                &sankasi_updates::status_json(&summary, &[], now, 0),
            )
            .unwrap();
        }
    }
}

#[test]
fn bl571_real_settings_clicks_drive_mocked_packagekit_timer_and_last_check_pixels() {
    let _files = PrivateFiles::new();
    let path = prefs::config_path().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"schedule":"daily","future_setting":{"keep":true}}"#,
    )
    .unwrap();
    let mut state = SettingsState::new();
    state.jump_to_panel(
        SettingsState::panel_from_env(Some("Updates")).expect("Updates is navigable"),
    );
    let mut timer = PackageKitTimer::default();
    let now = 1_795_000_000;
    choose(&mut state, Schedule::Manual);
    let before = render(&state);
    timer.tick(now);
    assert_eq!(
        timer.checks, 0,
        "manual never triggers a background package query"
    );
    assert_eq!(prefs::last_checked_label(), "Not checked yet");
    choose(&mut state, Schedule::Hours12);
    timer.tick(now);
    assert_eq!(timer.checks, 1);
    assert_eq!(prefs::last_checked(), Some(now));
    assert_eq!(prefs::last_checked_label(), "2026-11-18 11:06 UTC");
    let after = render(&state);
    let y = 16
        + crate::layout::title_h()
        + crate::panels::section_h()
        + crate::panels::card_height(Schedule::OFFERED.len() as u32) as i32
        + 24
        + crate::panels::section_h();
    let changed = (y..y + crate::panels::card_height(1) as i32)
        .flat_map(|row| (272..1216).map(move |x| row as usize * 1280 + x))
        .filter(|&i| before.pixels()[i] != after.pixels()[i])
        .count();
    assert!(
        changed > 30,
        "successful checks change the real Last checked row pixels ({changed})"
    );
    timer.tick(now + 12 * 3600 - 601);
    assert_eq!(
        timer.checks, 1,
        "every 12 hours keeps the checker asleep before its due boundary"
    );
    let weekly = now + 12 * 3600 - 600;
    timer.tick(weekly);
    assert_eq!(timer.checks, 2);
    choose(&mut state, Schedule::Daily);
    timer.tick(weekly + 86400 - 601);
    assert_eq!(timer.checks, 2);
    timer.tick(weekly + 86400 - 600);
    assert_eq!(timer.checks, 3);
    choose(&mut state, Schedule::Manual);
    timer.tick(weekly + 100 * 86400);
    assert_eq!(timer.checks, 3);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        saved["future_setting"]["keep"], true,
        "unrelated preferences survive all schedule changes"
    );
    assert!(
        crate::a11y_tree::describe(&Act::UpdateSchedule(Schedule::Manual))
            .1
            .contains("Manual automatic update checks, selected")
    );
    assert!(
        crate::a11y_tree::describe(&Act::UpdateSchedule(Schedule::Daily))
            .1
            .starts_with("Daily automatic")
    );
    if let Ok(path) = crate::tenv::var("BL571_RENDER_PATH") {
        let image = render(&state);
        let bytes: Vec<u8> = image
            .pixels()
            .iter()
            .flat_map(|&pixel| [(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8])
            .collect();
        image::save_buffer(path, &bytes, 1280, 720, image::ColorType::Rgb8).unwrap();
    }
}

#[test]
fn bl571_bad_preferences_are_preserved_and_missing_status_never_claims_a_check() {
    let _files = PrivateFiles::new();
    let path = prefs::config_path().unwrap();
    assert_eq!(prefs::load(), Schedule::Hours6, "BL3466: every 6 hours unless the person chose otherwise");
    assert_eq!(prefs::last_checked_label(), "Not checked yet");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for original in ["{bad", "[]"] {
        std::fs::write(&path, original).unwrap();
        assert!(prefs::save(Schedule::Weekly).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }
    std::fs::create_dir_all(prefs::status_path().parent().unwrap()).unwrap();
    for original in [
        r#"{"checked_at":"yesterday"}"#,
        r#"{"checked_at":-1}"#,
        "{}",
        "bad",
    ] {
        std::fs::write(prefs::status_path(), original).unwrap();
        assert_eq!(prefs::last_checked(), None);
        assert_eq!(prefs::last_checked_label(), "Not checked yet");
    }
}

#[test]
fn bl571_empty_state_home_shows_the_checkers_home_timestamp() {
    let _files = PrivateFiles::new();
    crate::tenv::set_var("XDG_STATE_HOME", "");
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    let status = home.join(".local/state/sankasi/updates.json");
    assert_eq!(
        prefs::status_path(),
        status,
        "an empty state override must not make Settings depend on its working directory"
    );
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Updates")).unwrap());
    let before = render(&state);
    assert_eq!(prefs::last_checked_label(), "Not checked yet");
    sankasi_updates::write_status(
        &status,
        &sankasi_updates::status_json(
            &sankasi_updates::Summary::of(&[], false),
            &[],
            1_700_000_000,
            0,
        ),
    )
    .unwrap();
    assert_eq!(prefs::last_checked_label(), "2023-11-14 22:13 UTC");
    let after = render(&state);
    assert_ne!(
        before.pixels(),
        after.pixels(),
        "the real Updates pane must show the successful checker timestamp"
    );
}
