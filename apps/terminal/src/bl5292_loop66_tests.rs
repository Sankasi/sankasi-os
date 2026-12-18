//! BL5292 (defect/11-terminal, loop #66, review 2026-12-15-0738 11-terminal 2/5): the review lists
//! "metallic toolbar buttons introduce another material" and "Search, add, split and close controls have
//! uneven visual weight". These tests drive the SHIPPED frame (draw_frame) and pin, on pixels:
//!  * every strip control (find, new tab, both splits) is the SAME capsule: one flat fill, no bevel;
//!  * one hover wash for every control;
//!  * the tab's close carries the shared strip ink and holds 3:1 on both grounds it sits on.
use super::*;

const W: u32 = 900;
const H: u32 = 600;
const SCALE: u32 = 2;

/// The four strip controls' hit rects at `width`, as (name, x, y, w, h).
fn control_rects(tabs: &TabManager, width: u32) -> Vec<(&'static str, i32, i32, u32, u32)> {
    let bar_h = tabs::tab_bar_h();
    let (fx, fy, fw, fh) = tabs.find_rect(width);
    let (nx, ny, nw, nh) = tabs.new_tab_rect(width);
    let (ax, ay, aw, ah) = tabs::strip_button_rect_in(width, tabs::StripButton::SplitStacked, bar_h);
    let (vx, vy, vw, vh) = tabs::strip_button_rect_in(width, tabs::StripButton::Split, bar_h);
    vec![
        ("find", fx, fy, fw, fh),
        ("new-tab", nx, ny, nw, nh),
        ("split-stacked", ax, ay, aw, ah),
        ("split", vx, vy, vw, vh),
    ]
}

fn strip_control_rect(x: i32, y: i32, w: u32, h: u32) -> (i32, i32, u32, i32) {
    let (cx, cy, cw, ch) = crate::titlerow::strip_control_rect(x, y, w, h);
    (cx, cy, cw, ch as i32)
}

fn render(tabs: &TabManager, theme: &Theme) -> Renderer {
    let mut buf = Renderer::new_scaled(W, H, SCALE);
    let mut font = FontCache::new(13.0);
    draw_frame(&mut buf, theme, &mut font, tabs);
    buf
}

/// A pixel of a rendered frame at logical (x, y).
fn pixel(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let pw = buf.size_px().0;
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(buf.px(y) as usize) * pw as usize + buf.px(x) as usize])
}

fn lum(c: [u8; 3]) -> i32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32).round() as i32
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

/// BL5292 (loop #66): every strip control is the same capsule — the same height, inside the strip, and
/// filled by ONE flat layer of `fg` at STRIP_CTRL_ALPHA over the strip, which is all the review's
/// "consistent capsule geometry" and "another material" asks for.
#[test]
fn bl5292_loop66_every_strip_control_is_one_flat_capsule() {
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), W, H);
    tabs.new_tab(&TermConfig::default());
    let buf = render(&tabs, &theme);

    let fg = theme.token("fg").unwrap_or(theme.fg);
    let ground = strip_glass_fill(&theme, theme.token("surface").unwrap_or(theme.panel));
    let want = sankasi_toolkit::anim::mix(ground, fg, crate::titlerow::STRIP_CTRL_ALPHA);

    for (name, x, y, bw, bh) in control_rects(&tabs, W) {
        let (cx, cy, cw, ch) = strip_control_rect(x, y, bw, bh);
        assert_eq!(ch, crate::titlerow::STRIP_CTRL_H as i32, "{name}: every control's capsule is the same height");
        assert_eq!(cw, bw, "{name}: the capsule spans its target's width");
        assert!(cy >= 0 && (cy + ch) as u32 <= tabs::tab_bar_h(), "{name}: the capsule sits inside the strip");
        // a glyph-free band 4 px inside the capsule's left edge (radius 8 ends and the centred glyph leave it clean)
        for dy in 6..(ch - 6) {
            let got = pixel(&buf, cx + 4, cy + dy);
            assert!(
                near(got, want, 1),
                "{name}: capsule interior at +{dy} px is {got:?}, expected the single flat fill {want:?} over the strip {ground:?}"
            );
        }
    }
}

/// BL5292 (loop #66): no bevel. `liquid_rim` lit a control's top-left edge (up to 0.38 white) and
/// `liquid_bottom_shadow` darkened its bottom 10 px — the metal-plate look. The shared capsule's top,
/// middle and bottom bands agree within one luminance level.
#[test]
fn bl5292_loop66_the_capsules_carry_no_metallic_bevel() {
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), W, H);
    // BL5292 (loop #95): two sessions, so the strip's capsules are painted. With one session the app paints the
    // single-session title row (BL9984) and no capsule exists in the band, so the check read flat fill and the session
    // identity that now sits clear of the traffic lights tripped it instead.
    tabs.new_tab(&TermConfig::default());
    tabs.new_tab(&TermConfig::default());
    let buf = render(&tabs, &theme);

    for (name, x, y, bw, bh) in control_rects(&tabs, W) {
        let (cx, cy, _, ch) = strip_control_rect(x, y, bw, bh);
        let band = |from: i32, to: i32| {
            let mut s = 0i32;
            let mut n = 0i32;
            for dy in from..to {
                s += lum(pixel(&buf, cx + 4, cy + dy));
                n += 1;
            }
            s / n.max(1)
        };
        let top = band(2, 5);
        let mid = band(ch / 2 - 1, ch / 2 + 2);
        let bottom = band(ch - 5, ch - 2);
        assert!((top - mid).abs() <= 1, "{name}: the capsule's top band ({top}) must not out-light its middle ({mid}) — no rim light");
        assert!((mid - bottom).abs() <= 1, "{name}: the capsule's bottom band ({bottom}) must not fall under its middle ({mid}) — no bottom shadow");
    }
}

