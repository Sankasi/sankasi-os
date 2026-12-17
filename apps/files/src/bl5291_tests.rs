//! BL5291 (defect/10-files-sidebar, P0) loop #39 (review 2026-12-16-0930, 2/5): "parallel vertical strips,
//! rectangular framing and the footer junction fragment it ... simplify the sidebar boundary and selected
//! Home row"; the macOS review adds "multiple rules and the weak Home selection", and the row itself lists
//! "This capture does not demonstrate a distinct sidebar expansion state". The sidebar carried a card inside
//! it (a rounded fill, a luminance gradient, a rim and an inner shadow) and a selected row drawn as a capsule
//! PLUS a rim on four edges PLUS a contact shadow — boundaries where the reference has one — and the
//! collapse chevron sat inside an `if !frosted` branch the shipped glass window never takes.
//! These tests render the SHIPPED frame path (crate::draw_frame) and measure the sidebar's pixels.

use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The whole Files frame at `w` (the shell's layout::set_window_w + draw_frame path), Home selected.
fn frame(w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    crate::controls::clear();
    crate::layout::set_window_w(w);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let model = crate::model::FileModel::new();
    let mut sidebar = Sidebar::new();
    sidebar.select_home();
    crate::draw_frame(
        &mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &Toolbar::new(), &ContentView::new(),
    );
    crate::layout::set_window_w(0);
    buf
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y as u32 * w + x as u32) as usize])
}

fn lum(c: [u8; 3]) -> i32 {
    (c[0] as i32 + c[1] as i32 + c[2] as i32) / 3
}

fn diff(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum()
}

/// ONE selected-row treatment (loop #39: "simplify ... selected Home row"; "multiple rules and the weak Home
/// selection"): the selected row is a single substantial filled band that reads against the sidebar, with
/// nothing drawn around it — no rule above, no rule below (the old capsule drew a 1 px rim on four edges plus
/// a contact shadow under it). The band is found by scanning the sidebar column, so the test does not depend
/// on the row's exact y.
#[test]
fn bl5291_the_selected_row_is_one_band_that_reads_and_has_no_rules_around_it() {
    let buf = frame(1280, 800);
    let sw = crate::layout::sidebar_w() as i32;
    let top = crate::layout::sidebar_top();
    let x = sw / 2;
    // The surface between the two rows: row 0's capsule ends and row 1's begins a few px apart, and the
    // gap between them is the sidebar's own backing.
    let surface = px(&buf, x, top + 68);
    let mut band: Option<(i32, i32)> = None;
    let mut start: Option<i32> = None;
    for y in (top + 34)..(top + 69) {
        let on = diff(px(&buf, x, y), surface) > 10;
        match (on, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => { band = Some((s, y)); break; }
            _ => {}
        }
    }
    let (b0, b1) = band.expect("the selected row paints no band in the sidebar column");
    assert!(
        b1 - b0 >= 18,
        "the selected row is a substantial band, not a rule: {b0}..{b1} ({} px)",
        b1 - b0
    );
    assert!(
        lum(px(&buf, x, (b0 + b1) / 2)) - lum(surface) >= 12 || lum(surface) - lum(px(&buf, x, (b0 + b1) / 2)) >= 12,
        "the selected row must read against the sidebar: capsule {:?} over the surface {surface:?}",
        px(&buf, x, (b0 + b1) / 2)
    );
    for (name, y) in [("above", b0 - 3), ("below", b1 + 1)] {
        let p = px(&buf, x, y);
        assert!(
            diff(p, surface) <= 8,
            "a line sits {name} the selected row: {p:?} against the sidebar's surface {surface:?}"
        );
    }
}

/// A distinct expansion state (the row: "This capture does not demonstrate a distinct sidebar expansion
/// state"): the sidebar's collapse chevron is painted on the SHIPPED (frosted) path too, and it is the
/// toolbar's own toggle target rather than decoration.
#[test]
fn bl5291_the_expansion_affordance_is_on_the_shipped_frosted_path() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::layout::set_window_w(1280);
    let sw = crate::layout::sidebar_w();
    let h = 700u32;
    let mut buf = Renderer::new(sw, h);
    buf.clear(theme.bg);
    let mut sidebar = Sidebar::new();
    sidebar.select_home();
    // the shipped path: draw_frosted, with the controls registry cleared first so the toggle
    // found below is the one the sidebar itself registered
    crate::controls::clear();
    sidebar.draw_frosted(&mut buf, &theme, &mut font, &mut icons, 0, sw, None);

    // the chevron sits 20 px above the sidebar's bottom edge, 20 px in from its right edge
    let mut ink = 0usize;
    for y in (h as i32 - 54)..(h as i32 - 22) {
        for x in (sw as i32 - 30)..(sw as i32 - 4) {
            if px(&buf, x, y) != px(&buf, 2, (h as i32 - 80)) {
                ink += 1;
            }
        }
    }
    assert!(
        ink > 12,
        "the sidebar's expansion chevron is not painted on the frosted path ({ink} px in its corner)"
    );

    // and it is a real target on that same path: Act::ToggleSidebar, the action the toolbar's button performs
    let toggles = crate::controls::all()
        .into_iter()
        .filter(|h| matches!(h.act, crate::controls::Act::ToggleSidebar))
        .count();
    crate::layout::set_window_w(0);
    assert!(
        toggles > 0,
        "the sidebar's chevron registers no toggle on the frosted path: the expanded/collapsed state has no target of its own"
    );
}