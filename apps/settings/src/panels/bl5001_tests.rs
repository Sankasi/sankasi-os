//! BL5001 (ux/settings-polish-power): Settings > Battery and Power polish pass —
//! the charge-threshold rows exist once (not duplicated), every control on the
//! page is reachable from Settings search, and the pane's footer stays clear.

use super::*;

/// BL5001: with charge-threshold support the Power pane registers exactly one
/// "Start charging at" and one "Stop charging at" hit — the duplicate
/// unconditional rows (which drew the labels a second time with stale direct-set
/// actions) are gone.
#[test]
fn bl5001_charge_threshold_rows_appear_once() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 2000);
    buf.clear(theme.bg);
    hits::clear();
    crate::power::install_fake_power(crate::power::FakePowerManager::new().with_battery(
        crate::power::BatteryState { present: true, percent: 72, charging: false, time_remaining: Some("3h 10m".into()) },
    ));
    crate::power::install_fake_charge_threshold_support(true);
    draw_power_for_test(&mut buf, &theme, &mut font, 272, 20, 596);
    let hits = hits::all();
    let starts = hits.iter().filter(|h| matches!(h.act, Act::ChargeStartCycle) || matches!(h.act, Act::BatteryChargeStartSet(_))).count();
    let stops = hits.iter().filter(|h| matches!(h.act, Act::ChargeStopCycle) || matches!(h.act, Act::BatteryChargeStopSet(_))).count();
    assert_eq!(starts, 1, "exactly one Start-charging row (got {starts})");
    assert_eq!(stops, 1, "exactly one Stop-charging row (got {stops})");
    crate::power::remove_fake_charge_threshold_support();
}

/// BL5001: search finds every control on the page — each section of the pane's
/// vocabulary has terms, so a query like "charge limit" or "power saver" lands
/// inside the matching section rather than only at the pane level.
#[test]
fn bl5001_search_reaches_every_control_section() {
    let vocab = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/vocab/power.toml"));
    for term in ["charge limit", "power saver", "background apps", "session restore", "idle", "battery health", "blank screen"] {
        assert!(vocab.contains(term), "BL5001: search must find '{term}' on the Power page");
    }
    let index = crate::host::vocabulary::of(&Panel::Power);
    assert!(index.sections.len() >= 8, "BL5001: the power vocabulary covers every section (got {})", index.sections.len());
}
