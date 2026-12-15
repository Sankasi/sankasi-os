//! BL5609 (tour/network-clarity): the Network summary distinguishes local link from
//! internet availability with explicit labels, and a card crossing the drawable
//! bottom is drawn clipped (not vanished) while the scroll extent keeps the full
//! height so the bottom of the pane is reachable.
use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5609_summary_labels_separate_local_link_from_internet() {
        let (link, inet) = summary_indicator_rows("Connected to Home", "10.10.1.2");
        assert!(link.starts_with("Local link"), "link row labelled: {link}");
        assert!(link.contains("Connected to Home"), "link row keeps the headline: {link}");
        assert!(inet.starts_with("Internet"), "internet row labelled: {inet}");
        let (_, degraded) = summary_indicator_rows("Connected, no internet", "Connected, no internet");
        assert!(degraded.contains("no internet"), "degraded internet row says so: {degraded}");
        assert_ne!(link, inet, "the two indicators are distinct");
    }

    #[test]
    fn bl5609_card_crossing_drawable_bottom_is_clipped_not_vanished() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 300);
        buf.clear(theme.bg);
        // drawable bottom at 200; a card from 180..260 crosses it
        reset_content_bottom();
        set_drawable_bottom(200);
        draw_network_frosted_card(&mut buf, &theme, 10, 180, 380, 80);
        // partial fill present above the boundary, nothing painted below it
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let above = buf.pixels()[(190 * 400 + 100) as usize];
        let below = buf.pixels()[(210 * 400 + 100) as usize];
        assert_ne!(above, bg, "the clipped part of the card must still paint");
        assert_eq!(below, bg, "nothing may paint below the drawable bottom");
        // the scroll extent keeps the FULL card bottom so the end is reachable
        assert!(raw_content_bottom() >= 260, "raw extent keeps full card bottom: {}", raw_content_bottom());
        set_drawable_bottom(300);
    }
}

#[test]
fn bl5296_internet_indicator_never_presents_link_speed_as_status() {
    // BL5296 VERIFY FAIL loop #47: "Internet — 1 Gb/s" presented the wired
    // link speed as internet status. With no diagnostic run yet the row must
    // say "Not checked", never the speed string.
    let (_, inet) = summary_indicator_rows("", "Not checked");
    assert!(inet.starts_with("Internet"), "internet row labelled: {inet}");
    assert!(inet.contains("Not checked"), "unmeasured internet says Not checked: {inet}");
    assert!(!inet.contains("Gb/s") && !inet.contains("Mb/s"), "no link speed in internet row: {inet}");
    for speed in ["1 Gb/s", "1000 Mb/s", "2.5 Gb/s"] {
        assert!(!inet.contains(speed), "speed '{speed}' must not appear in the Internet row: {inet}");
    }
}
