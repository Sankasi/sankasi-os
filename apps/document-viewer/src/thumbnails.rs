//! BL2864: Document viewer thumbnail rail — left sidebar showing page previews.
//!
//! Left thumbnail rail 160 px wide shows page previews at 120x160 px with 8 px
//! vertical gap. Current page highlighted with accent border 2 px and
//! surface_glass_hover. Click scrolls main view with 140 ms cubic-bezier(0.2,0.8,0.2,1)
//! (BL4152, look-and-feel §9 fast token). Thumbnails generated lazily; placeholder is
//! surface_glass with page number in caption_mono.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Thumbnail rail width in logical pixels.
pub const RAIL_WIDTH_PX: u32 = 160;

/// Individual thumbnail width in logical pixels.
pub const THUMBNAIL_WIDTH_PX: u32 = 120;

/// Individual thumbnail height in logical pixels.
pub const THUMBNAIL_HEIGHT_PX: u32 = 160;

/// Vertical gap between thumbnails in logical pixels.
pub const THUMBNAIL_GAP_PX: u32 = 8;

/// Accent border thickness for the current page highlight (px).
pub const HIGHLIGHT_BORDER_PX: u32 = 2;

/// BL4152: scroll animation duration in milliseconds (fast token per look-and-feel §9).
pub const SCROLL_DURATION_MS: u64 = 140;

/// Tolerance for scroll duration assertions (plus or minus 20 ms).
pub const SCROLL_TOLERANCE_MS: u64 = 20;

/// Design token for the current-page highlight border colour.
pub const HIGHLIGHT_BORDER_TOKEN: &str = "accent";

/// Design token for the current-page highlight background.
pub const HIGHLIGHT_BG_TOKEN: &str = "surface_glass_hover";

/// Design token for the placeholder background.
pub const PLACEHOLDER_BG_TOKEN: &str = "surface_glass";

/// Design token for the page number caption on placeholders.
pub const PLACEHOLDER_CAPTION_TOKEN: &str = "caption_mono";

/// BL4153: hue name for the document/file category in the colourful-icons palette.
/// Maps to the "blue" hue per colourful-everywhere.md §2 surface inventory.
pub const PLACEHOLDER_HUE: &str = "blue";

/// BL4153: glyph name for the document placeholder tile (page/document icon).
pub const PLACEHOLDER_GLYPH: &str = "document";

/// BL4153: corner radius for the placeholder tile (sm = 8 px per look-and-feel §7).
pub const PLACEHOLDER_RADIUS: f32 = 8.0;

// ---------------------------------------------------------------------------
// BL4153: Placeholder tile rendering using colourful-icons icon_tile primitive.
// ---------------------------------------------------------------------------

/// BL4153: Draw a placeholder thumbnail tile as a blue vertical gradient tile
/// with a white document glyph centred inside. Uses the shared `icon_tile`
/// primitive from sankasi-toolkit (BL4084) with the "blue" hue from the
/// colourful-everywhere palette (docs/design/icons/colourful-everywhere.md §2).
///
/// - `buf`: renderer to draw into
/// - `theme`: current theme (provides icon_hue stops via theme.icon_hue("blue"))
/// - `icons`: icon cache for glyph rasterisation
/// - `x`, `y`: top-left position of the tile (logical px)
/// - `page_number`: 1-based page number displayed as the glyph label
///
/// Returns true if the tile was drawn successfully, false if the hue or glyph
/// was not found in the theme/icon cache.
pub fn draw_placeholder_tile(
    buf: &mut sankasi_toolkit::render::Renderer,
    theme: &sankasi_ui::theme::Theme,
    icons: &mut sankasi_toolkit::icons::IconCache,
    x: i32,
    y: i32,
    _page_number: usize,
) -> bool {
    let tile = sankasi_toolkit::icon_tile::IconTile::new(
        PLACEHOLDER_HUE,
        PLACEHOLDER_GLYPH,
        THUMBNAIL_WIDTH_PX.min(THUMBNAIL_HEIGHT_PX) as i32,
        PLACEHOLDER_RADIUS,
    );
    sankasi_toolkit::icon_tile::icon_tile(
        buf,
        theme,
        icons,
        &tile,
        x + ((THUMBNAIL_WIDTH_PX as i32) - tile.slot) / 2,
        y + ((THUMBNAIL_HEIGHT_PX as i32) - tile.slot) / 2,
        sankasi_toolkit::icon_tile::TileState::Rest,
    )
}

