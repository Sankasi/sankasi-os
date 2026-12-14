//! BL1708: the power menu keeps hover, keyboard selection and the current profile apart. The checked profile
//! has its check mark and no fill; the hovered row has the hover wash only; clicking applies the profile and
//! the row is pending and the check moves only once the service confirms (BL1881). Painted through the production row painters at scale 1 and 2.
use super::*;
use crate::power_feedback::{Feedback, Operation, RowFrame, PROFILES};
use sankasi_toolkit::controls_skia::draw_hover_row_with_radius;
use std::sync::mpsc;
use std::time::Instant;

pub(crate) const PW: f32 = 280.0;
pub(crate) const PAD: f32 = 8.0;

pub(crate) fn panel(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((PW * scale) as u32, (340.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    pm
}

fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

/// Paint the profile rows exactly as `draw_popup` does.
fn render(theme: &sankasi_ui::theme::Theme, scale: f32, checks: [f32; 3], pointer: Option<(f32, f32)>, selected: i32, kbd: bool) -> (Pixmap, crate::popover_data::PowerLayout) {
    let lay = crate::popover_data::power_layout(true, false);
    let mut pm = panel(theme, scale);
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_power_profiles(&mut pm, &mut text, theme, &lay, PAD, PW, checks, pointer, selected, kbd, &|_| RowFrame::default(), None, scale, None, None);
    (pm, lay)
}

/// The clusters of ink columns of a profile row (start, end in px): the icon, the label, and the check mark when there is one; columns closer than
/// 2 logical px belong together.
pub(crate) fn ink_clusters(pm: &Pixmap, lay: &crate::popover_data::PowerLayout, row: usize, scale: f32, bg: [u8; 3]) -> Vec<(u32, u32)> {
    let r = &lay.profiles[row];
    let (y0, y1) = ((r.top * scale) as u32 + 2, ((r.top + r.h) * scale) as u32 - 2);
    let ink_col = |x: u32| (y0..y1).any(|y| {
        let p = pm.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue()].iter().zip(bg.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>() > 90
    });
    let mut clusters: Vec<(u32, u32)> = Vec::new();
    let gap_px = (2.0 * scale) as u32;
    for x in ((PAD + 4.0) * scale) as u32..((PW - PAD) * scale) as u32 {
        if ink_col(x) {
            match clusters.last_mut() {
                Some(c) if x - c.1 <= gap_px => c.1 = x,
                _ => clusters.push((x, x)),
            }
        }
    }
    clusters
}

/// Does the row hold the check mark? BL5125 replaced the check glyph with a radio button: an outer ring
/// (accent when checked, muted when not) with an inner accent dot. Compared with the same row painted
/// with no check, the pixels that differ are the radio's accent ring and inner dot.
pub(crate) fn check_ink(theme: &sankasi_ui::theme::Theme, pm: &Pixmap, row: usize, scale: f32) -> Option<(u32, u32)> {
    let lay = crate::popover_data::power_layout(true, false);
    let (blank, _) = render(theme, scale, [0.0, 0.0, 0.0], None, 0, false);
    let r = &lay.profiles[row];
    let (y0, y1) = ((r.top * scale) as u32, ((r.top + r.h) * scale) as u32);
    // BL5125: look only in the trailing 40 px where the radio button sits; the label/icon area
    // is identical between checked and unchecked rows.
    // BL5122: Row no longer carries `left`; the radio button sits in the trailing 40 px of the popover width.
    let from = ((PW - 2.0 * PAD - 40.0) * scale) as u32;
    let to = ((PW - 2.0 * PAD) * scale) as u32;
    let mut cols: Vec<u32> = Vec::new();
    for x in from..to.min(pm.width()) {
        if (y0..y1).any(|y| {
            let (a, b) = (pm.pixel(x, y).unwrap(), blank.pixel(x, y).unwrap());
            (a.red() as i32 - b.red() as i32).abs() + (a.green() as i32 - b.green() as i32).abs() + (a.blue() as i32 - b.blue() as i32).abs() > 30
        }) {
            cols.push(x);
        }
    }
    (!cols.is_empty()).then(|| (*cols.first().unwrap(), *cols.last().unwrap()))
}

pub(crate) fn has_check(pm: &Pixmap, lay: &crate::popover_data::PowerLayout, row: usize, scale: f32, bg: [u8; 3]) -> bool {
    // BL5125: the radio button sits in the trailing 40 px of the row. A checked row has an accent
    // inner dot (radius 4); an unchecked row has only the muted ring. Detect the accent dot by
    // finding pixels close to the theme's accent color in the radio's center region.
    let theme = if bg == sankasi_ui::theme::Theme::dark().panel { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    let r = &lay.profiles[row];
    let (y0, y1) = ((r.top * scale) as u32 + 2, ((r.top + r.h) * scale) as u32 - 2);
    // The radio center is at pad + (PW - 2*pad) - 16 - 10 = PW - pad - 26. Inner dot radius is 4.
    let radio_cx = (PW - PAD - 26.0) * scale;
    let dot_r = 4.0 * scale;
    let x_lo = (radio_cx - dot_r - 1.0) as u32;
    let x_hi = ((radio_cx + dot_r + 1.0) as u32).min(pm.width());
    let accent = theme.accent;
    // A pixel matches accent if it's within colour distance 60 of the theme accent.
    let is_accent = |x: u32| (y0..y1).any(|y| {
        let p = pm.pixel(x, y).unwrap();
        (p.red() as i32 - accent[0] as i32).abs()
            + (p.green() as i32 - accent[1] as i32).abs()
            + (p.blue() as i32 - accent[2] as i32).abs() < 60
    });
    (x_lo..x_hi).any(is_accent)
}

#[test]
fn hovering_performance_while_balanced_is_current_shows_hover_fill_and_the_check_stays_on_balanced() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let lay = crate::popover_data::power_layout(true, false);
            let perf = lay.profiles[0];
            let bal = lay.profiles[1];
            let probe = (PW / 2.0, perf.top + perf.h / 2.0); // inside the row, clear of icon, label and selection bar
            // resting: popup_selected is 0 (the default) but nobody is hovering and no key was used
            let (rest, _) = render(&theme, scale, [0.0, 1.0, 0.0], None, 0, false);
            assert_eq!(px(&rest, probe.0, probe.1, scale), theme.panel, "Performance has no fill at rest");
            assert_eq!(px(&rest, probe.0, bal.top + bal.h / 2.0, scale), theme.panel, "the current profile has no persistent fill");
            // BL5125: Balanced has an accent radio (inner dot); Performance has only a muted ring.
            assert!(has_check(&rest, &lay, 1, scale, theme.panel), "Balanced keeps its accent radio");
            assert!(!has_check(&rest, &lay, 0, scale, theme.panel), "Performance has no accent radio");

            // hover Performance
            let (hov, _) = render(&theme, scale, [0.0, 1.0, 0.0], Some(probe), 0, false);
            let mut expected = panel(&theme, scale);
            draw_hover_row_with_radius(&mut expected, scale, &theme, PAD, perf.top, PW - 2.0 * PAD, perf.h, 1.0, row_radius());
            let hover_px = px(&expected, probe.0, probe.1, scale);
            assert_ne!(hover_px, theme.panel, "the hover wash is visible");
            assert_eq!(px(&hov, probe.0, probe.1, scale), hover_px, "Performance shows the hover fill token");
            let selected_bg = sankasi_toolkit::controls::selected_row_solid_bg(&theme);
            assert_ne!(px(&hov, probe.0, probe.1, scale), selected_bg, "hover is not the selected fill");
            assert_eq!(px(&hov, probe.0, bal.top + bal.h / 2.0, scale), theme.panel, "Balanced still has no fill");
            // BL5125: Balanced keeps its accent radio; Performance shows only a muted ring (no accent difference from blank).
            assert!(has_check(&hov, &lay, 1, scale, theme.panel), "Balanced keeps its accent radio on hover");
            assert!(!has_check(&hov, &lay, 0, scale, theme.panel), "Performance has no accent radio on hover");

            // keyboard selection is the strong fill, different from hover
            let (kbd, _) = render(&theme, scale, [0.0, 1.0, 0.0], None, 0, true);
            assert_eq!(px(&kbd, probe.0, probe.1, scale), selected_bg, "keyboard selection uses the selected fill");
            assert_ne!(px(&kbd, probe.0, probe.1, scale), px(&hov, probe.0, probe.1, scale), "selection and hover read apart");
        }
    }
}

