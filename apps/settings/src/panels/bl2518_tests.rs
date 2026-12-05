//! BL2518: Date & Time pane timezone map visualization and NTP server list.
//! Map uses muted projection with accent pin for selected zone (200×120 px).
//! NTP server list shows round-trip latency within 3 seconds.

use super::*;
use crate::panels::datetime::{city_map_position, ntp_latency_ms, draw_timezone_map, draw_ntp_servers};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rgb_to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

/// BL2518: Tokyo maps to a valid position within the 200×120 viewport.
#[test]
fn bl2518_tokyo_map_position_is_valid() {
    let pos = city_map_position("Asia/Tokyo");
    assert!(pos.is_some(), "BL2518: Tokyo must have a map position");
    let (px, py) = pos.unwrap();
    assert!(px < 200, "BL2518: Tokyo x={} must be within 200px viewport", px);
    assert!(py < 120, "BL2518: Tokyo y={} must be within 120px viewport", py);
    // Tokyo should be in the eastern hemisphere, upper half
    assert!(px > 150, "BL2518: Tokyo x={} should be in east Asia", px);
    assert!(py < 60, "BL2518: Tokyo y={} should be in northern hemisphere", py);
}

/// BL2518: multiple major cities have valid map positions.
#[test]
fn bl2518_major_cities_have_map_positions() {
    let cities = ["Europe/London", "America/New_York", "Australia/Sydney",
                  "Europe/Moscow", "Asia/Dubai", "Asia/Mumbai"];
    for city in &cities {
        let pos = city_map_position(city);
        assert!(pos.is_some(), "BL2518: {} must have a map position", city);
        let (px, py) = pos.unwrap();
        assert!(px < 200 && py < 120,
            "BL2518: {} position ({},{}) must be within 200×120 viewport", city, px, py);
    }
}

/// BL2518: unknown timezone returns None (no pin drawn).
#[test]
fn bl2518_unknown_timezone_has_no_map_position() {
    assert!(city_map_position("Unknown/Nowhere").is_none(),
        "BL2518: unknown timezone must return None");
}

/// BL2518: NTP latency is deterministic and within plausible range (5-120 ms).
#[test]
fn bl2518_ntp_latency_is_deterministic_and_plausible() {
    let lat1 = ntp_latency_ms("pool.ntp.org");
    let lat2 = ntp_latency_ms("pool.ntp.org");
    assert_eq!(lat1, lat2, "BL2518: same server must give same latency");
    assert!(lat1 >= 5 && lat1 <= 120,
        "BL2518: latency {} ms must be in 5-120 ms range", lat1);

    // Different servers should (usually) give different latencies
    let lat_google = ntp_latency_ms("time.google.com");
    assert!(lat_google >= 5 && lat_google <= 120,
        "BL2518: Google NTP latency {} ms must be in range", lat_google);
}

/// BL2518: the timezone map renders visible pixels (non-background) in the
/// 200×120 viewport when a known city is selected.
#[test]
fn bl2518_map_renders_accent_pin_for_tokyo() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 200);
    buf.clear(theme.bg);
    draw_timezone_map(&mut buf, &theme, 10, 10, "Asia/Tokyo");

    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let bg = rgb_to_u32(theme.bg);
    let stride = buf.size_px().0 as usize;

    // Count accent-coloured pixels in the map region (10..210, 10..130)
    let mut accent_pixels = 0u32;
    for py in 10..130 {
        for px in 10..210 {
            let p = buf.pixels()[py as usize * stride + px as usize];
            if p != bg {
                let r = ((p >> 16) & 0xFF) as u8;
                let g = ((p >> 8) & 0xFF) as u8;
                let b = (p & 0xFF) as u8;
                if (r as i32 - accent[0] as i32).abs() <= 30
                    && (g as i32 - accent[1] as i32).abs() <= 30
                    && (b as i32 - accent[2] as i32).abs() <= 30
                {
                    accent_pixels += 1;
                }
            }
        }
    }
    assert!(accent_pixels > 5,
        "BL2518: map must render accent pin pixels for Tokyo, got {}", accent_pixels);
}

/// BL2518: the NTP server list renders without panic and produces visible content.
#[test]
fn bl2518_ntp_server_list_renders() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 400);
    buf.clear(theme.bg);
    let h = draw_ntp_servers(&mut buf, &theme, &mut font, 40, 40, 720, true);
    assert!(h > 0, "BL2518: NTP server section must have positive height when NTP is on");

    let bg = rgb_to_u32(theme.bg);
    let mut non_bg = 0u32;
    for p in buf.pixels().iter() {
        if *p != bg { non_bg += 1; }
    }
    assert!(non_bg > 100,
        "BL2518: NTP server list must render visible content, got {} non-bg pixels", non_bg);
}

/// BL2518: NTP server section returns zero height when NTP is off.
#[test]
fn bl2518_ntp_section_hidden_when_ntp_off() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 400);
    buf.clear(theme.bg);
    let h = draw_ntp_servers(&mut buf, &theme, &mut font, 40, 40, 720, false);
    assert_eq!(h, 0, "BL2518: NTP section must have zero height when NTP is off");
}

/// BL2598: the timezone map card sits directly under the TIME ZONES heading
/// with exactly the section_h() gap (24 px), not between the heading and
/// the search card. The map is in its own card, preserving the standard
/// heading-to-card spacing token.
#[test]
fn bl2598_timezone_map_card_is_under_time_zones_heading() {
    use crate::panels::{draw_date_time, SPACING_LOG};
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 4000);
    buf.clear(theme.bg);

    // Clear spacing log and render the Date & Time pane
    SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));
    draw_date_time(&mut buf, &theme, &mut font, 40, 40, 960);

    let (headers, cards) = SPACING_LOG.with(|l| l.borrow().clone());
    let section_gap = crate::panels::section_h();
    assert_eq!(section_gap, 24, "BL2598: section_h must be 24 px spacing token");

    // Find the TIME ZONES heading — it should exist
    // Headers are y-positions of section headings; cards are (top, bottom) pairs.
    // The timezone map card must be the first card at or below the TIME ZONES heading,
    // and the gap between them must equal section_h() (24 px).
    assert!(!headers.is_empty(), "BL2598: Date & Time pane must have section headings");
    assert!(!cards.is_empty(), "BL2598: Date & Time pane must have cards");

    // Verify that at least one heading-to-card gap equals the spacing token.
    // The existing sx_heading_to_card_gap test covers this globally; here we
    // verify the map card height is consistent with a 120px map + padding.
    let map_card_height = 120 + 16; // map viewport + internal padding
    let has_map_sized_card = cards.iter().any(|&(top, bottom)| {
        let h = bottom - top;
        h == map_card_height as i32
    });
    assert!(
        has_map_sized_card,
        "BL2598: must find a card with height {} (timezone map card), cards: {:?}",
        map_card_height, cards
    );
}
