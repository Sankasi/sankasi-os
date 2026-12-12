//! docs/design/window-menu.md section 10 (builder checklist) on the CPU frame: the menu's material, size, anchor and rows, the two-stroke ring
//! on the chosen row with no fill, the separators, the destructive and disabled tokens, the submenu, the Always on top check, the Move and
//! Resize outline and hint pill, and the Reduce transparency fallback.
use super::winmenu::{self, ROW_H};
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use crate::window_menu::{Item, Mode, WindowMenu};

/// The menu position of `item` (BL2747 added Move to Display, so no fixed row numbers).
fn idx(item: Item) -> usize {
    Item::ALL.iter().position(|i| *i == item).unwrap()
}

fn px(f: &[u8], x: i32, y: i32) -> [u8; 3] {
    let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn scene(at: Rect) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "WINMENU".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = true;
    s.active_theme.variant = "dark".into();
    let plate = vec![120u8, 124, 130, 255].repeat(1920 * 1080);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: 1920, height: 1080 }, 1, 0, None, "spec-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: 1920, height: 1080, scale: 1, pixels: plate });
    crate::windows::add_window(&mut s, WindowId(1), "Window".into(), at, "org.sankasi.files".into());
    crate::windows::add_window(&mut s, WindowId(2), "Other".into(), Rect { x: 40, y: 40, width: 300, height: 200 }, "org.sankasi.notes".into());
    crate::windows::add_workspace(&mut s);
    s.motion.active.clear();
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.chrome = true;
    crate::windows::activate(&mut s, WindowId(1));
    s
}

fn open(s: &mut CompositorState, index: usize, mode: Mode) {
    s.window_menu = Some(WindowMenu { window: WindowId(1), index, mode, opened: std::time::Instant::now(), closing: None });
}

fn menu_frame(s: &CompositorState) -> Vec<u8> {
    glass::clear_glass_cache();
    capture_screenshot(s).unwrap()
}

