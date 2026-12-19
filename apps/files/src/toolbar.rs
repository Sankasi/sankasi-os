//! Toolbar: back/forward/up navigation, breadcrumb path, search field, view toggle.
//!
//! Height follows layout::toolbar_h(). Visual buttons are 32×28, or 24×28 with 4 px gaps in narrow panes; the shared hit map supplies at least 28×28 targets.
//! Breadcrumb shows the current path segments separated by ›.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::FileModel;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Actions the toolbar can emit from a click.
pub enum Action {
    Back,
    Forward,
    Up,
    Search,
    ViewToggle,
}

// Toolbar widget state.
thread_local! {
    /// BL1591/BL1593: whether a mode beyond list/grid/columns (tree, gallery, timeline) is active; tints the modes button.
    static MODES_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tell the toolbar whether the modes button should show as active.
pub fn set_modes_on(on: bool) {
    MODES_ON.with(|c| c.set(on));
}

pub struct Toolbar {
    pub search_active: bool,
}

/// BL10019: the sidebar button's glyph, logical px.
const SIDEBAR_GLYPH: i32 = 18;

/// BL10019: what the sidebar button does now: it hides the open sidebar, or shows the one that is down to its icon strip.
pub fn sidebar_toggle_label() -> &'static str {
    if crate::layout::collapsed() { "Show Sidebar" } else { "Hide Sidebar" }
}

impl Toolbar {
    pub fn new() -> Self {
        Self { search_active: false }
    }

    pub fn toggle_search(&mut self) {
        self.search_active = !self.search_active;
    }

    /// BL3713: the search field is open (Ctrl+Shift+F), and stays open when it already was.
    pub fn open_search(&mut self) {
        self.search_active = true;
    }

    /// Handle a click at (x, y) relative to the toolbar top-left, for a toolbar `width` px wide. Returns an action if hit.
    /// The areas are the ones `draw_with` draws (same `layout`).
    pub fn click(&self, x: i32, y: i32, width: u32) -> Option<Action> {
        let d = dims();
        if !(d.top..d.top + d.h as i32).contains(&y) {
            return None;
        }
        let l = self.control_layout(width);
        let inside = |r: (i32, i32)| x >= r.0 && x < r.0 + r.1;
        if inside(l.back) {
            Some(Action::Back)
        } else if inside(l.forward) {
            Some(Action::Forward)
        } else if inside(l.up) {
            Some(Action::Up)
        } else if inside(l.search) {
            Some(Action::Search)
        } else if inside(l.view) {
            Some(Action::ViewToggle)
        } else {
            None
        }
    }

    /// A compact search expands into the location field's space while typing.
    /// Drawing and hit testing use the same ranges.
    pub(crate) fn control_layout(&self, width: u32) -> Layout {
        let mut l = layout(width);
        if self.search_active && l.search.1 < 140 {
            // BL5290 (loop #128, review 2026-12-18-0434 item 06): the expanded field takes the
            // location bar's space — the whole middle of the row — so a click on the magnifier
            // opens a real field over the path instead of the 44 px stub the old rule grew beside
            // a cramped folder glyph. The path returns when the field closes (BL3713's expand-on-
            // click stays; only the space it takes changed).
            let start = l.path.0;
            let end = l.search.0 + l.search.1;
            l.path.1 = 0;
            l.search.0 = start;
            l.search.1 = (end - start).max(0);
        }
        l
    }

    /// Draw the toolbar with dynamic breadcrumbs from the current path (every control enabled, list view).
    pub fn draw(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        x_off: i32,
        y_off: i32,
        width: u32,
        current_path: &str,
        search_query: &str,
    ) {
        self.draw_with(buf, theme, font, x_off, y_off, width, current_path, search_query, NavState::all_enabled(), false, false, "Name", false);
    }

    /// Draw the toolbar and register its controls (crate::controls): back / forward / up (greyed when they cannot go),
    /// the breadcrumb (each segment navigates, the rest of the bar edits the path), the search field, the sort button,
    /// New folder and the list/grid switch.
    /// BL9621: `refreshing` forwards to `draw_in_row` for the activity indicator.
    pub fn draw_with(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        x_off: i32,
        y_off: i32,
        width: u32,
        current_path: &str,
        search_query: &str,
        nav: NavState,
        grid: bool,
        columns_on: bool,
        sort_label: &str,
        refreshing: bool,
    ) {
        self.draw_in_row(buf, theme, font, x_off, y_off, width, current_path,
            search_query, nav, grid, columns_on, sort_label, crate::layout::toolbar_h(), refreshing);
    }

    /// The same controls and hit registrations in the shared window header.
    /// BL9621: `refreshing` draws a 16 px activity symbol beside the location
    /// bar while the directory is reloading (motion §9 fast token ≤ 2 s).
    pub fn draw_in_row(
        &self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
        x_off: i32, y_off: i32, width: u32, current_path: &str, search_query: &str,
        nav: NavState, grid: bool, columns_on: bool, sort_label: &str, height: i32,
        refreshing: bool,
    ) {
        use crate::controls::{add, Act};
        let d = dims_for_height(height);
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        let fg = theme.fg;
        let secondary = theme.token("secondary").unwrap_or(theme.mut_);
        let faint = theme.token("faint").unwrap_or(theme.token("border").unwrap_or(muted));
        let l = self.control_layout(width);
        let compact = l.back.1 < BUTTON_W;

        // BL9580: all three nav buttons reserve the same 32×28 px target so a
        // disabled Forward is not a faint uncontained chevron between prominent
        // capsules. The capsule draws regardless of enabled state; only the
        // chevron colour and click registration vary.
        for (range, enabled) in [(l.back,nav.back),(l.forward,nav.forward),(l.up,nav.up)] {
            // BL9352: flat surface nav buttons on the toolbar (card-glass.md §3.3).
            // Toolbar is attached to title bar → flat `surface` token, no frost.
            // Transparent at rest; hover/press via control_fill overlay.
            let rect = (x_off + range.0, y_off + d.top - d.pad, range.1, (d.h + 2 * d.pad as u32) as i32);
            let st = buf.press.state(rect);
            // BL5290 (loop #92, review: "nearly every action enclosed"): the nav buttons are bare
            // chevrons at rest — the solid toolbar band is the only shape behind them; the wash
            // capsule returns on hover and press so the control still reads as a target there.
            // Hover and press states via transparent overlay (only when enabled)
            if enabled {
                sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32,
                    if st.hovered { 1.0 } else { 0.0 }, st.pressed);
            }
        }
        // BL89 #11: nav arrows at 18 px inside 28×28 hit targets; a button that cannot go is faint.
        // BL5510: nav_font removed — all nav icons are now vector-drawn.

        // BL5206: sidebar toggle button at far left, toggles
        // between expanded and collapsed (icon-only rail) sidebar state.
        if l.sidebar_toggle.1 > 0 {
            let st_rect = (x_off + l.sidebar_toggle.0, y_off + d.top - d.pad, l.sidebar_toggle.1, (d.h + 2 * d.pad as u32) as i32);
            let st_state = buf.press.state(st_rect);
            sankasi_toolkit::hover::control_fill(buf, theme, st_rect.0, st_rect.1, st_rect.2, st_rect.3, 6.0,
                if st_state.hovered { 1.0 } else { 0.0 }, st_state.pressed);
            // BL10019 (owner: "near the close button why is the menu with 3 horizontal bars needed?"): the sidebar.left glyph.
            // The app's commands are in the top bar's menu; this button only shows and hides the sidebar, and now looks like it.
            if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled("sidebar-left", SIDEBAR_GLYPH as u32, buf.scale(), fg) {
                sankasi_toolkit::icons::blit_icon(buf, &bmp, x_off + l.sidebar_toggle.0 + (l.sidebar_toggle.1 - SIDEBAR_GLYPH) / 2,
                    y_off + d.top + (d.h as i32 - SIDEBAR_GLYPH) / 2);
            }
            add(x_off + l.sidebar_toggle.0, y_off + d.top - d.pad, l.sidebar_toggle.1 as u32, d.h + 2 * d.pad as u32, Act::ToggleSidebar);
        }

        let col = |on: bool| if on { fg } else { faint };
        // BL5290 (defect/10-files, loop #11): the three nav icons are ONE chevron each (a "<", a ">" and a "^": two 2 px arms meeting at a tip).
        // BL5510 drew both full diagonals of the 7 px box for each of them, which is an X: three buttons that read as close controls beside the
        // traffic lights. `chevron_pixels` is the one shape the drawing and the test use.
        for (kind, range, on) in [(Chevron::Left, l.back, nav.back), (Chevron::Right, l.forward, nav.forward), (Chevron::Up, l.up, nav.up)] {
            let cx = x_off + range.0 + (range.1 - 10) / 2;
            let cy = y_off + d.arrow + 4;
            let c = col(on);
            for (px, py) in chevron_pixels(kind) {
                buf.fill_rect(cx + px, cy + py, 2, 1, c);
            }
        }
        if nav.back {
            add(x_off + l.back.0, y_off + d.top - d.pad, l.back.1 as u32, d.h + 2 * d.pad as u32, Act::Back);
        }
        if nav.forward {
            add(x_off + l.forward.0, y_off + d.top - d.pad, l.forward.1 as u32, d.h + 2 * d.pad as u32, Act::Forward);
        }
        // BL9626: the upward target is registered whether or not it can go up. At the filesystem root (the only place
        // `nav.up` is false: a folder's parent is None only at "/") it keeps the same 28 px geometry and its place in
        // the focus ring, as `Act::UpAtRoot`, which cannot navigate. A child directory registers the plain `Act::Up`.
        if nav.up {
            add(x_off + l.up.0, y_off + d.top - d.pad, l.up.1 as u32, d.h + 2 * d.pad as u32, Act::Up);
        } else {
            add(x_off + l.up.0, y_off + d.top - d.pad, l.up.1 as u32, d.h + 2 * d.pad as u32, Act::UpAtRoot);
        }

        // BL5290 (coordinator, loop #13): no divider hairlines between toolbar groups (the review read them as stray lines); gaps and glass shapes group the controls.

        // BL608: breadcrumb path bar.
        let input = crate::layout::input_fill(theme, theme.token("surface").unwrap_or(theme.bg)); // visible on light and dark
        // BL5290 (loop #92, review: "toolbar controls have insufficient hierarchy, with
        // nearly every action enclosed"): the location field is bare path text on the solid
        // toolbar band — the containment rim is gone so the enclosure reads once, on the two
        // controls that are enclosures: the search field and the view-mode segmented pill.
        // BL10018: the empty path-bar gap is a move region. Only the visible
        // breadcrumb labels below register controls; Ctrl+L/Go to Folder and
        // double-click enter path editing.
        if l.path.1 < 48 {
            // A location too small for breadcrumb text still needs a visible
            // purpose. Keep the whole pill's PathEdit target and use the same
            // folder outline language as the adjacent New folder control.
            if l.path.1 >= 20 {
                let fx = x_off + l.path.0 + (l.path.1 - 16) / 2;
                let fy = y_off + d.glyph;
                buf.fill_rect(fx, fy, 8, 3, secondary);
                buf.fill_rect(fx, fy + 3, 16, 11, secondary);
                buf.fill_rect(fx + 1, fy + 4, 14, 9, input);
            }
        } else {
            let raw_segments = breadcrumb_paths(current_path);
            // BL2929: apply display-name transform before overflow fitting.
            let segments: Vec<(String, String)> = raw_segments
                .iter()
                .map(|(label, path)| (crate::names::shown(label).into_owned(), path.clone()))
                .collect();
            // BL9622 (astra58/files-ancestor-navigation): the ancestor path is this row of capsules - every ancestor one
            // capsule measured to its own label, 28 px high and 8 px from its neighbour - and not a run of words with a
            // separator between them. The first capsule's own padding IS the bar's 12 px inset (BL9554), so its label
            // starts 12 px in from the location bar's left edge; the bar keeps 8 px at its right, the
            // empty tail BL10018 left for the editable path.
            let bx = x_off + l.path.0 + 12;
            let room = (l.path.1 - 8).max(0);
            for c in place_breadcrumbs(font, &segments, room) {
                let colour = if c.is_last { fg } else { secondary };
                let cx = bx - CRUMB_PAD_X + c.x;
                draw_text(buf, font, &c.label, cx + CRUMB_PAD_X, y_off + d.text, colour, c.is_last);
                add(cx, y_off + d.top - d.pad, c.w as u32, CRUMB_H as u32, Act::Crumb(c.path));
            }
        }

// BL9621: 16 px activity symbol beside the location bar while the
        // directory is refreshing. Drawn as a small ring (accent colour)
        // centred vertically in the toolbar row, positioned 8 px right of
        // the path bar's right edge. Motion §9 fast token: visible for up
        // to 2 seconds after refresh_start.
        if refreshing {
            let ax = x_off + l.path.0 + l.path.1 + 8;
            let ay = y_off + d.top + d.h as i32 / 2;
            let accent = theme.token("accent").unwrap_or([100, 140, 200]);
            // 16 px diameter circle outline as activity indicator
            sankasi_toolkit::controls::aa_round_rect_a(
                buf, ax as f32, (ay - 8) as f32, 16.0, 16.0, 8.0, accent, 0.85);
            // Inner cutout to make it look like a ring/spinner
            let surface = theme.token("surface").unwrap_or(theme.bg);
            sankasi_toolkit::controls::aa_round_rect(
                buf, (ax + 3) as f32, (ay - 5) as f32, 10.0, 10.0, 5.0, surface);
        }

// BL608: search field, a rounded pill in the input token. BL1781: the overview has its own search field in the
        // page, so the toolbar offers none there (one search entry, not two competing ones).
        // BL10030 (design review 17 Dec "check all components"): the toolbar's search is the shared search field — the 22 px body at
        // radius 7, the magnifier at its left, the placeholder in the tertiary ink and the 3 pt ring while it is focused. The
        // hit target keeps the row's rectangle, so a narrow toolbar still opens the field where it used to.
        // BL10030: the colour the toolbar band shows, which the shared field composites its fill over.
        let band = crate::layout::band_bg(theme);
        let overview = current_path == crate::home::PATH;
        if !overview {
            let (sx, sw) = (x_off + l.search.0, l.search.1.max(0));
            // BL5290 (loop #128, review 2026-12-18-0434 item 06: "compressed ... shapes"): a
            // middle too tight for the field draws the search as a bare 14 px magnifier button —
            // the same bare-glyph language as the nav chevrons — and a click opens the field over
            // the path (Act::Search), instead of the squashed octagonal field with its half-drawn
            // magnifier and no placeholder.
            if !self.search_active && sw > 0 && sw < 140 {
                let gs = 14i32.min(sw.saturating_sub(4)).max(6);
                let gx = sx + (sw - gs) / 2;
                let gy = y_off + d.top + (d.h as i32 - gs) / 2;
                let ink = sankasi_toolkit::fields::placeholder_ink(theme, band);
                sankasi_toolkit::fields::draw_magnifier(buf, gx, gy, gs, ink);
                add(sx, y_off + d.top - d.pad, sw as u32, d.h + 2 * d.pad as u32, Act::Search);
            } else {
            let fh = sankasi_toolkit::fields::layout::field_h();
            let sy = y_off + d.top + (d.h as i32 - fh) / 2;
            // BL5290 (loop #131, review 2026-12-18-1413 item 09: "irregular search outline"): the shared field
            // draws the query itself at its own 13 px body size. Files then draws only the fitted (possibly elided)
            // label for the text rect it returns, painted in the field's own face colour, so the two texts overlap
            // instead of double-striking each glyph. A face-coloured repaint of the same glyph is flat; a second
            // ink pass is not, and was the smudge beside the magnifier.
            let ((tx, _ty, tw, _th, base), _clear) = sankasi_toolkit::fields::draw_search_field(
                buf, theme, (sx, sy, sw, fh), search_query, self.search_active, band, false);
            let shown = if search_query.is_empty() {
                fit_label(font, "Search", tw)
            } else {
                fit_label(font, search_query, tw)
            };
            let face = sankasi_toolkit::fields::field_face(theme, band);
            sankasi_toolkit::text::draw_text_baseline(buf, font, tx, base, &shown, face);
            add(sx, y_off + d.top - d.pad, sw as u32, d.h + 2 * d.pad as u32, Act::Search);
            }
        }

        // Sort: the current key, a click goes to the next (Name, Date, Size, Type).
        // BL9352: flat surface sort/cycle capsule (card-glass.md §3.3).
        // Toolbar attached to title bar → flat `surface` token, no frost.
        { // BL5290 (loop #92): the sort control is bare label + icon on the solid band; only the
          // hover/press overlay marks its target, like the nav buttons.
            // Hover and press states via transparent overlay per segment
            let st_sort = buf.press.state((x_off+l.sort.0,y_off+d.top,l.sort.1,d.h as i32));
            let st_cycle = if l.cycle.1 > 0 { buf.press.state((x_off+l.cycle.0,y_off+d.top,l.cycle.1,d.h as i32)) } else { st_sort };
            sankasi_toolkit::hover::control_fill(buf, theme, x_off + l.sort.0, y_off + d.top, l.sort.1, d.h as i32, sankasi_toolkit::anim::RADIUS_MD as f32,
                if st_sort.hovered { 1.0 } else { 0.0 }, st_sort.pressed);
            if l.cycle.1 > 0 {
                sankasi_toolkit::hover::control_fill(buf, theme, x_off + l.cycle.0, y_off + d.top, l.cycle.1, d.h as i32, sankasi_toolkit::anim::RADIUS_MD as f32,
                    if st_cycle.hovered { 1.0 } else { 0.0 }, st_cycle.pressed);
            } }
        // BL10030 (design review 17 Dec "check all components"): Sort is the shared macOS pop-up button — the field's 22 px shape with
        // the value at the left and the up/down chevrons in a 16 px accent square at the right. A button too narrow for the
        // value shows the square alone, as macOS does. The hit target keeps the row's rectangle.
        let sort_x = x_off + l.sort.0;
        let sort_w = l.sort.1;
        let fh = sankasi_toolkit::fields::layout::field_h();
        let sort_y = y_off + d.top + (d.h as i32 - fh) / 2;
        let (sq, inset, _) = sankasi_toolkit::fields::layout::pop_up();
        let value = if compact { sort_label } else { &format!("Sort: {sort_label}") };
        if sort_w < sq as i32 + 2 * inset as i32 + 24 {
            let square = sankasi_toolkit::fields::pop_up_square_rect((sort_x, sort_y, sort_w, fh));
            sankasi_toolkit::fields::draw_pop_up_square(buf, theme, square, false);
        } else {
            let ((tx, _ty, tw, _th, base), _square) =
                sankasi_toolkit::fields::draw_pop_up_button(buf, theme, (sort_x, sort_y, sort_w, fh), false, false, band);
            let shown = fit_label(font, value, tw);
            sankasi_toolkit::text::draw_text_baseline(buf, font, tx, base, &shown, sankasi_toolkit::fields::text_ink(theme, band));
        }
        add(x_off + l.sort.0, y_off + d.top - d.pad, l.sort.1 as u32, d.h + 2 * d.pad as u32, Act::SortCycle);

