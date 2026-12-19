//! BL5609 (defect/04-bar-volume, review 2026-12-17-0606 item 7 and 2026-12-18-0247 (loop #115) — "Volume and output
//! devices"): the defects the reviews list on the shipped Sound menu, each checked on the pixels the bar paints:
//!
//! 1. "Percentage is absent from the heading" — the heading carries the level, as Control Centre's volume row does.
//! 2. "Technical device names truncate before their distinguishing details" / loop #115 "Device labels truncate
//!    identifying information" — the boilerplate is stripped so the name fits its row whole, bracketed profile intact.
//! 3. "White slider treatment differs from Control Centre and Settings" / loop #115 "The thick white slider lacks an
//!    obvious thumb... This third slider treatment weakens consistency" — the slider IS Control Centre's glass slider,
//!    the same shared function, checked pixel for pixel, with the white bead thumb the knobless capsule lacked.
//! 4. "Strong outer edging and text shadows reduce typographic clarity" / loop #115 "Bright perimeter and separators
//!    overstructure a small menu" — no glass shadow, the perimeter is the material's hairline only, and the two rules
//!    inside sit at the hairline's 8 %.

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

/// 3. The slider is the Control Centre's own glass slider — the very function `draw_cc_slider_bg` calls — over the same
/// panel gives the same pixels, in both themes and at both scales. The speaker stands beside it, so the track region is
/// the slider alone.
#[test]
fn bl5609_the_slider_is_control_centres_own_glass_slider() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            for level in [0u8, 37, 100] {
                let (got, lay) = render(&theme, level, false, scale);
                let (tx, ty, tw, th) = sm::track_rect(&lay);
                // the reference: the panel colour, then the Control Centre glass slider painter and nothing else
                let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
                let mut want = Pixmap::new(got.width(), got.height()).unwrap();
                want.fill(tiny_skia::Color::from_rgba8(body[0], body[1], body[2], 255));
                crate::draw::draw_cc_glass_slider(&mut want, tx, ty + th / 2.0, tw, level as f32 / 100.0, &theme, scale);
                assert_eq!(region(&got, tx, ty, tw, th, scale), region(&want, tx, ty, tw, th, scale),
                    "{theme:?} at {scale}x, {level} %: the Sound menu's slider is not Control Centre's glass slider");
                // the trough's own height: the shared 22 px, not the knobless capsule's 28
                assert_eq!(th, 22.0, "the shared Control Centre glass slider trough height");
            }
        }
    }
}