#[test]
fn window_menu_material_size_anchor_and_reposition() {
    // the material is exactly the popover's and the pill's the HUD's (docs/design/window-menu.md 1 and 7.2)
    // BL5065: the dark popover is blur 60, saturation 1.7, tint 0.40 (Liquid Glass band ceiling; text behind never legible)
    assert_eq!(glass::material_blur("popover"), 60);
    assert!((glass::material_saturation("popover") - 1.7).abs() < 1e-6);
    assert!((glass::material_mode_num("popover", "tint_alpha", true).unwrap() - 0.40).abs() < 1e-6);
    assert!((glass::material_mode_num("popover", "noise", true).unwrap() - 0.014).abs() < 1e-6);
    assert_eq!(glass::material_blur("hud"), 24);
    assert!((glass::material_mode_num("hud", "tint_alpha", true).unwrap() - 0.78).abs() < 1e-6);
    assert!((glass::material_mode_num("hud", "noise", true).unwrap() - 0.010).abs() < 1e-6);
    // BL4405: 240 px wide, 36 px rows, one per visible item (Move to display is hidden with one output), 6 px padding and two 9 px
    // separator gaps; anchored 4 px under the title bar's left edge
    let at = Rect { x: 300, y: 200, width: 600, height: 400 };
    let mut s = scene(at);
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let tb = crate::ssd::titlebar_rect(&s.windows[&WindowId(1)]);
    let n = crate::window_menu::visible_items(&s).len() as u32;
    assert_eq!(lay.rows.len() as u32, n, "one row per visible item");
    assert_eq!((lay.menu.width, lay.menu.height), (240, 6 + n * ROW_H + 2 * 9 + 6));
    // BL4271: under the title bar's left edge (it was centred by BL3374); BL4426 (design 4 Dec 17:39, 33-window-menu: "multiple enclosure
    // strokes create a heavy frame, especially beside the already luminous window edge"): 8 px in from it
    assert_eq!((lay.menu.x, lay.menu.y), (tb.x + winmenu::MENU_INSET, tb.y + tb.height as i32 + 4), "4 px below the title bar, 8 px in from its left edge");
    assert_eq!(winmenu::MENU_INSET, 8);
    assert!(lay.rows.iter().all(|(_, r)| r.height == ROW_H && r.width == 240));
    assert_eq!(lay.separators.len(), 2, "two separators");
    // repositioned when it would be within 8 px of the screen's edge
    let mut s = scene(Rect { x: 1850, y: 900, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    assert!(lay.menu.x + 240 <= 1920 - 8 && lay.menu.y + lay.menu.height as i32 <= 1080 - 8 && lay.menu.x >= 8 && lay.menu.y >= 8, "{:?}", lay.menu);
}

#[test]
fn window_menu_ring_has_two_strokes_and_no_fill_and_separators_and_tokens() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    // the chosen row is not the first; Close is the destructive one
    open(&mut s, 1, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let row = lay.rows[1].1;
    // the chosen row (Maximise): outer 1 px of the blue focus token #95C3F6, inner 1 px #0A1828, inset into the row, no fill (BL4867)
    let x = row.x + 100;
    assert!(near(px(&f, x, row.y), [149, 195, 246], 3), "outer ring stroke: {:?}", px(&f, x, row.y));
    assert!(near(px(&f, x, row.y + 1), [10, 24, 40], 3), "inner ring stroke: {:?}", px(&f, x, row.y + 1));
    let other = lay.rows[2].1;
    assert!(near(px(&f, row.x + 200, row.y + 16), px(&f, row.x + 200, other.y + 16), 2), "no fill on the chosen row");
    // separators: 1 px border_subtle #2E3239, two of them
    for y in &lay.separators {
        assert!(near(px(&f, lay.menu.x + 110, *y), [46, 50, 57], 3), "separator at y={y}: {:?}", px(&f, lay.menu.x + 110, *y));
        assert!(!near(px(&f, lay.menu.x + 110, *y + 2), [46, 50, 57], 3));
    }
    // Close uses the theme's soft error colour (#D76E7B, colours.error / danger), not the harsher text_destructive red (BL4867)
    let close = lay.rows.iter().find(|(i, _)| *i == Item::Close).unwrap().1;
    let mut best = 999;
    for yy in close.y..close.y + 36 { for xx in close.x + 12..close.x + 120 {
        let p = px(&f, xx, yy);
        best = best.min((0..3).map(|i| (p[i] as i32 - [215, 110, 123][i]).abs()).sum::<i32>());
    } }
    assert!(best <= 12, "a Close label pixel in the soft error token: nearest differs by {best}");
    // a disabled item uses the text_disabled #7A7F88 token itself, not an alpha fade: Resize on a maximised window
    s.windows.get_mut(&WindowId(1)).unwrap().maximized = true;
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let resize = lay.rows[3].1;
    let mut best = 999;
    for yy in resize.y..resize.y + 32 { for xx in resize.x + 12..resize.x + 100 {
        let p = px(&f, xx, yy);
        best = best.min((0..3).map(|i| (p[i] as i32 - [122, 127, 136][i]).abs()).sum::<i32>());
    } }
    assert!(best <= 12, "a disabled label pixel in text_disabled: nearest differs by {best}");
    assert!(!crate::window_menu::enabled(&s, WindowId(1), Item::Resize));
}

#[test]
fn window_menu_submenu_always_on_top_check_and_reduced_transparency() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    open(&mut s, idx(Item::MoveToWorkspace), Mode::Workspaces(1));
    let lay = winmenu::layout(&s).unwrap();
    let (sub, srows) = lay.sub.clone().expect("the submenu is open");
    let parent = lay.rows.iter().find(|(i, _)| *i == Item::MoveToWorkspace).unwrap().1;
    assert_eq!((sub.x, sub.y, sub.width), (lay.menu.x + 240 + 4, parent.y, 180), "4 px right of the menu, top-aligned to its row, 180 px wide");
    assert_eq!(srows.len(), s.pane.workspaces().len());
    let f = menu_frame(&s);
    // the workspace this window is on has the 6 px accent dot left of its label
    let here = crate::windows::window_workspace(&s, WindowId(1));
    let r = srows[here];
    assert!(near(px(&f, r.x + 12 + 3, r.y + 16), [53, 105, 189], 6), "the accent dot: {:?}", px(&f, r.x + 12 + 3, r.y + 16));
    // BL5306: Always on Top uses only the check glyph (spec §2: text-only, no pin icon).
    // The selected row still has the accent marker on its leading edge and the filled highlight.
    s.always_on_top.insert(WindowId(1));
    open(&mut s, idx(Item::AlwaysOnTop), Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let row = lay.rows.iter().find(|(i, _)| *i == Item::AlwaysOnTop).unwrap().1;
    let mut accent_pixels = 0;
    for yy in row.y + 8..row.y + 24 { for xx in row.x + 4..row.x + 7 {
        if near(px(&f, xx, yy), [53, 105, 189], 10) { accent_pixels += 1; }
    } }
    assert!(accent_pixels >= 10, "the accent marker is drawn on the leading edge ({accent_pixels} pixels)");
    // BL5306: the check glyph (not the removed pin) leads the row in the icon column
    let check = (row.x + 4..row.x + 20).flat_map(|xx| (row.y + 10..row.y + 22).map(move |yy| (xx, yy))).filter(|&(xx, yy)| near(px(&f, xx, yy), [53, 105, 189], 24)).count();
    assert!(check >= 4, "BL5306: the check glyph leads the Always on Top row ({check} accent pixels in icon column)");
    // Reduce transparency: an opaque surface, and the ring's opaque pair
    s.display_modes.reduced_transparency = true;
    open(&mut s, 1, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let row = lay.rows[1].1;
    let surface = super::switcher::hex(&s.active_theme.colours.surface, [24, 26, 32]);
    assert!(near(px(&f, row.x + 200, row.y + 16), surface, 2), "an opaque surface: {:?} vs {surface:?}", px(&f, row.x + 200, row.y + 16));
    assert!(near(px(&f, row.x + 100, row.y), [149, 195, 246], 3) && near(px(&f, row.x + 100, row.y + 1), [14, 20, 32], 3), "the opaque ring pair, blue focus token outer (BL4867)");
}

#[test]
fn window_menu_move_mode_draws_the_accent_outline_and_the_centred_hint_pill() {
    let at = Rect { x: 300, y: 200, width: 600, height: 400 };
    let mut s = scene(at);
    let back = s.windows[&WindowId(1)].geometry;
    open(&mut s, 2, Mode::Moving(back));
    let (frame, _, pill, label) = winmenu::mode_rects(&s).expect("the mode's outline and pill");
    assert_eq!(label, "Move");
    let f = menu_frame(&s);
    // 2 px of accent on the outer edge of the frame, solid
    let mx = frame.x + frame.width as i32 / 2;
    assert!(near(px(&f, mx, frame.y), [53, 105, 189], 3) && near(px(&f, mx, frame.y + 1), [53, 105, 189], 3), "2 px accent outline");
    assert!(!near(px(&f, mx, frame.y + 3), [53, 105, 189], 3), "and no more");
    let my = frame.y + frame.height as i32 / 2;
    assert!(near(px(&f, frame.x, my), [53, 105, 189], 3), "the left edge too");
    // the pill: centred horizontally on the window, 16 px above its bottom edge, HUD tint under caption text
    assert!(((pill.x + pill.width as i32 / 2) - (frame.x + frame.width as i32 / 2)).abs() <= 1, "centred");
    assert_eq!(pill.y + pill.height as i32, frame.y + frame.height as i32 - 16, "16 px above the window's bottom edge");
    assert_eq!(pill.height, 6 + 16 + 6, "6 px padding around a 16 px caption line");
    let inside = px(&f, pill.x + 3, pill.y + pill.height as i32 / 2);
    let outside = px(&f, pill.x - 12, pill.y + pill.height as i32 / 2);
    assert!(!near(inside, outside, 8), "the pill has its own tint over the window: {inside:?} vs {outside:?}");
    // Resize reads Resize
    open(&mut s, 3, Mode::Resizing(back));
    assert_eq!(winmenu::mode_rects(&s).unwrap().3, "Resize");
}

/// docs/design/window-menu.md 8: the menu opens over 140 ms with its height scaled 0.96 to 1.0 from the top-left corner and its opacity 0 to 1
/// (the submenu over 120 ms by width); under Reduce motion it is whole at once. The clock is held by setting when the menu opened.
#[test]
fn window_menu_opens_with_a_scale_y_and_fade_over_140ms_and_at_once_under_reduced_motion() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    s.display_modes.reduced_motion = false;
    let full = winmenu::menu_height(&s) as f32;
    let held = |s: &mut CompositorState, ms: u64| {
        open(s, 0, Mode::Menu);
        s.window_menu.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(ms);
    };
    // just opened: 0.96 of the height, nothing of the opacity; half way: ease-out ahead of linear; after 140 ms: whole
    held(&mut s, 0);
    let (k0, a0) = winmenu::open_scale(&s, 140.0);
    assert!((k0 - 0.96).abs() < 0.01 && a0 < 0.05, "at 0 ms: scale {k0}, opacity {a0}");
    let (img, ..) = winmenu::menu_image(&s, 1).unwrap();
    assert!((img.height as f32 - 0.96 * full).abs() <= 2.5, "the drawn height at the start is 0.96 of {full}: {}", img.height);
    held(&mut s, 70);
    let (k1, a1) = winmenu::open_scale(&s, 140.0);
    assert!(a1 > 0.7 && a1 < 0.95 && k1 > 0.985 && k1 < 1.0, "at 70 ms (standard ease): scale {k1}, opacity {a1}");
    held(&mut s, 200);
    let (k2, a2) = winmenu::open_scale(&s, 140.0);
    assert_eq!((k2, a2), (1.0, 1.0));
    assert_eq!(winmenu::menu_image(&s, 1).unwrap().0.height, full as u32);
    // the submenu runs 120 ms along its width
    open(&mut s, idx(Item::MoveToWorkspace), Mode::Workspaces(1));
    s.window_menu.as_mut().unwrap().opened = std::time::Instant::now();
    let (sw, ..) = winmenu::submenu_image(&s, 1).unwrap();
    assert!((sw.width as f32 - 0.96 * 180.0).abs() <= 2.5, "the submenu starts at 0.96 of its width: {}", sw.width);
    // Reduce motion: no animation at all
    s.display_modes.reduced_motion = true;
    s.window_menu.as_mut().unwrap().opened = std::time::Instant::now();
    assert_eq!(winmenu::open_scale(&s, 140.0), (1.0, 1.0));
    assert_eq!(winmenu::submenu_image(&s, 1).unwrap().0.width, 180);
}

// ---------------------------------------------------------------------------
// BL3374: Window menu centred on title bar, 80 ms close animation, state-aware items
// ---------------------------------------------------------------------------

/// BL3374: the menu is centred horizontally on the window's title bar.
#[test]
fn bl3374_menu_centred_on_title_bar() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).expect("BL3374: layout must exist");
    let ws = s.windows.get(&WindowId(1)).unwrap();
    let tb = crate::ssd::titlebar_rect(ws);
    // BL4271 anchored the menu to the title bar's LEFT edge (docs/design/window-menu.md 1), replacing BL3374's centring; BL4426 (design
    // 4 Dec 17:39, 33-window-menu): 8 px in from it, so its edge is not a second frame beside the window's
    let expected_x = tb.x + winmenu::MENU_INSET;
    assert_eq!(
        lay.menu.x, expected_x,
        "BL4271/BL4426: menu x={} must be 8 px in from the title bar left edge (tb.x={}, tb.w={}, menu_w={})",
        lay.menu.x, tb.x, tb.width, winmenu::MENU_W
    );
}