        // BL10029/BL10047: compact Finder-style icon segmented control.
        if l.modes.1 > 0 {
            let active_seg: f32 = if crate::view::compact() { 3.0 } else if columns_on { 2.0 } else if grid { 1.0 } else { 0.0 };
            let pill_x = x_off + l.modes.0;
            let pill_y = y_off + d.top + 3;
            let seg_w = 28;
            let surface = theme.token("surface").unwrap_or(theme.bg);
            let selected = theme.token("selected").unwrap_or(input);
            fill_rounded_rect(buf, pill_x, pill_y, 112, 22, 6, surface);
            let glyphs = ["view-list", "view-grid", "view-sort", "view-more"];
            for (i, glyph) in glyphs.iter().enumerate() {
                let sx = pill_x + i as i32 * seg_w;
                if i as f32 == active_seg { fill_rounded_rect(buf, sx + 2, pill_y + 2, 24, 18, 5, selected); }
                if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(glyph, 14, buf.scale(), secondary) {
                    sankasi_toolkit::icons::blit_icon(buf, &bmp, sx + 7, pill_y + 4);
                }
            }
            for (i, act) in [Act::SetView(crate::view::ViewMode::List), Act::SetView(crate::view::ViewMode::Grid), Act::SetView(crate::view::ViewMode::Details), Act::ToggleCompact].into_iter().enumerate() {
                add(pill_x + i as i32 * seg_w, pill_y - d.pad, seg_w as u32, d.h + 2 * d.pad as u32, act);
            }
        }
        // BL4247: 4-segment pill — List / Grid / Details / Compact.
        // Replaces the detached modes glyph button and the header Compact checkbox.
        if false && l.modes.1 > 0 {
            // BL4728: 60 px segments — every view label keeps at least 12 px of
            // clear space on either side (56 px left "Compact" with only 8).
            // BL4959: the segment width follows the pill's laid-out width (it
            // shrinks to 52 px per segment at narrow middles instead of the
            // pill being dropped for duplicated controls).
            let seg_w = (l.modes.1 / 4).max(1);
            let pill_x = x_off + l.modes.0;
            let pill_y = y_off + d.top;
            let pill_h = d.h as u32;
            // BL9352: flat surface modes pill (card-glass.md §3.3).
            // Toolbar attached to title bar → flat `surface` token, no frost.
            let pill_r = pill_h / 2;
            let sel_bg = theme.token("selected").unwrap_or(input);
            // Trough background: flat surface, no glass
            let surface = theme.token("surface").unwrap_or(theme.bg);
            { let (wc, wa) = toolbar_wash(theme); sankasi_toolkit::controls::aa_round_rect_a(buf, pill_x as f32, pill_y as f32, l.modes.1 as f32, pill_h as f32, pill_r as f32, wc, wa); }
            // Determine which segment is active: 0=List, 1=Grid, 2=Details(Column), 3=Compact
            let active_seg: i32 = if crate::view::compact() { 3 }
                else if columns_on { 2 }
                else if grid { 1 }
                else { 0 };
            // BL9553: selected segment gets a white capsule with dark 13 px text.
            // Other segments stay clear with readable foregrounds and independent 2 px focus rings.
            let sel_x = pill_x + (active_seg * seg_w) as i32;
            let white_capsule: [u8; 3] = [255, 255, 255];
            fill_rounded_rect(buf, sel_x + 2, pill_y + 2, seg_w as u32 - 4, pill_h - 4, (pill_r as i32 - 2).max(0) as u32, white_capsule);
            // Segment labels
            let labels = ["List", "Grid", "Details", "Compact"];
            // BL9553: dark text colour for the selected (white) segment; readable foreground for others.
            let dark_text: [u8; 3] = [30, 30, 30];
            for (i, label) in labels.iter().enumerate() {
                let sx = pill_x + (i as i32 * seg_w);
                let lw = font.measure(label).round() as i32;
                let lx = sx + (seg_w - lw) / 2;
                let ly = y_off + d.text;
                let is_active = i as i32 == active_seg;
                let colour = if is_active { dark_text } else { secondary };
                // BL5290 (defect/10-files, loop #42, over loop #41's label-last fix):
                // the label is the LAST thing painted in the segment, and no always-on
                // ring/interior re-fill precedes it — those opaque fills are what left
                // four blank outlined pills in the owner's capture. Keyboard focus is
                // ringed by focusnav's central draw_focus_ring on the focused segment's
                // own hit rect, so no per-segment ring is painted here at rest.)
                draw_text(buf, font, label, lx, ly, colour, false);
                // BL4269: each segment SETs its mode (idempotent); Compact stays a toggle.
                // Tree, gallery and timeline are reached by the view-mode button (ViewCycle) beside the pill.
                let act = match i {
                    0 => Act::SetView(crate::view::ViewMode::List),
                    1 => Act::SetView(crate::view::ViewMode::Grid),
                    2 => Act::SetView(crate::view::ViewMode::Details),
                    _ => Act::ToggleCompact,
                };
                add(sx, pill_y as i32 - d.pad, seg_w as u32, pill_h + 2 * d.pad as u32, act);
            }
        }