/// 3 (loop #115's own words): the slider has an OBVIOUS thumb — a white bead where the fill ends — in both themes and at
/// 0, 37 and 100 %, where the knobless white capsule "resembled a progress bar".
#[test]
fn bl5609_loop115_the_slider_has_an_obvious_thumb() {
    for theme in [Theme::dark(), Theme::light()] {
        for level in [0u8, 37, 100] {
            let (pm, lay) = render(&theme, level, false, 2.0);
            let (tx, ty, tw, th) = sm::track_rect(&lay);
            // the thumb: pure-white pixels (the bead) within the trough band
            let white = region(&pm, tx, ty, tw, th, 2.0)
                .iter()
                .filter(|p| p[0] == 255 && p[1] == 255 && p[2] == 255)
                .count();
            assert!(white > 100, "{theme:?} at {level} %: the thumb paints only {white} px — it is not obvious");
            // and it is not the whole bar: the trough stands right of the fill at 37 % (the old capsule was solid white)
            if level == 37 {
                let right = region(&pm, tx + tw * 0.8, ty, tw * 0.2, th, 2.0);
                let solid_white = right.iter().filter(|p| p[0] == 255 && p[1] == 255 && p[2] == 255).count();
                assert!(solid_white * 4 < right.len(), "{theme:?}: the right end is still a solid white slab");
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
/// 3 (loop #115's own words, second half): "Bright perimeter and separators overstructure a small menu" — the two rules
/// inside the menu sit at the material's own hairline level (8 % of the ink over the body), not the old 16 % band, and
/// still read as ink (they are not gone).
#[test]
fn bl5609_loop115_the_separators_are_a_hairline_quiet() {
    for theme in [Theme::dark(), Theme::light()] {
        let (pm, lay) = render(&theme, 60, false, 2.0);
        let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
        let fg = theme.token("text_primary").unwrap_or(theme.fg);
        for &s in &lay.seps {
            let y = s + (sm::SEP_H / 2.0).floor();
            let c = px(&pm, sm::W as f32 / 2.0, y + 0.5, 2.0);
            let got: [i32; 3] = [c[0] as i32, c[1] as i32, c[2] as i32];
            // the 8 % blend of the ink over the body, within AA rounding
            let want: [i32; 3] = std::array::from_fn(|k| (body[k] as f32 + (fg[k] as f32 - body[k] as f32) * 0.08).round() as i32);
            for k in 0..3 {
                assert!((got[k] - want[k]).abs() <= 6, "{theme:?}: the separator at y {y} is {got:?}, not the 8 % hairline blend {want:?}");
            }
            // and it is still ink: clearly off the body (the old 0.16 band was; 8 % of the ink must still show)
            let mut d = 0i32;
            for k in 0..3 {
                d = d.max((got[k] - body[k] as i32).abs());
            }
            assert!(d >= 4, "{theme:?}: the separator at y {y} vanished into the body (max delta {d})");
        }
        // the rule ends at the content inset: the panel's own padding strip beside it stays body colour
        let s = lay.seps[0] + (sm::SEP_H / 2.0).floor();
        assert_eq!(px(&pm, 4.0, s + 0.5, 2.0), [body[0], body[1], body[2], 255], "the rule no longer runs into the padding");
    }
}

/// 2 (loop #115's own words): "Device labels truncate identifying information" — with the controller boilerplate stripped
/// by `device_label`, the two names the capture showed now fit their row WHOLE, at the menu's real 13 pt metrics.
#[test]
fn bl5609_loop115_the_capture_names_fit_their_rows_whole() {
    use crate::audio_devices::Kind;
    let mut text = crate::text::TextRenderer::new(13.0);
    text.metrics = cosmic_text::Metrics::new(13.0, 16.0);
    let lay = sm::layout(2);
    let pw = sm::W as f32;
    let name_x = sm::PAD + 2.0 + sm::GLYPH + 8.0;
    let row_w = pw - name_x - sm::PAD - 26.0;
    let sinks = vec![
        crate::dbus::AudioSink { id: "1".into(), name: "Built-in Audio Digital Stereo (IEC958)".into(), kind: Kind::Speaker, is_default: true, ..Default::default() },
        crate::dbus::AudioSink { id: "2".into(), name: "TU106 High Definition Audio Controller Digital Stereo (HDMI)".into(), kind: Kind::Display, ..Default::default() },
    ];
    for (i, sink) in sinks.iter().enumerate() {
        let label = sm::device_label(sink, &sinks);
        let fitted = sm::fit_name(&label, row_w, &mut |s| text.measure_width(s));
        assert_eq!(fitted, label, "the {}th row's name was still elided: {fitted}", i);
        assert!(!fitted.contains('\u{2026}'), "the {}th row's name still ends in an ellipsis: {fitted}", i);
    }
    // and the shipped painter shows both names, distinct, in the rows' text bands
    let (pm, lay) = render_dark_two();
    let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, true).body;
    let bands: Vec<Vec<[u8; 4]>> = lay.devices.iter()
        .map(|r| region(&pm, name_x, r.top, row_w, r.h, 2.0))
        .collect();
    for (i, band) in bands.iter().enumerate() {
        let ink = band.iter().filter(|p| **p != [body[0], body[1], body[2], 255]).count();
        assert!(ink > 40, "{i}th row paints only {ink} px — its name is not there");
    }
    assert_ne!(bands[0], bands[1], "the two rows paint the same name");
}

/// The dark theme's panel over the two capture sinks, for the painter-level check above.
fn render_dark_two() -> (tiny_skia::Pixmap, sm::Layout) {
    use crate::audio_devices::Kind;
    let theme = Theme::dark();
    let lay = sm::layout(2);
    let s = vec![
        crate::dbus::AudioSink { id: "1".into(), name: "Built-in Audio Digital Stereo (IEC958)".into(), kind: Kind::Speaker, is_default: true, ..Default::default() },
        crate::dbus::AudioSink { id: "2".into(), name: "TU106 High Definition Audio Controller Digital Stereo (HDMI)".into(), kind: Kind::Display, ..Default::default() },
    ];
    let scale = 2.0f32;
    let mut pm = Pixmap::new((sm::W as f32 * scale) as u32, (lay.height as f32 * scale) as u32).unwrap();
    let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Popover, theme.dark).body;
    pm.fill(tiny_skia::Color::from_rgba8(body[0], body[1], body[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let p = SoundMenuPaint { lay: &lay, sinks: &s, level: 64, muted: false, typed: None, checking: false, pointer: None };
    paint_sound_menu(&mut pm, &mut text, &theme, &p, scale);
    (pm, lay)
}
