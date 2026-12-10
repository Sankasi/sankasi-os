//! BL5055 (loop18/cc-media-card): the Control Centre Now Playing card is a glass card
//! like the owner reference (docs/design/owner-reference/control-centre-liquid-glass.webp):
//! tinted fill with the material's directional rim light and a quiet edge, the album artwork
//! (or the music glyph on a tinted disc without it), title/artist text, and white circular
//! control discs with the accent play/pause. The card is hidden when no player is playing.
//! Render tests on the shipped draw path: `draw_cc_media_card`, the shared painter the live
//! Control Centre popup draw calls (`draw_popup` -> media row).

use crate::control_center as cc;
use crate::draw::{draw_cc_media_card, mask_rounded_blit};
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

fn render_card(title: &str, artist: &str, playing: bool, art: Option<std::path::PathBuf>) -> Pixmap {
    let theme = Theme::dark();
    let data = cc::CcData {
        title: title.into(),
        artist: artist.into(),
        playing,
        art,
        ..Default::default()
    };
    let lay = cc::layout(true);
    let (pw, ph) = ((cc::WIDTH * 2.0).ceil() as u32, (lay.height * 2.0).ceil() as u32);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = TextRenderer::new(13.0);
    draw_cc_media_card(&mut pm, &mut text, &theme, &data, lay.media.as_ref().unwrap(), None, 2.0);
    pm
}

#[test]
fn bl5055_no_player_no_media_card() {
    // Without a player the shipped layout has no media row at all: the card is hidden.
    let lay = cc::layout(false);
    assert!(lay.media.is_none(), "no player: no media row in the layout");
    assert!(cc::layout(true).media.is_some(), "a player gives the media row");
}

#[test]
fn bl5055_glass_card_with_title_and_white_discs() {
    let pm = render_card("Pacific Breeze", "The Meridians", true, None);
    let theme = Theme::dark();
    let lay = cc::layout(true);
    let m = lay.media.expect("a player gives a media row");
    let at = |x: f32, y: f32| {
        let p = pm.pixel((x * 2.0).round() as u32, (y * 2.0).round() as u32).unwrap().demultiply();
        [p.red(), p.green(), p.blue()]
    };
    // Glass card: the rim light paints white ink along the card's top edge; the quiet
    // edge ring paints fg ink at the bottom-left corner.
    // The rim light lightens the card's top edge above its interior fill: compare the
    // luminance of the topmost rows against rows just inside the card at the same x.
    let lum_at = |x: u32, py: u32| {
        let c = pm.pixel(x, py).unwrap().demultiply();
        (c.red() as u32 + c.green() as u32 + c.blue() as u32) / 3
    };
    let mut brighter = 0u32;
    for x in (m.x + 30.0) as u32..(m.x + m.w - 30.0) as u32 {
        let top = lum_at(x, (m.y * 2.0).round() as u32 + 1);
        let inner = lum_at(x, ((m.y + 30.0) * 2.0).round() as u32);
        if top > inner + 10 { brighter += 1; }
    }
    assert!(brighter > 100, "the rim light lifts the top edge above the fill ({brighter} columns)");
    // The quiet edge ring draws fg ink along the card's bottom edge: the bottom
    // border row differs from the card interior at the same x.
    let bx = (m.x + m.w / 2.0) as u32;
    let border = pm.pixel(bx, ((m.y + m.h - 1.0) * 2.0).round() as u32).unwrap().demultiply();
    let inner = pm.pixel(bx, ((m.y + m.h - 12.0) * 2.0).round() as u32).unwrap().demultiply();
    let diff: i32 = (border.red() as i32 - inner.red() as i32).abs()
        + (border.green() as i32 - inner.green() as i32).abs()
        + (border.blue() as i32 - inner.blue() as i32).abs();
    assert!(diff > 12, "the edge ring paints the card's border ({border:?} vs {inner:?})");
    // Title and artist ink inside the card's text band.
    let mut text_ink = 0u32;
    for y in ((m.y + 10.0) as u32 * 2)..((m.y + 54.0) as u32 * 2) {
        for x in ((m.x + 66.0) as u32 * 2)..((m.x + m.w - 140.0) as u32 * 2) {
            let c = pm.pixel(x, y).unwrap().demultiply();
            if [c.red(), c.green(), c.blue()] == theme.fg { text_ink += 1; }
        }
    }
    assert!(text_ink > 20, "title and artist text paints ({text_ink} px)");
    // White control discs: skip-back and skip-forward are white (BL5055), the
    // play/pause disc keeps the accent.
    for (i, b) in cc::media_buttons(&m).iter().enumerate() {
        let cy = b.y + b.h / 2.0;
        let mid = at(b.x + 4.0, cy);
        if i == 1 {
            let acc = theme.accent;
            let d = mid.iter().zip(acc.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>();
            assert!(d < 90, "play/pause disc is the accent ({mid:?} vs {acc:?})");
        } else {
            assert!(mid[0] > 235 && mid[1] > 235 && mid[2] > 235, "control disc {i} is white ({mid:?})");
        }
    }
}

#[test]
fn bl5055_album_artwork_renders_rounded() {
    // A real PNG on disk (the mpris:artUrl file:// path resolves to this): the artwork's
    // pixels paint in the art tile, and the rounded mask keeps its corners showing the
    // card's fill instead.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cover.png");
    let mut src = Pixmap::new(48, 48).unwrap();
    src.fill(tiny_skia::Color::from_rgba8(200, 90, 40, 255));
    src.save_png(&path).unwrap();
    let pm = render_card("Pacific Breeze", "The Meridians", true, Some(path));
    let lay = cc::layout(true);
    let m = lay.media.expect("a player gives a media row");
    let at = |x: f32, y: f32| {
        let p = pm.pixel((x * 2.0).round() as u32, (y * 2.0).round() as u32).unwrap().demultiply();
        [p.red(), p.green(), p.blue()]
    };
    let centre = at(m.x + 30.0, m.y + 30.0);
    let d = centre.iter().zip([200u8, 90, 40].iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>();
    assert!(d < 60, "the artwork paints in the art tile ({centre:?})");
    let corner = at(m.x + 11.0, m.y + 11.0);
    let d = corner.iter().zip([200u8, 90, 40].iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>();
    assert!(d > 60, "the artwork's corner is rounded away ({corner:?})");
}

#[test]
fn bl5055_mask_rounded_blit_clips_the_corners() {
    // The shared painter: an opaque square blitted with a radius keeps its interior and
    // drops its corners entirely.
    let mut dst = Pixmap::new(64, 64).unwrap();
    dst.fill(tiny_skia::Color::from_rgba8(10, 10, 10, 255));
    let mut src = Pixmap::new(32, 32).unwrap();
    src.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    mask_rounded_blit(&mut dst, &src, 16, 16, 8.0);
    let at = |x: u32, y: u32| {
        let p = dst.pixel(x, y).unwrap().demultiply();
        [p.red(), p.green(), p.blue()]
    };
    assert_eq!(at(32, 32), [255, 0, 0], "the interior paints");
    assert_eq!(at(16, 16), [10, 10, 10], "the corner stays the backdrop");
}
