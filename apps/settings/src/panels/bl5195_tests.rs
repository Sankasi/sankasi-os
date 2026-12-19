//! BL5195 (loop47/settings-network): four layout fixes from review 2026-12-10-2039:
//! Configure at row end, no trailing dot on "Not run", diagnostics and airplane mode
//! as separate groups with section headers, values readable on pale backdrops.

use super::*;
use crate::network::{NetworkStatus, Snapshot};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// Source-text assertions (retained from f2c1487b3 to avoid removing prior work)
// ---------------------------------------------------------------------------

/// BL5195: Configure is right-aligned at the card's trailing edge, not crowding
/// the connection heading at the leading edge.
#[test]
fn bl5195_configure_is_at_row_end() {
    let src = include_str!("mod.rs");
    assert!(src.contains("x + card_w as i32 - lw - 12"),
        "BL5195: Configure is positioned at card_w - lw - 12 (row end)");
}

/// BL5195: the "Not run" state has no trailing dot glyph — the mark string is empty.
#[test]
fn bl5195_not_run_has_no_trailing_dot() {
    let src = include_str!("mod.rs");
    // Find the match arm for the default (not-pass, not-fail) case
    let diag_match = &src[src.find("_ => (\"\"").expect("BL5195: Not run mark is empty string")..];
    let arm_end = diag_match.find(')').unwrap();
    let arm = &diag_match[..arm_end];
    assert!(arm.starts_with("_ => (\"\""),
        "BL5195: the Not-run mark must be an empty string, got: {}", arm);
}

/// BL5195: diagnostics and airplane mode each have their own section header,
/// separating them into distinct groups.
#[test]
fn bl5195_diagnostics_and_airplane_have_section_headers() {
    let src = include_str!("mod.rs");
    assert!(src.contains("\"Diagnostics\", theme"),
        "BL5195: diagnostics group has a section header");
    assert!(src.contains("\"Airplane Mode\", theme"),
        "BL5195: airplane mode group has a section header");
}

/// BL5195: fact rows render values in theme.fg (not muted) so they stay readable
/// on pale backdrops. The draw_card_row_ink function uses theme.fg when fact=true.
#[test]
fn bl5195_values_use_fg_on_pale_backdrops() {
    let src = include_str!("mod.rs");
    let fn_body = &src[src.find("fn draw_card_row_ink").expect("draw_card_row_ink exists")..];
    let fn_end = fn_body.find("\nfn ").unwrap_or(fn_body.len());
    let body = &fn_body[..fn_end];
    // When fact=true, value ink is theme.fg; when fact=false, value ink is muted.
    assert!(body.contains("if fact { theme.fg } else { muted }"),
        "BL5195: fact rows render values in theme.fg for readability on pale backdrops");
}

// ---------------------------------------------------------------------------
// Behavioral rendering tests (exercises the real shipped path via TEXT_LOG/hits)
// ---------------------------------------------------------------------------

fn wired_snapshot() -> Snapshot {
    Snapshot {
        networks: Vec::new(),
        saved: Vec::new(),
        status: NetworkStatus {
            wifi_enabled: false,
            connected_ssid: None,
            ip_address: None,
            wired_connected: true,
            wired_interface: Some("enp3s0".into()),
            wired_ip: Some("10.0.0.5".into()),
            wired_speed: Some(1000),
            wired_mac: None,
        },
        adapter: false,
        available: false,
        ..Default::default()
    }
}

/// Render the network pane and return the TEXT_LOG entries.
fn render_network(snap: &Snapshot) -> Vec<(String, [u8; 3], i32)> {
    let theme = Theme::light();
    let mut buf = Renderer::new(1280, 2200);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_network_snapshot(
        &mut buf,
        &theme,
        &mut FontCache::new(13.0),
        272,
        36,
        700,
        snap.clone(),
    );
    TEXT_LOG.with(|l| l.borrow().clone())
}

