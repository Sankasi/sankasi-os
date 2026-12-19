//! BL5302 (defect/26-settings-power, loop #138 review 2026-12-16-0812, 1/5): the
//! Power pane stated the charging state twice — the header's `charging_status`
//! and the legacy "Battery — NN% - On battery" row, derived from a different
//! source than the header — so a charged machine read "Charged" above and
//! "100% - On battery" below on the same page. And with no history in the usage
//! range the card drew two empty plots (axes, charging strip, date) instead of
//! saying so. The pane now states the charging status once, and the usage card
//! explains the first-use state until UPower has recorded something.
use super::*;
use crate::panels::hits::{self, Act};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn laptop() -> crate::power::FakePowerManager {
    crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
        present: true,
        percent: 100,
        charging: false,
        time_remaining: None,
    })
}

/// The whole Power pane's drawn text in `theme`, cleared of any prior log.
fn pane_labels(theme: &Theme) -> Vec<String> {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 1600);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_power_for_test(&mut buf, theme, &mut font, 20, 20, 700);
    crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

/// The pane states the charging status exactly once, in both looks: the header
/// summary. The legacy percent-state row is gone.
#[test]
fn bl5302_power_states_the_charging_status_once() {
    let _pm = crate::power::install_fake_power(laptop());
    crate::power::remove_fake_battery_history();
    for theme in [Theme::dark(), Theme::light()] {
        let labels = pane_labels(&theme);
        let status = crate::power::charging_status(&crate::power::get_battery_state());
        let n = labels.iter().filter(|t| t.as_str() == status.as_str()).count();
        assert_eq!(
            n, 1,
            "the charging status ({status:?}) is stated once per pane, got {n} in {labels:?}"
        );
        assert!(
            !labels.iter().any(|t| t.contains("% - ")),
            "the contradictory percent-state row is gone, got {:?}",
            labels
        );
    }
}

/// With no history in the range the usage card explains the first-use state
/// instead of drawing empty plots: no headings, no axes, no charging strip
/// labels, no date line.
#[test]
fn bl5302_usage_card_explains_first_use_instead_of_empty_plots() {
    let _pm = crate::power::install_fake_power(laptop());
    crate::power::remove_fake_battery_history();
    let labels = pane_labels(&Theme::dark());
    assert!(
        labels
            .iter()
            .any(|t| t.contains("No usage history recorded yet")),
        "the card states the first-use state, got {:?}",
        labels
    );
    for gone in [
        "Battery Level",
        "Screen On Usage",
        "100%",
        "50%",
        "0%",
        "0m",
        "60m",
    ] {
        assert!(
            !labels.iter().any(|t| t == gone),
            "the empty plot's {gone:?} must not draw, got {:?}",
            labels
        );
    }
}

/// With recorded history the plots still draw: the empty state is only for a
/// machine whose battery has nothing recorded yet.
#[test]
fn bl5302_usage_card_plots_when_history_exists() {
    let _pm = crate::power::install_fake_power(laptop());
    crate::power::install_fake_battery_history(crate::power::BatteryHistory::with_regions(
        95,
        55,
        145,
        86_400,
        &[(0, 30_000), (50_000, 86_400)],
        &[(35_000, 45_000)],
    ));
    let labels = pane_labels(&Theme::dark());
    assert!(
        labels.iter().any(|t| t == "Battery Level"),
        "the charge plot heading draws with recorded history, got {:?}",
        labels
    );
    assert!(
        labels.iter().any(|t| t == "Screen On Usage"),
        "the screen-on plot heading draws with recorded history, got {:?}",
        labels
    );
    crate::power::remove_fake_battery_history();
}

/// The empty state removes geometry, not controls that still mean something:
/// with recorded history the range switch and the pop-ups stay registered.
#[test]
fn bl5302_empty_state_keeps_the_pane_controls_registered() {
    let _pm = crate::power::install_fake_power(laptop());
    crate::power::remove_fake_battery_history();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 1600);
    let theme = Theme::dark();
    buf.clear(theme.bg);
    hits::clear();
    draw_power_for_test(&mut buf, &theme, &mut font, 20, 20, 700);
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(
        acts.contains(&Act::BatteryOptions) && acts.contains(&Act::BatteryHelp),
        "the Options and help controls survive the empty state, got {acts:?}"
    );
}