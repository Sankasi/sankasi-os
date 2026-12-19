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

/// BL5291 (loop #66, review 2026-12-16-2057 screen 10: "Icon styles vary between outlines and filled
/// artwork"): every mark the sidebar draws is the sidebar's own flat glyph - one slot, one ink - and no
/// icon-tile artwork is left in it. The destination rows, the Tools disclosure, the Network disclosure and the
/// collapse affordance all go through `draw_sidebar_glyph` at SIDEBAR_ICON_PAD / SIDEBAR_ICON_SLOT.
#[test]
fn bl5291_the_sidebar_draws_one_family_of_marks() {
    let src = include_str!("sidebar.rs");
    assert!(
        !src.contains("icon_tile::icon_glyph"),
        "the sidebar still draws icon-tile artwork ({} sites): a flat symbol beside filled tiles is the mix the review names",
        src.matches("icon_tile::icon_glyph").count()
    );
    let glyph_sites = src.matches("draw_sidebar_glyph(buf, icons, theme,").count();
    assert!(
        glyph_sites >= 4,
        "only {glyph_sites} marks go through the sidebar's one glyph: the destinations, the Tools disclosure, the Network disclosure and the collapse affordance must all be in that family"
    );
    // the rows and the marks share ONE slot, so a mark cannot be a different weight from the rows it sits beside
    let row = src.find("let pad: i32 = SIDEBAR_ICON_PAD;").expect("the row's icon pad");
    let _ = row;
    assert!(src.contains("let slot_size: i32 = SIDEBAR_ICON_SLOT;"), "the row's slot is the shared slot");
    assert!(src.contains("pub(crate) const SIDEBAR_ICON_PAD: i32 = 12;") && src.contains("pub(crate) const SIDEBAR_ICON_SLOT: i32 = 20;"), "the shared slot is defined");
}

/// BL5291 (loop #66, the row's own "History, Tools, and Network headings have weak contrast and hierarchy"):
/// ONE heading treatment. The Network group's disclosure header was set as ordinary row text (13 px, no
/// tracking) while Favourites/Locations/Tools went through the 11 px uppercase tracked heading; it is the same
/// treatment now, and it renders in the primary ink the other headings use.
#[test]
fn bl5291_every_heading_is_set_by_the_one_treatment() {
    let src = include_str!("sidebar.rs");
    let heads = src.matches("draw_heading_text(buf, font,").count();
    assert!(heads >= 2, "the headings are not all set by one function ({heads} call sites)");
    // draw_section_header delegates, so the group headings and the Network disclosure cannot drift apart
    let hdr = src.find("fn draw_section_header(").expect("draw_section_header");
    let body = &src[hdr..hdr + 400];
    assert!(body.contains("draw_heading_text(buf, font,"), "draw_section_header no longer sets the heading itself");

    // and on the shipped frame every heading - the group headings and the Network disclosure - is painted in
    // the primary ink, at its own column. The frame is 1000 px tall: the Network disclosure sits at rel y
    // ~782 (below places + collections + storage), off a 800 px frame, so the band would measure empty rail.
    let theme = Theme::dark();
    let buf = frame(1280, 1000);
    let (_, bh) = buf.size_px();
    let fg = theme.fg;
    let net_y = (crate::layout::sidebar_top() + Sidebar::new().network_header_rel_y()).clamp(0, bh as i32 - 40);
    // the heading's own pixels are set in the primary ink: the band must contain the ink itself (an 11 px
    // glyph has solid cores), not merely something lighter than the rail
    let closest = |y0: i32, y1: i32, x0: i32, x1: i32| -> (i32, [u8; 3]) {
        let mut best = (i32::MAX, [0u8; 3]);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = px(&buf, x, y);
                let d = diff(p, fg);
                if d < best.0 { best = (d, p); }
            }
        }
        best
    };
    // the heading's column: the label starts at card_x + 28 (x = 36) like the group headings do
    let net = closest(net_y, net_y + 28, 32, 200);
    assert!(
        net.0 <= 12,
        "the Network heading is not set in the primary ink {:?}: the closest pixel in its band is {:?} ({} away)",
        fg, net.1, net.0
    );
    // the group headings above it are set by the same call, in the same ink
    let group = closest(crate::layout::sidebar_top() + 8, crate::layout::sidebar_top() + 40, 24, 160);
    assert!(
        group.0 <= 12,
        "the group heading is not set in the primary ink {:?}: the closest pixel is {:?} ({} away)",
        fg, group.1, group.0
    );
    assert!(
        (net.0 - group.0).abs() <= 6,
        "the headings are set in different inks: Network {:?} ({} away), group {:?} ({} away)",
        net.1, net.0, group.1, group.0
    );
}


/// BL5291 (review 2026-12-18-0434 screen 7, item 7: "The bottom collapse chevron duplicates the header
/// affordance without a clear relationship"): the rail's last-row chevron is gone. The window header's
/// sidebar-left button is the ONE collapse/expand control (the Finder sidebar has no second affordance).
#[test]
fn bl5291_the_collapse_affordance_is_the_header_s_not_a_second_one_in_the_rail() {
    let src = include_str!("sidebar.rs");
    // no collapse glyph is drawn in the rail: the Tools and Network disclosures are chevron-down / chevron-right
    // keyed on their own state, and nothing else draws a chevron-left or chevron-right
    let collapse_chevrons: Vec<&str> = src.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter(|l| l.contains("\"chevron-left\"") || l.contains("\"chevron-right\""))
        .filter(|l| !l.contains("self.tools_expanded") && !l.contains("self.network_collapsed"))
        .collect();
    assert!(collapse_chevrons.is_empty(), "a collapse chevron is still drawn in the rail: {collapse_chevrons:?}");
    // and the control that remains is the header's, labelled for what it does
    let label = crate::toolbar::sidebar_toggle_label();
    assert!(label == "Show Sidebar" || label == "Hide Sidebar", "the header button lost its label: {label:?}");
}
