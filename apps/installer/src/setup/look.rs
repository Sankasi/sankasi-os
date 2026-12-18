//! BL10045: "Choose your look": three large cards, each with a small desktop in that look. The installer wears the one that is picked at once.
use super::*;

const CARD: (i32, i32) = (236, 236);
const THUMB: (i32, i32) = (212, 148);

/// A small desktop: the ribbon, the top bar and a window, light or dark.
fn desktop(dark: bool, scale: f32) -> Renderer {
    let (w, h) = THUMB;
    let mut b = Renderer::new_scaled_f(w as u32, h as u32, scale);
    let bytes: &[u8] = if dark { include_bytes!("../../assets/setup/backdrop-dark.png") } else { include_bytes!("../../assets/setup/backdrop-light.png") };
    let (pw, ph) = b.size_px();
    if let Some(px) = cover(bytes, pw, ph, 1.0) {
        b.pixels_mut().copy_from_slice(&px);
    }
    let (bar, win, side, ink, line) = if dark {
        ([0x22, 0x24, 0x2A], [0x1E, 0x1E, 0x20], [0x2A, 0x2A, 0x2D], [0xE8, 0xE8, 0xEC], [0x4A, 0x4A, 0x50])
    } else {
        ([0xF2, 0xF3, 0xF6], [0xFF, 0xFF, 0xFF], [0xEE, 0xEF, 0xF2], [0x3A, 0x3A, 0x3E], [0xD2, 0xD3, 0xD8])
    };
    b.fill_rect(0, 0, w as u32, 11, bar);
    for (i, c) in [[0x2F, 0x7B, 0xF6], [0xF2, 0x8C, 0x28], [0x33, 0xA8, 0x6B]].into_iter().enumerate() {
        aa_round_rect(&mut b, 6.0 + i as f32 * 10.0, 2.5, 6.0, 6.0, 1.8, c);
    }
    aa_round_rect(&mut b, w as f32 - 26.0, 4.0, 20.0, 3.0, 1.5, ink);
    // the window
    let (x, y, ww, wh) = (30.0, 30.0, 152.0, 98.0);
    sankasi_toolkit::controls::aa_round_rect_a(&mut b, x - 1.0, y + 2.0, ww + 2.0, wh + 2.0, 8.0, [0, 0, 0], 0.25);
    aa_round_rect(&mut b, x, y, ww, wh, 7.0, win);
    aa_round_rect(&mut b, x, y, 44.0, wh, 7.0, side);
    b.fill_rect(x as i32 + 37, y as i32, 7, wh as u32, side);
    for (i, c) in [[0xFF, 0x5F, 0x57], [0xFE, 0xBC, 0x2E], [0x28, 0xC8, 0x40]].into_iter().enumerate() {
        aa_circle(&mut b, x + 8.0 + i as f32 * 7.0, y + 8.0, 2.2, c);
    }
    for i in 0..5 {
        let sel = i == 1;
        if sel {
            aa_round_rect(&mut b, x + 4.0, y + 17.0 + i as f32 * 11.0, 36.0, 9.0, 2.5, [0x2F, 0x7B, 0xF6]);
        }
        aa_round_rect(&mut b, x + 8.0, y + 20.0 + i as f32 * 11.0, 24.0, 3.0, 1.5, if sel { [255, 255, 255] } else { line });
    }
    aa_round_rect(&mut b, x + 54.0, y + 9.0, 46.0, 4.5, 2.0, ink);
    for (i, w) in [84.0, 72.0, 88.0, 60.0].into_iter().enumerate() {
        aa_round_rect(&mut b, x + 54.0, y + 22.0 + i as f32 * 9.0, w, 3.0, 1.5, line);
    }
    for (i, c) in [[0x6A, 0xB0, 0xF5], [0xE5, 0x73, 0x9A], [0xF0, 0xB2, 0x4B]].into_iter().enumerate() {
        aa_round_rect(&mut b, x + 54.0 + i as f32 * 31.0, y + 62.0, 27.0, 26.0, 3.5, c);
    }
    b
}

/// The picture of a look; Auto is half of each.
fn thumb(buf: &mut Renderer, r: Rect, look: Look) {
    thread_local! {
        static SEEN: RefCell<HashMap<(u8, u32), (u32, u32, Vec<u8>)>> = RefCell::new(HashMap::new());
    }
    let k = buf.scale_f();
    SEEN.with(|c| {
        let mut c = c.borrow_mut();
        let p = c.entry((look as u8, k.to_bits())).or_insert_with(|| {
            let mut d = desktop(look == Look::Dark, k);
            let (w, h) = d.size_px();
            if look == Look::Auto {
                let night = desktop(true, k);
                for (i, p) in d.pixels_mut().iter_mut().enumerate() {
                    if i as u32 % w >= w / 2 {
                        *p = night.pixels()[i];
                    }
                }
            }
            (w, h, d.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect())
        });
        pages::picture_rgb(buf, r, p, 8.0);
    });
}

pub fn draw(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let gap = (r.2 - 3 * CARD.0) / 2;
    for (i, look) in Look::ALL.into_iter().enumerate() {
        let c = (r.0 + i as i32 * (CARD.0 + gap), r.1 + 16, CARD.0, CARD.1);
        let on = s.look == look;
        pages::choice_box(buf, t, c, on);
        thumb(buf, (c.0 + (CARD.0 - THUMB.0) / 2, c.1 + 12, THUMB.0, THUMB.1), look);
        let y = c.1 + 12 + THUMB.1 + 10;
        centred(buf, (c.0, y, c.2, 22), look.label(), 15.0, 600, t.fg);
        let about = match look {
            Look::Light => "Bright, all day",
            Look::Dark => "Easy on the eyes",
            Look::Auto => "Light by day, dark by night",
        };
        centred(buf, (c.0, y + 24, c.2, 18), about, 13.0, 400, secondary(t));
        if on {
            let (cx, cy) = (c.0 + c.2 - 24, y + 11);
            aa_circle(buf, cx as f32, cy as f32, 10.0, t.accent);
            icon(buf, icon_svg!("actions/check"), cx - 7, cy - 7, 14, t.token("on_accent").unwrap_or([255, 255, 255]));
        }
        interact::add_hit((c.0, c.1, c.2 as u32, c.3 as u32), Hit::Look(i as u8));
    }
}
