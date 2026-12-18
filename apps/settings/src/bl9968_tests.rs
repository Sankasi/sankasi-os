//! BL9968 (VERIFY FAIL of BL9888 on PC5): the Desktop & Dock pane reads as macOS — each finding of the
//! verify has a test that checks the acceptance on the pixels the pane paints and the rows it registers:
//! (1) the card corners are the 10 px macOS ones; (2) the popup rows sit on the one row pitch as the
//! switch rows (no empty card under them); (3) the sliders are the thin-track white-knob ones; (4) the
//! popup capsule sits inside the card's inset, not on its right edge; (5) the "Show items" check marks are
//! anti-aliased. The cards stay solid (BL9956), which bl9888's own test keeps checking.
use crate::panels::hits::{self, Act};
use crate::pane_clicks::open;
use crate::state::SettingsState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The pane is drawn where the app draws it: 1280 x 1600 at 2x (the scale the double-scaled radius showed
/// on), content at (272, 16), 976 wide.
const X: i32 = 272;
const Y: i32 = 16;
const W: i32 = 976;
const SCALE: f32 = 2.0;
/// The card's side inset, as every row of the pane uses it.
const INSET: i32 = 12;

fn session(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl9968-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg/sankasi")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data"));
    dir
}

/// Draw the pane at 2x in dark and return the buffer.
fn draw2x(s: &SettingsState) -> Renderer {
    hits::clear();
    crate::panels::clear_card_regions();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(1280, 1600, SCALE);
    s.draw_active_panel(&mut buf, &theme, &mut font, X, Y, W as u32);
    buf
}

/// The card body's colour (dark).
fn body() -> [u8; 3] {
    sankasi_ui::material::Material::card(true).body
}

/// A logical pixel of the buffer.
fn px(buf: &Renderer, lx: i32, ly: i32) -> [u8; 3] {
    let (bw, bh) = buf.size_px();
    let (x, y) = (buf.px(lx), buf.px(ly));
    if x < 0 || y < 0 || x >= bw as i32 || y >= bh as i32 {
        return [0, 0, 0];
    }
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * bw as usize + x as usize])
}

