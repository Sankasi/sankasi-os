//! BL2935: dock icon add and remove stress, through the bar's real code: the pin list (`pins::toggle`, `write_pins`, `parse_pins`: what the
//! launcher writes and the bar re-reads from desktop.json), the app row the bar builds from it, its real layout (`BarLayout::compute`, with the
//! "+N" overflow) and the icon cache the bar draws from (`IconCache::get_or_generic`). 50 favourites are added and then removed, one every
//! 200 ms of the stress clock (the run does not sleep: the clock is a counter), and after every operation the dock is checked: no duplicate
//! entry, every pinned app present (in the row or behind "+N"), an icon for each, nothing overlapping, and the layout and icon work of one
//! operation inside the 100 ms budget.

use crate::app_icons::IconCache;
use crate::bar::{BarLayout, ClockFormat, Element};
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub const STRESS_COUNT: usize = 50;
pub const STRESS_INTERVAL_MS: u64 = 200;
pub const MAX_RENDER_LATENCY_MS: u64 = 100;
/// The bar's width in the stress run: a 1920 px screen.
const BAR_W: f32 = 1920.0;

pub fn stress_app_id(index: usize) -> String {
    format!("stress-app-{:04}.desktop", index)
}

fn row_of(pins: &[String]) -> Vec<Element> {
    pins.iter()
        .map(|id| Element::AppIcon { app_id: id.clone(), label: id.trim_end_matches(".desktop").to_string(), icon: format!("no-such-icon-{id}"), running: false, active: false, pinned: true, workspace_count: 0, demands_attention: false, notification_count: 0 })
        .collect()
}

/// What one operation costs the bar and what the dock looks like afterwards.
pub struct Settled {
    pub layout: BarLayout,
    pub shown: Vec<String>,
    pub hidden: Vec<String>,
    pub elapsed: Duration,
}

/// The bar's work after the pin list changed: the app row, the layout, and the icon of every app drawn.
pub fn settle(pins: &[String], icons: &mut IconCache) -> Settled {
    let t = Instant::now();
    let row = row_of(pins);
    let mut layout = BarLayout::new();
    layout.compute(BAR_W, 28.0, &row, "", &|s| s.chars().count() as f32 * 7.0, 0, "us", &[], ClockFormat::TwentyFour);
    let shown: Vec<String> = layout.elements.iter().filter_map(|(e, ..)| if let Element::AppIcon { app_id, .. } = e { Some(app_id.clone()) } else { None }).collect();
    let hidden: Vec<String> = layout.hidden_apps.iter().filter_map(|e| if let Element::AppIcon { app_id, icon, .. } = e { let _ = icon; Some(app_id.clone()) } else { None }).collect();
    for (e, ..) in &layout.elements {
        if let Element::AppIcon { app_id, icon, .. } = e {
            icons.get_or_generic(icon, app_id, 20);
        }
    }
    Settled { layout, shown, hidden, elapsed: t.elapsed() }
}

pub fn assert_no_duplicates(ids: &[String]) -> bool {
    let set: HashSet<&String> = ids.iter().collect();
    set.len() == ids.len()
}

#[cfg(test)]
mod bl2935_tests {
    use super::*;
    use crate::pins;

