//! BL5290 (loop #92, screen review 2026-12-16-1915, `10-files.png` "Maximized Files Home list" 2/5 and
//! `10-files-sidebar.png` 2/5). The review's four Files findings:
//!
//! 1. "Toolbar, list body and footer transmit blue, purple and orange wallpaper. Only sidebar glass is permitted."
//! 2. "Rounded inset list, sidebar bands and bottom framing fragment what should be one unified window."
//! 3. "Toolbar controls have insufficient hierarchy, with nearly every action enclosed."
//! 4. "Multiple vertical strips, a dark inner rectangle and inset list corners weaken alignment and enclosure clarity."
//!
//! The owner's rule of 15 Dec (BL9956) governs: glass on the top bar and the app sidebars only, everything else a solid
//! theme material. These tests drive the SHIPPED frame (`glass_frame` → `draw_frame`, the two-pass black/white glass draw
//! turned into premultiplied ARGB by the compositor path) and the rects the shipped path registers, and assert the pixels:
//! the toolbar band, the list body and the footer band are one opaque surface of the window material, and the sidebar rail
//! is the window's only frost.
use super::*;

/// The glass frame Files presents at (w, h), as premultiplied ARGB, plus the two raw passes.
fn frame_of(theme: &Theme, w: u32, h: u32) -> (Vec<u32>, u32) {
    crate::layout::reset_sidebar_w();
    let mut black = Renderer::new(w, h);
    let mut white = Renderer::new(w, h);
    let mut model = FileModel::new();
    model.load_home();
    let frame = glass_frame(
        &mut black,
        &mut white,
        theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &model,
        &Sidebar::new(),
        &crate::toolbar::Toolbar::new(),
        &crate::view::ContentView::new(),
        &crate::focusnav::FilesFocus::new(),
    );
    let _ = (&mut black, &mut white);
    (frame, w)
}

/// The toolbar's control box: the 28 px controls centred in the band (dims_for_height, whose fields are private to
/// toolbar.rs).
fn control_box() -> (usize, usize) {
    let h = crate::layout::toolbar_h();
    (((h - 28).max(0) / 2) as usize, 28usize)
}

fn alpha(p: u32) -> u32 {
    (p >> 24) & 0xff
}

fn rgb(p: u32) -> [u8; 3] {
    [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
}

/// Finding 1: the window declares exactly ONE vibrancy region — the sidebar rail — so no toolbar, body or footer pixel can
/// ask the compositor for a blurred wallpaper.
#[test]
fn bl5290_loop92_only_the_sidebar_rail_is_frosted() {
    crate::layout::reset_sidebar_w();
    for h in [480u32, 800, 1080, 2160] {
        let regions = crate::vibrancy_regions(h);
        assert_eq!(regions.len(), 1, "at {h} px the window declares {} vibrancy regions, the rail is the only one", regions.len());
        let (x, y, w, hh, material) = regions[0];
        assert_eq!(material, sankasi_toolkit::vibrancy::MATERIAL_SIDEBAR, "the one region is the sidebar material");
        let (fx, fy, fw, fh) = crate::layout::sidebar_frost_rect(h);
        assert_eq!((x, y, w, hh), (fx, fy, fw, fh), "the region is exactly the rail rect");
        assert_eq!(y as u32 + hh, h, "the rail runs to the window's bottom edge");
        assert_eq!(x, 0, "the rail is flush to the window's left edge");
    }
}

/// Findings 1 and 2: in the frame the compositor actually presents, EVERY pixel outside the sidebar rail is opaque — the
/// toolbar band, the list body and the footer band cannot transmit the wallpaper anywhere, at any row or column — and the
/// reading surface is one colour: the solid window material, with the rows' own ink on top of it.
#[test]
fn bl5290_loop92_toolbar_body_and_footer_are_one_solid_surface() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let (w, h) = (1280u32, 800u32);
        let (frame, fw) = frame_of(&theme, w, h);
        // BL10000 (files/body-not-solid-light-unreadable, P0): the body is the owner's solid Appearance token
        // (#1e1e1e dark, #ffffff light) in every path, not the material API's #f5f5f5 light window body.
        let body = crate::view::body_fill(&theme);
        let (rx, ry, rw, rh) = crate::layout::sidebar_frost_rect(h);
        let (rx, ry, rw, rh) = (rx as u32, ry as u32, rw, rh);
        let mut transparent = 0usize;
        let mut on_body = 0usize;
        let mut checked = 0usize;
        for y in 0..h {
            for x in 0..w {
                let in_rail = x >= rx && x < rx + rw && y >= ry && y < ry + rh;
                let p = frame[(y * fw + x) as usize];
                checked += 1;
                if !in_rail {
                    if alpha(p) != 255 {
                        transparent += 1;
                        if transparent < 4 {
                            panic!("{} theme at ({x},{y}): the content surface transmits the wallpaper (alpha {})",
                                if dark { "dark" } else { "light" }, alpha(p));
                        }
                    }
                    if rgb(p) == body {
                        on_body += 1;
                    }
                }
            }
        }
        assert_eq!(transparent, 0, "{} theme: {transparent} of {checked} pixels outside the rail are translucent",
            if dark { "dark" } else { "light" });
        // one surface: the material's own colour is the reading surface everywhere but under the rows' ink
        let outside = checked as f64 - (rw * rh) as f64;
        assert!(on_body as f64 > 0.6 * outside,
            "{} theme: only {:.0}% of the window outside the rail is the solid window material {body:?} — the surface is banded",
            if dark { "dark" } else { "light" }, 100.0 * on_body as f64 / outside);
    }
}

