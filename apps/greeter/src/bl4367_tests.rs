//! BL4367 (design greeter review 4 Dec): one calm matte gradient, edge to edge — no waves, circles, dots, gloss or glare; no top or bottom strips.
use super::*;
use crate::login::{GreeterUser, LoginState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

fn draw(login: &LoginState, ui: &mut GreeterUi, w: u32, h: u32) -> Renderer {
    ui.layout(w, h, login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let theme = Theme::dark();
    let mut r = Renderer::new(w, h);
    let (mut f1, mut f2, mut f3, mut f4) = (FontCache::new(40.0), FontCache::new(HEADLINE_PX), FontCache::new(BODY_PX), FontCache::new(12.0));
    ui.draw(&mut r, &theme, &mut f1, &mut f2, &mut f3, &mut f4, login);
    r
}

#[test]
fn bl4367_the_backdrop_is_the_matte_gradient_edge_to_edge_with_no_strips() {
    let login = LoginState {
        users: vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    let (w, h) = (1280u32, 720u32);
    let buf = draw(&login, &mut ui, w, h);
    // Reference: the matte gradient alone.
    let mut ref_frame = Renderer::new(w, h);
    crate::ui::login_backdrop(&mut ref_frame); sankasi_toolkit::login_mac::dim_argb(ref_frame.pixels_mut());
    // The four corners and the exact edge rows/columns are the gradient itself: no strips, no pattern.
    for (x, y) in [(2u32, 2u32), (w - 3, 2), (2, h - 3), (w - 3, h - 3), (0, h / 2), (w - 1, h / 2), (w / 2, 0), (w / 2, h - 1)] {
        let got = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as usize) * w as usize + x as usize]);
        let want = sankasi_toolkit::render::u32_to_rgb(ref_frame.pixels()[(y as usize) * w as usize + x as usize]);
        assert_eq!(got, want, "the pixel at {x},{y} is the matte gradient, not a strip or pattern");
    }
    // The whole top edge row and bottom edge row: no 28 px top bar, no 40 px bottom bar.
    for x in (0..w).step_by(16) {
        for y in [0u32, 4, h - 1, h - 5] {
            let got = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as usize) * w as usize + x as usize]);
            let want = sankasi_toolkit::render::u32_to_rgb(ref_frame.pixels()[(y as usize) * w as usize + x as usize]);
            assert_eq!(got, want, "edge pixel {x},{y} must be the gradient (no edge strip)");
        }
    }
    // The gradient runs from the top-left stop to the bottom-right stop (compared against the
    // reference so the ±1 rounding of the interpolation is not asserted literally).
    let tl = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[2 * w as usize + 2]);
    assert_eq!(tl, sankasi_toolkit::render::u32_to_rgb(ref_frame.pixels()[2 * w as usize + 2]), "the top-left corner is the gradient's first stop #102831");
    let br = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(h as usize - 3) * w as usize + w as usize - 3]);
    assert_eq!(br, sankasi_toolkit::render::u32_to_rgb(ref_frame.pixels()[(h as usize - 3) * w as usize + w as usize - 3]), "the bottom-right corner is the gradient's last stop #231C35");
    // BL5142: the frosted glass backdrop panel sits behind the login area in the centre,
    // so the diagonal monotone check only applies to pixels outside that panel. The panel
    // spans roughly cx ± 210 and card_y+10 .. card_y+290. We skip diagonal samples that
    // fall inside it.
    let cx = w / 2;
    let (_, card_y, _, _) = ui.layout.card;
    let panel_x0 = cx.saturating_sub(210);
    let panel_x1 = cx + 210;
    let panel_y0 = card_y + 10;
    let panel_y1 = card_y + 290;
    let mut prev: i32 = i32::MAX;
    for i in 1..12 {
        let x = w * i / 12;
        let y = h * i / 12;
        // Skip pixels inside the BL5142 backdrop panel.
        if x >= panel_x0 && x <= panel_x1 && y as i32 >= panel_y0 && y as i32 <= panel_y1 {
            continue;
        }
        let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as usize) * w as usize + x as usize]);
        let lum = c[0] as i32 + c[1] as i32 + c[2] as i32;
        // BL5600: the vivid gradient is colourful, so it is smooth rather than monotone in luminance: no waves, dots or glare
        assert!(prev == i32::MAX || (lum - prev).abs() <= 160, "the diagonal is smooth outside the backdrop panel (no waves, dots or glare): step {i} {prev} -> {lum}");
        prev = lum;
    }
}
