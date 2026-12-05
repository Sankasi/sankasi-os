//! Exercise the rendered selector and real preference I/O in isolated processes.
//! HOME/XDG_CONFIG_HOME are never mutated in the parallel test runner.
use crate::state::{AutoUpdateSchedule as Schedule, ClickAction, StoreState, Tab, UpdateHit};
use sankasi_toolkit::{
    render::{u32_to_rgb, Renderer},
    text::FontCache,
};
use sankasi_ui::theme::Theme;
use std::{path::Path, process::Command};

const CHILD: &str = "bl1212_tests::bl1212_schedule_child";
const WIDTH: u32 = 1200;
const HEIGHT: u32 = 800;

fn run_child(root: &Path, mode: &str, expected: Schedule, next: Schedule) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            CHILD,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("xdg"))
        .env("BL1212_MODE", mode)
        .env("BL1212_EXPECTED", expected.as_str())
        .env("BL1212_NEXT", next.as_str())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{mode}:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "child must actually run"
    );
}

fn frame(state: &StoreState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut pixels = Renderer::new(WIDTH, HEIGHT);
    pixels.clear(theme.bg);
    crate::ui_updates::draw(&mut pixels, &theme, &mut font, 0, 0, WIDTH, HEIGHT, state);
    pixels
}

fn rect(state: &StoreState, hit: UpdateHit) -> (i32, i32, i32, i32) {
    state
        .update_hits
        .borrow()
        .iter()
        .find(|(_, h)| *h == hit)
        .map(|(r, _)| *r)
        .expect("the control must be drawn and clickable")
}

fn click(state: &mut StoreState, hit: UpdateHit) -> ClickAction {
    let (x, y, w, h) = rect(state, hit);
    assert!(x >= 200 && y >= 0 && x + w <= WIDTH as i32 && y + h < HEIGHT as i32);
    state.handle_click(x + w / 2, y + h / 2, WIDTH)
}

fn assert_selection(state: &StoreState) {
    let pixels = frame(state);
    for schedule in [Schedule::Daily, Schedule::Weekly, Schedule::Manual] {
        let (x, y, _, _) = rect(state, UpdateHit::Schedule(schedule));
        let color = u32_to_rgb(pixels.pixels()[(y as u32 * WIDTH + x as u32 + 8) as usize]);
        assert_eq!(
            color == Theme::dark().accent,
            schedule == state.auto_update_schedule,
            "only the persisted selection should have the accent fill: {schedule:?}"
        );
    }
}

#[test]
fn bl1212_rendered_schedule_persists_across_processes_and_drives_check_policy() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("xdg/sankasi/auto-updates.json");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, r#"{"schedule":"daily","other":{"keep":true}}"#).unwrap();
    let fallback = root.path().join("home/.config/sankasi/auto-updates.json");
    std::fs::create_dir_all(fallback.parent().unwrap()).unwrap();
    std::fs::write(&fallback, r#"{"schedule":"manual","home-only":true}"#).unwrap();
    let original_fallback = std::fs::read(&fallback).unwrap();
    let mut previous = Schedule::Daily;
    for next in [Schedule::Weekly, Schedule::Manual, Schedule::Daily] {
        run_child(root.path(), "select", previous, next);
        // Another process executes the same loader used by Store startup.
        run_child(root.path(), "read", next, next);
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
        assert_eq!(value["schedule"], next.as_str());
        assert_eq!(
            value["other"]["keep"], true,
            "keep unrelated Settings preferences"
        );
        assert_eq!(
            std::fs::read(&fallback).unwrap(),
            original_fallback,
            "XDG config wins over HOME"
        );
        previous = next;
    }
}

#[test]
fn bl1212_failed_schedule_write_preserves_policy_and_displays_recoverable_error() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("xdg/sankasi/auto-updates.json");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, r#"{"schedule":"weekly","other":{"keep":true}}"#).unwrap();
    run_child(root.path(), "failure", Schedule::Weekly, Schedule::Manual);
    run_child(root.path(), "read", Schedule::Manual, Schedule::Manual);
}

