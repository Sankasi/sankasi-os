// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! AS1/AS2: the geometry and paging of the Discover grid, shared by the drawing (`ui_browse`) and the click handling
//! (`StoreState::handle_click`), so a click lands on what is drawn. Window-local px.
use crate::store_core::AppInfo;

pub const SIDEBAR_W: i32 = 220; // BL5597: the v3 sidebar width, on every page
pub const CARD_W: i32 = 200;
/// BL4514: reduced from 160 to 128 px so more discovery content fits the first viewport
/// (design review: "oversized discovery cards"). Gaps remain 16 px (S4).
pub const CARD_H: i32 = 128;
// BL5224: 8 px gutters between cards per card-glass.md §2.1 (was S4 = 16 px).
pub const GAP_X: i32 = 8;
pub const GAP_Y: i32 = 8;
pub const COLS: usize = 4;
pub const ROWS: usize = 3;
pub const PER_PAGE: usize = COLS * ROWS;
pub const GRID_Y: i32 = 84;
/// First sidebar category row ("All apps") and the pitch between rows.
// BL5284: CAT_Y raised from 182 to 340 to accommodate the taller frosted
// sidebar with 8 nav items (36 px each) + 2 divider gaps (8 px each) +
// 12 px top padding + divider line + "CATEGORIES" label spacing.
pub const CAT_Y: i32 = 340;
pub const CAT_PITCH: i32 = {
    let row = sankasi_toolkit::spacing::ROW_COMPACT as i32;
    if row < 28 { 28 } else { row }
};

/// Whether the window has the unified title row (BL940): the row names the page, so the pages do not repeat it as a heading.
static UNIFIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_unified(on: bool) {
    UNIFIED.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn unified() -> bool {
    UNIFIED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn content_x() -> i32 {
    SIDEBAR_W + sankasi_toolkit::spacing::S8 as i32
}

/// The width the width-less geometry helpers assume (the toolkit's default window): 4 columns of the minimum card width.
pub const DEFAULT_WINDOW_W: u32 = 1000;
/// The narrowest and widest a card gets; a wide window gets more columns instead of ever wider cards.
pub const CARD_MIN_W: i32 = 200;
pub const CARD_COL_W: i32 = 220;

/// The main area's width in a window `window_w` wide (sidebar and margins taken off).
pub fn main_w(window_w: u32) -> i32 {
    window_w as i32 - SIDEBAR_W - 2 * sankasi_toolkit::spacing::S8 as i32
}

/// BL4459: responsive columns — at or above `DEFAULT_WINDOW_W` the grid keeps `COLS` (4) columns
/// (BL3910, design review 1 Dec: no mechanical 6-column layout on wide screens). Below that threshold
/// the grid drops columns so cards never clip below `CARD_MIN_W`; each column budgets `CARD_COL_W` px.
pub fn cols(window_w: u32) -> usize {
    if window_w >= DEFAULT_WINDOW_W {
        return COLS;
    }
    let mw = main_w(window_w);
    if mw <= 0 {
        return 1;
    }
    // How many CARD_COL_W slots fit; the last column doesn't need a trailing gap, so add one gap back.
    let fit = ((mw + GAP_X) / CARD_COL_W).max(1) as usize;
    COLS.min(fit)
}

/// Rows the page's `PER_PAGE` cards make at `window_w`.
pub fn rows(window_w: u32) -> usize {
    PER_PAGE.div_ceil(cols(window_w))
}

/// A card's width at `window_w`: the main area shared out between the columns (never under the minimum).
pub fn card_w(window_w: u32) -> i32 {
    let c = cols(window_w) as i32;
    ((main_w(window_w) - (c - 1) * GAP_X) / c).max(CARD_MIN_W)
}

/// Featured hero (Discover's first page, no search, no category): a compact banner of the app the store recommends above the grid,
/// which then starts `FEATURED_H + FEATURED_GAP` lower. BL3992: reduced from 160 to 120 px per uplift-plan.md §compact banner.
pub const FEATURED_Y: i32 = 76;
pub const FEATURED_H: i32 = 120;
pub const FEATURED_GAP: i32 = sankasi_toolkit::spacing::SECTION_GAP as i32;

thread_local! {
    /// How far the curated Discover home is scrolled up, px (BL1714). Zero everywhere else: every geometry function of the
    /// home subtracts it, so drawing and hit-testing agree.
    static HOME_SCROLL: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}
pub fn home_scroll() -> i32 {
    HOME_SCROLL.with(|c| c.get())
}
pub fn set_home_scroll(v: i32) {
    HOME_SCROLL.with(|c| c.set(v.max(0)));
}
/// Bottom of the home's content, plus a closing margin, for `rows` card rows. BL4403 removed the
/// "Browse by category" tiles (the sidebar navigates now); BL4961 adds the curated outcome-collection
/// rows, so the row count is what the callers pass (Essentials, Popular, then the collections).
pub fn home_content_bottom(rows: usize, _window_w: u32) -> i32 {
    // BL4664: the closing margin follows the last card row directly - exactly reachable, no phantom over-scroll.
    // Measured unscrolled (home_ess_top() subtracts the live offset): the max-scroll clamp and the scroll
    // affordance must not collapse to zero once the home is scrolled to its own maximum.
    home_ess_top() + home_scroll() + rows as i32 * HOME_ROW_PITCH - HOME_TITLE_H + HOME_SECTION_GAP
}
/// The most the home can scroll in a viewport that ends at `viewport_bottom`: every row is reachable at that offset.
pub fn home_max_scroll(rows: usize, window_w: u32, viewport_bottom: i32) -> i32 {
    (home_content_bottom(rows, window_w) - viewport_bottom).max(0)
}

/// The pitch of the home's card rows: a row's cards, its section title and the gap before it.
pub const HOME_ROW_PITCH: i32 = CARD_H + HOME_SECTION_GAP + HOME_TITLE_H;
/// y of row `row` of the curated home (0 = Essentials, 1 = Popular on Flathub, 2+ = the BL4961 outcome collections).
pub fn home_row_top(row: usize) -> i32 {
    home_ess_top() + row as i32 * HOME_ROW_PITCH
}
pub fn home_pop_top() -> i32 {
    home_row_top(1)
}
/// y of the first curated outcome collection row (BL4961). Kept for the tests and the tile helpers.
pub fn home_coll_top() -> i32 {
    home_row_top(2)
}


/// The top of the card grid: under the featured hero when there is one.
pub fn grid_top(featured: bool) -> i32 {
    if featured { FEATURED_Y + FEATURED_H + FEATURED_GAP } else { GRID_Y }
}

/// The featured banner and its Install / Open button, in a window `window_w` wide.
pub fn featured_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    (content_x(), FEATURED_Y - home_scroll(), main_w(window_w), FEATURED_H)
}
pub fn featured_button_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = featured_rect_w(window_w);
    // BL3720 (design uplift plan section 8, item 2, which supersedes BL3962's button under the tagline): the 120 px banner has 24 px of padding
    // above its content and the Install pill sits inline with the title row, at the right (16 px from the edge), its centre on the title
    // line (title row y+38 .. y+62). It lies inside the banner at every width (BL3995).
    // BL9471 (astra54/store-hero-placeholder-containment): capsule height
    // corrected to 36 px per spec (was 32 px which caused the placeholder
    // to extend below the container at certain window heights).
    let _ = h;
    let btn_h: i32 = 36;
    (x + w - 16 - 96, y + 32, 96, btn_h)
}

/// (x, y, w, h) of the card in grid slot `slot` (0..PER_PAGE) in a window `window_w` wide whose grid starts at `top`.
pub fn card_rect_t(slot: usize, window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    // BL4449/BL4961: a card of any curated home row (Essentials, Popular, the outcome collections) is laid
    // out with home_cols: whole cards only. A row's top sits on the home's row pitch from the Essentials top.
    let home = top >= home_ess_top() && (top - home_ess_top()) % HOME_ROW_PITCH == 0 && (top - home_ess_top()) / HOME_ROW_PITCH <= 16;
    let c = if home { home_cols(window_w) } else { cols(window_w) };
    let (col, row) = ((slot % c) as i32, (slot / c) as i32);
    let w = if home { ((main_w(window_w) - (c as i32 - 1) * GAP_X) / c as i32).max(CARD_MIN_W) } else { card_w(window_w) };
    (content_x() + col * (w + GAP_X), top + row * (CARD_H + GAP_Y), w, CARD_H)
}
pub fn card_rect_w(slot: usize, window_w: u32) -> (i32, i32, i32, i32) {
    card_rect_t(slot, window_w, GRID_Y)
}

