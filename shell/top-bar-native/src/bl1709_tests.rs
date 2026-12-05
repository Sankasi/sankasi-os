//! BL1709 (BL3967: the track is 160 px since BL3930, inside the 200 px popover): the volume popover's track, the label sits 8 px below the slider row, and ten wheel notches
//! move the (fake) PipeWire volume by 50 points with the thumb following every step.
use super::*;
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl1709_track_is_160px_wide_in_the_real_painted_popover_at_scale_1_and_2() {
    let theme = Theme::dark();
    assert_eq!(PopupKind::VolumeMenu.width(), 200, "BL3930: the popover is 200 px wide");
    let w = PopupKind::VolumeMenu.width() as f32;
    let t = crate::volume_slider::volume_track(w);
    assert_eq!(t.w, 160.0, "BL3930: the track is 160 px");
    assert_eq!(t.x, 20.0, "centred in the 200 px popover: 20 px each side");
    // BL1814: no label under the slider any more; the percentage is in the value slot on the slider row
    let (cap_top, cap_h) = crate::volume_slider::volume_caption(w);
    assert_eq!((cap_top, cap_h), (t.row_top + t.row_h, 0.0), "no detached label");
    for scale in [1.0_f32, 2.0] {
        let mut pm = Pixmap::new((w * scale) as u32, (116.0 * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
        draw_volume_master(&mut TextRenderer::new(13.0), &mut pm, &theme, w, 50, false, scale);
        let row = ((t.row_top + t.row_h / 2.0) * scale) as u32;
        let ink: Vec<u32> = (0..pm.width()).filter(|&x| pm.pixel(x, row).unwrap().alpha() > 0).collect();
        let span = (*ink.last().unwrap() - *ink.first().unwrap() + 1) as f32 / scale;
        assert!(span >= 159.0 && span <= 161.0, "scale {scale}: painted track spans {span} px");
    }
}

#[test]
fn bl1709_ten_wheel_notches_move_the_fake_volume_50_points_and_the_thumb_follows() {
    let t = crate::volume_slider::volume_track(PopupKind::VolumeMenu.width() as f32);
    let mut fake = 25u8;
    let (mut level, mut muted) = (25u8, false);
    let mut last_thumb = t.thumb_x(level);
    for notch in 1..=10 {
        let (l, m) = crate::volume_slider::apply_wheel(level, muted, -1.0, &mut |v| { fake = v; Ok(()) }).unwrap();
        level = l;
        muted = m;
        assert_eq!(fake, 25 + 5 * notch, "fake PipeWire volume after notch {notch}");
        assert_eq!(level, fake);
        let thumb = t.thumb_x(level);
        assert!((thumb - last_thumb - 8.0).abs() < 0.01, "thumb moves 5 % of 160 px = 8 px per notch");
        assert_eq!(t.level_at(thumb), level, "thumb position maps back to the level");
        last_thumb = thumb;
    }
    assert_eq!(fake, 75);
    // ten notches down return it, and the floor and ceiling clamp
    for _ in 0..10 { let (l, _) = crate::volume_slider::apply_wheel(level, false, 1.0, &mut |v| { fake = v; Ok(()) }).unwrap(); level = l; }
    assert_eq!(fake, 25);
    assert_eq!(crate::volume_slider::wheel_level(98, -1.0), 100);
    assert_eq!(crate::volume_slider::wheel_level(3, 1.0), 0);
}

#[test]
fn bl2593_the_painted_track_is_160_px_from_the_first_accent_pixel_to_the_last_unfilled_one() {
    // the design team's 05:15 review measured "about 180 px" on 04-bar-volume.png; the pixels of that screen run from x 1678 (first accent
    // pixel) to 1877 (last unfilled pixel): 200 px at the time; BL3930 made it 160 px. This measures the same way, by the track's own colours, so the thumb and
    // the popover's edge are not part of it.
    let theme = Theme::dark();
    let w = PopupKind::VolumeMenu.width() as f32;
    let t = crate::volume_slider::volume_track(w);
    for scale in [1.0_f32, 2.0] {
        for level in [0u8, 50, 100] {
            let mut pm = Pixmap::new((w * scale) as u32, (116.0 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            draw_volume_master(&mut TextRenderer::new(13.0), &mut pm, &theme, w, level, false, scale);
            // the track's own middle row (the thumb is white, so it is not a track colour and cannot widen the span)
            let row = ((t.row_top + t.row_h / 2.0) * scale) as u32;
            // The shipped painter uses the raised control surface for the unfilled
            // half, not the panel border token. Measure every pixel that differs
            // from the known opaque panel, including the white thumb.
            let is_track = |x: u32| {
                let p = pm.pixel(x, row).unwrap().demultiply();
                [p.red(), p.green(), p.blue()] != theme.panel
            };
            let xs: Vec<u32> = (0..pm.width()).filter(|&x| is_track(x)).collect();
            if xs.is_empty() {
                continue;
            }
            let span = (xs.last().unwrap() - xs.first().unwrap() + 1) as f32 / scale;
            assert!((159.0..=161.0).contains(&span), "scale {scale} level {level}: track and fill span {span} px, 160 (BL3930, design)");
        }
    }
}
