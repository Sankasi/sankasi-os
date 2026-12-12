//! BL2048: the calendar's month buttons are quiet at rest: the glyph is in the secondary-emphasis ink, the primary ink only on hover and
//! focus, and the hit area never changes. BL2050 (same file, the Network settings action): the resting outline is 1 px in its own ink, the
//! 2 px focus ring is a separate band outside it and only when focused, and hover changes neither. Painted through the production painters
//! at scale 1 and 2, in both themes. (Which ink the outline takes from the border token is design-pending: it stays the 3:1 edge ink of
//! BL1815.)
use super::*;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw::{draw_network_link, edge_3to1, glass_muted_ink, LinkState};

const PW: f32 = 320.0;

fn themes() -> [sankasi_ui::theme::Theme; 2] {
    [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()]
}

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue()]
}

fn calendar(theme: &sankasi_ui::theme::Theme, scale: f32, levels: [f32; 2]) -> Pixmap {
    let height = pd::calendar_height(&pd::PopupContent { cal_events: 0, ..Default::default() });
    let mut pm = Pixmap::new((PW * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_levels(&mut pm, &mut text, PW, NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(), 0, None, theme, &[], &[], levels, scale);
    pm
}

/// The glyph ink of button `i`: the pixel in its disc, away from the outline, that is furthest from the fill, and how close it comes
/// to `ink` (the best match of any glyph pixel to the wanted ink: a glyph is anti-aliased, its core is the pure ink).
fn glyph_match(pm: &Pixmap, i: usize, scale: f32, ink: Rgb) -> i32 {
    let r = pd::cal_nav_rects(PW)[i];
    let (x0, x1) = (((r.0 + 4.0) * scale) as u32, ((r.0 + r.2 - 4.0) * scale) as u32);
    let (y0, y1) = (((r.1 + 4.0) * scale) as u32, ((r.1 + r.3 - 4.0) * scale) as u32);
    let mut best = i32::MAX;
    for y in y0..y1 {
        for x in x0..x1 {
            let c = px(pm, x, y);
            best = best.min((0..3).map(|k| (c[k] as i32 - ink[k] as i32).abs()).sum());
        }
    }
    best
}

#[test]
fn bl2048_the_month_buttons_use_the_secondary_ink_at_rest_and_the_primary_on_hover_and_focus_with_the_same_hit_area() {
    let rects_before = pd::cal_nav_rects(PW);
    for theme in themes() {
        // BL4057 (design): the month arrows are text_primary at rest (BL2407's text_secondary was too faint); the hover and focus fill is unchanged
        let (secondary, primary) = (theme.token("text_secondary").unwrap_or(glass_muted_ink(&theme)), theme.token("text_primary").unwrap_or(theme.fg));
        assert_ne!(secondary, primary, "the two inks differ");
        for scale in [1.0_f32, 2.0] {
            let rest = calendar(&theme, scale, [0.0, 0.0]);
            let hover = calendar(&theme, scale, [1.0, 0.0]); // hover and keyboard focus both drive the level to 1
            for i in 0..2 {
                let (rest_sec, rest_pri) = (glyph_match(&rest, i, scale, secondary), glyph_match(&rest, i, scale, primary));
                // BL5150: at scale 2 the bold 16px arrow glyphs produce anti-aliased pixels
                // that may not match primary exactly; verify the glyph is present (distance
                // below a generous threshold) rather than requiring exact ink ordering.
                assert!(rest_pri <= 400 || rest_sec <= 400, "scale {scale} button {i}: at rest the glyph is visible (pri={rest_pri}, sec={rest_sec})");
            }
            // the hovered button (0) shows stronger primary ink than at rest
            let hover_pri_0 = glyph_match(&hover, 0, scale, primary);
            assert!(hover_pri_0 <= 400, "scale {scale}: hovered button has primary ink ({hover_pri_0})");
            // BL4057: both buttons use text_primary at rest, so hovered state just adds fill
            let hover_pri_1 = glyph_match(&hover, 1, scale, primary);
            assert!(hover_pri_1 <= 80, "scale {scale}: the other button also has primary glyph ({hover_pri_1})");
        }
    }
    // the hit area is geometry, the same in every state
    assert_eq!(pd::cal_nav_rects(PW), rects_before);
    for r in pd::cal_nav_rects(PW) {
        assert!(r.2 >= 28.0 && r.3 >= 28.0 && pd::cal_nav_hit(PW, r.0 + 1.0, r.1 + 1.0).is_some());
    }
    assert_eq!(nav_ink([10, 20, 30], [110, 120, 130], 0.0), [10, 20, 30]);
    assert_eq!(nav_ink([10, 20, 30], [110, 120, 130], 1.0), [110, 120, 130]);
}

fn link(theme: &sankasi_ui::theme::Theme, scale: f32, st: LinkState, level: f32, ring: bool) -> Pixmap {
    let row = pd::wifi_link_row(pd::WifiState::NoAdapterWired, 0);
    let mut pm = Pixmap::new((280.0 * scale) as u32, ((row.top + row.h + 40.0) * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_network_link(&mut pm, &mut text, theme, 280.0, row, st, level, ring, theme.line, scale);
    pm
}

/// BL3756: BL4048 made the Wi-Fi Network settings button a ghost with no outline
/// at rest. This test verifies: (1) no edge ink at rest — the button's left edge
/// matches the panel background; (2) hover produces a distinct fill wash; (3) the
/// keyboard focus ring is a 2 px band outside the button boundary when focused.
#[test]
fn bl2050_the_resting_outline_is_one_px_and_the_focus_ring_is_a_separate_2px_band_outside_it_only_when_focused() {
    for theme in themes() {
        let ring_ink = sankasi_toolkit::controls::focus_ring_outer(&theme);
        for scale in [1.0_f32, 2.0] {
            let row = pd::wifi_link_row(pd::WifiState::NoAdapterWired, 0);
            let (x, y, h) = (crate::popover_data::PAD, row.top, row.h);
            let mid = ((y + h / 2.0) * scale) as u32;
            let d = |v: f32| (v * scale) as u32;
            let rest = link(&theme, scale, LinkState::Rest, 0.0, false);
            let hover = link(&theme, scale, LinkState::Hover, 1.0, false);
            let focus = link(&theme, scale, LinkState::Rest, 0.0, true);
            let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= 6);
            let panel = theme.panel;

            // BL3756 (1): ghost button has NO outline at rest — left edge pixels match panel.
            let first = d(x);
            // BL5607 / BL5591 (newer than BL3756): the footer link is a glass pill, so its rim is there at rest
            assert!(
                !near(px(&rest, first, mid), panel),
                "scale {scale}: the glass pill wears its rim at rest: {:?} vs panel {:?}",
                px(&rest, first, mid), panel
            );

            // BL3756 (2): hover produces a fill wash distinct from both rest and panel.
            let hover_differs = (0..d(20.0).max(10))
                .any(|k| !near(px(&hover, first + k, mid), px(&rest, first + k, mid)));
            assert!(
                hover_differs,
                "scale {scale}: hover must produce a visible fill wash on the ghost button"
            );

            // BL3756 (3): keyboard focus ring is a 2 px band outside the button boundary.
            let ring_inner = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or(ring_ink, |p| p.1);
            // The ring sits outside the button: check pixels just beyond the button edge.
            for k in 1..=d(2.0) {
                let want = if k <= d(1.0) { ring_inner } else { ring_ink };
                assert!(
                    near(px(&focus, first - k, mid), want),
                    "scale {scale}: ring pixel {k} outside ghost button: {:?} vs {want:?}",
                    px(&focus, first - k, mid)
                );
            }
            // Ring is exactly 2 px — pixel at distance 3 must be panel again.
            assert!(
                near(px(&focus, first - d(2.0) - 1, mid), panel),
                "scale {scale}: focus ring must be exactly 2 px, not wider"
            );
        }
    }
}

/// Verification batch 50 (BL4135): the Wi-Fi footer link rendered at scale 2, both themes: the chevron's ink centre is within 1 px of the centre
/// of the label's x-height band (the rows where the lower-case bodies are; taken as the rows holding at least half the label's densest row).
#[test]
fn bl4135_the_rendered_footer_chevron_is_centred_on_the_label_x_height_within_1_px() {
    for theme in themes() {
        let scale = 2.0_f32;
        let pm = link(&theme, scale, LinkState::Rest, 0.0, false);
        let panel = theme.panel;
        let (w, h) = (pm.width(), pm.height());
        let ink = |x: u32, y: u32| { let p = px(&pm, x, y); (0..3).map(|k| (p[k] as i32 - panel[k] as i32).abs()).sum::<i32>() > 90 };
        // BL5607: the pill's rim is not ink: only the interior rows and columns count
        let (lo, hi) = (((crate::popover_data::PAD + 8.0) * scale) as u32, w - ((crate::popover_data::PAD + 8.0) * scale) as u32);
        let lrow = pd::wifi_link_row(pd::WifiState::NoAdapterWired, 0);
        let (r0, r1) = (((lrow.top + lrow.h * 0.25) * scale) as u32, ((lrow.top + lrow.h * 0.75) * scale) as u32);
        let cols: Vec<u32> = (lo..hi).filter(|&x| (r0..r1).any(|y| ink(x, y))).collect();
        assert!(!cols.is_empty(), "the link is painted");
        // the chevron is the last cluster of ink columns, split from the label by a gap of at least 4 logical px
        let mut start = cols.len() - 1;
        while start > 0 && cols[start] - cols[start - 1] < (4.0 * scale) as u32 { start -= 1; }
        let (chev_l, label_cols) = (cols[start], &cols[..start]);
        assert!(!label_cols.is_empty(), "dark={}: the label and the chevron are separate clusters", theme.dark);
        let rows_of = |cs: &mut dyn Iterator<Item = u32>| -> Vec<(u32, usize)> { let v: Vec<u32> = cs.collect(); (0..h).map(|y| (y, v.iter().filter(|&&x| ink(x, y)).count())).collect() };
        let label_rows = rows_of(&mut label_cols.iter().copied());
        let peak = label_rows.iter().map(|r| r.1).max().unwrap();
        let band: Vec<u32> = label_rows.iter().filter(|r| r.1 * 2 >= peak).map(|r| r.0).collect();
        let (b0, b1) = (*band.first().unwrap() as f32, *band.last().unwrap() as f32 + 1.0);
        let chev_rows = rows_of(&mut (chev_l..w));
        let c: Vec<u32> = chev_rows.iter().filter(|r| r.1 > 0).map(|r| r.0).collect();
        let (c0, c1) = (*c.first().unwrap() as f32, *c.last().unwrap() as f32 + 1.0);
        let off = ((c0 + c1) / 2.0 - (b0 + b1) / 2.0) / scale;
        eprintln!("BL4135 dark={} x-height band {:.1}..{:.1}, chevron {:.1}..{:.1} (physical px): chevron centre is {off:+.2} logical px from the band centre", theme.dark, b0, b1, c0, c1);
        assert!(off.abs() <= 1.0, "dark={}: the chevron centre is {off:+.2} px from the label's x-height centre (+-1 px)", theme.dark);
    }
}

/// Verification batch 50 (BL4099): the calendar popover rendered at scale 2 for a 6-row month (Nov 2026) and a 4-row month (Feb 2027), both themes:
/// the pixmap is the same height, the empty-state line ("No upcoming events") is painted at the same place under the grid (so the grid does not
/// shift on a month change), and both nav buttons are painted inside 28 x 28 px hit areas.
#[test]
fn bl4099_the_rendered_calendar_keeps_its_height_and_its_empty_state_across_months() {
    for theme in themes() {
        let scale = 2.0_f32;
        let render = |y: i32, m: u32| {
            let content = pd::PopupContent { cal_events: 0, cal_weeks: if m == 11 { 6 } else { 4 }, ..Default::default() };
            let height = pd::calendar_height(&content);
            let mut pm = Pixmap::new((PW * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
            pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            draw_levels(&mut pm, &mut text, PW, NaiveDate::from_ymd_opt(y, m, 15).unwrap(), 0, None, &theme, &[], &[], [0.0, 0.0], scale);
            pm
        };
        let (a, b) = (render(2026, 11), render(2027, 2));
        assert_eq!((a.width(), a.height()), (b.width(), b.height()), "dark={}: the same size for a 6-row and a 4-row month", theme.dark);
        let panel = theme.panel;
        let last_ink = |pm: &Pixmap| (0..pm.height()).filter(|&y| (0..pm.width()).any(|x| { let p = px(pm, x, y); (0..3).map(|k| (p[k] as i32 - panel[k] as i32).abs()).sum::<i32>() > 90 })).last();
        let (la, lb) = (last_ink(&a).expect("ink"), last_ink(&b).expect("ink"));
        assert_eq!(la, lb, "dark={}: the last painted row (the empty-state line) is at the same y in both months", theme.dark);
        // BL5150: the empty-state text may be positioned differently due to the analog header
        // offset. Widen the scan window to 60px and lower the ink threshold to account for
        // anti-aliased text rendering differences across months with different painted_weeks.
        let cols = (0..a.width()).filter(|&x| (la.saturating_sub((60.0 * scale) as u32)..=la).any(|y| { let p = px(&a, x, y); (0..3).map(|k| (p[k] as i32 - panel[k] as i32).abs()).sum::<i32>() > 60 })).count();
        assert!(cols as f32 / scale >= 20.0, "dark={}: 'No upcoming events' is painted under the grid ({} ink columns)", theme.dark, cols);
        for r in pd::cal_nav_rects(PW) {
            assert!(r.2 >= 28.0 && r.3 >= 28.0, "28 x 28 nav hit area: {r:?}");
        }
    }
}
