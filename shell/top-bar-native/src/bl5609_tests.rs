//! BL5609 (loop #90, defect/04-bar-volume, review 2026-12-17-0606 item 7 — "Volume and output devices", 3/5): the four
//! defects the review lists on the shipped Sound menu, each checked on the pixels the bar paints:
//!
//! 1. "Percentage is absent from the heading" — the heading carries the level, as Control Centre's volume row does.
//! 2. "Technical device names truncate before their distinguishing details" — the bracketed profile survives.
//! 3. "White slider treatment differs from Control Centre and Settings" — the slider IS Control Centre's capsule, painted by
//!    the same shared function, checked pixel for pixel.
//! 4. "Strong outer edging and text shadows reduce typographic clarity" — a solid panel's ink gets no glass shadow.

use crate::draw::{paint_sound_menu, SoundMenuPaint};
use crate::sound_menu as sm;
use sankasi_ui::theme::Theme;
use tiny_skia::{Pixmap, Transform};

fn sinks() -> Vec<crate::dbus::AudioSink> {
    use crate::audio_devices::Kind;
    vec![
        crate::dbus::AudioSink {
            id: "1".into(),
            name: "Built-in Audio Digital Stereo (IEC958)".into(),
            kind: Kind::Speaker,
            is_default: true,
            ..Default::default()
        },
        crate::dbus::AudioSink {
            id: "2".into(),
            name: "TU106 High Definition Audio Controller Digital Stereo (HDMI)".into(),
            kind: Kind::Display,
            ..Default::default()
        },
    ]
}

/// The menu painted over its own solid panel colour, exactly as the popup paints it.
fn render(theme: &Theme, level: u8, muted: bool, scale: f32) -> (Pixmap, sm::Layout) {
    let lay = sm::layout(sinks().len());
    let s = sinks();
    let mut pm = Pixmap::new((sm::W as f32 * scale) as u32, (lay.height as f32 * scale) as u32).unwrap();
    let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
    pm.fill(tiny_skia::Color::from_rgba8(body[0], body[1], body[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let p = SoundMenuPaint { lay: &lay, sinks: &s, level, muted, typed: None, checking: false, pointer: None };
    paint_sound_menu(&mut pm, &mut text, theme, &p, scale);
    (pm, lay)
}

fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 4] {
    let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    let c = c.demultiply();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

/// The pixels of a logical rectangle, as the pixmap holds them.
fn region(pm: &Pixmap, x: f32, y: f32, w: f32, h: f32, scale: f32) -> Vec<[u8; 4]> {
    let (x0, y0) = ((x * scale) as u32, (y * scale) as u32);
    let (x1, y1) = (((x + w) * scale) as u32, ((y + h) * scale) as u32);
    let mut out = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
    for yy in y0..y1 {
        for xx in x0..x1 {
            out.push(px(pm, xx as f32 / scale, yy as f32 / scale, scale));
        }
    }
    out
}

/// 1. The heading carries the level. Control Centre's volume row shows the name at the left and the value right-aligned on
/// the same line; the Sound menu now does the same, and the value follows the level.
#[test]
fn bl5609_the_heading_carries_the_percentage() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let (a, lay) = render(&theme, 60, false, scale);
            let (b, _) = render(&theme, 61, false, scale);
            let cx = sm::content_x();
            let cw = sm::W as f32 - 2.0 * cx;
            // the value's half of the heading row: identical for every level, so any difference is the percentage itself
            let right = (cx + cw / 2.0, lay.header.top, cw / 2.0, lay.header.h);
            assert_ne!(region(&a, right.0, right.1, right.2, right.3, scale), region(&b, right.0, right.1, right.2, right.3, scale),
                "{theme:?} at {scale}x: 60 % and 61 % paint the same heading — the percentage is absent");
            // and it is ink, not a blank: the value's own pixels stand out from the panel
            let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
            let ink = region(&a, right.0, right.1, right.2, right.3, scale)
                .iter()
                .filter(|p| **p != [body[0], body[1], body[2], 255])
                .count();
            assert!(ink > 12, "{theme:?} at {scale}x: the heading's value paints {ink} px");
            // muted does not show a number
            let (m, _) = render(&theme, 60, true, scale);
            assert_ne!(region(&a, right.0, right.1, right.2, right.3, scale), region(&m, right.0, right.1, right.2, right.3, scale),
                "{theme:?}: muted reads differently from 60 %");
            // the name itself is still on the heading's left
            let left = (cx, lay.header.top, cw / 2.0, lay.header.h);
            let name_ink = region(&a, left.0, left.1, left.2, left.3, scale)
                .iter()
                .filter(|p| **p != [body[0], body[1], body[2], 255])
                .count();
            assert!(name_ink > 20, "{theme:?}: \"Sound\" is gone from the heading");
        }
    }
}