/// BL5292 (loop #66): one hover treatment for every strip control — the shared capsule's wash, the same
/// on the new tab and on a split.
#[test]
fn bl5292_loop66_hover_is_one_treatment_for_every_control() {
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), W, H);
    tabs.new_tab(&TermConfig::default());
    let rest = render(&tabs, &theme);

    let at = |name: &str| {
        let (_, x, y, bw, bh) = control_rects(&tabs, W).into_iter().find(|c| c.0 == name).unwrap();
        let (cx, cy, _, ch) = strip_control_rect(x, y, bw, bh);
        (pixel(&rest, cx + 4, cy + ch / 2), cx + 4, cy + ch / 2)
    };
    let (n0, nx, ny) = at("new-tab");
    let (s0, sx, sy) = at("split");

    tabs.hover_new = true;
    let hovered_new = render(&tabs, &theme);
    tabs.hover_new = false;
    tabs.hover_strip = Some(tabs::StripButton::Split);
    let hovered_split = render(&tabs, &theme);

    let n1 = pixel(&hovered_new, nx, ny);
    let s1 = pixel(&hovered_split, sx, sy);
    assert_ne!(n0, n1, "the new-tab capsule changes under hover");
    assert_ne!(s0, s1, "the split capsule changes under hover");
    let delta = |a: [u8; 3], b: [u8; 3]| (0..3).map(|k| b[k] as i32 - a[k] as i32).collect::<Vec<_>>();
    let (dn, ds) = (delta(n0, n1), delta(s0, s1));
    assert!(
        dn.iter().zip(ds.iter()).all(|(a, b)| (a - b).abs() <= 2),
        "both controls' hover washes are the same: new-tab {dn:?}, split {ds:?}"
    );
    // the wash is the hover ink over the capsule, not an opaque plate: the capsule fill still shows through
    let hover = theme.token("hover").unwrap_or(theme.hover);
    let fg = theme.token("fg").unwrap_or(theme.fg);
    let ground = strip_glass_fill(&theme, theme.token("surface").unwrap_or(theme.panel));
    let filled = sankasi_toolkit::anim::mix(ground, fg, crate::titlerow::STRIP_CTRL_ALPHA);
    let want = sankasi_toolkit::anim::mix(filled, hover, crate::titlerow::STRIP_CTRL_HOVER_ALPHA);
    assert!(near(n1, want, 1), "hovered new tab is {n1:?}, expected the shared wash {want:?}");
}

/// BL5292 (loop #66): the tab's close glyph carries the shared strip ink (the review's "uneven visual
/// weight": a full-strength white X beside dimmed control glyphs), and it holds 3:1 on both grounds the
/// close sits on — the strip and the active tab's washed ground.
#[test]
fn bl5292_loop66_the_close_glyph_carries_the_shared_strip_ink() {
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), W, H);
    tabs.new_tab(&TermConfig::default());

    let close_ink = crate::titlerow::strip_close_ink(&theme);
    let shared = crate::titlerow::strip_glyph_ink(&theme);
    let strip = theme.token("titlebar").unwrap_or(theme.panel);
    let active_ground = sankasi_toolkit::anim::mix(strip, [255, 255, 255], 0.18);
    assert!(
        sankasi_toolkit::standard::contrast(close_ink, strip) >= 3.0
            && sankasi_toolkit::standard::contrast(close_ink, active_ground) >= 3.0,
        "the close ink {close_ink:?} must hold 3:1 on the strip {strip:?} and the active tab {active_ground:?}"
    );

    // pixels: the active tab's close cross, drawn at full opacity while pressed
    tabs.pressed = Some((tabs.active_index(), true));
    let buf = render(&tabs, &theme);
    let layout = tabs.strip_layout(W);
    let (tx, tw) = layout[tabs.active_index()];
    let (cl, ct) = crate::titlerow::close_rect(tx, tw);
    let got = pixel(&buf, cl + tabs::CLOSE_HIT as i32 / 2, ct + tabs::CLOSE_HIT as i32 / 2);
    assert!(
        near(got, close_ink, 6),
        "the close cross centre is {got:?}, expected the shared strip ink {close_ink:?}"
    );
    assert_eq!(close_ink, shared, "the close and the other strip controls resolve to the same ink in the dark theme");
}