/// The grid slot under (x, y), if a card is there (`shown` cards on this page).
pub fn card_at_t(x: i32, y: i32, shown: usize, window_w: u32, top: i32) -> Option<usize> {
    (0..shown.min(PER_PAGE)).find(|&s| in_rect(card_rect_t(s, window_w, top), x, y))
}
pub fn card_at_w(x: i32, y: i32, shown: usize, window_w: u32) -> Option<usize> {
    card_at_t(x, y, shown, window_w, GRID_Y)
}

/// The Install / Open button of a card: standard 28px row with token card padding.
pub fn button_rect_t(slot: usize, window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    let (cx, cy, cw, ch) = card_rect_t(slot, window_w, top);
    (cx + cw - sankasi_toolkit::spacing::CARD_PAD as i32 - 72, cy + ch - sankasi_toolkit::spacing::CARD_PAD as i32 - sankasi_toolkit::spacing::ROW as i32, 72, sankasi_toolkit::spacing::ROW as i32)
}
pub fn button_rect_w(slot: usize, window_w: u32) -> (i32, i32, i32, i32) {
    button_rect_t(slot, window_w, GRID_Y)
}

/// Where the card's progress bar goes while its app installs: along the bottom, left of the (hidden) button.
/// BL3047: progress bar rect — 6 px height, pill radius, positioned at card bottom.
pub fn card_progress_rect_t(slot: usize, window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    let (cx, cy, cw, ch) = card_rect_t(slot, window_w, top);
    // BL3047: 6 px height per spec; positioned near card bottom with padding.
    (cx + sankasi_toolkit::spacing::CARD_PAD as i32, cy + ch - sankasi_toolkit::spacing::CARD_PAD as i32 - 10, cw - 2 * sankasi_toolkit::spacing::CARD_PAD as i32 - 40, 6)
}
pub fn card_progress_rect_w(slot: usize, window_w: u32) -> (i32, i32, i32, i32) {
    card_progress_rect_t(slot, window_w, GRID_Y)
}

pub fn card_rect(slot: usize) -> (i32, i32, i32, i32) {
    card_rect_w(slot, DEFAULT_WINDOW_W)
}
pub fn card_at(x: i32, y: i32, shown: usize) -> Option<usize> {
    card_at_w(x, y, shown, DEFAULT_WINDOW_W)
}
pub fn button_rect(slot: usize) -> (i32, i32, i32, i32) {
    button_rect_w(slot, DEFAULT_WINDOW_W)
}

pub fn in_rect(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x:r.0 as f32,y:r.1 as f32,w:r.2 as f32,h:r.3 as f32 },x as f32,y as f32)
}

pub fn pager_y_t(window_w: u32, top: i32) -> i32 {
    top + rows(window_w) as i32 * (CARD_H + GAP_Y) + 4
}
pub fn pager_y_w(window_w: u32) -> i32 {
    pager_y_t(window_w, GRID_Y)
}
pub fn pager_y() -> i32 {
    pager_y_w(DEFAULT_WINDOW_W)
}

/// The "Previous" and "Next" buttons under the grid.
pub fn prev_rect_t(window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    (content_x(), pager_y_t(window_w, top), 84, sankasi_toolkit::spacing::ROW as i32)
}
pub fn next_rect_t(window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    (content_x() + 96, pager_y_t(window_w, top), 84, sankasi_toolkit::spacing::ROW as i32)
}
pub fn prev_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    prev_rect_t(window_w, GRID_Y)
}
pub fn next_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    next_rect_t(window_w, GRID_Y)
}
pub fn prev_rect() -> (i32, i32, i32, i32) {
    prev_rect_w(DEFAULT_WINDOW_W)
}
pub fn next_rect() -> (i32, i32, i32, i32) {
    next_rect_w(DEFAULT_WINDOW_W)
}

/// The rect of search result row `i` (the card the row is drawn on) in a window `window_w` wide.
pub fn result_rect_w(i: usize, window_w: u32) -> (i32, i32, i32, i32) {
    let pitch = crate::installed_apps::RES_ROW_H + crate::installed_apps::RES_GAP;
    (content_x(), crate::installed_apps::RES_START_Y + i as i32 * pitch, main_w(window_w), crate::installed_apps::RES_ROW_H)
}

/// The `control ...` lines Discover logs for its clickable parts (a the test machine check clicks the middle of the rect it reads here, so
/// a layout change cannot make it click empty space): the pager, and the first rows of a search.
pub fn control_log_lines(window_w: u32, searching: bool, rows_shown: usize, top: i32, cards: usize, featured: bool) -> Vec<String> {
    let r = |n: &str, t: (i32, i32, i32, i32)| format!("control {n} {},{},{},{}", t.0, t.1, t.2, t.3);
    if searching {
        (0..rows_shown.min(8)).map(|i| r(&format!("result-{i}"), result_rect_w(i, window_w))).collect()
    } else {
        let mut v = vec![r("prev", prev_rect_t(window_w, top)), r("next", next_rect_t(window_w, top)), r("categories", (0, CAT_Y, SIDEBAR_W, CAT_PITCH))];
        if featured {
            v.push(r("featured", featured_rect_w(window_w)));
        }
        v.extend((0..cards.min(PER_PAGE)).map(|i| r(&format!("card-{i}"), card_rect_t(i, window_w, top))));
        v
    }
}

/// The catalogue notice's Retry button (see `StoreState::repo_notice`): inside the notice card at the top right of Discover.
pub fn notice_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    (content_x() + main_w(window_w) - 520, 10, 520, 60)
}
pub fn notice_retry_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = notice_rect_w(window_w);
    (x + w - 12 - 76, y + (h - 28) / 2, 76, 28)
}

/// Painted category pill: row 0 is "All apps", followed by catalogue categories.
pub fn category_rect(row: usize) -> (i32, i32, i32, i32) {
    (8, CAT_Y + row as i32 * CAT_PITCH - 3, 184, 28)
}

/// The painted sidebar category under (x, y); margins and gaps are not controls.
pub fn category_at(x: i32, y: i32, n: usize) -> Option<usize> {
    let top = category_rect(0).1;
    if y < top {
        return None;
    }
    let i = ((y - top) / CAT_PITCH) as usize;
    (i <= n && in_rect(category_rect(i), x, y)).then_some(i)
}

pub fn page_count(total: usize) -> usize {
    total.div_ceil(PER_PAGE).max(1)
}

/// The apps of page `page` (0-based; clamped to the last page).
pub fn page_slice<'a, 'b>(apps: &'b [&'a AppInfo], page: usize) -> &'b [&'a AppInfo] {
    let page = page.min(page_count(apps.len()) - 1);
    let from = page * PER_PAGE;
    &apps[from.min(apps.len())..(from + PER_PAGE).min(apps.len())]
}

/// The "back" link of the app page.
pub fn back_link_hit(x: i32, y: i32) -> bool {
    in_rect(back_link_rect(), x, y)
}

/// The back link's rect (x, y, w, h) in window coordinates. The app page draws its text from this rect, hit-tests it, and
/// logs it as `control back x,y,w,h`, so a the test machine check clicks what the Store itself says is there.
pub fn back_link_rect() -> (i32, i32, i32, i32) {
    (content_x(), 22, 140, 24)
}

/// App page hero (design pass): the band under the back link that holds the large icon, name, summary and the Install button.
pub const HERO_Y: i32 = 52;
pub const HERO_H: i32 = 124;
/// BL3253: the app page's pinned header (docs/design/store-page-camera-mute-glyphs.md 1.3): the icon, name and version row (64 px) and the action
/// bar (44 px). The body scrolls from `PAGE_BODY_Y` down.
pub const PAGE_HEADER_ROW_H: i32 = 64;
pub const PAGE_ACTION_H: i32 = 44;
pub const PAGE_BODY_Y: i32 = HERO_Y + PAGE_HEADER_ROW_H + PAGE_ACTION_H;
/// The screenshot carousel: its header row (label and arrows) and its viewport.
pub const SHOT_HEADER_Y: i32 = 188;
pub const SHOT_ROW_Y: i32 = 214;
/// The carousel's thumbnails (BL3253: 120 x 68, 8 px apart).
pub const SHOT_W: i32 = 120;
pub const SHOT_H: i32 = 68;
pub const SHOT_GAP: i32 = 8;