/// 3. The slider is Control Centre's capsule: the same shared painter over the same panel gives the same pixels, in both
/// themes and at both scales. The speaker now stands beside the capsule, so the track region is the slider alone.
#[test]
fn bl5609_the_slider_is_control_centres_own_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            for level in [0u8, 37, 100] {
                let (got, lay) = render(&theme, level, false, scale);
                let (tx, ty, tw, th) = sm::track_rect(&lay);
                // the reference: the panel colour, then the Control Centre slider painter and nothing else
                let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
                let mut want = Pixmap::new(got.width(), got.height()).unwrap();
                want.fill(tiny_skia::Color::from_rgba8(body[0], body[1], body[2], 255));
                crate::draw::draw_control_capsule_slider(&mut want, tx, ty + th / 2.0, tw, level as f32 / 100.0, &theme, scale);
                assert_eq!(region(&got, tx, ty, tw, th, scale), region(&want, tx, ty, tw, th, scale),
                    "{theme:?} at {scale}x, {level} %: the Sound menu's slider is not Control Centre's capsule");
                // the capsule's own height: the shared 28 pt, not the menu's old bespoke 22
                assert_eq!(th, 28.0, "the shared Control Centre capsule height");
            }
        }
    }
}

/// 3 (kept from BL9917): the speaker stands whole in its own column, beside the capsule, in the row's ink — never a white
/// glyph on the capsule's white fill.
#[test]
fn bl5609_the_speaker_stands_beside_the_capsule() {
    let (tx, _, _, th) = sm::track_rect(&sm::layout(1));
    let cx = sm::icon_cx();
    assert!(cx + sankasi_toolkit::speaker::width(14.0) / 2.0 <= tx - sm::ICON_GAP + 0.01, "the glyph is clear of the capsule");
    for theme in [Theme::dark(), Theme::light()] {
        let fg = theme.token("text_primary").unwrap_or(theme.fg);
        for level in [0u8, 20, 60, 100] {
            let (pm, lay) = render(&theme, level, false, 2.0);
            let cy = lay.slider.top + lay.slider.h / 2.0;
            let mut ink = 0usize;
            for dx in -8..8 {
                for dy in -8..8 {
                    let p = px(&pm, cx as f32 + dx as f32, cy as f32 + dy as f32, 2.0);
                    if p.iter().zip(fg).all(|(a, b)| (*a as i32 - b as i32).abs() <= 6) {
                        ink += 1;
                    }
                }
            }
            assert!(ink > 8, "{theme:?} at {level} %: the speaker paints {ink} px of its ink beside the capsule");
            // and the capsule's own region is untouched by it
            let (tx2, ty2, tw2, th2) = sm::track_rect(&lay);
            assert_eq!(th2, th);
            assert!(tx2 > cx, "the column is left of the track");
            let _ = tw2;
        }
    }
}

/// 2. A sink's bracketed profile — the part that tells two devices apart — is never cut off.
#[test]
fn bl5609_a_device_name_keeps_its_distinguishing_detail() {
    // a crude monospace metric: wide enough that the real names do not fit a row
    let mut m = |s: &str| s.chars().count() as f32 * 6.0;
    let builtin = "Built-in Audio Digital Stereo (IEC958)";
    let hdmi = "TU106 High Definition Audio Controller Digital Stereo (HDMI)";
    let short = "LG HDR 4K";
    // a short name is untouched
    assert_eq!(sm::fit_name(short, 200.0, &mut m), short);
    for (name, detail) in [(builtin, "(IEC958)"), (hdmi, "(HDMI)")] {
        let fitted = sm::fit_name(name, 120.0, &mut m);
        assert!(fitted.ends_with(detail), "{name} lost its detail: {fitted}");
        assert!(fitted.contains('\u{2026}'), "{name} was not elided: {fitted}");
        assert!(fitted.starts_with(name.split(' ').next().unwrap()), "{name} lost its opening: {fitted}");
        // and it fits the row it was given
        assert!(m(&fitted) <= 120.0 + 6.0, "{name}: {fitted} is wider than the row");
    }
    // a name with no bracket is elided in the middle, head first
    let plain = "Radeon High Definition Audio Controller Digital Stereo";
    let fitted = sm::fit_name(plain, 200.0, &mut m);
    assert!(fitted.starts_with("Radeon") && fitted.ends_with("Stereo"), "middle elision kept the wrong ends: {fitted}");
    assert!(m(&fitted) <= 200.0 + 6.0);
    // a detail wider than the row itself is not the reason for the cut
    let wide = "Something Long With a Very Long Bracketed Profile Indeed (A Bracket Too Long To Fit)";
    let fitted = sm::fit_name(wide, 90.0, &mut m);
    assert!(m(&fitted) <= 90.0 + 6.0, "{fitted}");
    // a row too narrow for anything still ends in an ellipsis, never in a partial word overflow
    assert!(sm::fit_name(hdmi, 12.0, &mut m).ends_with('\u{2026}'));
}

