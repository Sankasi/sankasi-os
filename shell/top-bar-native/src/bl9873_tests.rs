//! BL9873 (owner/battery-icon-macos-fill): the battery of the macOS menu bar carries its charge in a fill bar and nothing else —
//! no number inside, the bolt or the plug only on AC, red when low. BL10088 (design review 17 Dec: "battery icon is not matching Mac")
//! redrew the glyph as SF Symbols does — an outline, a gap and a fill bar instead of BL9873's solid pill with a knocked-out mark —
//! so these four tests keep BL9873's intents and measure BL10088's drawing. The shipped painter at 1x and 2x.
use crate::draw::{battery_inner, paint_battery_glyph, paint_labelled_battery, BATTERY_BODY, BATTERY_FILL_RADIUS, BATTERY_INK_W};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, Pixmap};

const PAD: f32 = 4.0;
/// (charging, on AC)
const POWER: [(bool, bool); 3] = [(false, false), (true, true), (false, true)];
/// The glyph's slot: the painter centres the body in the box it is given.
const SLOT_Y: f32 = (28.0 - BATTERY_BODY.1) / 2.0;

fn glyph(theme: &Theme, percent: u8, (charging, ac): (bool, bool), scale: f32, under: Option<Color>) -> Pixmap {
    let (w, h) = (BATTERY_INK_W + 2.0 * PAD, 28.0);
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    if let Some(c) = under {
        pm.fill(c);
    }
    paint_battery_glyph(&mut pm, theme, false, 0.0, 0.0, w, h, charging, percent, ac, scale, 0.0);
    pm
}

/// The pixel at (x, y) logical px from the body's top left corner, where the painter's integer blit puts it.
fn at(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 4] {
    let dx = (PAD * scale).round() as u32 + (x * scale) as u32;
    let dy = (SLOT_Y * scale).round() as u32 + (y * scale) as u32;
    let p = pm.pixel(dx, dy).unwrap();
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
    let px = (0..(9.0 * scale) as u32).flat_map(|y| (0..(9.0 * scale) as u32).map(move |x| (x, y)));
    px.map(|(x, y)| at(pm, 9.0 + (x as f32 + 0.5) / scale, 2.0 + (y as f32 + 0.5) / scale, scale)[3] as f32 / 255.0).sum::<f32>() / scale / scale
}

/// BL10088 replaced BL9873's solid pill, so the charge is a BAR: its width follows the charge and the gap between the
/// outline and the fill stays empty below a full one.
#[test]
fn bl9873_the_fill_is_a_bar_as_wide_as_the_charge() {
    let (ix, _, iw, ih) = battery_inner();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let want = |percent: u8| if percent <= crate::draw::BATTERY_LOW { danger(&theme) } else { ink(&theme) };
            for percent in [0u8, 5, 10, 11, 19, 50, 80, 100] {
                let pm = glyph(&theme, percent, (false, false), scale, None);
                // along the inner mid-row: how much of the inner width is filled
                let row = ((ix * scale) as u32..((ix + iw) * scale) as u32)
                    .map(|x| at(&pm, (x as f32) / scale, ih / 2.0, scale)).collect::<Vec<_>>();
                let filled = row.iter().take_while(|c| c[3] > 0).count() as f32 / scale;
                let expected = if percent == 0 { 0.0 } else { (iw * percent as f32 / 100.0).max(crate::draw::BATTERY_FILL_MIN_W.min(iw)) };
                assert!((filled - expected).abs() <= 1.5, "{percent} % at {scale}x: {filled} px filled, {expected} expected");
                // the colour of the fill: the bar's red at or below 10 %, its ink above
                if percent == 0 { continue; }
                let first = at(&pm, ix + 0.5, ih / 2.0, scale);
                let c = want(percent);
                assert!((0..3).all(|i| (first[i] as i32 - c[i] as i32).abs() <= 60), "{percent} % at {scale}x: {first:?} is not the {c:?} fill");
                // below a full charge the body is not a solid pill: the right end of the inner row is empty
                if percent < 100 {
                    let tail = at(&pm, ix + iw - 0.5, ih / 2.0, scale);
                    assert_eq!(tail[3], 0, "{percent} % at {scale}x: the body is a bar, not a solid pill");
                }
                // on AC the same bar, outside the mark the bolt or the plug is drawn over it
                for power in [(true, true), (false, true)] {
                    let on_ac = glyph(&theme, percent, power, scale, None);
                    for x in [ix + 0.5, ix + 2.5, ix + iw - 2.5] {
                        let (a, b) = (at(&on_ac, x, ih / 2.0, scale), at(&pm, x, ih / 2.0, scale));
                        assert!(a == b || (7.0..=15.0).contains(&x), "{percent} % {power:?} at {scale}x, x {x}");
                    }
                }
            }
        }
    }
}