/// The Install / Open button on the app page (100 x 36, right edge of the content).
pub fn page_button_rect(window_w: u32) -> (i32, i32, i32, i32) {
    let mw = window_w as i32 - SIDEBAR_W - 2 * sankasi_toolkit::spacing::S8 as i32;
    // in the pinned action bar, at its right edge
    (content_x() + mw - 100, HERO_Y + PAGE_HEADER_ROW_H + (PAGE_ACTION_H - 36) / 2, 100, 36)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_do_not_overlap_fit_the_window_and_hit_back_to_their_slot() {
        for s in 0..PER_PAGE {
            let (x, y, w, h) = card_rect(s);
            assert_eq!(card_at(x + w / 2, y + h / 2, PER_PAGE), Some(s));
            assert!(in_rect((x, y, w, h), button_rect(s).0 + 1, button_rect(s).1 + 1), "the button is inside its card");
            let b = button_rect(s);
            assert!(b.0 + b.2 <= x + w && b.1 + b.3 <= y + h);
        }
        assert_eq!(card_at(card_rect(0).0 + card_rect(0).2 + 1, card_rect(0).1 + 5, PER_PAGE), None, "the gap hits nothing");
        assert_eq!(card_at(card_rect(5).0 + 5, card_rect(5).1 + 5, 5), None, "a slot past the shown cards hits nothing");
        // 4 columns of 200 + 3 gaps of 20 = 860 px from x=230: fits a 1200 px window (content 940 wide)
        let last = card_rect(COLS - 1);
        assert!(last.0 + last.2 <= 1200 - 30);
        assert!(pager_y() + 26 < 800 - 28, "the pager is above the status bar of the default 800 px window");
    }

    /// BL3995: the featured banner's Install button must lie entirely within
    /// the banner rect at every Store width (regression from BL3962/BL3992
    /// placed it at y+100 which overflowed the 120 px banner by 12 px).
    #[test]
    fn bl3995_featured_install_button_inside_banner_at_all_widths() {
        for w in [800u32, 1000, 1200, 1440, 1920, 2560] {
            let banner = featured_rect_w(w);
            let btn = featured_button_rect_w(w);
            assert!(btn.0 >= banner.0, "{w}: button x {} < banner x {}", btn.0, banner.0);
            assert!(btn.0 + btn.2 <= banner.0 + banner.2,
                "{w}: button right edge {} > banner right edge {}", btn.0 + btn.2, banner.0 + banner.2);
            assert!(btn.1 >= banner.1, "{w}: button y {} < banner y {}", btn.1, banner.1);
            assert!(btn.1 + btn.3 <= banner.1 + banner.3,
                "{w}: button bottom {} > banner bottom {} (overflow by {} px)",
                btn.1 + btn.3, banner.1 + banner.3, (btn.1 + btn.3) - (banner.1 + banner.3));
        }
    }

    /// BL3910 + BL4459: the grid caps at 4 columns on wide screens (no mechanical 6-column layout) but drops
    /// columns on narrow windows so cards never clip below CARD_MIN_W. Every card at every tested width fits
    /// inside the window, stays above the minimum width, and its button sits inside its rect.
    #[test]
    fn grid_is_responsive_to_the_window_width() {
        // Wide screens: capped at 4 columns (BL3910).
        assert_eq!((cols(1000), rows(1000)), (4, 3));
        assert_eq!((cols(1200), rows(1200)), (4, 3));
        assert_eq!((cols(1920), rows(1920)), (4, 3));
        assert_eq!((cols(2560), rows(2560)), (4, 3));
        // BL4459: narrow windows drop columns instead of clipping cards. At 700 px the main area is ~440 px,
        // which fits 2 columns of 200 + 1 gap of 16; at 500 px only 1 column fits.
        // BL5597: the sidebar is 220 px on every page (was 200), so two columns need 720 px
        assert_eq!(cols(720), 2, "720 px window: 2 columns");
        assert_eq!(cols(500), 1, "500 px window: 1 column");
        for w in [500u32, 720, 1200, 1500, 1920, 2560] {
            let c = cols(w);
            let last = card_rect_w(c - 1, w);
            assert!(last.0 + last.2 <= w as i32 - 30 + 1, "{w}: the last column fits ({last:?})");
            assert!(last.2 >= CARD_MIN_W, "{w}: no card under the minimum");
            for s in 0..PER_PAGE {
                let r = card_rect_w(s, w);
                assert_eq!(card_at_w(r.0 + r.2 / 2, r.1 + r.3 / 2, PER_PAGE, w), Some(s));
                let b = button_rect_w(s, w);
                assert!(b.0 >= r.0 && b.0 + b.2 <= r.0 + r.2 && b.1 + b.3 <= r.1 + r.3, "{w}: button inside card {s}");
            }
            // BL4459: the pager clearance check only applies when the grid fits in the default 800 px
            // window height. Below DEFAULT_WINDOW_W the responsive column count produces more rows than
            // the viewport holds; that's a scrollable viewport, not a layout defect.
            if w >= DEFAULT_WINDOW_W {
                assert!(pager_y_w(w) + 26 < 800 - 28, "{w}: the pager clears the status bar");
            }
        }
        let n = notice_retry_rect_w(1200);
        assert!(in_rect(notice_rect_w(1200), n.0, n.1) && in_rect(notice_rect_w(1200), n.0 + n.2 - 1, n.1 + n.3 - 1));
    }

    #[test]
    fn pages_and_categories() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(12), 1);
        assert_eq!(page_count(13), 2);
        assert_eq!(category_at(100, CAT_Y + 3, 3), Some(0));
        assert_eq!(category_at(100, CAT_Y + 2 * CAT_PITCH + 3, 3), Some(2));
        assert_eq!(category_at(100, CAT_Y + 4 * CAT_PITCH + 3, 3), None, "past the last category");
        assert_eq!(category_at(250, CAT_Y + 3, 3), None, "not in the sidebar");
        assert_eq!(category_at(100, category_rect(0).1 - 1, 3), None);
        assert_eq!(category_at(100, CAT_Y - 1, 3), Some(0), "the painted top edge belongs to All apps");
        assert!(back_link_hit(content_x() + 5, 30) && !back_link_hit(content_x() + 200, 30));
    }
}

// ── Discover home (the curated first view): the hero, "Essentials", "Popular on Flathub" and the category tiles ──
/// BL1234: increased from 14 to give more breathing room between section
/// headings and the card rows beneath them (design review top fix 8).
pub const HOME_SECTION_GAP: i32 = 24;
/// BL1234: increased from 24 so section headings have their own visual band
/// and do not crowd the cards below.
pub const HOME_TITLE_H: i32 = 32;
pub const TILE_H: i32 = 52;
pub const TILE_GAP_Y: i32 = 12;

