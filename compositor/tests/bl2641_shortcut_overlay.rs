//! BL2641 to BL2645, on rendered frames (docs/design/shortcut-overlay.md): the overlay's backdrop, its 548 x 320 container, the 4 x 3 grid of cards with
//! their keycaps, the Customise link, the 140 ms fade-out, Reduce motion, high contrast, Reduce transparency, and the focused app's own row.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    shell::{capture_screenshot, shortcut_overlay as view},
    shortcut_overlay::{standard_ease, FADE_OUT, HOLD},
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId},
};
use std::time::{Duration, Instant};

const W: u32 = 1280;
const H: u32 = 720;
const BG: u8 = 200;

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2641".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = false;
    s.active_theme.motion.reduce_motion = false;
    s.cursor_position = (600.0, 650.0);
    let wall = vec![BG, BG, BG, 255].repeat((W * H) as usize);
    sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 0, 0, None, "wp".into());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    s
}

/// The overlay up for `held_ms` with Super still down (the fade-in done), or released `ago_ms` ago.
fn show(s: &mut CompositorState) {
    let now = Instant::now();
    s.shortcut_overlay.super_pressed(now - Duration::from_millis(1500));
    assert!(s.shortcut_overlay.tick(now - Duration::from_millis(1500) + HOLD));
}

fn release_ago(s: &mut CompositorState, ms: u64) {
    show(s);
    s.shortcut_overlay.super_released(Instant::now() - Duration::from_millis(ms));
}