/// At 100 % the fill bar is the whole inner rectangle — rounded by [`BATTERY_FILL_RADIUS`] — and there is no number inside.
#[test]
fn bl9873_full_is_the_whole_inner_rectangle_and_there_is_no_number() {
    let (ix, iy, iw, ih) = battery_inner();
    let r = BATTERY_FILL_RADIUS;
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = glyph(&theme, 100, (false, false), scale, None);
            let want = ink(&theme);
            // the fill's edges and its middle are the fill's colour
            for (x, y) in [(ix + r + 0.5, iy + r + 0.5), (ix + iw - r - 0.5, iy + ih - r - 0.5), (ix + iw / 2.0, iy + ih / 2.0)] {
                let c = at(&pm, x, y, scale);
                assert!((0..3).all(|i| (c[i] as i32 - want[i] as i32).abs() <= 60), "({x}, {y}) at {scale}x: {c:?}");
            }
            // the four corners of the fill's radius stay empty, and the fill covers the rest of the inner rectangle:
            // measured as area, which a rounded corner cannot fool
            let g = &pm;
            let area = (0..(ih * scale) as u32)
                .flat_map(|y| (0..(iw * scale) as u32).map(move |x| (at(g, ix + (x as f32 + 0.5) / scale, iy + (y as f32 + 0.5) / scale, scale)[3] > 128) as u32))
                .sum::<u32>() as f32 / (scale * scale);
            let expected = iw * ih - (4.0 - std::f32::consts::PI) * r * r;
            assert!((area - expected).abs() <= 1.5, "{scale}x: the fill covers {area:.1} px of the inner rectangle, {expected:.1} expected");
            // nothing is written inside an empty battery
            let empty = glyph(&theme, 0, (false, false), scale, None);
            let e = &empty;
            let inked = (0..(ih * scale) as u32)
                .flat_map(|y| (0..(iw * scale) as u32).map(move |x| at(e, ix + (x as f32 + 0.5) / scale, iy + (y as f32 + 0.5) / scale, scale)[3]))
                .map(|a| a as u32).sum::<u32>() as f32 / (scale * scale);
            assert!(inked < 4.0, "an empty battery writes {inked} px of ink inside");
        }
    }
}

/// BL10088: on AC the bolt (charging) or the plug is drawn OVER the fill, with a thin dark outline, instead of being cut
/// out of it — so the body keeps its outline and its gap in every state, and nothing is painted beside the glyph.
#[test]
fn bl10088_on_ac_the_bolt_and_the_plug_are_drawn_over_the_fill() {
    let (ix, _, iw, ih) = battery_inner();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let whole = glyph(&theme, 100, (false, false), scale, None);
            let right_end = |pm: &Pixmap| (0..pm.width()).rev().find(|&x| (0..pm.height()).any(|y| pm.pixel(x, y).unwrap().alpha() > 0)).unwrap();
            assert_eq!(right_end(&glyph(&theme, 100, (true, true), scale, None)), right_end(&whole), "nothing beside it");
            assert_eq!(right_end(&glyph(&theme, 100, (false, true), scale, None)), right_end(&whole), "nothing beside it");
            for power in [(true, true), (false, true)] {
                let pm = glyph(&theme, 100, power, scale, None);
                // the body's own outline and the fill behind it are still there under the mark
                let outline = at(&pm, 0.5, ih / 2.0, scale);
                assert!(outline[3] > 0, "{power:?} at {scale}x: the outline is intact");
                let fill = at(&pm, ix + 0.5, ih / 2.0, scale);
                assert!(fill[3] > 0, "{power:?} at {scale}x: the fill is intact under the mark");
                // and the mark itself is drawn: the middle differs from the same battery discharging
                let bare = glyph(&theme, 100, (false, false), scale, None);
                let differs = (0..(8.0 * scale) as u32).flat_map(|y| (0..(8.0 * scale) as u32).map(move |x| (x, y)))
                    .any(|(x, y)| at(&pm, 7.0 + (x as f32) / scale, 1.5 + (y as f32) / scale, scale) != at(&bare, 7.0 + (x as f32) / scale, 1.5 + (y as f32) / scale, scale));
                assert!(differs, "{power:?} at {scale}x: the mark is drawn over the fill");
            }
        }
    }
}

/// The plug is seen on an almost-empty battery too: it is drawn over the fill, not cut out of it.
#[test]
fn bl9873_the_plug_is_seen_on_an_almost_empty_battery() {
    for theme in [Theme::dark(), Theme::light()] {
        for power in [(true, true), (false, true)] {
            let pm = glyph(&theme, 10, power, 2.0, None);
            let n = middle(&pm, 2.0);
            assert!(n > 20.0, "{power:?}: {} px of ink in the body's middle", n);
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