/// (1) The card corners: the pane's first card carries the 10 px macOS corner. A point 4 px inside the
/// card's corner is inside a 10 px corner arc (its centre is 10 px in, and the point sits 8.5 px from it),
/// so the body shows there; at the old ~24–28 px corner the same point was page background. The corner
/// pixel itself stays the page's, and so does a point the arc leaves clear.
#[test]
fn bl9968_the_cards_have_the_10_px_macos_corner() {
    let dir = session("radius");
    let s = open("Desktop & Dock");
    let buf = draw2x(&s);
    let card = body();
    // the first card's top: the pane may draw a header above it, so find where the body starts in a
    // column away from the corners (the straight top edge)
    let mut cy = Y;
    while cy < Y + 400 && px(&buf, X + W / 2, cy) != card {
        cy += 1;
    }
    assert!(cy < Y + 400, "the first card's body is found below y={Y}");
    let page = px(&buf, X + W - 4, cy - 8);
    assert_eq!(px(&buf, X, cy), page, "the corner pixel itself is the page's, not the card's");
    assert_eq!(px(&buf, X + 4, cy + 4), card, "4 px inside the corner the 10 px card's body shows (a ~24 px corner cut this to the page's colour)");
    assert_eq!(px(&buf, X + 1, cy + 1), page, "the 10 px arc leaves the very corner clear");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (2) The row pitch: the three popup rows and the switch under them sit on the one pitch — four rows of
/// the standard row height, edge to edge, where the old code left ~100 px of empty card under the first two.
#[test]
fn bl9968_the_popup_rows_sit_on_the_one_row_pitch() {
    let dir = session("pitch");
    let s = open("Desktop & Dock");
    draw2x(&s);
    let row = |act: Act| {
        hits::all()
            .into_iter()
            .find(|h| match (&h.act, &act) {
                (Act::DockPopupOpen(k), Act::DockPopupOpen(k2)) => k == k2,
                (Act::DockToggle(k), Act::DockToggle(k2)) => k == k2,
                _ => false,
            })
            .map(|h| h.visual())
            .unwrap_or_else(|| panic!("{} is drawn", format!("{act:?}")))
    };
    let pitch = sankasi_toolkit::spacing::ROW as i32;
    let rows: Vec<(String, sankasi_toolkit::Rect)> = [
        ("position".to_string(), Act::DockPopupOpen("position")),
        ("minimized_animation".into(), Act::DockPopupOpen("minimized_animation")),
        ("titlebar_double_click".into(), Act::DockPopupOpen("titlebar_double_click")),
        ("minimize_into_app_icon".into(), Act::DockToggle("minimize_into_app_icon")),
    ]
    .into_iter()
    .map(|(name, act)| (name, row(act)))
    .collect();
    for w in rows.windows(2) {
        let (a, b) = (&w[0].1, &w[1].1);
        assert_eq!(b.y as i32 - a.y as i32, pitch, "the {} and {} rows keep the {pitch} px pitch: {:?}", w[0].0, w[1].0, rows);
        assert!(a.h as i32 <= pitch, "the {} row's band is the row height, not a slider's: {}", w[0].0, a.h);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// (3) The sliders: a thin track — the accent fill's vertical run is the 6 px track, not the old 20 px bar
/// — and a white knob.
#[test]
fn bl9968_the_sliders_have_a_thin_track_and_a_white_knob() {
    let dir = session("slider");
    let s = open("Desktop & Dock");
    let buf = draw2x(&s);
    let accent = Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let band = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::DockSlider { key: "size", .. }))
        .map(|h| h.visual())
        .unwrap_or_else(|| panic!("the Size slider is drawn: {}", hits::all().iter().map(|h| format!("{:?}", h.act)).collect::<Vec<_>>().join(", ")));
    let (x0, y0) = (band.x.floor() as i32, band.y.floor() as i32);
    let (x1, y1) = ((band.x + band.w).ceil() as i32, (band.y + band.h).ceil() as i32);
    // the longest vertical run of the accent colour in one column: the fill spans the track's height
    let mut longest = 0;
    let mut white = 0;
    for lx in x0..=x1 {
        let mut run = 0;
        for ly in y0..=y1 {
            let p = px(&buf, lx, ly);
            if p == accent {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
            if p == [255, 255, 255] {
                white += 1;
            }
        }
    }
    assert!(longest <= 9, "the track is thin: the accent fill runs {longest} px, not the old 20 px bar");
    assert!(white > 40, "the knob is white ({white} px of it)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (4) The popup chevrons: the capsule sits inside the card's inset — the 12 px band between the capsule's
/// right edge and the card's edge carries nothing but the card's body — and the capsule is drawn at the
/// value's inset. The old chevron was drawn on the card's right edge, outside the value's inset.
#[test]
fn bl9968_the_popup_capsule_sits_inside_the_cards_inset() {
    let dir = session("capsule");
    let s = open("Desktop & Dock");
    let buf = draw2x(&s);
    let hit = hits::all()
        .into_iter()
        .find(|h| h.act == Act::DockPopupOpen("position"))
        .map(|h| h.visual())
        .expect("the position row is drawn");
    let inner_right = X + W - INSET;
    let (y0, y1) = (hit.y.floor() as i32, (hit.y + hit.h).ceil() as i32);
    // the band between the inset and the card's edge: only the card's body may be there
    for lx in (inner_right + 1)..(X + W - 1) {
        for ly in y0..y1 {
            assert_eq!(px(&buf, lx, ly), body(), "the column x={lx} of the popup row carries the capsule's chevrons on the card's edge");
        }
    }
    // and the capsule itself is drawn at the inset: inside the row's right end there are pixels that are
    // neither the card's body nor the row's text (the capsule's face and its chevrons)
    let cap_w = sankasi_toolkit::controls::spec::popup_capsule_w();
    let cap_margin = sankasi_toolkit::controls::spec::popup_capsule_margin();
    let (cx0, cx1) = (inner_right - cap_margin - cap_w, inner_right - cap_margin);
    let mut drawn = 0;
    for lx in cx0..cx1 {
        for ly in y0..y1 {
            if px(&buf, lx, ly) != body() {
                drawn += 1;
            }
        }
    }
    assert!(drawn > 20, "the capsule is drawn inside the inset ({drawn} px of it)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (5) The "Show items" check marks: anti-aliased. The checked box carries a white check mark whose
/// anti-aliased edge blends the accent toward white — pixels that are neither the pure accent, nor pure
/// white, nor the dark body: the old check mark was 3x3-pixel blocks in a pure colour, with no such pixel.
#[test]
fn bl9968_the_show_items_check_marks_are_anti_aliased() {
    let dir = session("check");
    let s = open("Desktop & Dock");
    let buf = draw2x(&s);
    let accent = Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let hit = hits::all()
        .into_iter()
        .find(|h| h.act == Act::DockShowItem(true))
        .map(|h| h.visual())
        .expect("the On Desktop row is drawn");
    // the box: 20 px at the row's left (x + inset + 4), centred in the row
    let bx = X + INSET + 4;
    let by = hit.y.floor() as i32 + 4;
    let box_px = (0..20 * 20)
        .map(|i| px(&buf, bx + (i % 20), by + i / 20))
        .collect::<Vec<_>>();
    let accented = box_px.iter().filter(|p| **p == accent).count();
    assert!(accented > 100, "the checked box is filled with the accent ({accented} px of 400)");
    let blended = box_px
        .iter()
        .filter(|p| {
            **p != accent
                && **p != [255, 255, 255]
                && (0..3).all(|c| p[c] >= accent[c])
        })
        .count();
    assert!(blended > 10, "the check mark's edge is anti-aliased ({blended} blended px; a pure block has none)");
    let _ = std::fs::remove_dir_all(&dir);
}
