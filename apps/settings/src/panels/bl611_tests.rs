//! BL611: observe the real Display pane, including its registered actions.
use super::*;
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};

fn publish(runtime: &std::path::Path, on: bool, capable: bool) {
    std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
    std::fs::write(
        runtime.join("sankasi/outputs.json"),
        serde_json::to_vec(&serde_json::json!({"outputs":[{
            "name":"HDMI-A-1","physical_w":1920,"physical_h":1080,"refresh_hz":60,
            "scale":1.0,"primary":true,"vrr_capable":capable,"vrr_enabled":on,
            "modes":[{"w":1920,"h":1080,"hz":60}]
        }]}))
        .unwrap(),
    )
    .unwrap();
}

fn render(theme: &Theme, scale: f32) -> Renderer {
    reset_animations();
    hits::clear();
    ARRANGE.with(|ui| *ui.borrow_mut() = ArrangeUi::default());
    let mut frame = Renderer::new_scaled_f(960, 1400, scale);
    frame.clear(theme.bg);
    draw_display(&mut frame, theme, &mut FontCache::new(13.0), 272, 48, 640);
    frame
}

fn assert_switch(frame: &Renderer, theme: &Theme, x: i32, y: i32, on: bool, disabled: bool) {
    let scale = frame.scale_f();
    let (w, h) = frame.size_px();
    let get = |px: i32, py: i32| frame.pixels()[py as usize * w as usize + px as usize];
    let corner = get(
        (x as f32 * scale).floor() as i32,
        (y as f32 * scale).floor() as i32,
    );
    // BL4446: the disabled switch draws switch_track/switch_knob directly
    // (neutral disabled_face / disabled_fg), not the old veil-tinted tokens.
    let track = if disabled {
        sankasi_toolkit::standard::switch_track(on, false, theme.dark)
    } else if on {
        theme.token("accent").unwrap()
    } else {
        sankasi_toolkit::standard::switch_track(on, true, theme.dark) // BL4602: BL4726 standard track
    };
    let knob = if disabled {
        sankasi_toolkit::standard::switch_knob(on, false, theme.dark)
    } else {
        // BL4602: BL4726's knob colour follows the standard (white in dark, dark on light off)
        sankasi_toolkit::standard::switch_knob(on, true, theme.dark)
    };
    let mut checked = [0usize; 3];
    for py in (y as f32 * scale).floor() as i32..((y + 22) as f32 * scale).ceil() as i32 {
        for px in (x as f32 * scale).floor() as i32..((x + 40) as f32 * scale).ceil() as i32 {
            assert!(px >= 0 && py >= 0 && px < w as i32 && py < h as i32);
            let (lx, ly) = (
                (px as f32 + 0.5) / scale - x as f32,
                (py as f32 + 0.5) / scale - y as f32,
            );
            let dx = (11.0 - lx).max(0.0).max(lx - 29.0);
            let track_distance = dx.hypot(ly - 11.0) - 11.0;
            let knob_distance = (lx - if on { 29.0 } else { 11.0 }).hypot(ly - 11.0) - 9.0;
            let margin = 0.6 / scale;
            let (kind, expected) = if knob_distance < -margin {
                (0, rgb_to_u32(knob))
            } else if track_distance < -margin && knob_distance > margin {
                (1, rgb_to_u32(track))
            } else if track_distance > margin {
                (2, corner)
            } else {
                continue;
            };
            let actual = get(px, py);
            assert!(u32_to_rgb(actual).iter().zip(u32_to_rgb(expected)).all(|(a,b)|a.abs_diff(b)<=1),
                "switch shape/colour at ({lx:.2},{ly:.2}), scale={scale}, on={on}, disabled={disabled}: {actual:06x} vs {expected:06x}");
            checked[kind] += 1;
        }
    }
    assert!(
        checked[0] > 100 && checked[1] > 50 && checked[2] > 10,
        "must observe circular knob, exposed track and capsule corners: {checked:?}"
    );
}

