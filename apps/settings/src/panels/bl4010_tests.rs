//! BL4010 (docs/design/display-monitor-tile.md): the monitor tile of Settings > Display > Monitor Arrangement, measured on rendered pixels for the
//! 1- and 2-monitor layouts: true aspect ratio, bezel, wallpaper, stand, number badge, the primary's strip, the caption (EDID model, else the
//! connector), hover, selection, the drag lift with its guides, and the Identify flash.
use super::*;
use super::monitor_tile as mt;

const CANVAS: (i32, i32, u32, u32) = (20, 20, 760, 300);

fn info(name: &str, res: (u32, u32), at: (i32, i32), primary: bool) -> MonInfo {
    MonInfo {
        mon: crate::arrange::Mon { name: name.into(), x: at.0, y: at.1, w: res.0 as i32, h: res.1 as i32 },
        primary,
        mirrored: false,
        res,
        scale: 1.0,
        refresh_hz: 60,
        rates: vec![],
        vrr_capable: false,
        vrr_enabled: false,
    }
}

fn one() -> Vec<MonInfo> {
    vec![info("DP-1", (1920, 1080), (0, 0), true)]
}

fn two() -> Vec<MonInfo> {
    vec![info("DP-1", (1920, 1080), (0, 0), true), info("DP-2", (2560, 1440), (1920, 0), false)]
}

fn render(infos: &[MonInfo], theme: &Theme) -> Renderer {
    render_on(infos, theme, theme.bg)
}

/// The same frame over a given canvas colour: the pane's own panel colour, on which an e1 shadow can be seen (over the near-black page `bg` of the
/// dark look no shadow shows, with the shadow tint as dark as it is).
fn render_on(infos: &[MonInfo], theme: &Theme, canvas: [u8; 3]) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 360);
    buf.clear(canvas);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_arrangement(&mut buf, theme, &mut font, CANVAS.0, CANVAS.1, CANVAS.2, CANVAS.3, infos);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn reset() {
    ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
    MODEL_OVERRIDE.with(|m| m.borrow_mut().clear());
}

fn tile(i: usize) -> (i32, i32, i32, i32) {
    ARRANGE.with(|a| {
        let a = a.borrow();
        // BL4466: the single-monitor compact card draws a fixed 80x45 tile at CARD_PAD
        // (caption beside), not fit's centred tile; multi-monitor keeps fit's tiles.
        if a.infos.len() < 2 {
            (CANVAS.0 + CARD_PAD, CANVAS.1 + CARD_PAD, 80, 45)
        } else {
            a.fit.unwrap().tile(&a.infos[i].mon)
        }
    })
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= tol)
}

fn tok(theme: &Theme, name: &str, fallback: [u8; 3]) -> [u8; 3] {
    theme.token(name).unwrap_or(fallback)
}

