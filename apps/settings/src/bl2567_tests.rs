/// BL2567: Battery health section in Power settings — headless pixel test.
///
/// Mocks a battery with 75 % health (amber bucket), 342 cycles and a last-full-charge
/// timestamp 2 days ago, then renders the Power pane and verifies:
///   1. The amber bar fill colour ([255, 193, 7]) is present in the bar region.
///   2. The "Cycle count" row renders visible text pixels.
///   3. The "Last full charge" row renders visible text pixels.
///   4. `parse_battery_health_uevent` correctly extracts fields from a uevent block.
///   5. `format_relative_date` produces human-readable relative strings.
#[cfg(test)]
mod bl2567_tests {
    use crate::panels::{draw_power_for_test, section_h};
    use crate::power;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;

    /// Mirror of panels/mod.rs ROOMY_ROW_HEIGHT (private const, not re-exported).
    const ROOMY_ROW_HEIGHT: u32 = 36;
    use sankasi_ui::theme::Theme;

    /// Build a fake BatteryHealth at 75 % (amber bucket) with known cycle count and timestamp.
    fn fake_health_75() -> power::BatteryHealth {
        use std::time::{SystemTime, UNIX_EPOCH};
        let two_days_ago = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs().saturating_sub(2 * 86400))
            .unwrap_or(1_700_000_000);
        power::BatteryHealth {
            present: true,
            design_capacity_uwh: 60_000_000,
            full_charge_capacity_uwh: 45_000_000, // 75 %
            health_percent: 75,
            cycle_count: 342,
            last_full_charge_epoch: Some(two_days_ago),
        }
    }

    #[test]
    fn bl2567_battery_health_section_renders_amber_bar_cycle_count_and_timestamp() {
        // Install fake battery state (so has_battery is true) and fake health.
        let pm = power::FakePowerManager::new().with_battery(power::BatteryState {
            present: true,
            percent: 72,
            charging: false,
            time_remaining: Some("3h 10m".into()),
        });
        power::install_fake_power(pm);
        let health = fake_health_75();
        power::install_fake_battery_health(health.clone());

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(500, 1000);
        buf.clear(theme.bg);
        draw_power_for_test(&mut buf, &theme, &mut font, 20, 20, 460);

        let bg = sankasi_toolkit::render::pack(theme.bg);
        let pixels = buf.pixels();
        let w = 500u32;

        // § 1. Amber bar fill: scan the health bar region for the amber colour [255, 193, 7].
        // The bar starts after the Battery row + section header. Approximate y range:
        // y_start ≈ 20 + section_h() + ROOMY_ROW_HEIGHT (battery row) + section_h() (health header)
        // bar is 16 px tall at that y.
        let sh = section_h() as i32;
        let rh = ROOMY_ROW_HEIGHT as i32;
        let _ = (sh, rh);
        let bar_x_start = 20 + 12; // x + 12 padding
        let bar_x_end = 20 + 460 - 12; // x + card_w - 12
        let amber = sankasi_toolkit::render::pack([255, 193, 7]);
        // BL9005 (BL5072/BL5302): the cards above the bar moved (Profiles card, the Measured/Reported lines): the bar's top is the first row
        // with amber in its track, found rather than computed
        let bar_y_start = (0..900i32)
            .find(|&y| (bar_x_start..bar_x_end).filter(|&x| pixels[(y as u32 * w + x as u32) as usize] == amber).count() > 20)
            .expect("an amber bar is drawn");
        let bar_y_end = bar_y_start + 16;
        let amber_pixels: usize = (bar_y_start..bar_y_end)
            .flat_map(|y| (bar_x_start..bar_x_end).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if x < 0 || y < 0 || x >= w as i32 || y >= 1000 { return false; }
                pixels[(y as u32 * w + x as u32) as usize] == amber
            })
            .count();
        assert!(
            amber_pixels > 50,
            "BL2567: amber bar fill must render visible pixels at 75% health, got {} (expected >50)",
            amber_pixels
        );

        // § 2. "Cycle count" row: sample the row region below the bar for non-background pixels.
        let cycle_row_y = bar_y_start + 16 + 8; // bar + gap
        let cycle_row_end = cycle_row_y + rh;
        let cycle_ink: usize = (cycle_row_y..cycle_row_end)
            .flat_map(|y| (20..480).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if x < 0 || y < 0 || x >= w as i32 || y >= 1000 { return false; }
                pixels[(y as u32 * w + x as u32) as usize] != bg
            })
            .count();
        assert!(
            cycle_ink > 100,
            "BL2567: Cycle count row must render visible text, got {} ink pixels",
            cycle_ink
        );

        // § 3. "Last full charge" row: same check one row below.
        let last_row_y = cycle_row_y + rh;
        let last_row_end = last_row_y + rh;
        let last_ink: usize = (last_row_y..last_row_end)
            .flat_map(|y| (20..480).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if x < 0 || y < 0 || x >= w as i32 || y >= 1000 { return false; }
                pixels[(y as u32 * w + x as u32) as usize] != bg
            })
            .count();
        assert!(
            last_ink > 100,
            "BL2567: Last full charge row must render visible text, got {} ink pixels",
            last_ink
        );

        power::remove_fake_battery_health();
        power::remove_fake_power();
    }

    #[test]
    fn bl2567_parse_uevent_extracts_health_fields() {
        let uevent = "\
POWER_SUPPLY_NAME=BAT0\n\
POWER_SUPPLY_STATUS=Discharging\n\
POWER_SUPPLY_PRESENT=1\n\
POWER_SUPPLY_TECHNOLOGY=Li-ion\n\
POWER_SUPPLY_CYCLE_COUNT=342\n\
POWER_SUPPLY_VOLTAGE_MIN_DESIGN=11400000\n\
POWER_SUPPLY_VOLTAGE_NOW=12690000\n\
POWER_SUPPLY_POWER_NOW=0\n\
POWER_SUPPLY_ENERGY_FULL_DESIGN=60000000\n\
POWER_SUPPLY_ENERGY_FULL=45000000\n\
POWER_SUPPLY_ENERGY_NOW=33750000\n\
POWER_SUPPLY_CAPACITY=75\n\
POWER_SUPPLY_MODEL_NAME=LNV-5B10W51864\n";
        let h = power::parse_battery_health_uevent(uevent);
        assert!(h.present, "BL2567: uevent with ENERGY_FULL_DESIGN must be present");
        assert_eq!(h.design_capacity_uwh, 60_000_000);
        assert_eq!(h.full_charge_capacity_uwh, 45_000_000);
        assert_eq!(h.health_percent, 75, "BL2567: 45M/60M must yield 75%");
        assert_eq!(h.cycle_count, 342, "BL2567: cycle count must match uevent value");
        assert_eq!(h.colour_bucket(), "amber", "BL2567: 75% must be amber bucket");
    }

    #[test]
    fn bl2567_format_relative_date_produces_human_strings() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1_700_000_000);

        // 2 days ago → "2 days ago"
        let two_days = power::format_relative_date(now.saturating_sub(2 * 86400));
        assert_eq!(two_days, "2 days ago", "BL2567: 2-day-old timestamp");

        // 5 hours ago → "5 hours ago"
        let five_hours = power::format_relative_date(now.saturating_sub(5 * 3600));
        assert_eq!(five_hours, "5 hours ago", "BL2567: 5-hour-old timestamp");

        // 30 minutes ago → "30 min ago"
        let thirty_min = power::format_relative_date(now.saturating_sub(30 * 60));
        assert_eq!(thirty_min, "30 min ago", "BL2567: 30-minute-old timestamp");

        // Just now (< 60 s) → "just now"
        let just_now = power::format_relative_date(now.saturating_sub(10));
        assert_eq!(just_now, "just now", "BL2567: <60s timestamp");
    }

    #[test]
    fn bl2567_colour_buckets_match_spec_thresholds() {
        let green = power::BatteryHealth { present: true, design_capacity_uwh: 100, full_charge_capacity_uwh: 80, health_percent: 80, cycle_count: 0, last_full_charge_epoch: None };
        let amber = power::BatteryHealth { present: true, design_capacity_uwh: 100, full_charge_capacity_uwh: 60, health_percent: 60, cycle_count: 0, last_full_charge_epoch: None };
        let red = power::BatteryHealth { present: true, design_capacity_uwh: 100, full_charge_capacity_uwh: 59, health_percent: 59, cycle_count: 0, last_full_charge_epoch: None };
        assert_eq!(green.colour_bucket(), "green", "BL2567: ≥80% is green");
        assert_eq!(amber.colour_bucket(), "amber", "BL2567: 60-79% is amber");
        assert_eq!(red.colour_bucket(), "red", "BL2567: <60% is red");
    }
}