#[test]
#[ignore = "subprocess worker; invoked by the BL1212 tests with isolated preference paths"]
fn bl1212_schedule_child() {
    let mode = std::env::var("BL1212_MODE").expect("only run from isolated parent test");
    let expected = Schedule::from_str(&std::env::var("BL1212_EXPECTED").unwrap());
    let next = Schedule::from_str(&std::env::var("BL1212_NEXT").unwrap());
    let mut state = StoreState::new_for_test();
    // Use the production startup loader without PackageKit/system catalog I/O.
    state.auto_update_schedule = StoreState::load_auto_update_schedule();
    state.active_tab = Tab::Updates;
    assert_eq!(state.auto_update_schedule, expected);
    assert_selection(&state);
    let path = sankasi_updates::preferences::config_path();
    let mut clean_error_region = None;
    if mode == "failure" {
        let original = std::fs::read(&path).unwrap();
        let before = frame(&state);
        let (_, y, _, _) = rect(&state, UpdateHit::Schedule(next));
        std::fs::write(&path, "invalid existing preference document").unwrap();
        assert_eq!(
            click(&mut state, UpdateHit::Schedule(next)),
            ClickAction::Redraw
        );
        assert_eq!(state.auto_update_schedule, expected);
        assert!(state
            .update_schedule_error
            .as_deref()
            .unwrap()
            .contains("Previous schedule kept"));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "invalid existing preference document"
        );
        assert_selection(&state);
        let failed = frame(&state);
        let ink = (y + 44..y + 68)
            .flat_map(|row| (230..1100).map(move |x| row as usize * WIDTH as usize + x))
            .filter(|&i| before.pixels()[i] != failed.pixels()[i])
            .count();
        assert!(
            ink > 50,
            "the save error must be painted below the selector: {ink}"
        );
        clean_error_region = Some((
            y,
            (y + 44..y + 68)
                .flat_map(|row| {
                    before.pixels()
                        [row as usize * WIDTH as usize + 230..row as usize * WIDTH as usize + 1100]
                        .to_vec()
                })
                .collect::<Vec<_>>(),
        ));
        // Fix the external error, then retry through the same rendered control.
        std::fs::write(&path, original).unwrap();
    }
    if mode != "read" {
        assert_eq!(
            click(&mut state, UpdateHit::Schedule(next)),
            ClickAction::Redraw
        );
        assert_eq!(state.auto_update_schedule, next);
        assert!(state.update_schedule_error.is_none());
        assert_eq!(sankasi_updates::preferences::load_schedule(&path), next);
        assert_selection(&state);
        if let Some((y, expected)) = clean_error_region {
            let recovered = frame(&state);
            let actual: Vec<_> = (y + 44..y + 68)
                .flat_map(|row| {
                    recovered.pixels()
                        [row as usize * WIDTH as usize + 230..row as usize * WIDTH as usize + 1100]
                        .to_vec()
                })
                .collect();
            assert_eq!(
                actual, expected,
                "a successful retry must erase the error glyphs"
            );
        }
    }
    let selected = state.auto_update_schedule;
    let last = 1_795_000_000;
    match selected {
        Schedule::Manual => {
            assert!(!sankasi_updates::check_due(selected, None, last));
            assert!(!sankasi_updates::check_due(
                selected,
                Some(last),
                last + 30 * 86400
            ));
        }
        Schedule::Hours4 | Schedule::Hours6 | Schedule::Hours12 | Schedule::Daily | Schedule::Weekly => {
            let interval = selected.interval_secs().unwrap();
            assert!(sankasi_updates::check_due(selected, None, last));
            assert!(!sankasi_updates::check_due(
                selected,
                Some(last),
                last + interval - 601
            ));
            assert!(sankasi_updates::check_due(
                selected,
                Some(last),
                last + interval
            ));
        }
    }
    // Manual scheduling must still leave an explicit Check now action available.
    assert_eq!(
        click(&mut state, UpdateHit::CheckNow),
        ClickAction::CheckUpdates
    );
}
