//! FX7: the Files window geometry that more than one part needs. The sidebar width comes from design/tokens.json
//! (`files.sidebar`: default, min, max); the person can drag its edge, which sets the live width (remembered in the
//! app state). Everything that used to hard-code 200 asks `sidebar_w()`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::Cell;
use sankasi_toolkit::titlebar_toolbar as titlebar_row;

const FALLBACK: (u32, u32, u32) = (232, 200, 320);
/// Height of the title row (the compositor's, or the unified title bar's) and of the toolbar under it.
pub const TITLE_H: i32 = 28;
/// BL1224: increased from 44 to 48 px for improved vertical breathing room
/// per design review 2026-11-27-0032 (Files toolbar felt cramped).
pub const TOOLBAR_H: i32 = 48;
/// BL1245: unified window controls and navigation share one primary header.
pub const HEADER_H: i32 = 36;
/// Width of the grab zone around the sidebar edge, in px on each side.
pub const GRAB: i32 = 4;

/// BL1712: below this window width (a half-screen tile) the sidebar collapses to icons.
pub const COLLAPSE_BELOW: u32 = 0;
/// Width of the icon-only sidebar.
pub const COLLAPSED_W: u32 = 56;

/// BL9174 (astra38/window-tiled-sidebar-intentional): below this sidebar width the
/// collapsed strip switches to an intentional icon rail with 48 px rows, unique
/// destination icons, and a restore button at the bottom. Wider collapsed sidebars
/// keep the existing compact-label strip.
pub const ICON_RAIL_W: u32 = 200;

/// BL9174: whether the sidebar should render the intentional icon rail instead of
/// the default collapsed strip. True when collapsed AND the sidebar width is below
/// ICON_RAIL_W (200 px).
pub fn icon_rail() -> bool {
    collapsed() && sidebar_w() < ICON_RAIL_W
}

/// Below this window width (a tiled half of a 1080p screen is 960) the window is "narrow": the sidebar and the inspector
/// take less of it so the list keeps a useful width.
pub const NARROW_BELOW: u32 = 1100;