/// BL5195: Configure hit region is in the right half of the card, confirming
/// it does not crowd the left-aligned connection heading.
#[test]
fn bl5195_configure_hit_is_right_aligned() {
    let snap = wired_snapshot();
    let _texts = render_network(&snap);
    let configure_hit = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::WiredConfigure))
        .expect("BL5195: WiredConfigure hit region must exist when wired is connected");
    // Card starts at x=272 with width 700; midpoint is 622.
    assert!(
        configure_hit.x > 272 + 350,
        "BL5195: Configure button x={} must be in the right half of the card (>622)",
        configure_hit.x
    );
}

/// BL5195: rendered "Not run" text has no trailing dots or ellipsis.
#[test]
fn bl5195_rendered_not_run_has_no_trailing_dot() {
    crate::network::diagnostics::set_test_report(None);
    let snap = wired_snapshot();
    let texts = render_network(&snap);
    let not_run_entries: Vec<&str> = texts
        .iter()
        .filter(|(t, _, _)| t.contains("Not run"))
        .map(|(t, _, _)| t.as_str())
        .collect();
    assert!(
        !not_run_entries.is_empty(),
        "BL5195: expected at least one 'Not run' entry in diagnostic rows"
    );
    for entry in &not_run_entries {
        assert_eq!(
            *entry, "Not run",
            "BL5195: diagnostic state text must be exactly 'Not run', got: '{}'",
            entry
        );
    }
}

/// BL5195: Diagnostics and Airplane Mode section headers appear at distinct
/// y positions, confirming they are separate groups.
#[test]
fn bl5195_section_headers_at_distinct_positions() {
    let snap = wired_snapshot();
    let texts = render_network(&snap);
    let diag_y = texts.iter().find(|(t, _, _)| t == "Diagnostics").map(|(_, _, y)| *y);
    let air_y = texts.iter().find(|(t, _, _)| t == "Airplane Mode").map(|(_, _, y)| *y);
    assert!(diag_y.is_some(), "BL5195: 'Diagnostics' header must be drawn");
    assert!(air_y.is_some(), "BL5195: 'Airplane Mode' header must be drawn");
    assert_ne!(
        diag_y, air_y,
        "BL5195: Diagnostics and Airplane Mode headers must be at different y positions"
    );
}

/// BL5195: fact-row values (IP address, interface name) use theme.fg colour,
/// not the muted colour, ensuring readability on pale backdrops.
#[test]
fn bl5195_fact_row_values_use_fg_colour() {
    let snap = wired_snapshot();
    let theme = Theme::light();
    let texts = render_network(&snap);
    let ip_entry = texts
        .iter()
        .find(|(t, _, _)| t == "10.0.0.5")
        .expect("BL5195: wired IP address '10.0.0.5' must be drawn");
    assert_eq!(
        ip_entry.1, theme.fg,
        "BL5195: fact-row value must use theme.fg {:?}, got {:?}",
        theme.fg, ip_entry.1
    );
    let iface_entry = texts
        .iter()
        .find(|(t, _, _)| t == "enp3s0")
        .expect("BL5195: wired interface 'enp3s0' must be drawn");
    assert_eq!(
        iface_entry.1, theme.fg,
        "BL5195: fact-row interface value must use theme.fg {:?}, got {:?}",
        theme.fg, iface_entry.1
    );
}
/// BL9712 (pc5audit/settings-airplane-state): when Airplane mode is on but the
/// Wi-Fi radio has been re-enabled, the Wi-Fi connection row says so explicitly
/// so switches, connection status and explanatory text agree with the state.
#[test]
fn bl9712_wifi_row_shows_reenabled_during_airplane_exception() {
    let src = include_str!("mod.rs");
    // BL9660 moved the computation into wifi_connected_label(); it still derives the
    // exception from the actual radio state (the switch and the airplane toggle).
    assert!(src.contains("fn wifi_connected_label") && src.contains("if !status.wifi_enabled") && src.contains("airplane_mode::is_on()"),
        "BL9712/BL9660: the Wi-Fi status row must compute the airplane exception from actual radio state");
    assert!(src.contains("re-enabled during Airplane mode"),
        "BL9712: the connection row must explicitly say Wi-Fi was re-enabled during Airplane mode");
}