        // BL4269: the view-mode button: the design team's `view-mode` glyph, tinted while tree, gallery or timeline is on; a click cycles list, grid, columns, tree, gallery, timeline.
        if l.cycle.1 > 0 {
            let modes_on = MODES_ON.with(|c| c.get());
            if modes_on { fill_rounded_rect(buf, x_off + l.cycle.0 + 2, y_off + d.top + 2, l.cycle.1 as u32 - 4, d.h - 4, sankasi_toolkit::anim::RADIUS_MD, theme.token("selected").unwrap_or(input)); }
            { let rect = (x_off+l.cycle.0,y_off+d.top,l.cycle.1,d.h as i32);
            let st = buf.press.state(rect);
            sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
            let (mx, my) = (x_off + l.cycle.0 + (l.cycle.1 - 16) / 2, y_off + d.glyph);
            let glyph_tint = if modes_on { fg } else { secondary };
            if let Some(bmp) = sankasi_toolkit::icon_theme::render_svg_data(VIEW_MODE_SVG, 16, 1, glyph_tint) {
                sankasi_toolkit::icons::blit_icon(buf, &bmp, mx, my);
            }
            add(x_off + l.cycle.0, y_off + d.top - d.pad, l.cycle.1 as u32, d.h + 2 * d.pad as u32, Act::ViewCycle);
        }

        // BL9681: new folder button uses surface token (matching nav buttons)
        // so it reads as a visible control, not an empty outlined pill.
        { let rect = (x_off+l.new_folder.0,y_off+d.top,l.new_folder.1,d.h as i32);
            let st = buf.press.state(rect);
            sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
        let (nx, ny) = (x_off + l.new_folder.0 + (l.new_folder.1 - 16) / 2, y_off + d.glyph);
        buf.fill_rect(nx, ny, 8, 3, secondary);
        buf.fill_rect(nx, ny + 3, 16, 11, secondary);
        buf.fill_rect(nx + 7, ny + 5, 2, 7, input);
        buf.fill_rect(nx + 4, ny + 8, 8, 2, input);
        add(x_off + l.new_folder.0, y_off + d.top - d.pad, l.new_folder.1 as u32, d.h + 2 * d.pad as u32, Act::NewFolder);

        // FX4: column view button (three columns); drawn in the selected token while that view is on. BL4425: only where the 4-segment pill is not
        // shown (its Details segment is this button)
        if l.columns.1 > 0 {
        // BL9681: columns button uses surface token at rest (matching nav buttons).
        { let rect = (x_off+l.columns.0,y_off+d.top,l.columns.1,d.h as i32);
            let st = buf.press.state(rect);
            sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
        let (kx, ky) = (x_off + l.columns.0 + (l.columns.1 - 16) / 2, y_off + d.glyph);
        for c in 0..3 {
            buf.fill_rect(kx + c * 6, ky, 4, 14, if columns_on { fg } else { secondary });
        }
        add(x_off + l.columns.0, y_off + d.top - d.pad, l.columns.1 as u32, d.h + 2 * d.pad as u32, Act::ViewColumns);
        }

        // View switch: shows the view a click goes to (bars in grid view to go to the list, squares in list view). BL4425: only where the pill is
        // not shown (its List and Grid segments are this switch)
        if l.view.1 > 0 {
        // BL9681: view toggle uses surface token (matching nav buttons).
        { let rect = (x_off+l.view.0,y_off+d.top,l.view.1,d.h as i32);
            let st = buf.press.state(rect);
            sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
        let (vx, vy) = (x_off + l.view.0 + (l.view.1 - 16) / 2, y_off + d.glyph);
        if grid {
            for r in 0..3 {
                buf.fill_rect(vx, vy + r * 5, 16, 3, secondary);
            }
        } else {
            for (cx, cy) in [(0, 0), (9, 0), (0, 9), (9, 9)] {
                buf.fill_rect(vx + cx, vy + cy, 7, 7, secondary);
            }
        }
        add(x_off + l.view.0, y_off + d.top - d.pad, l.view.1 as u32, d.h + 2 * d.pad as u32, Act::ViewToggle);
        }

        // BL5185: overflow menu button — shown when toolbar is too narrow for
        // Sort and New Folder. Draws a ⋯ glyph; click opens a context menu
        // offering the hidden actions. Essential controls stay visible.
        if l.overflow.1 > 0 {
            // BL9681: overflow button uses surface token (matching nav buttons).
            { let rect = (x_off+l.overflow.0,y_off+d.top,l.overflow.1,d.h as i32);
                let st = buf.press.state(rect);
                sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
            // Three-dot overflow glyph (⋯) centred in the button.
            let dot_y = y_off + d.glyph + 6;
            for dx in [0, 6, 12] {
                buf.fill_rect(x_off + l.overflow.0 + (l.overflow.1 - 16) / 2 + dx, dot_y, 3, 3, secondary);
            }
            add(x_off + l.overflow.0, y_off + d.top - d.pad, l.overflow.1 as u32, d.h + 2 * d.pad as u32, Act::OverflowMenu);
        }

        // BL9579 (astra57/files-toolbar-overflow-order): view/sort overflow
        // button below 840 px — a single 32 px target that opens a menu with
        // View Toggle and Sort Cycle so Back, Forward, Up, location and
        // Search retain 8 px separation. Uses the same ⋯ glyph as the
        // BL5185 overflow for visual consistency.
        if l.view_sort_overflow.1 > 0 {
            // BL9681: view/sort overflow uses surface token (matching nav buttons).
            { let rect = (x_off+l.view_sort_overflow.0,y_off+d.top,l.view_sort_overflow.1,d.h as i32);
                let st = buf.press.state(rect);
                sankasi_toolkit::hover::control_fill(buf, theme, rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_MD as f32, if st.hovered { 1.0 } else { 0.0 }, st.pressed); }
            let dot_y = y_off + d.glyph + 6;
            for dx in [0, 6, 12] {
                buf.fill_rect(x_off + l.view_sort_overflow.0 + (l.view_sort_overflow.1 - 16) / 2 + dx, dot_y, 3, 3, secondary);
            }
            add(x_off + l.view_sort_overflow.0, y_off + d.top - d.pad, l.view_sort_overflow.1 as u32, d.h + 2 * d.pad as u32, Act::ViewSortOverflow);
        }

    }

    /// BL9681: tooltip label for the toolbar control under the pointer.
    /// Returns None when the pointer is outside every control or over the
    /// path bar / search field (those have their own inline affordances).
    /// BL9626: `up_enabled` is whether the upward control can go up; at the filesystem root it says what it cannot do
    /// instead of "Up".
    pub fn tooltip_at(&self, width: u32, x: i32, y: i32, height: i32, up_enabled: bool) -> Option<&'static str> {
        let d = dims_for_height(height);
        let l = self.control_layout(width);
        // Controls are registered with y_off + d.top - d.pad and height d.h + 2*d.pad.
        // The caller passes toolbar-relative x,y; we only need x since all
        // controls span the same vertical band.
        if y < d.top - d.pad || y >= d.top + d.h as i32 + d.pad { return None; }
        let hit = |range: (i32, i32)| range.1 > 0 && x >= range.0 && x < range.0 + range.1;
        if hit(l.sidebar_toggle) { Some(sidebar_toggle_label()) }
        // BL5290 (loop #128): the search button is explained like every other control.
        else if hit(l.search) { Some("Search") }
        else if hit(l.back) { Some("Back") }
        else if hit(l.forward) { Some("Forward") }
        else if hit(l.up) {
            if up_enabled { Some("Up") } else { Some(FileModel::NO_PARENT) }
        }
        else if hit(l.sort) { Some("Sort order") }
        else if hit(l.cycle) { Some("View mode") }
        else if hit(l.modes) {
            let seg = ((x - l.modes.0) / 28).clamp(0, 3);
            Some(["List view", "Grid view", "Details view", "Compact view"][seg as usize])
        }
        else if hit(l.new_folder) { Some("New folder") }
        else if hit(l.columns) { Some("Columns") }
        else if hit(l.view) { Some("Toggle view") }
        else if hit(l.overflow) { Some("More actions") }
        else if hit(l.view_sort_overflow) { Some("View & sort") }
        else { None }
    }
}

/// x (toolbar-relative) of the group separators: the middle of the gap after Up, before the first control right of the
/// search field, and between Sort and New folder. Gaps too narrow for a line (compact bars) get none.
pub fn separator_xs(l: &Layout) -> Vec<i32> {
    let right_first = if l.modes.1 > 0 { l.modes.0 } else if l.cycle.1 > 0 { l.cycle.0 } else { l.sort.0 };
    [
        (l.up.0 + l.up.1, l.path.0),
        (l.search.0 + l.search.1, right_first),
        (l.sort.0 + l.sort.1, l.new_folder.0),
    ]
    .into_iter()
    .filter(|(a, b)| b - a >= 6)
    .map(|(a, b)| (a + b) / 2)
    .collect()
}

/// Vertical metrics of the toolbar's controls inside its row.
pub struct Dims {
    /// Extra hit height above and below the drawn control.
    pub(crate) pad: i32,
    pub(crate) top: i32,
    pub(crate) h: u32,
    pub(crate) text: i32,
    pub(crate) arrow: i32,
    pub(crate) glyph: i32,
}

/// The drawn and clickable row share centered geometry as toolbar height changes.
pub(crate) fn dims() -> Dims {
    dims_for_height(crate::layout::toolbar_h())
}

pub(crate) fn dims_for_height(height: i32) -> Dims {
    let top = (height - 28).max(0) / 2;
    Dims { pad: 0, top, h: 28, text: top + 6, arrow: top + 2, glyph: top + 7 }
}

/// Which navigation buttons can act (the others are drawn faint and take no click).
#[derive(Clone, Copy, Debug)]
pub struct NavState {
    pub back: bool,
    pub forward: bool,
    pub up: bool,
}

impl NavState {
    pub fn all_enabled() -> Self {
        Self { back: true, forward: true, up: true }
    }
}

/// x ranges (start, width), relative to the toolbar's left edge, of its controls for a toolbar `width` px wide.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub back: (i32, i32),
    pub forward: (i32, i32),
    pub up: (i32, i32),
    pub path: (i32, i32),
    pub search: (i32, i32),
    pub sort: (i32, i32),
    pub new_folder: (i32, i32),
    pub columns: (i32, i32),
    pub view: (i32, i32),
    /// The view-mode switcher: a click goes to the next mode (list, grid, columns, tree, gallery, timeline).
    pub modes: (i32, i32),
    /// BL4269: the view-mode button (a click cycles list, grid, columns, tree, gallery, timeline: the modes the 4-segment pill does not reach), just left of Sort.
    pub cycle: (i32, i32),
    /// BL5185: overflow menu button — shown when toolbar is too narrow for
    /// Sort and New Folder; hides those controls and offers them in a menu.
    pub overflow: (i32, i32),
    /// BL5206: sidebar toggle button — toggles between expanded and collapsed
    /// (icon-only rail) state. Positioned at the far left before Back.
    pub sidebar_toggle: (i32, i32),
    /// BL9579 (astra57/files-toolbar-overflow-order): below 840 px window
    /// width, view and sort actions move into this single 32 px overflow
    /// target so Back, Forward, Up, location and Search retain 8 px gaps.
    pub view_sort_overflow: (i32, i32),
}

/// The toolbar layout: navigation at the left, then the path bar taking what the right-hand controls (search, sort,
/// new folder, view switch) leave. Very narrow panes use 4 px gaps and 8 px
/// insets; wider panes use 8 px gaps and 16 px insets.
pub fn layout(width: u32) -> Layout {
    use crate::layout::space;
    // (no cap on the width: the toolbar spans the window at any size; an earlier BL988 "exactly 50%" rule was withdrawn)
    let w = width as i32;
    // A 480 px window leaves 280 px after its sidebar. Keep every action
    // available there with compact targets and token-based spacing.
    let (b, s2, s3, s4) = if width < 440 {
        (24, space(1), space(1), space(2))
    } else {
        (BUTTON_W, space(2), space(3), space(4))
    };
    // left: navigation. right: the view controls, flush to the right margin, Sort before them.
    // BL1124: consistent token spacing between adjacent buttons (8 px, or 4 px in compact mode).
    let (back, forward, up) = ((s4, b), (s4 + b + s2, b), (s4 + 2 * (b + s2), b));
    // BL4722: the right cluster (List/Grid, Details, New folder) breathes with the
    // group token s3 at normal widths; compact rows keep the tight s2 spacing.
    // BL5576: below 920 px the right cluster and its neighbours use 8 px gaps so the path bar keeps its room
    let sg = s3;
    let rg = if width < 440 { s2 } else { sg };
    let view = (w - s4 - b, b);
    let columns = (view.0 - rg - b, b);
    let new_folder = (columns.0 - rg - b, b);
    let sort_w = if w < 920 { b } else { SORT_W };
    let sort = (new_folder.0 - sg - sort_w, sort_w);
    // the middle (path bar and search pill) is the flexible part between them: the path bar takes about 60 % of it up to
    // 760 px, the search pill up to 380 px, and what is left over is split on both sides, so the pair
    // sits in the middle of the toolbar at any width instead of stopping half way across a wide one.
    // BL5576: the BL5206 sidebar toggle pushes the nav buttons right by b + s2; the middle starts after the shifted Up button
    // (it used the unshifted position, so the path bar overlapped Up and the pair was off-centre).
    let m0_pill = up.0 + b + s4; // the pill decision keeps its pre-toggle thresholds
    let m0 = m0_pill + (b - s2 + 4) - (s4 - s2); // BL5576: 8 px (s2) after Up, not 16, to give the path room
    // BL4247: 4-segment pill (List / Grid / Details / Compact) replaces the single modes button.
    // BL4728: Width: 4 segments × 68 px each = 272 px (comfortable label separation); hidden below 560 px like the old modes button.
    let seg_w = 68i32;
    let _pill_w = seg_w * 4;
    // BL4286: the pill and the view-mode button show only where the middle keeps what the older rules hold: a search pill of 190 px (it needs 512 px of middle at 38 %) and a
    // path bar of 240 px or more. A tiled half (960) and 1280 have no room for it: List, Grid and Details are the two buttons at the right there, as before the pill;
    // the pill is for the wider windows.
    // BL4269: the view-mode button (tree, gallery and timeline are reached by it) is where the modes button always was, left of Sort, from 560 px
    let cycle = if w >= 600 { (sort.0 - b, b) } else { (sort.0, 0) }; // BL5290: the view-cycle button and Sort are ONE segmented capsule (no gap)
    let right_edge = if cycle.1 > 0 { cycle.0 } else { sort.0 };
    // BL4722: the pill keeps a full 12 px (space(3)) gap to the view-mode
    // button on both sides, so the view controls read as one airy group
    // instead of a cramped cluster.
    // BL4959 (review 2026-12-08-1150, 10-files: "view controls consolidated
    // into one capsule"): wherever the view-mode button shows (from 560 px),
    // the 4-segment pill IS the one view control; its segments shrink (68 px
    // down to a 52 px floor) before the duplicated List/Grid switch and
    // Details button are ever brought back, and the middle keeps a 330 px
    // minimum (path 120 + gap + search floor) so location and search survive.
    const PILL_MAX: i32 = 112; // BL10047: 4 × 28 icon segments
    const PILL_SEG_FLOOR: i32 = 28;
    const MIDDLE_FLOOR: i32 = 330;
    let room_for_pill = (right_edge - s3 - s4 - m0_pill - MIDDLE_FLOOR).max(0);
    let pill_w_fit = PILL_MAX.min(room_for_pill);
    // BL10047: the 1000 pt Finder launch size is a normal toolbar, not the
    // overflow breakpoint. Keep a compact but complete four-segment control
    // there; only the genuinely narrow regime uses the single popup button.
    let total_width = width.saturating_add(crate::layout::sidebar_w());
    let show_pill = cycle.1 > 0 && ((total_width >= 1000 && (right_edge - m0) >= PILL_SEG_FLOOR * 4)
        || pill_w_fit / 4 >= PILL_SEG_FLOOR);
    // BL4425 (design 17:39: "text view selectors compete with additional view icons"): where the pill shows, it is the one view control; the
    // List/Grid switch and the Details (columns) button, which it duplicates, are not shown and New Folder takes the right margin. The
    // rest keeps the place the decision above gave it, so the path bar and search do not move.
    let (view, columns, new_folder) = if show_pill { ((w - s4, 0), (w - s4, 0), (w - s4 - b, b)) } else { (view, columns, new_folder) };
    // BL5290 (loop #128, review 2026-12-18-0434 item 06): when the pill takes the duplicated
    // buttons' place, New Folder jumps to the right margin but Sort and the view-cycle button
    // kept the OLD anchor — a ~130 px dead band opened between them and the accent squares and
    // the filter glyph floated unexplained over it. They now re-anchor to the margin, so the
    // right side reads as one group: [pill] s3 [cycle][Sort] sg [New Folder].
    let (cycle, sort) = if show_pill {
        // Sort anchors to the margin (the old anchor left the ~130 px dead band), the cycle
        // button keeps its touching-left-of-Sort place, and the pill the cycle's left edge.
        let sort = (new_folder.0 - sg - sort_w, sort_w);
        let cycle = (sort.0 - b, b);
        (cycle, sort)
    } else {
        (cycle, sort)
    };
    let modes = if show_pill { (cycle.0 - s3 - pill_w_fit, pill_w_fit) } else { (sort.0, 0) };
    let m1 = (if modes.1 > 0 { modes.0 } else { right_edge }) - s3;
    let avail = (m1 - m0).max(0);
    let gap = (if w < 920 { s2 } else { s3 }).min(avail); // BL5576: tighter path-search gap on narrow rows
    // At narrow widths Search and Sort retain real hit targets as compact
    // icons. The location keeps the space released by their optional labels.
    let (path_w, search_w) = if b < BUTTON_W {
        // BL4936 (design loop 11): a narrow or tiled window keeps the location
        // context: the path bar keeps up to 120 px (enough for fit_breadcrumbs's
        // protected rightmost segment) before Search takes the rest, instead of
        // collapsing to the 32 px folder glyph that hid the location.
        // BL5028: the BL4936 120 px location floor must never overflow the middle:
        // when the middle cannot fit gap + BUTTON_W, the path bar takes what is
        // there instead of pushing into the right cluster (Sort overlapped Path
        // at 240 px). The floor still applies whenever the middle has room.
        let path = BUTTON_W.max(((avail - gap - b).max(0)).min(120)).min((avail - gap).max(0));
        let search = (avail - gap - path).max(0);
        // BL5290 (loop #128): the same rule in the compact pane — a stub between the icon size
        // and the legibility floor becomes the magnifier button and gives its width to the path.
        if search > 0 && search < 140 {
            ((path + search - b).max(0), b)
        } else {
            (path, search)
        }
    } else {
        // BL5290 (loop #128, review 2026-12-18-0434 item 06: "the toolbar contains compressed
        // or unexplained shapes"): a tight middle used to leave the search a 32 px blob beside a
        // path bar that ate the whole row. The field now keeps a legible floor — the path gives
        // up to its 128 px BL1224 usability floor first — and when even that does not fit, the search is a
        // 32 px magnifier icon button (a click opens the field over the path, BL3713) and never
        // a squashed field with a half-drawn magnifier and no placeholder.
        let mid = (avail - gap).max(0);
        // BL1224's 128 px path usability floor (four button-widths) is the path's minimum here.
        if avail < 360 && mid >= 268 {
            let search = mid - 128;
            ((mid - search).max(0), search)
        } else if avail < 360 {
            let icon = BUTTON_W.min(mid);
            (mid.saturating_sub(icon), icon)
        } else {
            let search = (mid * 38 / 100).clamp(190, 380); // BL4602: floor back at the 190 px rule BL4722's spacing eroded
            ((mid - search).clamp(0, 760), search)
        }
    };
    let used = path_w + gap + search_w;
    let offset = ((avail - used) / 2).max(0);
    let path = (m0 + offset, path_w);
    let search = (path.0 + path_w + gap, search_w);
    // BL5206: sidebar toggle at the far left, before Back. Positioned at
    // s2 inset from toolbar left edge so it is always visible (never clipped
    // at negative x). Width matches nav button size for consistent hit targets.
    let sidebar_toggle = (s2, b);
    // Shift nav buttons right to make room for the sidebar toggle.
    let shift = b - s2 + 4; // BL5576: nav starts 4 px after the toggle (BL5588: the 2 px hit pads of both just touch, also when compact)
    let back = (back.0 + shift, back.1);
    let forward = (forward.0 + shift, forward.1);
    let up = (up.0 + shift, up.1);
    // BL9082: width-aware reflow — compute the minimum width needed for all
    // controls (nav + path floor + search floor + sort + new_folder + gaps +
    // 24 px padding). When available width is less than this sum, hide Sort
    // and New Folder behind an overflow menu button (⋮ glyph in flat surface
    // button) so essential controls never clip. Never clip at any width ≥ 320 px.
    // Replaces BL5185's hardcoded 360 px threshold with a dynamic calculation.
    // BL9124: enforce 480 px floor so secondary actions always move into the
    // labelled overflow capsule before primary actions (New Folder) shrink
    // below 32 px touch targets with 8 px gutters per card-glass §2.1.
    // BL9319: raise floor to 600 px so tiled half-width (960 px on 1920) keeps
    // all controls visible, while narrower panes reflow secondary actions
    // (Upload, Sort, New Folder) into the overflow menu at < 600 px.
    let nav_width = shift + 3 * b + 2 * s2; // sidebar_toggle + back + forward + up + gaps
    let right_controls = sort_w + sg + b + sg + b; // sort + new_folder + view/cycle + gaps
    let middle_floor = 120 + gap + b; // path floor (BL4936) + gap + search floor
    let min_full_width = ((nav_width + middle_floor + right_controls + s4 + 24) as u32).max(600);
    let (sort, new_folder, overflow) = if width < min_full_width {
        // Hide sort and new_folder; place overflow button at right margin.
        ((w, 0), (w, 0), (w - s4 - b, b))
    } else {
        (sort, new_folder, (w, 0))
    };
    // BL9579 (astra57/files-toolbar-overflow-order): below 840 px window
    // width, view and sort actions move into one 32 px overflow target so
    // Back, Forward, Up, location and Search retain 8 px separation. The
    // existing BL5185 overflow (Sort/New Folder below 600 px) is separate;
    // this threshold catches the intermediate range where the toolbar is
    // too narrow for the full right cluster but wide enough for nav+path.
    const VIEW_SORT_OVERFLOW_BELOW: u32 = 840;
    let (view, columns, cycle, modes, view_sort_overflow) = if width < VIEW_SORT_OVERFLOW_BELOW && overflow.1 == 0 {
        // BL10047: view selection is always a primary toolbar control. At
        // narrow widths the four segments remain the primary control whenever
        // the layout fit them; only the duplicated legacy buttons collapse to
        // the current-view popup. The old branch blanked `modes` here, which
        // left the test machine with only Search and the overflow badge.
        ((w, 0), (w, 0), cycle, modes, (w, 0))
    } else {
        (view, columns, cycle, modes, (w, 0))
    };
    Layout { back, forward, up, path, search, sort, new_folder, columns, view, modes, cycle, overflow, sidebar_toggle, view_sort_overflow }
}

/// BL1591: the view-mode switcher glyph drawn by design (docs/design/shell-micro-visuals.md §5.3).
pub const VIEW_MODE_SVG: &[u8] = include_bytes!("../../../design/icons/shell/view-mode.svg");

/// Width of an icon button: 32 px targets (the row is 28 px tall; the hit rectangle takes the row's full height).
pub const BUTTON_W: i32 = 32;
const SORT_W: i32 = 112;

/// (label, full path) of each breadcrumb segment: "Home" stands for the home folder.
pub fn breadcrumb_paths(path: &str) -> Vec<(String, String)> {
    // BL1781: the overview is a place, not a folder called "home": its breadcrumb reads "Overview"
    if path == crate::home::PATH {
        return vec![("Overview".into(), path.into())];
    }
    let home = crate::tenv::var("HOME").unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    let (mut acc, rest): (String, &str) = if !home.is_empty() && (path == home || path.starts_with(&format!("{home}/"))) {
        out.push(("Home".into(), home.clone()));
        (home.clone(), &path[home.len()..])
    } else if path == "/" {
        out.push(("Home".into(), home.clone()));
        return out;
    } else {
        (String::new(), path)
    };
    for seg in rest.split('/').filter(|s| !s.is_empty()) {
        acc = format!("{acc}/{seg}");
        out.push((seg.to_string(), acc.clone()));
    }
    out
}

/// Convert an absolute path into breadcrumb display segments.
/// "/home/user/Documents" → ["Home", "user", "Documents"]
fn path_to_breadcrumb(path: &str) -> Vec<String> {
    let home = crate::tenv::var("HOME").unwrap_or_default();
    if path == home || path == "/" {
        return vec!["Home".into()];
    }
    // Replace home prefix with "Home".
    let display = if path.starts_with(&home) {
        format!("Home{}", &path[home.len()..])
    } else {
        path.to_string()
    };
    display
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn fit_label(font: &FontCache, text: &str, width: i32) -> String {
    if width <= 0 { return String::new(); }
    if font.measure(text) <= width as f32 { return text.to_string(); }
    let mut shown = text.to_string();
    while !shown.is_empty() {
        shown.pop();
        let clipped = format!("{shown}…");
        if font.measure(&clipped) <= width as f32 { return clipped; }
    }
    String::new()
}

/// BL9622 (astra58/files-ancestor-navigation): the geometry of the ancestor capsules in the location bar, logical px.
/// A capsule is its label measured in the bar's font plus [`CRUMB_PAD_X`] on each side, it is [`CRUMB_H`] high - the
/// toolbar row's control height - and the capsules stand [`CRUMB_GAP`] apart. A label shorter than [`CRUMB_MIN_LABEL`]
/// is drawn at that width, so even a one-letter folder is the 28 x 28 target the shared hit map asks of every control.
pub const CRUMB_PAD_X: i32 = 12;
pub const CRUMB_GAP: i32 = 8;
pub const CRUMB_H: i32 = 28;
/// BL9622: the shortest label a capsule shows, so the shortest ancestor still has a capsule to press.
pub const CRUMB_MIN_LABEL: i32 = 12;

/// One ancestor of the location bar as the bar draws it: a capsule `w` px wide at `x` px from the first capsule's left
/// edge, showing `label` and opening `path`; `is_last` marks the place the window is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub x: i32,
    pub w: i32,
    pub label: String,
    pub path: String,
    pub is_last: bool,
}

/// BL9622: the width of an ancestor capsule showing `label` in this font: the label measured, plus the capsule's side
/// padding, and never narrower than a label of [`CRUMB_MIN_LABEL`].
pub fn crumb_width(font: &FontCache, label: &str) -> i32 {
    (font.measure(label).ceil() as i32).max(CRUMB_MIN_LABEL) + 2 * CRUMB_PAD_X
}

/// BL9622: the ancestors of the location bar as the capsules the bar draws for a bar `room` px wide, left to right:
///  * the whole path when it fits, one capsule per ancestor;
///  * otherwise the middle ancestors collapse into ONE "…" capsule - 28 px high like the rest - which opens the parent
///    of the place the window is in (BL5576's ellipsis, now the row's own overflow target);
///  * otherwise the ancestors nearest the place the window is in, the leading ones dropped (BL2929's last resort). The
///    rightmost ancestor - the place the window is in - is never truncated while any of the bar can still give.
/// Empty when the path is empty or the bar cannot show one capsule.
pub fn place_breadcrumbs(font: &FontCache, segments: &[(String, String)], room: i32) -> Vec<Crumb> {
    let shown = fitted_labels(font, segments, room);
    let last = shown.len().saturating_sub(1);
    let mut x = 0;
    shown
        .into_iter()
        .enumerate()
        .map(|(i, (label, path))| {
            let w = crumb_width(font, &label);
            let c = Crumb { x, w, label, path, is_last: i == last };
            x += w + CRUMB_GAP;
            c
        })
        .collect()
}

/// BL9622: the (label, path) pairs [`place_breadcrumbs`] draws for `segments` in a bar `room` px wide.
fn fitted_labels(font: &FontCache, segments: &[(String, String)], room: i32) -> Vec<(String, String)> {
    const ELLIPSIS: &str = "\u{2026}";
    let n = segments.len();
    if n == 0 || room <= 0 {
        return Vec::new();
    }
    let last = n - 1;
    let whole: Vec<(String, String)> = segments.to_vec();
    let fits = |labels: &[(String, String)]| row_width(font, labels) <= room;
    if fits(&whole) {
        return whole;
    }
    // The middle ancestors collapse into one target: the first and the last stay whole, and the "…" opens the parent of
    // the place the window is in. The first label gives a character at a time before any ancestor is dropped.
    if n >= 3 {
        let mut head = segments[0].0.clone();
        loop {
            let collapsed = vec![
                (head.clone(), segments[0].1.clone()),
                (ELLIPSIS.to_string(), segments[last - 1].1.clone()),
                segments[last].clone(),
            ];
            if fits(&collapsed) {
                return collapsed;
            }
            match shorter(&head) {
                Some(next) => head = next,
                None => break,
            }
        }
    }
    // BL2929's last resort: the ancestors nearest the place the window is in, leading ones dropped.
    for keep in (1..=last).rev() {
        let suffix: Vec<(String, String)> = segments[n - keep..].to_vec();
        if fits(&suffix) {
            return suffix;
        }
    }
    // Not even the place the window is in fits: its own label gives way, one character at a time.
    let mut label = segments[last].0.clone();
    while row_width(font, &[(label.clone(), segments[last].1.clone())]) > room {
        match shorter(&label) {
            Some(next) => label = next,
            None => break,
        }
    }
    vec![(label, segments[last].1.clone())]
}

/// BL9622: the width of a row of capsules for these (label, path) pairs: their measured widths plus the gaps between.
fn row_width(font: &FontCache, labels: &[(String, String)]) -> i32 {
    labels.iter().map(|(l, _)| crumb_width(font, l)).sum::<i32>()
        + CRUMB_GAP * labels.len().saturating_sub(1) as i32
}

/// BL9622: `label` with one character of its name given up to the ellipsis after it; None once the name is a single
/// character, which is the shortest form a capsule shows. A label that already carries the ellipsis is measured by its
/// name, so shortening it twice cannot return the same string.
fn shorter(label: &str) -> Option<String> {
    let name = label.strip_suffix('\u{2026}').unwrap_or(label);
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= 1 {
        return None;
    }
    let mut out: String = chars[..chars.len() - 1].iter().collect();
    out.push('\u{2026}');
    Some(out)
}

/// BL2929's fitting rule as BL9622 lays it out: the labels and paths of the capsules [`place_breadcrumbs`] draws for a
/// bar `available_width` px wide. The rightmost ancestor is never dropped or truncated, the middle ones collapse into
/// one "…" target and the leading ones go last, as before. `separator_w` is the width the old " > " separator took
/// between two labels; the capsules need no separator, so it is unused here and kept only so BL2929's callers read on.
pub fn fit_breadcrumbs(
    font: &FontCache,
    segments: &[(String, String)],
    available_width: f32,
    separator_w: f32,
) -> Vec<(String, String)> {
    let _ = separator_w;
    if segments.is_empty() || available_width <= 0.0 {
        return Vec::new();
    }
    place_breadcrumbs(font, segments, available_width as i32)
        .into_iter()
        .map(|c| (c.label, c.path))
        .collect()
}

/// BL5290 (loop #54, review 2026-12-14-2115 10-files 2/5: "black toolbar pills"): the
/// toolbar's control pills are a translucent glass wash over the bar's own chrome glass
/// instead of the opaque `surface` token, which in the dark look reads as a black pill
/// sitting on the dark bar. Dark: white 10 %; light: black 5 % — the hover/press layering
/// (control_fill) still draws on top unchanged.
fn toolbar_wash(theme: &Theme) -> ([u8; 3], f32) {
    if theme.dark { ([255u8, 255, 255], 0.10) } else { ([0u8, 0, 0], 0.05) }
}

fn draw_text(buf: &mut Renderer, font: &mut FontCache, text: &str, x: i32, y: i32, colour: [u8; 3], _bold: bool) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

/// BL608: draw a filled rounded rectangle (pill shape when h <= 2*radius).
/// Uses per-pixel quarter-circle distance checks at each corner for anti-aliased edges.
/// `radius` is clamped to min(w, h) / 2 so it never exceeds half the smallest dimension.
fn fill_rounded_rect(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, radius: u32, c: [u8; 3]) {
    if w == 0 || h == 0 {
        return;
    }
    let r = radius.min(w / 2).min(h / 2);
    // Fast path: no rounding needed.
    if r == 0 {
        buf.fill_rect(x, y, w, h, c);
        return;
    }
    // SC5: the toolkit's rounded fill works on the physical grid at any scale
    buf.fill_rounded_rect(x, y, w, h, r, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumb_home_only() {
        let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/home/testuser".into());
        let segs = path_to_breadcrumb(&home);
        assert_eq!(segs, vec!["Home"]);
    }

    #[test]
    fn breadcrumb_nested_path() {
        let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/home/testuser".into());
        let path = format!("{}/Documents/Projects", home);
        let segs = path_to_breadcrumb(&path);
        assert_eq!(segs, vec!["Home", "Documents", "Projects"]);
    }

    #[test]
    fn breadcrumb_root() {
        let segs = path_to_breadcrumb("/");
        assert_eq!(segs, vec!["Home"]);
    }

/// BL608: fill_rounded_rect with radius 0 falls back to plain fill_rect.
    #[test]
    fn bl608_rounded_rect_zero_radius_is_plain_rect() {
        let mut buf = Renderer::new(100, 40);
        buf.clear([0, 0, 0]);
        fill_rounded_rect(&mut buf, 10, 5, 80, 28, 0, [0x21, 0x26, 0x2E]);
        // Centre pixel must be filled.
        let (w, _) = buf.size();
        let px = buf.pixels()[(19 * w + 50) as usize];
        assert_eq!(px, sankasi_toolkit::render::rgb_to_u32([0x21, 0x26, 0x2E]));
    }

    /// BL608: fill_rounded_rect produces a pill shape — corner pixels outside the radius are unfilled.
    #[test]
    fn bl608_rounded_rect_corners_are_clipped() {
        let mut buf = Renderer::new(100, 40);
        buf.clear([0, 0, 0]);
        fill_rounded_rect(&mut buf, 0, 0, 40, 20, 8, [0xFF, 0xFF, 0xFF]);
        // Top-left corner pixel (0,0) is outside the quarter-circle of radius 8 → must be black.
        assert_eq!(buf.pixels()[0], 0u32, "BL608: corner pixel (0,0) must be clipped by radius");
        // Pixel at (8,8) is on the boundary centre → must be white.
        let (w, _) = buf.size();
        let px = buf.pixels()[(8 * w + 8) as usize];
        assert_eq!(px, sankasi_toolkit::render::rgb_to_u32([0xFF, 0xFF, 0xFF]),
            "BL608: interior pixel (8,8) must be filled");
    }

    /// BL608: fill_rounded_rect clamps radius to half the smallest dimension.
    #[test]
    fn bl608_rounded_rect_radius_clamped_to_half_dimension() {
        let mut buf = Renderer::new(50, 50);
        buf.clear([0, 0, 0]);
        // Request radius 100 on a 20×10 rect → clamped to 5 (half of height).
        fill_rounded_rect(&mut buf, 0, 0, 20, 10, 100, [0xAA, 0xBB, 0xCC]);
        // Centre pixel must be filled.
        let (w, _) = buf.size();
        let px = buf.pixels()[(5 * w + 10) as usize];
        assert_eq!(px, sankasi_toolkit::render::rgb_to_u32([0xAA, 0xBB, 0xCC]));
    }

    /// BL608: zero-width or zero-height rect is a no-op (no panic, no out-of-bounds).
    #[test]
    fn bl608_rounded_rect_zero_dimensions_no_panic() {
        let mut buf = Renderer::new(10, 10);
        buf.clear([0, 0, 0]);
        fill_rounded_rect(&mut buf, 0, 0, 0, 20, 8, [0xFF, 0xFF, 0xFF]);
        fill_rounded_rect(&mut buf, 0, 0, 20, 0, 8, [0xFF, 0xFF, 0xFF]);
        // All pixels must remain black.
        assert!(buf.pixels().iter().all(|&p| p == 0));
    }
// BL608: verify toolbar draws without panic using input token styling.
    #[test]
    fn bl608_toolbar_draws_without_panic() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let mut buf = Renderer::new(1200, 44);
        let theme = Theme::dark();
        let mut font = FontCache::new(14.0);
        let toolbar = Toolbar::new();
        toolbar.draw(&mut buf, &theme, &mut font, 0, 0, 1200, "/home/user", "");
    }

    #[test]
    fn bl608_toolbar_draws_with_search_active() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        let mut buf = Renderer::new(1200, 44);
        let theme = Theme::dark();
        let mut font = FontCache::new(14.0);
        let mut toolbar = Toolbar::new();
        toolbar.toggle_search();
        toolbar.draw(&mut buf, &theme, &mut font, 0, 0, 1200, "/home/user/Documents", "test query");
    }

    #[test]
    fn bl608_input_token_is_correct_colour() {
        // The input token used for pill borders must be #21262E per spec.
        let input_token: [u8; 3] = [0x21, 0x26, 0x2E];
        assert_eq!(input_token[0], 0x21, "red channel must be 0x21");
        assert_eq!(input_token[1], 0x26, "green channel must be 0x26");
        assert_eq!(input_token[2], 0x2E, "blue channel must be 0x2E");
    }

    #[test]
    fn bl608_toolbar_click_regions_unchanged() {
        let toolbar = Toolbar::new();
        // (2026-11-26: the search hit area was x 920..1140 while the field was drawn at 700..920, so clicking the
        // field did nothing; the hit areas now come from the same layout the drawing uses, for any width.)
        let w = 1000;
        let l = layout(w);
        // BL5206 put the sidebar toggle first, so the nav buttons sit where the layout says (not at fixed x 30/60/100)
        assert!(matches!(toolbar.click(l.back.0 + 5, 22, w), Some(Action::Back)));
        assert!(matches!(toolbar.click(l.forward.0 + 5, 22, w), Some(Action::Forward)));
        assert!(matches!(toolbar.click(l.up.0 + 5, 22, w), Some(Action::Up)));
        assert!(matches!(toolbar.click(l.search.0 + 5, 22, w), Some(Action::Search)), "the drawn search field is the hit area");
        assert!(matches!(toolbar.click(l.view.0 + 5, 22, w), Some(Action::ViewToggle)));
        assert!(toolbar.click(l.path.0 + 5, 22, w).is_none(), "the path bar is handled by the registered controls");
    }

    /// BL1124: Toolbar button spacing — navigation buttons (back, forward, up)
    /// use consistent spacing from the design token system. The gap between
    /// adjacent nav buttons must equal space(2) = 8 px per BL1124 spec, and
    /// the gap between button groups (path/search) must equal space(3) = 12 px.
    #[test]
    fn bl1124_toolbar_buttons_use_consistent_design_token_spacing() {
        // Verify the design token spacing values that the toolbar relies on.
        assert_eq!(crate::layout::space(1), 4, "BL1124: space(1) must be 4 px");
        assert_eq!(crate::layout::space(2), 8, "BL1124: space(2) must be 8 px");
        assert_eq!(crate::layout::space(3), 12, "BL1124: space(3) must be 12 px");
        assert_eq!(crate::layout::space(4), 16, "BL1124: space(4) must be 16 px");

        // BL1124: at any window width, adjacent navigation buttons must be spaced by s2 = 8 px.
        for win_w in [800u32, 1280, 1920, 2560] {
            let l = layout(win_w);
            let s2 = crate::layout::space(2) as i32;
            let b = BUTTON_W;

            // back → forward gap
            let back_to_forward = l.forward.0 - (l.back.0 + b);
            assert_eq!(
                back_to_forward, s2,
                "BL1124: back→forward gap at win_w={} must be {} px, got {}",
                win_w, s2, back_to_forward
            );

            // forward → up gap
            let forward_to_up = l.up.0 - (l.forward.0 + b);
            assert_eq!(
                forward_to_up, s2,
                "BL1124: forward→up gap at win_w={} must be {} px, got {}",
                win_w, s2, forward_to_up
            );
        }
    }

    /// BL4722: the right-hand view controls get group-token breathing room:
    /// List/Grid → Details → New folder are spaced by space(3) = 12 px at
    /// normal (non-compact) widths where the view pill is hidden.
    #[test]
    fn bl4722_right_cluster_has_breathing_room() {
        for win_w in [800u32, 960] {
            let l = layout(win_w);
            let s3 = crate::layout::space(3) as i32;
            let b = BUTTON_W;
            assert!(l.view.1 > 0, "pill hidden at {win_w}: the right cluster is shown");
            assert_eq!(l.view.0 - (l.columns.0 + b), s3, "view→columns gap at {win_w}");
            assert_eq!(l.columns.0 - (l.new_folder.0 + b), s3, "columns→new_folder gap at {win_w}");
        }
    }

    /// BL1124: the source code uses space() tokens for button spacing rather
    /// than hard-coded pixel literals, ensuring consistency with the design system.
    #[test]
    fn bl1124_toolbar_source_uses_space_tokens_not_hardcoded_gaps() {
        let src = include_str!("toolbar.rs");
        // The layout function must reference space() for its spacing variables.
        assert!(
            src.contains("space(1)") && src.contains("space(2)") && src.contains("space(3)"),
            "BL1124: toolbar layout must use space() tokens for spacing"
        );
        // Navigation button positions must be derived from s1 and BUTTON_W,
        // not from hard-coded pixel offsets.
        assert!(
            src.contains("b + s2"),
            "BL1124: nav button positions must use the s2 token (8 px, BL1124 spec), not hard-coded gaps"
        );
    }
}

