//! BL5290 (defect/10-files, loop #42 VERIFY FAIL): the owner's maximized-Files capture
//! scored 2/5 with four blank outlined mode pills, a sharp-rectangular address field,
//! excessive column spacing, a broad bright wash instead of a calmer glass content
//! layer, weak supporting columns, and a selection whose boundaries competed with the
//! row. These tests drive the shipped painters (toolbar::draw, ContentView::draw,
//! controls::draw_sidebar_selected_capsule, Sidebar::draw) and assert the pixels.
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn py_of(_theme: &Theme) -> u32 {
    ((crate::layout::toolbar_h() - 28).max(0) / 2) as u32
}

fn lum(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

fn at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::unpack(buf.pixels()[(y * w + x) as usize])
}

/// The four mode segments carry their labels: every segment's interior has text ink,
/// not a uniform fill (the BL9553 ring + interior re-fill used to paint over the text).
#[test]
fn bl5290_mode_segments_show_their_labels() {
    let theme = Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let width = 1400u32;
    let mut buf = Renderer::new(width, 40);
    let tb = crate::toolbar::Toolbar::new();
    tb.draw(&mut buf, &theme, &mut font, 0, 0, width, "/home", "");
    let l = crate::toolbar::layout(width);
    assert!(l.modes.1 > 0, "the modes pill is laid out at this width");
    let seg_w = l.modes.1 / 4;
    let surface = theme.token("surface").unwrap_or(theme.bg);
    for i in 0..4 {
        let sx = (l.modes.0 + i * seg_w) as u32;
        let mut ink = 0usize;
        for y in (py_of(&theme))..(py_of(&theme) + 24) {
            for x in (sx + 5)..(sx + seg_w as u32 - 5) {
                let c = at(&buf, x, y);
                let d_surf = c.iter().zip(surface.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                let d_white = c.iter().map(|a| (*a as i32 - 255).abs()).max().unwrap();
                if d_surf > 40 && d_white > 40 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 15, "segment {i} must show label ink, found {ink} pixels (blank pill?)");
    }
}

/// BL5290 (loop #42) wanted the location field rimmed like its neighbours; BL5290 (loop #92, review 2026-12-16-1915 item 9:
/// "toolbar controls have insufficient hierarchy, with nearly every action enclosed") removed the rim instead. What loop #42
/// was really after — the location reading clearly against the band — is asserted here on the solid toolbar band the loop-92
/// window paints: the breadcrumb ink holds 4.5:1 on it in both themes, and the band around the text is one flat colour.
#[test]
fn bl5290_location_field_rim_is_rounded() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let body = sankasi_ui::material::Material::window(dark).body;
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let width = 1400u32;
        let mut buf = Renderer::new(width, 40);
        buf.fill_rect(0, 0, width, 40, body);
        let tb = crate::toolbar::Toolbar::new();
        crate::layout::set_window_w(width);
        let w = width - crate::layout::sidebar_w();
        tb.draw(&mut buf, &theme, &mut font, 0, 0, w, "/home/user/Documents", "");
        let l = crate::toolbar::layout(w);
        let py = ((crate::layout::toolbar_h() - 28).max(0) / 2) as u32;
        let secondary = theme.token("secondary").unwrap_or(theme.mut_);
        for (ink_name, ink) in [("primary", theme.fg), ("secondary", secondary)] {
            let c = sankasi_ui::theme::contrast(ink, body);
            assert!(c >= 4.5, "BL5290 loop #92: {} theme, the breadcrumb {ink_name} ink {ink:?} on the solid band {body:?} is {c:.2}:1",
                if dark { "dark" } else { "light" });
        }
        // the band above the field's text row is one flat colour: no rim, no capsule
        let y = py.saturating_sub(2);
        let first = at(&buf, l.path.0 as u32 + 4, y);
        for x in (l.path.0 as u32 + 4)..(l.path.0 + l.path.1) as u32 - 4 {
            assert_eq!(at(&buf, x, y), first, "BL5290 loop #92: the band above the location text is not flat at x={x}");
        }
    }
}