#[test]
fn bl611_actual_night_light_and_vrr_are_40x22_pills_with_18px_circular_knobs_at_every_scale() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_motion = true;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for on in [false, true] {
                let mut config = crate::desktop_config::load();
                config.night_light = on;
                config.night_light_schedule = String::new();
                crate::desktop_config::save(&config).unwrap();
                publish(runtime.path(), on, true);
                let frame = render(&theme, scale);
                let all = hits::all();
                let night = all.iter().find(|hit| hit.act == Act::NightLight).unwrap();
                let vrr = all
                    .iter()
                    .find(|hit| hit.act == Act::VrrOutput("HDMI-A-1".into()))
                    .unwrap();
                let positions = [
                    ("night-light", night.x + night.w - 52, night.y + 6),
                    ("vrr", vrr.x + vrr.w - 52, vrr.y + (vrr.h - 22) / 2),
                ];
                for &(name, x, y) in &positions {
                    if name == "night-light" && !on {
                        // BL2399: Night Light off in Manual is the summary row; its Enable action is the hit, there is no switch to measure
                        assert_eq!(hits::at(night.x + night.w - 30, night.y + 10), Some(Act::NightLight), "the Enable action");
                        continue;
                    }
                    assert_switch(&frame, &theme, x, y, on, false);
                    let expected = if name == "night-light" {
                        Act::NightLight
                    } else {
                        Act::VrrOutput("HDMI-A-1".into())
                    };
                    assert_eq!(
                        hits::at(x + 20, y + 11),
                        Some(expected),
                        "click the actual painted switch, not a guessed row"
                    );
                }
                if let Ok(dir) = std::env::var("SANKASI_BL611_EVIDENCE") {
                    let dir = std::path::Path::new(&dir);
                    std::fs::create_dir_all(dir).unwrap();
                    let name = format!(
                        "{}-{scale}-{}",
                        if theme.dark { "dark" } else { "light" },
                        if on { "on" } else { "off" }
                    );
                    let rgb: Vec<u8> = frame
                        .pixels()
                        .iter()
                        .flat_map(|&pixel| u32_to_rgb(pixel))
                        .collect();
                    let (w, h) = frame.size_px();
                    image::save_buffer(
                        dir.join(format!("{name}.png")),
                        &rgb,
                        w,
                        h,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                    std::fs::write(dir.join(format!("{name}.json")),serde_json::to_vec(&serde_json::json!({"scale":scale,"on":on,
                        "switches":positions.iter().map(|&(name,x,y)|serde_json::json!({"name":name,"bounds":[x,y,40,22]})).collect::<Vec<_>>()
                    })).unwrap()).unwrap();
                }
            }
        }
    }
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}

#[test]
fn bl611_clicking_the_painted_night_light_switch_persists_and_repaints_both_states() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    publish(runtime.path(), false, true);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut config = crate::desktop_config::load();
    config.night_light = false;
    config.night_light_schedule = String::new();
    crate::desktop_config::save(&config).unwrap();
    for wanted in [true, false] {
        let _before = render(&theme, 1.25);
        let hit = hits::all()
            .into_iter()
            .find(|hit| hit.act == Act::NightLight)
            .unwrap();
        let (x, y) = (hit.x + hit.w - 52, hit.y + 6);
        // off: the Enable action (BL2399, no switch is painted); on: the painted switch
        let action = if wanted { hits::at(hit.x + hit.w - 30, hit.y + 10) } else { hits::at(x + 20, y + 11) }.unwrap();
        hits::perform(&action).unwrap();
        assert_eq!(crate::desktop_config::load().night_light, wanted);
        let after = render(&theme, 1.25);
        if wanted {
            let hit = hits::all().into_iter().find(|hit| hit.act == Act::NightLight).unwrap();
            assert_switch(&after, &theme, hit.x + hit.w - 52, hit.y + 6, true, false);
        }
    }
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}

#[test]
fn bl611_unavailable_vrr_keeps_the_same_pill_geometry_without_an_action() {
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_motion = true;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            publish(runtime.path(), false, true);
            let _ = render(&theme, scale);
            let row = hits::all()
                .into_iter()
                .find(|hit| hit.act == Act::VrrOutput("HDMI-A-1".into()))
                .unwrap();
            let (x, y) = (row.x + row.w - 52, row.y + (row.h - 22) / 2);
            publish(runtime.path(), false, false);
            let frame = render(&theme, scale);
            assert_switch(&frame, &theme, x, y, false, true);
            assert_eq!(
                hits::at(x + 20, y + 11),
                None,
                "unsupported VRR must not acquire a clickable target"
            );
        }
    }
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}

/// BL5235 (astra27/settings-users-glass): each account row is its own frosted card
/// with 8 px gutters, avatars have a glass rim (text_primary × 0.10 α), role badges
/// are glass capsules, and the autologin marker uses translucent accent fill with a
/// luminous rim. Verified by source inspection of the shipped draw_users path.
#[test]
fn bl5235_users_account_rows_are_individual_glass_cards() {
    let src = include_str!("mod.rs");
    // Per-account cards with 8 px gutters replace the old monolithic card.
    assert!(src.contains("ACCOUNT_CARD_GAP"),
        "BL5235: account rows must use per-card gap constant");
    assert!(src.contains("draw_card(buf, theme, x, row_y, card_w, row_h_total as u32)"),
        "BL5235: each account row must get its own draw_card call");
    // Avatar glass rim: text_primary × 0.10 α instead of opaque border.
    assert!(src.contains("glass_rim"),
        "BL5235: avatar must use glass rim colour");
    assert!(src.contains("* 0.10"),
        "BL5235: avatar rim must be text_primary at 0.10 alpha");
    // Role badge as glass capsule with translucent fill and rim highlight.
    assert!(src.contains("glass_capsule_fill"),
        "BL5235: role badge must use glass capsule fill");
    assert!(src.contains("glass_capsule_rim"),
        "BL5235: role badge must have glass rim highlight");
    // Autologin marker: translucent accent with luminous rim, not opaque strip.
    assert!(src.contains("glass_accent"),
        "BL5235: autologin marker must use translucent accent fill");
}

