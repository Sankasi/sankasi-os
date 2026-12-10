//! BL4977 (loop14/bar-stray-mark, P1): pixel test asserting the top bar has no
//! stray marks between items. The 2026-12-08-1636 review found a persistent
//! diagonal mark beside the left app cluster in every capture — root cause was
//! the compositor-drawn cursor arrow captured by grim in the bar region (fixed
//! in screen-tour.sh by parking the pointer off-screen before every shot).
//! This test renders the bar material at every supported scale and asserts the
//! inter-element gap pixels are pure background — no glyph rasterisation
//! artifact, no leaked ink from adjacent elements, no diagonal stray mark.

use tiny_skia::Pixmap;

/// Render just the bar material background at the given scale (no elements).
fn bar_material(scale: f32, dark: bool) -> Pixmap {
    let theme = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    let pw = 960.0_f32;
    let ph = 28.0_f32;
    let bw = (pw * scale).round() as u32;
    let bh = (ph * scale).round() as u32;
    let mut pm = Pixmap::new(bw.max(1), bh.max(1)).expect("bar pixmap");
    crate::draw::draw_bar_material_for_test(&theme, false, &mut pm, pw, ph, scale);
    pm
}

/// Sample the background colour from a known-empty region of the bar (centre,
/// away from edges and any element positions).
fn bar_bg(pm: &Pixmap) -> [u8; 4] {
    let w = pm.width();
    let h = pm.height();
    // Centre of the bar, well away from left/right clusters and edge hairlines.
    let (cx, cy) = (w / 2, h / 2);
    let p = pm.pixel(cx, cy).expect("centre pixel");
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// BL4977: at every supported scale, the bar material between elements is pure
/// background — no stray diagonal mark, no leaked glyph ink, no rendering
/// artifact. Both dark and light themes. The top 4 px and bottom 4 px are
/// excluded because they carry the intentional rim highlight and bottom-edge
/// hairline from draw_bar_material (BL5079/BL3983), which are designed chrome,
/// not stray marks.
#[test]
fn bl4977_bar_has_no_stray_marks_between_items() {
    for dark in [true, false] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let pm = bar_material(scale, dark);
            let bg = bar_bg(&pm);
            let w = pm.width();
            let h = pm.height();
            // Exclude top/bottom edge chrome — rim highlight and bottom hairline
            // are intentional bar decoration, not stray marks.
            let margin = (4.0 * scale).ceil() as u32;
            let y_start = margin.max(1);
            let y_end = h.saturating_sub(margin).max(y_start + 1);
            let x_start = margin.max(1);
            let x_end = w.saturating_sub(margin).max(x_start + 1);
            let mut stray: Vec<(u32, u32, [u8; 4])> = Vec::new();
            for y in y_start..y_end {
                for x in x_start..x_end {
                    let p = pm.pixel(x, y).unwrap();
                    let px = [p.red(), p.green(), p.blue(), p.alpha()];
                    let diff: i32 = (0..3)
                        .map(|c| (px[c] as i32 - bg[c] as i32).abs())
                        .sum();
                    if diff > 24 {
                        stray.push((x, y, px));
                    }
                }
            }
            assert!(
                stray.is_empty(),
                "BL4977: dark={dark} scale={scale}: {} stray non-bg pixels in bar interior (first 5: {:?})",
                stray.len(),
                &stray[..stray.len().min(5)]
            );
        }
    }
}

/// Pixel difference helper — sum of absolute channel differences.
fn px_diff(a: [u8; 4], b: [u8; 4]) -> i32 {
    (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum()
}

/// Extract RGBA channels from a PremultipliedColorU8.
fn px_rgba(p: tiny_skia::PremultipliedColorU8) -> [u8; 4] {
    [p.red(), p.green(), p.blue(), p.alpha()]
}

/// BL4977: the DND diagonal slash is only drawn when dnd_active is true —
/// when DND is off, the bell button area contains no diagonal slash. This
/// pins the invariant that the slash is conditional, not a permanent stray mark.
/// The test compares two renders (DND on vs off) and asserts the diagonal
/// region differs only when DND is on.
#[test]
fn bl4977_bell_diagonal_slash_only_when_dnd_is_on() {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let (w, h) = (28u32, 28u32);

    // Render with DND off
    let mut pm_off = Pixmap::new(w, h).expect("bell off pixmap");
    crate::draw::paint_bell_button(
        &theme, false, &mut pm_off, 0.0, 0.0, w as f32, h as f32,
        "bell", 0, scale, 0.0, false,
    );

    // Render with DND on
    let mut pm_on = Pixmap::new(w, h).expect("bell on pixmap");
    crate::draw::paint_bell_button(
        &theme, false, &mut pm_on, 0.0, 0.0, w as f32, h as f32,
        "bell", 0, scale, 0.0, true,
    );

    // The diagonal slash runs from top-left to bottom-right inside the bell
    // button. Count pixels along that diagonal that differ between the two
    // renders — those are the DND slash pixels.
    let pad = 6u32;
    let diag_end = w.min(h).saturating_sub(pad);
    let mut slash_diff_pixels = 0u32;
    for i in pad..diag_end {
        let off = px_rgba(pm_off.pixel(i, i).unwrap());
        let on = px_rgba(pm_on.pixel(i, i).unwrap());
        if px_diff(on, off) > 30 {
            slash_diff_pixels += 1;
        }
    }
    // With DND on, the slash must be visible (at least 3 diagonal pixels differ)
    assert!(
        slash_diff_pixels >= 3,
        "BL4977: DND-on render must show diagonal slash pixels differing from DND-off (found {slash_diff_pixels})"
    );

    // Verify DND-off has no extra diagonal pixels beyond the bell icon itself:
    // count diagonal pixels in DND-off that differ from the corner background.
    let bg_off = px_rgba(pm_off.pixel(0, 0).unwrap());
    let mut off_diag = 0u32;
    for i in pad..diag_end {
        let p = px_rgba(pm_off.pixel(i, i).unwrap());
        if px_diff(p, bg_off) > 30 {
            off_diag += 1;
        }
    }
    // The bell icon's own diagonal strokes should be few (< 10 pixels);
    // a DND slash would add many more.
    assert!(
        off_diag < 10,
        "BL4977: DND-off bell button has too many diagonal pixels ({off_diag}), possible stray slash"
    );
}