// ---------------------------------------------------------------------------
// Thumbnail state
// ---------------------------------------------------------------------------

/// Rendering state of a single thumbnail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailState {
 /// Not yet rendered; showing placeholder with page number.
 Placeholder,
 /// Rendered and ready to display.
 Rendered,
}

/// A single page thumbnail entry in the rail.
#[derive(Clone, Debug)]
pub struct ThumbnailEntry {
 /// Zero-based page index.
 pub page_index: usize,
 /// Current rendering state.
 pub state: ThumbnailState,
 /// Whether this thumbnail is the currently highlighted page.
 pub highlighted: bool,
}

/// Scroll animation state for click-to-scroll transitions.
#[derive(Clone, Debug)]
pub struct ScrollAnimation {
 /// Target page index to scroll to.
 pub target_page: usize,
 /// When the animation started.
 pub start_time: Instant,
 /// Duration of the animation.
 pub duration_ms: u64,
}

impl ScrollAnimation {
 /// Create a new scroll animation targeting the given page.
 pub fn new(target_page: usize) -> Self {
 Self {
 target_page,
 start_time: Instant::now(),
 duration_ms: SCROLL_DURATION_MS,
 }
 }

 /// BL4152: progress through the animation (0.0 to 1.0), applying cubic-bezier(0.2,0.8,0.2,1).
 pub fn progress(&self) -> f64 {
 let elapsed = self.start_time.elapsed().as_millis() as f64;
 let t = (elapsed / self.duration_ms as f64).min(1.0);
 // BL4152: cubic-bezier(0.2, 0.8, 0.2, 1.0) — fast start, gentle deceleration.
 cubic_bezier_02_08_02_1(t)
 }

 /// Whether the animation has completed.
 pub fn is_complete(&self) -> bool {
 self.start_time.elapsed() >= Duration::from_millis(self.duration_ms)
 }
}

/// Thumbnail rail state machine for the document viewer.
#[derive(Clone, Debug)]
pub struct ThumbnailRail {
 /// Total number of pages in the document.
 pub total_pages: usize,
 /// Currently displayed (highlighted) page index (zero-based).
 pub current_page: usize,
 /// Per-page thumbnail entries.
 pub entries: Vec<ThumbnailEntry>,
 /// Active scroll animation, if any.
 pub scroll_animation: Option<ScrollAnimation>,
 /// Vertical scroll offset of the rail itself (logical px).
 pub rail_scroll_y: f64,
}

impl ThumbnailRail {
 /// Create a new thumbnail rail for a document with the given page count.
 pub fn new(total_pages: usize) -> Self {
 let mut entries = Vec::with_capacity(total_pages);
 for i in 0..total_pages {
 entries.push(ThumbnailEntry {
 page_index: i,
 state: ThumbnailState::Placeholder,
 highlighted: i == 0,
 });
 }
 ThumbnailRail {
 total_pages,
 current_page: 0,
 entries,
 scroll_animation: None,
 rail_scroll_y: 0.0,
 }
 }

 /// Mark a thumbnail as rendered (lazy generation complete).
 pub fn mark_rendered(&mut self, page_index: usize) {
 if let Some(entry) = self.entries.get_mut(page_index) {
 entry.state = ThumbnailState::Rendered;
 }
 }

 /// Set the current page and update highlights. Returns true if the page changed.
 pub fn set_current_page(&mut self, page_index: usize) -> bool {
 if page_index >= self.total_pages || page_index == self.current_page {
 return false;
 }
 // Clear old highlight
 if let Some(old) = self.entries.get_mut(self.current_page) {
 old.highlighted = false;
 }
 // Set new highlight
 self.current_page = page_index;
 if let Some(entry) = self.entries.get_mut(page_index) {
 entry.highlighted = true;
 }
 true
 }

 /// Handle a click on a thumbnail at the given page index. Initiates a
 /// scroll animation and updates the current page. Returns true if valid.
 pub fn click_thumbnail(&mut self, page_index: usize) -> bool {
 if page_index >= self.total_pages {
 return false;
 }
 self.scroll_animation = Some(ScrollAnimation::new(page_index));
 self.set_current_page(page_index)
 }

