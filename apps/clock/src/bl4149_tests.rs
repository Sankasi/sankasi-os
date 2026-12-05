//! BL4149 (dark-elevation addendum 4): timer cards use page_Y + 0.028 lift with no border
//! outline, verified at 900×508 scale 2 on the dark theme. The card interior must be at
//! least 0.025 ΔY brighter than the adjacent page background.

use crate::ui::{ClockUi, Now, Tab};
use chrono::{TimeZone, Utc};
use sankasi_appui::Fonts;
use sankasi_clock::alarms::Alarms;
use sankasi_clock::tz_search::Database;
use sankasi_clock::worldclock::WorldClocks;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

#[test]
fn bl4149_timer_card_lift_no_border_at_scale_2() {
    let mut theme = Theme::dark();
    theme.reduce_transparency = false;
    theme.hc = false;
    // Render the shipped ClockUi timer view at 900×508 logical, scale 2.
    let (w, h) = (900u32, 508u32);
    let mut buf = Renderer::new_scaled_f(w, h, 2.0);
    let mut ui = ClockUi::new(WorldClocks::default(), Alarms::default(), Database::system());
    ui.tab = Tab::Timers;
    ui.timers.start_paused(5, "render-test");
    let now = Now { utc: Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap(), zone: "UTC".into(), mono_ms: 0 };
    ui.draw(&mut buf, &theme, &mut Fonts::new(), (w, h), &now);
    // The shipped card is at (16, TAB_H + STRIP_H) = (16, 88).
    let card_x: i32 = 16;
    let card_y: i32 = 88;
    let (bw, _bh) = buf.size_px();
    let scale = 2u32;
    let card_px = ((card_y + 14) as u32 * scale) * bw + (card_x + 20) as u32 * scale;
    let page_px = ((card_y + 14) as u32 * scale) * bw + (card_x - 8) as u32 * scale;
    let card_c = u32_to_rgb(buf.pixels()[card_px as usize]);
    let page_c = u32_to_rgb(buf.pixels()[page_px as usize]);
    let delta_y = sankasi_ui::theme::luminance_y(card_c) - sankasi_ui::theme::luminance_y(page_c);
    assert!(
        delta_y >= 0.025,
        "BL4149: ΔY(card − page) must be ≥ 0.025 at 900×508 scale 2, got {:.4} (card={:?}, page={:?})",
        delta_y, card_c, page_c
    );
    // Verify no border: sample just inside the left edge at mid-height, away from the ring/text.
    let inner_px = ((card_y + 100) as u32 * scale) * bw + (card_x + 2) as u32 * scale;
    let inner_c = u32_to_rgb(buf.pixels()[inner_px as usize]);
    let inner_dy = (sankasi_ui::theme::luminance_y(inner_c) - sankasi_ui::theme::luminance_y(card_c)).abs();
    assert!(
        inner_dy < 0.010,
        "BL4149: card interior must be uniform (ΔY inner−center = {:.4}), no border present",
        inner_dy
    );
}