thread_local! {
    static WIN_W: Cell<u32> = const { Cell::new(0) };
    static WIDTH: Cell<Option<u32>> = const { Cell::new(None) };
    static SAVED: Cell<Option<u32>> = const { Cell::new(None) };
    static UNIFIED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the client paints the 28 px title row using `sankasi_titlebar_v1`.
pub fn unified() -> bool {
    UNIFIED.with(|u| u.get())
}

pub fn set_unified(on: bool) {
    UNIFIED.with(|u| u.set(on));
}

/// Standalone toolbar height; unified window geometry comes from `toolbar_rect`.
pub fn toolbar_h() -> i32 {
    TOOLBAR_H
}

thread_local! {
    static INSET: Cell<u32> = const { Cell::new(72) };
    static BUTTONS_RIGHT: Cell<bool> = const { Cell::new(false) };
}

/// The width the compositor keeps clear for its round buttons at the left of the unified title row.
pub fn buttons_inset() -> u32 {
    INSET.with(|i| i.get())
}

pub fn set_buttons_inset(px: u32) {
    INSET.with(|i| i.set(px));
}

pub fn set_titlebar_buttons(buttons: sankasi_toolkit::titlebar::Buttons) {
    set_buttons_inset(buttons.inset);
    let side = buttons.side;
    BUTTONS_RIGHT.with(|side_| side_.set(side == sankasi_toolkit::titlebar::Side::Right));
    BUTTONS_SIDE.with(|side_| side_.set(side));
}

/// BL9958 (owner/unified-titlebar-toolbar): the window's one title row: what the compositor said about the buttons
/// (`sankasi_titlebar_v1`'s `buttons` event) and the window's width, which is all a row layout needs.
pub fn title_buttons() -> (sankasi_toolkit::titlebar::Buttons, u32) {
    (sankasi_toolkit::titlebar::Buttons {
        side: BUTTONS_SIDE.with(|s| s.get()),
        inset: buttons_inset(),
        row_height: TITLE_H as u32,
    }, WIN_W.with(|w| w.get()))
}

thread_local! {
    /// BL9958: the side the compositor's buttons stand on (the same fact `toolbar_rect` draws around).
    static BUTTONS_SIDE: Cell<sankasi_toolkit::titlebar::Side> = const { Cell::new(sankasi_toolkit::titlebar::Side::Left) };
}

/// BL9958: the row's content rectangle (x, y, w, h) in window coordinates: the traffic-light inset on the buttons' side,
/// the app's own margin on the other, the whole row tall.
pub fn title_content() -> (i32, i32, u32, u32) {
    let (b, width) = title_buttons();
    let (l, r) = sankasi_toolkit::titlebar::content_pads(b, titlebar_row::EDGE);
    (l as i32, 0, width.saturating_sub(l + r), b.row_height)
}

/// BL9958: the controls registered in the last frame that sit wholly inside the title row's content, as (x, w) ranges.
/// Draw and press agree on them: a press on one is a `RowHit::Item`, a press on any other part of the row moves the window.
pub fn title_controls() -> Vec<(i32, i32)> {
    let (cx, _, cw, _) = title_content();
    let (l, r) = (cx, cx + cw as i32);
    // The toolbar's drawn controls sit in the top `toolbar_h` px of the window (the row's band).
    let top = toolbar_h();
    crate::controls::all()
        .iter()
        // The drawn rect (visual) is the control's rectangle; the registered hit may be a larger target around it.
        .filter(|h| h.visual.y >= 0.0 && h.visual.y + h.visual.h <= top as f32 && h.visual.x >= l as f32 && h.visual.x + h.visual.w <= r as f32)
        .map(|h| (h.x, h.w))
        .collect()
}

/// Navigation shares the title row when unified; keep the advertised button
/// zone clear on either side. The standalone toolbar retains its padded row.
pub fn toolbar_rect(width: u32) -> (i32, i32, u32, u32) {
    if unified() {
        let inset = buttons_inset().min(width);
        let x = if BUTTONS_RIGHT.with(|side| side.get()) { 0 } else { inset as i32 };
        (x, 0, width.saturating_sub(inset), HEADER_H as u32)
    } else {
        (sidebar_w() as i32, TITLE_H, width.saturating_sub(sidebar_w()), TOOLBAR_H as u32)
    }
}

pub fn sidebar_top() -> i32 {
    if unified() { HEADER_H } else { TITLE_H }
}

/// Where optional strips and directory content begin below the primary header.
pub fn top_h() -> i32 {
    if unified() { HEADER_H } else { TITLE_H + toolbar_h() }
}

fn token(key: &str, fallback: u32) -> u32 {
    sankasi_ui::theme::tokens()
        .get("files")
        .and_then(|f| f.get("sidebar"))
        .and_then(|s| s.get(key))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(fallback)
}

pub fn sidebar_default() -> u32 {
    token("default", FALLBACK.0)
}
pub fn sidebar_min() -> u32 {
    token("min", FALLBACK.1)
}
pub fn sidebar_max() -> u32 {
    token("max", FALLBACK.2)
}

/// Whether the sidebar shows icons only: known once a frame has been drawn (the window loop sets the width).
/// BL10019: a width the person chose decides it (the strip they collapsed it to, or a wider one); else the window's width does.
pub fn collapsed() -> bool {
    if let Some(chosen) = WIDTH.with(|w| w.get()) {
        return chosen <= COLLAPSED_W;
    }
    // BL10047: Finder keeps its labelled sidebar at the normal 1000x620
    // launch size.  Only an explicit user collapse may create an icon rail.
    false
}

/// The sidebar's current width in px. A width the person dragged to wins; otherwise a window under 1000 px wide gets
/// the icon strip, and any other window the remembered or default width.
pub fn sidebar_w() -> u32 {
    if let Some(w) = WIDTH.with(|w| w.get()) {
        return w;
    }
    if collapsed() {
        return COLLAPSED_W;
    }
    SAVED.with(|w| w.get()).unwrap_or_else(|| if narrow() { sidebar_min() } else { sidebar_default() })
}

/// BL5290 (loop #92, review 2026-12-16-1915 item 9; owner rule of 15 Dec, BL9956): the ONE rectangle the compositor frosts —
/// the sidebar rail, the only window surface besides the top bar that may show the blurred wallpaper. It is the whole rail:
/// from the toolbar's bottom edge to the window's bottom edge, flush to the window's left edge, with no inset. The inset card
/// (12 px sides, 8 px top, 12 px bottom) that BL5165/BL9194 frosted here read in the capture as "multiple vertical strips, a
/// dark inner rectangle": a solid rail with a lighter rectangle floating inside it. Both the vibrancy registration in main and
/// the solid window-body fill in `body_rects` read this one rect, so the rail and the solid body never disagree about an edge.
pub fn sidebar_frost_rect(window_h: u32) -> (i32, i32, u32, u32) {
    let y = sidebar_top() as u32;
    let w = sidebar_w();
    let h = window_h.saturating_sub(y);
    (0, y as i32, w, h)
}

/// BL5290 (loop #92): the rectangles of the glass frame that take the SOLID window material — everything but the sidebar rail.
/// The toolbar band, the list body and the footer band are one surface here; the compositor frosts only `sidebar_frost_rect`.
/// `draw_frame` fills exactly these rects with `view::body_fill` — BL10000's owner solid body, #ffffff light and #1e1e1e
/// dark, in EVERY path and not only the glass pass — and it does so exempt from the glass pass's page-fill substitution
/// (`window_focus::with_solid_fill`), because in the light look #ffffff IS the light theme's page role and an ordinary fill
/// over the whole body was replaced by the glass key in both passes. A pixel painted with the same real colour in both the
/// black and the white pass has alpha 255 after `vibrancy::premultiplied_from_black_white`, so no toolbar, body or footer
/// pixel transmits the wallpaper.
pub fn body_rects(window_w: u32, window_h: u32) -> Vec<(i32, i32, u32, u32)> {
    let (fx, fy, fw, fh) = sidebar_frost_rect(window_h);
    let w = window_w as i32;
    let h = window_h as i32;
    let mut rects = Vec::new();
    // the band above the rail (the toolbar band, full width)
    if fy > 0 {
        rects.push((0, 0, window_w, fy as u32));
    }
    // the strip left of the rail, if any
    if fx > 0 {
        rects.push((0, fy, fx as u32, fh));
    }
    // the body and the footer band to the right of the rail
    let right_x = fx + fw as i32;
    if right_x < w {
        rects.push((right_x, fy, (w - right_x) as u32, (h - fy).max(0) as u32));
    }
    // whatever lies below the rail
    let bottom_y = fy + fh as i32;
    if bottom_y < h {
        let x0 = fx.max(0) as u32;
        rects.push((x0 as i32, bottom_y, (w - x0 as i32) as u32, (h - bottom_y) as u32));
    }
    rects
}

/// The width remembered from the last session: used by windows that are not collapsed, never forced on a half tile.
pub fn restore_sidebar_w(px: i64) {
    let v = px.clamp(sidebar_min() as i64, sidebar_max() as i64) as u32;
    SAVED.with(|w| w.set(Some(v)));
}

/// The width to remember for the next session (the dragged, restored or default width, never the icon strip).
pub fn saved_sidebar_w() -> u32 {
    WIDTH.with(|w| w.get()).or_else(|| SAVED.with(|w| w.get())).unwrap_or_else(sidebar_default)
}

/// The window's width as last drawn (the window loop sets it every frame), for the responsive sizes.
pub fn set_window_w(w: u32) {
    WIN_W.with(|c| c.set(w));
}

/// The window's width as last drawn (0 if no frame has been rendered yet).
pub fn window_w() -> u32 {
    WIN_W.with(|c| c.get())
}

/// Whether the window is narrow (a tiled half): known only once a frame has been drawn.
pub fn narrow() -> bool {
    let w = WIN_W.with(|c| c.get());
    w > 0 && w < NARROW_BELOW
}

/// Set the width (a drag or a restored value), clamped to the token's min and max. Returns the width in effect.
pub fn set_sidebar_w(px: i64) -> u32 {
    let v = px.clamp(sidebar_min() as i64, sidebar_max() as i64) as u32;
    WIDTH.with(|w| w.set(Some(v)));
    v
}

/// BL10019: down to the icon strip. [`set_sidebar_w`] stops at the drag minimum, so the sidebar button could never hide the sidebar.
pub fn collapse_sidebar() {
    WIDTH.with(|w| w.set(Some(COLLAPSED_W)));
}

/// Back to the token default (tests, double-click on the edge).
pub fn reset_sidebar_w() {
    WIDTH.with(|w| w.set(None));
    SAVED.with(|w| w.set(None));
}

/// Width of the preview pane, or zero when it would crowd out the file list.
/// Keep the preview preference so widening the window restores the inspector.
pub fn inspector_w() -> u32 {
    let pane = if narrow() {
        260
    } else {
        // BL9462 (astra53/files-metadata-inspector): fallback reduced from 300 to 240 px.
        sankasi_ui::theme::tokens().get("files").and_then(|f| f.get("inspector")).and_then(|s| s.get("default")).and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or(240)
    };
    let width = window_w();
    let minimum_list = 240 + 2 * space(3) as u32;
    if width > 0 && width.saturating_sub(sidebar_w()) < pane + minimum_list {
        0
    } else {
        pane
    }
}

/// A spacing step from design/tokens.json `space` (1 = 4 px, 2 = 8, 3 = 12, 4 = 16, ...), 0 for an unknown step.
pub fn space(step: u32) -> i32 {
    sankasi_ui::theme::tokens()
        .get("space")
        .and_then(|s| s.get(step.to_string()))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or(match step { 1 => 4, 2 => 8, 3 => 12, 4 => 16, _ => 0 })
}

/// The fill of a field, pill or chip that sits on `base` (the strip or toolbar behind it): the theme's `input` token, but
/// never so close to `base` that the shape disappears (the light theme's input is nearly the toolbar colour): below 1.12:1 it
/// is pushed toward black on a light base and toward white on a dark one until the shape is visible.
pub fn input_fill(theme: &sankasi_ui::theme::Theme, base: [u8; 3]) -> [u8; 3] {
    use sankasi_ui::theme::{contrast, luminance};
    let tok = theme.token("input").unwrap_or(base);
    if contrast(tok, base) >= 1.12 {
        return tok;
    }
    let toward = if luminance(base) > 0.4 { [0, 0, 0] } else { [255, 255, 255] };
    for step in 1..=20 {
        let c = sankasi_toolkit::anim::mix(base, toward, step as f32 * 0.01);
        if contrast(c, base) >= 1.12 {
            return c;
        }
    }
    tok
}

/// Whether window x lies on the sidebar's draggable edge.
pub fn on_edge(x: i32) -> bool {
    (x - sidebar_w() as i32).abs() <= GRAB
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_comes_from_the_tokens_and_is_clamped() {
        reset_sidebar_w();
        assert_eq!(sidebar_w(), 232);
        assert_eq!(set_sidebar_w(10), 200, "never narrower than the minimum");
        assert_eq!(set_sidebar_w(5000), 320);
        assert_eq!(set_sidebar_w(250), 250);
        reset_sidebar_w();
    }

    #[test]
    fn edge_zone_is_around_the_divider() {
        reset_sidebar_w();
        let w = sidebar_w() as i32;
        assert!(on_edge(w) && on_edge(w - GRAB) && on_edge(w + GRAB));
        assert!(!on_edge(w - GRAB - 1) && !on_edge(w + GRAB + 1));
    }
}

#[cfg(test)]
mod input_fill_tests {
    use super::*;
    use sankasi_ui::theme::{contrast, Theme};

    #[test]
    fn fields_stay_visible_on_the_toolbar_in_light_and_dark() {
        for theme in [Theme::dark(), Theme::light()] {
            let surface = theme.token("surface").unwrap_or(theme.bg);
            let f = input_fill(&theme, surface);
            assert!(contrast(f, surface) >= 1.1, "field {f:?} on {surface:?} reaches only {:.2}:1", contrast(f, surface));
        }
    }
}

#[cfg(test)]
mod narrow_tests {
    use super::*;

    #[test]
    fn a_tiled_half_gets_the_narrow_sidebar_and_inspector_a_wide_window_keeps_the_defaults() {
        reset_sidebar_w();
        set_window_w(0);
        assert_eq!(sidebar_w(), 232, "unknown width: the token default");
        set_window_w(1920);
        // BL9462 (astra53/files-metadata-inspector): inspector default reduced from 300 to 240 px.
        assert_eq!((sidebar_w(), inspector_w(), narrow()), (232, 240, false));
        set_window_w(960);
        // BL10047: a normal/tiled window keeps the Finder-style labelled sidebar;
        // only an explicit user collapse may turn it into an icon rail.
        assert_eq!((sidebar_w(), inspector_w(), narrow()), (200, 260, true), "normal window: labelled sidebar remains visible");
        set_window_w(1050);
        assert_eq!((sidebar_w(), inspector_w(), narrow()), (200, 260, true), "just above the collapse point: the narrow sidebar");
        set_window_w(960);
        // a width the person dragged to wins in any window
        set_sidebar_w(280);
        assert_eq!(sidebar_w(), 280);
        reset_sidebar_w();
        set_window_w(0);
    }
}

/// BL3793: the one band's surface: the toolbar's, which the contextual prompts (Reopen, Trash, sign-in, chips) share, so toolbar and prompt are one band.
pub fn band_bg(theme: &sankasi_ui::theme::Theme) -> [u8; 3] {
    let surface = theme.token("surface").unwrap_or(theme.bg);
    if unified() {
        let light = sankasi_ui::theme::luminance(theme.bg) > 0.4;
        sankasi_toolkit::anim::mix(surface, if light { [0, 0, 0] } else { [255, 255, 255] }, 0.055)
    } else {
        surface
    }
}