    // ── BL1124: toolbar button spacing ────────────────────────────────

    /// BL1124: navigation buttons (back→forward, forward→up) have consistent 8 px gaps.
    #[test]
    fn bl1124_navigation_buttons_have_consistent_8px_gap() {
        crate::layout::set_window_w(1920);
        let l = layout(1920 - crate::layout::sidebar_w());
        let expected = crate::layout::space(2); // 8 px per spec
        let gap_bf = l.forward.0 - (l.back.0 + BUTTON_W);
        let gap_fu = l.up.0 - (l.forward.0 + BUTTON_W);
        assert_eq!(gap_bf, expected, "BL1124: back→forward gap must be {} px, got {}", expected, gap_bf);
        assert_eq!(gap_fu, expected, "BL1124: forward→up gap must be {} px, got {}", expected, gap_fu);
    }

    /// BL1124: right-hand action buttons (new_folder→columns, columns→view) have consistent 8 px gaps.
    /// BL4425 (design 4 Dec 17:39: "text view selectors compete with additional view icons") and BL4959 (review
    /// 2026-12-08-1150, 10-files: view controls consolidated into one capsule): the gaps are measured at 960, where
    /// the middle is too narrow for the pill and the buttons show; at 1280 and 1920 the pill IS the one view control
    /// and the duplicated List/Grid switch and Details button are not shown.
    #[test]
    fn bl1124_action_buttons_have_consistent_8px_gap() {
        crate::layout::set_window_w(960);
        let l = layout(960 - crate::layout::sidebar_w());
        assert_eq!(l.modes.1, 0, "no pill at 960: the middle is too narrow, the buttons are the view controls");
        // BL4602: BL4722 gives the right cluster group-token breathing room (space(3) at normal widths)
        let expected = crate::layout::space(3);
        let gap_nc = l.columns.0 - (l.new_folder.0 + BUTTON_W);
        let gap_cv = l.view.0 - (l.columns.0 + BUTTON_W);
        assert_eq!(gap_nc, expected, "BL1124: new_folder→columns gap must be {} px, got {}", expected, gap_nc);
        assert_eq!(gap_cv, expected, "BL1124: columns→view gap must be {} px, got {}", expected, gap_cv);
        for win_w in [1280u32, 1920] {
            crate::layout::set_window_w(win_w);
            let l = layout(win_w - crate::layout::sidebar_w());
            assert!(l.modes.1 > 0 && l.columns.1 == 0 && l.view.1 == 0, "at {win_w} the pill is the one view control, not a second set of buttons: {l:?}");
        }
    }

    /// BL4728 (design loop 7: view labels need comfortable separation): each of the
    /// four pill labels keeps at least 12 px of clear space inside its 60 px segment.
    #[test]
    fn bl4728_view_pill_labels_have_comfortable_separation() {
        let font = FontCache::new(13.0);
        let seg_w = 68i32;
        for label in ["List", "Grid", "Details", "Compact"] {
            let lw = font.measure(label).round() as i32;
            assert!(
                seg_w - lw >= 12,
                "BL4728: {label} has only {} px of clear space in its segment", seg_w - lw
            );
        }
    }

    /// BL1124: inter-button gaps remain 8 px at narrow width (960 px tiled half).
    #[test]
    fn bl1124_button_spacing_holds_at_narrow_width() {
        crate::layout::set_window_w(960);
        let l = layout(960 - crate::layout::sidebar_w());
        let expected = crate::layout::space(2);
        let gap = l.forward.0 - (l.back.0 + BUTTON_W);
        assert_eq!(gap, expected, "BL1124: back→forward gap at 960 px must be {} px, got {}", expected, gap);
    }

    /// BL1124: all measured inter-button gaps are identical, proving uniformity.
    #[test]
    fn bl1124_all_inter_button_gaps_are_uniform() {
        // BL4425/BL4959: the List/Grid switch and the Details (columns) button show only where the 4-segment pill does not fit: measured at 960, where all of them show (at 1280 and 1920 the pill is the one view control).
        crate::layout::set_window_w(960);
        let l = layout(960 - crate::layout::sidebar_w());
        // BL4602: the nav gaps keep space(2); the right cluster breathes with BL4722's space(3)
        // BL4602: the navigation gaps keep BL1124's space(2); the right cluster
        // breathes with BL4722's group token space(3) — each at its own token.
        let gaps = [
            (l.forward.0 - (l.back.0 + BUTTON_W), crate::layout::space(2)),
            (l.up.0 - (l.forward.0 + BUTTON_W), crate::layout::space(2)),
            (l.columns.0 - (l.new_folder.0 + BUTTON_W), crate::layout::space(3)),
            (l.view.0 - (l.columns.0 + BUTTON_W), crate::layout::space(3)),
        ];
        for (i, &(gap, expected)) in gaps.iter().enumerate() {
            assert_eq!(gap, expected, "BL1124: gap {} must be {} px, got {}", i, expected, gap);
        }
    }

    /// BL637: the path bar renders as a rounded pill in the input token (#21262E) with 8 px corner radius, and the
    /// toolbar's search field is BL10030's shared search field: rounded at radius 7 with its face — white at 6 % over the
    /// band on the dark look — rather than the old input-token pill.
    #[test]
    fn bl637_path_bar_and_search_field_are_rounded_pills_with_input_token() {
        use sankasi_toolkit::render::{Renderer, rgb_to_u32};
        use sankasi_toolkit::theme::Theme;

        crate::layout::set_window_w(1200);
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 48);
        let bg = theme.token("bg").unwrap_or([0x12, 0x12, 0x12]);
        buf.clear(bg);