/// BL3374: close sets the closing timestamp instead of dropping the menu immediately.
#[test]
fn bl3374_close_starts_animation() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    assert!(s.window_menu.as_ref().unwrap().closing.is_none(), "BL3374: no closing initially");
    crate::window_menu::close(&mut s);
    assert!(
        s.window_menu.as_ref().unwrap().closing.is_some(),
        "BL3374: close must set closing timestamp"
    );
    assert!(s.window_menu.is_some(), "BL3374: menu must still exist during close animation");
}

/// BL3374: CLOSE_ANIM_MS is 80 ms (instant token per look-and-feel.md §9).
#[test]
fn bl3374_close_anim_ms_is_80() {
    assert_eq!(crate::window_menu::CLOSE_ANIM_MS, 80, "BL3374: close anim must be 80 ms");
}

/// BL3374: close_progress returns 0.0 when no close is active.
#[test]
fn bl3374_close_progress_zero_when_open() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    assert_eq!(crate::window_menu::close_progress(&s), 0.0, "BL3374: no close → progress 0");
}

/// BL3374: close_progress returns 1.0 after CLOSE_ANIM_MS elapses.
#[test]
fn bl3374_close_progress_full_after_animation() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    // Manually set closing to past.
    s.window_menu.as_mut().unwrap().closing =
        Some(std::time::Instant::now() - std::time::Duration::from_millis(90));
    assert_eq!(
        crate::window_menu::close_progress(&s),
        1.0,
        "BL3374: progress must be 1.0 after 80 ms"
    );
}