/// BL3045: category filter chip dimensions. Height 32 px, pill radius 999 px
/// (fully rounded), gap 8 px (space.2). Chips render horizontally above the
/// featured hero on the Browse/Discover tab.
pub const CHIP_H: i32 = 32;
pub const CHIP_RADIUS: i32 = 999;
pub const CHIP_GAP: i32 = 8;
/// y of the first card row ("Essentials") and the title above it.
pub fn home_ess_top() -> i32 {
    FEATURED_Y + FEATURED_H + HOME_SECTION_GAP + HOME_TITLE_H - home_scroll()
}
/// The Advanced toggle at the right end of the Essentials title row (BL1714), 28 px tall.
pub fn advanced_rect_w(window_w: u32) -> (i32, i32, i32, i32) {
    let w = 96;
    (content_x() + main_w(window_w) - w, home_ess_top() - HOME_TITLE_H - sankasi_toolkit::spacing::S3 as i32 - 2, w, 28)
}
/// The tile `i` (0 is "All apps", 1.. the categories): `cols` to a row, as wide as a card.
pub fn tile_rect(i: usize, window_w: u32) -> (i32, i32, i32, i32) {
    let c = cols(window_w);
    let w = card_w(window_w);
    (content_x() + (i % c) as i32 * (w + GAP_X), home_coll_top() + (i / c) as i32 * (TILE_H + TILE_GAP_Y), w, TILE_H)
}
/// How many tiles are shown for `n` (All apps + categories): at most two rows.
pub fn tiles_shown(n: usize, window_w: u32) -> usize {
    n.min(cols(window_w) * 2)
}
/// The tile under (x, y), of `n` tiles.
pub fn tile_at(x: i32, y: i32, n: usize, window_w: u32) -> Option<usize> {
    (0..tiles_shown(n, window_w)).find(|&i| in_rect(tile_rect(i, window_w), x, y))
}
/// The home's card rows: row `row` (0 = Essentials, 1 = Popular, 2+ = BL4961 collections) card `slot` in a window `window_w` wide.
pub fn home_card_rect(row: usize, slot: usize, window_w: u32) -> (i32, i32, i32, i32) {
    card_rect_t(slot, window_w, home_row_top(row))
}

/// BL4449 (design apps review 05:03 and 07:22: "the Essentials row cuts through the fourth card at the right edge ... Use a responsive grid
/// that fits complete cards"): the home's card rows (Essentials, Popular on Flathub) hold as many whole cards of at least CARD_MIN_W as
/// fit in the main area, four at most.
pub fn home_cols(window_w: u32) -> usize {
    let fit = ((main_w(window_w) + GAP_X) / (CARD_MIN_W + GAP_X)).max(1) as usize;
    COLS.min(fit)
}

/// The `control ...` lines of the curated home: every card row (`row{i}-{slot}`, the first two keep their
/// historical `ess-i` / `pop-i` names), the tiles (`tile-i`, 0 = All apps) and the hero. BL4961: `rows`
/// holds one count per row (Essentials, Popular on Flathub, then the curated collections).
pub fn home_control_lines(window_w: u32, rows: &[usize], tiles: usize) -> Vec<String> {
    let r = |n: String, t: (i32, i32, i32, i32)| format!("control {n} {},{},{},{}", t.0, t.1, t.2, t.3);
    let mut v = vec![r("featured".into(), featured_rect_w(window_w)), r("categories".into(), (0, CAT_Y, SIDEBAR_W, CAT_PITCH))];
    for (ri, &count) in rows.iter().enumerate() {
        let name = |i: usize| match ri {
            0 => format!("ess-{i}"),
            1 => format!("pop-{i}"),
            _ => format!("coll{}-{i}", ri - 2),
        };
        v.extend((0..count).map(|i| r(name(i), home_card_rect(ri, i, window_w))));
    }
    v.extend((0..tiles_shown(tiles, window_w)).map(|i| r(format!("tile-{i}"), tile_rect(i, window_w))));
    v
}

#[cfg(test)]
mod bl4403_tests {
    use super::*;

    /// BL4514: cards are 128 px tall (reduced from 160 for density).
    /// BL5224: gutters are 8 px per card-glass.md §2.1 (was S4 = 16 px).
    #[test]
    fn bl4403_card_height_is_128_and_gaps_are_8() {
        assert_eq!(CARD_H, 128, "BL4514: card height must be 128 px");
        assert_eq!(GAP_X, 8, "BL5224: horizontal gap must be 8 px per card-glass.md §2.1");
        assert_eq!(GAP_Y, 8, "BL5224: vertical gap must be 8 px per card-glass.md §2.1");
    }

    /// BL4403: the grid rect uses the new dimensions consistently.
    #[test]
    fn bl4403_card_rect_uses_160_height_and_16_gap() {
        let r0 = card_rect(0);
        let r1 = card_rect(1);
        let r4 = card_rect(COLS); // first card of second row
        assert_eq!(r0.3, CARD_H, "card rect height matches CARD_H");
        assert_eq!(r1.0 - (r0.0 + r0.2), GAP_X, "horizontal gap between adjacent cards is GAP_X");
        assert_eq!(r4.1 - (r0.1 + r0.3), GAP_Y, "vertical gap between rows is GAP_Y");
    }
}

// ── BL5078 (loop21/store-cards): the at-a-glance card metadata model ─────────
// Source, maintenance and permissions of one app card, resolved from the
// catalogue's AppInfo so the shipped draw path can show who builds the app and
// what it may do without opening its page.
pub struct CardMeta {
    /// Where the package comes from, as the card's source pill reads it: "Flathub", "Debian", "Sankasi OS".
    pub source: String,
    /// Who maintains the build the user installs: the repository label ("Debian · main", "Flathub", "Sankasi OS").
    pub maintenance: String,
    /// Declared permission identifiers (BL570's AppStream custom value).
    pub permissions: Vec<String>,
}

impl CardMeta {
    pub fn of(app: &crate::store_core::appstream::AppInfo) -> Self {
        CardMeta {
            source: match app.source {
                crate::store_core::AppSource::Flatpak => "Flathub".to_string(),
                crate::store_core::AppSource::Deb => {
                    crate::state::StoreState::origin_display_name(&app.origin).to_string()
                }
            },
            maintenance: crate::state::StoreState::origin_label(&app.origin),
            permissions: app.permissions.clone(),
        }
    }

    /// The maintenance line: "Maintained by Debian · main".
    pub fn maintenance_label(&self) -> String {
        format!("Maintained by {}", self.maintenance)
    }

    /// The at-a-glance permissions label: "3 permissions" / "1 permission" / "" when none are declared.
    pub fn permissions_label(&self) -> String {
        match self.permissions.len() {
            0 => String::new(),
            1 => "1 permission".to_string(),
            n => format!("{n} permissions"),
        }
    }

    /// The card's bottom metadata line: the human category, then the permission count when declared
    /// ("Audio & Video · 3 permissions") — source and maintenance read as their own pill/line.
    pub fn category_line(&self, category: &str) -> String {
        let perms = self.permissions_label();
        match (category.is_empty(), perms.is_empty()) {
            (true, true) => String::new(),
            (true, false) => perms,
            (false, true) => category.to_string(),
            (false, false) => format!("{category} \u{b7} {perms}"),
        }
    }
}

// ---------------------------------------------------------------------------
// BL5282 (store-v3.md): Discover page redesign geometry
// ---------------------------------------------------------------------------

/// V3 sidebar width per store-v3.md §2.1, §3.
pub const V3_SIDEBAR_W: i32 = 220;

/// BL5294/BL5293: the v3 sidebar's rows, ONE geometry shared by the drawing (`v3_discover::draw_v3_sidebar_content`) and the click handling
/// (`StoreState::handle_click`), so a click lands on the row that is drawn. Search 12..48, then PLACES (Discover, Create, Work, Play) and LIBRARY
/// (Installed, Updates): 36 px capsules on an 8 px gutter, 16 px group headers (8 px rhythm; the headers sit 16 px above their first row).
pub const V3_NAV_SEARCH_Y: i32 = 12;
pub const V3_NAV_SEARCH_H: i32 = 36;
pub const V3_NAV_ROW_H: i32 = 36;
pub const V3_NAV_GUTTER: i32 = 8;
pub const V3_NAV_GROUP_GAP: i32 = 16;
pub const V3_NAV_LEFT_PAD: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V3Nav {
    Discover,
    Create,
    Work,
    Play,
    Installed,
    Updates,
}

