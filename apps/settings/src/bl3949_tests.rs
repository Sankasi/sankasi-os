//! BL3949 / BL3950 (design a3q2 specs 2 and 3): the Network status card no longer repeats the state word on its right, and Configure is the
//! last row of the wired details, right-aligned inside the card padding, in the action ink.
use super::*;
use crate::panels::{hits::{self, Act}, users_motion};
use std::time::Instant;

/// BL5011 (loop15/settings-network-overlap): diagnostics, airplane mode and wired details
/// are three separate groups — their tops come from one computation, strictly ordered with
/// a real gap between groups, and a render at a narrow width shows the airplane-mode group
/// entirely above the wired header with no shared y (the old layout put the airplane block
/// and the wired header 4 px apart on colliding rows).
#[test]
fn bl5011_network_groups_never_overlap_at_any_width() {
    // the offsets themselves: ordered, each group's slot clears the previous one
    for diag_shown in [false, true] {
        let (diag_top, airplane_top, wired_top) = crate::panels::network_group_offsets(diag_shown);
        let steps = crate::network::diagnostics::Step::ALL.len() as i32 * 28;
        let diag_bottom = diag_top + 40 + steps + 16 + if diag_shown { 22 } else { 0 };
        assert!(airplane_top >= diag_bottom + 12, "airplane mode clears the diagnostic card by at least the 12 px gap (diag_shown={diag_shown})");
        assert!(wired_top >= airplane_top + 48 + 12, "wired details clear the airplane-mode card (diag_shown={diag_shown})");
    }
    // a render at a narrow width: the three groups' labels sit on distinct, descending rows
    let theme = Theme::dark();
    let snap = wired_snapshot();
    users_motion::begin_frame(Instant::now());
    hits::clear();
    crate::panels::reset_content_bottom();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let mut r = Renderer::new_scaled_f(360, 900, 1.0);
    r.clear(theme.bg);
    crate::panels::draw_network_snapshot(&mut r, &theme, &mut FontCache::new(13.), 10, 10, 340, snap);
    let rows: Vec<(String, i32)> = crate::panels::TEXT_LOG.with(|l| {
        l.borrow().iter().filter(|(t, _, _)| ["Diagnostics", "Airplane Mode", "Wired Connection"].contains(&t.as_str())).map(|(t, _, y)| (t.clone(), *y)).collect()
    });
    let net = rows.iter().find(|(t, _)| t == "Diagnostics").expect("diagnostics label").1;
    let plane = rows.iter().find(|(t, _)| t == "Airplane Mode").expect("airplane label").1;
    let wired = rows.iter().find(|(t, _)| t == "Wired Connection").expect("wired header").1;
    assert!(net < plane && plane < wired, "the three groups' labels are strictly descending: {net} {plane} {wired}");
    assert!(plane - net >= 40 && wired - plane >= 40, "no two groups' labels share a band at a narrow width: {net} {plane} {wired}");
    // the airplane toggle's target stays inside its own group, clear of the wired header
    let toggle = hits::all().into_iter().find(|h| h.act == Act::AirplaneToggle).expect("airplane toggle target");
    assert!(toggle.y + toggle.h as i32 <= wired, "the airplane toggle never reaches the wired header row");
}