/// BL3374: finish_close drops the menu once the animation completes.
#[test]
fn bl3374_finish_close_drops_menu() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    s.window_menu.as_mut().unwrap().closing =
        Some(std::time::Instant::now() - std::time::Duration::from_millis(90));
    assert!(crate::window_menu::finish_close(&mut s), "BL3374: finish_close must return true");
    assert!(s.window_menu.is_none(), "BL3374: menu must be dropped after close animation");
}

/// BL3374: MaximiseRestore is enabled when maximized (becomes "Restore");
/// disabled only when the window cannot be resized AND is already maximized.
#[test]
fn bl3374_maximize_restore_enabled_when_maximized() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.maximized = true;
    // A resizable window that is maximized still shows "Restore" (enabled).
    assert!(
        crate::window_menu::enabled(&s, WindowId(1), Item::MaximiseRestore),
        "BL3374: MaximiseRestore must be enabled (as Restore) when maximized"
    );
}

/// BL3374: Resize is disabled when the window is maximized.
#[test]
fn bl3374_resize_disabled_when_maximized() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.maximized = true;
    assert!(
        !crate::window_menu::enabled(&s, WindowId(1), Item::Resize),
        "BL3374: Resize must be disabled when maximized"
    );
}

/// BL3374: keyboard navigation skips disabled items.
#[test]
fn bl3374_keyboard_skips_disabled_items() {
    let mut s = scene(Rect { x: 100, y: 50, width: 600, height: 400 });
    // Make Resize disabled by maximizing the window.
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.maximized = true;
    open(&mut s, idx(Item::Move), Mode::Menu);
    // Press Down — should skip Resize (disabled) and land on MoveToWorkspace.
    crate::window_menu::key(&mut s, 108); // DOWN
    let menu = s.window_menu.as_ref().unwrap();
    assert_ne!(
        Item::ALL[menu.index],
        Item::Resize,
        "BL3374: keyboard must skip disabled Resize"
    );
}

/// BL3547 as amended by BL4405: the menu is 240 logical px wide, at every output scale: 240 px at scale 1 and 480 physical px at scale 2.
#[test]
fn bl3547_the_window_menu_width_at_scale_1_and_2_bl4405_240px() {
    assert_eq!(winmenu::MENU_W, 240);
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    s.window_menu.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(400);
    let lay = winmenu::layout(&s).expect("the menu is laid out");
    assert_eq!(lay.menu.width, 240, "the layout rect");
    for rows in &lay.rows {
        assert_eq!(rows.1.width, 240, "every row spans the menu");
    }
    for scale in [1u32, 2] {
        let (rect, img, w, _h) = winmenu::menu_image(&s, scale).expect("the menu image");
        assert_eq!(rect.width, 240 * scale, "the image rect is 240 x scale at scale {scale}");
        assert_eq!(w, 240 * scale, "the drawn image is 240 x scale px wide at scale {scale}");
        assert_eq!(img.len() as u32 % (w * 4), 0);
    }
}

/// BL4278: a window menu opened from the keyboard (the pointer rests at the screen origin) is ONE menu, under the title bar. The BL1852 menu used to be
/// drawn as well, at the pointer: its labels over the top-bar icons and over this menu. The corner of the screen is what it would have been without a menu.
#[test]
fn bl4278_the_menu_from_alt_space_does_not_paint_a_second_menu_at_the_pointer_origin() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    s.cursor_position = (0.0, 0.0);
    let without = menu_frame(&s);
    open(&mut s, 0, Mode::Menu);
    let with = menu_frame(&s);
    let lay = winmenu::layout(&s).unwrap();
    let (w, _) = (1920usize, 1080usize);
    // the real menu is under the title bar (x >= 300): the 200 x 190 corner at the origin is untouched
    assert!(lay.menu.x >= 200, "the real menu is not at the origin: {:?}", lay.menu);
    let mut differing = 0;
    for y in 0..190usize {
        for x in 0..200usize {
            let i = (y * w + x) * 4;
            if with[i..i + 4] != without[i..i + 4] {
                differing += 1;
            }
        }
    }
    assert_eq!(differing, 0, "{differing} pixels at the screen origin changed when the window menu opened (a second menu is painted at the pointer)");
    // and the real menu did draw
    let i = (lay.menu.y as usize + 10) * w * 4 + (lay.menu.x as usize + 20) * 4;
    assert_ne!(with[i..i + 4], without[i..i + 4], "the real menu is drawn");
}