/// Finding 1, measured the way the capture reads it: over the worst wallpapers the compositor shows, the content surface
/// cannot change at all — it is opaque, so the wallpaper never reaches it.
#[test]
fn bl5290_loop92_the_content_surface_does_not_change_with_the_wallpaper() {
    const WALLPAPERS: [[f32; 3]; 4] = [[255.0, 255.0, 255.0], [0.0, 0.0, 255.0], [150.0, 60.0, 255.0], [255.0, 120.0, 40.0]];
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let (w, h) = (1280u32, 800u32);
        let (frame, fw) = frame_of(&theme, w, h);
        // BL10000 (files/body-not-solid-light-unreadable, P0): the body is the owner's solid Appearance token
        // (#1e1e1e dark, #ffffff light) in every path, not the material API's #f5f5f5 light window body.
        let body = crate::view::body_fill(&theme);
        for &wall in &WALLPAPERS {
            // the compositor blends the presented ARGB over the (blurred) wallpaper: with alpha 255 the result is the pixel
            for (name, x, y) in [("toolbar", 900u32, 10u32), ("body", 900, 400), ("footer", 900, h - 14)] {
                let p = frame[(y * fw + x) as usize];
                let a = alpha(p) as f32 / 255.0;
                let seen = [0f32; 3].map(|_| 0.0);
                let _ = seen;
                let ch = |s: u32| ((p >> s) & 0xff) as f32;
                let shown = [ch(16) + wall[0] * (1.0 - a), ch(8) + wall[1] * (1.0 - a), ch(0) + wall[2] * (1.0 - a)];
                assert!(a == 1.0, "{} theme, the {name} surface at ({x},{y}) is transparent (alpha {}): the wallpaper {wall:?} shows through",
                    if dark { "dark" } else { "light" }, alpha(p));
                for k in 0..3 {
                    assert!((shown[k] - body[k] as f32).abs() <= 1.0,
                        "{} theme, {name} over {wall:?} shows {shown:?}, not the window material {body:?}", if dark { "dark" } else { "light" });
                }
            }
        }
    }
}

/// Finding 2 and 4: the sidebar rail is the window's one glass surface, and it is the WHOLE rail — no inset card inside it,
/// so there is no "dark inner rectangle" and no second vertical strip. The rail is translucent; the band above it and the
/// body beside it are not.
#[test]
fn bl5290_loop92_the_rail_is_the_whole_rail_and_it_is_glass() {
    let theme = Theme::dark();
    let (w, h) = (1280u32, 800u32);
    let (frame, fw) = frame_of(&theme, w, h);
    let (rx, ry, rw, rh) = crate::layout::sidebar_frost_rect(h);
    // inside the rail, below its rows: the compositor's frost, so the pixel is NOT opaque
    let mut translucent = 0usize;
    for y in ((ry as u32) + 40)..(ry as u32 + rh - 8) {
        for x in (rx as u32 + 8)..(rx as u32 + rw - 8) {
            if alpha(frame[(y * fw + x) as usize]) < 255 {
                translucent += 1;
            }
        }
    }
    let area = (rw - 16) * (rh - 48);
    assert!(translucent as f64 > 0.5 * area as f64,
        "the rail must be the compositor's frost: only {translucent} of {area} rail pixels are translucent");
    // the toolbar band above the rail and the body beside it are solid
    assert_eq!(alpha(frame[(10 * fw + (rw + 40)) as usize]), 255, "the body beside the rail is solid");
    // the rail's own edge is the window edge: nothing left of it
    assert_eq!(rx, 0, "the rail is flush left");
    assert_eq!(ry as u32 + rh, h, "the rail runs to the window's bottom edge");
    // and there is no inset: the rail's frost rect is not smaller than the rail it covers
    assert_eq!(rw, crate::layout::sidebar_w(), "the frost covers the whole rail width, not an inset card");
}