    #[test]
    fn bl2935_the_bar_stays_correct_and_fast_while_50_favourites_are_added_and_removed_every_200_ms() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sankasi/desktop.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // another key of the file (Settings' shortcuts) must survive every write
        std::fs::write(&path, r#"{"shortcuts":[{"action":"lock","key":37}],"pinned_apps":[]}"#).unwrap();
        let mut icons = IconCache::default();
        let mut pins_now: Vec<String> = Vec::new();
        let mut worst = Duration::ZERO;
        let mut clock_ms = 0u64;
        let mut check = |pins_now: &Vec<String>, icons: &mut IconCache, what: &str, worst: &mut Duration| {
            // the bar re-reads the file (reload_pins_if_changed) and gets the list the launcher wrote
            let read = pins::parse_pins(&std::fs::read_to_string(&path).unwrap()).expect("the pins are in the file");
            assert_eq!(&read, pins_now, "{what}: the file holds what was pinned");
            assert!(assert_no_duplicates(&read), "{what}: no duplicate in the pin list");
            let s = settle(&read, icons);
            let mut all: Vec<String> = s.shown.clone();
            all.extend(s.hidden.iter().cloned());
            assert!(assert_no_duplicates(&all), "{what}: no icon twice in the row and its +N");
            let want: HashSet<&String> = read.iter().collect();
            let got: HashSet<&String> = all.iter().collect();
            assert_eq!(want, got, "{what}: every pinned app is in the row or behind +N");
            // nothing overlaps and everything is inside the bar
            let mut spans: Vec<(f32, f32)> = s.layout.elements.iter().map(|(_, x, _, w)| (*x, *x + *w)).collect();
            spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            for w in spans.windows(2) {
                assert!(w[0].1 <= w[1].0 + 0.01, "{what}: elements overlap: {:?} {:?}", w[0], w[1]);
            }
            assert!(spans.last().is_none_or(|l| l.1 <= BAR_W + 0.01), "{what}: inside the bar");
            // an icon for every app drawn (the theme's, or the designated glyph: never a missing tile)
            for id in &s.shown {
                let icon = format!("no-such-icon-{id}");
                assert!(icons.get_or_generic(&icon, id, 20).is_some(), "{what}: {id} has an icon");
            }
            *worst = (*worst).max(s.elapsed);
            // the 100 ms budget is enforced in a release build; an unoptimised build (cold icon lookups included) gets five times that
            let budget = if cfg!(debug_assertions) { MAX_RENDER_LATENCY_MS * 5 } else { MAX_RENDER_LATENCY_MS };
            assert!(s.elapsed < Duration::from_millis(budget), "{what}: one operation took {:?}", s.elapsed);
        };
        for i in 0..STRESS_COUNT {
            assert!(pins::toggle(&mut pins_now, &stress_app_id(i)), "pinned");
            pins::write_pins(&path, &pins_now).unwrap();
            clock_ms += STRESS_INTERVAL_MS;
            check(&pins_now, &mut icons, &format!("add {i} at {clock_ms} ms"), &mut worst);
        }
        assert_eq!(pins_now.len(), STRESS_COUNT);
        // a 1920 px bar cannot hold 50 icons: the rest are behind +N, and none is lost
        let s = settle(&pins_now, &mut icons);
        assert!(!s.hidden.is_empty() && s.shown.len() + s.hidden.len() == STRESS_COUNT, "{} shown, {} behind +N", s.shown.len(), s.hidden.len());
        // pinning one again is an unpin, never a duplicate; then everything is removed in the order added
        assert!(!pins::toggle(&mut pins_now, &stress_app_id(0)));
        pins::write_pins(&path, &pins_now).unwrap();
        check(&pins_now, &mut icons, "unpin 0", &mut worst);
        for i in 1..STRESS_COUNT {
            assert!(!pins::toggle(&mut pins_now, &stress_app_id(i)), "unpinned");
            pins::write_pins(&path, &pins_now).unwrap();
            clock_ms += STRESS_INTERVAL_MS;
            check(&pins_now, &mut icons, &format!("remove {i} at {clock_ms} ms"), &mut worst);
        }
        assert!(pins_now.is_empty());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"shortcuts\""), "the other settings of the file were kept: {text}");
        assert!(clock_ms >= 100 * STRESS_INTERVAL_MS - STRESS_INTERVAL_MS, "the run covered {clock_ms} ms of stress clock");
        eprintln!("BL2935: worst operation {worst:?}");
    }

    #[test]
    fn bl2935_the_stress_constants_are_the_rows() {
        assert_eq!((STRESS_COUNT, STRESS_INTERVAL_MS, MAX_RENDER_LATENCY_MS), (50, 200, 100));
    }
}