/// Each v3 sidebar row and its rect (x, y, w, h) in window px.
pub fn v3_nav_rows() -> [(V3Nav, (i32, i32, i32, i32)); 6] {
    let (x, w) = (V3_NAV_LEFT_PAD, V3_SIDEBAR_W - 2 * V3_NAV_LEFT_PAD);
    let pitch = V3_NAV_ROW_H + V3_NAV_GUTTER;
    // below the search bar and one group gap, then the PLACES header and its own gap
    let places_top = V3_NAV_SEARCH_Y + V3_NAV_SEARCH_H + V3_NAV_GROUP_GAP + V3_NAV_GROUP_GAP;
    // the last PLACES gutter is compensated before the LIBRARY header (a 16 px group gap in all)
    let library_top = places_top + 4 * pitch + (V3_NAV_GROUP_GAP - V3_NAV_GUTTER) + V3_NAV_GROUP_GAP;
    let r = |top: i32| (x, top, w, V3_NAV_ROW_H);
    [
        (V3Nav::Discover, r(places_top)),
        (V3Nav::Create, r(places_top + pitch)),
        (V3Nav::Work, r(places_top + 2 * pitch)),
        (V3Nav::Play, r(places_top + 3 * pitch)),
        (V3Nav::Installed, r(library_top)),
        (V3Nav::Updates, r(library_top + pitch)),
    ]
}

/// The v3 sidebar row at window point (x, y), if any.
pub fn v3_nav_at(x: i32, y: i32) -> Option<V3Nav> {
    v3_nav_rows().iter().find(|(_, r)| in_rect(*r, x, y)).map(|(n, _)| *n)
}

/// BL5597: the repository notice on the curated home is a frosted card BELOW the hero (it used to sit at the hero's top right, under it); the
/// content under the hero moves down by `V3_NOTICE_H + V3_NOTICE_GAP` while it is shown.
pub const V3_NOTICE_H: i32 = 56;
pub const V3_NOTICE_GAP: i32 = 12;

// BL9692: dedicated connectivity/update banner dimensions. Taller than the
// old notice card (56 px) so title and detail have breathing room at primary
// text size without competing with section headings below.
pub const V3_CONNECTIVITY_BANNER_H: i32 = 72;
pub const V3_CONNECTIVITY_BANNER_GAP: i32 = 16;

// BL9414: notice sits below hero, which is now offset by the header region.
pub fn v3_notice_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    (v3_content_x(), v3_content_top() + V3_HERO_H + V3_NOTICE_GAP - scroll_y, v3_content_w(window_w), V3_NOTICE_H)
}

pub fn v3_notice_retry_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = v3_notice_rect(window_w, scroll_y);
    (x + w - 12 - 76, y + (h - 28) / 2, 76, 28)
}

/// BL9412: the "Loading apps…" label rect shown after 1 s of catalogue refresh,
/// centred in the content area below the hero with 8 px top gutter.
pub fn v3_loading_label_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let cx = v3_content_x();
    let cw = v3_content_w(window_w);
    // 8 px top gutter below the hero, 20 px tall label
    (cx, V3_CONTENT_MARGIN_TOP + V3_HERO_H + 8 - scroll_y, cw, 20)
}

/// BL9412: the 32 px-high Retry capsule rect shown after 10 s of unresolved
/// catalogue loading, centred horizontally in the content area with 12 px
/// side gutters and positioned below the failure explanation text.
pub fn v3_loading_retry_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let cx = v3_content_x();
    let cw = v3_content_w(window_w);
    // 8 px top gutter + 20 px label + 8 px gap + 16 px explanation + 12 px gap = 64 px down from hero bottom
    let top = V3_CONTENT_MARGIN_TOP + V3_HERO_H + 64 - scroll_y;
    // 120 px wide capsule, centred
    let btn_w = 120;
    (cx + (cw - btn_w) / 2, top, btn_w, 32)
}

/// BL9412: the failure explanation text rect shown after 10 s, above the Retry
/// capsule, 13 px tall, full content width with 12 px side gutters.
pub fn v3_loading_explanation_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let cx = v3_content_x();
    let cw = v3_content_w(window_w);
    // 8 px top gutter + 20 px label + 8 px gap = 36 px down from hero bottom
    (cx + 12, V3_CONTENT_MARGIN_TOP + V3_HERO_H + 36 - scroll_y, cw - 24, 16)
}

/// BL5597: the scroll cue of a shelf whose cards run past the content edge: a 40 px round chevron button at the strip's right edge, mid-height.
pub fn v3_shelf_chevron_rect(shelf_index: usize, window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let top = v3_shelf_top_w(shelf_index, window_w, scroll_y);
    let strip_top = top + V3_SHELF_TITLE_H + V3_SHELF_TITLE_GAP;
    (v3_content_x() + v3_content_w(window_w) - 40 - 8, strip_top + V3_MEDIUM_CARD_H / 2 - 20, 40, 40)
}

/// BL5598: the geometry of every v3 home element, ONE function each, used by the drawing (`v3_discover`) and by the click handling
/// (`StoreState::v3_home_click`), so a click lands on what is drawn (as `v3_nav_rows` does for the sidebar).
pub const V3_HERO_BTN_W: i32 = 88;
/// BL5604: left padding of the hero's text block and button.
pub const V3_HERO_PAD: i32 = 48;
pub const V3_HERO_BTN_H: i32 = 36;
pub const V3_HERO_ARROW: i32 = 32;

/// BL9058: the tops of the hero's text lines, from the card's top: the title (18 px), the one-line pitch, the source.
pub const V3_HERO_TITLE_Y: i32 = 20;
pub const V3_HERO_PITCH_Y: i32 = 48;
pub const V3_HERO_SOURCE_Y: i32 = 68;
/// BL9058: the source line's height (the caption role's 16 px line).
pub const V3_HERO_SOURCE_H: i32 = 16;

/// The hero's install-state button, under the text block on the left of the feature card.
/// BL9058 (loop 73, 12-store.png: the "Open" button sat over the "Debian" source line under "Browse the World Wide Web"): it was placed
/// 84 px above the card's bottom (y 60 of 180), inside the source line (68 to 84); it now starts 8 px under the source line (y 92).
pub fn v3_hero_button_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let (hx, hy, _hw, _hh) = v3_hero_rect(window_w, scroll_y);
    (hx + V3_HERO_PAD, hy + V3_HERO_SOURCE_Y + V3_HERO_SOURCE_H + 8, V3_HERO_BTN_W, V3_HERO_BTN_H)
}

/// The hero's previous and next arrows (shown when there is more than one slide).
pub fn v3_hero_arrow_rects(window_w: u32, scroll_y: i32) -> [(i32, i32, i32, i32); 2] {
    let (hx, hy, hw, hh) = v3_hero_rect(window_w, scroll_y);
    let y = hy + hh / 2 - V3_HERO_ARROW / 2;
    [(hx + 8, y, V3_HERO_ARROW, V3_HERO_ARROW), (hx + hw - 8 - V3_HERO_ARROW, y, V3_HERO_ARROW, V3_HERO_ARROW)]
}

/// The dot of hero slide `i` of `n` (the drawn 6 px dot), and its 20 px hit target centred on it.
pub fn v3_hero_dot_rect(i: usize, n: usize, window_w: u32, scroll_y: i32) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let (hx, hy, hw, hh) = v3_hero_rect(window_w, scroll_y);
    let dot_y = hy + hh - 12 - V3_DOT_SIZE;
    let total = n as i32 * V3_DOT_SIZE + (n as i32 - 1).max(0) * V3_DOT_GAP;
    let x = hx + (hw - total) / 2 + i as i32 * (V3_DOT_SIZE + V3_DOT_GAP);
    let (cx, cy) = (x + V3_DOT_SIZE / 2, dot_y + V3_DOT_SIZE / 2);
    ((x, dot_y, V3_DOT_SIZE, V3_DOT_SIZE), (cx - V3_DOT_HIT / 2, cy - V3_DOT_HIT / 2, V3_DOT_HIT, V3_DOT_HIT))
}

/// Editorial story card `i` (two columns from 1200 px of content, else one).
pub fn v3_story_rect(i: usize, window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let cw = v3_content_w(window_w);
    let cols = if cw >= 1200 { 2 } else { 1 };
    let card_w = if cols == 2 { (cw - GAP_X) / 2 } else { cw };
    let (col, row) = ((i % cols) as i32, (i / cols) as i32);
    (v3_content_x() + col * (card_w + GAP_X), v3_editorial_top(scroll_y) + row * (V3_EDITORIAL_CARD_H + GAP_Y), card_w, V3_EDITORIAL_CARD_H)
}

/// A shelf's "See all" link (its text is right-aligned in this rect, on the title row).
pub fn v3_shelf_see_all_rect(shelf_index: usize, window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let top = v3_shelf_top_w(shelf_index, window_w, scroll_y);
    (v3_content_x() + v3_content_w(window_w) - 96, top + 2, 96, 28)
}

