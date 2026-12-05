//! Real shadow pixels, with references built directly from the design data.
use super::*;
use crate::windows::motion::{self, FRect, ShadowStyle};
fn raw(level: u32, dark: bool) -> ShadowLayers {
    let t = sankasi_ui::theme::tokens();
    Box::leak(
        t["elevation"]["levels"][level.to_string()]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    // BL4082: the dark look's geometry is y_dark / blur_dark where the level has it (dark-elevation addendum 2)
                    if dark { l["y_dark"].as_f64().or(l["y"].as_f64()).unwrap() } else { l["y"].as_f64().unwrap() },
                    if dark { l["blur_dark"].as_f64().or(l["blur"].as_f64()).unwrap() } else { l["blur"].as_f64().unwrap() },
                    l[if dark { "a" } else { "a_light" }].as_f64().unwrap(),
                )
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
#[test]
fn bl1364_switcher_paints_exact_token_e4_without_glow() {
    let (w, h) = (720, 620);
    let r = Rect {
        x: 230,
        y: 170,
        width: 240,
        height: 150,
    };
    for (back, tint) in [([240, 244, 248], [12, 16, 22]), ([8, 12, 18], [18, 24, 32])] {
        let mut actual = [back[0], back[1], back[2], 255].repeat((w * h) as usize);
        let mut expected = actual.clone();
        switcher::shadow_rr_for(&mut actual, w, h, r, 20.0, tint, true, 1.0);
        motion::draw_shadow(
            &mut expected,
            w,
            h,
            r.into(),
            ShadowStyle {
                layers: raw(4, true),
                radius: 20.0,
            },
            tint,
            1,
            1.0,
        );
        let changed = actual.chunks_exact(4).filter(|p| p[..3] != back).count();
        assert!(changed > 1000, "real outside shadow pixels");
        let mismatches = actual.iter().zip(&expected).filter(|(a, b)| a != b).count();
        assert_eq!(
            mismatches, 0,
            "switcher shadow must use the token stack and canonical falloff/cutout"
        );
        for p in actual.chunks_exact(4) {
            for c in 0..3 {
                assert!(
                    p[c] <= back[c],
                    "shadow cannot brighten a dark background into a halo"
                );
            }
        }
    }
}

fn themed_state(w: u32, h: u32, scale: u32, dark: bool) -> CompositorState {
    let mut state = CompositorState::new(crate::state::OutputConfig {
        physical_size: (w, h),
        scale: scale as f64,
        ..Default::default()
    });
    let name = sankasi_ui::theme::platform_default_theme(dark);
    let ui = sankasi_ui::theme::Theme::named(&name);
    let hex = |c: [u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    state.windows_dark = dark;
    state.active_theme.id = name;
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    let c = &mut state.active_theme.colours;
    c.surface = hex(ui.panel);
    c.surface_alt = hex(ui.token("popover").unwrap_or(ui.panel));
    c.on_surface = hex(ui.fg);
    c.accent = hex(ui.accent);
    c.outline = hex(ui.line);
    c.error = hex(ui.danger);
    c.glass_tint = hex(ui.panel);
    state
}

fn save(name: &str, px: &[u8], w: u32, h: u32) {
    if let Some(dir) = std::env::var_os("SANKASI_BL1364_EVIDENCE") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            dir.join(format!("{name}.png")),
            px,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
#[test]
fn bl1364_real_raster_e1_to_e4_use_exact_token_layers_at_fractional_scales() {
    for dark in [true, false] {
        for scale in [1.0_f64, 1.25, 1.5, 2.0] {
            for level in 1..=4 {
                let (w, h) = ((640.0 * scale) as u32, (540.0 * scale) as u32);
                let rect = FRect {
                    x: 200.0 * scale,
                    y: 160.0 * scale,
                    w: 240.0 * scale,
                    h: 140.0 * scale,
                };
                let back = if dark { [8, 12, 18] } else { [240, 244, 248] };
                let platform = crate::theme::Theme::default();
                let tint = SsdLook::for_windows(&platform, dark).shadow_tint;
                assert_ne!(tint, [0, 0, 0], "resolved theme shadow is coloured");
                let base = [back[0], back[1], back[2], 255].repeat((w * h) as usize);
                let mut actual = base.clone();
                let mut expected = base.clone();
                let mut black = base.clone();
                elevation::draw_for(
                    &mut actual,
                    w,
                    h,
                    rect,
                    20.0 * scale,
                    level,
                    dark,
                    scale,
                    tint,
                    1.0,
                );
                let reference = Box::leak(
                    raw(level, dark)
                        .iter()
                        .map(|&(y, b, a)| (y * scale, b * scale, a))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
                motion::draw_shadow(
                    &mut expected,
                    w,
                    h,
                    rect,
                    ShadowStyle {
                        layers: reference,
                        radius: 20.0 * scale,
                    },
                    tint,
                    1,
                    1.0,
                );
                motion::draw_shadow(
                    &mut black,
                    w,
                    h,
                    rect,
                    ShadowStyle {
                        layers: reference,
                        radius: 20.0 * scale,
                    },
                    [0, 0, 0],
                    1,
                    1.0,
                );
                assert_eq!(
                    actual.iter().zip(&expected).filter(|(a, b)| a != b).count(),
                    0,
                    "raw-token reference e{level} {scale} dark={dark}"
                );
                let changed = actual
                    .chunks_exact(4)
                    .zip(base.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    changed > 100,
                    "must paint an actual visible shadow e{level}"
                );
                if !dark {
                    assert_ne!(
                        actual, black,
                        "actual pixels must respond to the theme tint e{level}"
                    );
                }
                for (a, b) in actual.chunks_exact(4).zip(base.chunks_exact(4)) {
                    for c in 0..3 {
                        assert!(a[c] <= b[c], "no additive glow on a dark backdrop");
                    }
                }
                let mid = ((((rect.y + rect.h / 2.0) as u32 * w) + (rect.x + rect.w / 2.0) as u32)
                    * 4) as usize;
                assert_eq!(
                    &actual[mid..mid + 4],
                    &base[mid..mid + 4],
                    "surface interior has no shadow slab"
                );
                let samples: Vec<_> = [1.0, 8.0, 24.0, 64.0, 128.0]
                    .map(|dy| {
                        let y = ((300.0 + dy) * scale).min(h as f64 - 1.0) as u32;
                        let x = (320.0 * scale) as u32;
                        let i = ((y * w + x) * 4) as usize;
                        [actual[i], actual[i + 1], actual[i + 2]]
                    })
                    .into();
                println!("BL1364 level={level} dark={dark} scale={scale} tint={tint:?} changed={changed} samples={samples:?}");
                if scale == 1.0 || scale == 2.0 {
                    save(
                        &format!("e{level}-{}-{scale}x", if dark { "dark" } else { "light" }),
                        &actual,
                        w,
                        h,
                    );
                }
            }
        }
    }
}
#[test]
fn bl1364_actual_system_dialog_e4_tail_tint_and_solid_mode_match_rendered_reference() {
    use system_dialog::{DialogPose, Interaction, Roles, Spec, Variant};
    let spec = Spec {
        variant: Variant::Confirmation,
        title: "Confirm action".into(),
        lines: vec!["A native system question.".into()],
        details: vec![],
        warning: String::new(),
        secondary: vec![],
        primary: "Continue".into(),
        cancel: "Cancel".into(),
        choices: vec![],
        destructive: false,
    };
    for dark in [true, false] {
        for scale in [1, 2] {
            let (w, h) = (1000 * scale, 800 * scale);
            let mut state = themed_state(w, h, scale, dark);
            let roles = Roles::for_state(&state);
            let l = system_dialog::layout(&spec, &state.output, 1.0);
            let pose = DialogPose {
                alpha: 1.0,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: 0.0,
            };
            let mut actual = [240, 244, 248, 255].repeat((w * h) as usize);
            let mut expected = actual.clone();
            let mut plain = actual.clone();
            let mut solid = roles;
            solid.shadows = false;
            system_dialog::draw(&mut plain, w, h, &l, &solid, Interaction::default(), pose);
            let r = l.panel;
            let reference = Box::leak(
                raw(4, dark)
                    .iter()
                    .map(|&(y, b, a)| (y * scale as f64, b * scale as f64, a))
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            );
            motion::draw_shadow(
                &mut expected,
                w,
                h,
                FRect {
                    x: r.0 as f64,
                    y: r.1 as f64,
                    w: r.2 as f64,
                    h: r.3 as f64,
                },
                ShadowStyle {
                    layers: reference,
                    radius: 16.0 * scale as f64,
                },
                roles.shadow_tint,
                1,
                1.0,
            );
            system_dialog::draw(&mut actual, w, h, &l, &roles, Interaction::default(), pose);
            let mut changed = 0;
            let mut tail = 0;
            for y in 0..h {
                for x in 0..w {
                    if x as i32 >= r.0
                        && (x as i32) < r.0 + r.2
                        && y as i32 >= r.1
                        && (y as i32) < r.1 + r.3
                    {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    assert_eq!(
                        &actual[i..i + 3],
                        &expected[i..i + 3],
                        "real dialog outside shadow at {x},{y}"
                    );
                    if actual[i..i + 3] != plain[i..i + 3] {
                        changed += 1;
                        if y as i32 > r.1 + r.3 + 36 * scale as i32 {
                            tail += 1;
                        }
                    }
                }
            }
            assert!(
                changed > 1000 && tail > 100,
                "e4 tail beyond the old 36px damage region is retained"
            );
            let bounds = system_dialog::paint_rect(&l);
            // BL2226: the e4 stack is a contact and an ambient layer (20 / 44), so its reach is shorter than the old 40 / 80
            let reach = crate::shell::shadow_reach(crate::shell::elevation_geometry(4), scale as u32);
            assert!(bounds.1 + bounds.3 >= r.1 + r.3 + reach);
            state.display_modes.reduced_transparency = true;
            let reduced = Roles::for_state(&state);
            assert!(!reduced.shadows);
            let mut reduced_pixels = [240, 244, 248, 255].repeat((w * h) as usize);
            system_dialog::draw(
                &mut reduced_pixels,
                w,
                h,
                &l,
                &reduced,
                Interaction::default(),
                pose,
            );
            assert_eq!(
                reduced_pixels, plain,
                "real reduced-transparency dialog removes every shadow pixel"
            );
            save(
                &format!("dialog-{}-{scale}x", if dark { "dark" } else { "light" }),
                &actual,
                w,
                h,
            );
        }
    }
}

#[test]
fn bl1364_actual_osd_e3_pixels_match_tokens_and_solid_mode_has_no_shadow() {
    for dark in [true, false] {
        for scale in [1, 2] {
            for alpha in [0.5, 1.0] {
                let (w, h) = (720 * scale, 440 * scale);
                let mut state = themed_state(w, h, scale, dark);
                let r = osd::pill_rect(w, scale);
                let base = [240, 244, 248, 255].repeat((w * h) as usize);
                let mut actual = base.clone();
                let mut expected = base.clone();
                let mut solid = base.clone();
                osd::draw_level_pill(
                    &mut actual,
                    w,
                    h,
                    scale,
                    &state,
                    osd::Glyph::Speaker {
                        waves: 1,
                        muted: false,
                    },
                    0.5,
                    "50%",
                    alpha,
                );
                let layers = Box::leak(
                    raw(3, dark)
                        .iter()
                        .map(|&(y, b, a)| (y * scale as f64, b * scale as f64, a))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
                motion::draw_shadow(
                    &mut expected,
                    w,
                    h,
                    FRect {
                        x: r.0 as f64,
                        y: r.1 as f64,
                        w: r.2 as f64,
                        h: r.3 as f64,
                    },
                    ShadowStyle {
                        layers,
                        radius: r.3 as f64 / 2.0,
                    },
                    SsdLook::for_state(&state).shadow_tint,
                    1,
                    alpha as f64,
                );
                state.display_modes.reduced_transparency = true;
                osd::draw_level_pill(
                    &mut solid,
                    w,
                    h,
                    scale,
                    &state,
                    osd::Glyph::Speaker {
                        waves: 1,
                        muted: false,
                    },
                    0.5,
                    "50%",
                    alpha,
                );
                let mut changed = 0;
                for y in 0..h {
                    for x in 0..w {
                        if x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3 {
                            continue;
                        }
                        let i = ((y * w + x) * 4) as usize;
                        assert_eq!(
                            &actual[i..i + 3],
                            &expected[i..i + 3],
                            "actual OSD e3 profile at {x},{y}"
                        );
                        assert_eq!(
                            &solid[i..i + 3],
                            &base[i..i + 3],
                            "solid mode must not cast a shadow"
                        );
                        changed += usize::from(actual[i..i + 3] != base[i..i + 3]);
                    }
                }
                assert!(changed > 1000);
                if alpha == 1.0 {
                    save(
                        &format!("osd-{}-{scale}x", if dark { "dark" } else { "light" }),
                        &actual,
                        w,
                        h,
                    );
                }
            }
        }
    }
}

#[test]
fn bl1364_borrowed_animation_layers_cache_by_values_and_repaint_changed_elevation() {
    let mut layers = raw(4, true).to_vec();
    let original = layers.clone();
    let make = |layers: &[(f64, f64, f64)]| {
        let mask = motion::shadow_mask(
            180,
            100,
            ShadowStyle {
                layers,
                radius: 16.0,
            },
            1,
        );
        let mut frame = [240, 244, 248, 255].repeat(480 * 360);
        motion::draw_shadow(
            &mut frame,
            480,
            360,
            FRect {
                x: 140.0,
                y: 100.0,
                w: 180.0,
                h: 100.0,
            },
            ShadowStyle {
                layers,
                radius: 16.0,
            },
            [12, 16, 22],
            1,
            1.0,
        );
        (mask, frame)
    };
    let (a, first) = make(&layers);
    let (same, again) = make(&layers.clone());
    assert!(
        std::sync::Arc::ptr_eq(&a, &same),
        "equal values reuse the cached mask even at another address"
    );
    assert!(first == again, "equivalent layer values render identically");
    for layer in &mut layers {
        layer.0 *= 0.75;
        layer.1 *= 0.75;
    }
    let (changed, second) = make(&layers);
    assert!(
        !std::sync::Arc::ptr_eq(&a, &changed),
        "same allocation with another scale must not retain a stale shadow"
    );
    assert!(
        first != second,
        "actual rendered elevation changes with the pose"
    );
    layers.copy_from_slice(&original);
    assert!(
        make(&layers).1 == first,
        "the original pose renders exactly again"
    );
}

#[test]
fn bl1364_actual_toolbar_menu_uses_e2_and_solid_mode_clears_its_shadow() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let (w, h) = (1000 * scale, 700 * scale);
            let mut state = themed_state(w, h, scale, dark);
            let id = crate::state::WindowId(1364);
            crate::windows::add_window(
                &mut state,
                id,
                "Fixture".into(),
                Rect {
                    x: 200,
                    y: 230,
                    width: 320,
                    height: 200,
                },
                "bl1364.fixture".into(),
            );
            let ws = state.windows.get_mut(&id).unwrap();
            ws.chrome = true;
            ws.toolbar = (0..12)
                .map(|i| sankasi_pane::toolbar::Action {
                    id: i,
                    label: format!("Action {i}"),
                    icon: String::new(),
                    enabled: true,
                })
                .collect();
            state.toolbar_menu = Some(id);
            let menu = toolbar_menu::layout(&state, id).expect("real overflowing toolbar menu");
            let r = menu.rect;
            let k = scale as f64;
            let physical = FRect {
                x: r.x as f64 * k,
                y: r.y as f64 * k,
                w: r.width as f64 * k,
                h: r.height as f64 * k,
            };
            let base = [240, 244, 248, 255].repeat((w * h) as usize);
            let mut actual = base.clone();
            let mut expected = base.clone();
            let mut solid = base.clone();
            toolbar_menu::draw(&mut actual, w, h, &state, scale);
            motion::draw_shadow(
                &mut expected,
                w,
                h,
                FRect {
                    x: r.x as f64,
                    y: r.y as f64,
                    w: r.width as f64,
                    h: r.height as f64,
                },
                ShadowStyle {
                    layers: raw(2, dark),
                    radius: 0.0,
                },
                SsdLook::for_state(&state).shadow_tint,
                scale,
                1.0,
            );
            state.display_modes.reduced_transparency = true;
            toolbar_menu::draw(&mut solid, w, h, &state, scale);
            let mut changed = 0;
            for y in 0..h {
                for x in 0..w {
                    if x as f64 >= physical.x
                        && (x as f64) < physical.x + physical.w
                        && y as f64 >= physical.y
                        && (y as f64) < physical.y + physical.h
                    {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    assert_eq!(
                        &actual[i..i + 3],
                        &expected[i..i + 3],
                        "real menu e2 at {x},{y}"
                    );
                    assert_eq!(
                        &solid[i..i + 3],
                        &base[i..i + 3],
                        "solid menu removes elevation"
                    );
                    changed += usize::from(actual[i..i + 3] != base[i..i + 3]);
                }
            }
            assert!(
                changed > 1000,
                "menu has actual e2 pixels around the perimeter"
            );
            save(
                &format!("menu-{}-{scale}x", if dark { "dark" } else { "light" }),
                &actual,
                w,
                h,
            );
        }
    }
}
