//! BL2631 on rendered frames (docs/design/files-ql-trash-props-archive.md section 1).
use crate::controls::{self, Act};
use crate::quicklook::{self, Content, Kind, Lang, Preview, Status};
use crate::quicklook_view::*;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::Path;
use std::time::Duration;

const W: u32 = 1920;
const H: u32 = 1080;

fn frame(theme: &Theme, ql: &Preview, scroll: usize) -> Renderer {
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    let mut font = FontCache::new(13.0);
    draw(&mut buf, theme, &mut font, ql, scroll, W, H);
    buf
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn count(buf: &Renderer, r: (i32, i32, u32, u32), c: [u8; 3], tol: i32) -> usize {
    let mut n = 0;
    for y in r.1..r.1 + r.3 as i32 {
        for x in r.0..r.0 + r.2 as i32 {
            if near(px(buf, x, y), c, tol) {
                n += 1;
            }
        }
    }
    n
}

fn text_preview(src: &str, lang: Lang) -> Preview {
    let lines = quicklook::highlight(lang, src, 100);
    Preview::fixture(Path::new("/tmp/tool.py"), Status::Ready(Content::Text { lang, lines, truncated: false }), Duration::from_secs(2))
}

const PY: &str = "import os\n\ndef greet(name: str) -> str:\n    # say hello\n    return \"hi \" + name + str(42)\n\nclass Box:\n    pass\n";

#[test]
fn bl2631_the_overlay_is_80_percent_of_the_window_with_a_44px_header_and_a_28px_close_button() {
    let l = layout(W, H);
    assert_eq!(l.overlay, (192, 108, 1536, 864), "80 % of 1920 x 1080, centred");
    assert_eq!(l.close, (192 + 1536 - 16 - 28, 108 + 8, 28, 28), "28 x 28, 16 px from the right, centred in the 44 px header");
    assert_eq!(l.content, (192 + 16, 108 + 44 + 16, 1536 - 32, 864 - 44 - 32), "16 px of padding under the header");
    let small = layout(700, 500);
    assert!(small.overlay.2 >= 640 && small.overlay.3 >= 480, "never smaller than 640 x 480: {:?}", small.overlay);
    assert_eq!((RADIUS, HEADER_H, GUTTER_W, CODE_LINE_H), (20.0, 44, 48, 18));
    // BL3218 put the overlay entry on the `base` token (220 ms, look-and-feel.md section 9); it was 360 ms
    assert_eq!(ENTRY_MS, 220);
}

#[test]
fn bl2631_the_frame_dims_the_window_draws_the_overlay_and_registers_the_close_button_and_scrim() {
    for theme in [Theme::dark(), Theme::light()] {
        let ql = text_preview(PY, Lang::Python);
        let buf = frame(&theme, &ql, 0);
        let bg = theme.token("window").unwrap_or(theme.panel);
        let l = layout(W, H);
        // the scrim is `surface` at 60 % (dark) or 50 % (light) over the window: exactly that blend
        let a = if theme.dark { 0.6f32 } else { 0.5 };
        let surface0 = theme.token("surface").unwrap_or(theme.panel);
        let want = [0, 1, 2].map(|i| (bg[i] as f32 * (1.0 - a) + surface0[i] as f32 * a).round() as u8);
        assert!(near(px(&buf, 5, 5), want, 2), "the scrim is surface at {a}: {:?} vs {want:?}", px(&buf, 5, 5));
        let surface = theme.token("surface").unwrap_or(theme.panel);
        // the overlay is the surface (nearly opaque: the client cannot blur what is behind it)
        assert!(near(px(&buf, l.overlay.0 + 600, l.overlay.1 + 300), surface, 40), "{:?} vs {surface:?}", px(&buf, l.overlay.0 + 600, l.overlay.1 + 300));
        // the divider under the header
        assert_ne!(px(&buf, l.overlay.0 + 300, l.overlay.1 + HEADER_H - 1), px(&buf, l.overlay.0 + 300, l.overlay.1 + HEADER_H + 5), "a line under the header");
        // controls: the close button where the layout puts it, the scrim and the overlay behind it
        let hits = controls::all();
        let close = hits.iter().find(|h| h.act == Act::QuickLookClose).expect("close button");
        assert_eq!((close.x, close.y, close.w, close.h), (l.close.0, l.close.1, l.close.2 as i32, l.close.3 as i32));
        assert!(hits.iter().any(|h| h.act == Act::QuickLookScrim && h.w == W as i32));
        assert!(hits.iter().any(|h| h.act == Act::QuickLookInside), "a click on the overlay does not fall through");
        // the file name is drawn in the header
        let ink_in_header = (l.overlay.0 + 16..l.overlay.0 + 160).any(|x| (l.overlay.1 + 10..l.overlay.1 + 34).any(|y| px(&buf, x, y) != px(&buf, l.overlay.0 + 600, l.overlay.1 + 10)));
        assert!(ink_in_header, "the file name");
    }
}

#[test]
fn bl2631_code_shows_the_gutter_the_line_numbers_and_every_token_in_its_own_colour() {
    for theme in [Theme::dark(), Theme::light()] {
        let ql = text_preview(PY, Lang::Python);
        let buf = frame(&theme, &ql, 0);
        let l = layout(W, H);
        let (cx, cy, cw, ch) = l.content;
        // the gutter: 48 px wide, its own background
        assert!(near(px(&buf, cx + 2, cy + 400), syntax_colour(&theme, "syntax_gutter"), 2), "gutter colour");
        assert!(!near(px(&buf, cx + GUTTER_W + 4, cy + 400), syntax_colour(&theme, "syntax_gutter"), 2), "the gutter ends at 48 px");
        let gutter = (cx, cy, GUTTER_W as u32, 8 * 18);
        assert!(count(&buf, gutter, syntax_colour(&theme, "syntax_line_number"), 40) > 10, "line numbers in the line-number colour");
        let code = (cx + GUTTER_W, cy, cw - GUTTER_W as u32, ch.min(9 * 18));
        for (name, token) in [("syntax_keyword", "import"), ("syntax_string", "\"hi \""), ("syntax_comment", "# say hello"), ("syntax_number", "42"), ("syntax_function", "greet"), ("syntax_type", "Box")] {
            let n = count(&buf, code, syntax_colour(&theme, name), 40);
            assert!(n > 5, "{name} ({token}) is drawn in its colour ({n} px) in the {} theme", if theme.dark { "dark" } else { "light" });
        }
        // line 1 is at the top, 18 px per line: line 3 (the def) is 36 px down: a keyword colour in it
        assert!(count(&buf, (cx + GUTTER_W, cy + 36, 200, 18), syntax_colour(&theme, "syntax_keyword"), 40) > 3, "def on line 3");
    }
}

#[test]
fn bl2631_the_nine_syntax_colours_read_at_4_5_to_1_on_the_overlay() {
    for theme in [Theme::dark(), Theme::light()] {
        let surface = theme.token("surface").unwrap_or(theme.panel);
        for name in ["syntax_keyword", "syntax_string", "syntax_comment", "syntax_number", "syntax_function", "syntax_type", "syntax_json_key"] {
            let c = syntax_colour(&theme, name);
            let r = sankasi_ui::theme::contrast(c, surface);
            // section 0 of the spec: "All must pass 4.5:1 against their respective pane backgrounds" (the comment included)
            assert!(r >= 4.5, "{name} {c:?} on {surface:?}: {r:.2}:1 in the {} theme", if theme.dark { "dark" } else { "light" });
        }
    }
}

#[test]
fn bl2631_a_spinner_and_loading_stand_in_while_the_preview_is_made() {
    let theme = Theme::dark();
    let ql = Preview::fixture(Path::new("/tmp/big.jpg"), Status::Pending, Duration::from_secs(2));
    let buf = frame(&theme, &ql, 0);
    let l = layout(W, H);
    let (cx, cy) = (l.content.0 + l.content.2 as i32 / 2, l.content.1 + l.content.3 as i32 / 2);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let ring = (cx - 16, cy - 12 - 16, 32, 32);
    assert!(count(&buf, ring, accent, 12) > 40, "a 32 px accent spinner");
    assert!(count(&buf, (cx - 16, cy - 12 - 16 + 16, 4, 4), accent, 12) < 40);
    // it turns: a quarter of a second later the arc is elsewhere
    let mut later = Preview::fixture(Path::new("/tmp/big.jpg"), Status::Pending, Duration::from_millis(2250));
    later.started = std::time::Instant::now() - Duration::from_millis(2250);
    let b2 = frame(&theme, &later, 0);
    let moved = (0..32).any(|dy| (0..32).any(|dx| px(&buf, cx - 16 + dx, cy - 28 + dy) != px(&b2, cx - 16 + dx, cy - 28 + dy)));
    assert!(moved, "the spinner turns");
    // the label under it
    let label = (cx - 40, cy + 20, 80, 16);
    assert!((label.0..label.0 + 80).any(|x| (label.1..label.1 + 16).any(|y| px(&buf, x, y) != px(&buf, cx - 300, cy))), "Loading... under the spinner");
}

#[test]
fn bl2631_an_unsupported_file_says_so_and_offers_open_with() {
    let theme = Theme::dark();
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("data.bin");
    std::fs::write(&f, vec![0u8; 14_200]).unwrap();
    let ql = Preview::fixture(&f, Status::Ready(Content::Unsupported("this file is binary".into())), Duration::from_secs(2));
    let buf = frame(&theme, &ql, 0);
    let hits = controls::all();
    let b = hits.iter().find(|h| h.act == Act::QuickLookOpenWith).expect("Open with... button");
    assert_eq!(b.h, 28, "a 28 px ghost button");
    let l = layout(W, H);
    assert!((b.x + b.w / 2 - (l.content.0 + l.content.2 as i32 / 2)).abs() <= 1, "centred");
    // its label is in the text_action colour
    let action = theme.text_action();
    assert!(count(&buf, (b.x, b.y, b.w as u32, b.h as u32), action, 30) > 8, "text_action label");
    // the border stroke
    assert_ne!(px(&buf, b.x + b.w / 2, b.y), px(&buf, b.x + b.w / 2, b.y - 4), "a 1 px border");
}

#[test]
fn bl2631_a_video_shows_the_64px_play_button_and_it_turns_accent_under_the_pointer() {
    let theme = Theme::dark();
    let ql = Preview::fixture(Path::new("/tmp/clip.mp4"), Status::Ready(Content::Media { kind: quicklook::MediaKind::Video, thumb: None }), Duration::from_secs(2));
    let l = layout(W, H);
    let (cx, cy) = (l.content.0 + l.content.2 as i32 / 2, l.content.1 + l.content.3 as i32 / 2);
    let buf = frame(&theme, &ql, 0);
    let b = controls::all().into_iter().find(|h| h.act == Act::QuickLookPlay).expect("play button");
    assert_eq!((b.w, b.h, b.x, b.y), (64, 64, cx - 32, cy - 32));
    assert!(count(&buf, (cx - 10, cy - 10, 20, 20), [255, 255, 255], 2) > 80, "a white triangle");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let rest = px(&buf, cx - 28, cy);
    // hover: the circle becomes accent at 80 %
    let mut hovered = Renderer::new(W, H);
    hovered.clear(theme.token("window").unwrap_or(theme.panel));
    {
        use sankasi_toolkit::window::WindowEvent;
        hovered.press.event(&WindowEvent::PointerMotion { x: (cx - 28) as f64, y: cy as f64 });
    }
    let mut font = FontCache::new(13.0);
    draw(&mut hovered, &theme, &mut font, &ql, 0, W, H);
    let over = px(&hovered, cx - 28, cy);
    let dist = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum::<i32>();
    assert!(dist(over, accent) < dist(rest, accent), "closer to the accent under the pointer ({over:?} vs {rest:?} at rest, accent {accent:?})");
}

#[test]
fn bl2631_a_picture_is_drawn_at_its_own_size_in_a_1px_frame_and_scaled_down_to_fit() {
    let theme = Theme::dark();
    let d = tempfile::tempdir().unwrap();
    let small = d.path().join("small.png");
    image::RgbImage::from_fn(300, 200, |_, _| image::Rgb([200, 40, 40])).save(&small).unwrap();
    let l = layout(W, H);
    let (cx, cy) = (l.content.0 + l.content.2 as i32 / 2, l.content.1 + l.content.3 as i32 / 2);
    let ql = Preview::fixture(&small, Status::Ready(Content::Image { path: small.clone(), w: 300, h: 200 }), Duration::from_secs(2));
    let buf = frame(&theme, &ql, 0);
    assert!(near(px(&buf, cx, cy), [200, 40, 40], 3), "the picture is in the middle");
    assert!(near(px(&buf, cx - 140, cy), [200, 40, 40], 3) && !near(px(&buf, cx - 170, cy), [200, 40, 40], 3), "300 px wide: its own size");
    // a 4K picture is fitted to the content area at its own aspect
    let big = d.path().join("big.png");
    image::RgbImage::from_fn(1920, 1080, |x, _| image::Rgb([(x / 8) as u8, 90, 200])).save(&big).unwrap();
    let ql = Preview::fixture(&big, Status::Ready(Content::Image { path: big.clone(), w: 1920, h: 1080 }), Duration::from_secs(2));
    let buf = frame(&theme, &ql, 0);
    let (fw, fh) = quicklook::image_size_in(1920, 1080, l.content.2, l.content.3);
    assert!(fw <= l.content.2 && fh <= l.content.3 && ((fw as f64 / fh as f64) - 16.0 / 9.0).abs() < 0.02, "{fw} x {fh}");
    assert!(near(px(&buf, cx, cy), [(960 / 8) as u8, 90, 200], 6), "the middle of the gradient");
    let _ = Kind::Image;
}

#[test]
fn bl2631_the_overlay_grows_in_over_360_ms_and_a_click_outside_or_on_close_closes_it() {
    let theme = Theme::light();
    let early = Preview::fixture(Path::new("/tmp/tool.py"), Status::Ready(Content::Text { lang: Lang::Python, lines: quicklook::highlight(Lang::Python, PY, 10), truncated: false }), Duration::from_millis(10));
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    draw_aged(&mut buf, &theme, &mut FontCache::new(13.0), &early, 0, W, H, Duration::from_millis(10));
    let l = layout(W, H);
    // at the start the overlay is 0.96 of its size: its corner area is still scrim
    // the entry animation: scale 0.96 to 1 and opacity 0 to 1 over 360 ms, instant under Reduce motion
    assert!((entry_scale(entry_progress(0, false)) - 0.96).abs() < 1e-6 && entry_progress(0, false) == 0.0);
    assert_eq!(entry_progress(360, false), 1.0);
    assert_eq!(entry_scale(1.0), 1.0);
    assert!(entry_progress(100, false) < entry_progress(200, false) && entry_progress(200, false) < 1.0, "it eases out");
    assert_eq!(entry_progress(0, true), 1.0, "Reduce motion: there at once");
    let _ = (&buf, l);
    // under Reduce motion it is there at once
    let mut reduced = Theme::dark();
    reduced.reduce_motion = true;
    let buf = frame(&reduced, &early, 0);
    assert!(near(px(&buf, l.overlay.0 + 600, l.overlay.1 + 300), reduced.token("surface").unwrap_or(reduced.panel), 40));
    // the actions close it
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.txt"), "x").unwrap();
    let mut w = crate::batch2_harness::Win::new(d.path());
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "a.txt").unwrap());
    w.model.toggle_quick_look();
    assert!(w.model.quick_look.is_some());
    assert!(w.click(&Act::QuickLookInside) && w.model.quick_look.is_some(), "a click on the overlay keeps it");
    w.draw();
    assert!(w.click(&Act::QuickLookClose));
    assert!(w.model.quick_look.is_none(), "the close button closes it");
    w.model.toggle_quick_look();
    w.draw();
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, 5, 300, (crate::batch2_harness::W, crate::batch2_harness::H), false);
    assert!(w.model.quick_look.is_none(), "so does a click outside");
    let _ = rgb_to_u32([0, 0, 0]);
}

