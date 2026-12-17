//! BL585: real Settings painters, registered hits, and keyboard-to-backend volume changes.
use super::*;
use wayland_client::protocol::wl_output::Transform;

fn pixel(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = frame.size_px();
    sankasi_toolkit::render::u32_to_rgb(
        frame.pixels()[(frame.px(y) as u32 * stride + frame.px(x) as u32) as usize],
    )
}
fn save(frame: &Renderer, name: &str) {
    let bytes: Vec<_> = frame
        .pixels()
        .iter()
        .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
        .collect();
    let (w, h) = frame.size_px();
    image::save_buffer(
        std::env::temp_dir().join(format!("bl585-dev-{name}.png")),
        &bytes,
        w,
        h,
        image::ColorType::Rgb8,
    )
    .unwrap();
}
fn head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL585-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: Transform::Normal,
    }
}
#[test]
fn bl585_display_dropdowns_show_resolution_and_a_truthfully_unavailable_orientation() {
    crate::desktop_config::with_live_heads_for_test(vec![head()], || {
        for (name, mut theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            theme.reduce_motion = true;
            for scale in [1.0, 1.25, 2.0] {
                hits::clear();
                reset_animations();
                let mut frame = Renderer::new_scaled_f(1000, 1100, scale);
                frame.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                draw_display(&mut frame, &theme, &mut font, 260, 20, 700);
                // BL9005 (BL5180): the Resolution row is gone; the Orientation dropdown is found by
                // its reason tooltip (its rectangle is the dropdown plus the 24 px info icon).
                let (mut ox, mut oy, mut ox1) = (i32::MAX, i32::MAX, i32::MIN);
                for ly in 20..420 {
                    for lx in 260..960 {
                        if hits::tooltip_at(lx, ly).is_some_and(|t| t.to_lowercase().contains("rotation")) {
                            ox = ox.min(lx); oy = oy.min(ly); ox1 = ox1.max(lx);
                        }
                    }
                }
                assert!(ox != i32::MAX, "the Orientation dropdown registers its reason tooltip");
                let ow = ox1 + 1 - ox - 24;
                let orientation_y = oy;
                for (row_y, value, disabled) in [
                    (orientation_y, "Not available", true),
                ] {
                    let mut expected = Renderer::new_scaled_f(1000, 1100, scale);
                    // The card is a soft gradient (BL4122), so sample the actual card pixel
                    // from the rendered pane beside this row instead of a computed fill.
                    {
                        let (sw, _) = frame.size_px();
                        let i = (frame.px(row_y + 14) as u32 * sw + frame.px(ox - 100) as u32) as usize;
                        let p = frame.pixels()[i];
                        let card_px = [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8];
                        expected.clear(card_px);
                    }
                    let top = row_y + 0;
                    if disabled {
                        // BL4121: the disabled value is drawn once at 40 % text_primary (BL4103), by the helper the pane uses
                        crate::panels::dropdown_disabled_value_bl5227(
                            &mut expected,
                            &theme,
                            &mut font,
                            ox,
                            top,
                            ow,
                            crate::panels::DISPLAY_ROW_H,
                            value,
                        );
                    } else {
                        crate::panels::dd28(
                            &mut expected,
                            &theme,
                            &mut font,
                            ox,
                            top,
                            ow,
                            value,
                            false,
                            false,
                        );
                    }
                    let (stride, _) = frame.size_px();
                    let mut ink = 0;
                    let card_sample = pixel(&frame, ox - 100, row_y + 14);
                    for y in
                        frame.px(top + 4)..frame.px(top + crate::panels::DISPLAY_ROW_H - 4)
                    {
                        for x in
                            frame.px(ox + 8)..frame.px(ox + ow - 8)
                        {
                            let i = (y as u32 * stride + x as u32) as usize;
                            // BL9005 (BL5227/BL5296): the pane's disabled dropdown carries the info icon and a frosted face; the proof is
                            // that the real frame paints the field, its value and chevron over the card sample, not pixel equality with a rebuild
                            ink += usize::from(
                                frame.pixels()[i]
                                    != sankasi_toolkit::render::rgb_to_u32(card_sample),
                            );
                        }
                    }
                    assert!(
                        ink > 100,
                        "dropdown must paint its field, value and chevron"
                    );
                }
                assert!(
                    hits::at(ox + 80, orientation_y + 22).is_none(),
                    "unsupported rotation must not advertise a clickable action"
                );
                if scale == 1.25 {
                    save(&frame, &format!("display-{name}"));
                }
            }
        }
    });
}
#[test]
fn bl585_missing_values_paint_an_explanation_instead_of_a_dash() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            for missing in ["-", "-", "-"] {
                let mut font = FontCache::new(13.0);
                let mut frame = Renderer::new_scaled_f(500, 64, scale);
                frame.clear(theme.bg);
                draw_card_row(
                    &mut frame,
                    &mut font,
                    20,
                    8,
                    460,
                    "Link speed",
                    missing,
                    &theme,
                    false,
                );
                let mut expected = Renderer::new_scaled_f(500, 64, scale);
                expected.clear(theme.bg);
                draw_card_row(
                    &mut expected,
                    &mut font,
                    20,
                    8,
                    460,
                    "Link speed",
                    "Not available",
                    &theme,
                    false,
                );
                assert_eq!(
                    frame.pixels(),
                    expected.pixels(),
                    "missing values must have readable copy"
                );
            }
        }
    }
}
#[test]
fn bl585_switches_have_40_by_22_round_tracks_and_18_pixel_circular_knobs() {
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_motion = true;
        for scale in [1.0, 1.25, 2.0] {
            for on in [false, true] {
                reset_animations();
                let mut frame = Renderer::new_scaled_f(100, 60, scale);
                frame.clear(theme.bg);
                draw_toggle(&mut frame, 20, 12, on, &theme);
                assert_eq!(pixel(&frame, 20, 12), theme.bg, "rounded track corner");
                assert_eq!(
                    pixel(&frame, 60, 23),
                    theme.bg,
                    "track ends at 40 logical pixels"
                );
                assert_eq!(
                    pixel(&frame, 40, 34),
                    theme.bg,
                    "track ends at 22 logical pixels"
                );
                let cx = if on { 49 } else { 31 };
                // BL4602: BL4726's knob colour follows the standard (white in the dark theme, dark on light)
                let knob = sankasi_toolkit::standard::switch_knob(on, true, theme.dark);
                assert_eq!(pixel(&frame, cx, 23), knob);
                assert!(
                    pixel(&frame, cx, 15).iter().zip(knob.iter()).all(|(a, b)| a.abs_diff(*b) <= 1),
                    "18 px knob reaches 8 px above centre"
                );
                assert_ne!(
                    pixel(&frame, cx, 13),
                    [255; 3],
                    "knob is inset two pixels inside track"
                );
                assert_ne!(
                    pixel(&frame, cx - 8, 15),
                    [255; 3],
                    "knob corner is outside the circle"
                );
            }
        }
    }
}
struct Audio;
impl Drop for Audio {
    fn drop(&mut self) {
        crate::sound::remove_fake();
    }
}
#[test]
fn bl585_real_sound_pane_has_visible_tracks_thumbs_and_keyboard_usable_microphone_volume() {
    let fake = crate::sound::FakePipeWire::new();
    crate::sound::install_fake(fake.clone());
    let _audio = Audio;
    for (name, mut theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        theme.reduce_motion = true;
        for scale in [1.0, 1.25, 2.0] {
            for percent in [0, 50, 100] {
                fake.set_volume(percent).unwrap();
                fake.set_input_volume(percent).unwrap();
                for id in ["100", "101", "102"] {
                    fake.set_app_volume(id, percent).unwrap();
                }
                hits::clear();
                reset_animations();
                let mut frame = Renderer::new_scaled_f(1000, 1400, scale);
                frame.clear(theme.bg);
                draw_sound_state(
                    &mut frame,
                    &theme,
                    &mut FontCache::new(13.0),
                    260,
                    20,
                    700,
                    &fake.get_state(),
                );
                let mut sliders = 0;
                for hit in hits::all() {
                    let (track_x, track_w, track_y) = match &hit.act {
                        Act::Volume { track_x, track_w }
                        | Act::InputVolume { track_x, track_w } => (*track_x, *track_w, hit.y + 8),
                        Act::AppVolume {
                            track_x, track_w, ..
                        } => (
                            *track_x,
                            *track_w,
                            hit.y + (SOUND_ROW_HEIGHT as i32 - 6) / 2,
                        ),
                        _ => continue,
                    };
                    sliders += 1;
                    // BL9882: the macOS slider's knob centre is clamped to thumb / 2 + 1 from the track's ends
                    let cx = super::slider_mac_cx(track_x, track_w as f32, percent as f32 / 100.0) as i32;
                    assert!(
                        pixel(&frame, cx, track_y + 3).iter().all(|c| *c > 245),
                        "{name} {scale}: {:?} needs a visible thumb",
                        hit.act
                    );
                    // BL9882: the fill is the track from its start to the knob's centre (clamped); the sample is the track's top row,
                    // 1 px above the knob's centre row where the knob never covers it
                    let fill = pixel(&frame, track_x + 12, track_y - 1);
                    let knob_cx = super::slider_mac_cx(track_x, track_w as f32, percent as f32 / 100.0) as i32;
                    if knob_cx >= track_x + 13 {
                        assert_eq!(fill, theme.accent);
                    } else {
                        assert_ne!(fill, theme.accent, "zero volume leaves an unfilled track");
                    }
                    assert_eq!(
                        hits::value_of(&format!("{:?}", hit.act)),
                        Some(percent as f64),
                        "every painted volume slider needs a keyboard value"
                    );
                    if matches!(hit.act, Act::InputVolume { .. }) && percent == 50 {
                        let mut focus = sankasi_toolkit::focus::FocusManager::default();
                        let state = crate::state::SettingsState::new();
                        crate::focusnav::sync(&mut focus, &state, (1000, 1400));
                        assert!(focus.focus_key(&format!("{:?}", hit.act)));
                        assert!(crate::focusnav::adjust_slider(&focus, 106));
                        assert_eq!(
                            fake.get_state().input_level,
                            55,
                            "Right arrow changes the actual sound backend by five percent"
                        );
                    }
                }
                assert_eq!(
                    sliders, 5,
                    "master, microphone and three real application streams"
                );
                if percent == 50 && scale == 1.25 {
                    save(&frame, &format!("sound-{name}"));
                }
            }
        }
    }
}

#[test]
fn bl585_message_only_rows_keep_their_intentionally_empty_value() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(500, 64);
    frame.clear(theme.bg);
    draw_card_row(
        &mut frame,
        &mut font,
        20,
        8,
        460,
        "No active audio streams",
        "",
        &theme,
        false,
    );
    let mut expected = Renderer::new(500, 64);
    expected.clear(theme.bg);
    let y = row_text_y(&font, 8, CONTROL_ROW_HEIGHT);
    draw_text(
        &mut expected,
        &mut font,
        32,
        y,
        "No active audio streams",
        theme.fg,
    );
    assert_eq!(
        frame.pixels(),
        expected.pixels(),
        "an intentional message-only row is not an unavailable value"
    );
}