fn px(f: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

fn tok(name: &str) -> [u8; 3] {
    let t = sankasi_ui::theme::tokens();
    let th = sankasi_ui::theme::Theme::dark();
    t["text_roles"]["dark"][name].as_str().and_then(sankasi_ui::theme::hex).unwrap_or_else(|| match name {
        "text_primary" => th.fg,
        "surface" => th.panel,
        "border" => th.line,
        "fg_strong" => th.x["fg_strong"],
        _ => panic!("{name}"),
    })
}

#[test]
fn bl2641_the_backdrop_is_flat_rgba_0_0_0_0_6_over_the_whole_output_and_0_8_in_high_contrast() {
    let mut s = state();
    let plain = capture_screenshot(&s).unwrap();
    show(&mut s);
    let f = capture_screenshot(&s).unwrap();
    let want = (BG as f32 * 0.4).round() as u8;
    for (x, y) in [(2, 2), (W - 3, 2), (2, H - 3), (W - 3, H - 3), (640, 20)] {
        assert!(near(px(&f, x, y), [want; 3], 2), "({x},{y}): {:?} against {want} (dark backdrop at 0.6 over {BG})", px(&f, x, y));
        assert_ne!(px(&f, x, y), px(&plain, x, y));
    }
    s.display_modes.increased_contrast = true;
    let hc = capture_screenshot(&s).unwrap();
    let want_hc = (BG as f32 * 0.2).round() as u8;
    assert!(near(px(&hc, 2, 2), [want_hc; 3], 2), "high contrast: 0.8: {:?} against {want_hc}", px(&hc, 2, 2));
    // Reduce transparency: the solid surface token, no backdrop dimming
    s.display_modes.increased_contrast = false;
    s.display_modes.reduced_transparency = true;
    let solid = capture_screenshot(&s).unwrap();
    assert!(near(px(&solid, 2, 2), tok("surface"), 2), "Reduce transparency: the solid surface token: {:?}", px(&solid, 2, 2));
}

#[test]
fn bl2641_the_container_is_548_by_320_centred_with_a_4_by_3_grid_of_120_by_80_cards_12_apart() {
    let s = state();
    let l = view::layout(W, H, 1, 0);
    assert_eq!(l.container, (366, 200, 548, 320), "548 x 320 centred on 1280 x 720");
    assert_eq!(l.cards.len(), 12);
    for (i, c) in l.cards.iter().enumerate() {
        assert_eq!((c.2, c.3), (120, 80), "card {i}");
        assert_eq!(c.0, 366 + 16 + (i as u32 % 4) * 132, "card {i} column: 12 px gap");
        assert_eq!(c.1, 200 + 16 + (i as u32 / 4) * 92, "card {i} row: 12 px gap");
    }
    // the grid is inside the 16 px padding
    assert_eq!(l.cards[3].0 + 120, 366 + 548 - 16);
    // the link is at the bottom right
    assert!(l.link.0 > 366 + 548 / 2 && l.link.1 > 200 + 320 - 40 && l.link.0 + l.link.2 <= 366 + 548 - 16 - 12 + 1, "{:?}", l.link);
    drop(s);
}

#[test]
fn bl2641_every_card_draws_its_keycaps_as_32_by_32_surface_caps_and_its_label() {
    let mut s = state();
    show(&mut s);
    let f = capture_screenshot(&s).unwrap();
    let l = view::layout(W, H, 1, 0);
    let (surface, ink) = (tok("surface"), tok("text_primary"));
    let u = sankasi_compositor::shortcut_overlay::universal();
    for (i, (c, sc)) in l.cards.iter().zip(u.iter()).enumerate() {
        // the first cap: 32 wide at 14 px from the card's top, the cluster centred; its fill is the surface token inside the cap
        let n = sc.caps.len() as u32;
        let total = n * 32 + (n - 1) * 4;
        let x0 = c.0 + (120 - total) / 2;
        let cap_y = c.1 + 14;
        let space = sc.caps[0].space;
        let inside = (x0 + 3, cap_y + 3);
        assert!(!space);
        assert!(near(px(&f, inside.0, inside.1), surface, 6), "card {i} ({}): the keycap fill is the surface token {surface:?}: {:?}", sc.label, px(&f, inside.0, inside.1));
        // 1 px border at 40 %: the cap's edge row is between the fill and the panel behind it
        // the glyph: ink-coloured pixels inside the cap
        let glyph_px = (cap_y..cap_y + 32).flat_map(|y| (x0..x0 + 32).map(move |x| (x, y))).filter(|(x, y)| near(px(&f, *x, *y), ink, 40)).count();
        assert!(glyph_px >= 8, "card {i} ({}): the glyph is drawn in the primary ink: {glyph_px} pixels", sc.label);
        // the label: ink pixels in the strip under the keycaps
        let label_px = (c.1 + 52..c.1 + 66).flat_map(|y| (c.0..c.0 + 120).map(move |x| (x, y))).filter(|(x, y)| near(px(&f, *x, *y), ink, 60)).count();
        assert!(label_px >= 10, "card {i} ({}): the action label is drawn: {label_px} pixels", sc.label);
        // a cluster is as wide as its caps: nothing of the keycaps outside the card's padding
        let outside = (c.1 + 14..c.1 + 46).flat_map(|y| (c.0..c.0 + 8).map(move |x| (x, y))).filter(|(x, y)| near(px(&f, *x, *y), surface, 2)).count();
        assert_eq!(outside, 0, "card {i}: caps stay inside the 8 px padding");
    }
}

#[test]
fn bl2641_the_overlay_fades_out_in_140_ms_on_the_standard_easing_and_is_gone_after() {
    let mut s = state();
    let plain = capture_screenshot(&s).unwrap();
    // the frame takes a few ms to compose, so the opacity it shows lies between the one before and the one after it
    let mut last = f32::MAX;
    for ms in [0u64, 30, 60, 90, 120, 150] {
        let mut t = state();
        release_ago(&mut t, ms);
        let released = Instant::now() - Duration::from_millis(ms);
        let (before, f, after) = (Instant::now(), capture_screenshot(&t).unwrap(), Instant::now());
        let op = |at: Instant| 1.0 - standard_ease(at.saturating_duration_since(released).as_secs_f32() / FADE_OUT.as_secs_f32());
        let (hi, lo) = (BG as f32 * (1.0 - 0.6 * op(after)), BG as f32 * (1.0 - 0.6 * op(before)));
        let got = px(&f, 2, 2)[0] as f32;
        assert!(got >= hi.min(lo) - 3.0 && got <= hi.max(lo) + 3.0, "{ms} ms: backdrop {got} outside {hi:.1}..{lo:.1} (the standard easing over 140 ms)");
        assert!(last == f32::MAX || got >= last - 4.0, "the backdrop lightens as it fades: {last} then {got}");
        last = got;
    }
    // 140 ms and later: the frame is the desktop again
    release_ago(&mut s, 181);
    sankasi_compositor::shortcut_overlay::ShortcutOverlay::tick(&mut s.shortcut_overlay, Instant::now());
    assert_eq!(capture_screenshot(&s).unwrap(), plain, "faded out: no overlay in the frame");
}

#[test]
fn bl2645_reduce_motion_makes_it_appear_and_disappear_instantly() {
    let mut s = state();
    s.display_modes.reduced_motion = true;
    s.active_theme.motion.reduce_motion = true;
    let plain = capture_screenshot(&s).unwrap();
    // just shown: no fade-in
    let now = Instant::now();
    s.shortcut_overlay.super_pressed(now - HOLD);
    s.shortcut_overlay.tick(now);
    let f = capture_screenshot(&s).unwrap();
    assert!(near(px(&f, 2, 2), [(BG as f32 * 0.4).round() as u8; 3], 2), "shown at once at full strength: {:?}", px(&f, 2, 2));
    // released 1 ms ago: gone, no fade
    s.shortcut_overlay.super_released(Instant::now() - Duration::from_millis(1));
    assert_eq!(capture_screenshot(&s).unwrap(), plain, "Reduce motion: no fade-out");
}

#[test]
fn bl2644_the_customise_link_is_in_the_text_link_colour_underlined_on_hover_and_ringed_on_focus() {
    let mut s = state();
    show(&mut s);
    let l = view::layout(W, H, 1, 0);
    let link_cols = |f: &[u8], c: [u8; 3]| (l.link.0..l.link.0 + l.link.2).filter(|x| (l.link.1..l.link.1 + l.link.3 + 3).any(|y| near(px(f, *x, y), c, 70))).count();
    let f = capture_screenshot(&s).unwrap();
    let text_link = tok("text_link");
    assert!(link_cols(&f, text_link) >= 8, "Customise... is drawn in text_link: {} columns", link_cols(&f, text_link));
    // hover: text_link_hover and a 1 px underline across the whole link
    s.shortcut_overlay.link_hover = true;
    let hover = tok("text_link_hover");
    let fh = capture_screenshot(&s).unwrap();
    let underline = (l.link.0..l.link.0 + l.link.2).filter(|x| near(px(&fh, *x, l.link.1 + 13), hover, 10)).count();
    assert!(underline as u32 >= l.link.2 - 2, "the underline spans the link: {underline} of {}", l.link.2);
    // focus: the two-colour ring: outer ring in focus_ring_outer, inner in focus_ring_inner
    s.shortcut_overlay.link_hover = false;
    s.shortcut_overlay.link_focus = true;
    let ff = capture_screenshot(&s).unwrap();
    let (outer, inner) = (tok("focus_ring_outer"), tok("focus_ring_inner"));
    let mid_y = l.link.1 + l.link.3 / 2;
    let row: Vec<[u8; 3]> = (l.link.0 - 4..l.link.0).map(|x| px(&ff, x, mid_y)).collect();
    assert!(row.iter().any(|p| near(*p, outer, 14)) && row.iter().any(|p| near(*p, inner, 14)), "both ring colours left of the link: {row:?}");
    // and with no focus there is none
    let none: Vec<[u8; 3]> = (l.link.0 - 4..l.link.0).map(|x| px(&f, x, mid_y)).collect();
    assert!(!none.iter().any(|p| near(*p, outer, 6)), "no ring without focus");
}

#[test]
fn bl2643_a_focused_app_with_shortcuts_gets_rows_below_the_grid_and_the_container_grows_to_532_with_six() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(apps.join("sankasi-terminal.desktop"), include_str!("../../apps/terminal/sankasi-terminal.desktop")).unwrap();
    std::fs::write(apps.join("org.example.plain.desktop"), "[Desktop Entry]\nType=Application\nName=Plain\nExec=/bin/true\n").unwrap();
    std::env::set_var("XDG_DATA_DIRS", dir.path());
    std::env::set_var("XDG_DATA_HOME", dir.path().join("nothing"));
    let mut s = state();
    sankasi_compositor::windows::add_window(&mut s, WindowId(7), "Terminal".into(), Rect { x: 50, y: 50, width: 300, height: 200 }, "sankasi-terminal".into());
    sankasi_compositor::windows::set_focus(&mut s, Some(WindowId(7)));
    let (name, app) = sankasi_compositor::shortcut_overlay::app_shortcuts("sankasi-terminal");
    assert_eq!(name, "Terminal");
    let spoken: Vec<&str> = app.iter().map(|a| a.spoken.as_str()).collect();
    // BL3410: the terminal lists six (the overlay shows up to six, four to a row)
    assert_eq!(spoken, ["Ctrl Shift T, New Tab", "Ctrl Shift W, Close Tab", "Ctrl Shift C, Copy", "Ctrl Shift V, Paste", "Ctrl Shift F, Find", "Ctrl ,, Preferences"], "Terminal's shortcuts are there");
    show(&mut s);
    let l = view::layout_for_state(&s, W, H, 1);
    assert_eq!(l.container.3, 532, "320 + 12 + 24 + 4 + 80 + 12 + 80");
    assert_eq!(l.app_cards.len(), 6);
    assert_eq!(l.app_cards[4].1, l.app_cards[0].1 + 80 + 12, "the fifth card starts the second row");
    assert!(l.app_cards[0].1 > l.cards[11].1 + 80, "below the universal grid");
    let f = capture_screenshot(&s).unwrap();
    let c = l.app_cards[0];
    assert!(near(px(&f, c.0 + (120 - (3 * 32 + 8)) / 2 + 3, c.1 + 14 + 3), tok("surface"), 8), "the app's keycaps are drawn");
    // an app with none, and no focus: the universal grid alone
    sankasi_compositor::windows::add_window(&mut s, WindowId(8), "Plain".into(), Rect { x: 60, y: 60, width: 300, height: 200 }, "org.example.plain".into());
    sankasi_compositor::windows::set_focus(&mut s, Some(WindowId(8)));
    assert_eq!(view::layout_for_state(&s, W, H, 1).container.3, 320, "no app shortcuts: universal only");
    std::env::remove_var("XDG_DATA_DIRS");
    std::env::remove_var("XDG_DATA_HOME");
}