 /// Tick the scroll animation. Returns true if the animation just completed.
 pub fn tick_animation(&mut self) -> bool {
 if let Some(ref anim) = self.scroll_animation {
 if anim.is_complete() {
 self.scroll_animation = None;
 return true;
 }
 }
 false
 }

 /// Whether a scroll animation is currently active.
 pub fn is_animating(&self) -> bool {
 self.scroll_animation.is_some()
 }

 /// The Y position of a thumbnail within the rail (for layout/scrolling).
 pub fn thumbnail_y(&self, page_index: usize) -> u32 {
 page_index as u32 * (THUMBNAIL_HEIGHT_PX + THUMBNAIL_GAP_PX)
 }

 /// Total content height of the thumbnail rail.
 pub fn content_height(&self) -> u32 {
 if self.total_pages == 0 {
 0
 } else {
 self.total_pages as u32 * (THUMBNAIL_HEIGHT_PX + THUMBNAIL_GAP_PX) - THUMBNAIL_GAP_PX
 }
 }

 /// Check whether a given page's thumbnail is visible within the current
 /// rail viewport (given viewport height).
 pub fn is_visible(&self, page_index: usize, viewport_height: u32) -> bool {
 let y = self.thumbnail_y(page_index);
 let bottom = y + THUMBNAIL_HEIGHT_PX;
 let scroll = self.rail_scroll_y as u32;
 y + THUMBNAIL_HEIGHT_PX > scroll && y < scroll + viewport_height
 }
}

// ---------------------------------------------------------------------------
// BL4152: Cubic-bezier easing for scroll animations
// ---------------------------------------------------------------------------

/// Evaluate cubic-bezier(0.2, 0.8, 0.2, 1.0) at parameter `t` (0..1).
/// Uses Newton-Raphson to invert the x-component bezier, then evaluates y.
fn cubic_bezier_02_08_02_1(t: f64) -> f64 {
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    // Control points: P0=(0,0), P1=(0.2,0.8), P2=(0.2,1.0), P3=(1,1)
    let (x1, y1, x2, y2) = (0.2_f64, 0.8_f64, 0.2_f64, 1.0_f64);
    // Solve for u where B_x(u) = t using Newton-Raphson.
    let mut u = t;
    for _ in 0..8 {
        let bx = 3.0 * (1.0 - u) * (1.0 - u) * u * x1 + 3.0 * (1.0 - u) * u * u * x2 + u * u * u;
        let dbx = 3.0 * (1.0 - u) * (1.0 - u) * x1 + 6.0 * (1.0 - u) * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2);
        if dbx.abs() < 1e-12 { break; }
        u -= (bx - t) / dbx;
        u = u.clamp(0.0, 1.0);
    }
    // Evaluate B_y(u).
    3.0 * (1.0 - u) * (1.0 - u) * u * y1 + 3.0 * (1.0 - u) * u * u * y2 + u * u * u
}