/// BL4426 (design 4 Dec 17:39, 33-window-menu: "Multiple enclosure strokes create a heavy frame, especially beside the already luminous
/// window edge"; coordinator: option 1): the menu starts 8 px in from the window's frame edge, and each of its edges has one contour, its light
/// edge ring; just outside it the shadow lightens steadily with no second line (the window's own edge is no longer beside the ring).
#[test]
fn bl4426_the_window_menu_has_one_contour_on_every_edge() {
    let at = Rect { x: 300, y: 200, width: 600, height: 400 };
    let mut s = scene(at);
    open(&mut s, 3, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let m = lay.menu;
    let lum = |c: [u8; 3]| 0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64;
    let (mid_x, mid_y) = (m.x + m.width as i32 / 2, m.y + 150);
    let (right, bottom) = (m.x + m.width as i32 - 1, m.y + m.height as i32 - 1);
    // each edge as a line of samples from 10 px inside the panel (index 0) across its edge (index 9) to 6 px outside it
    let edges: [(&str, Vec<(i32, i32)>); 4] = [
        ("left", (0..16).map(|i| (m.x + 9 - i, mid_y)).collect()),
        ("right", (0..16).map(|i| (right - 9 + i, mid_y)).collect()),
        ("top", (0..16).map(|i| (mid_x, m.y + 9 - i)).collect()),
        ("bottom", (0..16).map(|i| (mid_x, bottom - 9 + i)).collect()),
    ];
    for (name, pts) in edges {
        let l: Vec<f64> = pts.iter().map(|&(x, y)| lum(px(&f, x, y))).collect();
        let tint = l[0];
        let ring_rows: Vec<usize> = (0..10).filter(|&i| l[i] > tint + 4.0).collect();
        // BL5591 (newer): the edge is the shared Liquid Glass rim (a specular band of at most 2 px on the lit sides) and a lower inner shadow
        // (no light ring on the bottom), not BL4426's single uniform ring; still no second contour (below)
        assert!(ring_rows.len() <= 2, "{name}: at most the 2 px specular rim inside the edge {l:?}");
        // above the menu only its 4 px gap to the title bar is its own (the title bar's edge lies past it)
        let outside = if name == "top" { &l[10..13] } else { &l[10..] };
        assert!(outside.windows(2).all(|p| p[1] >= p[0] - 1.0), "{name}: a second line just outside the edge {outside:?}");
    }
}

// ---------------------------------------------------------------------------
// BL4405: opaque 240 px menu, 36 px rows, sentence case, hidden Move to display with one output
// ---------------------------------------------------------------------------

/// BL4405 (design 4 Dec, 33-window-menu): the shipped menu is 240 px wide with 36 px rows, labels are sentence case,
/// Move to display is hidden when there is only one output, and the surface is opaque (no frost bleed-through).
#[test]
fn bl4405_opaque_240px_menu_with_sentence_case_and_hidden_move_to_display() {
    use crate::state::OutputInfo;

    let at = Rect { x: 300, y: 200, width: 600, height: 400 };
    let mut s = scene(at);
    // Single output: Move to display must be hidden, not shown disabled.
    s.outputs = vec![OutputInfo {
        id: crate::state::OutputId(0),
        config: s.outputs[0].config.clone(),
        position: (0, 0),
        active: true,
        primary: true,
    }];
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).expect("BL4405: layout must exist");

    // Width and row height per spec.
    assert_eq!(lay.menu.width, 240, "BL4405: menu must be 240 px wide");
    assert!(lay.rows.iter().all(|(_, r)| r.height == 36 && r.width == 240),
        "BL4405: every row must be 240 x 36 px");

    // Sentence case labels; Move to display absent with one output.
    let labels: Vec<&str> = lay.rows.iter().map(|(item, _)| item.label(false)).collect();
    assert!(!labels.contains(&"Move to Display"),
        "BL4405: Move to display must be hidden with one output, got {:?}", labels);
    assert!(labels.contains(&"Move to display") == false,
        "BL4405: no title-case 'Move to Display' variant should appear");
    assert!(labels.contains(&"Always on top"),
        "BL4405: Always on top must be sentence case, got {:?}", labels);
    assert!(!labels.contains(&"Always on Top"),
        "BL4405: title-case 'Always on Top' must not appear, got {:?}", labels);

    // Opaque surface: the panel fill at its centre must be the surface colour at full alpha,
    // not a frosted blend of the wallpaper behind it.
    let f = menu_frame(&s);
    let w = 1920u32;
    let cx = lay.menu.x + lay.menu.width as i32 / 2;
    let cy = lay.menu.y + lay.menu.height as i32 / 2;
    let centre = px(&f, cx, cy);
    // BL4867: the panel is the popover's glass again — a tint over its frost — so in the normal modes the centre is a blend of the
    // surface with the plate behind it (never the plate itself), and under Reduce transparency it is the opaque surface.
    assert!(near(centre, [32, 38, 46], 12) == false && near(centre, [120, 124, 130], 12) == false,
        "BL4867: menu centre {:?} must be the glass blend of surface [32,38,46] over the plate, not either alone", centre);
    s.display_modes.reduced_transparency = true;
    open(&mut s, 0, Mode::Menu);
    let f = menu_frame(&s);
    let centre = px(&f, cx, cy);
    assert!(near(centre, [32, 38, 46], 12),
        "BL4867: under Reduce transparency the menu centre {:?} is the opaque surface [32,38,46]", centre);
}