#[test]
fn clicking_a_profile_marks_it_pending_and_the_check_stays_until_the_service_confirms() {
    let theme = sankasi_ui::theme::Theme::dark();
    let now = Instant::now();
    let mut feedback = Feedback::default();
    let mut applied = "balanced".to_string();
    let before = feedback.checks(&applied, now, true);
    assert_eq!(before, [0.0, 1.0, 0.0]);

    // the click: the same entry point the popover uses (press and release on the row begins the operation)
    assert_eq!(feedback.pointer(true, Some(0)), None);
    let origin = feedback.pointer(false, Some(0)).expect("release on the pressed row activates it");
    let (service_tx, service_rx) = mpsc::channel::<String>();
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    assert!(feedback.begin(Operation::Profile(origin), origin, "Applying…".into(), move || {
        service_tx.send(PROFILES[origin].to_string()).unwrap();
        gate_rx.recv().ok(); // the service has not replied yet
        Ok(())
    }));
    // same frame, before any reply: the row is pending and the check has NOT moved (BL1881)
    let pending = feedback.checks(&applied, now, true);
    assert_eq!(pending, [0.0, 1.0, 0.0], "the check waits for the service");
    assert_eq!(feedback.row(0, now, true).text.as_deref(), Some("Applying…"));
    for scale in [1.0_f32, 2.0] {
        let lay = crate::popover_data::power_layout(true, false);
        let mut pm = panel(&theme, scale);
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_power_profiles(&mut pm, &mut text, &theme, &lay, PAD, PW, pending, None, 0, false, &|i| feedback.row(i, now, true), None, scale, None, None);
        assert!(has_check(&pm, &lay, 1, scale, theme.panel) && !has_check(&pm, &lay, 0, scale, theme.panel));
    }
    assert_eq!(service_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), "performance", "the power service received the change");

    // the service confirms: only now does the check move
    gate_tx.send(()).unwrap();
    let t = Instant::now();
    let done = loop {
        if let Some(d) = feedback.poll(now) {
            break d;
        }
        assert!(t.elapsed().as_secs() < 2);
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert_eq!(feedback.pending_profile(), None);
    assert!(crate::power_feedback::commit_profile(&mut applied, origin, &done.result));
    assert_eq!(feedback.checks(&applied, now, true), [1.0, 0.0, 0.0]);
}