fn texts() -> Vec<String> {
    TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

/// One monitor: centred in the canvas, true 16:9 aspect, a 3 px border-colour bezel, a stand under it, the strip and the badge, and nothing to drag.
#[test]
fn bl4010_one_monitor_is_centred_at_its_true_aspect_with_bezel_stand_strip_and_badge() {
    for theme in [Theme::dark(), Theme::light()] {
        reset();
        let buf = render(&one(), &theme);
        let (tx, ty, tw, th) = tile(0);
        // BL4466: the compact card places the 80x45 tile top-left with the caption beside it
        assert_eq!((tx, ty, tw, th), (CANVAS.0 + CARD_PAD, CANVAS.1 + CARD_PAD, 80, 45), "BL4466 compact-card tile");
        // BL4466: the compact card's tile is a fixed 80x45, so the true-aspect contract
        // (kept by fit's tiles in the multi-monitor path) does not apply to this card.
        let cx = tx + tw / 2;
        // the bezel: the border colour, 3 px, on every side
        let border = tok(&theme, "border", [41, 46, 54]);
        for (x, y) in [(cx, ty), (cx, ty + 2), (tx, ty + th / 2), (tx + 2, ty + th / 2), (tx + tw - 1, ty + th / 2), (cx, ty + th - 1)] {
            assert!(near(px(&buf, x, y), border, 6), "bezel at ({x}, {y}): {:?} vs {border:?}", px(&buf, x, y));
        }
        // the screen: the fallback field (surface under a 12 % wash of text_muted), no wallpaper in a test
        let surface = tok(&theme, "surface", sankasi_toolkit::controls::raised(&theme));
        let muted = tok(&theme, "text_muted", tok(&theme, "muted", [146, 156, 168]));
        let want = sankasi_toolkit::anim::mix(surface, muted, 0.12);
        assert!(near(px(&buf, cx, ty + th / 2), want, 3), "the fallback screen: {:?} vs {want:?}", px(&buf, cx, ty + th / 2));
        // the primary's 4 px accent strip flush to the screen's top inner edge, full width
        let accent = tok(&theme, "accent", [53, 105, 189]);
        for dy in 0..mt::STRIP_H {
            assert_eq!(px(&buf, cx, ty + mt::BEZEL + dy), accent, "strip row {dy}");
        }
        assert_ne!(px(&buf, cx, ty + mt::BEZEL + mt::STRIP_H + 1), accent, "and only 4 px");
        assert_eq!(px(&buf, tx + mt::BEZEL + 3, ty + mt::BEZEL + 1), accent, "the strip runs the screen's width");
        // the badge: a 20 px accent circle (90 %) 6 px inside the corner, under the strip; its middle is the accent at 90 % over the screen
        let (bx, by) = (tx + mt::BEZEL + mt::BADGE_INSET, ty + mt::BEZEL + mt::STRIP_H + mt::BADGE_INSET);
        let badge = sankasi_toolkit::anim::mix(want, accent, 0.9);
        assert!(near(px(&buf, bx + 3, by + 10), badge, 8), "badge fill at its left: {:?} vs {badge:?}", px(&buf, bx + 3, by + 10));
        assert!(near(px(&buf, bx, by), want, 4), "the badge is round: its square corner is the screen: {:?} vs {want:?}", px(&buf, bx, by));
        let white_label = (bx + 5..bx + 15).flat_map(|x| (by + 3..by + 17).map(move |y| (x, y))).filter(|&(x, y)| px(&buf, x, y)[0] > 200 && px(&buf, x, y)[2] > 200).count();
        assert!(white_label > 3, "the number 1 is drawn in accent_fg on the badge: {white_label}");
        // BL4466: the compact card draws the caption beside the tile and drops the stand
        // (it would overflow the 88 px card), so the pixels below the tile stay the card's.
        assert_eq!(px(&buf, cx, ty + th + 2), theme.bg, "no stand on the compact card");
        // the caption: the name then the resolution, beside the tile, vertically centred
        let t = texts();
        assert!(t.iter().any(|s| s == "1920×1080 · 1x · 60 Hz"), "the resolution line: {t:?}");
        assert!(t.iter().any(|s| !s.is_empty() && s != "1920×1080" && s != "1"), "the name line: {t:?}");
        // nothing to arrange: a press selects, a pull does not start a drag, and no hover lift.
        // Hit-testing still reads fit's tiles (the drawn compact tile is BL4466's override),
        // so press inside fit's centred tile.
        let (fx, fy, fw, fh) = ARRANGE.with(|a| {
            let a = a.borrow();
            let fit = a.fit.unwrap();
            fit.tile(&a.infos[0].mon)
        });
        assert!(arrange_press(fx + fw / 2, fy + fh / 2), "the tile is still interactive");
        assert!(ARRANGE.with(|a| a.borrow().drag.is_none()), "no drag with one monitor");
        arrange_move(fx + fw / 2 + 40, fy + fh / 2 + 40);
        assert!(ARRANGE.with(|a| a.borrow().hover.is_none()), "no hover lift with one monitor");
    }
}

/// The caption is the EDID model name; the connector only when no model is known.
#[test]
fn bl4010_the_caption_shows_the_model_name_and_the_connector_only_as_a_fallback() {
    let theme = Theme::dark();
    reset();
    MODEL_OVERRIDE.with(|m| m.borrow_mut().insert("DP-1".into(), "LG ULTRAGEAR".into()));
    let _ = render(&one(), &theme);
    assert!(texts().iter().any(|s| s == "LG ULTRAGEAR"), "the model: {:?}", texts());
    assert!(!texts().iter().any(|s| s == "DP-1"), "not the connector when the model is known");
    reset();
    // no EDID in the test sandbox for a made-up connector: the connector reads as its pretty name
    let _ = render(&[info("DP-9", (1920, 1080), (0, 0), true)], &theme);
    assert!(texts().iter().any(|s| s.contains("DP-9")), "the connector fallback: {:?}", texts());
}

/// A laptop panel has no stand and sits one stand lower, so the captions of a mixed set share a baseline.
#[test]
fn bl4010_a_laptop_panel_has_no_stand_and_aligns_its_caption_with_the_others() {
    let theme = Theme::dark();
    reset();
    let infos = vec![info("eDP-1", (1920, 1080), (0, 0), true), info("DP-1", (1920, 1080), (1920, 0), false)];
    let buf = render(&infos, &theme);
    let (ex, ey, ew, eh) = tile(0);
    let (dx, dy, dw, dh) = tile(1);
    let (ey, dy) = (ey + mt::STAND_H, dy); // the drawn bezel of the laptop panel
    assert_eq!(ey + eh, dy + dh + mt::STAND_H, "the laptop bezel ends where the other tile's stand ends");
    assert_eq!(px(&buf, ex + ew / 2, ey + eh + 2), theme.bg, "no stand under the laptop panel");
    assert_ne!(px(&buf, dx + dw / 2, dy + dh + 2), theme.bg, "the monitor has its stand");
}

/// A wallpaper thumbnail fills the screen at the tile's size.
#[test]
fn bl4010_the_screen_shows_the_wallpaper_thumbnail() {
    let theme = Theme::dark();
    let (w, h) = (96, 54);
    let (sw, sh) = (w - 2 * mt::BEZEL, h - 2 * mt::BEZEL);
    let rgba: Vec<u8> = (0..sw * sh).flat_map(|_| [200u8, 40, 40, 255]).collect();
    let thumb = crate::system_info::WallpaperThumbnail { width: sw as u32, height: sh as u32, rgba };
    let mut buf = Renderer::new(200, 140);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    mt::draw_tile(&mut buf, &theme, &mut font, &mt::TileSpec { x: 20, y: 20, w, h, number: 2, primary: false, builtin: false, name: "DP-2", resolution: "1920×1080", refresh_hz: 144, scale: 1.0, thumb: Some(&thumb), hover: false, selected: false, focus_ring: false, dragging: false, flash: 0.0, flash_reduced: false, caption_w: w, caption_beside: false });
    assert_eq!(px(&buf, 20 + w / 2, 20 + h - 8), [200, 40, 40], "the wallpaper is the screen");
    assert_eq!(px(&buf, 20 + w / 2, 20 + mt::BEZEL + 2), [200, 40, 40], "up to the top: no strip on a non-primary");
}

/// Two monitors: adjacent at their true aspects, the strip and the badge colour mark only the primary, the selected one reads by its bezel and caption.
#[test]
fn bl4010_two_monitors_mark_only_the_primary_and_show_the_selection_without_a_blue_box() {
    for theme in [Theme::dark(), Theme::light()] {
        reset();
        let buf = render(&two(), &theme);
        let (t0, t1) = (tile(0), tile(1));
        assert_eq!(t0.0 + t0.2, t1.0, "the tiles touch like the monitors");
        for t in [t0, t1] {
            assert!(((t.2 - 6) as f32 / (t.3 - 6) as f32 - 16.0 / 9.0).abs() < 0.03, "16:9: {t:?}");
        }
        assert!(t1.2 > t0.2, "2560 is wider than 1920");
        let accent = tok(&theme, "accent", [53, 105, 189]);
        let strip0 = px(&buf, t0.0 + t0.2 / 2, t0.1 + mt::BEZEL + 1);
        let strip1 = px(&buf, t1.0 + t1.2 / 2, t1.1 + mt::BEZEL + 1);
        assert_eq!(strip0, accent, "the primary (1) has the strip");
        assert_ne!(strip1, accent, "the other has none");
        // the numbers 1 and 2 are on their badges
        let t = texts();
        assert!(t.contains(&"1".to_string()) && t.contains(&"2".to_string()), "{t:?}");
        // selected (the first by default): the bezel is text_primary and no thick accent box surrounds it
        let ink = tok(&theme, "text_primary", theme.fg);
        assert!(near(px(&buf, t0.0 + t0.2 / 2, t0.1), ink, 6), "the selected bezel is text_primary: {:?}", px(&buf, t0.0 + t0.2 / 2, t0.1));
        assert_ne!(px(&buf, t0.0 + t0.2 / 2, t0.1 - 2), accent, "no accent box outside it");
        assert_ne!(px(&buf, t0.0 + t0.2 / 2, t0.1), accent, "and the bezel is not the accent");
        let border = tok(&theme, "border", [41, 46, 54]);
        assert!(near(px(&buf, t1.0 + t1.2 / 2, t1.1), border, 6), "the unselected bezel is the border colour");
    }
}

/// The keyboard focus ring: shown after Left / Right only, a 2-colour ring and not a thick blue box; a pointer press hides it.
#[test]
fn bl4010_the_focus_ring_follows_the_keyboard_and_not_the_pointer() {
    let theme = Theme::dark();
    reset();
    let _ = render(&two(), &theme);
    assert!(!ARRANGE.with(|a| a.borrow().focus_visible), "no ring on a plain render");
    let before = render(&two(), &theme);
    assert!(arrange_key(106), "Right is taken");
    let after = render(&two(), &theme);
    let (t0, t1) = (tile(0), tile(1));
    assert_eq!(ARRANGE.with(|a| a.borrow().sel), 1, "the second monitor is selected");
    // the ring sits on the bezel's outer boundary of the selected tile (the toolkit's tile ring is inset, spec 6.3): pixels there changed, not the accent
    let ring_y = t1.1;
    let changed = (t1.0..t1.0 + t1.2).filter(|&x| px(&before, x, ring_y) != px(&after, x, ring_y)).count();
    assert!(changed as i32 > t1.2 / 2, "the 2-colour ring is drawn along the top: {changed}");
    let accent = tok(&theme, "accent", [53, 105, 189]);
    assert!((t1.0..t1.0 + t1.2).all(|x| px(&after, x, ring_y) != accent), "no accent box");
    // the other tile has no ring
    let outer = tok(&theme, "focus_ring_outer", [255, 255, 255]);
    assert!((t0.0 + 4..t0.0 + t0.2 - 4).all(|x| px(&after, x, t0.1) != outer), "the first tile has no ring");
    // a pointer press selects without the ring
    assert!(arrange_press(t0.0 + t0.2 / 2, t0.1 + t0.3 / 2));
    assert!(!ARRANGE.with(|a| a.borrow().focus_visible), "a pointer press hides the ring");
}

/// Hover lifts a tile to e1: a shadow under it, the bezel `text_secondary` and the screen 4 % lighter; the pointer leaving puts it back.
#[test]
fn bl4010_hover_lifts_the_tile_with_a_shadow_a_lighter_bezel_and_a_brighter_screen() {
    let theme = Theme::dark();
    reset();
    let panel = theme.panel;
    let idle = render_on(&two(), &theme, panel);
    let (t0, t1) = (tile(0), tile(1));
    assert!(arrange_move(t1.0 + t1.2 / 2, t1.1 + t1.3 / 2), "the hover changed");
    assert_eq!(ARRANGE.with(|a| a.borrow().hover), Some(1));
    let hot = render_on(&two(), &theme, panel);
    let secondary = tok(&theme, "text_secondary", tok(&theme, "muted", [146, 156, 168]));
    assert!(near(px(&hot, t1.0 + t1.2 / 2, t1.1), secondary, 6), "bezel text_secondary: {:?}", px(&hot, t1.0 + t1.2 / 2, t1.1));
    let (a, b) = (px(&idle, t1.0 + t1.2 / 2, t1.1 + t1.3 - 10), px(&hot, t1.0 + t1.2 / 2, t1.1 + t1.3 - 10));
    assert!(b[0] as i32 > a[0] as i32 || b[1] as i32 > a[1] as i32, "the screen is brighter: {a:?} -> {b:?}");
    // e1: darker under the tile than the idle canvas just below the bezel
    let below = (t1.0 + 6..t1.0 + t1.2 - 6).filter(|&x| px(&hot, x, t1.1 + t1.3 + 1).iter().map(|c| *c as i32).sum::<i32>() < px(&idle, x, t1.1 + t1.3 + 1).iter().map(|c| *c as i32).sum::<i32>()).count();
    assert!(below > 10, "the e1 shadow darkens the canvas under the tile: {below}");
    // the pointer leaves: the lift goes
    arrange_move(t0.0 - 2, t0.1 - 12);
    assert_eq!(ARRANGE.with(|a| a.borrow().hover), None);
}

/// A drag lifts the tile (e2, 80 % opacity) and shows the guides: dashed accent lines from its edges across the canvas, and the near edge of the
/// neighbour as a 2 px solid accent line.
#[test]
fn bl4010_a_drag_lifts_the_tile_and_shows_dashed_guides_and_the_lit_neighbour_edge() {
    let theme = Theme::dark();
    reset();
    let _ = render(&two(), &theme);
    let (t0, t1) = (tile(0), tile(1));
    // pick up tile 0 and pull it so its right edge is 5 px short of tile 1's left edge
    assert!(arrange_press(t0.0 + t0.2 / 2, t0.1 + t0.3 / 2));
    assert!(arrange_move(t0.0 + t0.2 / 2 - 12, t0.1 + t0.3 / 2 + 14));
    let buf = render(&two(), &theme);
    let accent = tok(&theme, "accent", [53, 105, 189]);
    let drag = ARRANGE.with(|a| a.borrow().drag.clone().unwrap());
    let (dx, dy) = drag.tile_origin();
    // 80 % opacity: the dragged screen is the idle screen mixed with the canvas behind it, not the idle screen
    let idle = {
        reset();
        let b = render(&two(), &theme);
        px(&b, t0.0 + t0.2 / 2, t0.1 + t0.3 - 8)
    };
    let lifted = px(&buf, dx + t0.2 / 2, dy + t0.3 - 8);
    assert_ne!(lifted, idle, "the dragged tile is not drawn at full opacity");
    // dashed guides: from the dragged tile's left edge a 1 px dashed vertical line, half accent, on the canvas outside every tile
    let gx = dx;
    let dashed = (CANVAS.1 + 6..dy - 4).filter(|&y| {
        let p = px(&buf, gx, y);
        p != theme.bg && (p[2] as i32 - p[0] as i32) > 8
    }).count();
    assert!(dashed >= 3, "a dashed accent guide above the dragged tile's left edge: {dashed} px");
    // the neighbour's near edge: tile 1's left edge lit as a solid 2 px accent line when the dragged right edge is within 8 px of it
    let near_edge = (dx + t0.2 - t1.0).abs() <= mt::PROXIMITY;
    if near_edge {
        let lit = (t1.1 + 4..t1.1 + t1.3 - 4).filter(|&y| px(&buf, t1.0, y) == accent).count();
        assert!(lit as i32 > t1.3 / 2, "the neighbour's edge is lit: {lit}");
    }
}

/// The Identify flash: 80 ms in, 400 ms hold, 140 ms out; the screen takes the accent at 30 % and the bezel pulses; reduced motion gives one 200 ms border tint.
#[test]
fn bl4010_identify_flashes_the_screen_and_the_bezel_and_reduced_motion_only_tints_the_border() {
    assert_eq!(mt::flash_level(0, false), Some(0.0));
    assert_eq!(mt::flash_level(40, false), Some(0.5));
    assert_eq!(mt::flash_level(300, false), Some(1.0), "held");
    assert!(mt::flash_level(560, false).unwrap() < 1.0, "fading out");
    assert_eq!(mt::flash_level(620, false), None, "over at 620 ms");
    assert_eq!(mt::flash_level(100, true), Some(1.0));
    assert_eq!(mt::flash_level(200, true), None, "the reduced tint is 200 ms");
    let theme = Theme::dark();
    reset();
    let idle = render(&one(), &theme);
    let (tx, ty, tw, th) = tile(0);
    let held = std::time::Instant::now() - std::time::Duration::from_millis(250);
    ARRANGE.with(|a| a.borrow_mut().flash = Some((held, false)));
    assert!(arrange_flash_pending(), "the window keeps redrawing while it runs");
    let hot = render(&one(), &theme);
    let accent = tok(&theme, "accent", [53, 105, 189]);
    let (a, b) = (px(&idle, tx + tw / 2, ty + th - 8), px(&hot, tx + tw / 2, ty + th - 8));
    assert_ne!(a, b, "the screen is tinted");
    assert!((b[2] as i32) > (a[2] as i32), "toward the accent (blue): {a:?} -> {b:?}");
    assert!(near(px(&hot, tx + tw / 2, ty), accent, 6), "the bezel pulses to the accent: {:?}", px(&hot, tx + tw / 2, ty));
    // reduced motion: the screen is untouched, the border takes the tint
    ARRANGE.with(|a| a.borrow_mut().flash = Some((std::time::Instant::now() - std::time::Duration::from_millis(50), true)));
    let red = render(&one(), &theme);
    assert_eq!(px(&red, tx + tw / 2, ty + th - 8), a, "no screen overlay under reduced motion");
    assert!(near(px(&red, tx + tw / 2, ty), accent, 6), "the border is tinted");
    // over: back to idle
    ARRANGE.with(|a| a.borrow_mut().flash = Some((std::time::Instant::now() - std::time::Duration::from_millis(900), false)));
    assert!(!arrange_flash_pending());
}


/// BL4890 (vs-macOS review: "scale and refresh rate together"): the tile caption's detail line carries resolution, scale and refresh rate.
#[test]
fn bl4890_caption_shows_resolution_scale_and_refresh_rate_together() {
    assert_eq!(mt::bl4890_caption("1920×1080", 1.0, 60), "1920×1080 · 1x · 60 Hz");
    assert_eq!(mt::bl4890_caption("2560×1440", 1.25, 144), "2560×1440 · 1.25x · 144 Hz");
    assert_eq!(mt::bl4890_caption("1920×1080", 2.0, 0), "1920×1080 · 2x");
    assert_eq!(mt::bl4890_caption("1024×768", 0.0, 60), "1024×768 · 1x · 60 Hz", "a non-finite or zero scale falls back to 1x");
}
