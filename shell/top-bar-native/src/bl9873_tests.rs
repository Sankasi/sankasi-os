//! BL9873 (owner/battery-icon-macos-fill): the battery of the macOS menu bar: solid from the left by the charge, one full shape at 100 %, the
//! bolt or plug cut out of it on AC, red below 20 %, no number inside. The shipped painter at 1x and 2x. (Supersedes BL9787's number inside.)
use crate::draw::{paint_battery_glyph, paint_labelled_battery, BATTERY_BODY, BATTERY_INK_W};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, Pixmap};

const PAD: f32 = 4.0;
/// (charging, on AC)
const POWER: [(bool, bool); 3] = [(false, false), (true, true), (false, true)];

fn glyph(theme: &Theme, percent: u8, (charging, ac): (bool, bool), scale: f32, under: Option<Color>) -> Pixmap {
    let (w, h) = (BATTERY_INK_W + 2.0 * PAD, 28.0);
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    if let Some(c) = under {
        pm.fill(c);
    }
    paint_battery_glyph(&mut pm, theme, false, 0.0, 0.0, w, h, charging, percent, ac, scale, 0.0);
    pm
}

/// The pixel at (x, y) logical px from the body's top left corner.
fn at(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 4] {
    let p = pm.pixel(((PAD + x) * scale) as u32, ((6.0 + y) * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn ink(theme: &Theme) -> [u8; 4] {
    let c = theme.token("text_primary").unwrap_or(theme.fg);
    [c[0], c[1], c[2], 255]
}

fn danger(theme: &Theme) -> [u8; 4] {
    let c = theme.token("danger").unwrap();
    [c[0], c[1], c[2], 255]
}

/// Ink in the middle of the body, where the bolt and the plug are, in px of area (a translucent pixel counts for its part).
fn middle(pm: &Pixmap, scale: f32) -> f32 {
    let px = (0..(10.0 * scale) as u32).flat_map(|y| (0..(9.0 * scale) as u32).map(move |x| (x, y)));
    px.map(|(x, y)| at(pm, 9.0 + (x as f32 + 0.5) / scale, 3.0 + (y as f32 + 0.5) / scale, scale)[3] as f32 / 255.0).sum::<f32>() / scale / scale
}
const MIDDLE: f32 = 90.0;

#[test]
fn bl9873_the_fill_is_solid_and_as_wide_as_the_charge() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (bw, s) = (BATTERY_BODY.0, crate::glyphs::bar_stroke_px(scale));
            for percent in [0u8, 5, 19, 20, 50, 80, 100] {
                let want = if percent < 20 { danger(&theme) } else { ink(&theme) };
                let row = |power, y: f32| -> Vec<[u8; 4]> {
                    let pm = glyph(&theme, percent, power, scale, None);
                    ((s.ceil() * scale) as u32..((bw - s.ceil()) * scale) as u32).map(|x| at(&pm, (x as f32 + 0.5) / scale, y, scale)).collect()
                };
                let inner = row((false, false), 8.0);
                let filled = inner.iter().take_while(|c| **c == want).count() as f32 / scale;
                let expected = ((bw - 2.0 * s) * percent as f32 / 100.0 - (s.ceil() - s)).clamp(0.0, bw - 2.0 * s.ceil());
                assert!((filled - expected).abs() <= 1.0, "{percent} % at {scale}x: {filled} px filled, {expected} expected");
                assert!(inner[(filled * scale) as usize..].iter().all(|c| c[3] == 0), "{percent} % at {scale}x: solid, then empty: no number, no blurred edge");
                // on AC the same, beside the bolt and the plug
                for power in [(true, true), (false, true)] {
                    let on_ac = row(power, 8.0);
                    for (i, (a, b)) in on_ac.iter().zip(&inner).enumerate() {
                        let x = s.ceil() + i as f32 / scale;
                        assert!(a == b || (8.5..=18.5).contains(&x), "{percent} % {power:?} at {scale}x, x {x}");
                    }
                }
            }
        }
    }
}

#[test]
fn bl9873_full_is_one_solid_shape_without_a_number() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = glyph(&theme, 100, (false, false), scale, None);
            let all = |xs: std::ops::Range<f32>, ys: std::ops::Range<f32>| {
                let px = ((ys.start * scale) as u32..(ys.end * scale) as u32).flat_map(move |y| ((xs.start * scale) as u32..(xs.end * scale) as u32).map(move |x| (x, y)));
                for (x, y) in px {
                    assert_eq!(at(&pm, (x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale, scale), ink(&theme), "({x}, {y}) at {scale}x");
                }
            };
            all(5.0..22.0, 0.0..16.0);
            all(0.0..27.0, 5.0..11.0);
            let empty = glyph(&theme, 0, (false, false), scale, None);
            assert_eq!(middle(&empty, scale), 0.0, "nothing is written inside");
        }
    }
}