/// Finding 3: the toolbar's hierarchy. Of the controls the toolbar lays out, exactly the two enclosures (the search field and
/// the view-mode pill) carry a shape of their own; the nav buttons, the sort control, New folder, Columns and the overflow
/// button are bare on the band at rest and only mark themselves on hover and press.
#[test]
fn bl5290_loop92_the_toolbar_encloses_two_controls_not_every_action() {
    let theme = Theme::dark();
    crate::layout::set_window_w(1280);
    let width = 1280 - crate::layout::sidebar_w();
    let h = crate::layout::toolbar_h();
    let mut buf = Renderer::new(1280, h as u32);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
    let mut font = FontCache::new(13.0);
    let tb = crate::toolbar::Toolbar::new();
    tb.draw_in_row(&mut buf, &theme, &mut font, 0, 0, width, "/home/user", "",
        crate::toolbar::NavState::all_enabled(), false, false, "Name", h, false);
    let l = tb.control_layout(width);
    let (pw, _ph) = buf.size_px();
    let (top, th) = control_box();
    let row = top * pw as usize;
    let enclosed = |r: (i32, i32)| r.1 > 0 && buf.pixels()[row + (r.0 + r.1 / 2) as usize] != bg_u32;
    for (name, r) in [("back", l.back), ("forward", l.forward), ("up", l.up), ("sort", l.sort),
        ("new folder", l.new_folder), ("columns", l.columns)] {
        assert!(!enclosed(r), "BL5290 loop #92: {name} must not carry an enclosure of its own at rest");
    }
    assert!(enclosed(l.search), "BL5290 loop #92: the search field keeps its enclosure");
    if l.modes.1 > 0 {
        assert!(enclosed(l.modes), "BL5290 loop #92: the view-mode pill keeps its enclosure");
    }
}

/// Finding 3, the other half: a bare control is still a control. With the pointer over the back button the shipped toolbar
/// path paints the control fill there, so the de-enclosed target never disappears.
#[test]
fn bl5290_loop92_a_bare_control_still_marks_itself_on_hover_and_press() {
    use sankasi_toolkit::window::WindowEvent;
    let theme = Theme::dark();
    crate::layout::set_window_w(1280);
    let width = 1280 - crate::layout::sidebar_w();
    let h = crate::layout::toolbar_h();
    let mut font = FontCache::new(13.0);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
    let mut draw = |pointer: Option<(f64, f64)>| {
        let mut buf = Renderer::new(1280, h as u32);
        buf.clear(bg);
        if let Some((x, y)) = pointer {
            buf.press.event(&WindowEvent::PointerMotion { x, y });
            buf.press.event(&WindowEvent::PointerButton { button: 0x110, pressed: true });
        }
        let tb = crate::toolbar::Toolbar::new();
        let l = tb.control_layout(width);
        tb.draw_in_row(&mut buf, &theme, &mut font, 0, 0, width, "/home/user", "",
            crate::toolbar::NavState::all_enabled(), false, false, "Name", h, false);
        (buf, l)
    };
    let (rest, l) = draw(None);
    let (top, th) = control_box();
    let r = l.back;
    let cx = (r.0 + r.1 / 2) as f64;
    let cy = (top + th as usize / 2) as f64;
    let (held, _) = draw(Some((cx, cy)));
    let (pw, _ph) = rest.size_px();
    let y0 = top;
    let y1 = top + th as usize;
    let x0 = r.0.max(0) as usize;
    let x1 = (r.0 + r.1) as usize;
    let mut lit = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * pw as usize + x;
            if rest.pixels()[i] == bg_u32 && held.pixels()[i] != bg_u32 {
                lit += 1;
            }
        }
    }
    assert!(lit > 40, "BL5290 loop #92: the bare back button must light its target under the pointer (lit {lit})");
}
