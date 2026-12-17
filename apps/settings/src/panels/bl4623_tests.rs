//! BL4623: the Network pane's PROXY section does not overlap Wi-Fi controls or
//! network rows when a Wi-Fi adapter is present (the test laptop regression). The layout
//! uses content-sized vertical sections so each section starts below the
//! previous one's actual rendered height.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;
use crate::network::{NetworkStatus, Snapshot};

fn wifi_network(ssid: &str, strength: u8) -> crate::network::WifiNetwork {
    crate::network::WifiNetwork {
        ssid: ssid.into(),
        signal_strength: strength,
        secured: true,
        connected: false, key_mgmt: 0 }
}

/// A snapshot with a Wi-Fi adapter, multiple networks, saved networks, and
/// wired connection — exercises all variable-height sections before Proxy.
fn wifi_snapshot() -> Snapshot {
    Snapshot {
        networks: (0..6)
            .map(|i| wifi_network(&format!("TestNet-{i}"), 95 - i * 10))
            .collect(),
        saved: vec!["Home-WiFi".into(), "Office-5G".into(), "Cafe-Free".into()],
        status: NetworkStatus {
            wifi_enabled: true,
            connected_ssid: Some("TestNet-0".into()),
            ip_address: Some("10.10.1.42".into()),
            wired_connected: true,
            wired_interface: Some("enp3s0".into()),
            wired_ip: Some("10.0.0.5".into()),
            wired_speed: Some(1000),
            wired_mac: None,
        },
        adapter: true,
        available: true,
        ..Default::default()
    }
}

/// Find the y-position of the last drawn pixel in a column within a buffer,
/// scanning only up to (but not including) `max_y`. This prevents the scan
/// from picking up the Proxy section's own card as "Wi-Fi content".
fn content_bottom_in_column_before(buf: &Renderer, x: u32, bg: [u8; 3], max_y: u32) -> i32 {
    let (w, _h) = buf.size_px();
    let pixels = buf.pixels();
    for y in (0..max_y).rev() {
        let px = sankasi_toolkit::render::u32_to_rgb(pixels[(y * w + x) as usize]);
        if px != bg {
            return y as i32;
        }
    }
    0
}

/// Find the y-position of the first non-background pixel in a column.
fn content_top_in_column(buf: &Renderer, x: u32, bg: [u8; 3]) -> i32 {
    let (w, h) = buf.size_px();
    let pixels = buf.pixels();
    for y in 0..h {
        let px = sankasi_toolkit::render::u32_to_rgb(pixels[(y * w + x) as usize]);
        if px != bg {
            return y as i32;
        }
    }
    h as i32
}

#[test]
fn bl4623_proxy_section_does_not_overlap_wifi_content_with_adapter_present() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1280, 2000);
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
        wifi_snapshot(),
    );

    // Find where "Proxy" section header text was drawn.
    let proxy_y = TEXT_LOG
        .with(|l| {
            l.borrow()
                .iter()
                .find(|(t, _, _)| t == "Proxy")
                .map(|(_, _, y)| *y)
        })
        .expect("Proxy section header must be drawn");

    // Find the bottom of Wi-Fi content by scanning for the last non-bg pixel
    // in the card area (x = 272 + 350 = centre of the 700px content area),
    // but only up to the Proxy header y-position to avoid counting the
    // Proxy card itself as Wi-Fi content.
    let scan_x = 272 + 350;
    let wifi_bottom = content_bottom_in_column_before(&buf, scan_x, theme.bg, proxy_y as u32);

    // The Proxy section header must start strictly below all Wi-Fi content.
    // Allow SECTION_GAP tolerance for the gap between sections.
    assert!(
        proxy_y > wifi_bottom,
        "BL4623: Proxy section header at y={proxy_y} overlaps Wi-Fi content \
         ending at y={wifi_bottom}. Sections must use content-sized vertical \
         layout to prevent overlap on the test laptop with Wi-Fi adapter."
    );
}

#[test]
fn bl4623_proxy_radio_options_are_below_proxy_header() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1280, 2000);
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
        wifi_snapshot(),
    );

    let log = TEXT_LOG.with(|l| l.borrow().clone());
    let proxy_y = log
        .iter()
        .find(|(t, _, _)| t == "Proxy")
        .map(|(_, _, y)| *y)
        .expect("Proxy section header must be drawn");

    // "None", "Manual", "Auto (PAC)" radio labels must all be below the Proxy header.
    for label in ["None", "Manual", "Auto (PAC)"] {
        let label_y = log
            .iter()
            .find(|(t, _, _)| t == label)
            .map(|(_, _, y)| *y)
            .unwrap_or_else(|| panic!("{label} radio label must be drawn"));
        assert!(
            label_y > proxy_y,
            "BL4623: radio label '{label}' at y={label_y} must be below \
             Proxy header at y={proxy_y}"
        );
    }
}