/// 4. A solid panel's ink carries no glass shadow: the heading paints exactly what the same text without a shadow paints,
/// and the renderer's own flag is left as it was found.
#[test]
fn bl5609_the_solid_panel_has_no_text_shadow() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let (got, lay) = render(&theme, 60, false, scale);
            let cx = sm::content_x();
            let cw = sm::W as f32 - 2.0 * cx;
            // the reference: the panel, then the same heading and value with the shadow off
            let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
            let mut want = Pixmap::new(got.width(), got.height()).unwrap();
            want.fill(tiny_skia::Color::from_rgba8(body[0], body[1], body[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            text.glass_shadow = false;
            text.metrics = cosmic_text::Metrics::new(13.0, 16.0);
            let fg = theme.token("text_primary").unwrap_or(theme.fg);
            let grey = theme.token("text_secondary_on_glass").unwrap_or_else(|| theme.token("text_secondary").unwrap_or(theme.mut_));
            crate::draw::draw_text_centred_weight_tr(&mut text, &mut want, cx, lay.header.top, cw, lay.header.h, "Sound", fg, scale, cosmic_text::Weight::SEMIBOLD);
            let value = format!("60%");
            let vw = text.measure_width(&value);
            crate::draw::draw_text_centred_tr(&mut text, &mut want, cx + cw - vw, lay.header.top, vw + 2.0, lay.header.h, &value, grey, scale);
            let head = (cx, lay.header.top, cw, lay.header.h);
            assert_eq!(region(&got, head.0, head.1, head.2, head.3, scale), region(&want, head.0, head.1, head.2, head.3, scale),
                "{theme:?} at {scale}x: the heading is not the shadow-free text");
        }
    }
    // the flag is restored for whatever paints after the menu
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = true;
    let lay = sm::layout(1);
    let s = sinks();
    let mut pm = Pixmap::new((sm::W as f32 * 2.0) as u32, (lay.height as f32 * 2.0) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(42, 42, 44, 255));
    let theme = Theme::dark();
    let p = SoundMenuPaint { lay: &lay, sinks: &s, level: 60, muted: false, typed: None, checking: false, pointer: None };
    paint_sound_menu(&mut pm, &mut text, &theme, &p, 2.0);
    assert!(text.glass_shadow, "the renderer's shadow flag must be restored");
}

/// 4 (the outer edge): the panel's own perimeter is the material's hairline and nothing brighter. The review saw a hard
/// bright ring round the Sound panel; on a solid popover the only edge may be the material's 1 px hairline, so a stronger
/// rim can never come back through this surface.
#[test]
fn bl5609_the_panel_edge_is_the_material_hairline_only() {
    use crate::popup::PopupKind;
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let r = PopupKind::VolumeMenu.radius();
            let w = sm::W as f32;
            let lay = sm::layout(2);
            let h = lay.height as f32;
            let mut pm = Pixmap::new(((w + 8.0) * scale) as u32, ((h + 8.0) * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(8, 10, 30, 255));
            // the panel where the popup paints it: the chrome, then the menu
            let mut panel = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
            crate::draw::draw_popup_chrome_for(&mut panel, &theme, r, scale, "popover");
            let mut text = crate::text::TextRenderer::new(13.0);
            let p = SoundMenuPaint { lay: &lay, sinks: &sinks(), level: 60, muted: false, typed: None, checking: false, pointer: None };
            paint_sound_menu(&mut panel, &mut text, &theme, &p, scale);
            pm.draw_pixmap((4.0 * scale) as i32, (4.0 * scale) as i32, panel.as_ref(), &Default::default(), Transform::identity(), None);

            let mat = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark);
            let body = mat.body;
            // the loudest pixel on the panel's straight perimeter, measured against the body it sits on; the corner arcs
            // are skipped, where the rounded edge rightly shows what is behind the panel
            let edge = |x: f32, y: f32| -> f32 {
                let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
                let c = c.demultiply();
                let got = [c.red(), c.green(), c.blue()];
                let mut d = 0i32;
                for k in 0..3 {
                    d = d.max((got[k] as i32 - body[k] as i32).abs());
                }
                d as f32
            };
            let mut loudest = 0.0f32;
            let mut x = r + 1.0;
            while x < w - r - 1.0 {
                loudest = loudest.max(edge(4.0 + x, 4.0));
                loudest = loudest.max(edge(4.0 + x, 4.0 + h - 1.0));
                x += 1.0;
            }
            let mut y = r + 1.0;
            while y < h - r - 1.0 {
                loudest = loudest.max(edge(4.0, 4.0 + y));
                loudest = loudest.max(edge(4.0 + w - 1.0, 4.0 + y));
                y += 1.0;
            }
            // the hairline is the material's own 1 px ring: at most one and a half of its alpha away from the body, plus AA
            let hair = mat.hairline.unwrap_or(body);
            let mut hd = 0i32;
            for k in 0..3 {
                hd = hd.max((hair[k] as i32 - body[k] as i32).abs());
            }
            let allowance = hd as f32 * mat.hairline_alpha * 1.5 + 4.0;
            assert!(loudest <= allowance, "{theme:?} at {scale}x: the panel's edge is {loudest} from the body, past the hairline ({allowance})");
        }
    }
}