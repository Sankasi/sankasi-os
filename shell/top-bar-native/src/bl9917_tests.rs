//! BL9917 (owner/tray-speaker-icon-broken): the bar and the Sound popover draw the toolkit's one speaker (its shape is tested there).
use crate::draw::{paint_sound_menu, paint_volume_button, SoundMenuPaint};
use sankasi_toolkit::speaker::{self, Speaker};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

const LEVELS: [(u8, bool); 5] = [(60, true), (0, false), (20, false), (45, false), (90, false)];

#[test]
fn bl9917_the_tray_draws_it_in_the_trays_ink_and_in_one_place() {
    for theme in [Theme::dark(), Theme::light()] {
        let ink = theme.token("text_primary").unwrap_or(theme.fg);
        for scale in [1.0_f32, 2.0] {
            for (level, muted) in LEVELS {
                let mut got = Pixmap::new((40.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                let mut want = got.clone();
                paint_volume_button(&theme, false, &mut got, 0.0, 0.0, 40.0, 28.0, level, muted, scale, 0.0);
                speaker::draw(&mut want, Speaker::of(level, muted), 20.0, 14.0, crate::glyphs::BAR_ICON_PX, ink, 1.0, scale);
                assert_eq!(got.data(), want.data(), "{level} % muted {muted} at {scale}x");
            }
        }
    }
}

/// In the popover the speaker stands whole beside the slider (BL5609 moved it out of the capsule's round end, where a white
/// glyph on a white fill had no surface to read against), at every level. SANKASI_BL9917_POPOVER=<file.png> keeps the five
/// headers for a look.
#[test]
fn bl9917_the_popover_slider_holds_the_whole_speaker() {
    let lay = crate::sound_menu::layout(1);
    let (tx, ty, tw, th) = crate::sound_menu::track_rect(&lay);
    let cx = crate::sound_menu::icon_cx();
    assert!(
        cx + speaker::width(14.0) / 2.0 <= tx - crate::sound_menu::ICON_GAP,
        "the whole glyph stands in its own column, clear of the capsule"
    );
    let sinks = vec![crate::dbus::AudioSink { id: "1".into(), name: "Speakers".into(), is_default: true, ..Default::default() }];
    let mut text = crate::text::TextRenderer::new(13.0);
    let (w, h, scale) = (300u32, (ty + th + 10.0) as u32, 2u32);
    let mut sheet = Pixmap::new(w * scale, 5 * h * scale).unwrap();
    let theme = Theme::dark();
    sheet.fill(tiny_skia::Color::from_rgba8(38, 42, 50, 255));
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for (i, (level, muted)) in LEVELS.into_iter().enumerate() {
        let mut pm = Pixmap::new(w * scale, 400 * scale).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(38, 42, 50, 255));
        let p = SoundMenuPaint { lay: &lay, sinks: &sinks, level, muted, typed: None, checking: false, pointer: None };
        paint_sound_menu(&mut pm, &mut text, &theme, &p, scale as f32);
        // the slider row from the speaker column to the capsule's end: the glyph in the row's ink, then the capsule
        let x0 = cx - speaker::width(14.0) / 2.0 - 2.0;
        let end = pm.clone_rect(tiny_skia::IntRect::from_xywh(
            (x0 * 2.0) as i32,
            (ty * 2.0) as i32,
            ((tx + tw - x0) * 2.0) as u32,
            (th * 2.0) as u32,
        ).unwrap()).unwrap();
        let light = end.pixels().iter().filter(|p| p.alpha() == 255 && p.red() > 150).count();
        assert!(light > 60, "{level} % muted {muted}: the speaker and capsule paint {light} px");
        assert!(!seen.contains(&end.data().to_vec()), "{level} % muted {muted} has its own picture");
        seen.push(end.data().to_vec());
        let top = pm.clone_rect(tiny_skia::IntRect::from_xywh(0, 0, w * scale, h * scale).unwrap()).unwrap();
        sheet.draw_pixmap(0, (i as u32 * h * scale) as i32, top.as_ref(), &Default::default(), Default::default(), None);
    }
    if let Ok(path) = std::env::var("SANKASI_BL9917_POPOVER") {
        sheet.save_png(path).unwrap();
    }
}