/// BL5290 loop #96 (review 2026-12-16-2145 item 9: "Inset rectangular body ... fragment the enclosure",
/// re-derived from the loop #42 calm-glass pin): since loop #92 the window body is ONE solid surface of
/// the window material — the owner's rule of 15 Dec (BL9956) permits glass on the top bar and the app
/// sidebar only — so the list painter blends NO veil: the frame painted with the frosted flag on and off
/// is pixel-identical, and both filename and metadata ink hold >= 4.5:1 on the solid body.
#[test]
fn bl5290_dark_content_card_is_the_modeled_calm_glass() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("alpha.txt"), "a").unwrap();
    std::fs::write(d.path().join("beta.txt"), "b").unwrap();
    let mut w = crate::batch2_harness::Win::new(d.path());
    let theme = Theme::dark();
    let (bw, bh) = (400u32, 300u32);
    let body = sankasi_ui::material::Material::window(true).body;
    let entries = w.model.entries().to_vec();
    let paint = |frosted: bool| -> Vec<u32> {
        let mut buf = Renderer::new(bw, bh);
        for p in buf.pixels_mut().iter_mut() {
            *p = sankasi_toolkit::render::pack(body);
        }
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        // the shipped frosted path: main.rs sets this where the vibrancy regions are declared
        crate::view::set_view_frosted(frosted);
        w.content.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, bw, bh, &entries, "", d.path().to_str().unwrap(), None, None);
        crate::view::set_view_frosted(false);
        buf.pixels().to_vec()
    };
    let frosted = paint(true);
    let plain = paint(false);
    assert_eq!(frosted, plain,
        "BL5290 loop #96: the body is the one solid window surface — the frosted flag must not change a painted pixel (no veil card)");
    let meta = crate::view::secondary_text(&theme);
    let name = crate::view::primary_text(&theme);
    assert!(sankasi_ui::theme::contrast(meta, body) >= 4.5,
        "metadata ink {meta:?} on the solid body {body:?} = {:.2}", sankasi_ui::theme::contrast(meta, body));
    assert!(sankasi_ui::theme::contrast(name, body) >= 4.5,
        "filename ink {name:?} on the solid body {body:?} = {:.2}", sankasi_ui::theme::contrast(name, body));
}

/// The Name cell follows the folder's widest name, not 40 % of the pane: at 1920 px with
/// short names the Size column sits immediately after the content, not 480 px away.
#[test]
fn bl5290_name_column_follows_content_not_pane_width() {
    crate::view::set_name_need(140);
    let (name_x, size_x, _, _, _) = crate::view::list_columns_with(0, 1920, &[true, true, true, true], None);
    let name_w = size_x - name_x - crate::view::NAME_META_GAP;
    assert_eq!(name_w, crate::view::name_need(140), "Name cell is the content need");
    assert!(name_w <= 200, "short names must not leave a 480 px blank band, got {name_w}");
    // long names still reach the cap, and narrow panes keep the old flex bound
    crate::view::set_name_need(4000);
    let (nx2, sx2, _, _, _) = crate::view::list_columns_with(0, 1920, &[true, true, true, true], None);
    assert_eq!(sx2 - nx2 - crate::view::NAME_META_GAP, crate::view::NAME_CAP);
    let (nx3, sx3, _, _, _) = crate::view::list_columns_with(0, 300, &[true, true, true, true], None);
    assert!(sx3 - nx3 - crate::view::NAME_META_GAP <= 120, "narrow pane keeps the flex bound");
    crate::view::set_name_need(0);
}

/// The selection is ONE capsule: its rim is a 1 px ring, not a second fill over the
/// interior (the double fill washed the selected row and competed with its boundaries).
#[test]
fn bl5290_selection_capsule_rim_is_a_ring_not_a_second_fill() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(140, 60);
    let grey = [70u8, 70, 74];
    for p in buf.pixels_mut().iter_mut() {
        *p = sankasi_toolkit::render::pack(grey);
    }
    sankasi_toolkit::controls::draw_sidebar_selected_capsule(&mut buf, &theme, 10, 10, 100, 24);
    let fill = theme.token("selected").unwrap_or(theme.accent);
    let alpha = 0.18f32;
    let expect: [u8; 3] = [0, 1, 2].map(|k| (grey[k] as f32 * (1.0 - alpha) + fill[k] as f32 * alpha).round() as u8);
    let centre = at(&buf, 60, 22);
    for k in 0..3 {
        assert!((centre[k] as i32 - expect[k] as i32).abs() <= 3,
            "capsule interior {centre:?} must be the single body fill {expect:?}, not rim-washed");
    }
    // the ring itself is present at the inset edge
    let edge = at(&buf, 60, 11);
    assert!(edge != centre, "the 1 px rim ring draws at the capsule edge");
}

/// The sidebar is ONE surface: the review of 2026-12-16-0930 ("parallel vertical
/// strips, rectangular framing ... simplify the sidebar boundary") removed the card
/// drawn inside the sidebar (its top highlight, inner-shadow gradient and rim), so
/// nothing stacks a second rectangle's edges over the sidebar's own backing. BL5291
/// (loop #39) re-derived this test from "edge volume" to "no nested card edges".
#[test]
fn bl5290_sidebar_card_top_edge_has_depth() {
    let theme = Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let mut buf = Renderer::new(240, 400);
    let wall = [210u8, 200, 190];
    for p in buf.pixels_mut().iter_mut() {
        *p = sankasi_toolkit::render::pack(wall);
    }
    let sb = crate::sidebar::Sidebar::new();
    // the shipped vibrancy path (matte_sidebar_with_focus) draws frosted
    sb.draw_frosted(&mut buf, &theme, &mut font, &mut icons, 0, 240, None);
    // Above the first row (its capsule starts at y = 42) the sidebar's backing must be
    // untouched: no highlight row, no inner-shadow gradient, no card rim.
    let x = 200u32;
    let first = lum(at(&buf, x, 34));
    for y in 34..42u32 {
        assert!(
            lum(at(&buf, x, y)) == first,
            "the sidebar carries a nested card edge at y={y} ({} vs {first})",
            lum(at(&buf, x, y))
        );
    }
}