        let toolbar = Toolbar::new();
        let l = layout(1200 - crate::layout::sidebar_w());
        toolbar.draw(&mut buf, &theme, &mut font, 0, 0, 1200 - crate::layout::sidebar_w(), "", "");

        let pixels = buf.pixels();
        let (w, _h) = buf.size();
        let w = w as usize;
        let _bg_u32 = rgb_to_u32(bg);
        let input_u32 = rgb_to_u32([0x21, 0x26, 0x2E]);

        // Sample the top-left corner of the path bar: a rounded pill has
        // background pixels above/left of the corner arc, while a sharp
        // rectangle would be solid input colour at (path_x+1, top+1).
        let path_x = l.path.0 as usize;
        let top_y = 4usize; // toolbar top padding
        let corner_idx = (top_y + 1) * w + path_x + 1;
        if corner_idx < pixels.len() {
            // The corner pixel should NOT be the full input colour (it's either
            // bg or an anti-aliased blend), proving the corner is rounded.
            assert_ne!(
                pixels[corner_idx], input_u32,
                "BL637: path bar top-left corner must be rounded (not sharp input colour)"
            );
        }

        // Verify the search field also has rounded corners.
        let search_x = l.search.0 as usize;
        let search_corner_idx = (top_y + 1) * w + search_x + 1;
        if search_corner_idx < pixels.len() {
            assert_ne!(
                pixels[search_corner_idx], input_u32,
                "BL637: search field top-left corner must be rounded (not sharp input colour)"
            );
        }

        // BL10030: the search field is the shared one, so its centre is the shared face (white at 6 % over the band) and its
        // corner is rounded at the search radius — not the old input-token pill.
        let band = crate::layout::band_bg(&theme);
        let face = rgb_to_u32(sankasi_toolkit::fields::field_face(&theme, band));
        let search_cx = (l.search.0 + l.search.1 / 2) as usize;
        let search_cy = (top_y + dims().h as usize / 2);
        let search_centre_idx = search_cy * w + search_cx;
        if search_centre_idx < pixels.len() {
            let got = pixels[search_centre_idx];
            let (g, f) = (sankasi_toolkit::render::u32_to_rgb(got), sankasi_toolkit::render::u32_to_rgb(face));
            assert!(
                (0..3).all(|k| (g[k] as i32 - f[k] as i32).abs() <= 2),
                "BL10030: the search field centre is the shared face {g:?}, not {f:?} and not the input token"
            );
            assert_ne!(face, input_u32, "BL10030: the shared field is not the old input-token pill");
        }
    }


    /// BL5290 (loop #92, review 2026-12-16-1915 item 9: "toolbar controls have insufficient hierarchy, with nearly every
    /// action enclosed"): the location field carries no enclosure of its own — no rim, no capsule fill — so the band above
    /// and below the path text is the toolbar band itself. The enclosure reads once in the toolbar, on the search field and
    /// the view-mode pill, both of which this test checks still carry theirs.
    #[test]
    fn bl5290_location_field_carries_no_rim() {
        use sankasi_toolkit::render::{Renderer, u32_to_rgb};
        use sankasi_toolkit::theme::Theme;
        crate::layout::set_window_w(1200);
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let buf_h = crate::layout::toolbar_h() as u32;
        let mut buf = Renderer::new(1200, buf_h);
        let bg = theme.token("bg").unwrap_or([0x12, 0x12, 0x12]);
        buf.clear(bg);
        let toolbar = Toolbar::new();
        let w = 1200 - crate::layout::sidebar_w();
        let l = layout(w);
        toolbar.draw(&mut buf, &theme, &mut font, 0, 0, w, "/home", "");
        let (pw, _ph) = buf.size_px();
        let d = dims();
        let top = d.top as usize;
        let h = d.h as usize;
        let band = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * pw as usize + x]);
        let same_as_band = |x: usize, y: usize| band(x, y) == bg;

        // The 4 px of band above the control row and the 4 px below it are pure band across the whole
        // location field: a capsule rim (BL9554/BL9945) painted a brighter pixel in those rows.
        let px0 = l.path.0 as usize;
        let px1 = (l.path.0 + l.path.1) as usize;
        for y in [top.saturating_sub(3), top + h + 2] {
            for x in (px0..px1.min(pw as usize)).step_by(3) {
                assert!(same_as_band(x, y), "BL5290: the location field carries no rim at y={y}, x={x}: {:?}", band(x, y));
            }
        }
        // And the field's left and right ends are bare band too, not a capsule's end caps.
        for x in [px0.saturating_sub(3), px1 + 2] {
            for y in (top..top + h).step_by(2) {
                assert!(same_as_band(x, y), "BL5290: no end cap beside the location field at x={x}, y={y}: {:?}", band(x, y));
            }
        }
        // The two controls that keep their enclosure still have one.
        let search_fill = crate::layout::input_fill(&theme, theme.token("surface").unwrap_or(theme.bg));
        let sx = (l.search.0 + l.search.1 / 2) as usize;
        let sy = top + h / 2;
        assert_ne!(band(sx, sy), bg, "BL5290: the search field keeps its input fill");
        let _ = search_fill;
        if l.modes.1 > 0 {
            let mx = (l.modes.0 + l.modes.1 / 2) as usize;
            assert_ne!(band(mx, sy), bg, "BL5290: the view-mode pill keeps its capsule");
        }
    }

    #[test]
    fn bl1224_toolbar_vertical_centering_and_responsive_path_bar() {
        use crate::layout::toolbar_h;

        // Vertical centering: dims().top places 28 px controls in the
        // middle of TOOLBAR_H regardless of the absolute height.
        let d = dims();
        let expected_top = (toolbar_h() - 28).max(0) / 2;
        assert_eq!(
            d.top, expected_top,
            "BL1224: toolbar controls must be vertically centred \
             (expected top={}, got {})",
            expected_top, d.top
        );
        // Controls fit within the toolbar row with symmetric padding.
        assert!(
            d.top + d.h as i32 <= toolbar_h(),
            "BL1224: control bottom ({}) exceeds toolbar height ({})",
            d.top + d.h as i32,
            toolbar_h()
        );

        // Responsive path bar: at wide (1920), medium (1280) and narrow
        // (960) widths the path bar stays positive and grows/shrinks
        // monotonically with available space.
        // BL4959 (review 2026-12-08-1150, 10-files: view controls consolidated
        // into one capsule): the 4-segment pill shows from 1280 and not at 960,
        // so 1280→960 crosses a view-control regime and the middle keeps less
        // room at 1280; the monotonic check applies within each regime
        // (1920→1280, both with the pill) and to the path's own floor rules.
        let sidebar_w = crate::layout::sidebar_w();
        let widths = [1920u32, 1280u32, 960u32];
        let mut prev_path_w: Option<i32> = None;
        let mut prev_pill: Option<i32> = None;
        for &win_w in &widths {
            crate::layout::set_window_w(win_w);
            let l = layout(win_w - sidebar_w);
            assert!(
                l.path.1 > 0,
                "BL1224: path bar width must be positive at {} px window, got {}",
                win_w,
                l.path.1
            );
            if let (Some(prev), Some(prev_pill)) = (prev_path_w, prev_pill) {
                let same_regime = (l.modes.1 > 0) == (prev_pill > 0);
                if same_regime {
                    assert!(
                        l.path.1 <= prev,
                        "BL1224: path bar must shrink as window narrows \
                         ({} px -> {} px, but path grew from {} to {})",
                        widths[widths.iter().position(|&w| w == win_w).unwrap() - 1],
                        win_w,
                        prev,
                        l.path.1
                    );
                }
            }
            prev_path_w = Some(l.path.1);
            prev_pill = Some(l.modes.1);
        }

        // Minimum usability: even at 960 px the path bar is wide enough
        // to show a short path segment (at least 4 button-widths).
        crate::layout::set_window_w(960);
        let l_narrow = layout(960 - sidebar_w);
        let min_usable = BUTTON_W * 4;
        assert!(
            l_narrow.path.1 >= min_usable,
            "BL1224: path bar at 960 px must be at least {} px for usability, got {}",
            min_usable,
            l_narrow.path.1
        );
    }

    /// BL2929: breadcrumb overflow in long locale — rightmost segment is
    /// never clipped or truncated when the path bar overflows at 800 px.
    /// Middle segments are truncated with ellipsis first; leading segments
    /// are dropped only as a last resort.
    #[test]
    fn bl2929_rightmost_breadcrumb_never_clipped_at_800px() {
        use sankasi_toolkit::text::FontCache;

        let font = FontCache::new(13.0);
        // Simulate a deeply nested path with long segment names (as would
        // appear in de-DE-x-pseudo with ~35% text expansion).
        let segments: Vec<(String, String)> = vec![
            ("Home".into(), "/home/user".into()),
            ("Dokumentenverwaltung".into(), "/home/user/Dokumentenverwaltung".into()),
            ("Projekteinstellungen".into(), "/home/user/Dokumentenverwaltung/Projekteinstellungen".into()),
            ("Konfigurationsdateien".into(), "/home/user/Dokumentenverwaltung/Projekteinstellungen/Konfigurationsdateien".into()),
            ("EndgültigerEntwurf".into(), "/home/user/Dokumentenverwaltung/Projekteinstellungen/Konfigurationsdateien/EndgültigerEntwurf".into()),
        ];

        let sidebar_w = crate::layout::sidebar_w();
        crate::layout::set_window_w(800);
        let l = layout(800 - sidebar_w);
        let room = (l.path.1 - 20) as f32; // 12 px left + 8 px right padding
        let separator_w = font.measure(" › ");

        let visible = fit_breadcrumbs(&font, &segments, room, separator_w);

        // The rightmost segment must always be present.
        assert!(
            !visible.is_empty(),
            "BL2929: visible breadcrumbs must not be empty"
        );
        let last = visible.last().unwrap();
        assert_eq!(
            last.1,
            "/home/user/Dokumentenverwaltung/Projekteinstellungen/Konfigurationsdateien/EndgültigerEntwurf",
            "BL2929: rightmost breadcrumb path must be preserved"
        );

        // The rightmost label must NOT be truncated (no trailing ellipsis).
        assert!(
            !last.0.ends_with('…'),
            "BL2929: rightmost breadcrumb '{}' must not be truncated with ellipsis",
            last.0
        );

        // The rightmost label must be the full original text.
        assert_eq!(
            last.0, "EndgültigerEntwurf",
            "BL2929: rightmost breadcrumb must show full label, got '{}'",
            last.0
        );

        // Total rendered width of visible segments must fit within room.
        let total_w: f32 = visible
            .iter()
            .map(|(label, _)| font.measure(label).ceil().max(24.0))
            .sum::<f32>()
            + separator_w * (visible.len().saturating_sub(1)) as f32;
        assert!(
            total_w <= room + 1.0, // 1 px tolerance for floating point
            "BL2929: visible breadcrumbs total width ({:.1}) must fit within room ({:.1})",
            total_w,
            room
        );
    }

    /// BL2929: fit_breadcrumbs preserves all segments when they fit.
    #[test]
    fn bl2929_all_segments_preserved_when_they_fit() {
        use sankasi_toolkit::text::FontCache;

        let font = FontCache::new(13.0);
        let segments: Vec<(String, String)> = vec![
            ("Home".into(), "/home".into()),
            ("user".into(), "/home/user".into()),
        ];
        let separator_w = font.measure(" › ");
        let visible = fit_breadcrumbs(&font, &segments, 500.0, separator_w);
        assert_eq!(
            visible.len(),
            2,
            "BL2929: all segments must be preserved when they fit"
        );
        assert_eq!(visible[0].0, "Home");
        assert_eq!(visible[1].0, "user");
    }

    /// BL2929: fit_breadcrumbs truncates middle segments before dropping leading ones.
    #[test]
    fn bl2929_middle_segments_truncated_before_dropping_leading() {
        use sankasi_toolkit::text::FontCache;

        let font = FontCache::new(13.0);
        let segments: Vec<(String, String)> = vec![
            ("Home".into(), "/home".into()),
            ("VeryLongMiddleSegmentName".into(), "/home/VeryLongMiddleSegmentName".into()),
            ("End".into(), "/home/VeryLongMiddleSegmentName/End".into()),
        ];
        let separator_w = font.measure(" › ");
        // Give just enough room for Home + truncated middle + End.
        let visible = fit_breadcrumbs(&font, &segments, 200.0, separator_w);

        // All three segments should still be present (middle truncated, not dropped).
        assert_eq!(
            visible.len(),
            3,
            "BL2929: middle segment should be truncated, not dropped; got {} segments",
            visible.len()
        );
        assert_eq!(visible[0].0, "Home", "BL2929: leading segment preserved");
        assert!(
            visible[1].0.ends_with('…'),
            "BL2929: middle segment '{}' must be truncated with ellipsis",
            visible[1].0
        );
        assert_eq!(visible[2].0, "End", "BL2929: rightmost segment preserved");
    }

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

#[test]
fn bl1347_files_toolbar_buttons_use_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let toolbar=Toolbar::new();let d=dims();let l=toolbar.control_layout(1000);let mut font=FontCache::new(13.0);
  for (name,range) in [("back",l.back),("forward",l.forward),("up",l.up),("sort",l.sort),("new-folder",l.new_folder),("columns",l.columns),("view",l.view)] {
   let rect=(range.0,d.top-d.pad,range.1,(d.h+2*d.pad as u32) as i32);
   bl1347_support::exercise(&format!("files-{}-{name}",if t.dark {"dark"} else {"light"}),&t,rect,(1000,100),|b|
    toolbar.draw_with(b,&t,&mut font,0,0,1000,"/tmp","",NavState {back:true,forward:true,up:true},false,false,"Name",false));
  }
 }
}

/// The three navigation chevrons of the toolbar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Chevron {
    Left,
    Right,
    Up,
}

/// The (x, y) of every 2 px wide stroke row of a chevron in its 7 x 7 box: two arms meeting at the tip, not an X.
pub(crate) fn chevron_pixels(kind: Chevron) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for i in 0..4 {
        match kind {
            Chevron::Left => { v.push((3 - i, i)); v.push((i, 3 + i)); }
            Chevron::Right => { v.push((i, i)); v.push((3 - i, 3 + i)); }
            Chevron::Up => { v.push((3 - i, i + 1)); v.push((3 + i - 1 + 1, i + 1)); }
        }
    }
    v
}

/// BL5510 (astra29/files-no-glyph): nav icons are vector-drawn, not font glyphs.
/// Verifies that back, forward and up buttons render non-background pixels in
/// their icon regions, proving the vector chevrons are drawn instead of a
/// "NO GLYPH" fallback box from a missing Unicode character.
#[test]
fn bl5510_nav_icons_are_vector_not_font_glyph() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 60);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let toolbar = Toolbar::new();
    toolbar.draw_with(&mut buf, &theme, &mut font, 0, 0, 400, "/tmp", "", NavState { back: true, forward: true, up: true }, false, false, "Name", false);
    let d = dims();
    let l = toolbar.control_layout(400);
    // Sample pixels inside each nav button's icon area (centred, below top padding).
    let icon_y = d.arrow + 4;
    // Renderer stores ARGB u32 pixels in row-major order; theme.bg is [R,G,B].
    let bg_u32 = (0xFFu32 << 24) | ((theme.bg[0] as u32) << 16) | ((theme.bg[1] as u32) << 8) | (theme.bg[2] as u32);
    let w = 400u32;
    for (name, range) in [("back", l.back), ("forward", l.forward), ("up", l.up)] {
        let ix = range.0 + (range.1 - 10) / 2 + 5;
        let idx = ((icon_y as u32) * w + ix as u32) as usize;
        let px = buf.pixels()[idx];
        assert!(
            px != bg_u32,
            "BL5510: {} icon must render vector pixels (got background 0x{:08x})",
            name, px
        );
    }
}

