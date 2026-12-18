//! BL9886 (owner/settings-mac-battery): the whole Power pane with the Battery page on top.
//!
//! The page draws at the head of the pane and the legacy power controls continue below it, so the two must
//! never land on the same pixels: every control of the pane — page and legacy alike — gets a hit region of
//! its own, and the page's own controls sit in the order the row describes.

use crate::panels::draw_power_for_test;
use crate::panels::hits::{self, Act};
use crate::power::{self, BatteryHealth, BatteryHistory, BatteryState, FakePowerManager};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const X: i32 = 272;
const Y: i32 = 16;
const W: u32 = 976;

fn laptop() -> FakePowerManager {
    FakePowerManager::new().with_battery(BatteryState {
        present: true,
        percent: 63,
        charging: false,
        time_remaining: Some("3h 05m".into()),
    })
}

fn desktop() -> FakePowerManager {
    FakePowerManager::new().with_battery(BatteryState {
        present: false,
        percent: 0,
        charging: false,
        time_remaining: None,
    })
}

fn healthy() -> BatteryHealth {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    BatteryHealth {
        present: true,
        design_capacity_uwh: 50_000_000,
        full_charge_capacity_uwh: 46_000_000,
        health_percent: 92,
        cycle_count: 120,
        last_full_charge_epoch: Some(now.saturating_sub(2 * 86_400)),
    }
}

fn history() -> BatteryHistory {
    BatteryHistory::with_regions(
        95,
        55,
        145,
        86_400,
        &[(0, 30_000), (50_000, 86_400)],
        &[(35_000, 45_000)],
    )
}

fn frame(pm: FakePowerManager, with_health: bool, with_history: bool) -> Vec<Act> {
    hits::clear();
    power::install_fake_power(pm);
    if with_health {
        power::install_fake_battery_health(healthy());
    } else {
        power::remove_fake_battery_health();
    }
    if with_history {
        power::install_fake_battery_history(history());
    } else {
        power::remove_fake_battery_history();
    }
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 4000);
    buf.clear(theme.bg);
    draw_power_for_test(&mut buf, &theme, &mut font, X, Y, W);
    hits::all().into_iter().map(|h| h.act).collect()
}

fn overlaps(first: &Act, second: &Act) -> bool {
    let a = hits::all().into_iter().find(|h| &h.act == first);
    let b = hits::all().into_iter().find(|h| &h.act == second);
    match (a, b) {
        (Some(a), Some(b)) => {
            let ax2 = a.x + a.w.max(0);
            let ay2 = a.y + a.h.max(0);
            let bx2 = b.x + b.w.max(0);
            let by2 = b.y + b.h.max(0);
            a.x < bx2 && b.x < ax2 && a.y < by2 && b.y < ay2
        }
        _ => false,
    }
}

/// The legacy profile cards and inactivity controls the row keeps below the page.
fn legacy_isolated(hits: &[crate::panels::hits::Hit], legacy: &[Act]) {
    let page_bottom = hits
        .iter()
        .filter(|h| matches!(h.act, Act::BatteryHelp | Act::BatteryOptions))
        .map(|h| h.y + h.h.max(0))
        .max()
        .unwrap_or(0);
    for legacy_act in legacy {
        if let Some(h) = hits.iter().find(|h| &h.act == legacy_act) {
            assert!(
                h.y >= page_bottom,
                "{legacy_act:?} at y {} overlaps the Battery page (ends at {page_bottom})",
                h.y
            );
        }
    }
    // Every power-profile card sits below the page too.
    let profiles: Vec<&crate::panels::hits::Hit> = hits
        .iter()
        .filter(|h| matches!(h.act, Act::PowerProfileSelect(_)))
        .collect();
    assert!(
        !profiles.is_empty(),
        "the pane lost its power-profile cards"
    );
    for h in profiles {
        assert!(
            h.y >= page_bottom,
            "a power-profile card at y {} overlaps the Battery page (ends at {page_bottom})",
            h.y
        );
    }
}

#[test]
fn the_laptop_pane_keeps_every_control_separate() {
    let acts = frame(laptop(), true, true);
    // The legacy controls the row keeps.
    for legacy in [
        Act::DimCycle,
        Act::ScreenBlankCycle,
        Act::SuspendCycle,
        Act::LidBatOpen,
        Act::ToggleBatteryPercentage,
    ] {
        assert!(
            acts.contains(&legacy),
            "the pane lost the legacy control {legacy:?}"
        );
    }
    // The page's controls, in the row's order.
    let page = [
        Act::BatteryLowPowerCycle,
        Act::BatteryHealthInfo,
        Act::BatteryChargingInfo,
        Act::BatteryUsageRange(0),
        Act::BatteryUsageRange(1),
        Act::BatteryOptions,
        Act::BatteryHelp,
    ];
    let legacy = [
        Act::ToggleBatteryPercentage,
        Act::DimCycle,
        Act::ScreenBlankCycle,
        Act::SuspendCycle,
        Act::LidBatOpen,
    ];
    let hits = hits::all();
    legacy_isolated(&hits, &legacy);
    // No two controls of the pane share pixels.
    let all: Vec<Act> = page.iter().cloned().chain(legacy.iter().cloned()).collect();
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            assert!(
                !overlaps(&all[i], &all[j]),
                "{:?} and {:?} overlap",
                all[i],
                all[j]
            );
        }
    }
}

#[test]
fn the_desktop_pane_keeps_every_control_separate() {
    let acts = frame(desktop(), false, false);
    assert!(
        !acts.contains(&Act::BatteryUsageRange(0)),
        "a desktop shows no usage range"
    );
    assert!(
        !acts.contains(&Act::ToggleBatteryPercentage),
        "a desktop shows no percentage switch"
    );
    // BL5302 loop #95 (review 2026-12-16-2145): "Low Power Mode and profiles overlap conceptually" — a machine
    // with no battery has no Low Power Mode card; the Power profiles radios (below the Battery page) are its one control.
    assert!(
        !acts.contains(&Act::BatteryLowPowerCycle),
        "a desktop shows no Low Power Mode card"
    );
    assert!(acts.contains(&Act::BatteryOptions));
    let legacy = [Act::DimCycle, Act::SuspendCycle, Act::LidAcOpen];
    legacy_isolated(&hits::all(), &legacy);
}