fn wired_snapshot() -> network::Snapshot {
    network::Snapshot {
        adapter: false,
        available: true,
        status: network::NetworkStatus {
            wired_connected: true,
            wired_interface: Some("enp3s0".into()),
            wired_ip: Some("10.10.0.94".into()),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn paint(theme: &Theme, snapshot: &network::Snapshot) -> Renderer {
    users_motion::begin_frame(Instant::now());
    hits::clear();
    panels::reset_content_bottom();
    panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let mut r = Renderer::new_scaled_f(800, 700, 1.0);
    r.clear(theme.bg);
    panels::draw_network_snapshot(&mut r, theme, &mut FontCache::new(13.), 20, 20, 700, snapshot.clone());
    r
}

#[test]
fn bl3949_the_status_card_does_not_repeat_connected_on_its_right() {
    let theme = Theme::dark();
    let snap = wired_snapshot();
    assert_eq!(network::state_word(&snap), "Connected", "the sidebar row keeps the word");
    paint(&theme, &snap);
    let texts: Vec<String> = panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "Connected by cable"), "the card title says state and medium: {texts:?}");
    assert!(!texts.iter().any(|t| t == "Connected"), "no bare 'Connected' in the card: {texts:?}");
}

/// BL4045 (design, superseding BL3950 and BL4022): Configure is in the status card's own row, 8 px (space.2) after the status text, in the action ink,
/// no fill and no border. Rendered at 900 x 508, scale 2, both looks: the gap between the end of the status headline's ink and the start of Configure's
/// ink is 8 px (within the glyph side bearings), both on the headline's rows inside the card.
#[test]
fn bl4045_configure_is_in_the_status_card_row_8_px_after_the_status_text_at_scale_2() {
    for theme in [Theme::dark(), Theme::light()] {
        let snap = wired_snapshot();
        users_motion::begin_frame(Instant::now());
        hits::clear();
        panels::reset_content_bottom();
        panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        r.clear(theme.bg);
        let (x, y, w) = (20, 20, 700u32);
        panels::draw_network_snapshot(&mut r, &theme, &mut FontCache::new(13.), x, y, w, snap.clone());
        let k = 2usize;
        let (pw, _) = r.size_px();
        let px = r.pixels();
        let card_fill = px[((y + 32) as usize * k) * pw as usize + (x + 300) as usize * k];
        let ink = |cx: usize, cy: usize| px[cy * pw as usize + cx] != card_fill;
        // the headline row of the status card: ink columns from the headline's start (x + 56) to the card's right padding
        let (y0, y1) = ((y + 10) as usize * k, (y + 30) as usize * k);
        let cols: Vec<usize> = ((x + 56) as usize * k..(x + w as i32 - 16) as usize * k).filter(|&cx| (y0..y1).any(|cy| ink(cx, cy))).collect();
        assert!(!cols.is_empty(), "the headline row is painted");
        // clusters of ink columns; the last gap wider than a word space is the one before Configure
        let mut gaps: Vec<(usize, usize)> = vec![];
        for pair in cols.windows(2) {
            if pair[1] - pair[0] > 1 { gaps.push((pair[0], pair[1])); }
        }
        let (end_of_status, start_of_configure) = *gaps.iter().filter(|g| (g.1 - g.0) as f32 / k as f32 >= 6.0).last().expect("a gap before Configure");
        let gap = (start_of_configure - end_of_status - 1) as f32 / k as f32;
        assert!((7.0..=11.0).contains(&gap), "Configure's ink starts {gap} px after the status text's ink (8 px plus side bearings)");
        // it is the action target, in the action ink, in the card (x + 56 .. card end)
        let configure = hits::all().into_iter().find(|h| h.act == Act::WiredConfigure).expect("Configure is a target");
        assert!(configure.y >= y && (configure.y + configure.h as i32) <= y + 64 + 8, "the target is in the status card's row: {configure:?}");
        let rows: Vec<(String, [u8; 3], i32)> = panels::TEXT_LOG.with(|l| l.borrow().clone());
        let cfg = rows.iter().find(|(t, _, _)| t == "Configure").expect("the Configure label");
        // BL4937 (design loop 11) made Configure a real filled button - the label ink
        // is accent_fg on the accent fill now, not the link-like action_ink_on_card.
        assert_eq!(cfg.1, theme.token("accent_fg").unwrap_or([255, 255, 255]), "BL4937: the filled button's label is accent_fg on the accent fill");
        assert!(cfg.2 >= y && cfg.2 < y + 40, "on the headline's row of the card: {}", cfg.2);
    }
}