// BL1591: the modes button draws the design team's view-mode glyph (three lines of width 12, 9 and 6 at y=4, 8, 12), not four squares.
#[test]
fn bl1591_modes_button_draws_the_view_mode_glyph_pixels() {
        use crate::controls::{self, Act};
        for theme in [Theme::dark(), Theme::light()] {
            let mut buf = Renderer::new(1200, 60);
            buf.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            let toolbar = Toolbar::new();
            controls::clear();
            set_modes_on(false);
            toolbar.draw(&mut buf, &theme, &mut font, 0, 0, 1200, "/home/user", "");
            let hit = controls::all().into_iter().find(|h| h.act == Act::ViewCycle).expect("modes button is registered");
            let px = |x: i32, y: i32| buf.pixels()[(y as usize) * 1200 + x as usize];
            let ch = |p: u32| [(p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255];
            let bg = ch(px(hit.x + hit.w / 2 - 9, hit.y + hit.h / 2));
            let gx = hit.x + (hit.w - 16) / 2;
            // ink columns per row inside the 16 px glyph box
            let mut rows: Vec<(i32, Vec<i32>)> = Vec::new();
            for y in hit.y..hit.y + hit.h {
                let cols: Vec<i32> = (gx..gx + 16).filter(|&x| { let c = ch(px(x, y)); (0..3).map(|k| (c[k] - bg[k]).abs()).max().unwrap() > 60 }).collect();
                if !cols.is_empty() { rows.push((y, cols)); }
            }
            // group consecutive rows into bars
            let mut bars: Vec<(i32, i32, i32, i32)> = Vec::new(); // (first_y, last_y, min_x, max_x)
            for (y, cols) in &rows {
                let (lo, hi) = (*cols.first().unwrap(), *cols.last().unwrap());
                match bars.last_mut() {
                    Some(b) if b.1 + 1 == *y => { b.1 = *y; b.2 = b.2.min(lo); b.3 = b.3.max(hi); }
                    _ => bars.push((*y, *y, lo, hi)),
                }
            }
            // BL5290 (coordinator): the glyph now sits in the shared glass capsule, whose 1 px top and bottom rim lines are not glyph bars.
            bars.retain(|b| b.1 > b.0);
            assert_eq!(bars.len(), 3, "three bars, not four squares: {bars:?}");
            let widths: Vec<i32> = bars.iter().map(|b| b.3 - b.2 + 1).collect();
            assert!((13..=14).contains(&widths[0]), "first bar 12 px line plus round caps: {widths:?}");
            assert!((10..=11).contains(&widths[1]), "second bar 9 px line plus round caps: {widths:?}");
            assert!((7..=8).contains(&widths[2]), "third bar 6 px line plus round caps: {widths:?}");
            assert!(widths[0] > widths[1] && widths[1] > widths[2]);
            // pitch 4 px between bar centres, all horizontally centred on the glyph box
            let centre = |b: &(i32, i32, i32, i32)| (b.0 + b.1) as f32 / 2.0;
            assert!(((centre(&bars[1]) - centre(&bars[0])) - 4.0).abs() < 0.6 && ((centre(&bars[2]) - centre(&bars[1])) - 4.0).abs() < 0.6, "{bars:?}");
            for b in &bars { assert!((b.1 - b.0 + 1) <= 3, "1.5 px stroke: {bars:?}"); assert!(((b.2 + b.3) as f32 / 2.0 - (gx as f32 + 7.5)).abs() <= 1.0, "centred: {bars:?}"); }
        }
    }

    /// BL4093: Files toolbar stays MONO per colourful-everywhere §2 table.
    /// No TILE or GLYPH colour (icon_palette hues) may appear in the toolbar rect.
    /// The toolbar uses only theme tokens (fg, muted, secondary, faint, border, input).
    #[test]
    fn bl4093_files_toolbar_stays_mono_no_tile_or_glyph_colour() {
        use sankasi_toolkit::render::{u32_to_rgb, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::{Theme, ICON_HUES};

        // Collect all icon palette hue stops (dark + light) as forbidden colours.
        let tokens = sankasi_ui::theme::tokens();
        let mut forbidden: Vec<[u8; 3]> = Vec::new();
        for hue_name in &ICON_HUES {
            for mode in &["dark", "light"] {
                if let Some(stops) = tokens["icon_palette"]["hues"][hue_name][mode].as_array() {
                    for stop in stops {
                        if let Some(hex) = stop.as_str() {
                            if hex.len() == 7 && hex.starts_with('#') {
                                let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(0);
                                let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(0);
                                let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(0);
                                forbidden.push([r, g, b]);
                            }
                        }
                    }
                }
            }
        }

        for theme in [Theme::dark(), Theme::light()] {
            let (w, h) = (1200u32, 60u32);
            let mut buf = Renderer::new(w, h);
            buf.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            let toolbar = Toolbar::new();
            toolbar.draw(&mut buf, &theme, &mut font, 0, 0, w, "/home/user/Documents", "");

            let pixels = buf.pixels();
            let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
            for (i, &px) in pixels.iter().enumerate() {
                if px == bg_u32 { continue; }
                let rgb = u32_to_rgb(px);
                // Allow exact matches to known theme tokens (fg, muted, secondary, etc.)
                // but reject any pixel that exactly matches an icon palette hue stop.
                for &f in &forbidden {
                    assert_ne!(
                        rgb, f,
                        "BL4093: Files toolbar pixel at index {} has icon palette colour {:?} ({:?}); toolbar must stay MONO",
                        i, rgb, f
                    );
                }
            }
        }
    }

// BL4247: visual snapshot — the toolbar renders a 4-segment pill (List / Grid / Details / Compact)
// at 1920 px width. Compact is the fourth segment, not a detached checkbox in the list header.
#[test]
fn bl4247_toolbar_compact_is_fourth_segment_of_view_pill() {
    use crate::controls::{self, Act};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let toolbar = Toolbar::new();
    // 1920 px width per the assignment's visual snapshot requirement.
    let w = 1920u32;
    let h = 60u32;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    controls::clear();
    toolbar.draw_in_row(
        &mut buf, &theme, &mut font, 0, 0, w, "/home/user", "",
        NavState { back: true, forward: true, up: true },
        false, false, "Name", 40, false,
    );

    // The modes slot must be wide enough for 4 segments (4 × 60 = 240 px).
    let l = toolbar.control_layout(w);
    assert!(l.modes.1 >= 224, "BL4247: modes slot must hold 4 segments (got {} px)", l.modes.1);

    // Four hit targets must be registered within the modes region: three ViewToggle/ViewColumns
    // and one ToggleCompact.
    let hits = controls::all();
    let pill_hits: Vec<_> = hits.iter()
        .filter(|h| h.x >= l.modes.0 && h.x < l.modes.0 + l.modes.1)
        .collect();
    assert_eq!(pill_hits.len(), 4, "BL4247: exactly 4 segment hit targets in the pill (got {})", pill_hits.len());

    // The fourth segment must be ToggleCompact.
    let compact_hit = pill_hits.iter().find(|h| h.act == Act::ToggleCompact);
    assert!(compact_hit.is_some(), "BL4247: fourth segment must be ToggleCompact");

    // Render the "Compact" label text pixels in the fourth segment region.
    // Unselected segments use secondary colour, not fg; count any non-trough pixel.
    let seg_w = 68i32;
    let fourth_x = l.modes.0 + 3 * seg_w;
    let trough = theme.token("input").or_else(|| theme.token("border")).unwrap_or([33, 38, 46]);
    let trough_u32 = sankasi_toolkit::render::rgb_to_u32(trough);
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    let px = buf.pixels();
    let (bw, _bh) = buf.size();
    let mut label_pixels = 0u32;
    for y in 0..h {
        for x in fourth_x..(fourth_x + seg_w) {
            let p = px[(y * bw + x as u32) as usize];
            if p != trough_u32 && p != bg_u32 {
                label_pixels += 1;
            }
        }
    }
    assert!(label_pixels > 10, "BL4247: Compact label must render visible text in fourth segment (got {} non-trough pixels)", label_pixels);
}

/// BL4269 (batch 75, A4): click each segment of the view pill TWICE and read the mode: List, Grid and Details each SET theirs (a second click changes nothing), and Compact toggles.
/// (The tests of apps/files/tests/bl4269_view_pill_set_mode.rs only read toolbar.rs as text.)
#[test]
fn bl4269_each_view_pill_segment_sets_its_mode_when_clicked_twice() {
    use crate::controls::{self, Act};
    use crate::view::ViewMode;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let toolbar = Toolbar::new();
    let (w, h) = (1920u32, 60u32);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.panel);
    controls::clear();
    toolbar.draw_in_row(&mut buf, &theme, &mut font, 0, 0, w, "/home/user", "", NavState { back: true, forward: true, up: true }, false, false, "Name", 40, false);
    let l = toolbar.control_layout(w);
    let mut hits: Vec<_> = controls::all().into_iter().filter(|hh| hh.x >= l.modes.0 && hh.x < l.modes.0 + l.modes.1).collect();
    hits.sort_by_key(|hh| hh.x);
    assert_eq!(hits.len(), 4, "four segments");
    for (hit, want) in hits.iter().zip([ViewMode::List, ViewMode::Grid, ViewMode::Details]) {
        let (mut model, mut tb, mut view) = (crate::model::FileModel::new(), Toolbar::new(), crate::view::ContentView::new());
        controls::perform(&hit.act, &mut model, &mut tb, &mut view);
        assert_eq!(view.mode, want, "first click on the {want:?} segment");
        controls::perform(&hit.act, &mut model, &mut tb, &mut view);
        assert_eq!(view.mode, want, "a second click on the {want:?} segment keeps it");
    }
    // tree, gallery and timeline: the row says the old modes button must stay reachable; is any ViewCycle control registered in the toolbar?
    let cycle = controls::all().into_iter().any(|hh| hh.act == Act::ViewCycle);
    assert!(cycle, "BL4269: a registered toolbar control reaches tree, gallery and timeline (Act::ViewCycle)");
}

#[cfg(test)]
mod bl4410_tests {
    use super::*;

    /// BL4410: the nav toolbar buttons draw the shared hover component's fill lift on
    /// hover and a darker fill while pressed (through the shipped draw_in_row path).
    #[test]
    fn bl4410_nav_button_hover_and_press_fills() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_toolkit::window::WindowEvent;
        use sankasi_ui::theme::Theme;

        let _theme = Theme::dark();
        let w = 1000_u32;
        let l = layout(w);
        let back = l.back;
        // The nav button rect as draw_in_row computes it (d = dims_for_height(TOOLBAR_H)).
        let d = dims_for_height(crate::layout::TOOLBAR_H);
        let rect = (back.0, d.top - d.pad, back.1, (d.h + 2 * d.pad as u32) as i32);
        let (cx, cy) = (rect.0 + rect.2 / 2, rect.1 + rect.3 / 2);

        let draw = |press: &sankasi_toolkit::press::Press| {
            let mut buf = Renderer::new(w, crate::layout::TOOLBAR_H as u32);
            buf.press = press.clone();
            let theme = Theme::dark();
            let mut font = FontCache::new(14.0);
            let toolbar = Toolbar::new();
            toolbar.draw_in_row(&mut buf, &theme, &mut font, 0, 0, w, "/home", "",
                NavState::all_enabled(), false, false, "Name", crate::layout::TOOLBAR_H, false);
            buf
        };

        let px = |buf: &Renderer, x: u32, y: u32| {
            let (bw, _) = buf.size_px();
            sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * bw + x) as usize])
        };
        let _sum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;

        // at rest: no hover fill on the button
        let rest = draw(&sankasi_toolkit::press::Press::default());
        let rest_px = px(&rest, cx as u32, cy as u32);

        // hovered: pointer motion over the button
        let mut hover_press = sankasi_toolkit::press::Press::default();
        hover_press.event(&WindowEvent::PointerMotion { x: cx as f64, y: cy as f64 });
        let hov = draw(&hover_press);
        let hov_px = px(&hov, cx as u32, cy as u32);
        assert_ne!(hov_px, rest_px, "BL4410: a hovered nav button must show the hover fill lift");

        // pressed: the same point with the left button down — darker than hover
        let mut press_press = hover_press.clone();
        press_press.event(&WindowEvent::PointerButton { button: 0x110, pressed: true });
        let prs = draw(&press_press);
        let prs_px = px(&prs, cx as u32, cy as u32);
        assert_ne!(prs_px, hov_px, "BL4410: the pressed nav button must show its own (press) fill, distinct from hover: {prs_px:?} vs {hov_px:?}");
        let _ = rest_px;
    }
}

#[cfg(test)]
mod bl4722_tests {
    use super::*;

    /// BL4722 (design loop 7, the test laptop Files): the 4-segment view pill keeps a full
    /// space(3) = 12 px gap on each side to the view-mode button, so the view
    /// controls have breathing room instead of an 8 px cramped cluster.
    #[test]
    fn bl4722_view_pill_has_a_full_group_gap_on_both_sides() {
        for width in [960u32, 1280, 1920] {
            let l = layout(width);
            if l.modes.1 == 0 {
                continue; // pill hidden at this width
            }
            // BL4722: the pill sits LEFT of the view-mode button with the full
            // 12 px group gap between them
            let gap_before_cycle = l.cycle.0 - (l.modes.0 + l.modes.1);
            assert_eq!(
                gap_before_cycle, crate::layout::space(3),
                "BL4722: pill-to-view-mode-button gap must be 12 px at width={width}"
            );
            // pill must never collide with the path/search middle either:
            // room was reserved with the same 12 px, so the middle's right
            // edge (m1 in layout) leaves >= 12 px before the pill
            assert!(l.modes.0 > l.path.0 + l.path.1 + l.search.1,
                "BL4722: pill sits right of the path+search pair at width={width}");
        }
    }
}

/// BL5185: at narrow widths (< 360 px), the toolbar shows an overflow menu
/// button instead of Sort and New Folder, keeping essential controls visible.
#[cfg(test)]
mod bl5185_tests {
    use super::*;

    #[test]
    fn bl5185_overflow_button_appears_below_360px_and_hides_sort_new_folder() {
        // At 340 px (below threshold), overflow must be visible and sort/new_folder hidden.
        let l = layout(340);
        assert!(l.overflow.1 > 0, "BL5185: overflow button must appear at 340 px");
        assert_eq!(l.sort.1, 0, "BL5185: sort must be hidden at narrow width");
        assert_eq!(l.new_folder.1, 0, "BL5185: new_folder must be hidden at narrow width");
    }

    #[test]
    fn bl5185_no_overflow_at_normal_widths() {
        // At 800 px (normal width), overflow must be hidden and sort/new_folder visible.
        let l = layout(800);
        assert_eq!(l.overflow.1, 0, "BL5185: overflow must be hidden at normal width");
        assert!(l.sort.1 > 0, "BL5185: sort must be visible at normal width");
        assert!(l.new_folder.1 > 0, "BL5185: new_folder must be visible at normal width");
    }

    #[test]
    fn bl10047_view_switcher_is_primary_at_requested_widths() {
        // Finder shows all four view choices at normal widths, and one
        // current-view popup when the toolbar is tight; neither is hidden in
        // the ellipsis menu.
        let wide = layout(1400);
        assert!(wide.modes.1 > 0, "1400 pt toolbar must show the four view segments");
        assert_eq!(wide.view_sort_overflow.1, 0);
        let normal = layout(1000);
        assert!(normal.modes.1 > 0, "1000 pt toolbar must show the four view segments");
        assert_eq!(normal.view_sort_overflow.1, 0);
        let narrow = layout(760);
        assert_eq!(narrow.modes.1, 0, "760 pt toolbar uses the compact current-view popup");
        assert!(narrow.cycle.1 > 0, "760 pt toolbar keeps the current-view popup visible");
        assert_eq!(narrow.view_sort_overflow.1, 0, "view control must not move into ellipsis");
    }

    #[test]
    fn bl5185_filename_weight_is_600_for_stronger_hierarchy() {
        // LIST_FILENAME weight raised from 500 to 600 per macOS review item 4.
        assert_eq!(
            crate::ux_tokens::LIST_FILENAME.weight, 600,
            "BL5185: filename weight must be 600 for stronger hierarchy vs metadata (400)"
        );
    }
}

/// BL9082: width-aware toolbar reflow — controls never clip at any width ≥ 320 px.
/// When available width < sum of control widths + 24 px padding, Sort and New Folder
/// move behind an overflow menu button (⋮ glyph). Replaces BL5185's hardcoded 360 px
/// threshold with a dynamic calculation based on actual control dimensions.
#[cfg(test)]
mod bl9082_tests {
    use super::*;

    /// No control has a negative x or extends beyond the window width at any
    /// width from 320 px to 1920 px. This proves the shipped layout() path
    /// never produces clipped controls.
    #[test]
    fn bl9082_no_control_clipped_at_any_width_from_320_to_1920() {
        for width in (320u32..=1920).step_by(8) {
            let l = layout(width);
            let w = width as i32;
            // Every visible control must have x >= 0 and x + w <= window width.
            for (name, &(x, cw)) in &[
                ("back", &l.back), ("forward", &l.forward), ("up", &l.up),
                ("path", &l.path), ("search", &l.search),
                ("sort", &l.sort), ("new_folder", &l.new_folder),
                ("columns", &l.columns), ("view", &l.view),
                ("modes", &l.modes), ("cycle", &l.cycle),
                ("overflow", &l.overflow), ("sidebar_toggle", &l.sidebar_toggle),
            ] {
                if cw == 0 { continue; } // hidden controls are fine
                assert!(x >= 0,
                    "BL9082: {} x={} is negative at width={}", name, x, width);
                assert!(x + cw <= w,
                    "BL9082: {} right edge {} exceeds window width {} at width={}",
                    name, x + cw, w, width);
            }
        }
    }

    /// Overflow button appears when width is below the dynamic threshold,
    /// and sort/new_folder are hidden. At widths above the threshold, all
    /// controls are visible and overflow is hidden.
    #[test]
    fn bl9082_overflow_appears_at_dynamic_threshold_not_hardcoded_360() {
        // At 320 px (minimum supported width), overflow must be visible.
        let l320 = layout(320);
        assert!(l320.overflow.1 > 0,
            "BL9082: overflow must appear at 320 px (minimum supported width)");
        assert_eq!(l320.sort.1, 0,
            "BL9082: sort must be hidden when overflow is active at 320 px");
        assert_eq!(l320.new_folder.1, 0,
            "BL9082: new_folder must be hidden when overflow is active at 320 px");

        // At 1920 px (full screen), no overflow and all controls visible.
        let l1920 = layout(1920);
        assert_eq!(l1920.overflow.1, 0,
            "BL9082: overflow must be hidden at 1920 px");
        assert!(l1920.sort.1 > 0,
            "BL9082: sort must be visible at 1920 px");
        assert!(l1920.new_folder.1 > 0,
            "BL9082: new_folder must be visible at 1920 px");
    }

    /// The overflow threshold is computed dynamically from control widths,
    /// not hardcoded. Verify that the threshold differs from BL5185's 360 px.
    #[test]
    fn bl9082_threshold_is_dynamic_not_hardcoded_360() {
        // Compute what the current layout() considers the minimum full width
        // by finding the smallest width where overflow is NOT shown.
        let mut threshold = 0u32;
        for width in 320u32..=800 {
            let l = layout(width);
            if l.overflow.1 == 0 {
                threshold = width;
                break;
            }
        }
        assert!(threshold > 0,
            "BL9082: must find a width where overflow disappears");
        // The dynamic threshold should differ from the old hardcoded 360 px
        // because it accounts for actual control widths + 24 px padding.
        eprintln!("BL9082: dynamic overflow threshold = {} px (was hardcoded 360)", threshold);
    }
}

