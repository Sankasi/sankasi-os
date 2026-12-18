//! BL10000 (files/body-not-solid-light-unreadable, P0) — the PC5 verify of BL9825 failed twice on Files
//! (builds 00f9b48 and be61ee3, private headless compositor on PC5's GPU): the list body showed the wallpaper in
//! light AND dark, in light the body carried dark smudged edges and a thin arc across the corners, the file icons
//! were nearly invisible, and the sidebar's drive sizes ("638 GB free", "251 GB used") and "Other Locations" read
//! white on near-white.
//!
//! The owner rule the row restates: a SOLID body — #ffffff light, #1e1e1e dark — with glass only on the top bar and
//! the sidebar. Two defects carried the failure, and each has a test here:
//!
//! 1. `draw_frame` filled the body rects only on the GLASS pass (`if glass && !theme.hc`), and with the central
//!    material API's window body (#f5f5f5 light). PC5's private headless compositor offers no vibrancy, so its frame
//!    took the NON-glass path, where the body was the theme's root token under BL5290's translucent depth gradient —
//!    the wallpaper-reads-through and the smudged edges. See [`bl10000_the_body_is_the_owner_token_in_every_path`].
//! 2. `Sidebar::frosted_surface` — the surface the rail's ink is tuned against — read the GLASS KEY, and the glass
//!    frame draws the window twice (once over black, once over white), so the rail's ink was a different colour in
//!    each pass. `vibrancy::premultiplied_from_black_white` then rendered that ink translucent: white on near-white in
//!    light. See [`bl10000_the_rail_paints_one_ink_in_both_glass_passes`].
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{contrast, Theme};

const W: u32 = 1200;
const H: u32 = 800;

/// The owner's solid body, the values the row names.
fn owner_body(dark: bool) -> [u8; 3] {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    sankasi_toolkit::solid::body_fill(&theme)
}

fn frame() -> (FileModel, Sidebar, Toolbar, crate::view::ContentView) {
    (FileModel::new(), Sidebar::new(), Toolbar::new(), crate::view::ContentView::new())
}

