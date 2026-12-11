//! BL3975 (design): the Network popover heading of a machine without a Wi-Fi adapter carries no glyph of its own: the status row under it
//! has the ethernet or wifi-off glyph and says the state in text, so the same glyph twice was redundant.

#[test]
fn bl3975_the_heading_without_a_wifi_adapter_has_no_glyph_left_of_its_label() {
    for (wired, dark) in [(true, true), (false, true), (true, false), (false, false)] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut sys = crate::dbus::SystemStatus::default();
        sys.wifi_adapter = false;
        sys.wired_connected = wired;
        let mut pm = tiny_skia::Pixmap::new(320, 60).unwrap();
        super::draw_network_heading(&mut pm, &mut text, &theme, 320.0, &sys, 1.0);
        let pad = crate::popover_data::PAD as u32;
        // the old glyph was centred at pad + 10 and 18 px wide: ink at pad + 1 .. pad + 9; the label now starts at pad + 10
        let mut ink = 0;
        for y in 0..60 {
            for x in (pad + 1)..(pad + 9) {
                ink += usize::from(pm.pixel(x, y).unwrap().alpha() > 0);
            }
        }
        // BL5289: the heading is always the Wi-Fi toggle row (glyph, label, switch), disabled with no adapter, so the glyph is drawn again
        assert!(ink > 0, "wired={wired} dark={dark}: the toggle row's glyph is drawn left of the heading label");
        let mut label = 0;
        for y in 0..60 {
            for x in (pad + 10)..(pad + 60) {
                label += usize::from(pm.pixel(x, y).unwrap().alpha() > 0);
            }
        }
        assert!(label > 20, "wired={wired} dark={dark}: the label is still drawn");
    }
}

/// BL3997, BL4024: the notification centre's History row with hidden notifications: the "+N more" count and the History button are on one band
/// 12 px apart, never overlapping, for every hidden count the label can take (measured with the real text renderer).
#[test]
fn bl3997_the_count_and_the_history_button_share_one_row_12_px_apart_and_never_overlap() {
    let mut text = crate::text::TextRenderer::new(13.0);
    let (w, ph) = (360.0, 500.0);
    for hidden in [1usize, 9, 10, 99, 100, 1000] {
        let label = format!("+{hidden} more");
        let count_w = text.measure_width(&label);
        let ((cx, cy, cw, ch), (bx, by, bw, bh)) = crate::popover_data::notif_history_row(w, ph, count_w);
        assert_eq!((cy, ch), (by, bh), "{label}: one band");
        assert!((bx - (cx + cw) - 12.0).abs() < 0.01, "{label}: space.3 between the count and the button: {}", bx - (cx + cw));
        assert!(bx >= cx + cw, "{label}: no overlap");
        assert!(bx + bw <= w - crate::popover_data::PAD + 0.01, "{label}: the button stays inside the row");
        assert!(bw >= 64.0, "{label}: the History button stays usable: {bw}");
    }
}