/// BL5125: the current profile uses a radio button (outer ring + inner accent dot) at a fixed trailing position,
/// not a check glyph after each label. The radio sits 16 px from the row's right edge, with radius 10 px.
/// This replaces the old BL3974/BL4193 assertions about label-to-check gaps.
#[test]
fn bl3974_the_check_mark_is_within_8_px_of_the_balanced_label_on_the_rendered_row() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (pm, _lay) = render(&theme, scale, [0.0, 1.0, 0.0], None, 0, false);
            // BL5125: the radio button's center is at x + w - 16 - 10 = pad + (PW - 2*pad) - 26 = PW - pad - 26.
            // With pad=8, PW=280: center = 246. Radius 10, so ink spans 236..256.
            let expected_center_x = PW - PAD - 26.0;
            let radio_left = expected_center_x - 10.0;
            let radio_right = expected_center_x + 10.0;
            let check = check_ink(&theme, &pm, 1, scale).expect("Balanced has a radio button");
            let check_start = check.0 as f32 / scale;
            let check_end = check.1 as f32 / scale;
            // The radio's ink should be within the expected trailing band.
            assert!(check_start >= radio_left - 2.0, "scale {scale}: radio starts at {check_start}, expected near {radio_left}");
            assert!(check_end <= radio_right + 2.0, "scale {scale}: radio ends at {check_end}, expected near {radio_right}");
            // Only Balanced (index 1) should have the accent radio; Performance and Power Saver have muted rings only.
            assert!(check_ink(&theme, &pm, 0, scale).is_none(), "Performance should not have accent radio");
            assert!(check_ink(&theme, &pm, 2, scale).is_none(), "Power Saver should not have accent radio");
        }
    }
}

/// BL5125: the current profile uses a radio button at a fixed trailing position (center at w - 26, radius 10).
/// This replaces the old BL4041 assertion about label-to-check gaps. The Battery saver leaf test remains below.
#[test]
fn bl4041_the_balanced_check_is_8_px_after_its_label() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 2.0_f32;
        let (with_check, _lay) = render(&theme, scale, [0.0, 1.0, 0.0], None, 0, false);
        // BL5125: verify the radio button is at the expected trailing position.
        // Center = pad + (PW - 2*pad) - 16 - 10 = PW - pad - 26. With pad=8, PW=280: center = 246.
        let expected_center_x = PW - PAD - 26.0;
        let radio_left = expected_center_x - 10.0;
        let radio_right = expected_center_x + 10.0;
        let (c0, c1) = check_ink(&theme, &with_check, 1, scale).expect("the radio is painted");
        let check_start = c0 as f32 / scale;
        let check_end = c1 as f32 / scale;
        assert!(check_start >= radio_left - 2.0, "radio starts at {check_start}, expected near {radio_left}");
        assert!(check_end <= radio_right + 2.0, "radio ends at {check_end}, expected near {radio_right}");
    }
}

/// BL4041 (design): with the saver off the leaf is painted in the normal secondary icon colour, not the faint muted one (rendered at scale 2, both looks).
#[test]
fn bl4041_the_off_saver_leaf_is_the_secondary_icon_colour_at_scale_2() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 2.0_f32;
        let mut leaf = Pixmap::new((200.0 * scale) as u32, (28.0 * scale) as u32).unwrap(); // BL9365: BAR_HEIGHT 36 → 28
        leaf.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        draw_battery_saver_row(&mut leaf, &mut crate::text::TextRenderer::new(13.0), &theme, 0.0, 0.0, 200.0, false, false, false, scale);
        let secondary = theme.token("text_secondary").unwrap_or([160, 160, 160]);
        let muted = theme.token("text_muted").unwrap_or([100, 100, 100]);
        let region: Vec<[u8; 3]> = ((6.0 * scale) as u32..(34.0 * scale) as u32).flat_map(|x| (4..(32.0 * scale) as u32).map(move |y| (x, y))).filter_map(|(x, y)| leaf.pixel(x, y)).map(|p| [p.red(), p.green(), p.blue()]).collect();
        let strongest = region.iter().max_by_key(|p| (0..3).map(|c| (p[c] as i32 - theme.panel[c] as i32).abs()).sum::<i32>()).unwrap();
        let dist = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum::<i32>();
        assert!(dist(*strongest, secondary) < dist(*strongest, muted), "the leaf ink {strongest:?} is nearer text_secondary {secondary:?} than text_muted {muted:?}");
    }
}