#[test]
fn bl2641_the_overlay_has_an_accessibility_tree_a_dialog_a_list_per_group_list_items_and_the_link() {
    let mut s = state();
    assert!(sankasi_compositor::shortcut_overlay::a11y_tree(&s).is_none(), "no overlay, no tree");
    show(&mut s);
    let t = sankasi_compositor::shortcut_overlay::a11y_tree(&s).expect("the tree");
    assert_eq!((t["role"].as_str(), t["name"].as_str(), t["modal"].as_bool()), (Some("dialog"), Some("Keyboard shortcuts"), Some(false)));
    let kids = t["children"].as_array().unwrap();
    let lists: Vec<&serde_json::Value> = kids.iter().filter(|k| k["role"] == "list").collect();
    assert_eq!(lists.iter().map(|l| l["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Desktop", "Windows", "System"], "a list per group");
    let items: Vec<&str> = lists.iter().flat_map(|l| l["children"].as_array().unwrap().iter().map(|i| { assert_eq!(i["role"], "listitem"); i["name"].as_str().unwrap() })).collect();
    assert_eq!(items.len(), 12, "every card is a list item");
    assert_eq!(items[0], "Search, Super");
    assert_eq!(items[1], "Show Desktop, Super D");
    assert_eq!(items[11], "Screenshot, Print Screen");
    let link = kids.last().unwrap();
    assert_eq!((link["role"].as_str(), link["name"].as_str(), link["focused"].as_bool()), (Some("link"), Some("Customise keyboard shortcuts"), Some(false)));
    s.shortcut_overlay.link_focus = true;
    assert_eq!(sankasi_compositor::shortcut_overlay::a11y_tree(&s).unwrap()["children"].as_array().unwrap().last().unwrap()["focused"], true);
    // it is part of the inspection report
    let mut last = None;
    let report = sankasi_compositor::inspect::report(&s, &sankasi_compositor::inspect::Surfaces::default(), sankasi_compositor::inspect::Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(report["shortcut_overlay"]["name"], "Keyboard shortcuts");
}

/// BL5610 (defect/39-shortcut-overlay): the shortcut overlay must produce
/// visible keycap and card content when triggered — the capture showed no
/// overlay or keycap content at all. This test forces the overlay active
/// and verifies non-background pixels exist in the container region where
/// cards and keycaps should render.
#[test]
fn bl5610_shortcut_overlay_renders_visible_keycaps_and_cards_when_active() {
    let mut s = state();
    show(&mut s);
    // Advance past fade-in so opacity reaches 1.0.
    let now = Instant::now();
    s.shortcut_overlay.shown_at = Some(now - Duration::from_millis(500));
    let f = capture_screenshot(&s).unwrap();
    // The container is centred on screen; sample the card grid region.
    let l = view::layout(W, H, 1, 0);
    let (cx, cy, cw, ch) = l.container;
    // Count non-backdrop pixels inside the container — keycaps, text, borders.
    let backdrop = [want_backdrop(BG); 3];
    let mut ink_pixels = 0u32;
    for y in cy..cy + ch {
        for x in cx..cx + cw {
            let p = px(&f, x, y);
            if !near(p, backdrop, 8) {
                ink_pixels += 1;
            }
        }
    }
    assert!(
        ink_pixels > 2000,
        "BL5610: overlay must render visible keycaps and cards inside container \
         (found {} ink pixels in {}x{} container at {},{})",
        ink_pixels, cw, ch, cx, cy
    );
}

/// BL5610: keycap glyphs must be distinguishable from the card background —
/// the border ring and inner catch-light produce pixels that differ from both
/// the surface fill and the backdrop. Verify at least one card's keycap region
/// has contrast against the card surface.
#[test]
fn bl5610_keycaps_have_contrast_against_card_surface() {
    let mut s = state();
    show(&mut s);
    let now = Instant::now();
    s.shortcut_overlay.shown_at = Some(now - Duration::from_millis(500));
    let f = capture_screenshot(&s).unwrap();
    let l = view::layout(W, H, 1, 0);
    // First universal card should have keycaps rendered.
    assert!(!l.cards.is_empty(), "layout must produce at least one card");
    let (card_x, card_y, card_w, _card_h) = l.cards[0];
    // Sample the upper portion of the card where keycaps are drawn (14px down).
    let keycap_y = card_y + 14;
    let surface = tok("surface");
    let mut contrasting = 0u32;
    for x in card_x..card_x + card_w {
        let p = px(&f, x, keycap_y + 16); // mid-keycap height
        if !near(p, surface, 12) {
            contrasting += 1;
        }
    }
    assert!(
        contrasting > 10,
        "BL5610: keycap region must have pixels contrasting with card surface \
         (found {} contrasting pixels across {}px width)",
        contrasting, card_w
    );
}

/// BL5610: the overlay must be readable over rear content (Files windows,
/// wallpaper) — the backdrop dims rear content to 0.6 alpha so overlay
/// text and keycaps achieve sufficient contrast. Verify backdrop pixels
/// outside the container are darker than the original background.
#[test]
fn bl5610_backdrop_dims_rear_content_for_overlay_readability() {
    let mut s = state();
    let plain = capture_screenshot(&s).unwrap();
    show(&mut s);
    let now = Instant::now();
    s.shortcut_overlay.shown_at = Some(now - Duration::from_millis(500));
    let f = capture_screenshot(&s).unwrap();
    // Sample corners (outside the container) — must be dimmed by backdrop.
    for (x, y) in [(10, 10), (W - 10, 10), (10, H - 10), (W - 10, H - 10)] {
        let before = px(&plain, x, y);
        let after = px(&f, x, y);
        let dimmed = (0..3).all(|k| after[k] < before[k]);
        assert!(
            dimmed,
            "BL5610: backdrop must dim rear content at ({},{}): before={:?} after={:?}",
            x, y, before, after
        );
    }
}

fn want_backdrop(bg: u8) -> u8 {
    (bg as f32 * 0.4).round() as u8
}