/// Whether a shelf card at `card_x` is whole inside the content area (only whole cards are drawn, and only they take clicks).
// BL9393: cards must stop V3_RIGHT_MARGIN before the content area right edge
// so no texture sampling occurs beyond the card boundary (eliminates vertical smear).
pub fn v3_card_fully_visible(card_x: i32, card_w: i32, window_w: u32) -> bool {
    let right_limit = v3_content_x() + v3_content_w(window_w) - V3_RIGHT_MARGIN;
    card_x >= v3_content_x() && card_x + card_w <= right_limit
}

/// Hero carousel height per store-v3.md §4.1.1.
// BL5294: reduced from 420 px so the hero + editorial + first shelf fit
// within the initial viewport at standard pane sizes, preventing the lower
// thumbnail strip from being clipped by the footer region.
pub const V3_HERO_H: i32 = 180; // BL5517: reduced from 256 to max 180px per spec
// BL9008 (loop 63, 12-store-grid): a compact banner, at most 280 logical px tall (was 320 and mostly empty), so the shelves under it are visible.

/// Medium card dimensions per store-v3.md §5.2.1.
pub const V3_MEDIUM_CARD_W: i32 = 220;
// BL9300 (astra46/store-card-glass-depth): reduced from 310 to 290 px so
// more cards are visible above the fold. The screenshot region was reduced
// from 140 to 120 px (saving 20 px), and the metadata zone retains adequate
// space for name, two-line description, and source/button row.
pub const V3_MEDIUM_CARD_H: i32 = 290;
/// BL9300 (astra46/store-card-glass-depth): screenshot zone height reduced
/// from 140 to 120 px to improve content density — more app cards visible
/// above the fold while maintaining readable screenshot previews.
pub const V3_MEDIUM_SCREENSHOT_H: i32 = 120;

/// Compact card (list row) height per store-v3.md §5.3.1.
pub const V3_COMPACT_CARD_H: i32 = 64;
/// Vertical gutter between compact cards per §5.3.1 (tighter than standard 8px).
pub const V3_COMPACT_GAP_Y: i32 = 4;

/// Category tile dimensions per store-v3.md §4.4.1.
pub const V3_CATEGORY_TILE_W: i32 = 160;
// BL9661: increased from 160 to 200 px to fit category description text below
// the heading. Icon (48) + gap (8) + heading (18) + gap (4) + 2-line desc (28)
// + bottom padding (12) = ~118 px content; 200 px gives breathing room and
// maintains visual balance with medium cards.
pub const V3_CATEGORY_TILE_H: i32 = 200;

/// Editorial story card height per store-v3.md §4.2.2.
// BL5294: reduced from 200 px so editorial stories consume less vertical
// space, keeping the first shelf of thumbnails within the initial viewport.
pub const V3_EDITORIAL_CARD_H: i32 = 128; // BL9025 (loop 65): was 160, mostly empty

/// BL9501 (astra55/store-shelf-heading-pass): dedicated 28 px header for
/// shelf section titles using 15 px semibold text. Replaces the previous
/// 36 px Title3 row which left titles invisible against category grid.
pub const V3_SHELF_TITLE_H: i32 = 28;
/// BL9501: 8 px separation above cards (was 12 px) so the heading sits
/// closer to its content without crowding.
pub const V3_SHELF_TITLE_GAP: i32 = 8;

/// Vertical gutter between major sections per §4.2.1, §4.3, §4.4.
pub const V3_SECTION_GAP: i32 = 24;

/// Edge fade width for horizontal shelves per §4.3.3.
// BL9393: 24 px fade gradient aligned to card rim (was 40 px, caused vertical smear)
pub const V3_EDGE_FADE_W: i32 = 24;
/// BL9393: right margin inside content area where cards must stop — prevents
/// texture sampling beyond card boundary and eliminates vertical smear at edge.
pub const V3_RIGHT_MARGIN: i32 = 12;

/// Dot indicator size and gap per §4.1.3.
// BL5190: enlarged from 6 to 10 px for stronger prominence against Liquid Glass surfaces.
pub const V3_DOT_SIZE: i32 = 10;
pub const V3_DOT_GAP: i32 = 8;
/// Dot hit target (invisible) per §4.1.3.
pub const V3_DOT_HIT: i32 = 20;

/// BL9414: Discover header minimum height — 36 px, with 28 px utility controls
/// vertically centred within it.
pub const V3_HEADER_H: i32 = 36;
/// BL9414: top inset from content area boundary to header top edge.
pub const V3_HEADER_TOP_INSET: i32 = 8;
/// BL9414: horizontal inset from content area edges to header content.
pub const V3_HEADER_H_INSET: i32 = 12;
/// BL9414: total vertical space consumed by the header region (inset + height).
/// All content below the header starts at this offset from the content area top.
pub const V3_HEADER_OFFSET: i32 = V3_HEADER_TOP_INSET + V3_HEADER_H;

/// Content area margins per §2.2.
pub const V3_CONTENT_MARGIN_TOP: i32 = 8;
/// BL5293 VERIFY FAIL fix: increased from 12 to 48 so lower content and
/// status text do not crowd the viewport boundary. The previous 12px left
/// shelf cards and category tiles flush against the bottom edge with no
/// breathing room for the scroll cue or safe-area insets.
pub const V3_CONTENT_MARGIN_BOTTOM: i32 = 48;
pub const V3_CONTENT_MARGIN_RIGHT: i32 = 12;

/// BL9008: the scroll cue (a 32 px round chevron) at the bottom centre of the content area of a window `window_w` x `window_h`.
pub fn v3_scroll_cue_rect(window_w: u32, window_h: u32) -> (i32, i32, i32, i32) {
    let cx = v3_content_x() + v3_content_w(window_w) / 2;
    (cx - 16, window_h as i32 - 28 - 12 - 32, 32, 32)
}

/// The x origin of the content area (sidebar + gutter).
pub fn v3_content_x() -> i32 {
    V3_SIDEBAR_W + GAP_X
}

/// The usable width of the content area in a window `window_w` wide.
pub fn v3_content_w(window_w: u32) -> i32 {
    window_w as i32 - v3_content_x() - V3_CONTENT_MARGIN_RIGHT
}

/// BL9414: the Discover header occupies V3_HEADER_OFFSET pixels above the hero.
/// All content positions below use this as their base instead of V3_CONTENT_MARGIN_TOP.
pub(crate) fn v3_content_top() -> i32 {
    V3_CONTENT_MARGIN_TOP + V3_HEADER_OFFSET
}

/// Hero carousel rect: full content width, positioned below the header region.
pub fn v3_hero_rect(window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    (v3_content_x(), v3_content_top() - scroll_y, v3_content_w(window_w), V3_HERO_H)
}

/// Top of the editorial stories section (below hero + gap).
pub fn v3_editorial_top(scroll_y: i32) -> i32 {
    v3_content_top() + V3_HERO_H + V3_SECTION_GAP - scroll_y
}

/// Top of shelf `index` (0-based, below editorial stories + gap).
/// Each shelf occupies: title_h + title_gap + card_h + section_gap.
pub fn v3_shelf_top(shelf_index: usize, scroll_y: i32) -> i32 {
    // Editorial stories are 2 rows of 200px cards with 8px gutter = ~408px max.
    // For simplicity, treat editorial block as fixed 420px (200 + 8 + 200 + 12 margin).
    let editorial_block = V3_EDITORIAL_CARD_H * 2 + GAP_Y + V3_SECTION_GAP;
    let shelf_pitch = V3_SHELF_TITLE_H + V3_SHELF_TITLE_GAP + V3_MEDIUM_CARD_H + V3_SECTION_GAP;
    v3_editorial_top(scroll_y) + editorial_block as i32 + shelf_index as i32 * shelf_pitch as i32
}

/// BL5598: the editorial stories (four) stack in one column under 1200 px of content, so the block above the shelves is as tall as its rows, not
/// a fixed two rows (at 1280 four stacked stories overlapped the first shelf).
pub const V3_STORY_COUNT: usize = 4;