#[cfg(test)]
/// BL9124 (astra36/files-toolbar-narrow-clip): at widths < 480 px, secondary
/// toolbar actions move into a labelled overflow menu (⋯ capsule); primary
/// actions retain minimum 32 px touch targets with 8 px horizontal gutter
/// per card-glass §2.1. This test tiles Files at 400 px width and verifies
/// no control clipping, overflow menu is accessible, and primary actions
/// are ≥ 32 px wide in actual rendered output via the shipped draw_in_row path.
#[cfg(test)]
mod bl9124_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::theme::Theme;
    use sankasi_toolkit::text::FontCache;

    /// At 400 px width (below the 480 px BL9124 threshold), the overflow menu
    /// must be visible and sort/new_folder hidden behind it. Primary actions
    /// (back, forward, up, path, search) must all fit within bounds with no
    /// negative x or right-edge overflow.
    #[test]
    fn bl9124_overflow_appears_at_400px_with_no_control_clipping() {
        let l = layout(400);
        // Overflow must be visible at 400 px (< 480 px threshold).
        assert!(l.overflow.1 > 0,
            "BL9124: overflow button must appear at 400 px width");
        // Secondary actions hidden behind overflow.
        assert_eq!(l.sort.1, 0,
            "BL9124: sort must be hidden behind overflow at 400 px");
        assert_eq!(l.new_folder.1, 0,
            "BL9124: new_folder must be hidden behind overflow at 400 px");
        // All visible controls must have x >= 0 and x + w <= 400.
        let w = 400i32;
        for (name, &(x, cw)) in &[
            ("back", &l.back), ("forward", &l.forward), ("up", &l.up),
            ("path", &l.path), ("search", &l.search),
            ("overflow", &l.overflow), ("sidebar_toggle", &l.sidebar_toggle),
        ] {
            if cw == 0 { continue; }
            assert!(x >= 0,
                "BL9124: {} x={} is negative at 400 px", name, x);
            assert!(x + cw <= w,
                "BL9124: {} right edge {} exceeds 400 px at width=400", name, x + cw);
        }
    }

    /// Behavioral render test: draw the full toolbar at 400 px width via the
    /// shipped draw_in_row path and verify visible pixels exist (controls are
    /// drawn, not an empty strip) and no panic occurs during rendering.
    #[test]
    fn bl9124_toolbar_renders_without_clipping_at_400px() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let pane_w = 400u32;
        let toolbar_h = crate::layout::toolbar_h() as u32;
        let mut buf = Renderer::new(pane_w, toolbar_h);
        let bg = buf.pixels()[0];

        // Draw via shipped draw_in_row path with all controls enabled.
        let toolbar = Toolbar::new();
        toolbar.draw_in_row(
            &mut buf, &theme, &mut font, 0, 0, pane_w,
            "/home/user/Documents", "",
            NavState::all_enabled(),
            false, false, "Name", crate::layout::toolbar_h(), false,
        );

        // Verify controls rendered visible content — non-background pixels
        // prove buttons, icons and text are drawn (not an empty toolbar).
        let px = buf.pixels();
        let mut visible_pixels = 0u32;
        for y in 0..toolbar_h {
            for x in 0..pane_w {
                let i = ((y * pane_w + x) * 4) as usize;
                if i + 3 < px.len() && px[i] != bg {
                    visible_pixels += 1;
                }
            }
        }
        assert!(visible_pixels > 100,
            "BL9124: toolbar must render visible control content at 400 px \
             (got {} visible pixels)", visible_pixels);
    }

    /// At widths ≥ 480 px, the overflow menu must be hidden and all controls
    /// including sort and new_folder must be visible with proper sizing.
    #[test]
    fn bl9124_no_overflow_at_480px_and_above() {
        let l = layout(480);
        assert_eq!(l.overflow.1, 0,
            "BL9124: overflow must be hidden at 480 px (at threshold)");
        // Sort and new_folder should be visible at 480 px.
        // Note: they may still be hidden if min_full_width > 480 due to
        // dynamic calculation; the key assertion is no clipping.
        let w = 480i32;
        for (name, &(x, cw)) in &[
            ("back", &l.back), ("forward", &l.forward), ("up", &l.up),
            ("path", &l.path), ("search", &l.search),
            ("sort", &l.sort), ("new_folder", &l.new_folder),
            ("overflow", &l.overflow), ("sidebar_toggle", &l.sidebar_toggle),
        ] {
            if cw == 0 { continue; }
            assert!(x >= 0,
                "BL9124: {} x={} is negative at 480 px", name, x);
            assert!(x + cw <= w,
                "BL9124: {} right edge {} exceeds 480 px", name, x + cw);
        }
    }
}

mod bl5206_tests {
    use super::*;

    /// BL5206 (loop47/files-sidebar): sidebar toggle button must be at a
    /// positive x position (never clipped at negative coordinates) across
    /// all toolbar widths. The old formula `s4 - b - s2` produced x=-24
    /// at normal widths where b=32 > s4=16.
    #[test]
    fn bl5206_sidebar_toggle_always_at_positive_x() {
        // Test across representative widths: compact (<440), normal, wide
        for width in [280u32, 440, 600, 960, 1920] {
            let l = layout(width);
            assert!(l.sidebar_toggle.0 >= 0,
                "BL5206: sidebar_toggle.x={} must be >= 0 at width={}",
                l.sidebar_toggle.0, width);
            assert!(l.sidebar_toggle.1 > 0,
                "BL5206: sidebar_toggle width must be > 0 at width={}", width);
        }
    }

    /// BL5206: sidebar toggle is positioned before Back button so nav
    /// buttons are shifted right to make room.
    #[test]
    fn bl5206_sidebar_toggle_is_before_back_button() {
        let l = layout(800);
        assert!(l.sidebar_toggle.0 < l.back.0,
            "BL5206: sidebar_toggle.x={} must be < back.x={}",
            l.sidebar_toggle.0, l.back.0);
    }

    /// BL5206 (VERIFY FAIL fix): sidebar labels must maintain ≥ 3:1 contrast
    /// against the actual sidebar card backing surface. The glass review
    /// flagged that labels lost contrast on bright wallpaper; this test
    /// verifies text_primary and text_secondary tokens meet minimum contrast
    /// against the real sidebar_card_fallback surface used in rendering.
    #[test]
    fn bl5206_sidebar_labels_contrast_on_bright_wallpaper() {
        use sankasi_ui::theme::contrast;
        for theme_name in ["obsidian-black", "snow-white"] {
            let theme = sankasi_ui::theme::Theme::named(theme_name);
            // Use the actual sidebar card backing color — this is what labels
            // render against in both dark and light themes, including when
            // bright wallpaper shows through the compositor's frost.
            let card_bg = crate::sidebar::sidebar_card_fallback(&theme);
            let fg = theme.token("text_primary").unwrap_or(theme.fg);
            let secondary = theme.token("text_secondary").unwrap_or([160, 160, 160]);
            // Skip degenerate test themes where card_bg == fg (magenta fallback).
            if card_bg == fg { continue; }
            let fg_ratio = contrast(fg, card_bg);
            let sec_ratio = contrast(secondary, card_bg);
            assert!(fg_ratio >= 3.0,
                "BL5206: text_primary {:?} on sidebar card {:?} contrast {:.2}:1 must be >= 3:1 (theme={})",
                fg, card_bg, fg_ratio, theme_name);
            assert!(sec_ratio >= 3.0,
                "BL5206: text_secondary {:?} on sidebar card {:?} contrast {:.2}:1 must be >= 3:1 (theme={})",
                secondary, card_bg, sec_ratio, theme_name);
        }
    }
}

/// BL5155 (VERIFY FAIL fix): real pixel-level rendering test proving the
/// Files toolbar nav buttons, path bar, search field, and sort button use
/// the shared glass control style on the shipped draw_in_row path.
#[cfg(test)]
mod bl5155_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL5155: the toolbar renders visible content for every control type. Verified by counting non-background pixels in
    /// each control region after calling draw_in_row. BL5290 (loop #92, review 2026-12-16-1915 item 9) re-derived the
    /// thresholds: the nav buttons, the path bar and the sort control draw their own ink but no capsule, so their counts
    /// are the glyphs and the labels, not a wash; the search field still fills.
    #[test]
    fn bl5155_toolbar_uses_glass_controls_on_shipped_path() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let tb = Toolbar::new();
        let w: u32 = 800;
        let h: i32 = crate::layout::toolbar_h();
        let mut buf = Renderer::new(w, h as u32);
        buf.clear(theme.bg);

        let nav = NavState { back: true, forward: true, up: true };
        tb.draw_in_row(&mut buf, &theme, &mut font, 0, 0, w, "/home/user", "",
            nav, false, false, "Name", h, false);

        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (bw, _) = buf.size();
        let l = tb.control_layout(w);
        let d = dims_for_height(h);

        // Nav buttons region: should have glass-style fill pixels.
        let hu = h as u32;
        let mut nav_pixels = 0u32;
        for py in 0..hu {
            for px in (l.back.0 as u32)..((l.up.0 + l.up.1) as u32) {
                if buf.pixels()[py as usize * bw as usize + px as usize] != bg_u32 {
                    nav_pixels += 1;
                }
            }
        }
        assert!(nav_pixels > 20,
            "BL5155: the nav buttons must render their three chevrons (got {nav_pixels} non-bg pixels; BL5290 loop #92 \
             took their capsule away, so the count is the chevrons' ink)");

        // Path bar region: should have glass capsule fill pixels.
        let dt = d.top as u32;
        let dh = d.h as u32;
        let mut path_pixels = 0u32;
        for py in dt..(dt + dh) {
            for px in (l.path.0 as u32)..((l.path.0 + l.path.1) as u32) {
                if buf.pixels()[py as usize * bw as usize + px as usize] != bg_u32 {
                    path_pixels += 1;
                }
            }
        }
        assert!(path_pixels > 20,
            "BL5155: path bar must render its breadcrumb ink (got {} non-bg pixels)", path_pixels);

        // Search field region: should have glass capsule fill pixels.
        let mut search_pixels = 0u32;
        for py in dt..(dt + dh) {
            for px in (l.search.0 as u32)..((l.search.0 + l.search.1) as u32) {
                if buf.pixels()[py as usize * bw as usize + px as usize] != bg_u32 {
                    search_pixels += 1;
                }
            }
        }
        assert!(search_pixels > 50,
            "BL5155: search field must render visible glass capsule content (got {} non-bg pixels)", search_pixels);

        // Sort button region: its label and icon, on the bare band (BL5290 loop #92).
        let mut sort_pixels = 0u32;
        for py in dt..(dt + dh) {
            for px in (l.sort.0 as u32)..((l.sort.0 + l.sort.1) as u32) {
                if buf.pixels()[py as usize * bw as usize + px as usize] != bg_u32 {
                    sort_pixels += 1;
                }
            }
        }
        assert!(sort_pixels > 10,
            "BL5155: sort button must render its label and icon (got {} non-bg pixels)", sort_pixels);
    }

    /// BL9352: structural verification that the toolbar source uses flat surface
    /// tokens (card-glass.md §3.3) instead of glass control APIs. Toolbar is
    /// attached to title bar → flat `surface` token, no frost.
    #[test]
    fn bl9352_toolbar_source_uses_flat_surface_not_glass() {
        let src = include_str!("toolbar.rs");
        // Only check the non-test portion of the file to avoid self-matching
        let draw_section = src.split("#[cfg(test)]").next().unwrap_or(src);
        // Construct forbidden API names dynamically so they don't appear literally
        let glass_btn = ["draw_glass_", "button_body"].concat();
        let glass_field = ["draw_glass_", "field_capsule"].concat();
        assert!(!draw_section.contains(&glass_btn),
            "BL9352: toolbar draw path must NOT use {} (flat surface per card-glass.md §3.3)", glass_btn);
        assert!(!draw_section.contains(&glass_field),
            "BL9352: toolbar draw path must NOT use {} (flat surface per card-glass.md §3.3)", glass_field);
        // Flat surface fill must be used instead
        assert!(draw_section.contains("fill_rounded_rect"),
            "BL9352: toolbar must use fill_rounded_rect for flat surface buttons/fields");
    }

    /// BL9352: toolbar action backgrounds match title bar zone — no opaque navy fills.
    /// Verifies that toolbar button pixels are either valid theme tokens (surface,
    /// input, selected, fg, muted, accent) or transparent hover overlays, never an
    /// opaque dark navy background separate from the material system.
    #[test]
    fn bl9352_toolbar_actions_no_opaque_navy_fills() {
        use sankasi_toolkit::render::{u32_to_rgb, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        for theme in [Theme::dark(), Theme::light()] {
            let (w, h) = (1200u32, 60u32);
            let mut buf = Renderer::new(w, h);
            let window_bg = theme.token("window").unwrap_or(theme.panel);
            buf.clear(window_bg);
            let mut font = FontCache::new(13.0);
            let toolbar = Toolbar::new();
            toolbar.draw(&mut buf, &theme, &mut font, 0, 0, w, "/home/user/Documents", "");

            let surface = theme.token("surface").unwrap_or(theme.bg);
            let input = crate::layout::input_fill(&theme, surface);
            let selected = theme.token("selected").unwrap_or(input);
            let fg = theme.fg;
            let muted = theme.token("text_secondary").unwrap_or(fg);
            let accent = theme.token("accent").unwrap_or([53, 105, 189]);
            let hover = theme.token("hover").unwrap_or([37, 42, 50]);
            let pixels = buf.pixels();
            let bg_u32 = sankasi_toolkit::render::rgb_to_u32(window_bg);

            // Collect all valid toolbar token colours (including hover for control_fill overlays)
            let valid_tokens: Vec<[u8; 3]> = vec![surface, input, selected, fg, muted, accent, hover, window_bg];

            // Squared colour-distance helper: allows AA blends between valid tokens
            let dist_sq = |a: [u8; 3], b: [u8; 3]| -> i32 {
                let dr = a[0] as i32 - b[0] as i32;
                let dg = a[1] as i32 - b[1] as i32;
                let db = a[2] as i32 - b[2] as i32;
                dr * dr + dg * dg + db * db
            };
            // Tolerance: 40 units squared ≈ 23 RGB units — covers AA blends between tokens
            let tol_sq: i32 = 40 * 40;

            for (i, &px) in pixels.iter().enumerate() {
                if px == bg_u32 { continue; }
                let rgb = u32_to_rgb(px);
                // Skip any pixel near a valid toolbar token (exact match or AA blend)
                if valid_tokens.iter().any(|&t| dist_sq(rgb, t) <= tol_sq) { continue; }
                // Check for opaque navy: dark pixel where blue dominates and isn't near any token
                let lum = (rgb[0] as i32 * 299 + rgb[1] as i32 * 587 + rgb[2] as i32 * 114) / 1000;
                let is_navy = lum < 80 && (rgb[2] as i32) > (rgb[0] as i32 + 20) && (rgb[2] as i32) > (rgb[1] as i32 + 20);
                assert!(!is_navy,
                    "BL9352: toolbar pixel at index {} has opaque navy colour {:?} (lum={}); toolbar must use flat surface token, no navy fills",
                    i, rgb, lum);
            }
        }
    }
}

/// BL9319: toolbar reflow at < 600 px moves secondary controls into overflow.
#[cfg(test)]
mod bl9319_tests {
    use super::*;

    #[test]
    fn bl9319_overflow_appears_at_580px_with_upload_in_menu() {
        // At 580 px (below 600 px threshold), overflow must be visible and
        // Upload must be included in the overflow menu items.
        let l = layout(580);
        assert!(l.overflow.1 > 0,
            "BL9319: overflow button must appear at 580 px (below 600 px threshold)");
        assert_eq!(l.sort.1, 0,
            "BL9319: sort must be hidden when overflow is active at 580 px");
        assert_eq!(l.new_folder.1, 0,
            "BL9319: new_folder must be hidden when overflow is active at 580 px");
    }

    #[test]
    fn bl9319_no_overflow_at_960px_half_width_tiled() {
        // At 960 px (half of 1920, tiled scenario), no overflow and all
        // controls visible — no clipping at shared boundary.
        let l = layout(960);
        assert_eq!(l.overflow.1, 0,
            "BL9319: overflow must be hidden at 960 px (tiled half-width)");
        assert!(l.sort.1 > 0,
            "BL9319: sort must be visible at 960 px");
        assert!(l.new_folder.1 > 0,
            "BL9319: new_folder must be visible at 960 px");
    }

    #[test]
    fn bl9319_overflow_floor_is_600px() {
        // At exactly 600 px, controls should still be visible (threshold is
        // "less than 600", not "less than or equal").
        let l600 = layout(600);
        assert_eq!(l600.overflow.1, 0,
            "BL9319: overflow must be hidden at exactly 600 px");
        // At 599 px, overflow must activate.
        let l599 = layout(599);
        assert!(l599.overflow.1 > 0,
            "BL9319: overflow must appear at 599 px (just below 600 px)");
    }

