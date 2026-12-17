//! BL5072 (loop21/power-users-appearance): Settings polish from the the test laptop review.
//!
//! 1. Power: the Battery Health card states the measured health (full-charge vs design
//!    capacity) and the separately reported charge, so a low charge never reads as
//!    degraded health; a zero-span history (all samples at one timestamp) draws the
//!    honest "no history" line instead of a flat vertical stub.
//! 2. Users: an account that cannot be removed still shows its Remove button, disabled,
//!    with a readable reason beside it.
//! 3. Appearance: a helper under the Palette row explains that the palette is the
//!    desktop's colour scheme, not the Light/Dark switch.
use super::*;
use crate::panels::hits::{self, Act};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn draw_power() -> Vec<String> {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 1600);
    buf.clear(theme.bg);
    hits::clear();
    draw_power_for_test(&mut buf, &theme, &mut font, 20, 20, 700);
    crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

/// 1: the health card separates measured health from the reported charge.
#[test]
fn bl5072_power_states_measured_health_apart_from_reported_charge() {
    let pm = crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
        present: true,
        percent: 18,
        charging: false,
        time_remaining: Some("1h 05m".into()),
    });
    crate::power::install_fake_power(pm);
    crate::power::install_fake_battery_health(crate::power::BatteryHealth {
        present: true,
        design_capacity_uwh: 60_000_000,
        full_charge_capacity_uwh: 51_000_000,
        health_percent: 85,
        cycle_count: 120,
        last_full_charge_epoch: Some(1_700_000_000),
    });
    let labels = draw_power();
    assert!(labels.iter().any(|t| t.contains("Measured: 85% of design capacity")),
        "the health card states the measured health, got {:?}", labels);
    assert!(labels.iter().any(|t| t.contains("Reported charge now: 18%")),
        "the health card names the reported charge separately, got {:?}", labels);
    crate::power::remove_fake_battery_health();
    crate::power::remove_fake_power();
}

/// 1b: a zero-span history (every sample at one timestamp) shows the honest note,
/// never a plotted stub.
#[test]
fn bl5072_power_zero_span_history_shows_the_note_not_a_graph() {
    let pm = crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
        present: true,
        percent: 60,
        charging: false,
        time_remaining: None,
    });
    crate::power::install_fake_power(pm);
    crate::power::remove_fake_battery_health();
    crate::power::install_fake_battery_history(crate::power::BatteryHistory {
        samples: vec![
            crate::power::BatterySample { seconds_ago: 0, percent: 60, charging: false, screen_on: true },
            crate::power::BatterySample { seconds_ago: 0, percent: 61, charging: false, screen_on: true },
        ],
    });
    let labels = draw_power();
    assert!(labels.iter().any(|t| t.contains("No charge history yet")),
        "a zero-span history says there is no usable history, got {:?}", labels);
    crate::power::remove_fake_battery_history();
    crate::power::remove_fake_power();
}

/// 2: the signed-in user's detail still shows a Remove button (disabled) with a reason.
#[test]
fn bl5072_users_unavailable_remove_still_shows_a_labelled_disabled_button_with_a_reason() {
    let fake = crate::accounts::FakeAccountsService::new();
    crate::accounts::install_fake_accounts(fake);
    USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    USER_REMOVE_ARMED.with(|e| *e.borrow_mut() = None);
    users_motion::begin_frame(std::time::Instant::now());
    let me = crate::system_info::current_user();
    let users = visible_users();
    let user = users.iter().find(|u| u.username == me)
        .unwrap_or_else(|| users.first().expect("a visible user"));
    USER_EXPANDED.with(|e| *e.borrow_mut() = Some(user.username.clone()));
    let theme = Theme::dark();
    users_motion::begin_frame(std::time::Instant::now());
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 900);
    buf.clear(theme.bg);
    hits::clear();
    draw_users(&mut buf, &theme, &mut font, 272, 16, 700);
    let captured = USERS_TEXT.with(|t| t.borrow().clone());
    assert!(captured.iter().any(|t| t.contains("Remove account")),
        "the unavailable Remove keeps its label, got {:?}", captured);
    assert!(captured.iter().any(|t| t.starts_with("Unavailable:")),
        "the pane explains why removal is unavailable, got {:?}", captured);
    let rows: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::UserRemoveAsk(_))).collect();
    assert!(rows.is_empty(), "the disabled Remove must not be clickable");
}

/// 3: BL9881 (owner/settings-mac-appearance-pane) replaced the Palette helper: the caption under the Theme
/// colour circles names the selected colour, and the mode controls stay reachable.
#[test]
fn bl9881_appearance_names_the_selected_colour_under_the_circles() {
    let theme = Theme::dark();
    let colours = crate::desktop_config::available_accent_colours();
    let (hex, name) = colours[0];
    crate::desktop_config::update(|c| {
        c.accent_colour = hex.to_string();
        c.accent_multicolor = false;
    })
    .unwrap();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 1000);
    buf.clear(theme.bg);
    hits::clear();
    set_highlight(None);
    draw_appearance(&mut buf, &theme, &mut font, 24, 12, 840);
    let labels: Vec<String> = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(labels.iter().any(|t| t == name),
        "the caption names the selected colour {name}, got {labels:?}");
    // the mode controls stay reachable
    let controls = hits::all();
    for mode in ["dark", "light", "auto"] {
        assert!(controls.iter().any(|h| h.act == Act::ThemeSet(mode)), "mode controls remain reachable");
    }
}