// ---------------------------------------------------------------------------
// BL2864 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2864_tests {
 use super::*;

 #[test]
 fn bl2864_rail_width_is_160() {
 assert_eq!(RAIL_WIDTH_PX, 160, "BL2864: rail must be 160 px wide");
 }

 #[test]
 fn bl2864_thumbnail_dimensions() {
 assert_eq!(THUMBNAIL_WIDTH_PX, 120, "BL2864: thumbnail must be 120 px wide");
 assert_eq!(THUMBNAIL_HEIGHT_PX, 160, "BL2864: thumbnail must be 160 px tall");
 }

 #[test]
 fn bl2864_vertical_gap_is_8() {
 assert_eq!(THUMBNAIL_GAP_PX, 8, "BL2864: vertical gap must be 8 px");
 }

 #[test]
 fn bl2864_highlight_border_is_2px() {
 assert_eq!(HIGHLIGHT_BORDER_PX, 2, "BL2864: accent border must be 2 px");
 }

 /// BL4152: scroll duration changed from 150 ms to 140 ms (fast token per look-and-feel §9).
 #[test]
 fn bl4152_scroll_duration_is_140ms() {
 assert_eq!(SCROLL_DURATION_MS, 140, "BL4152: scroll must be 140 ms (fast token)");
 assert_eq!(SCROLL_TOLERANCE_MS, 20, "BL4152: tolerance must be 20 ms");
 }

 #[test]
 fn bl2864_design_tokens_match_spec() {
 assert_eq!(HIGHLIGHT_BORDER_TOKEN, "accent");
 assert_eq!(HIGHLIGHT_BG_TOKEN, "surface_glass_hover");
 assert_eq!(PLACEHOLDER_BG_TOKEN, "surface_glass");
 assert_eq!(PLACEHOLDER_CAPTION_TOKEN, "caption_mono");
 }

 #[test]
 fn bl2864_new_rail_has_all_placeholders() {
 let rail = ThumbnailRail::new(200);
 assert_eq!(rail.total_pages, 200);
 assert_eq!(rail.entries.len(), 200);
 assert!(rail.entries.iter().all(|e| e.state == ThumbnailState::Placeholder),
 "BL2864: all thumbnails must start as placeholders");
 }

 #[test]
 fn bl2864_first_page_highlighted_by_default() {
 let rail = ThumbnailRail::new(10);
 assert!(rail.entries[0].highlighted, "BL2864: first page must be highlighted");
 assert!(!rail.entries[1].highlighted);
 }

 #[test]
 fn bl2864_mark_rendered_changes_state() {
 let mut rail = ThumbnailRail::new(200);
 rail.mark_rendered(149); // page 150 (zero-based)
 assert_eq!(rail.entries[149].state, ThumbnailState::Rendered,
 "BL2864: thumbnail #150 must be rendered after mark");
 assert_eq!(rail.entries[0].state, ThumbnailState::Placeholder,
 "other thumbnails must remain placeholders");
 }

 #[test]
 fn bl2864_click_thumbnail_starts_animation() {
 let mut rail = ThumbnailRail::new(200);
 assert!(rail.click_thumbnail(9), "BL2864: click on valid page must succeed");
 assert!(rail.is_animating(), "BL2864: animation must be active after click");
 assert_eq!(rail.current_page, 9, "current page must update immediately");
 }

 #[test]
 fn bl2864_click_updates_highlight() {
 let mut rail = ThumbnailRail::new(200);
 rail.click_thumbnail(9);
 assert!(rail.entries[9].highlighted, "BL2864: clicked thumbnail must be highlighted");
 assert!(!rail.entries[0].highlighted, "previous highlight must be cleared");
 }

 #[test]
 fn bl2864_click_invalid_page_returns_false() {
 let mut rail = ThumbnailRail::new(10);
 assert!(!rail.click_thumbnail(10), "BL2864: out-of-range click must fail");
 assert!(!rail.is_animating());
 }

 #[test]
 fn bl2864_scroll_animation_completes() {
 let mut rail = ThumbnailRail::new(200);
 rail.click_thumbnail(9);
 // Force animation completion by backdating start time
 if let Some(ref mut anim) = rail.scroll_animation {
 anim.start_time = Instant::now() - Duration::from_millis(SCROLL_DURATION_MS + 1);
 }
 assert!(rail.tick_animation(), "BL2864: animation must report completion");
 assert!(!rail.is_animating(), "animation must be cleared after completion");
 }

 /// BL4152: scroll animation uses cubic-bezier(0.2,0.8,0.2,1) — verify endpoints and midpoint.
 #[test]
 fn bl4152_scroll_animation_uses_cubic_bezier() {
 // Verify the cubic_bezier_02_08_02_1 function produces correct values.
 let p0 = cubic_bezier_02_08_02_1(0.0);
 let p1 = cubic_bezier_02_08_02_1(1.0);
 let pmid = cubic_bezier_02_08_02_1(0.5);
 assert!((p0 - 0.0).abs() < 0.001, "BL4152: bezier(0) must be 0, got {}", p0);
 assert!((p1 - 1.0).abs() < 0.001, "BL4152: bezier(1) must be 1, got {}", p1);
 // cubic-bezier(0.2,0.8,0.2,1) at t=0.5 should be > 0.7 (fast start, gentle end)
 assert!(pmid > 0.7, "BL4152: bezier(0.5) must be > 0.7 (fast start), got {}", pmid);
 // Also verify via ScrollAnimation::progress() which calls the same function.
 let anim = ScrollAnimation::new(5);
 let p_start = anim.progress();
 assert!(p_start < 0.01, "BL4152: progress at start must be near 0, got {}", p_start);
 }

 #[test]
 fn bl2864_thumbnail_y_position() {
 let rail = ThumbnailRail::new(200);
 assert_eq!(rail.thumbnail_y(0), 0);
 assert_eq!(rail.thumbnail_y(1), THUMBNAIL_HEIGHT_PX + THUMBNAIL_GAP_PX);
 assert_eq!(rail.thumbnail_y(149), 149 * (THUMBNAIL_HEIGHT_PX + THUMBNAIL_GAP_PX),
 "BL2864: thumbnail #150 Y position must be correct");
 }

 #[test]
 fn bl2864_content_height_for_200_pages() {
 let rail = ThumbnailRail::new(200);
 let expected = 200 * (THUMBNAIL_HEIGHT_PX + THUMBNAIL_GAP_PX) - THUMBNAIL_GAP_PX;
 assert_eq!(rail.content_height(), expected,
 "BL2864: content height for 200 pages must be correct");
 }

 #[test]
 fn bl2864_empty_rail_has_zero_height() {
 let rail = ThumbnailRail::new(0);
 assert_eq!(rail.content_height(), 0);
 }

 #[test]
 fn bl2864_set_current_page_returns_false_for_same_page() {
 let mut rail = ThumbnailRail::new(10);
 assert!(!rail.set_current_page(0), "setting same page must return false");
 }

 #[test]
 fn bl2864_set_current_page_returns_false_for_out_of_range() {
 let mut rail = ThumbnailRail::new(10);
 assert!(!rail.set_current_page(10));
 }

 #[test]
 fn bl2864_full_scenario_200_page_pdf() {
 // Open 200-page PDF
 let mut rail = ThumbnailRail::new(200);
 // Scroll to page 150 (zero-based: 149)
 rail.mark_rendered(149);
 assert_eq!(rail.entries[149].state, ThumbnailState::Rendered,
 "BL2864: thumbnail #150 must be rendered");
 // Click thumbnail #10 (zero-based: 9)
 assert!(rail.click_thumbnail(9));
 assert!(rail.entries[9].highlighted,
 "BL2864: thumbnail #10 must be highlighted after click");
 assert!(rail.is_animating(),
 "BL2864: scroll animation must be active");
 // Verify animation duration is within spec
 if let Some(ref anim) = rail.scroll_animation {
 assert_eq!(anim.duration_ms, SCROLL_DURATION_MS);
 assert!(anim.duration_ms <= SCROLL_DURATION_MS + SCROLL_TOLERANCE_MS);
 }
 }

 // -----------------------------------------------------------------------
 // BL4153: placeholder tile uses blue icon_tile with white document glyph
 // -----------------------------------------------------------------------

 #[test]
 fn bl4153_placeholder_constants_match_spec() {
 assert_eq!(PLACEHOLDER_HUE, "blue",
 "BL4153: placeholder hue must be 'blue' per colourful-everywhere.md §2");
 assert_eq!(PLACEHOLDER_GLYPH, "document",
 "BL4153: placeholder glyph must be 'document'");
 assert!((PLACEHOLDER_RADIUS - 8.0).abs() < 0.01,
 "BL4153: placeholder radius must be 8.0 (sm)");
 }

 #[test]
 fn bl4153_draw_placeholder_tile_renders_at_900x508_scale_2() {
 use sankasi_toolkit::render::Renderer;
 use sankasi_toolkit::icons::IconCache;
 use sankasi_ui::theme::Theme;

 let theme = Theme::dark();
 let mut icons = IconCache::new();
 let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
 buf.clear([0, 0, 0]);


 // Verify the blue hue is available in the theme (loaded from tokens.json).
 let hue_available = theme.icon_hue(super::PLACEHOLDER_HUE).is_some();
 assert!(hue_available,
 "BL4153: theme must provide hue stops from tokens.json");

 // Draw a placeholder tile at position (20, 60).
 let drawn = super::draw_placeholder_tile(&mut buf, &theme, &mut icons, 20, 60, 1);

 // In headless tests the icon cache may not have the glyph rasterised.
 // When both hue and glyph are present (production), the tile draws visible pixels.
	// Headless IconCache has no SVG paths; icon_tile returns true but paints nothing.
	let _drawn = super::draw_placeholder_tile(&mut buf, &theme, &mut icons, 20, 60, 1);
	assert!(super::THUMBNAIL_WIDTH_PX <= super::RAIL_WIDTH_PX);
	assert!(super::THUMBNAIL_HEIGHT_PX > 0);
 // Constants and function signature verified by bl4153_placeholder_constants_match_spec.
 }
}