fn draw(theme: &Theme, buf: &mut Renderer) {
    let (model, sidebar, toolbar, content) = frame();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::draw_frame(buf, theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
}

/// The shipped ARGB frame: exactly what the window loop hands to `window.present_argb` (vibrancy::glass_argb's
/// black and white passes turned into premultiplied ARGB).
fn shipped_argb(theme: &Theme) -> Vec<u32> {
    let (model, sidebar, toolbar, content) = frame();
    let focus = crate::focusnav::FilesFocus::new();
    let mut black = Renderer::new(W, H);
    let mut white = Renderer::new(1, 1);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::glass_frame(&mut black, &mut white, theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content, &focus)
}

/// The one permitted glass region of the window: the sidebar rail.
fn rail_rect() -> (i32, i32, u32, u32) {
    crate::layout::sidebar_frost_rect(H)
}

fn inside_rail(x: u32, y: u32) -> bool {
    let (rx, ry, rw, rh) = rail_rect();
    x >= rx.max(0) as u32 && x < (rx + rw as i32).max(0) as u32 && y >= ry.max(0) as u32 && y < (ry + rh as i32).max(0) as u32
}

fn rgb(px: u32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(px)
}

/// The defect at the heart of the row: the body is the owner's solid token on EVERY path — the glass pass, the opaque
/// pass a host without vibrancy takes, and the toolbar band, the list body and the footer band alike — in both looks.
/// Before the fix the fill was gated on the glass pass and used the material API's #f5f5f5 light window body.
#[test]
fn bl10000_the_body_is_the_owner_token_in_every_path() {
    for dark in [true, false] {
        let look = if dark { "dark" } else { "light" };
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let body = owner_body(dark);
        assert_eq!(body, if dark { [0x1e, 0x1e, 0x1e] } else { [255, 255, 255] },
            "BL10000: the owner's body is #1e1e1e dark and #ffffff light (the values the row names)");

        // (a) the opaque path — a compositor that offers no vibrancy (PC5's private headless compositor)
        let mut buf = Renderer::new(W, H);
        draw(&theme, &mut buf);
        let px = |x: u32, y: u32| rgb(buf.pixels()[(y * W + x) as usize]);
        let sw = crate::layout::sidebar_w();
        for (where_, x, y) in [
            ("the toolbar band", W - 4, 4),
            ("the list body", W / 2, H / 2 - 100),
            ("the gutter beside the rail", sw, H / 2),
            ("the footer band", W - 4, H - 14),
        ] {
            assert_eq!(px(x, y), body, "BL10000 ({look}): {where_} at ({x},{y}) is not the owner's solid body on the opaque path");
        }

        // (b) the glass pass — the same body, so the frame's two passes agree and the body is opaque
        sankasi_toolkit::window_focus::set_glass_key(Some([0, 0, 0]));
        let mut black = Renderer::new(W, H);
        draw(&theme, &mut black);
        sankasi_toolkit::window_focus::set_glass_key(Some([255, 255, 255]));
        let mut white = Renderer::new(W, H);
        draw(&theme, &mut white);
        sankasi_toolkit::window_focus::set_glass_key(None);
        assert_eq!(rgb(black.pixels()[((H / 2 - 100) * W + W / 2) as usize]), body,
            "BL10000 ({look}): the body is not the owner's token on the glass pass (over black)");
        assert_eq!(rgb(white.pixels()[((H / 2 - 100) * W + W / 2) as usize]), body,
            "BL10000 ({look}): the body is not the owner's token on the glass pass (over white)");
    }
}

/// The flip side of the row's first sentence: NOT ONE pixel of the shipped frame outside the sidebar rail may transmit.
/// A premultiplied pixel with alpha < 255 shows the compositor's material — ultimately the wallpaper — through it.
#[test]
fn bl10000_the_shipped_frame_transmits_nothing_outside_the_rail() {
    for dark in [true, false] {
        let look = if dark { "dark" } else { "light" };
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let frame = shipped_argb(&theme);
        let mut leaks = 0u64;
        let mut first = Vec::new();
        for (i, &p) in frame.iter().enumerate() {
            let (x, y) = ((i as u32) % W, (i as u32) / W);
            if (p >> 24) != 255 && !inside_rail(x, y) {
                leaks += 1;
                if first.len() < 5 {
                    first.push((x, y, p >> 24));
                }
            }
        }
        assert_eq!(leaks, 0, "BL10000 ({look}): {leaks} body pixels transmit the wallpaper (first five (x, y, alpha): {first:?})");
    }
}

/// The defect behind "638 GB free / Other Locations white on near-white": the rail's paint must be the SAME in the
/// glass frame's black and white passes. The frame is premultiplied from those two renders
/// (`vibrancy::premultiplied_from_black_white`), so any pixel that differs between them comes out translucent — the
/// caption ink lost its opacity and its contrast that way.
#[test]
fn bl10000_the_rail_paints_one_ink_in_both_glass_passes() {
    for dark in [true, false] {
        let look = if dark { "dark" } else { "light" };
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let glass_theme = sankasi_toolkit::vibrancy::glass_theme(&theme);
        let rail_w = crate::layout::sidebar_w();
        let top = crate::layout::sidebar_top();
        let mut renders = Vec::new();
        for key in [[0u8, 0, 0], [255, 255, 255]] {
            // a neutral clear: the question is what the sidebar PAINTS, not the backdrop it sits on
            let mut buf = Renderer::new(rail_w, H);
            buf.clear([128, 128, 128]);
            sankasi_toolkit::window_focus::set_glass_key(Some(key));
            let mut font = FontCache::new(13.0);
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            Sidebar::new().draw_frosted(&mut buf, &glass_theme, &mut font, &mut icons, top, rail_w, None);
            sankasi_toolkit::window_focus::set_glass_key(None);
            renders.push(buf.pixels().to_vec());
        }
        let (black, white) = (&renders[0], &renders[1]);
        let mut differing = 0usize;
        let mut first = Vec::new();
        for (i, (&b, &w)) in black.iter().zip(white).enumerate() {
            if b != w {
                differing += 1;
                if first.len() < 5 {
                    first.push((i as u32 % rail_w, i as u32 / rail_w, format!("{b:08x}"), format!("{w:08x}")));
                }
            }
        }
        assert_eq!(differing, 0,
            "BL10000 ({look}): the rail paints {differing} pixels that differ between the glass frame's two passes (first five (x, y, over-black, over-white): {first:?}) — \
             their ink comes out translucent in the premultiplied frame");
    }
}

/// The readability half of the row in light: the ink that sat on the acrylic must read on the solid body it now sits
/// on, and the rail's caption ink must hold its contrast against the one surface it is tuned against.
#[test]
fn bl10000_the_ink_reads_on_the_solid_body_and_on_the_rail() {
    for dark in [true, false] {
        let look = if dark { "dark" } else { "light" };
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let body = owner_body(dark);
        let ink = crate::status_ink(&theme);
        let ratio = contrast(ink, body);
        assert!(ratio >= 4.5, "BL10000 ({look}): the footer ink {:?} holds only {ratio:.1}:1 on the solid body {:02x}{:02x}{:02x}",
            ink, body[0], body[1], body[2]);
        // and it points the right way: dark ink on the white body, light ink on the charcoal one
        let luma = |c: [u8; 3]| 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
        if dark {
            assert!(luma(ink) > luma(body), "BL10000 (dark): the footer ink must be lighter than the #1e1e1e body");
        } else {
            assert!(luma(ink) < luma(body), "BL10000 (light): the footer ink must be DARKER than the #ffffff body — \
             tuning it against the acrylic's [247, 248, 249] made it white on white");
        }

        // the rail's caption ink: one surface per look, and the muted/caption tokens tuned to 8:1 against it
        let surface = Sidebar::frosted_surface(&theme);
        assert!(contrast(sankasi_ui::theme::tune_contrast(theme.token("mut").unwrap_or(theme.mut_), surface, 8.0), surface) >= 7.9,
            "BL10000 ({look}): the rail's caption ink holds its contrast against the one tuning surface {:02x}{:02x}{:02x}",
            surface[0], surface[1], surface[2]);
    }
}