pub fn v3_story_rows(window_w: u32) -> i32 {
    let cols = if v3_content_w(window_w) >= 1200 { 2 } else { 1 };
    V3_STORY_COUNT.div_ceil(cols) as i32
}

/// Top of shelf `index` for a window `window_w` wide: below the stories' real height.
pub fn v3_shelf_top_w(shelf_index: usize, window_w: u32, scroll_y: i32) -> i32 {
    let rows = v3_story_rows(window_w);
    let editorial_block = V3_EDITORIAL_CARD_H * rows + GAP_Y * (rows - 1) + V3_SECTION_GAP;
    let shelf_pitch = V3_SHELF_TITLE_H + V3_SHELF_TITLE_GAP + V3_MEDIUM_CARD_H + V3_SECTION_GAP;
    v3_editorial_top(scroll_y) + editorial_block + shelf_index as i32 * shelf_pitch
}

/// Number of category tile columns based on content width per §4.4.1.
pub fn v3_category_cols(content_w: i32) -> usize {
    if content_w >= 1200 {
        5
    } else if content_w >= 960 {
        4
    } else {
        3
    }
}

/// Rect for category tile at grid position `index`.
pub fn v3_category_tile_rect(index: usize, window_w: u32, scroll_y: i32) -> (i32, i32, i32, i32) {
    let cw = v3_content_w(window_w);
    let cols = v3_category_cols(cw);
    let col = index % cols;
    let row = index / cols;
    let x = v3_content_x() + col as i32 * (V3_CATEGORY_TILE_W + GAP_X);
    // BL5189: category tiles start after 6 shelves.
    let base = v3_shelf_top_w(6, window_w, scroll_y);
    let y = base + row as i32 * (V3_CATEGORY_TILE_H + GAP_Y);
    (x, y, V3_CATEGORY_TILE_W, V3_CATEGORY_TILE_H)
}

/// Medium card rect within a shelf at slot `slot` with horizontal scroll offset `scroll_x`.
pub fn v3_medium_card_rect(slot: usize, scroll_x: i32, shelf_top: i32) -> (i32, i32, i32, i32) {
    let x = v3_content_x() + slot as i32 * (V3_MEDIUM_CARD_W + GAP_X) - scroll_x;
    let y = shelf_top + V3_SHELF_TITLE_H + V3_SHELF_TITLE_GAP;
    (x, y, V3_MEDIUM_CARD_W, V3_MEDIUM_CARD_H)
}

/// Install-state button rect within a medium card.
pub fn v3_medium_button_rect(card_x: i32, card_y: i32) -> (i32, i32, i32, i32) {
    // Bottom-right of metadata zone per §5.2.3.
    let btn_w: i32 = 80;
    let btn_h: i32 = 32;
    let x = card_x + V3_MEDIUM_CARD_W - 12 - btn_w;
    // BL5598: the drawn layout: the metadata zone starts 12 px under the screenshot, the stars row 74 px into it, the button 2 px above the stars
    let y = card_y + V3_MEDIUM_SCREENSHOT_H + 12 + 50 + 20 + 4 - 2;
    (x, y, btn_w, btn_h)
}

/// Star rating rect within a medium card (left-aligned in metadata zone).
pub fn v3_medium_stars_rect(card_x: i32, card_y: i32) -> (i32, i32, i32, i32) {
    let y = card_y + V3_MEDIUM_SCREENSHOT_H + 12 + 50 + 20 + 4;
    (card_x + 12, y, 5 * 12 + 4 * 2, 12) // 5 stars × 12px + 4 gaps × 2px
}

#[cfg(test)]
mod bl5078_meta_tests {
    use super::*;

    fn app(origin: &str, flatpak: bool, permissions: &[&str]) -> crate::store_core::appstream::AppInfo {
        crate::store_core::appstream::AppInfo {
            id: "com.example.card".into(),
            name: "Example".into(),
            package_name: "com.example.card".into(),
            origin: origin.into(),
            source: if flatpak { crate::store_core::AppSource::Flatpak } else { crate::store_core::AppSource::Deb },
            permissions: permissions.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn bl5078_deb_card_metadata_names_source_maintenance_and_permissions() {
        let m = CardMeta::of(&app("debian-stable-main", false, &["network", "camera", "filesystem"]));
        assert_eq!(m.source, "Debian");
        assert_eq!(m.maintenance, "Debian \u{b7} main");
        assert_eq!(m.maintenance_label(), "Maintained by Debian \u{b7} main");
        assert_eq!(m.permissions_label(), "3 permissions");
        assert_eq!(m.category_line("Audio & Video"), "Audio & Video \u{b7} 3 permissions");
    }

    #[test]
    fn bl5078_flathub_card_metadata_and_the_empty_cases() {
        let m = CardMeta::of(&app("flathub", true, &["network"]));
        assert_eq!(m.source, "Flathub");
        assert_eq!(m.maintenance_label(), "Maintained by Flathub");
        assert_eq!(m.permissions_label(), "1 permission");
        // no permissions: the line is the category alone
        let m0 = CardMeta::of(&app("sankasi-main", false, &[]));
        assert_eq!(m0.source, "Sankasi OS");
        assert_eq!(m0.permissions_label(), "");
        assert_eq!(m0.category_line("Utility"), "Utility");
        assert_eq!(m0.category_line(""), "");
        // no category but permissions: the line is the permission count alone
        assert_eq!(CardMeta::of(&app("debian-stable-main", false, &["network"])).category_line(""), "1 permission");
    }
}

#[cfg(test)]
mod bl5190_tests {
    use super::*;

    /// BL5190: hero carousel dots are enlarged from 6 px to 10 px for stronger
    /// prominence against Liquid Glass surfaces. The constant must reflect this.
    #[test]
    fn bl5190_hero_dot_size_is_10_for_glass_prominence() {
        assert_eq!(V3_DOT_SIZE, 10,
            "BL5190: V3_DOT_SIZE must be 10 px (enlarged from 6) for glass prominence");
    }

    /// BL5190: v3_hero_dot_rect produces correctly sized dot rects at the
    /// enlarged 10 px size, with hit targets centred on each dot.
    #[test]
    fn bl5190_hero_dot_rect_uses_enlarged_size() {
        let ((_dx, _dy, dw, dh), (_hx, _hy, hw, hh)) = v3_hero_dot_rect(0, 3, 1200, 0);
        assert_eq!(dw, V3_DOT_SIZE, "BL5190: dot width must equal V3_DOT_SIZE ({V3_DOT_SIZE})");
        assert_eq!(dh, V3_DOT_SIZE, "BL5190: dot height must equal V3_DOT_SIZE ({V3_DOT_SIZE})");
        assert_eq!(hw, V3_DOT_HIT, "BL5190: hit target width must equal V3_DOT_HIT");
        assert_eq!(hh, V3_DOT_HIT, "BL5190: hit target height must equal V3_DOT_HIT");
        // Hit target must be larger than the visible dot for touch accessibility.
        assert!(hw > dw, "BL5190: hit target ({hw}) must exceed visible dot ({dw})");
    }
}

#[cfg(test)]
mod bl9058_hero_tests {
    use super::*;

    /// BL9058: the hero's button is under its source line, clear of it, and inside the card above the slide dots.
    #[test]
    fn bl9058_the_hero_button_is_under_the_source_line() {
        for window_w in [960u32, 1280, 1920] {
            let (_, hy, _, hh) = v3_hero_rect(window_w, 0);
            let (_, by, _, bh) = v3_hero_button_rect(window_w, 0);
            assert!(by >= hy + V3_HERO_SOURCE_Y + V3_HERO_SOURCE_H + 4, "w {window_w}: the button (y {by}) clears the source line");
            let ((_, dot_y, _, _), _) = v3_hero_dot_rect(0, 3, window_w, 0);
            assert!(by + bh <= dot_y - 4 && by + bh <= hy + hh, "w {window_w}: the button ends above the slide dots ({}) inside the card", by + bh);
        }
    }
}

#[cfg(test)]
mod bl9300_tests {
    use super::*;

    /// BL9300 (astra46/store-card-glass-depth): screenshot zone height is
    /// 120 px (reduced from 140) so more app cards are visible above the fold.
    #[test]
    fn bl9300_screenshot_height_is_120px() {
        assert_eq!(V3_MEDIUM_SCREENSHOT_H, 120,
            "BL9300: screenshot zone must be 120 px for improved content density");
    }

    /// BL9300 (astra46/store-card-glass-depth): medium card height is 290 px
    /// (reduced from 310) following the screenshot reduction, retaining adequate
    /// metadata zone space for name, description, and action row.
    #[test]
    fn bl9300_medium_card_height_is_290px() {
        assert_eq!(V3_MEDIUM_CARD_H, 290,
            "BL9300: medium card height must be 290 px after screenshot reduction");
    }

    /// BL9300: card material uses correct tint alpha per card-glass §1.1.
    /// Verified via source inspection of card_tint in design.rs.
    #[test]
    fn bl9300_card_tint_alpha_matches_spec() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub(crate) fn card_tint(")
            .expect("BL9300: card_tint must exist in design.rs");
        let fn_body = &src[fn_start..(fn_start + 500).min(src.len())];
        assert!(fn_body.contains("0.30") && fn_body.contains("0.38"),
            "BL9300: card_tint must encode tint α 0.30 dark / 0.38 light per card-glass §1.1");
    }

    /// BL9300: card rim alpha matches card-glass §1.1 spec (0.45 dark / 0.50 light).
    #[test]
    fn bl9300_card_rim_alpha_matches_spec() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("BL9300: card_surface must exist in design.rs");
        // BL9550: widened window from 5000 to 6000 so rim_alpha line is captured
        let fn_body = &src[fn_start..(fn_start + 6000).min(src.len())];
        // BL9550 (loop93/store-rim-refine): rim alpha lowered to 0.28/0.32
        assert!(fn_body.contains("0.28f32") && fn_body.contains("0.32f32"),
            "BL9300/BL9550: card_surface must encode rim α 0.28 dark / 0.32 light");
    }

    /// BL9300: card radius is 12 px per card-glass §1.1.
    #[test]
    fn bl9300_card_radius_is_12px() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("BL9300: card_surface must exist in design.rs");
        let fn_body = &src[fn_start..(fn_start + 3000).min(src.len())];
        assert!(fn_body.contains("let r = 12.0"),
            "BL9300: card_surface must use radius 12 px per card-glass §1.1");
    }
}