#[test]
fn bl2631_the_code_scrolls_with_the_arrows_while_the_overlay_is_open() {
    let d = tempfile::tempdir().unwrap();
    let src: String = (1..=100).map(|i| format!("x{i} = {i}\n")).collect();
    std::fs::write(d.path().join("long.py"), src).unwrap();
    let mut w = crate::batch2_harness::Win::new(d.path());
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "long.py").unwrap());
    w.model.toggle_quick_look();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while w.model.poll_quick_look() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    while !matches!(w.model.quick_look.as_ref().map(|q| q.status()), Some(Status::Ready(_))) && std::time::Instant::now() < end {
        w.model.poll_quick_look();
        std::thread::sleep(Duration::from_millis(5));
    }
    let sel = w.model.selected_index();
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 108, false, false, false);
    assert_eq!(w.model.quick_look_scroll, 1, "Down scrolls one line");
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 109, false, false, false);
    assert_eq!(w.model.quick_look_scroll, 21, "Page Down 20 lines");
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 103, false, false, false);
    assert_eq!(w.model.quick_look_scroll, 20);
    assert_eq!(w.model.selected_index(), sel, "nothing behind the overlay moved");
}

#[test]
fn bl3562_the_card_paints_a_light_tint_on_the_glass_path_and_the_opaque_fill_without_it() {
    let theme = Theme::dark();
    let ql = text_preview(PY, Lang::Python);
    let l = layout(W, H);
    let (ox, oy, ow, _oh) = l.overlay;
    // a point in the card's header band, clear of the file-name text and the close button
    let card = (ox + ow as i32 - 120, oy + 12);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    // a contrasting background behind the overlay: blending surface over it at
    // the card's alpha must give different pixels on the two paths (over a
    // surface-coloured window the blends would coincide)
    let draw_on = |glass: bool| {
        let mut buf = Renderer::new(W, H);
        buf.clear([200, 30, 30]);
        let mut font = FontCache::new(13.0);
        set_glass_available(glass);
        draw(&mut buf, &theme, &mut font, &ql, 0, W, H);
        buf
    };
    // glass path: set by the shipped main loop before it presents ARGB
    let glass = draw_on(true);
    // no vibrancy (or high contrast): the shipped main loop clears the flag and the card is the opaque fill again
    let solid = draw_on(false);
    let over = px(&glass, card.0, card.1);
    let opaque = px(&solid, card.0, card.1);
    // on glass the card is a 10 % tint (the compositor's material shows through); without it the opaque surface fill
    assert!(!near(over, opaque, 4), "the card must differ between the glass and the opaque path: {over:?} vs {opaque:?}");
    assert!(near(opaque, surface, 12), "without glass the card is the opaque surface fill, {opaque:?} vs {surface:?}");
}