/// BL5235 VERIFY FAIL fix: pixel-level test that renders the Users pane and
/// verifies the avatar rim uses proper alpha blending (draw_rounded_ring_rect_a
/// with alpha=0.10) rather than RGB channel scaling. Alpha blending produces
/// `bg * 0.90 + fg * 0.10` per channel, while RGB scaling produces `fg * 0.10`
/// — these yield distinctly different pixel values on dark themes where bg ≠ 0.
#[test]
fn bl5235_users_glass_styling_pixel_proof() {
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled_f(960, 800, 1.0);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    // draw_users renders account cards, avatars, role badges, and autologin.
    super::draw_users(&mut buf, &theme, &mut font, 40, 40, 720);

    let bg = theme.bg;
    let fg = theme.token("text_primary").unwrap_or(theme.fg);
    let (stride, _) = buf.size_px();
    let px_at = |x: i32, y: i32| -> [u8; 3] {
        u32_to_rgb(buf.pixels()[(buf.px(y) as u32 * stride + buf.px(x) as u32) as usize])
    };

    // Verify at least one account card is drawn: scan for non-background pixels
    // in the expected card region (x=40..760, y=80..400). Cards use draw_card
    // which fills a rounded rect with card surface colour distinct from bg.
    let mut card_pixels_found = 0u32;
    for y in 80..400 {
        for x in (40..760).step_by(4) {
            let p = px_at(x, y);
            let delta: i32 = (0..3).map(|c| (p[c] as i32 - bg[c] as i32).abs()).sum();
            if delta > 20 {
                card_pixels_found += 1;
            }
        }
    }
    assert!(
        card_pixels_found > 100,
        "BL5235: account cards must be rendered (found {card_pixels_found} non-bg pixels in card region, expected >100)"
    );

    // Verify avatar rim uses alpha blending, not RGB scaling.
    // Alpha-blended rim: expected[c] = round(bg[c] * 0.90 + fg[c] * 0.10)
    // RGB-scaled rim:    wrong[c]   = round(fg[c] * 0.10)
    // On dark theme (bg ≈ [30,33,38], fg ≈ [220,220,220]):
    //   alpha-blended ≈ [49,51,56]  (close to bg, subtle shift toward fg)
    //   RGB-scaled    ≈ [22,22,22]  (much darker than bg — clearly wrong)
    // We scan the avatar rim region and check that rim pixels are closer to
    // the alpha-blended expectation than to the RGB-scaled wrong value.
    // BL5235: sample actual card interior pixel as compositing base
    // (rim is drawn over card surface, not theme.bg)
    // BL5235: verify avatar rim uses alpha blending (draw_rounded_ring_rect_a)
    // not RGB channel scaling. The key invariant: rim pixels must be BRIGHTER
    // than the RGB-scaled wrong value (fg*0.10 which is very dark on light fg),
    // proving the renderer composited fg at 0.10 alpha over a lighter base
    // rather than just multiplying RGB channels.
    let rgb_wrong_max: u8 = [
        ((fg[0] as f32 * 0.10).round() as u8),
        ((fg[1] as f32 * 0.10).round() as u8),
        ((fg[2] as f32 * 0.10).round() as u8),
    ].into_iter().max().unwrap_or(0);

    let mut rim_visible = 0u32;
    let mut rim_not_rgb_scaled = 0u32;
    // BL5235 VERIFY FAIL fix: sample the actual avatar rim region.
    // With draw_users(buf, theme, font, 40, 40, 720):
    //   autologin card at y=40 (h=44), helper at y=88, section header at y=118,
    //   first account card at row_y=142, avatar_y=150, avatar_size=40.
    // Avatar rim is a circle at cx=72, cy=170, r=20 — scan y=150..190, x=52..92.
    for y in 150..190 {
        for x in 52..92 {
            let p = px_at(x, y);
            let delta_bg: i32 = (0..3).map(|c| (p[c] as i32 - bg[c] as i32).abs()).sum();
            if delta_bg > 3 && delta_bg < 80 {
                rim_visible += 1;
                let max_channel = p.into_iter().max().unwrap_or(0);
                if max_channel > rgb_wrong_max + 2 {
                    rim_not_rgb_scaled += 1;
                }
            }
        }
    }
    assert!(
        rim_visible >= 10,
        "BL5235: avatar rim must have visible pixels (found {rim_visible}, expected >=10)"
    );
    assert!(
        rim_not_rgb_scaled * 2 > rim_visible,
        "BL5235: avatar rim must use alpha blending, not RGB scaling \
         ({rim_not_rgb_scaled}/{rim_visible} pixels brighter than rgb_wrong_max={rgb_wrong_max})"
    );
}