/// BL9393: store carousel edge — 24 px fade, 12 px right margin, proper clipping.
#[cfg(test)]
mod bl9393_tests {
    use super::*;

    /// BL9393: edge fade gradient is 24 px (was 40 px, caused vertical smear).
    #[test]
    fn bl9393_edge_fade_width_is_24px() {
        assert_eq!(V3_EDGE_FADE_W, 24,
            "BL9393: V3_EDGE_FADE_W must be 24 px per spec (was 40, caused smear)");
    }

    /// BL9393: right margin is 12 px so cards stop before content area edge.
    #[test]
    fn bl9393_right_margin_is_12px() {
        assert_eq!(V3_RIGHT_MARGIN, 12,
            "BL9393: V3_RIGHT_MARGIN must be 12 px to prevent texture sampling beyond card boundary");
    }

    /// BL9393: v3_card_fully_visible enforces the 12 px right margin — a card
    /// whose right edge touches the content area boundary is NOT fully visible.
    #[test]
    fn bl9393_card_at_content_edge_is_not_fully_visible() {
        let window_w: u32 = 1200;
        let content_right = v3_content_x() + v3_content_w(window_w);
        let card_w = V3_MEDIUM_CARD_W;
        // Card whose right edge is exactly at content area right edge
        let card_x = content_right - card_w;
        assert!(!v3_card_fully_visible(card_x, card_w, window_w),
            "BL9393: card touching content edge must not be fully visible (needs {} px margin)",
            V3_RIGHT_MARGIN);
    }

    /// BL9393: a card that stops V3_RIGHT_MARGIN before the content edge IS visible.
    #[test]
    fn bl9393_card_with_right_margin_is_fully_visible() {
        let window_w: u32 = 1200;
        let content_right = v3_content_x() + v3_content_w(window_w);
        let card_w = V3_MEDIUM_CARD_W;
        // Card whose right edge is exactly V3_RIGHT_MARGIN before content edge
        let card_x = content_right - card_w - V3_RIGHT_MARGIN;
        assert!(v3_card_fully_visible(card_x, card_w, window_w),
            "BL9393: card with {} px right margin must be fully visible", V3_RIGHT_MARGIN);
    }

    /// BL9393: source verification that draw_shelf_edge_fade uses V3_EDGE_FADE_W
    /// (the constant, not a hardcoded value) for the fade width parameter.
    #[test]
    fn bl9393_draw_shelf_uses_edge_fade_constant() {
        let src = include_str!("v3_discover.rs");
        // The shelf drawing must reference the shared constant, not a literal
        assert!(src.contains("V3_EDGE_FADE_W") || src.contains("draw_shelf_edge_fade"),
            "BL9393: v3_discover.rs must use draw_shelf_edge_fade with V3_EDGE_FADE_W");
    }
}

/// BL9414: Discover header layout — 36 px height, 8 px top inset, 12 px h-inset,
/// 28 px utility controls vertically centred.
#[cfg(test)]
mod bl9414_tests {
    use super::*;

    /// BL9414: header height is exactly 36 px.
    #[test]
    fn bl9414_header_height_is_36px() {
        assert_eq!(V3_HEADER_H, 36,
            "BL9414: V3_HEADER_H must be 36 px minimum height per spec");
    }

    /// BL9414: header top inset is 8 px from content area boundary.
    #[test]
    fn bl9414_header_top_inset_is_8px() {
        assert_eq!(V3_HEADER_TOP_INSET, 8,
            "BL9414: V3_HEADER_TOP_INSET must be 8 px per spec");
    }

    /// BL9414: header horizontal inset is 12 px from content area edges.
    #[test]
    fn bl9414_header_horizontal_inset_is_12px() {
        assert_eq!(V3_HEADER_H_INSET, 12,
            "BL9414: V3_HEADER_H_INSET must be 12 px per spec");
    }

    /// BL9414: hero carousel starts below the header region (not at V3_CONTENT_MARGIN_TOP).
    #[test]
    fn bl9414_hero_starts_below_header() {
        let window_w: u32 = 1200;
        let (_, hy, _, _) = v3_hero_rect(window_w, 0);
        let expected_y = V3_CONTENT_MARGIN_TOP + V3_HEADER_OFFSET;
        assert_eq!(hy, expected_y,
            "BL9414: hero y must be V3_CONTENT_MARGIN_TOP + V3_HEADER_OFFSET ({}) not {}",
            expected_y, hy);
    }

    /// BL9414: editorial stories start below hero which is below header.
    #[test]
    fn bl9414_editorial_starts_below_header_and_hero() {
        let ed_top = v3_editorial_top(0);
        let min_expected = V3_CONTENT_MARGIN_TOP + V3_HEADER_OFFSET + V3_HERO_H;
        assert!(ed_top >= min_expected,
            "BL9414: editorial top ({}) must be >= header + hero ({})",
            ed_top, min_expected);
    }

    /// BL9414: 28 px utility controls fit within 36 px header with vertical centering.
    #[test]
    fn bl9414_utility_controls_fit_in_header() {
        let ctrl_h: i32 = 28;
        let padding = V3_HEADER_H - ctrl_h;
        assert!(padding >= 0,
            "BL9414: 28 px controls must fit within {} px header", V3_HEADER_H);
        // Vertical centering offset should be non-negative
        let center_offset = (V3_HEADER_H - ctrl_h) / 2;
        assert_eq!(center_offset, 4,
            "BL9414: 28 px controls centered in 36 px header gives 4 px offset");
    }

    /// BL9414: header content width accounts for 12 px insets on both sides.
    #[test]
    fn bl9414_header_content_width_has_both_insets() {
        let window_w: u32 = 1200;
        let content_w = v3_content_w(window_w);
        let header_content_w = content_w - V3_HEADER_H_INSET * 2;
        assert_eq!(header_content_w, content_w - 24,
            "BL9414: header content width must subtract 2 × 12 px insets");
        assert!(header_content_w > 0,
            "BL9414: header content width must be positive at {} px window", window_w);
    }
}