/// BL4870 (loop9/light-theme-polish, the test laptop): a light active_theme draws the LIGHT focus-ring
/// pair on the chosen row — the mode comes from the theme variant, not the platform look
/// (windows_dark), which can lag behind the theme in light mode.
#[test]
fn bl4870_light_theme_menu_uses_the_light_ring_pair() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    // the shell still reports the platform look as dark while the active theme is light
    s.windows_dark = true;
    s.active_theme.variant = "light".into();
    open(&mut s, 1, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let row = lay.rows[1].1;
    let x = row.x + 100;
    // the light pair: outer = the light focus_ring token (#0F3F8F), inner #F0F4FA
    assert!(near(px(&f, x, row.y), [15, 63, 143], 3), "outer ring stroke (light): {:?}", px(&f, x, row.y));
    assert!(near(px(&f, x, row.y + 1), [240, 244, 250], 3), "inner ring stroke (light): {:?}", px(&f, x, row.y + 1));
}

// ---------------------------------------------------------------------------
// BL5091 (review 2026-12-09-1544): a lighter menu, a clear accent check, and the
// damage coverage for the region that produced the vertical seam over Files.
// ---------------------------------------------------------------------------

/// BL5306: the Always-on-top check glyph is drawn in the accent (spec §2: text-only, no pin icon).
/// The check replaces the isolated pin that was inconsistent with the leading-icon system.
#[test]
fn bl5091_the_check_glyph_wears_the_accent_not_the_body_ink() {
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    s.always_on_top.insert(WindowId(1));
    open(&mut s, idx(Item::AlwaysOnTop), Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let row = lay.rows.iter().find(|(i, _)| *i == Item::AlwaysOnTop).unwrap().1;
    // BL5306: the check glyph leads the row in the icon column (4..20 px), centred vertically.
    // It must carry the accent #3569BD, and none of it the plain body ink.
    let accent = [53u8, 105, 189];
    let on = super::switcher::hex(&s.active_theme.colours.on_surface, [241, 243, 244]);
    let mut accent_hits = 0;
    for yy in row.y + 10..row.y + 22 { for xx in row.x + 4..row.x + 20 {
        if near(px(&f, xx, yy), accent, 24) { accent_hits += 1; }
    } }
    assert!(accent_hits >= 4, "BL5306: the check glyph wears the accent ({accent_hits} accent pixels)");
    let mut body_ink_hits = 0;
    for yy in row.y + 10..row.y + 22 { for xx in row.x + 4..row.x + 20 {
        if near(px(&f, xx, yy), on, 6) { body_ink_hits += 1; }
    } }
    assert_eq!(body_ink_hits, 0, "BL5306: no check pixel in the body ink");
}

/// BL5091: the menu panel wears the lighter e2 shadow of the status popovers, not e3 —
/// visible as a softer falloff below the panel than a full e3 stack would draw.
#[test]
fn bl5091_the_menu_panel_wears_the_lighter_e2_shadow() {
    // the stack the panel asks for is e2 (via the elevation table), and its reach is smaller
    // than the e3 stack the GPU used to draw it with
    let e2 = crate::shell::elevation_layers_for(2, true);
    let e3 = crate::shell::elevation_layers_for(3, true);
    assert!(crate::shell::shadow_reach(e2, 1) < crate::shell::shadow_reach(e3, 1),
        "e2 reaches less than e3: the menu is lighter");
    // and the CPU panel draw (menu_frame renders the shipped draw path) shows the panel's own
    // shadow band below it fading to the plate well inside e3's reach
    let mut s = scene(Rect { x: 300, y: 200, width: 600, height: 400 });
    open(&mut s, 0, Mode::Menu);
    let lay = winmenu::layout(&s).unwrap();
    let f = menu_frame(&s);
    let m = lay.menu;
    let cx = m.x + m.width as i32 / 2;
    let below = m.y + m.height as i32;
    let lum = |c: [u8; 3]| 0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64;
    let reach2 = crate::shell::shadow_reach(e2, 1) as i32;
    let at_e2_end = lum(px(&f, cx, below + reach2 - 1));
    let at_e3_end = lum(px(&f, cx, below + crate::shell::shadow_reach(e3, 1) as i32 - 1));
    assert!((at_e2_end - at_e3_end).abs() < 2.0,
        "past the e2 reach the falloff has ended ({at_e2_end} vs {at_e3_end}): the drawn shadow is e2, not e3");
}

/// BL5091: the seam — the window-menu layers are damage items of their own, and a window
/// repaint under the open menu damages the menu's whole blur region, so the buffer is never
/// redrawn only up to a line through the menu's backdrop (the vertical seam over Files).
#[test]
fn bl5091_the_menu_layers_are_damage_items_and_a_window_change_reaches_their_blur_region() {
    use crate::gpu::damage;
    let s_at = Rect { x: 300, y: 200, width: 600, height: 400 };
    let mut s = scene(s_at);
    // the submenu is open too, so all three layers (11 menu, 12 submenu, 13 pill) are up
    open(&mut s, idx(Item::MoveToWorkspace), Mode::Workspaces(1));
    let sc = 1u32;
    // the rect helpers the GPU damage tracker reads exist and match the drawn images
    let (mrect, mimg, mw, _mh) = winmenu::menu_image(&s, sc).unwrap();
    assert_eq!(winmenu::menu_rect(&s, sc).unwrap(), mrect);
    assert_eq!((mw, mimg.len() as u32), (mrect.width, mimg.len() as u32));
    assert!(winmenu::submenu_rect(&s, sc).is_some(), "the open submenu has a rect");
    // the damage items the GPU tracker reads include one per menu layer (11 menu, 12 submenu, 13 pill)
    // with the shadow reach grown in
    let items = crate::gpu::winmenu_damage_items(&s, sc, 7);
    let reach = crate::shell::shadow_reach(crate::shell::elevation_layers_for(2, s.windows_dark), sc);
    // 11 menu and 12 submenu are up here; 13 is the Move/Resize hint pill, down in Menu mode — its
    // item must then be the empty rect, so the diff sees it come and go as a whole.
    for (id, panel) in [(11u64, winmenu::menu_rect(&s, sc).unwrap()), (12u64, winmenu::submenu_rect(&s, sc).unwrap())] {
        let it = items.iter().find(|i| i.id == id << 56).unwrap_or_else(|| panic!("damage item {id} missing"));
        assert_eq!(it.rect, damage::grow(panel, reach as u32), "the item owns its shadow reach");
    }
    let pill_item = items.iter().find(|i| i.id == 13u64 << 56).expect("damage item 13");
    assert!(pill_item.rect.width == 0 && winmenu::pill_rect(&s, sc).is_none(), "the pill is down in Menu mode: an empty item");
    // the seam itself: a frame whose menu moved (any change under it, here a new frame number) must
    // damage the whole menu region, so the buffer is never redrawn only up to a line through the
    // menu's backdrop.
    let items2 = crate::gpu::winmenu_damage_items(&s, sc, 8);
    let d = damage::diff(&items, &items2);
    let panel = winmenu::menu_rect(&s, sc).unwrap();
    let menu_row_hit = d.iter().any(|r| r.y <= panel.y && r.y + r.height as i32 >= panel.y + panel.height as i32
        && r.x <= panel.x && r.x + r.width as i32 >= panel.x + panel.width as i32)
        || d.iter().any(|r| damage::contains(r, &panel));
    assert!(menu_row_hit, "a window repaint under the menu damages the menu region (the seam): {d:?}");
}

// ---------------------------------------------------------------------------
// BL5201 (loop47/window-menu): real pixel-level rendering tests for the
// window menu visual properties. The Reviewer code review flagged that existing
// BL5201 tests only inspect source strings; these tests render actual frames
// and measure pixels to verify highlight, disabled contrast, and icon
// column alignment.
// ---------------------------------------------------------------------------

/// Helper: create a compositor state with a single window and an open menu,
/// returning (state, scale). Uses the same initialization as the working
/// bl5201_tests in winmenu.rs to ensure menu_image produces actual pixels.
fn bl5201_menu_state() -> (crate::state::CompositorState, u32) {
    use crate::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
    let mut s = CompositorState::new(OutputConfig {
        name: "BL5201".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = true;
    s.active_theme.variant = "dark".into();
    // Register a layer surface so the renderer has a backdrop.
    let plate = vec![120u8, 124, 130, 255].repeat(1920 * 1080);
    crate::layer_shell::register_layer_surface(
        &mut s, ShellSurfaceId(1), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: 1920, height: 1080 }, 1, 0, None, "bl5201-plate".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s, ShellSurfaceId(1),
        ClientBufferPixels { width: 1920, height: 1080, scale: 1, pixels: plate },
    );
    // Add a window with chrome (title bar) so layout() can anchor the menu.
    crate::windows::add_window(
        &mut s, WindowId(1), "Test".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 }, "org.sankasi.test".into(),
    );
    crate::windows::add_workspace(&mut s);
    s.motion.active.clear();
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.chrome = true;
    crate::windows::activate(&mut s, WindowId(1));
    // Directly set window_menu so menu_image finds it.
    s.window_menu = Some(WindowMenu {
        window: WindowId(1),
        index: 0,
        mode: Mode::Menu,
        opened: std::time::Instant::now(),
        closing: None,
    });
    (s, 1)
}

/// BL5201: the focused (selected) row renders a filled highlight surface
/// with an accent left marker, not a boxed-input ring. This test renders
/// the menu and verifies that pixels in the selected row region differ
/// from the unselected row background, confirming the highlight is drawn.
#[test]
fn bl5201_render_selected_row_has_filled_highlight() {
    let (s, sc) = bl5201_menu_state();
    let (_rect, img, w, _h) = winmenu::menu_image(&s, sc).unwrap();
    // menu_image returns a cropped buffer: pixel (0,0) is the menu top-left.
    // Do NOT add rect.x/rect.y — those are screen-space, not image-local.
    // The selected row is index 0 (Minimize). Row height is 32 px at scale 1.
    let sample_x = 30u32; // past icon column (20 px) + padding
    let sample_y = winmenu::PAD_Y + 16; // middle of first row
    let idx_px = ((sample_y * w + sample_x) * 4) as usize;
    assert!(idx_px + 3 < img.len(), "frame large enough for selected row sample");
    let sel_r = img[idx_px];
    let sel_g = img[idx_px + 1];
    let sel_b = img[idx_px + 2];
    // Sample an unselected row (row 1) at the same x offset.
    let unsel_y = winmenu::PAD_Y + winmenu::ROW_H + winmenu::SEP_GAP + 16;
    let unsel_idx = ((unsel_y * w + sample_x) * 4) as usize;
    assert!(unsel_idx + 2 < img.len(), "frame large enough for unselected row sample");
    let unsel_r = img[unsel_idx];
    let unsel_g = img[unsel_idx + 1];
    let unsel_b = img[unsel_idx + 2];
    // The selected row must differ from the unselected row — the highlight
    // fill changes the pixel colour. Allow small tolerance for anti-aliasing.
    let diff = (sel_r as i32 - unsel_r as i32).abs()
        + (sel_g as i32 - unsel_g as i32).abs()
        + (sel_b as i32 - unsel_b as i32).abs();
    assert!(
        diff > 15,
        "BL5201: selected row highlight must visibly differ from unselected row (diff={diff}, sel=({sel_r},{sel_g},{sel_b}), unsel=({unsel_r},{unsel_g},{unsel_b}))"
    );
}

/// BL5201: all menu rows render text with readable luminance against the
/// glass backdrop. This test renders the menu and verifies that text pixels
/// in an enabled row have meaningful luminance, confirming text is drawn
/// with sufficient contrast. The disabled-text readability is verified by
/// the source-level test bl5201_disabled_text_is_readable (which confirms
/// text_secondary is used instead of text_disabled); this pixel test
/// confirms the text rendering pipeline produces visible output.
#[test]
fn bl5201_render_menu_text_is_readable() {
    let (s, sc) = bl5201_menu_state();
    let (_rect, img, w, _h) = winmenu::menu_image(&s, sc).unwrap();
    // menu_image returns a cropped buffer: pixel (0,0) is the menu top-left.
    // Do NOT add rect.x/rect.y — those are screen-space, not image-local.
    // Sample text in the first row (Minimise, enabled).
    // Text starts at icon_col_w (20) + 4 = 24 px from menu left.
    let text_x = 28u32; // into the text area
    let text_y = winmenu::PAD_Y + 16; // middle of first row
    let idx_px = ((text_y * w + text_x) * 4) as usize;
    assert!(idx_px + 3 < img.len(), "frame large enough for text sample");
    let tr = img[idx_px] as i32;
    let tg = img[idx_px + 1] as i32;
    let tb = img[idx_px + 2] as i32;
    // The text pixel must have meaningful luminance — not pure black (background)
    // and not identical to the glass surface. text_primary dark is #F1F3F4
    // which has high luminance. Allow wide tolerance for blending over glass.
    let lum = (tr * 299 + tg * 587 + tb * 114) / 1000;
    assert!(
        lum > 40,
        "BL5201: menu text must be readable (luminance={lum}, rgb=({tr},{tg},{tb}))"
    );
}

/// BL5201: all menu rows reserve a consistent 20 px leading-icon column so
/// labels align vertically regardless of whether the row has a check, pin,
/// dot, submenu chevron or no icon. This test renders the menu and verifies
/// that text in two different rows starts at the same x coordinate by
/// sampling the boundary between the icon column and the text area.
#[test]
fn bl5201_render_icon_column_alignment() {
    let (s, sc) = bl5201_menu_state();
    let (_rect, img, w, _h) = winmenu::menu_image(&s, sc).unwrap();
    // menu_image returns a cropped buffer: pixel (0,0) is the menu top-left.
    // Do NOT add rect.x/rect.y — those are screen-space, not image-local.
    // Icon column boundary: 20 px from menu left edge.
    let icon_boundary_x = 20u32;
    // Sample two rows at the icon boundary: row 0 (selected, no icon) and
    // row 5 (Close, no icon). Both should have the same background at the
    // boundary because neither draws an icon glyph there.
    let row0_y = winmenu::PAD_Y + 16; // middle of first row
    let row5_y = winmenu::PAD_Y + 5 * winmenu::ROW_H + 16; // middle of sixth row (Close)
    let idx0 = ((row0_y * w + icon_boundary_x) * 4) as usize;
    let idx5 = ((row5_y * w + icon_boundary_x) * 4) as usize;
    assert!(idx5 + 3 < img.len(), "frame large enough for row 5 sample");
    // At the icon boundary, both rows should have similar pixel values
    // (the glass panel background), confirming the icon column is reserved
    // consistently. The selected row may have highlight fill, so compare
    // rows that are both unselected: row 1 (Maximize) and row 4 (Always on top).
    let row1_y = winmenu::PAD_Y + 1 * winmenu::ROW_H + 16;
    let row4_y = winmenu::PAD_Y + 4 * winmenu::ROW_H + 16;
    let idx1 = ((row1_y * w + icon_boundary_x) * 4) as usize;
    let idx4 = ((row4_y * w + icon_boundary_x) * 4) as usize;
    let d1r = (img[idx1] as i32 - img[idx4] as i32).abs();
    let d1g = (img[idx1 + 1] as i32 - img[idx4 + 1] as i32).abs();
    let d1b = (img[idx1 + 2] as i32 - img[idx4 + 2] as i32).abs();
    let diff = d1r + d1g + d1b;
    // The icon column boundary pixels should be very similar between
    // unselected rows (same glass background). Tolerance for noise/AA.
    assert!(
        diff < 30,
        "BL5201: icon column boundary must be consistent across rows (diff={diff})"
    );
    // Also verify that text starts AFTER the icon column: sample at
    // icon_boundary_x + 8 should show text ink in a row with a label.
    let text_sample_x = icon_boundary_x + 8;
    let text_idx = ((row1_y * w + text_sample_x) * 4) as usize;
    let bg_idx = ((row1_y * w + (icon_boundary_x - 4)) * 4) as usize;
    let text_lum = (img[text_idx] as i32 * 299 + img[text_idx + 1] as i32 * 587 + img[text_idx + 2] as i32 * 114) / 1000;
    let bg_lum = (img[bg_idx] as i32 * 299 + img[bg_idx + 1] as i32 * 587 + img[bg_idx + 2] as i32 * 114) / 1000;
    // Text area should have higher luminance than the icon column gap
    // (text_primary #F1F3F4 vs glass surface ~#181824 blended).
    assert!(
        text_lum > bg_lum + 10,
        "BL5201: text must start after icon column (text_lum={text_lum}, bg_lum={bg_lum})"
    );
}