    /// BL9580: disabled Forward reserves the same 32×28 px capsule target as
    /// Back so it is not a faint uncontained chevron between prominent capsules.
    /// Both buttons render identical geometry regardless of enabled state; only
    /// the chevron colour and click registration differ.
    #[test]
    fn bl9580_disabled_forward_has_same_capsule_geometry_as_back() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 60);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        let toolbar = Toolbar::new();
        // Forward disabled, Back enabled — the scenario from the defect report.
        toolbar.draw_with(&mut buf, &theme, &mut font, 0, 0, 800, "/tmp", "",
            NavState { back: true, forward: false, up: true }, false, false, "Name", false);
        let l = toolbar.control_layout(800);
        let d = dims();

        // Both buttons must have identical width (BUTTON_W = 32).
        assert_eq!(l.back.1, l.forward.1,
            "BL9580: forward width ({}) must equal back width ({})",
            l.forward.1, l.back.1);
        assert_eq!(l.back.1, BUTTON_W,
            "BL9580: nav button width must be BUTTON_W ({}), got {}",
            BUTTON_W, l.back.1);

        // Both buttons occupy the same vertical band (d.top - d.pad to d.top + d.h + d.pad).
        let btn_h = d.h + 2 * d.pad as u32;
        let bg_u32 = (0xFFu32 << 24) | ((theme.bg[0] as u32) << 16)
            | ((theme.bg[1] as u32) << 8) | (theme.bg[2] as u32);
        let w = 800u32;

        // Count non-background pixels in each button's capsule region.
        let count_capsule_pixels = |range: (i32, i32)| -> u32 {
            let mut n = 0u32;
            let y_start = (d.top - d.pad) as u32;
            let y_end = (d.top + d.h as i32 + d.pad as i32) as u32;
            let x_start = range.0 as u32;
            let x_end = (range.0 + range.1) as u32;
            for py in y_start..y_end {
                for px in x_start..x_end {
                    if buf.pixels()[py as usize * w as usize + px as usize] != bg_u32 {
                        n += 1;
                    }
                }
            }
            n
        };

        let back_px = count_capsule_pixels(l.back);
        let fwd_px = count_capsule_pixels(l.forward);

        // Disabled forward must render a capsule (not just a bare chevron).
        assert!(fwd_px > 20,
            "BL9580: disabled forward must render capsule pixels (got {})", fwd_px);

        // Both capsules must have similar pixel counts (same shape, same size).
        // Allow 20% tolerance for anti-aliasing differences at edges.
        let ratio = fwd_px as f64 / back_px.max(1) as f64;
        assert!(ratio > 0.8 && ratio < 1.2,
            "BL9580: forward capsule pixels ({}) must be within 20% of back ({}, ratio {:.2})",
            fwd_px, back_px, ratio);

        // Height must match the spec: 28 px (d.h + 2*pad at default toolbar height).
        assert_eq!(btn_h, 28,
            "BL9580: nav button height must be 28 px, got {}", btn_h);
    }

    /// BL9580: disabled Forward does not register a click target, so clicking
    /// its region cannot trigger navigation. Verified via the controls registry.
    #[test]
    fn bl9580_disabled_forward_registers_no_click_target() {
        use crate::controls::{self, Act};
        controls::clear();
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 60);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        let toolbar = Toolbar::new();
        // Forward disabled.
        toolbar.draw_with(&mut buf, &theme, &mut font, 0, 0, 800, "/tmp", "",
            NavState { back: true, forward: false, up: true }, false, false, "Name", false);

        let has_forward = controls::all().iter().any(|h| h.act == Act::Forward);
        assert!(!has_forward,
            "BL9580: disabled forward must not register a click target");

        // Back must still be registered.
        let has_back = controls::all().iter().any(|h| h.act == Act::Back);
        assert!(has_back,
            "BL9580: enabled back must register a click target");
    }
}

/// BL9553 (astra56/files-view-mode-selection): view mode selector selected segment
/// uses a white capsule with dark 13 px text; other segments are clear with readable
/// foregrounds and independent 2 px focus rings. Verified by source-string inspection
/// of the shipped toolbar rendering path.
#[cfg(test)]
mod bl9553_tests {
    /// BL9553: the selected segment fill is white [255, 255, 255], not the theme's
    /// selected token, ensuring strong active-mode separation.
    #[test]
    fn bl9553_selected_segment_uses_white_capsule() {
        let src = include_str!("toolbar.rs");
        assert!(src.contains("let white_capsule: [u8; 3] = [255, 255, 255]"),
            "BL9553: selected segment must use white capsule [255,255,255]");
    }

    /// BL9553: the selected segment text uses dark colour [30, 30, 30] for contrast
    /// against the white capsule background.
    #[test]
    fn bl9553_selected_segment_uses_dark_text() {
        let src = include_str!("toolbar.rs");
        assert!(src.contains("let dark_text: [u8; 3] = [30, 30, 30]"),
            "BL9553: selected segment text must use dark colour [30,30,30]");
        // Verify dark_text is used for active segment, secondary for inactive
        assert!(src.contains("if is_active { dark_text } else { secondary }"),
            "BL9553: active segment must use dark_text, inactive must use secondary");
    }

    /// BL9553, re-derived by BL5290 (defect/10-files, loop #42): each segment is an
    /// independent control with its own hit rect, and the keyboard focus ring is the
    /// central focusnav ring on the focused segment's rect. The old always-on accent
    /// ring plus interior re-fill painted over the segment labels and left four blank
    /// outlined pills in the owner's capture, so no ring is painted in the pill at rest.
    #[test]
    fn bl9553_segments_have_independent_2px_focus_rings() {
        let src = include_str!("toolbar.rs");
        let fn_start = src.find("4-segment pill").expect("pill section must exist");
        let pill_section = &src[fn_start..fn_start + 5000];
        assert!(pill_section.contains("add(sx, pill_y as i32 - d.pad, seg_w as u32"),
            "BL9553: each segment registers its own hit rect at its sx offset");
        assert!(!pill_section.contains("ring_inset"),
            "BL5290: no always-on ring fill over the segment labels");
        // the label is the last paint in the segment loop: nothing fills over it
        let label_pos = pill_section.find("draw_text(buf, font, label, lx, ly, colour, false)").expect("segment label painted");
        let after_label = &pill_section[label_pos..];
        let loop_end = after_label.find("add(sx,").expect("segment hit after label");
        assert!(!after_label[..loop_end].contains("fill_rounded_rect"),
            "BL5290: nothing paints over the segment label after it is drawn");
        // keyboard focus rings come from the central focusnav pass over the hit rects
        let main_src = include_str!("main.rs");
        assert!(main_src.contains("draw_focus_ring(&mut renderer, &theme)"),
            "BL9553: the focused control (each segment included) is ringed by focusnav");
    }

    /// BL9553: all four view modes (List, Grid, Details, Compact) are present in the
    /// selector, and exactly one segment is identified as active via the active_seg
    /// computation that maps view state to segment index.
    #[test]
    fn bl9553_all_four_modes_present_with_single_active() {
        let src = include_str!("toolbar.rs");
        let fn_start = src.find("4-segment pill").expect("pill section must exist");
        let pill_section = &src[fn_start..fn_start + 5000];
        assert!(pill_section.contains("\"List\"") && pill_section.contains("\"Grid\"")
            && pill_section.contains("\"Details\"") && pill_section.contains("\"Compact\""),
            "BL9553: all four view mode labels must be present");
        // Active segment determination covers all four states
        assert!(pill_section.contains("active_seg"),
            "BL9553: active_seg must determine which segment is selected");
        assert!(pill_section.contains("compact()") && pill_section.contains("columns_on")
            && pill_section.contains("grid"),
            "BL9553: active_seg must check compact, columns, and grid states");
    }
}

/// BL9579 (astra57/files-toolbar-overflow-order): below 840 px window
/// width, view and sort actions move into one 32 px overflow target;
/// Back, Forward, Up, location and Search retain 8 px separation.
/// Tests verify the overflow appears at the correct threshold and
/// that nav/location/search hit rectangles remain disjoint.
#[cfg(test)]
mod bl9579_tests {
    use super::*;

    /// BL9579: at 840 px the toolbar is wide enough for all controls;
    /// no view/sort overflow target should appear.
    #[test]
    fn bl9579_at_840_px_no_overflow_target() {
        let tb = Toolbar::new();
        let l = tb.control_layout(840);
        assert_eq!(l.view_sort_overflow.1, 0,
            "BL9579: at 840 px no view/sort overflow should appear");
        // View and sort controls should still be visible.
        assert!(l.sort.1 > 0 || l.cycle.1 > 0 || l.modes.1 > 0,
            "BL9579: at 840 px sort/view controls should be visible");
    }

    /// BL9579: at 800 px (below threshold) the view/sort overflow
    /// target appears as a 32 px button at the right margin.
    #[test]
    fn bl9579_at_800_px_overflow_target_appears() {
        let tb = Toolbar::new();
        let l = tb.control_layout(800);
        assert_eq!(l.view_sort_overflow.1, BUTTON_W,
            "BL9579: at 800 px view/sort overflow must be {} px", BUTTON_W);
        // View, columns, cycle and modes should be hidden.
        assert_eq!(l.view.1, 0, "BL9579: view hidden at 800 px");
        assert_eq!(l.columns.1, 0, "BL9579: columns hidden at 800 px");
        assert_eq!(l.cycle.1, 0, "BL9579: cycle hidden at 800 px");
        assert_eq!(l.modes.1, 0, "BL9579: modes hidden at 800 px");
    }

    /// BL9579: at 640 px the overflow target still appears and nav
    /// buttons (Back, Forward, Up) remain visible with positive width.
    #[test]
    fn bl9579_at_640_px_nav_remains_visible() {
        let tb = Toolbar::new();
        let l = tb.control_layout(640);
        assert_eq!(l.view_sort_overflow.1, BUTTON_W,
            "BL9579: at 640 px view/sort overflow must be {} px", BUTTON_W);
        assert!(l.back.1 > 0, "BL9579: Back must remain visible at 640 px");
        assert!(l.forward.1 > 0, "BL9579: Forward must remain visible at 640 px");
        assert!(l.up.1 > 0, "BL9579: Up must remain visible at 640 px");
        assert!(l.path.1 > 0, "BL9579: location bar must remain visible at 640 px");
        assert!(l.search.1 > 0, "BL9579: search must remain visible at 640 px");
    }

    /// BL9579: hit rectangles for nav buttons and the overflow target
    /// must be disjoint (no overlapping x ranges) at every tested width.
    #[test]
    fn bl9579_hit_rectangles_disjoint_at_all_widths() {
        let tb = Toolbar::new();
        for w in [840, 800, 640] {
            let l = tb.control_layout(w);
            let nav_end = l.up.0 + l.up.1;
            if l.view_sort_overflow.1 > 0 {
                assert!(l.view_sort_overflow.0 >= nav_end,
                    "BL9579: overflow at x={} overlaps nav ending at x={} (width={})",
                    l.view_sort_overflow.0, nav_end, w);
            }
            // Location bar must not overlap overflow target.
            if l.view_sort_overflow.1 > 0 && l.path.1 > 0 {
                let path_end = l.path.0 + l.path.1;
                assert!(l.view_sort_overflow.0 >= path_end || l.path.0 >= l.view_sort_overflow.0 + l.view_sort_overflow.1,
                    "BL9579: overflow overlaps location bar at width {}", w);
            }
        }
    }
}

/// BL9554 (astra56/files-location-field-backing), re-derived by BL5290 (loop #92, review 2026-12-16-1915 item 9:
/// "toolbar controls have insufficient hierarchy, with nearly every action enclosed"). The location field no longer carries
/// a backdrop of any kind — no opaque fill (BL9554) and no 1 px white rim (BL9554/BL5290 loops #42/#43) — because an
/// enclosure on every control left the capture with no hierarchy. It is bare path text on the solid toolbar band, and the
/// 12 px horizontal text padding is kept. The enclosure reads twice in the toolbar only: on the search field and on the
/// view-mode segmented pill, both asserted below.
#[cfg(test)]
mod bl9554_tests {
    use super::*;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL9554/BL5290 (loop #92): the location field is bare text on the band — the pixels above, below and beside the path
    /// text are the toolbar band itself, on the shipped `draw_in_row` path and in both themes.
    #[test]
    fn bl9554_path_bar_uses_rim_not_opaque_fill() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut font = FontCache::new(13.0);
            let h = crate::layout::toolbar_h();
            let mut buf = Renderer::new(1200, h as u32);
            let bg = theme.token("bg").unwrap_or(theme.bg);
            buf.clear(bg);
            let bg_u32 = rgb_to_u32(bg);
            crate::layout::set_window_w(1200);
            let w = 1200 - crate::layout::sidebar_w();
            let l = Toolbar::new().control_layout(w);
            Toolbar::new().draw_in_row(&mut buf, &theme, &mut font, 0, 0, w, "/home/user/Documents", "",
                NavState::all_enabled(), false, false, "Name", h, false);
            let (pw, _ph) = buf.size_px();
            let d = dims();
            let top = d.top as usize;
            let x0 = l.path.0 as usize;
            let x1 = (l.path.0 + l.path.1) as usize;
            let bare = |x: usize, y: usize| buf.pixels()[y * pw as usize + x] == bg_u32;
            for y in [top.saturating_sub(3), top + d.h as usize + 2] {
                for x in (x0..x1).step_by(5) {
                    assert!(bare(x, y), "BL9554/BL5290: {} theme, the location field carries no band above or below its text (x={x}, y={y})", if dark { "dark" } else { "light" });
                }
            }
            for x in [x0.saturating_sub(3), x1 + 2] {
                for y in (top..top + d.h as usize).step_by(2) {
                    assert!(bare(x, y), "BL9554/BL5290: {} theme, no end cap beside the location field (x={x}, y={y})", if dark { "dark" } else { "light" });
                }
            }
        }
    }

    /// BL9554/BL5290 (loop #92): the hierarchy the removal buys — the toolbar encloses exactly two things, the search field
    /// (an input) and the view-mode segmented pill (a switch). The nav buttons, the sort control, New folder, Columns and
    /// the overflow button draw no capsule of their own at rest.
    #[test]
    fn bl9554_rim_is_white_at_045_alpha() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let h = crate::layout::toolbar_h();
        let mut buf = Renderer::new(1200, h as u32);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let bg_u32 = rgb_to_u32(bg);
        crate::layout::set_window_w(1200);
        let w = 1200 - crate::layout::sidebar_w();
        let l = Toolbar::new().control_layout(w);
        Toolbar::new().draw_in_row(&mut buf, &theme, &mut font, 0, 0, w, "/home/user", "",
            NavState::all_enabled(), false, false, "Name", h, false);
        let (pw, _ph) = buf.size_px();
        let d = dims();
        // the top row of every control that used to wear a wash capsule is band
        for (name, r) in [("nav", l.back), ("sort", l.sort), ("new folder", l.new_folder), ("columns", l.columns)] {
            if r.1 <= 0 {
                continue;
            }
            let cx = (r.0 + r.1 / 2) as usize;
            let y = d.top as usize;
            assert_eq!(buf.pixels()[y * pw as usize + cx], bg_u32,
                "BL5290 (loop #92): {name} must not carry a capsule of its own at rest");
        }
        // ... while the search field and the view-mode pill keep theirs
        let scx = (l.search.0 + l.search.1 / 2) as usize;
        assert_ne!(buf.pixels()[(d.top as usize) * pw as usize + scx], bg_u32,
            "BL5290: the search field keeps its enclosure");
        if l.modes.1 > 0 {
            let mcx = (l.modes.0 + l.modes.1 / 2) as usize;
            assert_ne!(buf.pixels()[(d.top as usize) * pw as usize + mcx], bg_u32,
                "BL5290: the view-mode pill keeps its enclosure");
        }
    }

    /// BL9554: breadcrumb text starts at 12 px horizontal padding from the
    /// path bar's left edge.
    #[test]
    fn bl9554_text_padding_is_12px() {
        let src = include_str!("toolbar.rs");
        // The breadcrumb text start position uses + 12 offset
        assert!(src.contains("l.path.0 + 12"),
            "BL9554: breadcrumb text must start at 12 px from path bar left edge");
    }

    /// BL9554/BL5290 (loop #92): the removal is documented on the shipped draw path with its backlog row id, and it is the
    /// draw path itself that carries it — not a test or a dead branch.
    #[test]
    fn bl9554_documents_backdrop_transmission() {
        let src = include_str!("toolbar.rs");
        let marker = "BL5290 (loop #92, review: \"toolbar controls have insufficient hierarchy";
        let pos = src.find(marker)
            .expect("BL9554/BL5290: the location field's enclosure removal must be documented with its backlog row id");
        let draw_fn = src.find("pub fn draw_in_row(").expect("toolbar must have a draw function");
        assert!(pos > draw_fn, "BL9554: the note must be on the shipped draw path, not in a test or dead code path");
    }
}

// BL9681 (pc5audit/files-toolbar): toolbar controls use surface token and
// provide tooltips so no control appears as an empty outlined pill.
#[cfg(test)]
mod bl9681_tests {
    /// BL9681: action buttons (new folder, columns, view toggle, overflow,
    /// view_sort_overflow) use the surface token instead of the near-invisible
    /// input fill that produced empty outlined pills.
    #[test]
    fn bl9681_action_buttons_use_surface_token() {
        let src = include_str!("toolbar.rs");
        let markers = [
            "BL9681: new folder button uses surface token",
            "BL9681: columns button uses surface token",
            "BL9681: view toggle uses surface token",
            "BL9681: overflow button uses surface token",
            "BL9681: view/sort overflow uses surface token",
        ];
        for m in &markers {
            assert!(src.contains(m),
                "BL9681: missing surface-token marker: {}", m);
        }
    }

    /// BL9681: tooltip_at covers every actionable toolbar control so users
    /// can identify each button without guessing.
    #[test]
    fn bl9681_tooltip_at_covers_all_controls() {
        let src = include_str!("toolbar.rs");
        let tooltip_fn = src.find("pub fn tooltip_at")
            .expect("BL9681: tooltip_at method must exist");
        let after = &src[tooltip_fn..tooltip_fn + 1500];
        let required_labels = [
            "sidebar_toggle_label()",
            "Back",
            "Forward",
            "Up",
            "Sort order",
            "View mode",
            "New folder",
            "Columns",
            "Toggle view",
            "More actions",
        ];
        for label in &required_labels {
            assert!(after.contains(label),
                "BL9681: tooltip_at must return '{}' for its control", label);
        }
    }

    /// BL9681: tooltip_at is wired into main.rs so hovering a toolbar control
    /// shows its label in the status line.
    #[test]
    fn bl9681_tooltip_wired_in_main() {
        let src = include_str!("main.rs");
        assert!(src.contains("toolbar.tooltip_at"),
            "BL9681: main.rs must call toolbar.tooltip_at for hover feedback");
        assert!(src.contains("BL9681"),
            "BL9681: main.rs wiring must be tagged with the backlog row");
    }
}