/// The bar under the battery shows through the cut-out, and nothing stands beside the battery.
#[test]
fn bl9873_on_ac_the_bolt_and_the_plug_are_cut_out_of_the_fill() {
    let under = Color::from_rgba8(255, 0, 255, 255);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let right_end = |pm: &Pixmap| (0..pm.width()).rev().find(|&x| (0..pm.height()).any(|y| pm.pixel(x, y).unwrap().alpha() > 0)).unwrap();
            let whole = glyph(&theme, 100, (false, false), scale, None);
            assert_eq!(middle(&whole, scale), MIDDLE, "on battery: whole");
            for power in [(true, true), (false, true)] {
                let pm = glyph(&theme, 100, power, scale, None);
                let hole = MIDDLE - middle(&pm, scale);
                assert!((15.0..50.0).contains(&hole), "{power:?} at {scale}x: {hole} px cut out");
                assert_eq!(right_end(&pm), right_end(&whole), "nothing beside it");
                let pm = glyph(&theme, 100, power, scale, Some(under));
                assert!((0..20).any(|i| at(&pm, 9.0 + i as f32 / 2.0, 8.0, scale) == [255, 0, 255, 255]), "{power:?} at {scale}x: the bar shows through");
            }
        }
    }
}

/// Where the body is empty there is nothing to cut: the plug is drawn there, so a low battery on AC shows it too.
#[test]
fn bl9873_the_plug_is_seen_on_an_almost_empty_battery() {
    for theme in [Theme::dark(), Theme::light()] {
        for power in [(true, true), (false, true)] {
            let pm = glyph(&theme, 10, power, 2.0, None);
            let n = middle(&pm, 2.0);
            assert!((15.0..50.0).contains(&n), "{power:?}: {n} px of ink");
        }
    }
}

#[test]
fn bl9873_the_percentage_is_left_of_the_battery_and_off_by_default() {
    assert!(!crate::bar::battery_percent_shown());
    let theme = Theme::dark();
    for scale in [1.0_f32, 2.0] {
        let mut pm = Pixmap::new((90.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        paint_labelled_battery(&mut pm, &theme, false, 0.0, 0.0, 90.0, 28.0, false, 100, false, scale, 0.0);
        let cols: Vec<bool> = (0..pm.width()).map(|x| (0..pm.height()).any(|y| pm.pixel(x, y).unwrap().alpha() > 40)).collect();
        let (first, last) = (cols.iter().position(|c| *c).unwrap() as f32 / scale, cols.iter().rposition(|c| *c).unwrap() as f32 / scale);
        assert!(((first + last) / 2.0 - 45.0).abs() <= 1.5, "centred by ink at {scale}x: {first}..{last}");
        let battery = last + 1.0 / scale - BATTERY_INK_W;
        let gap = cols[..(battery * scale) as usize].iter().rev().take_while(|c| !**c).count() as f32 / scale;
        assert!((3.0..=7.0).contains(&gap), "{gap} px between the text and the battery at {scale}x");
        assert!(battery - first > 25.0, "the text is there");
    }
}

#[test]
fn bl9873_settings_turns_the_percentage_on() {
    use crate::state::battery_percent_in;
    assert!(!battery_percent_in("{}"));
    assert!(battery_percent_in(r#"{"show_date_in_bar": false, "show_battery_percentage": true}"#));
    assert!(!battery_percent_in(r#"{"show_battery_percentage": false}"#));
}

/// SANKASI_BL9873_SHEET=<file.png>: every state, dark bar above light, for a look.
#[test]
fn bl9873_sheet() {
    let Ok(path) = std::env::var("SANKASI_BL9873_SHEET") else { return };
    let mut sheet = Pixmap::new(7 * 90, 6 * 64).unwrap();
    for (t, (theme, bg)) in [(Theme::dark(), [38, 42, 50]), (Theme::light(), [226, 230, 236])].iter().enumerate() {
        for (p, power) in POWER.iter().enumerate() {
            for (i, percent) in [0u8, 10, 19, 20, 50, 80, 100].iter().enumerate() {
                let pm = glyph(theme, *percent, *power, 2.0, Some(Color::from_rgba8(bg[0], bg[1], bg[2], 255)));
                sheet.draw_pixmap(i as i32 * 90, (t * 3 + p) as i32 * 64, pm.as_ref(), &Default::default(), Default::default(), None);
            }
        }
    }
    sheet.save_png(path).unwrap();
}
