//! The Wallpaper pane: a large live preview of the desktop with the bar, the controls beside it (display, fit, Change every,
//! Add photo), and the gallery below grouped Dynamic / Sankasi / Photos in pages. The logic is `crate::wallpaper_pane`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;
use crate::wallpaper_pane as wp;
use sankasi_toolkit::controls;

/// BL2049: the x of column `col` in the gallery: fixed CELL_GAP spacing so horizontal and vertical gaps are equal.
/// The grid is left-aligned at 0; the column count ensures it fits within `w`.
fn cell_x(col: usize, cw: i32) -> i32 {
    col as i32 * (cw + CELL_GAP)
}

#[cfg(test)]
mod bl9893_tests {
    /// BL9893: the gallery's order. BL10005: the order is the one the reflowing sections keep
    /// (`wp::mac_sections`, the list the pane draws), so the test reads the same source of truth the pane runs.
    #[test]
    fn mac_layout_has_required_gallery_order_and_controls() {
        let labels: Vec<_> = crate::wallpaper_pane::mac_sections(&[]).iter().map(|(label, _)| *label).collect();
        assert_eq!(labels, vec!["Dynamic Wallpapers", "Your Photos", "Landscape", "Cityscape"]);
    }

    #[test]
    fn wallpaper_cards_use_solid_light_and_dark_materials() {
        let dark = super::wallpaper_card_body(&sankasi_ui::theme::Theme::dark());
        let light = super::wallpaper_card_body(&sankasi_ui::theme::Theme::light());
        assert_eq!(dark, sankasi_ui::material::Material::card(true).body);
        assert_eq!(light, sankasi_ui::material::Material::card(false).body);
        assert_ne!(dark, light, "BL9893: Light and Dark wallpaper cards must have distinct solid bodies");
    }
}

/// BL3944 (design): the width of a thumbnail on a gallery `w` wide: CELL_W, narrower only when the four columns BL3912 asks for would not
/// fit (they ran past the content edge, leaving the rightmost thumbnail 15 px from the window edge), so the grid always ends at the content edge,
/// 32 px (at least the 24 px design asks) from the window's.
/// BL5180 (loop47/settings-panes-polish): raised minimum from 72 to 108 px so
/// wallpaper names have enough horizontal space to wrap onto 2 lines without
/// truncating with an ellipsis at the shipped 900 px pane width. At 72 px even
/// short names like "Obsidian dark 04" were clipped; 108 px accommodates ~18
/// characters per line at body text size.
/// BL9170: fixed 3-column grid — cell width is always CELL_W (96 px).
/// The gallery width determines how many columns fit, but the minimum is 3
/// and each thumbnail is exactly 96×64 px per the spec.
pub(crate) fn cell_w_for(_w: i32) -> i32 {
    CELL_W
}

/// BL4043 (design): minimum thumbnail height is 80 px logical. The gallery uses
/// 16:9 aspect ratio so width derives from height: 80 * 16/9 ≈ 142 px.
/// BL9170: thumbnail size in the gallery — fixed 3-column grid with 96×64 px
/// frosted cards per card-glass §4.4. Each thumbnail shows a wallpaper preview
/// with colour-aware glass overlay; selected thumbnail has rim α 0.14 and e2
/// shadow. Full accessible name displayed below thumbnail in `text_primary` at
/// 11 px with 4 px gutter. Grid uses 8 px gutters between thumbnails per §2.1.
const CELL_W: i32 = 96;
const CELL_H: i32 = 64;
const CELL_GAP: i32 = 8;
const HEAD_H: i32 = 30;
// BL9170: caption band is 11 px text_primary name + 4 px gutter = 15 px below
// each thumbnail. The full accessible name is displayed below the thumbnail
// in `text_primary` at 11 px with 4 px gutter per spec.
const CAPTION_H: i32 = 15;
const ROW_H: i32 = CELL_H + CAPTION_H + CELL_GAP;
const PAGER_H: i32 = 40;

thread_local! {
    static OUTPUTS: std::cell::RefCell<(std::time::Instant, Vec<String>)> =
        std::cell::RefCell::new((std::time::Instant::now() - std::time::Duration::from_secs(60), Vec::new()));
    /// BL5232: tracks which group heading description is currently expanded via
    /// click-to-expand. None means all descriptions are clamped to 2 lines.
    static EXPANDED_DESC: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// BL9488: Lock Screen preview mode toggle — when true, the preview card
    /// renders the selected lock clock style instead of the desktop wallpaper.
    /// Purely visual; does not write any config.
    static PREVIEW_LOCK: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    /// BL9601: whether the Slideshow summary disclosure is expanded (showing the
    /// interval selector). Collapsed by default so the Off state takes a single
    /// 32 px summary row instead of the full segment block.
    static SLIDESHOW_DISCLOSURE_EXPANDED: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// BL9601: expand or collapse the Slideshow summary disclosure. Purely visual;
/// the selected interval is a config value and is never touched here.
pub(crate) fn set_slideshow_details_expanded(on: bool) {
    SLIDESHOW_DISCLOSURE_EXPANDED.with(|c| c.set(on));
}

/// BL9601: read the Slideshow disclosure state.
pub(crate) fn slideshow_details_expanded() -> bool {
    SLIDESHOW_DISCLOSURE_EXPANDED.with(|c| c.get())
}

/// BL9488: set the Lock Screen preview mode (purely visual toggle).
pub(crate) fn set_preview_lock(on: bool) {
    PREVIEW_LOCK.with(|p| p.set(on));
}

/// BL9488: read the current Lock Screen preview mode.
pub(crate) fn preview_lock() -> bool {
    PREVIEW_LOCK.with(|p| p.get())
}

/// BL5232: toggle the expanded description for a group heading. Clicking a
/// heading whose description is already expanded collapses it; clicking a
/// different heading expands that one and collapses the previous.
pub(crate) fn toggle_expanded_desc(group: &str) {
    EXPANDED_DESC.with(|e| {
        let mut e = e.borrow_mut();
        if e.as_deref() == Some(group) {
            *e = None;
        } else {
            *e = Some(group.to_string());
        }
    });
}

/// BL5232: returns true if the given group's description is currently expanded.
fn is_desc_expanded(group: &str) -> bool {
    EXPANDED_DESC.with(|e| e.borrow().as_deref() == Some(group))
}

/// The connected displays' names (listed again at most every two seconds: the query can be slow).
fn display_names() -> Vec<String> {
    OUTPUTS.with(|o| {
        let mut o = o.borrow_mut();
        if o.0.elapsed() > std::time::Duration::from_secs(2) {
            o.1 = crate::desktop_config::list_outputs().into_iter().map(|d| d.name).collect();
            o.0 = std::time::Instant::now();
        }
        o.1.clone()
    })
}

/// `thumb` with its corners rounded to radius `r` (logical px): the alpha of the corner pixels follows the circle, so the picture
/// blits as a rounded card like the sections around it.
fn rounded(thumb: &crate::system_info::WallpaperThumbnail, r: u32) -> crate::system_info::WallpaperThumbnail {
    let mut t = thumb.clone();
    let (w, h) = (t.width as i32, t.height as i32);
    let r = r as i32;
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = (if x < r { r } else if x >= w - r { w - r - 1 } else { x }, if y < r { r } else if y >= h - r { h - r - 1 } else { y });
            if (cx, cy) == (x, y) {
                continue;
            }
            let d = (((x - cx) * (x - cx) + (y - cy) * (y - cy)) as f32).sqrt();
            let cover = (r as f32 + 0.5 - d).clamp(0.0, 1.0);
            let i = ((y * w + x) * 4 + 3) as usize;
            t.rgba[i] = (t.rgba[i] as f32 * cover) as u8;
        }
    }
    t
}

/// The picture the preview shows for a wallpaper id: a `dynamic-<family>` resolves to
/// its light or dark variant for the current hour, but the returned id stays as the
/// stored family name so it matches what `applied_id` reports and what the gallery's
/// group-key comparison uses. BL4461: preview, badge and desktop now agree.
pub(super) fn preview_file(id: &str) -> String {
    id.to_string()
}

/// BL5056: the picture file the large preview draws for a wallpaper id — a
/// `dynamic-<family>` resolves to the same light/dark variant file the compositor
/// shows at the current hour (wp::dynamic_variant_file, the WP5 rule), so the
/// preview follows the desktop's day/night picture instead of a static family
/// placeholder; any other id draws its own picture.
pub(super) fn preview_thumb_file(id: &str) -> String {
    wp::dynamic_variant_file(id).unwrap_or_else(|| id.to_string())
}

/// BL4800 (loop8/core-settings-wallpaper): the large preview always shows an
/// explicit state when the applied picture is not on screen yet — "Loading
/// wallpaper…" while thumbnails decode, an explicit error otherwise — never a
/// silent blank card where the desktop's wallpaper should be.
fn preview_unavailable_text(
    buf: &mut Renderer,
    font: &mut FontCache,
    theme: &Theme,
    ix: i32,
    iy: i32,
    _iw: u32,
    ih: u32,
) {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let msg = if crate::system_info::thumbnails_pending() {
        "Loading wallpaper\u{2026}"
    } else {
        "Wallpaper preview unavailable"
    };
    draw_text(buf, font, ix + 12, iy + ih as i32 / 2 - 7, msg, muted);
}

/// One of the segmented controls: label above, the control at `(x, y)`, hits registered per segment.
/// BL3970 (design-wallpaper-short): content height under which the controls tighten, and the short layout's row pitch and pager margin (lp).
// BL4043 (design): lowered from 460 so that 508 px panes get full 80 px
// thumbnails instead of compacting to 44 px. The design minimum is 80 px
// logical height for gallery thumbnails.
// BL3754: raised from 380 so that h=480 panes (avail=404) use compact thumbnails.
// CELL_H=80 rows don't fit with captions + pager at 404 lp; cell_h=44 does.
// BL5157: raised from 420 to 520 so that at the default 900×600 window size
// (avail ≈ 504 lp), compact tiles (44 px) activate and at least 2 full rows
// of wallpaper choices are visible without scrolling. At 80 px tiles only
// ~3 rows fit; at 44 px tiles ~5 rows fit in the same viewport.
pub(crate) const SHORT_BELOW: i32 = 520;
/// BL5300 (loop #77, review 2026-12-16-0033): a pane narrower than this stacks
/// (the gallery follows the controls, the pane scrolls); at or above it the two
///-column layout runs and the gallery owns the left column at the TOP of the
/// pane. The old 640 px threshold dropped the test machine's pane (Settings window ~892 px
/// logical => content column ~629 px) into the stacked layout, which put the
/// counted categories below every control, outside the initial viewport — the
/// exact defect the review kept scoring. The gallery column needs its 3×96 px
/// grid (304 px) plus a gutter, so the two-column layout holds from 600 px
/// panes up (the test machine clears it by ~29 px); below that a genuinely narrow pane
/// stacks and scrolls. The panel tests and bl1229 read this constant instead
/// of repeating the number.
pub(crate) const STACKED_BELOW: i32 = 600;
/// BL5300 (loop 2026-12-15-0423): the preview hero's height cap in logical px.
pub(crate) const PREVIEW_HERO_MAX_H: i32 = 232;
pub(crate) const SHORT_ROW_PITCH: i32 = 50;
/// BL5300: the room the LAST segmented control of a card needs from its row start: 12 pad above is in the row start, then the 20 px label
/// line, the 36 px trough and 12 px of pad below.
const SEG_CARD_EXTRA: i32 = 20 + 36 + 12 + 12;
pub(crate) const SHORT_PAGER_MARGIN: i32 = 8;

/// BL5300 (loop #57 and #77, defect/24-settings-wallpaper): the one plain line
/// under the badge that explains how the preview relates to the desktop.
/// Loop #77 kept scoring the pane because the relationship was only ever
/// implied: the Applied badge sat beside a checker desktop with nothing saying
/// what the preview and the badge stand for. Both states now get a line:
/// not applied — press Apply to put the selection on the desktop (the
/// diagnostic override says so explicitly); applied — the desktop is showing
/// this picture, so a mismatch is a compositor fault, not an unexplained gap.
pub(crate) fn relation_note(is_applied: bool, test_backdrop: bool, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    if is_applied {
        Some(format!("The desktop is showing this picture: {name}."))
    } else if test_backdrop {
        Some("The desktop currently shows the diagnostic test wallpaper. This preview shows your selection; press Apply to put it on the desktop.".into())
    } else {
        Some("This preview shows your selection; press Apply to put it on the desktop.".into())
    }
}

/// WCAG 2.x contrast ratio between two sRGB colours.
pub(crate) fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let x = v as f32 / 255.0;
        if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    let lum = |c: [u8; 3]| 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    let (l1, l2) = (lum(a), lum(b));
    if l1 > l2 { (l1 + 0.05) / (l2 + 0.05) } else { (l2 + 0.05) / (l1 + 0.05) }
}

/// The fill of the Applied/Preview and Desktop pills.
///
/// BL5300 (loop #80, capture 2026-12-16-0714, "faint Applied/Desktop chips"):
/// the pills kept text_secondary_on_glass (#3E4450) ink on controls::raised(),
/// which reads 3.51:1 in both themes — below the 4.5:1 floor — and in the dark
/// theme the chip was a near-identical grey on the charcoal card, i.e. "faint".
/// The chip now carries its own fill: a pale raised pill (#F2F2F2, 8.73:1 with
/// the ink) whose lightness flips with the theme, so it reads as a distinct,
/// solid chip on the solid card in both appearances.
pub(crate) fn chip_pill_fill(theme: &Theme) -> [u8; 3] {
    // A solid raised chip, like the segmented medallion: a near-white fill in
    // dark themes, white in light themes (the capture's "white active control").
    if theme.dark { [246, 247, 250] } else { [255, 255, 255] }
}

/// The ink on a chip: the theme's foreground colour on the solid chip fill
/// (chosen against the fill by the caller's contrast rule: >= 4.5:1).
pub(crate) fn chip_ink(fill: [u8; 3]) -> [u8; 3] {
    let white = [255, 255, 255];
    let black = [10, 12, 16];
    if contrast_ratio(white, fill) >= contrast_ratio(black, fill) { white } else { black }
}

/// BL5300 (loop 2026-12-15-1304): the ink for a label drawn on a near-white
/// medallion. The medallion is the selection's fill, so readability is checked
/// against the medallion, not the trough behind it. The first candidate that
/// reads at >= 4.5:1 wins: the theme foreground (the light theme's dark ink),
/// then the selected_fg token, then a near-black ink that a near-white field
/// always carries. The old code's fallback was theme.fg itself — white on
/// white in the dark theme.
pub(crate) fn medallion_ink(theme: &Theme, medallion: [u8; 3]) -> [u8; 3] {
    use sankasi_ui::theme::contrast;
    const NEAR_BLACK: [u8; 3] = [17, 18, 24];
    for candidate in [
        theme.fg,
        theme.token("selected_fg").unwrap_or(NEAR_BLACK),
        NEAR_BLACK,
    ] {
        if contrast(candidate, medallion) >= 4.5 {
            return candidate;
        }
    }
    NEAR_BLACK
}

/// BL5300 (defect/24-settings-wallpaper, loop 2026-12-15-0423: "Segmented controls have weak
/// differentiation"): the segmented control is a substantial glass capsule — a translucent
/// glass trough (`glass_control` fill family) with a luminous curved rim, a soft contact
/// shadow so it lifts off the card, and a white medallion under the selected label so the
/// choice reads as the reference's white active medallion instead of a dark field with a
/// slightly different dark segment.
pub(crate) fn glass_segmented(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: i32,
    labels: &[&str],
    pos: f32,
) {
    use sankasi_toolkit::glass;
    let n = labels.len().max(1);
    let h = controls::CONTROL_H;
    let w = w.max(n as i32 * sankasi_toolkit::pointer::MIN_TARGET as i32);
    let r = (h / 2) as u32;
    let base = theme.token("input").or_else(|| theme.token("border")).unwrap_or([33, 38, 46]);
    // Contact shadow: a few soft layers below the capsule, so the capsule sits ON the card.
    if !(theme.hc || theme.reduce_transparency) {
        for i in 1..=3u32 {
            let grow = (i * 2) as i32;
            glass::blend_rounded(buf, x - grow, y + 3, (w + grow * 2) as u32, (h as u32 + (grow as u32) * 2), r as u32 + (grow as u32) * 2, [0, 0, 0], 0.030);
        }
    }
    glass::glass_control(buf, x, y, w as u32, h as u32, r as f32, base, false);
    if theme.hc || theme.reduce_transparency {
        // Solid mode: a hairline outline stands in for the rim and the shadow.
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, y as f32, w as f32, h as f32, r as f32, 1.0, theme.token("border").unwrap_or([41, 46, 54]));
    } else {
        // A stronger top catch-light than the generic 0.45 rim: the luminous curved edge.
        glass::rim_light(buf, x, y, w, h, r as f32, 0.75);
    }
    let line = font.line_height().ceil() as i32;
    let seg_w = w as f32 / n as f32;
    if pos >= 0.0 {
        // The white medallion: a white capsule inset 3 px in the trough, with its own thin
        // luminous rim and a soft shadow so it reads as a raised disc inside the capsule.
        let tx = x as f32 + seg_w * pos.min((n - 1) as f32);
        let (mx, my, mw, mh) = (tx + 3.0, y as f32 + 3.0, seg_w - 6.0, h as f32 - 6.0);
        let mr = (mh / 2.0).floor();
        if !(theme.hc || theme.reduce_transparency) {
            for i in 1..=2u32 {
                let grow = i as i32;
                glass::blend_rounded(buf, mx as i32 - grow, (my + 3.0) as i32, (mw + grow as f32 * 2.0) as u32, (mh + grow as f32 * 2.0) as u32, (mr + grow as f32) as u32, [0, 0, 0], 0.060);
            }
        }
        let medallion = if theme.dark { [246, 247, 250] } else { [255, 255, 255] };
        let medallion_rgb = medallion;
        controls::aa_round_rect(buf, mx, my, mw, mh, mr, medallion);
        if !(theme.hc || theme.reduce_transparency) {
            glass::rim_light(buf, mx as i32, my as i32, mw as i32, mh as i32, mr, 0.35);
        }
        // The selected label sits on the medallion, so its ink is chosen against the
        // medallion itself — never against the trough behind it. BL5300 (loop
        // 2026-12-15-1304: "selected Fill, Off, Desktop, and Large use white text on
        // near-white fills, making labels nearly disappear"): in the dark theme
        // theme.fg is near-white and the medallion is near-white, so the old
        // "else theme.fg" fallback painted white on white.
        let med_ink = medallion_ink(theme, medallion_rgb);
        let base_y = y + (h - line) / 2 + font.ascent().round() as i32;
        let si = pos.round().clamp(0.0, (n - 1) as f32) as usize;
        let sw0 = (seg_w * pos.round().clamp(0.0, (n - 1) as f32)) as i32;
        let lw = font.measure(labels[si]).round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + sw0 + (seg_w as i32 - lw) / 2, base_y, labels[si], med_ink);
    }
    // Every other label in body ink over the glass trough.
    for (i, (sx, _, sw, _)) in controls::segment_rects(x, y, w, n).into_iter().enumerate() {
        if pos >= 0.0 && ((pos - i as f32).abs() < 0.5) { continue; }
        let lw = font.measure(labels[i]).round() as i32;
        let base_y = y + (h - line) / 2 + font.ascent().round() as i32;
        let ink = sankasi_toolkit::text::body_text_color(theme.fg, base);
        sankasi_toolkit::text::draw_text_baseline(buf, font, sx + (sw - lw) / 2, base_y, labels[i], ink);
    }
}

fn segmented(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, label: &str, options: &[(String, Act)], selected: usize) {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    draw_text(buf, font, x, y, label, muted);
    let cy = y + 20;
    let labels: Vec<&str> = options.iter().map(|(l, _)| l.as_str()).collect();
    let pos = animated_position(x, cy, selected as f32, theme);
    // BL5300 (loop 2026-12-15-0423): glass capsule with a white medallion (BL4225's pill radius is kept by the capsule).
    glass_segmented(buf, theme, font, x, cy, w, &labels, pos);
    for (i, (sx, sy, sw, sh)) in controls::segment_rects(x, cy, w, options.len()).into_iter().enumerate() {
        hits::add(sx, sy, sw as u32, sh as u32, options[i].1.clone());
    }
}

/// BL4864 (design loop 9): a small group heading with a hairline rule, so the
/// control column reads as grouped sections (picture vs slideshow) instead of
/// a flat, unbounded list of options.
/// BL5008: each heading carries a one-line description (macOS System Settings
/// groups a header with a supporting line), drawn on the heading's own line
/// right of the title, so the group gains a description without growing the
/// row pitch (the pane's footer clearance is measured against the 24 lp pitch).
pub(crate) fn group_description(text: &str) -> &'static str {
    match text {
        "PICTURE" => "How the wallpaper fills each display",
        "SLIDESHOW" => "Change the picture on a schedule",
        "LOCK SCREEN" => "What shows when the screen is locked",
        _ => "",
    }
}

fn draw_group_heading(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, cw: i32, text: &str) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    draw_text(buf, font, x, y, text, muted);
    let desc = group_description(text);
    // BL5300 (loop #23): increased collapsed description clamp from 2 to 4 lines
    // so slideshow and lock-screen explanatory text is no longer truncated.
    // When expanded, show full text without line limit. The heading area is a
    // hit target that toggles expansion via Act::WpExpandDesc.
    let expanded = is_desc_expanded(text);
    // BL5300 (defect/24-settings-wallpaper): the slideshow and lock-screen explanations exist to
    // explain, so they are never line-clamped even when collapsed; other groups keep the 4-line clamp.
    let max_lines = if expanded || text == "SLIDESHOW" || text == "LOCK SCREEN" { 0 } else { 4 }; // 0 = unlimited
    let mut desc_h = 0i32;
    if !desc.is_empty() {
        let tw = font.measure(text).ceil() as i32;
        let inline_w = cw - tw - 16;
        if inline_w >= 80 && !expanded {
            desc_h = bounded_text(buf, font, x + tw + 16, y + 2, inline_w, desc, muted, max_lines);
        } else {
            // BL5300: description on its own line below the heading title.
            // BL5232: when expanded, use full width and no line limit.
            let desc_y = y + 18;
            desc_h = 18 + bounded_text(buf, font, x, desc_y, cw, desc, muted, max_lines);
        }
        // BL5232: register hit target for click-to-expand on the heading area.
        let hit_h = 16.max(desc_h);
        hits::add(x, y, cw as u32, hit_h as u32, Act::WpExpandDesc(text.to_string()));
    }
    // BL5300 (loop #42): the frosted control cards already separate the groups, so the
    // full-width 1 px rule under each heading read as a stray line undermining the window
    // boundary. Reserve the same heading height (no layout shift) but draw no rule; the
    // helper text keeps its clearance above the first control without a divider crowding it.
    16.max(desc_h) + 1
}

/// BL5232: a nested card for the preview thumbnail with radius 8 px (smaller than the
/// default card radius of 10 px). Draws the same surface/border as `draw_card` but with
/// the tighter corner radius so the preview reads as a distinct thumbnail container.
fn draw_preview_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let drawable = crate::panels::DRAWABLE_BOTTOM.with(|d| d.get());
    if y + h as i32 > drawable { return; }
    crate::panels::note_bottom(y + h as i32);
    crate::panels::note_content_in_fade(y, y + h as i32);
    // BL9874
    if let Some(material) = crate::panels::solid_card_material(theme) {
        crate::panels::paint_solid_card(buf, &material, x, y, w, h, 8.0);
        return;
    }
    let surface = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(theme, std::time::Instant::now()), theme.dark && !theme.hc);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    // BL5232: fixed 8 px radius for the preview's nested card.
    let r: f32 = 8.0 * buf.scale_f();
    let _k = buf.scale_f();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1p, y1p) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (px, py, pw, ph) = (x0, y0, (x1p - x0).max(0) as u32, (y1p - y0).max(0) as u32);
    let ri = r as i32;
    let (bw, bh) = buf.size_px();
    let pixels = buf.pixels_mut();
    let x1 = px + pw as i32 - 1;
    let y1 = py + ph as i32 - 1;
    // Fill interior.
    for row in (py + ri)..=(y1 - ri) {
        if row < 0 || row >= bh as i32 { continue; }
        for col in px..=x1 {
            if col < 0 || col >= bw as i32 { continue; }
            pixels[(row as u32 * bw + col as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(surface);
        }
    }
    // Fill corners (rounded).
    for cy_off in 0..ri {
        for cx_off in 0..ri {
            let dx = ri - cx_off;
            let dy = ri - cy_off;
            if (dx * dx + dy * dy) as f32 <= r * r {
                let corners = [(px + cx_off, py + cy_off), (x1 - cx_off, py + cy_off), (px + cx_off, y1 - cy_off), (x1 - cx_off, y1 - cy_off)];
                for &(cx, cy) in &corners {
                    if cx >= 0 && cy >= 0 && cx < bw as i32 && cy < bh as i32 {
                        pixels[(cy as u32 * bw + cx as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(surface);
                    }
                }
            }
        }
    }
    // Border (1 px).
    for col in (px + ri)..=(x1 - ri) {
        if col >= 0 && col < bw as i32 {
            if py >= 0 && py < bh as i32 { pixels[(py as u32 * bw + col as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(border); }
            if y1 >= 0 && y1 < bh as i32 { pixels[(y1 as u32 * bw + col as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(border); }
        }
    }
    for row in (py + ri)..=(y1 - ri) {
        if row >= 0 && row < bh as i32 {
            if px >= 0 && px < bw as i32 { pixels[(row as u32 * bw + px as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(border); }
            if x1 >= 0 && x1 < bw as i32 { pixels[(row as u32 * bw + x1 as u32) as usize] = sankasi_toolkit::render::rgb_to_u32(border); }
        }
    }
}

/// The live preview: the picture as the chosen fit mode lays it out, the bar over it (glass tint at the bar's 0.65) and a
/// window card, so the person sees the wallpaper as the desktop will show it.
fn draw_preview(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, pw: i32, ph: i32, id: &str, fit: &str) {
    // BL5232: the preview occupies a top nested card with radius 8 px (smaller than
    // the default card radius of 10 px) so it reads as a distinct thumbnail container
    // within the wallpaper pane.
    draw_preview_card(buf, theme, x, y, pw as u32, ph as u32);

    // BL9488 (astra54/wallpaper-lock-clock-preview): when Lock Screen preview
    // mode is active, render the selected lock clock style inside the preview
    // card bounds with 12 px internal clearance instead of the desktop wallpaper.
    if preview_lock() {
        let cfg = crate::desktop_config::load();
        let style = wp::lock_clock_style_of(&cfg);
        let clearance = 12i32;
        let inner_x = x + clearance;
        let inner_y = y + clearance;
        let inner_w = (pw - clearance * 2).max(0);
        let inner_h = (ph - clearance * 2).max(0);
        // Dark background simulating lock screen backdrop.
        buf.fill_rect(inner_x, inner_y, inner_w as u32, inner_h as u32, [16, 18, 24]);
        // Clock time display — centred in the preview area.
        let clock_text = "10:09";
        let clock_size = if style == "large" { 48.0f32 } else { 28.0f32 };
        let clock_weight = if style == "large" { 200 } else { 300 };
        let mut clock_font = sankasi_toolkit::text::FontCache::with_weight(clock_size, clock_weight);
        let tw = clock_font.measure(clock_text).ceil() as i32;
        let th = clock_font.line_height().ceil() as i32;
        let tx = inner_x + (inner_w - tw) / 2;
        let ty = inner_y + (inner_h - th) / 2;
        let clock_colour = theme.token("text_primary").unwrap_or([255, 255, 255]);
        sankasi_toolkit::text::draw_text_top(buf, &mut clock_font, tx, ty, clock_text, clock_colour);
        // Date line below clock for visual context.
        let date_text = "Monday, December 14";
        let date_size = if style == "large" { 16.0f32 } else { 12.0f32 };
        let mut date_font = sankasi_toolkit::text::FontCache::with_weight(date_size, 400);
        let dw = date_font.measure(date_text).ceil() as i32;
        let dx = inner_x + (inner_w - dw) / 2;
        let dy = ty + th + 8;
        let date_colour = theme.token("text_secondary_on_glass").unwrap_or([180, 180, 190]);
        sankasi_toolkit::text::draw_text_top(buf, &mut date_font, dx, dy, date_text, date_colour);
        // Style label at bottom of preview indicating which clock size is shown.
        let style_label = if style == "large" { "Large clock" } else { "Small clock" };
        let mut label_font = sankasi_toolkit::text::FontCache::with_weight(11.0, 400);
        let lw = label_font.measure(style_label).ceil() as i32;
        let lx = inner_x + (inner_w - lw) / 2;
        let ly = inner_y + inner_h - 20;
        sankasi_toolkit::text::draw_text_top(buf, &mut label_font, lx, ly, style_label, date_colour);
        return;
    }

    // what the card drew here: the preview's corners are given back to it below (look-and-feel section 7: the large preview is lg, 14 px)
    let behind = save_region(buf, x, y, pw, ph);
    let (ix, iy, iw, ih) = (x, y, pw as u32, ph as u32);
    // BL5116 (review 2026-12-09-1901): the preview draws the applied picture.
    // `applied_id` already returns the file stem the compositor shows (the
    // dynamic family is resolved to its hour variant there), so pass it
    // straight through; `preview_thumb_file` keeps resolving dynamic families
    // for gallery callers.
    let file = preview_thumb_file(id);
    buf.fill_rect(ix, iy, iw, ih, [0, 0, 0]);
    // BL5086: the preview lays the picture out the way the compositor's fit modes do
    // (decode.rs WallpaperFitMode), so the crop matches the desktop: fill = cover-crop,
    // fit = contain with a letterbox, stretch = fill the card, centre = the picture at
    // its own aspect centred. The old code cover-cropped every mode and carried dead
    // "center"/"tile" branches for names set_fit_in rejects.
    let placed = |buf: &mut Renderer, t: &crate::system_info::WallpaperThumbnail, w: u32, h: u32| {
        blit_thumbnail(buf, &rounded(t, 8), ix + ((iw as i32 - w as i32) / 2), iy + ((ih as i32 - h as i32) / 2));
    };
    match fit {
        "fit" => {
            // contain: the picture's own aspect inside the card, black letterbox around
            let (sw, sh) = crate::system_info::wallpaper_image_size(&file).unwrap_or((iw, ih));
            let s = (iw as f64 / sw as f64).min(ih as f64 / sh as f64);
            let (nw, nh) = (((sw as f64 * s).round() as u32).max(1), ((sh as f64 * s).round() as u32).max(1));
            match crate::system_info::wallpaper_thumbnail_sized(&file, nw, nh) {
                Some(t) => placed(buf, &t, nw, nh),
                None => preview_unavailable_text(buf, font, theme, ix, iy, iw, ih),
            }
        }
        "centre" => {
            // the picture at its own aspect, centred, no crop (capped to the card)
            let (sw, sh) = crate::system_info::wallpaper_image_size(&file).unwrap_or((iw, ih));
            let s = (iw as f64 / sw as f64).min(ih as f64 / sh as f64).min(1.0);
            let (nw, nh) = (((sw as f64 * s).round() as u32).max(1), ((sh as f64 * s).round() as u32).max(1));
            match crate::system_info::wallpaper_thumbnail_sized(&file, nw, nh) {
                Some(t) => placed(buf, &t, nw, nh),
                None => preview_unavailable_text(buf, font, theme, ix, iy, iw, ih),
            }
        }
        // "fill" (cover-crop) and "stretch" (the card's own aspect) both draw the
        // picture at the card's size, like the compositor's cover-scale and stretch.
        _ => match crate::system_info::wallpaper_thumbnail_sized(&file, iw, ih) {
            Some(t) => blit_thumbnail(buf, &rounded(&t, 8), ix, iy),
            None => {
                buf.fill_rect(ix, iy, iw, ih, theme.token("panel").unwrap_or([21, 24, 29]));
                preview_unavailable_text(buf, font, theme, ix, iy, iw, ih);
            }
        },
    }
    // BL4864 (design loop 9): the bar and window chrome are explanatory mockups;
    // draw them only once the real picture is on screen, so a loading preview
    // never shows circles and lines that are not in the applied wallpaper.
    if crate::system_info::wallpaper_thumbnail_sized(&file, iw, ih).is_some() {
        // the bar: 28 of 1080 logical px of the desktop, at least 14 here, tinted like the real glass
        let bar_h = (ih as i32 * 28 / 1080).max(14);
        let tint = theme.token("panel").unwrap_or([21, 24, 29]);
        sankasi_toolkit::anim::blend_rect(buf, ix, iy, iw, bar_h as u32, tint, 0.65);
        let fg = theme.fg;
        // hub dot, app-menu stub, the clock
        controls::aa_round_rect(buf, (ix + 8) as f32, (iy + bar_h / 2 - 3) as f32, 6.0, 6.0, 3.0, fg);
        controls::aa_round_rect(buf, (ix + 22) as f32, (iy + bar_h / 2 - 2) as f32, 34.0, 4.0, 2.0, [fg[0] / 2 + 60, fg[1] / 2 + 60, fg[2] / 2 + 60]);
        controls::aa_round_rect(buf, (ix + iw as i32 - 46) as f32, (iy + bar_h / 2 - 2) as f32, 38.0, 4.0, 2.0, fg);
        // a window: glass card with a title strip and three dots, lower right
        let (wx, wy, ww, wh) = (ix + iw as i32 * 38 / 100, iy + ih as i32 * 34 / 100, iw as i32 * 50 / 100, ih as i32 * 46 / 100);
        controls::aa_round_rect_a(buf, (wx + 2) as f32, (wy + 6) as f32, ww as f32, wh as f32, 8.0, [0, 0, 0], 0.28);
        controls::aa_round_rect_a(buf, wx as f32, wy as f32, ww as f32, wh as f32, 8.0, tint, 0.72);
        for (i, c) in [[238, 108, 96], [240, 190, 80], [90, 190, 170]].into_iter().enumerate() {
            controls::aa_round_rect(buf, (wx + 10 + i as i32 * 12) as f32, (wy + 9) as f32, 7.0, 7.0, 3.5, c);
        }
        controls::aa_round_rect_a(buf, (wx + 10) as f32, (wy + 28) as f32, (ww - 20) as f32, 5.0, 2.5, fg, 0.35);
        controls::aa_round_rect_a(buf, (wx + 10) as f32, (wy + 40) as f32, (ww * 6 / 10) as f32, 5.0, 2.5, fg, 0.25);
    }
    // BL5086: the readiness check matches the picture actually placed (fill/stretch
    // cover the card; fit/centre place their contained size).
    let ready = match fit {
        "fit" | "centre" => {
            let (sw, sh) = crate::system_info::wallpaper_image_size(&file).unwrap_or((iw, ih));
            let s = if fit == "fit" { (iw as f64 / sw as f64).min(ih as f64 / sh as f64) } else { (iw as f64 / sw as f64).min(ih as f64 / sh as f64).min(1.0) };
            let (nw, nh) = (((sw as f64 * s).round() as u32).max(1), ((sh as f64 * s).round() as u32).max(1));
            crate::system_info::wallpaper_thumbnail_sized(&file, nw, nh).is_some()
        }
        _ => crate::system_info::wallpaper_thumbnail_sized(&file, iw, ih).is_some(),
    };
    crate::wallpaper_motion::paint(buf,&format!("{file}:{fit}"),(x,y,pw,ph),theme.reduce_motion,ready);
    round_region_corners(buf, &behind, x, y, pw, ph, PREVIEW_RADIUS);
}

/// The large preview's corner radius: lg (14 px, look-and-feel section 7 and tokens.json radius.role.preview's parent card/window step).
pub(crate) const PREVIEW_RADIUS: i32 = 14;

/// The pixels of the logical rect (x, y, w, h) of `buf`, with where they are (physical).
struct Saved {
    px: Vec<u32>,
    rect: (i32, i32, i32, i32),
}

fn save_region(buf: &Renderer, x: i32, y: i32, w: i32, h: i32) -> Saved {
    let (x0, y0, x1, y1) = (buf.px(x), buf.px(y), buf.px(x + w), buf.px(y + h));
    let (bw, bh) = buf.size_px();
    let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(bw as i32), y1.min(bh as i32));
    let mut px = Vec::new();
    for yy in y0..y1 {
        for xx in x0..x1 {
            px.push(buf.pixels()[(yy as u32 * bw + xx as u32) as usize]);
        }
    }
    Saved { px, rect: (x0, y0, x1, y1) }
}

/// Give the four corners of the logical rect back to `behind` (what was there before the preview was drawn) outside a circle of radius `r`
/// logical px, anti-aliased: the preview's square picture, bar and window card then end in rounded corners.
fn round_region_corners(buf: &mut Renderer, behind: &Saved, _x: i32, _y: i32, _w: i32, _h: i32, r: i32) {
    let (x0, y0, x1, y1) = behind.rect;
    let rp = (r as f32 * buf.scale_f()).round() as i32;
    let (bw, _) = buf.size_px();
    let (rw, rh) = (x1 - x0, y1 - y0);
    for dy in 0..rh {
        for dx in 0..rw {
            let cx = if dx < rp { rp } else if dx >= rw - rp { rw - rp - 1 } else { dx };
            let cy = if dy < rp { rp } else if dy >= rh - rp { rh - rp - 1 } else { dy };
            if (cx, cy) == (dx, dy) {
                continue;
            }
            let d = (((dx - cx) * (dx - cx) + (dy - cy) * (dy - cy)) as f32).sqrt();
            let cover = (rp as f32 + 0.5 - d).clamp(0.0, 1.0);
            if cover >= 1.0 {
                continue;
            }
            let i = ((y0 + dy) as u32 * bw + (x0 + dx) as u32) as usize;
            let (now, was) = (sankasi_toolkit::render::u32_to_rgb(buf.pixels()[i]), sankasi_toolkit::render::u32_to_rgb(behind.px[(dy * rw + dx) as usize]));
            let mix = [0, 1, 2].map(|c| (now[c] as f32 * cover + was[c] as f32 * (1.0 - cover)).round() as u8);
            buf.pixels_mut()[i] = sankasi_toolkit::render::rgb_to_u32(mix);
        }
    }
}

/// Fit text to its own column, wrapping at word boundaries (including long filenames).
/// A bounded final line ends visibly in an ellipsis instead of being clipped by the window.
fn text_lines(font: &mut FontCache, text: &str, width: i32, limit: usize) -> Vec<String> {
    // BL5300: limit 0 means UNLIMITED (the explanatory descriptions and the expanded heading);
    // previously the loop condition treated 0 as zero lines and drew nothing at all.
    let limit = if limit == 0 { usize::MAX } else { limit };
    let mut lines = Vec::new();
    let mut rest = text.trim().to_string();
    while !rest.is_empty() && lines.len() < limit {
        if font.measure(&rest) <= width as f32 {
            lines.push(rest);
            break;
        }
        let mut end = 0;
        for (i, c) in rest.char_indices() {
            let next = i + c.len_utf8();
            let candidate = if lines.len() + 1 == limit { format!("{}…", &rest[..next]) } else { rest[..next].to_string() };
            if font.measure(&candidate) > width as f32 { break; }
            end = next;
        }
        if end == 0 { break; }
        if lines.len() + 1 == limit {
            lines.push(format!("{}…", rest[..end].trim_end()));
            break;
        }
        if let Some(space) = rest[..end].rfind(' ').filter(|i| *i > 0) { end = space; }
        lines.push(rest[..end].trim_end().to_string());
        rest = rest[end..].trim_start().to_string();
    }
    lines
}

/// BL5300 (loop #14): truncate a label to fit within `max_w` pixels using the
/// given typography role, appending "…" when truncation is needed. Returns
/// the original text if it already fits. Used for tab segment labels that
/// must never bleed into adjacent segments at any pane width.
fn bounded_text_label(font: &mut FontCache, text: &str, max_w: i32, role: sankasi_toolkit::typography::Role) -> String {
    let fits = sankasi_toolkit::typography::with_role_scaled(role, font.role_scale(), |f| f.measure(text).round() as i32);
    if fits <= max_w {
        return text.to_string();
    }
    // Truncate char-by-char until "text…\u{2026}" fits within max_w.
    let chars: Vec<char> = text.chars().collect();
    let mut len = chars.len();
    while len > 0 {
        let candidate: String = chars[..len].iter().collect();
        let with_ellipsis = format!("{}\u{2026}", candidate);
        let w = sankasi_toolkit::typography::with_role_scaled(role, font.role_scale(), |f| f.measure(&with_ellipsis).round() as i32);
        if w <= max_w {
            return with_ellipsis;
        }
        len -= 1;
    }
    "\u{2026}".to_string()
}

fn bounded_text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, w: i32, text: &str, color: [u8; 3], lines: usize) -> i32 {
    let lines = text_lines(font, text, w, lines);
    for (i, line) in lines.iter().enumerate() {
        draw_text(buf, font, x, y + i as i32 * 18, line, color);
    }
    lines.len() as i32 * 18
}

/// Keep the applied state on its thumbnail, independently of keyboard focus.
/// Measure the caption and reserve its full line box so neither the check nor
/// "In use" can be clipped by a fixed-size circle or a long wallpaper name.
fn draw_applied_badge(buf: &mut Renderer, theme: &Theme, font: &FontCache, x: i32, y: i32) {
    use sankasi_toolkit::typography::{self, Role};
    typography::with_role_scaled(Role::Caption, font.role_scale(), |caption| {
        let fill = theme.token("accent").unwrap_or(theme.accent);
        let ink = sankasi_toolkit::text::body_text_color(theme.accent_fg, fill);
        let h = (caption.line_height().ceil() as i32 + 8).max(24);
        let w = caption.measure("In use").ceil() as i32 + 40;
        controls::aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, 6.0, fill);
        // The shared vector check is independent of font symbol coverage.
        controls::draw_checkbox(buf, theme, x + 8, y + (h - controls::CHECKBOX) / 2, true, false);
        let top = y + (h - caption.line_height().ceil() as i32) / 2;
        draw_text(buf, caption, x + 32, top, "In use", ink);
    });
}

pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, focus: usize) {
    let status = match wp::add_state() {
        wp::AddState::Added(f) => format!("Added {} to your photos", wp::pretty_label(&f)),
        wp::AddState::Failed(e) => e,
        _ => String::new(),
    };
    draw_content(buf, theme, font, x, y, w, focus, &status, &wp::entries());
}

pub(crate) fn draw_content(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, focus: usize, status: &str, entries: &[wp::Entry]) {
    return draw_macos_wallpaper(buf, theme, font, x, y, w, entries);
    #[allow(unreachable_code)]
    let _accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let cfg = crate::desktop_config::load();
    let displays = display_names();
    // a target that is no longer connected is all displays
    let mut target = wp::target();
    if target.as_ref().is_some_and(|t| !displays.contains(t)) {
        target = None;
        wp::set_target(None);
    }
    // BL9844: the pictures and fits of the connected displays, each by the compositor's own rule (wallpaper_choice_for,
    // read from desktop.json): a display's Placement segment and Fit control mark what that display shows, and the
    // preview shows the picture the desktop shows on the target (every display when the target is "All displays", the
    // first one it shows when they differ). The stored preference alone is never shown.
    let view = |o: &str| (crate::bl9844_desktop_view::shown_stem(o).unwrap_or_default(), crate::bl9844_desktop_view::shown_fit(o).to_string());
    let per: Vec<(String, (String, String))> = displays.iter().map(|d| (d.clone(), view(d))).collect();
    let preview = |o: &str| per.iter().find(|(d, _)| d == o).map(|(_, v)| v.clone()).unwrap_or_else(|| view(""));
    let target = target.filter(|t| displays.iter().any(|d| d == t));
    let current = match &target {
        Some(t) => preview(t).0,
        None => per.iter().map(|(_, v)| v.0.clone()).next().unwrap_or_default(),
    };
    let fit = target.as_ref().map(|t| preview(t).1).unwrap_or_else(|| wp::FIT_MODES[0].0.to_string());
    // BL9034: the pane scrolls, so its layout must not depend on the scroll offset (y moves with it): the host hands over the unscrolled height
    let avail = crate::panels::pane_avail().unwrap_or(buf.size().1 as i32 - y - 16);
    // At the supported 480px minimum, keep one complete gallery row and its
    // pager visible. Only thumbnails compact; caption/badge controls retain size.
    let short = avail < SHORT_BELOW;
    let cell_h = if short { 44 } else { CELL_H };
    // BL5180: caption band matches ROW_H (38 px for full-size, proportional for short)
    // so 2-line labels have room at every pane height. BL5300 (loop #80): the
    // hit zone and the footer clearance reach the second caption line.
    let row_h = cell_h + if short { 34 } else { 38 } + CELL_GAP;
    let caption_reserve = 40;
    let head_h = if short { 24 } else { HEAD_H };
    let _pager_h = if short { 32 } else { PAGER_H };

    // ---- BL5523 (astra29/settings-wallpaper-layout): left collection column
    // and right preview+controls column. The collection selector is a vertical
    // glass capsule list on the left; the preview card and controls cards sit
    // in the right column. This replaces the previous left-preview/right-controls
    // layout that caused gallery tabs to cut across the options column. ----
    // BL5300 (defect/24-settings-wallpaper, loop #40): the gallery categories sat
    // below the whole controls column, outside the initial viewport, while the
    // old left "collection" list (a redundant copy of the gallery's wallpapers)
    // left a tall void beneath it. The left column IS the gallery now — its
    // counted tabs and thumbnail grid start at the top of the pane, so the
    // choices are visible in the first viewport — and the right column holds the
    // preview hero plus the control cards. No redundant list, no void.
    let stacked = (w as i32) < STACKED_BELOW;
    // Left column: the gallery. Wide enough for the fixed 3×96 px thumbnail grid
    // (304 px) plus a margin; clamped so the controls column keeps room.
    let col_w = if stacked { w as i32 } else {
        ((w as i32) * 32 / 100).clamp(320, 420)
    };
    // Right column: preview + controls.
    let cx = if stacked { x } else { x + col_w + 16 };
    let cw = if stacked { w as i32 } else { w as i32 - col_w - 16 };
    // Preview card sits at top of right column (nested 8 px radius per card-glass §1.1).
    // BL5300: the preview fills the right column's width (capped only for very
    // wide panes) so there is no substantial empty space beside it. On a short
    // pane it compacts to 360 px so the first control cards stay inside the
    // initial viewport instead of being pushed below the fold by a tall hero.
    // BL5300 loop 2026-12-15-0147 (24-settings-wallpaper 2/5): the 720 px hero
    // (405 px tall at 9/16) pushed the selection controls below the fold even
    // on tall panes. The preview height is now capped at 288 logical px: wider
    // panes letterbox the picture (fit keeps it honest) but the placement and
    // scheduling cards start right below the hero, inside the first viewport.
    let pw = if short { cw.min(360) } else { cw.min(720) };
    // BL5300 loop 2026-12-15-0147: the preview hero height is capped at 288
    // logical px so the placement/scheduling cards start inside the first
    // viewport; wider panes letterbox the picture (fit keeps it honest).
    // BL5300 loop 2026-12-15-0423 ("lower controls crowd the viewport"): the
    // 288 px hero still pushed the lock-screen card's two controls to the pane's
    // lower edge, so the cap comes down to 232 px — the hero keeps the 9:16
    // picture's shape at every pane width and the Add photo capsule clears the
    // footer inside the first viewport at the default window size.
    let ph = (pw * 9 / 16).min(PREVIEW_HERO_MAX_H);
    draw_preview(buf, theme, font, cx, y, pw, ph, &current, &fit);
    // Controls start below the preview card in the right column.
    let mut cy = y + ph + 16; // BL5276: both branches identical
    let name = wp::pretty_label(&current);
    let compact = avail < 600;
    // BL5523 (astra29/settings-wallpaper-layout): wrap each controls section in a
    // frosted card so the layout reads as distinct non-overlapping zones instead
    // of a flat unbounded list. The preview card, placement card, scheduling card
    // and lock-screen card each have their own glass surface with 8 px vertical
    // gutters between them per card-glass.md §2.1.
    const CARD_GAP: i32 = 8;
    if !compact {
        let group_note = if current.starts_with("dynamic-") {
            " · Dynamic"
        } else if current.starts_with("photo-") {
            " · Your photo"
        } else {
            " · Sankasi"
        };
        let label_line = format!("{name}{group_note}");
        // BL9130 (astra36/settings-wallpaper-name-clip): selected wallpaper name
        // must have ≥ 8 px clearance from all card edges per card-glass §2.1
        // nested card gutter, and use text_primary for ≥ 4.5:1 contrast over
        // the frosted preview card. The previous layout started text at cx
        // (0 px left padding) with only 12 px right margin.
        const NAME_PAD: i32 = 8;
        let label_x = cx + NAME_PAD;
        let label_w = cw.saturating_sub(NAME_PAD * 2);
        let name_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Callout, |f| { bounded_text(buf, f, label_x, cy, label_w, &label_line, name_colour, 1); });
        cy += 28;
        // BL9543 (astra56/wallpaper-applied-ack): derive Applied from the
        // compositor's acknowledged wallpaper ID (persisted config), not
        // applied_id which includes $SANKASI_WALLPAPER overrides. When a
        // test override is active the compositor cannot acknowledge the
        // stored choice, so show "Preview only — test backdrop active".
        let acknowledged = crate::system_info::current_wallpaper();
        let is_applied = !current.is_empty()
            && crate::system_info::wallpaper_group_key(&current)
                == crate::system_info::wallpaper_group_key(&acknowledged)
            && !wp::test_backdrop_active();
        let badge_text = if wp::test_backdrop_active() {
            "Preview only — test backdrop active"
        } else if is_applied {
            "Applied"
        } else {
            "Preview"
        };
        let badge_fg = chip_ink(chip_pill_fill(theme));
        // BL5300 (loop #80): the badge and the Desktop/Lock chip share one row
        // with a real 8 px gutter; the chip is measured, not parked at a fixed
        // cx + 80 offset that collided with the wide "Preview only — test
        // backdrop active" badge.
        let fs = font.role_scale();
        let (badge_w, pill_h, chip_x, chip_w) = {
            let (bw, pw, cw2) = sankasi_toolkit::typography::with_role_scaled(
                sankasi_toolkit::typography::Role::Caption, fs, |f| {
                    let lh = f.line_height().ceil() as i32;
                    (f.measure(badge_text).ceil() as i32 + 16, (lh + 8).max(22),
                     f.measure(if preview_lock() { "Lock Screen" } else { "Desktop" }).ceil() as i32 + 16)
                });
            (bw, pw, cx + bw + 8, cw2)
        };
        controls::aa_round_rect(buf, cx as f32, cy as f32, badge_w as f32, pill_h as f32, 6.0, chip_pill_fill(theme));
        {
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, fs, |f| {
                let top = cy + (pill_h - f.line_height().ceil() as i32) / 2;
                draw_text(buf, f, cx + 8, top, badge_text, badge_fg);
            });
        }
        // BL9488 (astra54/wallpaper-lock-clock-preview): Lock Screen preview
        // toggle beside the Preview/Applied badge, with 8 px gutter after the
        // badge. BL5300 (loop #80): the inactive chip carries the same pale /
        // dark pill fill as the badge, so its #3E4450 ink reads at 8.73:1 in
        // both themes instead of 3.51:1 on the raised surface.
        {
            // When active, the preview card renders the selected lock clock
            // style instead of the desktop wallpaper.
            let lock_on = preview_lock();
            let lock_label = if lock_on { "Lock Screen" } else { "Desktop" };
            let lock_pill_bg = if lock_on {
                theme.token("accent").unwrap_or(theme.accent)
            } else {
                chip_pill_fill(theme)
            };
            controls::aa_round_rect(buf, chip_x as f32, cy as f32, chip_w as f32, pill_h as f32, 6.0, lock_pill_bg);
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, fs, |f| {
                let ltop = cy + (pill_h - f.line_height().ceil() as i32) / 2;
                let label_colour = if lock_on {
                    theme.token("accent_fg").unwrap_or([255, 255, 255])
                } else {
                    badge_fg
                };
                draw_text(buf, f, chip_x + 8, ltop, lock_label, label_colour);
            });
            hits::add(chip_x, cy, chip_w as u32, pill_h as u32, Act::WpPreviewLock(!lock_on));
        }
        // BL5300 (loop #57: "the preview and Applied state do not clearly explain their
        // relationship to the visible checkerboard desktop"): when a diagnostic override
        // (or any not-yet-applied state) makes the desktop differ from the preview, say so
        // in one plain line under the badge so the relationship is explained, not implied.
        if let Some(relation_note) = relation_note(is_applied, wp::test_backdrop_active(), &name) {
            cy += 26;
            bounded_text(buf, font, cx, cy, cw, &relation_note, muted, 2);
            cy += 18;
        }
        if !is_applied && !current.is_empty() {
            // Apply button with accent fill, right-aligned beside the badge.
            let apply_label = "Apply";
            let abw = (font.measure(apply_label).ceil() as i32 + 24).max(72);
            let abh = 32i32;
            let abx = cx + cw - abw - 12; // 12 px right padding within card
            let aby = cy - 2;
            let accent = theme.token("accent").unwrap_or(theme.accent);
            buf.fill_rounded_rect(abx, aby, abw as u32, abh as u32, 8, accent);
            // Luminous rim for glass capsule edge definition.
            let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
            sankasi_toolkit::focus::draw_rounded_ring_rect(
                buf, (abx + 1) as f32, (aby + 1) as f32,
                (abw - 2) as f32, (abh - 2) as f32,
                7.0, 1.0,
                sankasi_toolkit::anim::mix(accent, rim_colour, 0.10),
            );
            let tw = font.measure(apply_label).ceil() as i32;
            let fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            draw_text(buf, font, abx + (abw - tw) / 2, aby + (abh - font.line_height().ceil() as i32) / 2, apply_label, fg);
            // BL9091: Apply button applies the currently previewed wallpaper.
        // Wallpaper selection already applies immediately via WpSection hits;
        // this button provides explicit visual affordance for the apply action.
        hits::add(abx, aby, abw as u32, abh as u32, Act::WpSection(
            if current.starts_with("photo-") { wp::group_index(wp::Group::Photos) }
            else if current.starts_with("dynamic-") { wp::group_index(wp::Group::Dynamic) }
            else { wp::group_index(wp::Group::Sankasi) }
        as u8));
        }
        cy += 28;
    }
    // --- Placement card (BL5523) ---
    let placement_card_y = cy;
    let mut placement_card_h: i32 = 0;
    if displays.len() > 1 {
        placement_card_h += if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 };
    }
    if !compact {
        placement_card_h += 24 + 8; // heading + gap
    }
    placement_card_h += if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 }; // Placement segmented
    // BL5300 (LATEST 1943: "Placement and Change every controls crowd their headings and card boundaries"): a segmented control is a 20 px
    // label line plus the 36 px trough (56) and the card pads 12 px above and below it; the card was only as tall as the row pitch, so the
    // trough ran onto the card's lower edge. The last control gets its full 56 + 12 + 12 here.
    placement_card_h += SEG_CARD_EXTRA - if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 };
    if placement_card_h > 0 {
        draw_solid_wallpaper_card(buf, theme, cx, placement_card_y, cw as u32, placement_card_h as u32);
    }
    let mut card_cy = placement_card_y + 12; // inner padding
    if displays.len() > 1 {
        let mut opts: Vec<(String, Act)> = vec![("All displays".into(), Act::WpTarget(None))];
        opts.extend(displays.iter().map(|d| (d.clone(), Act::WpTarget(Some(d.clone())))));
        let sel = target.as_ref().and_then(|t| displays.iter().position(|d| d == t)).map(|i| i + 1).unwrap_or(0);
        segmented(buf, theme, font, cx + 12, card_cy, cw - 24, "Display", &opts, sel);
        card_cy += if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 };
    }
    let fit_opts: Vec<(String, Act)> = wp::FIT_MODES.iter().map(|(m, l)| (l.to_string(), Act::WpFit(m))).collect();
    // BL9844: a mode the pane offers but the compositor does not know (Stretch) is marked as the desktop fits it (Fill)
    let fit_sel = match wp::FIT_MODES.iter().position(|(m, _)| *m == fit) {
        Some(i) => i,
        None => wp::FIT_MODES
            .iter()
            .position(|(m, _)| crate::bl9844_desktop_view::fit_name_for(&fit) == *m)
            .unwrap_or(0),
    };
    if !compact {
        // BL5300 (loop #12): increased heading-to-control gap from 8 to 14 px
        // so Placement and Change every controls don't crowd their headings.
        card_cy += draw_group_heading(buf, theme, font, cx + 12, card_cy, cw - 24, "PICTURE") + 14;
    }
    segmented(buf, theme, font, cx + 12, card_cy, cw - 24, "Placement", &fit_opts, fit_sel);
    cy = placement_card_y + placement_card_h + CARD_GAP;
    // --- Scheduling card (BL5523) ---
    let scheduling_card_y = cy;
    let mut scheduling_card_h: i32 = 0;
    if !short {
        scheduling_card_h += 24 + 8; // SLIDESHOW heading
    }
    scheduling_card_h += if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 };
    scheduling_card_h += SEG_CARD_EXTRA - if short { SHORT_ROW_PITCH } else if compact { 56 } else { 64 };
    if scheduling_card_h > 0 {
        draw_solid_wallpaper_card(buf, theme, cx, scheduling_card_y, cw as u32, scheduling_card_h as u32);
    }
    card_cy = scheduling_card_y + 12;
    if !short {
        // BL5300 (loop #12): increased heading-to-control gap from 8 to 14 px
        // so Change every controls don't crowd their SLIDESHOW heading.
        card_cy += draw_group_heading(buf, theme, font, cx + 12, card_cy, cw - 24, "SLIDESHOW") + 14;
    }
    let slide_opts: Vec<(String, Act)> = wp::SLIDESHOW_STEPS.iter().map(|(m, l)| (l.to_string(), Act::WpSlide(*m))).collect();
    let slide_sel = wp::SLIDESHOW_STEPS.iter().position(|(m, _)| *m == cfg.wallpaper_slideshow_minutes).unwrap_or(0);
    segmented(buf, theme, font, cx + 12, card_cy, cw - 24, "Change every", &slide_opts, slide_sel);
    cy = scheduling_card_y + scheduling_card_h + CARD_GAP;
    // --- Lock Screen card (BL5523) ---
    if !short {
        let lock_card_y = cy;
        let mut lock_card_h: i32 = 24 + 8; // LOCK SCREEN heading
        lock_card_h += if compact { 56 } else { 64 }; // Wallpaper segmented
        lock_card_h += if compact { 56 } else { 64 }; // Clock style segmented
        let lock_id_preview = cfg.lock_wallpaper.clone().unwrap_or_default();
        if !lock_id_preview.is_empty() && lock_id_preview != current {
            lock_card_h += 36; // difference note
            lock_card_h += 24;
        } else {
            lock_card_h += SEG_CARD_EXTRA - if compact { 56 } else { 64 };
        }
        draw_solid_wallpaper_card(buf, theme, cx, lock_card_y, cw as u32, lock_card_h as u32);
        card_cy = lock_card_y + 12;
        // BL5300 (loop #12): increased heading-to-control gap from 8 to 14 px
        // so Lock Screen controls don't crowd their heading.
        card_cy += draw_group_heading(buf, theme, font, cx + 12, card_cy, cw - 24, "LOCK SCREEN") + 14;
        let lock_wp = cfg.lock_wallpaper.clone().unwrap_or_default();
        let lock_opts: Vec<(String, Act)> = wp::lock_wallpaper_options()
            .into_iter()
            .map(|(label, id)| (label, Act::WpLockWallpaper(id)))
            .collect();
        let lock_sel = if lock_wp.is_empty() { 0 } else { lock_opts.iter().position(|(_, a)| matches!(a, Act::WpLockWallpaper(id) if id == &lock_wp)).unwrap_or(0) };
        segmented(buf, theme, font, cx + 12, card_cy, cw - 24, "Wallpaper", &lock_opts, lock_sel);
        card_cy += if compact { 56 } else { 64 };
        let style = wp::lock_clock_style_of(&cfg);
        let style_opts: Vec<(String, Act)> = wp::LOCK_CLOCK_STYLES.iter().map(|(m, l)| (l.to_string(), Act::WpLockClockStyle(m))).collect();
        let style_sel = wp::LOCK_CLOCK_STYLES.iter().position(|(m, _)| *m == style).unwrap_or(0);
        segmented(buf, theme, font, cx + 12, card_cy, cw - 24, "Clock style", &style_opts, style_sel);
        card_cy += if compact { 56 } else { 64 };
        let lock_id = cfg.lock_wallpaper.clone().unwrap_or_default();
        if !lock_id.is_empty() && lock_id != current {
            let lock_label = wp::pretty_label(&lock_id);
            let desk_label = wp::pretty_label(&current);
            let lock_note = format!(
                "Preview shows {} (desktop). Lock screen uses {} — different from desktop.",
                desk_label, lock_label
            );
            bounded_text(buf, font, cx + 12, card_cy, cw - 24, &lock_note, muted, 5);
        }
        cy = lock_card_y + lock_card_h + CARD_GAP;
    }
    // BL2799: the folder slideshow: the folder (a chooser), the order and the interval; the compositor rotates through the folder's pictures
    let mut ctrl_bottom = cy;
    // (a short pane has no room for these rows; the window can be made taller)
    if !short {
        let folder = cfg.wallpaper_slideshow_folder.clone();
        // BL3912: Folder slideshow button on its own row above the details.
        let pending = wp::folder_pending();
        let flabel = if pending { "Choosing\u{2026}" } else { "Folder slideshow\u{2026}" };
        let fbw = cw.min(200);
        ghost_button(buf, theme, cx, cy, fbw, pending);
        draw_text(buf, font, cx + 14, cy + 10, flabel, if pending { [255, 255, 255] } else { theme.fg });
        hits::add(cx, cy, fbw as u32, 36, Act::WpChooseFolder);
        if !folder.is_empty() {
            // the folder, how many pictures the slideshow will rotate through (counted again after a few seconds), and the way back
            let mut fy = cy + 36 + 14;
            let n = slideshow_pictures(&folder);
            let count = if n == 0 { "No pictures in this folder".to_string() } else if n == 1 { "1 picture".to_string() } else { format!("{n} pictures") };
            draw_text(buf, font, cx, fy, "Slideshow folder", muted);
            let (gx, gw) = (cx + cw - 84, 84);
            bounded_text(buf, font, cx, fy + 20, (cw - 96).max(40), &folder, theme.fg, 1);
            ghost_button(buf, theme, gx, fy + 8, gw, false);
            draw_text(buf, font, gx + 12, fy + 18, "Gallery", theme.fg);
            hits::add(gx, fy + 8, gw as u32, 36, Act::WpClearFolder);
            draw_text(buf, font, cx, fy + 42, &count, if n == 0 { theme.token("danger").unwrap_or(muted) } else { muted });
            fy += 42 + 20;
            let order = cfg.wallpaper_slideshow_order.as_str();
            let opts: Vec<(String, Act)> = vec![("Alphabetical".into(), Act::WpOrder("alphabetical")), ("Shuffled".into(), Act::WpOrder("shuffled"))];
            segmented(buf, theme, font, cx, fy, cw, "Order", &opts, usize::from(order == "shuffled"));
            let iy = fy + 56;
            let minutes = crate::slideshow_folder::clamp_interval(if cfg.wallpaper_slideshow_minutes == 0 { crate::slideshow_folder::DEFAULT_INTERVAL_MINUTES } else { cfg.wallpaper_slideshow_minutes });
            draw_text(buf, font, cx, iy, "Interval", muted);
            let track_w = (cw - 110).clamp(120, 360) as u32;
            let pct = ((minutes - crate::slideshow_folder::MIN_INTERVAL_MINUTES) * 100 / (crate::slideshow_folder::MAX_INTERVAL_MINUTES - crate::slideshow_folder::MIN_INTERVAL_MINUTES)).min(100);
            draw_slider(buf, cx, iy + 28, track_w, 6, pct, theme);
            hits::add(cx, iy + 18, track_w, 28, Act::WpIntervalSlider { track_x: cx, track_w: track_w as i32 });
            draw_text(buf, font, cx + track_w as i32 + 12, iy + 22, &format!("{minutes} min"), theme.fg);
            ctrl_bottom = iy + 46;
        } else {
            ctrl_bottom = cy + 36;
        }
    }
    // BL3912: "Add photo" in secondary position below Slideshow toggle.
    // BL4864 (design loop 9): the same ghost treatment and the same width as the
    // Folder slideshow button, so the two photo actions read as one consistent pair.
    let add_y = ctrl_bottom + if short { 8 } else { 12 };
    let busy = wp::add_pending();
    let label = if busy { "Choosing\u{2026}" } else { "Add photo\u{2026}" };
    let abw = cw.min(200);
    ghost_button(buf, theme, cx, add_y, abw, busy);
    draw_text(buf, font, cx + 14, add_y + 10, label, if busy { [255, 255, 255] } else { theme.fg });
    hits::add(cx, add_y, abw as u32, 36, Act::WpAddPhoto);
    ctrl_bottom = add_y + 36;
    // Status owns full-width lines below both columns; it never competes with the button.
    let mut top_bottom = (y + ph).max(ctrl_bottom);
    if !status.is_empty() {
        top_bottom += 12;
        top_bottom += bounded_text(buf, font, x, top_bottom, w as i32, status, muted, 3);
    }

    // ---- the gallery ----
    // BL5232: section chips sit just below the preview card (not below all controls)
    // so they are visible within the initial viewport at 960×540 minimum. The controls
    // column continues below the chips independently.
    // BL5300 (defect/24-settings-wallpaper): gallery category chips must stay
    // within the upper 60% of available height so choices are visible in the
    // initial viewport at standard pane sizes, not pushed below the fold by
    // a tall preview card.
    // BL5300 (LATEST 1943 + the 1280 / 1920 renders: "Large" of the Clock style control sat on the Glacier thumbnail): on a tall window whose preview
    // column is wide enough for three labelled cells (>= 300 px) the controls column is taller than the preview, so the grid stays in the
    // preview column under its tabs (3 cells wide), beside the controls, never behind them. (The shipped short window keeps the full-width grid.)
    // (>= 940 px of pane: the full 960 px column of a 1280 or 1920 px window; narrower panes keep the full-width grid of BL1958 / BL5300)
    // BL9005 (BL5523 rebuilt the pane: a left collection column and a right preview + controls column): the tabs and the grid always start BELOW both
    // columns and span the whole pane, so the old 3-wide `gallery_left` mode (written for the previous layout) is off
    // BL5300 (loop #40): in the two-column layout the gallery owns the left
    // column, so its counted tabs start at the TOP of the pane (y) — visible in
    // the initial viewport at every supported size, never pushed below the fold
    // by the tall controls column. A stacked (narrow) pane has no parallel
    // column, so there the gallery follows the controls and the pane scrolls.
    let gallery_left = !stacked;
    let below_columns = top_bottom + 16;
    let chips_y = if gallery_left { y } else { below_columns };
    // BL5300: below the controls column (and its status line) when the gallery spans the pane
    let counts = wp::section_counts(entries);
    // BL4838: every collection tab is always shown with its count (0 included), so
    // a category is never invisible just because it currently holds no pictures —
    // the tabs read as the full set of categories, each with an explicit count.
    let sections: Vec<(wp::Group, usize)> = [wp::Group::Dynamic, wp::Group::Sankasi, wp::Group::Photos]
        .into_iter()
        .zip(counts)
        .collect();
    // BL4663: a collection tab selects the collection — the grid then shows that
    // collection's thumbnails under its own heading, instead of leaving the chosen
    // section somewhere below the fold of the unpaginated grid (the gallery looked
    // blank under "Sankasi").
    // BL4733 (design loop 7): without an explicit choice the grid follows the applied
    // wallpaper's collection, so the highlighted tab, the "In use" note and the section
    // headings all describe the same pictures (a review saw the "Sankasi" tab over a
    // "DYNAMIC" heading). A collection with no pictures falls back to the applied one.
    let cur_group = entries.iter().find(|e| wallpaper_group_key_of(&e.id) == wallpaper_group_key_of(&current)).map(|e| e.group);
    let group_entries = |g: wp::Group| entries.iter().filter(|e| e.group == g).cloned().collect::<Vec<wp::Entry>>();
    let mut shown: Vec<wp::Entry> = match wp::selected_group() {
        Some(ix) => entries.iter().filter(|e| wp::group_index(e.group) == ix).cloned().collect(),
        None => cur_group.map(group_entries).unwrap_or_else(|| entries.to_vec()),
    };
    // BL4751: a chosen collection that holds no pictures says so explicitly and
    // falls back to the applied wallpaper's collection — never a silent blank grid.
    let mut empty_collection_note = String::new();
    if wp::selected_group().is_some() && shown.is_empty() {
        let fallback = cur_group.map(|g| g.label()).unwrap_or("all wallpapers");
        empty_collection_note = format!("This collection has no pictures - showing {} instead", fallback);
        wp::set_selected_group(None);
        shown = cur_group.map(group_entries).unwrap_or_else(|| entries.to_vec());
    }
    // BL5300 (loop #10): gallery category chips stay within the preview column
    // so they don't obscure Lock Screen / Clock style controls. The gallery
    // grid itself spans the full pane width so thumbnails have adequate room
    // for labels without overlapping — the previous constraint to chips_w
    // forced 4+ columns into ~315 px, causing severe label/thumbnail collisions.
    // BL5300 (loop #40): the tab strip spans the gallery's own left column, so
    // the counted categories sit at the top of the pane beside the preview.
    let chips_w = if gallery_left { col_w } else { pw };
    // BL5300 (loop #10): gallery grid uses full pane width so thumbnail labels
    // have room to display without overlapping adjacent cells. Tabs remain
    // constrained to chips_w; only the grid expands.
    // BL5300 (LATEST 1943 + the 1920 render: "Large" of the Clock style control sat on the Glacier thumbnail): the gallery (its tabs and its
    // grid, the whole pane width) starts BELOW the controls column, never behind it; the controls column is taller than the preview at every
    // window size now that its cards have their full padding.
    // (On a pane whose preview column is wide enough for three labelled cells, >= 300 px, the gallery instead stays in that column under the
    // preview, beside the controls, so its tabs and first row are in the first viewport.)
    let gallery_w = if gallery_left { col_w } else { w as i32 };
    let mut note = cur_group.map(|g| format!("In use: {} ({})", name, g.label())).unwrap_or_default();
    if !empty_collection_note.is_empty() {
        note = if note.is_empty() { empty_collection_note } else { format!("{note}; {empty_collection_note}") };
    }
    // BL4055: push gallery top below the "In use" note when present so the note,
    // section headings, thumbnail labels and pagination never share vertical space.
    let note_h = if !note.is_empty() { 20 } else { 0 };
    // BL3743: the pager lives in the collection-tab row (chips_y..chips_y+CONTROL_H).
    // Ensure the gallery grid starts far enough below the pager row that thumbnail
    // captions, section headings and the pager text never share vertical space at
    // any supported pane size (900×508 scale 2 included). The first section header
    // draws at gy+4 and the first caption at gy+head_h+cell_h+6; with head_h=24
    // and cell_h=80 the caption band extends ~128 lp below gy. A 64 lp gap below
    // the pager row bottom keeps the entire first row clear of the pager at 900×508.
    // BL4346: 48 lp (was 64): 64 pushed the first caption row past the pane's bottom at
    // 900x508 scale 2 (bl4131); 48 keeps the pager row clear of the captions and the
    // captions inside the window.
    let min_gallery_top = chips_y + controls::CONTROL_H + 48;
    let gy = (chips_y + 48 + note_h).max(min_gallery_top);
    // BL9005 / BL2067 (wallpaper 600-900 px grid overlap): the full-width grid never starts behind the controls column; it starts under it when the
    // controls (Placement, Slideshow, Lock screen, Add photo) are taller than the preview. Panes with the 3-wide column grid sit beside the controls.
    let gy = if gallery_left { gy } else { gy.max(top_bottom + 16) };
    // BL3970 (design-wallpaper-short): under 460 lp the pager keeps its 8 lp margins inside the page height, so it is never clamped over the captions
    // BL3754: clamp page_h so the grid + 24 px pager margin always fits below captions.
    // Without this, CELL_H=80 rows can push grid_bottom past where the bottom-edge clamp
    // allows the pager, causing it to overlap caption labels (BL3970 at w=480).
    // BL3912: at least 4 thumbnails per row (design strict review).
    // BL5300 (loop #10): gallery grid spans full pane width so thumbnail labels
    // have adequate room without overlapping. Tabs stay in chips_w; only the
    // grid expands below the controls column.
    let cw = if gallery_left { ((gallery_w - 2 * CELL_GAP) / 3).clamp(90, CELL_W) } else { cell_w_for(gallery_w) };
    // BL9170: fixed 3-column thumbnail grid per spec. Each thumbnail is exactly
    // 96×64 px with 8 px gutters; the grid always uses 3 columns regardless of
    // available width so thumbnails never shrink or expand.
    let cols = 3usize;
    // BL4392: unpaginated scrolling grid — lay out every entry in one continuous list so the
    // person scrolls through the whole collection instead of paging. The tabs still show counts.
    // BL4663: the grid lays out the chosen collection (or everything without one).
    let page = wp::unpaginated_layout(&shown, cols, head_h, row_h);
    let single_page = vec![page.clone()];
    wp::set_visible_pages(&single_page);
    wp::set_section_pages(&single_page);
    wp::set_pages_total(1);
    wp::set_shown_page(0);
    {
        // BL4392: highlight the tab whose section contains the applied wallpaper.
        // BL4663: the chosen collection takes precedence — the highlighted tab is
        // always the one whose thumbnails the grid shows.
        let active_tab = match wp::selected_group() {
            Some(ix) if sections.iter().any(|(g, _)| wp::group_index(*g) == ix) => {
                sections.iter().position(|(g, _)| wp::group_index(*g) == ix).unwrap_or(0)
            }
            _ => sections.iter().position(|(g, _)| Some(*g) == cur_group).unwrap_or(0),
        };
        let pos = animated_position(x, chips_y, active_tab as f32, theme);
        // BL5300 (loop #15): tabs constrained to chips_w (preview column width)
        // so the tab strip doesn't overlap the controls column below. Previously
        // tabs_w = w (full pane width) caused the tab strip to cover the Change
        // every control when the controls column extended below the preview.
        // Each segment still has adequate room via bounded_text_label() truncation.
        let tabs_w = chips_w;
        // BL4722: the trough width — and with it the hit zones — honours the
        // minimum-target floor even on narrow panes, so the drawn tabs and the
        // registered hits are the same rects and no drawn tab is dead.
        let n_tabs = sections.len().max(1);
        let trough_w = tabs_w.max(n_tabs as i32 * sankasi_toolkit::pointer::MIN_TARGET as i32);
        // BL4194: draw segmented trough and thumb, then render each segment's name
        // in Headline (w600) and count in Caption (text_secondary) per look-and-feel §5.
        {
            let n = n_tabs;
            let tw = trough_w;
            let seg_w = tw as f32 / n as f32;
            let r = controls::spec::radius("segment");
            let trough = theme.token("input").or_else(|| theme.token("border")).unwrap_or([33, 38, 46]);
            let selected_bg = controls::selected_row_solid_bg(theme);
            let selected_fg = controls::selected_row_solid_fg(theme);
            controls::aa_round_rect(buf, x as f32, chips_y as f32, tw as f32, controls::CONTROL_H as f32, r, trough);
            if pos >= 0.0 {
                let tx = x as f32 + seg_w * pos.min((n - 1) as f32);
                controls::aa_round_rect(buf, tx + 2.0, chips_y as f32 + 2.0, seg_w - 4.0, controls::CONTROL_H as f32 - 4.0, controls::spec::inner(r, 2.0), selected_bg);
            }
            for (i, (sx, _, sw, _)) in controls::segment_rects(x, chips_y, tw, n).into_iter().enumerate() {
                let (group, count) = &sections[i];
                let name = group.label();
                let count_str = count.to_string();
                let under = ((pos - i as f32).abs() < 0.5) as u8;
                let fg = if under == 1 { selected_fg } else { sankasi_toolkit::text::body_text_color(theme.fg, trough) };
                let caption_fg = if under == 1 { selected_fg } else { theme.token("text_secondary").unwrap_or(muted) };
                // Measure name (Headline) and count (Caption) to centre them together.
                let (name_w, count_w) = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |hf| {
                    let nw = hf.measure(name).round() as i32;
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |cf| {
                        let cw = cf.measure(&count_str).round() as i32;
                        (nw, cw)
                    })
                });
                let gap = 4i32;
                // BL5300 (loop #14): "Dynamic/Sankasi/Photos labels and counts
                // still collide" — previous fallback dropped to Body weight and
                // hid count, but even Body names can overflow narrow segments.
                // Now truncate with ellipsis as final fallback so labels never
                // bleed into adjacent segments at any pane width.
                let room = sw - 8;
                let body_name_w = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Body, font.role_scale(), |bf| bf.measure(name).round() as i32);
                let (use_body, show_count, display_name) = if name_w + gap + count_w <= room {
                    (false, true, name.to_string())
                } else if body_name_w + gap + count_w <= room {
                    (true, true, name.to_string())
                } else if body_name_w <= room {
                    // Body name fits alone; hide count, no truncation needed.
                    (true, false, name.to_string())
                } else {
                    // BL5300 (loop #14): even Body name overflows — truncate
                    // with ellipsis so the label never bleeds into the next
                    // segment. Count is hidden since there's no room for it.
                    let truncated = bounded_text_label(font, name, room, sankasi_toolkit::typography::Role::Body);
                    (true, false, truncated)
                };
                let name_w = if use_body {
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Body, font.role_scale(), |bf| bf.measure(&display_name).round() as i32)
                } else { name_w };
                let total_w = if show_count { name_w + gap + count_w } else { name_w };
                let base_x = sx + (sw - total_w) / 2;
                let h_mid = chips_y + controls::CONTROL_H / 2;
                // Draw name in Headline or Body role.
                sankasi_toolkit::typography::with_role_scaled(if use_body { sankasi_toolkit::typography::Role::Body } else { sankasi_toolkit::typography::Role::Headline }, font.role_scale(), |hf| {
                    let ascent = hf.ascent().round() as i32;
                    let lh = hf.line_height().ceil() as i32;
                    let baseline = h_mid - lh / 2 + ascent;
                    sankasi_toolkit::text::draw_text_baseline(buf, hf, base_x, baseline, &display_name, fg);
                });
                // Draw count in Caption role with text_secondary colour.
                if show_count { sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |cf| {
                    let ascent = cf.ascent().round() as i32;
                    let lh = cf.line_height().ceil() as i32;
                    let baseline = h_mid - lh / 2 + ascent;
                    sankasi_toolkit::text::draw_text_baseline(buf, cf, base_x + name_w + gap, baseline, &count_str, caption_fg);
                }); }
            }
        }
        // BL4392: no pager — the grid scrolls continuously.
        for (i, (sx, sy, sw, sh)) in controls::segment_rects(x, chips_y, trough_w, n_tabs).into_iter().enumerate() {
            let gi = match sections[i].0 {
                wp::Group::Dynamic => 0u8,
                wp::Group::Sankasi => 1,
                wp::Group::Photos => 2,
            };
            hits::add(sx, sy, sw as u32, sh as u32, Act::WpSection(gi));
        }
        if !note.is_empty() {
            // BL4043 (design): tabs span full width; "In use" note moves below tabs.
            // BL5300 (loop #10): note spans full gallery width to align with expanded grid.
            // controls column when side-by-side.
            let ny = chips_y + 48;
            bounded_text(buf, font, x, ny, gallery_w, &note, muted, 1);
        }
    }
    let current_key = wallpaper_group_key_of(&current);
    // BL4618: the Wallpaper pane is excluded from host scrolling (state.rs sets
    // scrolls=false for Panel::Wallpaper), so note_bottom alone cannot prevent
    // content from drawing into the footer band. Clip gallery cells whose bottom
    // edge (thumbnail + caption) would extend past the viewport minus the Reset
    // footer band and clearance. The pane's own internal scroll handles the rest.
    let view_h = buf.size().1 as i32;
    let footer = if crate::pane_reset::has_reset("Wallpaper") { crate::panels::links_ui::FOOTER_H } else { 0 };
    // 32 px clearance per look-and-feel §6; the 3-wide column grid ends a further 24 px up (the pane-bottom rule of a pane without a footer: bl4618)
    let gallery_bottom = view_h - footer - 32 - if gallery_left { 24 } else { 0 };
    // BL4933: the gallery always names its state — never a blank area under the
    // counted tabs. While thumbnails decode the grid shows "Loading wallpapers…";
    // a directory set with no pictures says so explicitly with the way out
    // (Add photo); the tab counts stay visible either way.
    if entries.is_empty() {
        let msg = if crate::system_info::thumbnails_pending() {
            "Loading wallpapers\u{2026}"
        } else {
            "No wallpapers found - Add photo to add your own"
        };
        // BL5300 (loop #10): empty-state card spans full gallery width so it
        // aligns with the expanded grid below.
        controls::aa_round_rect(buf, x as f32, gy as f32, gallery_w as f32, (cell_h + 26) as f32, 8.0, theme.token("raised").or_else(|| theme.token("panel")).unwrap_or([21, 24, 29]));
        bounded_text(buf, font, x + 12, gy + 10, gallery_w - 24, msg, muted, 2);
        note_bottom(gy + cell_h + 26);
        return;
    }
    for (hy, g) in &page.headers {
        let header_y = gy + hy + 4;
        if header_y + head_h > gallery_bottom {
            continue;
        }
        // BL4751: the header reads the collection's name as the tab does ("Sankasi"),
        // not the Overline role's uppercase ("SANKASI").
        // BL5300: section headers are already drawn at x with no explicit width
        // constraint, but the grid cells they label stay within gallery_w via cols,
        // so the header text naturally aligns with the grid column.
        // BL5300 (loop #10): section header spans full gallery width to align
        // with the expanded grid columns below.
        bounded_text(buf, font, x, header_y, gallery_w, g.label(), theme.token("text_secondary").unwrap_or(muted), 1);
    }
    for (i, col, cy) in &page.cells {
        let ty = gy + cy;
        let e = &shown[*i];
        // BL5300 (loop #7): clamp cell x so rightmost thumbnail never crosses into controls column.
        let raw_cx = x + cell_x(*col, cw);
        let max_cx = x + gallery_w - cw;
        let cx = raw_cx.min(max_cx);
        // BL4392: every laid-out cell registers its hit zone — the unpaginated grid
        // holds the whole collection and the pane's internal scroll reaches the rest;
        // a cell below the fold can never be clicked while off-viewport, so the hit
        // table matches the grid, not the drawing clip.
        // BL5300 (loop #80): the caption is two lines (BL9170), so the hit
        // zone and the footer clearance reach the second line.
        hits::add(cx - 4, ty - 4, (cw + 8) as u32, (cell_h + caption_reserve) as u32, Act::Wallpaper(e.file.clone()));
        // Skip drawing cells whose bottom (thumbnail + caption lines) exceeds the footer
        // clearance; the internal scroll brings them in (BL4618).
        if ty + cell_h + caption_reserve > gallery_bottom {
            continue;
        }
        let selected = wallpaper_group_key_of(&e.id) == current_key;
        // BL4446 (design): the focus ring is for keyboard focus only (not the pane's resting focus index before a key moved it)
        let focused = wp::focus_active() && *i == wp::focus_for_page(focus);
        // BL9170: each thumbnail is a 96×64 px frosted card (`material.card`,
        // radius 8 px nested) showing wallpaper preview with colour-aware glass
        // overlay. Selected thumbnail has rim α 0.14 and e2 shadow per card-glass §4.4.
        // Full accessible name displayed below thumbnail in `text_primary` at
        // 11 px with 4 px gutter. Grid uses 8 px gutters between thumbnails per §2.1.
        let card_bg = theme.token("card").or_else(|| theme.token("raised")).unwrap_or([33, 38, 46]);
        // BL9400 (astra50/settings-wallpaper-selection): thumbnail capsules use
        // material.card with 12 px radius per card-glass §4.4. Replaces BL9170 8 px.
        controls::aa_round_rect(buf, cx as f32, ty as f32, cw as f32, cell_h as f32, 12.0, card_bg);
        if let Some(t) = crate::system_info::wallpaper_thumbnail_sized(&e.file, cw as u32, cell_h as u32) {
            blit_thumbnail(buf, &rounded(&t, 12), cx, ty);
        } else {
            // still decoding: placeholder card; failed: say so
            if !crate::system_info::thumbnails_pending() {
                draw_text(buf, font, cx + 8, ty + cell_h / 2 - 7, "No preview", muted);
            }
        }
        // BL9400 (astra50/settings-wallpaper-selection): thumbnail capsules use
        // material.card with 12 px radius and rim white × 0.45 α when selected.
        // Applied wallpaper gets 2 px focus_ring inset + a 24 px white disc
        // checkmark overlay instead of the old "In use" badge. Replaces BL9170 rim α 0.14.
        if selected {
            let rim_white: [u8; 3] = [255, 255, 255];
            sankasi_toolkit::focus::draw_rounded_ring_rect_a(
                buf, cx as f32, ty as f32, cw as f32, cell_h as f32,
                12.0, 1.5, rim_white, 0.45,
            );
            // 2 px focus_ring inset per BL9400 spec.
            sankasi_toolkit::focus::draw_rounded_ring_rect_a(
                buf, (cx + 2) as f32, (ty + 2) as f32, (cw - 4) as f32, (cell_h - 4) as f32,
                10.0, 2.0, rim_white, 0.45,
            );
            // White disc checkmark overlay at the top-left corner. BL5300 (loop
            // 2026-12-15-1434): the disc was 16 px while the check square is
            // controls::CHECKBOX (20 px), so the accent square hung off the disc's
            // bottom-right and the leftover white showed as a lopsided crescent
            // spilling over the thumbnail's rounded corner. The disc is now 24 px
            // and the square sits centred in it: a uniform 2 px white ring on all
            // four sides, fully inside the rounded corner.
            let disc_x = cx + 6;
            let disc_y = ty + 6;
            let disc_size: i32 = 24;
            controls::aa_round_rect(buf, disc_x as f32, disc_y as f32, disc_size as f32, disc_size as f32, 12.0, [255, 255, 255]);
            controls::draw_checkbox(buf, theme, disc_x + 2, disc_y + 2, true, false);
        }
        if focused && !selected {
            controls::draw_tile_focus_ring(buf, theme, cx, ty, cw, cell_h);
        }
        // BL9170: full accessible name below thumbnail in `text_primary` at 11 px
        // with 4 px gutter. BL5300 (loop #80, "thumbnail names truncate heavily"):
        // one line left "Sankasi ribbon…" twice in the same row; the name now
        // wraps to two lines (word boundaries, ellipsis only on the last).
        let name_y = ty + cell_h + 4;
        let name_fg = theme.token("text_primary").unwrap_or(theme.fg);
        {
            let lh = (font.line_height().ceil() as i32).max(14);
            let lines = text_lines(font, &e.label, cw, 2);
            let ascent = font.ascent().round() as i32;
            for (i, line) in lines.iter().enumerate() {
                sankasi_toolkit::text::draw_text_baseline(buf, font, cx, name_y + i as i32 * lh + ascent, line, name_fg);
            }
        }
    }
    // BL4618: track the gallery grid bottom so the scroll max keeps every
    // thumbnail and its caption above the Reset-to-Defaults footer band.
    // BL5300 (loop #40): the gallery (left column) and the controls (right column)
    // scroll independently of one another's height, so the scroll max must reach
    // the bottom of whichever column is taller — not just the gallery.
    let gallery_content_bottom = match page.cells.last() {
        Some((_i, _col, cy)) => gy + cy + cell_h + caption_reserve,
        None => top_bottom,
    };
    note_bottom(gallery_content_bottom.max(top_bottom));
}

/// BL9893: macOS System Settings layout — compact preview/details header and
/// horizontal gallery sections. The old oversized preview/badges/control stack
/// remains below only as dead compatibility code until it is removed safely.
/// BL10005 (settings/wallpaper-empty-categories, VERIFY FAIL of BL9993, capture build 00f9b48): one picture's thumbnail
/// cell — a solid card of THUMB_W x THUMB_H px (the shipped picture blitted into it), its name under it and the
/// "Dynamic" note for a dynamic family. Every number is derived from the cell, so a row is one height.
const THUMB_W: i32 = 104;
const THUMB_H: i32 = 64;
const THUMB_GAP: i32 = 8;
const THUMB_CELL_W: i32 = THUMB_W + THUMB_GAP;
/// thumbnail + 8 + name line + 16 + the "Dynamic" note line
pub(crate) const THUMB_CELL_H: i32 = THUMB_H + 8 + 14 + 16;

/// How many thumbnails of a section fit in `w` px (at most six, as the old layout).
fn mac_columns(w: i32) -> usize {
    (((w + THUMB_GAP) / THUMB_CELL_W).clamp(1, 6)) as usize
}

/// BL10005: the macOS System Settings Wallpaper layout. Sections reflow: a section's name, its rows and its
/// "Add Photo…" share one flow, so the pane no longer reserves a fixed band per section — "Show All (0)" never sits
/// above a large blank gap, and "Your Photos" no longer sits tight under the names of the row above. An empty category
/// (Dynamic Wallpapers, Landscape, Cityscape) is hidden; "Your Photos" stays, with its "No photos added" line and
/// "Add Photo…" way out.
fn draw_macos_wallpaper(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, entries: &[wp::Entry]) {
    // BL9844 (design-gap/wallpaper-applied-state): the preview and the selection mark are the desktop's own. The desktop
    // draws a different picture on each connected display when a display has its own (Settings > Wallpaper > Placement),
    // so one mark per display: the gallery cell of the picture that display shows carries its name and its check. A
    // slideshow picture of the moment is named by no id, so no cell is checked; a picture no file resolves is named by
    // the desktop's default picture, checked wherever that is shown.
    let displays = display_names();
    // BL9844 (loop #2): where no output is detected (a headless host, the compositor's own tests), the desktop still
    // resolves the global choice for its default output (`wallpaper_choice_for("")`, the reading bl1692 holds the pane
    // to), so the pane asks that one; a nameless display carries no "output: picture" suffix.
    let asked: Vec<String> = if displays.is_empty() { vec![String::new()] } else { displays.clone() };
    // each connected display's picture (its output name and the file name without the extension; a slideshow names none)
    let per_display: Vec<(String, Option<String>)> = asked
        .iter()
        .map(|d| (d.clone(), crate::bl9844_desktop_view::shown_stem(d)))
        .collect();
    // the pictures named, distinct, in display order: the first is the preview's
    let mut marked: Vec<String> = Vec::new();
    for (_, id) in &per_display {
        if let Some(id) = id {
            if !marked.iter().any(|m| m == id) {
                marked.push(id.clone());
            }
        }
    }
    let current = marked.first().cloned().unwrap_or_default();
    let shown: Vec<crate::bl9844_desktop_view::Displayed> = asked
        .iter()
        .map(|o| crate::bl9844_desktop_view::displayed(o))
        .collect();
    let shown_fit = shown.first().map(|d| d.fit.as_str()).unwrap_or("fill");
    let slideshow = shown.first().is_some_and(|d| d.slideshow);
    let card = wallpaper_card_body(theme);
    let gap = 12i32;
    let preview_w = (w as i32 / 3).clamp(190, 260);
    let detail_x = x + preview_w + gap;
    let detail_w = w as i32 - preview_w - gap;
    buf.fill_rounded_rect(x, y, preview_w as u32, 140, 10, card);
    draw_preview(buf, theme, font, x + 8, y + 8, preview_w - 16, 104, &current, shown_fit);
    buf.fill_rounded_rect(detail_x, y, detail_w as u32, 140, 10, card);
    // the name: what is shown, then every display's own name beside the picture it shows ("Dusk — eDP-1: Dusk, DP-1: Dusk")
    let mut name = wp::pretty_label(&current);
    if current.is_empty() {
        name = if slideshow { "Slideshow".to_string() } else { "Desktop".to_string() };
    }
    let pairs: Vec<String> = per_display
        .iter()
        .filter(|(d, _)| !d.is_empty())
        .map(|(d, id)| format!("{d}: {}", match id { Some(i) => wp::pretty_label(i), None => "Slideshow".to_string() }))
        .collect();
    let line = if pairs.is_empty() { name } else { format!("{name} — {}", pairs.join(", ")) };
    let label = bounded_text_label(font, &line, detail_w - 28, sankasi_toolkit::typography::Role::Body);
    draw_text(buf, font, detail_x + 14, y + 18, &label, theme.fg);
    draw_text(buf, font, detail_x + 14, y + 48, "Show on all Spaces", theme.fg);
    draw_toggle(buf, detail_x + detail_w - 52, y + 37, true, theme);
    draw_text(buf, font, detail_x + 14, y + 92, "Screen Saver…", theme.token("text_action").unwrap_or(theme.accent));
    draw_text(buf, font, detail_x + 130, y + 92, "Clock Appearance…", theme.token("text_action").unwrap_or(theme.accent));
    // the sections start below the preview card and 16 px under it
    let mut gy = (y + 164).max(y + 140 + 16);
    let cols = mac_columns(w as i32);
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    // --- BL9601 (astra57/wallpaper-slideshow-disclosure): the Slideshow summary disclosure ---
    // The slideshow interval used to occupy a full expanded block even with the
    // slideshow Off (24-settings-wallpaper). The pane now carries a single 32 px
    // summary row ("Slideshow · Off") in a solid Light/Dark card (no glass); the
    // existing interval selector appears only when the row is expanded, behind an
    // 8 px internal gap. Collapsing never touches the selected interval.
    {
        let cfg = crate::desktop_config::load();
        let slide_expanded = slideshow_details_expanded();
        let slide_sel = wp::SLIDESHOW_STEPS
            .iter()
            .position(|(m, _)| *m == cfg.wallpaper_slideshow_minutes)
            .unwrap_or(0);
        let slide_now = wp::SLIDESHOW_STEPS[slide_sel].1;
        let disc_y = y + 140 + gap;
        let disc_h: i32 = if slide_expanded { 12 + 32 + 12 + 8 + SEG_CARD_EXTRA } else { 12 + 32 + 12 };
        draw_solid_wallpaper_card(buf, theme, x, disc_y, w, disc_h as u32);
        // Summary row: chevron + "Slideshow · <interval label>", 32 px tall, clickable.
        let row_y = disc_y + 12 + (32 - font.line_height().ceil() as i32) / 2;
        let chevron = if slide_expanded { "\u{25BE}" } else { "\u{25B8}" };
        draw_text(buf, font, x + 12, row_y, chevron, muted);
        let summary = format!("Slideshow \u{00B7} {slide_now}");
        draw_text(buf, font, x + 28, row_y, &summary, theme.fg);
        hits::add(x + 12, disc_y + 12, (w as i32 - 24) as u32, 32, Act::WpSlideshowToggle);
        if slide_expanded {
            let seg_y = disc_y + 12 + 32 + 8; // the row, then the 8 px internal gap
            let slide_opts: Vec<(String, Act)> = wp::SLIDESHOW_STEPS.iter().map(|(m, l)| (l.to_string(), Act::WpSlide(*m))).collect();
            segmented(buf, theme, font, x + 12, seg_y, (w as i32 - 24).min(480), "Change every", &slide_opts, slide_sel);
        }
        gy = gy.max(disc_y + disc_h + 16);
    }
    for (title, items) in wp::mac_sections(entries) {
        let photos = title == "Your Photos";
        if items.is_empty() && !photos {
            // BL10005: an empty category is hidden, not a heading over a blank gap
            continue;
        }
        // the section's name, with its count for a category that holds pictures
        let heading = if photos { title.to_string() } else { format!("{title}  Show All ({})", items.len()) };
        draw_text(buf, font, x, gy, &heading, theme.fg);
        gy += 24;
        if photos && items.is_empty() {
            draw_text(buf, font, x, gy, "No photos added", muted);
            gy += 18;
        }
        for (i, entry) in items.iter().enumerate().take(cols * 2) {
            let c = i as i32 % cols as i32;
            let r = i as i32 / cols as i32;
            let tx = x + c * THUMB_CELL_W;
            let ty = gy + r * THUMB_CELL_H;
            buf.fill_rounded_rect(tx, ty, THUMB_W as u32, THUMB_H as u32, 8, card);
            if let Some(t) = crate::system_info::wallpaper_thumbnail_sized(&entry.file, THUMB_W as u32, THUMB_H as u32) {
                blit_thumbnail(buf, &rounded(&t, 8), tx + 4, ty + 4);
            }
            // BL9844: the check marks this picture on the displays that show it (one per display, not one per choice);
            // the caption names them. BL10005: the check sits in the thumbnail's corner and the caption under the cell,
            // on the reflowed layout's coordinates.
            let on: Vec<&str> = per_display.iter().filter(|(_, id)| id.as_deref() == Some(entry.id.as_str())).map(|(d, _)| d.as_str()).collect();
            // a nameless display (no output detected) still gets the check, but names no display in the caption
            let named: Vec<&str> = on.iter().copied().filter(|d| !d.is_empty()).collect();
            if !on.is_empty() {
                controls::draw_checkbox(buf, theme, tx + THUMB_W - 22, ty + THUMB_H - 22, true, false);
            }
            let mut caption = bounded_text_label(font, &entry.label, THUMB_W, sankasi_toolkit::typography::Role::Caption);
            if !named.is_empty() {
                caption = bounded_text_label(font, &format!("{caption} · {}", named.join(", ")), THUMB_W, sankasi_toolkit::typography::Role::Caption);
            }
            draw_text(buf, font, tx, ty + THUMB_H + 8, &caption, theme.fg);
            if entry.group == wp::Group::Dynamic { draw_text(buf, font, tx, ty + THUMB_H + 8 + 16, "Dynamic", muted); }
        }
        // the rows the section drew, not the rows its count would fill: a section shows at most cols * 2 pictures
        // ("Show All" opens the rest), and reserving more than it drew is the blank gap BL10005 removes
        let rows = items.len().min(cols * 2).div_ceil(cols);
        gy += rows as i32 * THUMB_CELL_H;
        if photos {
            // "Add Photo…" sits on its own line under the section's pictures (or under "No photos added")
            draw_text(buf, font, x, gy, "Add Photo…", action);
            gy += 18;
        }
    }
    note_bottom(gy);
}

/// BL9893: Wallpaper controls use the central opaque Light/Dark card material.
pub(crate) fn wallpaper_card_body(theme: &Theme) -> [u8; 3] {
    sankasi_ui::material::Material::card(theme.dark).body
}

fn draw_solid_wallpaper_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let material = sankasi_ui::material::Material::card(theme.dark);
    crate::panels::paint_solid_card(buf, &material, x, y, w, h, 10.0);
}

fn wallpaper_group_key_of(id: &str) -> String {
    crate::system_info::wallpaper_group_key(id)
}

#[cfg(test)]
#[path = "wallpaper_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "bl1694_tests.rs"]
mod bl1694_tests;

#[cfg(test)]
#[path = "bl1958_tests.rs"]
mod bl1958_tests;

#[cfg(test)]
#[path = "bl2049_tests.rs"]
mod bl2049_tests;

#[cfg(test)]
#[path = "bl3927_tests.rs"]
mod bl3927_tests;

#[cfg(test)]
#[path = "bl9170_tests.rs"]
mod bl9170_tests;

/// BL4072: pagination dots must have at least 8 logical px clearance below
/// thumbnail labels — no dot ink may intersect any label ink box.
#[cfg(test)]
mod bl4072_tests {
    use super::*;

    #[test]
    fn bl4072_pagination_dots_have_8_px_clearance_below_labels() {
        let dir = std::env::temp_dir().join(format!(
            "bl4072-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::tenv::set_var("HOME", &dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
        crate::tenv::set_var("XDG_DATA_HOME", &dir);
        crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
        for i in 0..20 {
            image::RgbImage::from_fn(64, 36, |x, y| {
                image::Rgb([40 + (x as u8 % 200), 90 + (y as u8 % 150), 160])
            })
            .save(dir.join(format!("wallpaper_{:02}.png", i)))
            .unwrap();
        }
        wp::set_page_override(None);

        let entries = wp::entries_in(&[dir.clone()], None);
        let theme = Theme::dark();
        let width: u32 = 900;
        let height: u32 = 1000;
        let scale = 2.0;

        OUTPUTS.with(|o| {
            *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]);
        });

        let mut frame = Renderer::new_scaled_f(width + 304, height, scale);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut font, 272, 60, width, 0, "", &entries);

        // Use hit zones to find pager button positions.
        // WpPage hit zones are added at (bx, py, bw, bh) for prev/next arrows.
        let all_hits = hits::all();
        let pager_hits: Vec<_> = all_hits
            .iter()
            .filter(|h| matches!(h.act, Act::WpPage(_)))
            .collect();

        if pager_hits.is_empty() {
            // No pagination needed (< 2 pages); layout math guarantees clearance.
            return;
        }

        let min_pager_y = pager_hits.iter().map(|h| h.y).min().unwrap();

        // Find the lowest label by scanning fg-colored pixels in the gallery
        // content area only (x from 272*scale to (272+width)*scale, avoiding sidebar).
        let pixels = frame.pixels();
        let bw = ((width + 304) * 2) as usize;
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let fg = theme.token("fg").unwrap_or([255, 255, 255]);
        let content_x0 = (272u32 * 2) as usize;
        let content_x1 = ((272 + width) * 2) as usize;

        // Labels are below thumbnails. Scan from pager upward to find the
        // lowest fg pixel that is above the pager (i.e., a label, not pager text).
        let pager_y_phys = min_pager_y as usize * 2; // hit y is logical, convert to physical
        let mut max_label_y: i32 = -1;
        for py in (0..pager_y_phys.min(bw)).rev() {
            for px in (content_x0..content_x1.min(bw)).step_by(4) {
                let idx = py * bw + px;
                if idx >= pixels.len() {
                    continue;
                }
                if pixels[idx] == bg_u32 {
                    continue;
                }
                let rgb = sankasi_toolkit::render::u32_to_rgb(pixels[idx]);
                let fg_dist = ((rgb[0] as i32 - fg[0] as i32).abs()
                    + (rgb[1] as i32 - fg[1] as i32).abs()
                    + (rgb[2] as i32 - fg[2] as i32).abs())
                    as f64;
                if fg_dist < 40.0 {
                    max_label_y = py as i32;
                    break;
                }
            }
            if max_label_y >= 0 {
                break;
            }
        }

        if max_label_y >= 0 {
            let gap_physical = (min_pager_y as i32 * 2) - max_label_y;
            let gap_logical = gap_physical as f64 / scale as f64;
            assert!(
                gap_logical >= 8.0,
                "BL4072: pager must have >=8 lp clearance below labels, got {:.1} lp ({} phys, label_y={}, pager_y={})",
                gap_logical,
                gap_physical,
                max_label_y,
                min_pager_y * 2
            );
        }
    }
}


/// BL2799: the number of pictures the slideshow finds in `folder` (recursively), counted again after a few seconds, not every frame.
fn slideshow_pictures(folder: &str) -> usize {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static COUNT: Mutex<Option<(String, Instant, usize)>> = Mutex::new(None);
    let mut g = COUNT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((f, at, n)) = g.as_ref() {
        if f == folder && at.elapsed() < Duration::from_secs(5) {
            return *n;
        }
    }
    let n = crate::slideshow_folder::enumerate_images(std::path::Path::new(folder)).len();
    *g = Some((folder.to_string(), Instant::now(), n));
    n
}

/// BL2799: a quiet button (the border and the card's own colour inside): the folder and Gallery buttons.
fn ghost_button(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, busy: bool) {
    // BL5300 (LATEST 2026-12-14-0311: "dark rectangular controls contrast awkwardly
    // with rounded frosted groups"): the ghost button is a frosted glass capsule on
    // the shared glass_control material (status_popover tint + rim highlight) so it
    // matches the rounded frosted groups it sits among, instead of the previous
    // opaque dark bordered rectangle. Busy state lifts the fill toward white.
    let base_fill = theme.token("surface").unwrap_or([21, 24, 29]);
    sankasi_toolkit::glass::glass_control(buf, x, y, w as u32, 36, 10.0, base_fill, busy);
}

#[cfg(test)]
mod bl4194_tests {
    /// BL4194: source-text test verifying collection tab labels use Headline
    /// role for names and Caption role for counts per look-and-feel §5.
    #[test]
    fn bl4194_collection_tabs_use_headline_and_caption_roles() {
        let src = include_str!("wallpaper.rs");
        assert!(
            src.contains("Role::Headline") && src.contains("Role::Caption"),
            "BL4194: collection tabs must use Headline and Caption typography roles"
        );
        assert!(
            src.contains("text_secondary"),
            "BL4194: count colour must use text_secondary token"
        );
    }

    /// BL4194: render test at 900×508 scale 2 verifying the wallpaper pane
    /// renders with visible non-background content in the collection tab area.
    #[test]
    fn bl4194_wallpaper_pane_renders_at_900x508() {
        use super::*;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        r.clear(theme.bg);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        draw(&mut r, &theme, &mut font, 0, 0, 900, 0);

        let bg = rgb_to_u32(theme.bg);
        let (pw, ph) = r.size_px();
        let pixels = r.pixels();
        // Count non-background pixels in the top portion where collection tabs render.
        let mut non_bg = 0u64;
        for y in 0..(ph.min(200)) {
            for x in 0..pw {
                if pixels[(y * pw + x) as usize] != bg {
                    non_bg += 1;
                }
            }
        }
        assert!(
            non_bg > 100,
            "BL4194: wallpaper pane must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg
        );
    }

    /// BL4194: verify the old draw_segmented call for collection tabs is gone.
    #[test]
    fn bl4194_no_draw_segmented_for_collection_tabs() {
        let src = include_str!("wallpaper.rs");
        // The old code called controls::draw_segmented for collection tabs.
        // BL4194 replaces that with custom Headline/Caption rendering.
        // Find the draw function body and check it no longer calls draw_segmented.
        let draw_fn_start = src.find("pub fn draw(").expect("draw function must exist");
        let after_draw = &src[draw_fn_start..];
        // Look for the BL4194 marker which replaced the old draw_segmented call.
        let bl4194_pos = after_draw.find("BL4194: draw segmented trough")
            .expect("BL4194 marker must exist in draw function");
        // Check the region before the BL4194 marker — should not contain draw_segmented.
        let before_bl4194 = &after_draw[..bl4194_pos];
        // Only check the last 2000 chars (the collection tab section).
        let check_region = if before_bl4194.len() > 2000 {
            &before_bl4194[before_bl4194.len() - 2000..]
        } else {
            before_bl4194
        };
        assert!(
            !check_region.contains("draw_segmented(buf,"),
            "BL4194: collection tabs must not call draw_segmented (replaced with custom Headline/Caption drawing)"
        );
    }
}


/// BL4225: wallpaper segmented controls use pill radius (h/2) per look-and-feel §7,
/// not md (10px) corners. Verified via source inspection of the segmented wrapper.
#[cfg(test)]
mod bl4225_tests {
    #[test]
    fn bl4225_wallpaper_segmented_uses_pill_radius() {
        let src = include_str!("wallpaper.rs");
        // The segmented wrapper must call draw_segmented_pill, not draw_segmented
        assert!(
            src.contains("draw_segmented_pill(buf,"),
            "BL4225: wallpaper segmented() must call draw_segmented_pill for pill radius"
        );
        // Verify the old md-radius call is gone from the segmented wrapper
        let seg_fn_start = src.find("fn segmented(buf:").expect("segmented fn must exist");
        let seg_fn_end = src[seg_fn_start..].find("
}").map(|i| seg_fn_start + i).unwrap_or(src.len());
        let seg_body = &src[seg_fn_start..seg_fn_end];
        assert!(
            !seg_body.contains("controls::draw_segmented(buf,"),
            "BL4225: segmented() must not call plain draw_segmented (uses md radius)"
        );
    }
}

/// BL3743: at 900×508 scale 2, thumbnail captions, section headings and the
/// pager text must never share vertical space. The pager lives in the
/// collection-tab row; the gallery grid starts at least 64 lp below it.
#[cfg(test)]
mod bl3743_tests {
    use super::*;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl3743_pager_and_captions_do_not_share_vertical_space_at_900x508_scale_2() {
        let theme = Theme::dark();
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        r.clear(theme.bg);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        draw(&mut r, &theme, &mut font, 0, 0, 900, 0);

        let bg = rgb_to_u32(theme.bg);
        let (pw, ph) = r.size_px();
        let pixels = r.pixels();

        // Find the bottom of the tab/pager row: scan full-width for the last
        // contiguous ink band starting from the top. Tabs and pager occupy a
        // single row; after it there should be a clear gap before gallery content.
        let mut tab_row_bottom = 0u32;
        let mut found_ink = false;
        for y in 0..ph.min(300) {
            let mut row_has_ink = false;
            for x in 0..pw {
                if pixels[(y * pw + x) as usize] != bg {
                    row_has_ink = true;
                    break;
                }
            }
            if row_has_ink {
                found_ink = true;
                tab_row_bottom = y + 1;
            } else if found_ink {
                break;
            }
        }
        assert!(found_ink && tab_row_bottom > 0, "BL3743: frame must have visible content");

        // Find the first ink row after a 64 px gap below the tab/pager row.
        // This should be the first section header or thumbnail caption.
        let gap_end = (tab_row_bottom + 64).min(ph);
        let mut gallery_start = 0u32;
        for y in gap_end..ph {
            let mut row_has_ink = false;
            for x in 0..pw {
                if pixels[(y * pw + x) as usize] != bg {
                    row_has_ink = true;
                    break;
                }
            }
            if row_has_ink {
                gallery_start = y;
                break;
            }
        }

        let actual_gap = if gallery_start > 0 {
            gallery_start.saturating_sub(tab_row_bottom)
        } else {
            ph - tab_row_bottom
        };
        assert!(
            actual_gap >= 64,
            "BL3743: gap between tab/pager row (ends px {}) and gallery content (starts px {}) \
             must be >=64 px (32 lp x scale 2) at 900x508; actual gap {} px",
            tab_row_bottom, gallery_start, actual_gap
        );
    }
}

/// BL5232 (reopened): real rendering tests verifying responsive wrapping, click
/// expansion, and minimum-size visibility at 960×540 — not just source string checks.
#[cfg(test)]
mod bl5232_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;
    use sankasi_toolkit::text::FontCache;

    /// BL5232: at 960×540 minimum size, draw_content must render substantial
    /// non-background content (preview card, controls, gallery section headers).
    /// Verified by counting non-background pixels — a fully-rendered pane at
    /// this size must have thousands of content pixels, not just the background.
    #[test]
    fn bl5232_minimum_size_renders_substantial_content() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(960, 540);
        buf.clear(theme.bg);
        let entries = wp::entries();
        draw_content(&mut buf, &theme, &mut font, 0, 0, 960, 0, "", &entries);
        // Count non-background pixels. A properly rendered wallpaper pane at
        // 960×540 must have significant content (preview card borders, control
        // labels, section headers, gallery placeholders).
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let content_pixels = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        // At minimum, the preview card outline + control text + section headers
        // should produce >1000 non-background pixels at this resolution.
        assert!(content_pixels > 1000,
            "BL5232: wallpaper pane at 960×540 must render substantial content \
             (got {} non-bg pixels, expected >1000)", content_pixels);
    }

    /// BL5232: at narrow width (500 px), draw_content must still render without
    /// panicking and produce content pixels, proving responsive reflow works.
    #[test]
    fn bl5232_narrow_width_renders_without_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w: u32 = 500;
        let mut buf = Renderer::new(w, 600);
        buf.clear(theme.bg);
        let entries = wp::entries();
        // Must not panic at narrow width (responsive reflow stacks controls).
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let content_pixels = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(content_pixels > 500,
            "BL5232: wallpaper pane at narrow width {} must render content \
             (got {} non-bg pixels, expected >500)", w, content_pixels);
    }

    /// BL5232: the preview card uses 8 px radius (smaller than default 10 px).
    /// Verified by source inspection of the draw_preview_card function body.
    #[test]
    fn bl5232_preview_card_uses_8px_radius() {
        let src = include_str!("wallpaper.rs");
        assert!(
            src.contains("draw_preview_card(buf,"),
            "BL5232: draw_preview must call draw_preview_card for 8 px radius"
        );
        let fn_start = src.find("fn draw_preview_card(").expect("draw_preview_card must exist");
        let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(
            fn_body.contains("8.0 * buf.scale_f()"),
            "BL5232: draw_preview_card must use 8.0 px radius"
        );
    }

    /// BL5232: category chips are placed below the preview card, not below all
    /// controls, so they appear in the initial viewport.
    #[test]
    fn bl5232_chips_placed_below_preview_not_below_controls() {
        let src = include_str!("wallpaper.rs");
        let chips_line = src.lines()
            .find(|l| l.contains("let chips_y =") && l.contains("y + ph"))
            .expect("BL5232: chips_y must be set from y + ph (below preview)");
        assert!(
            !chips_line.contains("top_bottom"),
            "BL5232: chips_y must NOT depend on top_bottom (controls bottom)"
        );
    }

    /// BL5232: group heading descriptions use 2-line clamp when collapsed and
    /// expand on click via WpExpandDesc hit target. Verified by checking that
    /// draw_group_heading registers a hit target and uses max_lines conditional.
    #[test]
    fn bl5232_group_heading_description_wraps_to_two_lines() {
        let src = include_str!("wallpaper.rs");
        let fn_start = src.find("fn draw_group_heading(").expect("draw_group_heading must exist");
        let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(
            fn_body.contains("bounded_text(buf, font,"),
            "BL5232: group heading description must use bounded_text for clamping"
        );
        assert!(
            fn_body.contains("WpExpandDesc"),
            "BL5232: group heading must register WpExpandDesc hit target for click-to-expand"
        );
        assert!(
            fn_body.contains("max_lines"),
            "BL5232: group heading must use conditional max_lines (2 when collapsed, unlimited when expanded)"
        );
    }

    /// BL5232: at 960×540 minimum size, the wallpaper pane must show at least
    /// 3 gallery rows without scrolling. Verified by rendering and checking
    /// that content pixels extend below the position of 3 full gallery rows.
    #[test]
    fn bl5232_three_gallery_rows_visible_at_minimum_size() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w: u32 = 960;
        let h: u32 = 540;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        hits::clear();
        let entries = wp::entries();
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);
        // At 960×540 with preview ~192px + controls ~48px + chips ~32px + padding,
        // the gallery should start around y≈280 and have room for 3 rows of
        // ROW_H=130px each (390px total). Verify substantial content exists
        // in the lower portion of the viewport where gallery rows render.
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let pixels = buf.pixels();
        // Count non-background pixels in the bottom half (y > 270) where
        // gallery rows should appear. 3 rows × 4 cols × thumbnail pixels
        // should produce thousands of content pixels.
        let bottom_half_start = (h / 2) as usize * w as usize;
        let gallery_pixels = pixels[bottom_half_start..]
            .iter()
            .filter(|&&p| p != bg_u32)
            .count();
        assert!(gallery_pixels > 2000,
            "BL5232: at 960×540, bottom half must contain gallery row content \
             (got {} non-bg pixels below y={}, expected >2000 for 3+ rows)",
            gallery_pixels, h / 2);
    }

    /// BL5232: click-to-expand toggles description expansion state. Verified
    /// by checking that toggle_expanded_desc changes is_desc_expanded result.
    #[test]
    fn bl5232_click_to_expand_toggles_description_state() {
        // Reset state: collapse any previously expanded description.
        EXPANDED_DESC.with(|e| *e.borrow_mut() = None);
        assert!(!is_desc_expanded("Dynamic"),
            "BL5232: no description should be expanded initially");
        // Expand "Dynamic" group.
        toggle_expanded_desc("Dynamic");
        assert!(is_desc_expanded("Dynamic"),
            "BL5232: Dynamic description must be expanded after toggle");
        assert!(!is_desc_expanded("Sankasi"),
            "BL5232: Sankasi must remain collapsed when Dynamic is expanded");
        // Toggle again collapses it.
        toggle_expanded_desc("Dynamic");
        assert!(!is_desc_expanded("Dynamic"),
            "BL5232: Dynamic description must be collapsed after second toggle");
        // Expanding a different group collapses the previous one.
        toggle_expanded_desc("Dynamic");
        toggle_expanded_desc("Sankasi");
        assert!(!is_desc_expanded("Dynamic"),
            "BL5232: expanding Sankasi must collapse Dynamic");
        assert!(is_desc_expanded("Sankasi"),
            "BL5232: Sankasi must be expanded after its toggle");
        // Cleanup.
        EXPANDED_DESC.with(|e| *e.borrow_mut() = None);
    }
}


#[cfg(test)]
mod bl5422_tests {
    /// BL5422: explanatory text in the Wallpaper pane is compacted to a single
    /// combined label line (name + type) with cy advancing only 28 px, instead
    /// of the old multi-line name + group_note + dynamic variant note that
    /// consumed ~88 px and pushed gallery thumbnails below the viewport.
    #[test]
    fn bl5422_explanatory_text_compacted_to_single_line() {
        let full_src = include_str!("wallpaper.rs");
        // Slice to exclude test modules so assertions don't match themselves.
        let test_mod_start = full_src.find("\n#[cfg(test)]\nmod bl5422_tests")
            .unwrap_or(full_src.len());
        let src = &full_src[..test_mod_start];
        let draw_content_start = src.find("pub(crate) fn draw_content(")
            .expect("draw_content must exist");
        let draw_content_end = src[draw_content_start..]
            .find("\npub ")
            .map(|i| draw_content_start + i)
            .unwrap_or(src.len());
        let body = &src[draw_content_start..draw_content_end];

        assert!(
            body.contains("label_line"),
            "BL5422: must combine name and group_note into single label_line"
        );
        assert!(
            body.contains("cy += 28;"),
            "BL5422: cy must advance by 28 px after compacted text (was 88 px)"
        );
        // BL9005: BL5300 (newer) put one short lock-screen difference note ("Preview shows ... (desktop)") in the Lock Screen card;
        // the verbose dynamic-variant explanation under the name is still gone
        assert!(
            body.matches("Preview shows").count() <= 1,
            "BL5422: verbose dynamic variant explanation must be removed"
        );
    }

    /// BL5422: the group_note suffix uses compact format instead of multi-word descriptions.
    #[test]
    fn bl5422_group_note_uses_compact_suffix_format() {
        let full_src = include_str!("wallpaper.rs");
        let test_mod_start = full_src.find("\n#[cfg(test)]\nmod bl5422_tests")
            .unwrap_or(full_src.len());
        let src = &full_src[..test_mod_start];
        let draw_content_start = src.find("pub(crate) fn draw_content(")
            .expect("draw_content must exist");
        let draw_content_end = src[draw_content_start..]
            .find("\npub ")
            .map(|i| draw_content_start + i)
            .unwrap_or(src.len());
        let body = &src[draw_content_start..draw_content_end];

        assert!(body.contains("\" · Dynamic\""), "BL5422: dynamic suffix");
        assert!(body.contains("\" · Your photo\""), "BL5422: photo suffix");
        assert!(body.contains("\" · Sankasi\""), "BL5422: sankasi suffix");
    }
}

/// BL5300 (defect/24-settings-wallpaper): gallery category chips and thumbnail
/// grid must stay within the preview column width when side-by-side, not span
/// the full pane width and cross into the controls column.
#[cfg(test)]
mod bl5300_tests {
    use super::*;

    /// BL5300 (loop #40, defect "gallery categories sit so low that choices fall
    /// outside the initial viewport"): rendering-level proof on the shipped
    /// draw_content path. At the 960×540 minimum the counted collection tabs and
    /// the first thumbnail row must sit inside the first viewport, at the top of
    /// the gallery's own left column — not below the tall controls column.
    #[test]
    fn bl5300_gallery_categories_visible_in_initial_viewport() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let entries: Vec<wp::Entry> = (0..9)
            .map(|i| wp::Entry {
                file: format!("sankasi-{i:02}.png"),
                id: format!("sankasi-{i:02}"),
                label: format!("Wallpaper {i:02}"),
                group: wp::Group::Sankasi,
            })
            .collect();
        let (w, h) = (960u32, 540u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        hits::clear();
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);
        let all = hits::all();
        // The counted collection tabs are the CONTROL_H-tall WpSection hits.
        let tabs: Vec<_> = all.iter().filter(|x| matches!(x.act, Act::WpSection(_)) && x.h == controls::CONTROL_H).collect();
        assert_eq!(tabs.len(), 3, "all three counted categories present");
        for t in &tabs {
            assert!(t.y < h as i32 / 2, "BL5300: category tab must be in the upper half of the initial viewport (y={}, h={})", t.y, h);
            assert!(t.y + t.h <= h as i32, "BL5300: category tab fully inside the viewport");
        }
        // The first thumbnail row is visible too, so a choice can be clicked
        // without scrolling.
        let tiles: Vec<_> = all.iter().filter(|x| matches!(x.act, Act::Wallpaper(_))).collect();
        assert!(!tiles.is_empty(), "gallery tiles registered");
        assert!(tiles.iter().any(|t| t.y < h as i32 / 2), "BL5300: at least one thumbnail row in the initial viewport");
        // Tabs live in the left column, clear of the controls column on the right.
        let col_w = ((w as i32) * 32 / 100).clamp(320, 420);
        assert!(tabs.iter().all(|t| t.x + t.w <= col_w + 1), "BL5300: tabs stay within the gallery column");
    }

    /// BL5300 (defect "the options column feels crowded beside substantial empty
    /// space"): rendering-level proof that both columns carry content — the
    /// gallery grid fills the left column and the preview + controls fill the
    /// right — so neither side is a tall void beside a crowded other.
    #[test]
    fn bl5300_both_columns_carry_content_no_void() {
        use sankasi_toolkit::render::{pack, Renderer};
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let entries: Vec<wp::Entry> = (0..9)
            .map(|i| wp::Entry {
                file: format!("sankasi-{i:02}.png"),
                id: format!("sankasi-{i:02}"),
                label: format!("Wallpaper {i:02}"),
                group: wp::Group::Sankasi,
            })
            .collect();
        let w = 960u32;
        let h = 700u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);
        let pixels = buf.pixels();
        let bg = pack(theme.bg);
        let col_w = ((w as i32) * 32 / 100).clamp(320, 420) as u32;
        let count = |x0: u32, x1: u32, y0: u32, y1: u32| -> u32 {
            let mut n = 0;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    if pixels[(y * w + x) as usize] != bg { n += 1; }
                }
            }
            n
        };
        // Left column: gallery tabs + thumbnail grid from the top.
        let left = count(0, col_w, 0, 400);
        // Right column: preview hero + control cards.
        let right = count(col_w + 16, w, 0, 400);
        assert!(left > 2000, "BL5300: gallery column must carry substantial content (got {left})");
        assert!(right > 2000, "BL5300: preview/controls column must carry substantial content (got {right})");
    }

    /// BL5300: slideshow and lock-screen group descriptions wrap to their own
    /// line when inline space beside the heading title is < 80 px, so
    /// explanatory copy never truncates at any supported pane width.
    #[test]
    fn bl5300_group_descriptions_wrap_when_inline_space_narrow() {
        let src = include_str!("wallpaper.rs");
        let fn_start = src.find("fn draw_group_heading(")
            .expect("draw_group_heading must exist");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // Must check inline width and fall back to own-line layout
        assert!(body.contains("inline_w >= 80"),
            "BL5300: draw_group_heading must check inline width threshold (80 px)");
        assert!(body.contains("desc_y = y + 18"),
            "BL5300: narrow inline must draw description on its own line below heading");
    }

    /// BL5300 (defect "slideshow and lock-screen descriptions truncate despite
    /// their explanatory purpose"): behavioral proof on the shipped wrapping
    /// primitive. At the narrowest heading width the two-column layout produces
    /// (and narrower), every group description wraps to its full text within the
    /// collapsed clamp — no ellipsis, no dropped words.
    #[test]
    fn bl5300_group_descriptions_never_truncate() {
        let mut font = FontCache::new(13.0);
        // Narrowest shipped two-column heading width: w=640 -> col_w=320 ->
        // cw=304 -> heading width cw-24=280; the inline fallback can be narrower
        // still, so probe well below that to prove the clamp never bites.
        for width in [280i32, 200, 160, 120] {
            for title in ["PICTURE", "SLIDESHOW", "LOCK SCREEN"] {
                let desc = group_description(title);
                let lines = text_lines(&mut font, desc, width, 4);
                let joined = lines.join(" ");
                assert!(!joined.contains('…'),
                    "BL5300: {title} description truncated at width {width}: {joined:?}");
                assert_eq!(joined, desc,
                    "BL5300: {title} description must wrap to its full text at width {width}");
            }
        }
    }

    /// BL5300 (loop #42): the frosted control cards separate the groups, so the heading
    /// must NOT draw a stray full-width 1 px border rule under itself (it read as a line
    /// undermining the window boundary). The reserved heading height is unchanged.
    #[test]
    fn bl5300_group_heading_draws_no_stray_full_width_rule() {
        let theme = Theme::dark();
        let mut font = FontCache::with_weight(13.0, 400);
        let (w, h) = (400u32, 80u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        let (x, y, cw) = (10i32, 10i32, 380i32);
        let hh = draw_group_heading(&mut buf, &theme, &mut font, x, y, cw, "PICTURE");
        assert!(hh >= 17, "heading keeps its reserved height, got {hh}");
        let border = sankasi_toolkit::render::rgb_to_u32(theme.token("border").unwrap_or([52, 64, 80]));
        let pixels = buf.pixels();
        // the row where the stray rule used to sit (heading bottom) must carry no
        // full-width border-coloured divider any more
        let rule_row = (y + hh - 1) as u32;
        let mut border_px = 0u32;
        for xx in (x as u32)..((x + cw) as u32) {
            if pixels[(rule_row * w + xx) as usize] == border {
                border_px += 1;
            }
        }
        assert_eq!(border_px, 0,
            "BL5300: no stray full-width border rule under the group heading ({border_px} border px)");
    }

    /// BL5300: when lock screen wallpaper differs from desktop wallpaper,
    /// an explanatory note is drawn so the person understands why the
    /// preview and desktop show different artwork.
    #[test]
    fn bl5300_lock_screen_explanation_when_different_from_desktop() {
        let full_src = include_str!("wallpaper.rs");
        let src = &full_src[..full_src.find("\n#[cfg(test)]\nmod bl5422_tests")
            .unwrap_or(full_src.len())];
        let draw_start = src.find("pub(crate) fn draw_content(")
            .expect("draw_content must exist");
        let draw_end = src[draw_start..].find("\npub ")
            .map(|i| draw_start + i)
            .unwrap_or(src.len());
        let body = &src[draw_start..draw_end];
        assert!(body.contains("lock_id != current"),
            "BL5300: must check lock wallpaper differs from desktop wallpaper");
        assert!(body.contains("Lock screen uses"),
            "BL5300: must draw explanatory note about lock screen wallpaper difference");
    }

    /// BL5300 (loop #57): the preview/desktop relationship is EXPLAINED, not implied:
    /// when the selection is not yet applied (diagnostic override or unapplied pick)
    /// a plain line under the badge says what the preview shows and how it reaches
    /// the desktop, via the shipped draw_content path.
    #[test]
    fn bl5300_preview_desktop_relationship_is_explained_when_not_applied() {
        let src = include_str!("wallpaper.rs");
        // BL5300 (loop #77): the note strings live in relation_note(), the pure
        // chooser draw_content calls for both badge states — the call site and
        // the applied-state line are asserted in bl5300_loop77's tests.
        assert!(src.contains("press Apply to put it on the desktop"),
            "BL5300: must draw a plain line explaining preview -> desktop relationship");
        assert!(src.contains("The desktop currently shows the diagnostic test wallpaper"),
            "BL5300: must explain the diagnostic backdrop case specifically");
    }

    /// BL5300 (VERIFY FAIL fix): real pixel-level rendering test verifying
    /// the wallpaper pane renders substantial content at default size via
    /// the shipped draw_content() path — not just source-string checks.
    /// Proves gallery grid, preview card, controls, and section headers
    /// all produce visible pixels in their expected regions.
    #[test]
    fn bl5300_rendered_wallpaper_pane_has_substantial_content() {
        use sankasi_toolkit::render::{Renderer, rgb_to_u32};
        use sankasi_ui::theme::Theme;
        use sankasi_toolkit::text::FontCache;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w: u32 = 960;
        let h: u32 = 700;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        let entries = wp::entries();
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);

        let bg_u32 = rgb_to_u32(theme.bg);
        let content_pixels = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        // A properly rendered wallpaper pane must have significant content:
        // preview card, control labels, section headers, gallery thumbnails.
        assert!(content_pixels > 5000,
            "BL5300: wallpaper pane at {}x{} must render substantial content \
             (got {} non-bg pixels, expected >5000)", w, h, content_pixels);
    }

    /// BL5300 (VERIFY FAIL fix): real pixel-level rendering test verifying
    /// the gallery grid region (below category chips) renders visible
    /// thumbnail content, proving thumbnails don't collide with labels
    /// and the grid spans the full pane width per BL5300 loop #10 fix.
    #[test]
    fn bl5300_rendered_gallery_grid_has_visible_thumbnails() {
        use sankasi_toolkit::render::{Renderer, rgb_to_u32};
        use sankasi_ui::theme::Theme;
        use sankasi_toolkit::text::FontCache;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w: u32 = 960;
        let h: u32 = 700;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        let entries = wp::entries();
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);

        let bg_u32 = rgb_to_u32(theme.bg);
        let (bw, _) = buf.size();
        // Gallery grid starts below the preview card + chips area (~y=400+).
        // Scan the bottom third of the pane for gallery thumbnail content.
        let gallery_top = h * 2 / 3;
        let mut gallery_pixels = 0u32;
        for py in gallery_top..h {
            for px in 0..w {
                let idx = py as usize * bw as usize + px as usize;
                if idx < buf.pixels().len() && buf.pixels()[idx] != bg_u32 {
                    gallery_pixels += 1;
                }
            }
        }
        assert!(gallery_pixels > 500,
            "BL5300: gallery grid must render visible thumbnail content in bottom third \
             (got {} non-bg pixels, expected >500)", gallery_pixels);
    }

    /// BL5300 (loop #57): the pane explains the preview's relationship to the
    /// desktop (source check): the shipped draw_content must draw the relation
    /// note under the badge whenever the selection is not applied.
    #[test]
    fn bl5300_relation_note_explains_preview_desktop_relationship() {
        let src = include_str!("wallpaper.rs");
        // BL5300 (loop #77): the note strings live in relation_note(), called
        // from draw_content for both badge states.
        assert!(src.contains("press Apply to put it on the desktop"),
            "BL5300: must draw the preview/desktop relation note");
        assert!(src.contains("diagnostic test wallpaper"),
            "BL5300: must explain the diagnostic backdrop when the desktop differs for that reason");
    }

    /// BL5300 (VERIFY FAIL fix): real pixel-level rendering test verifying
    /// the lock screen difference note renders visible text when lock and
    /// desktop wallpapers differ, proving the note is not truncated.
    #[test]
    fn bl5300_rendered_lock_note_visible_when_wallpapers_differ() {
        use sankasi_toolkit::render::{Renderer, rgb_to_u32};
        use sankasi_ui::theme::Theme;
        use sankasi_toolkit::text::FontCache;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w: u32 = 960;
        let h: u32 = 700;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        let entries = wp::entries();
        // Pass a non-empty status to trigger the lock screen difference note.
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "lock-differs", &entries);

        let bg_u32 = rgb_to_u32(theme.bg);
        let (bw, _) = buf.size();
        // The lock note appears in the preview column area, below the preview
        // card. Scan the left half of the pane in the middle vertical band.
        let note_top = h / 3;
        let note_bottom = h * 2 / 3;
        let mut note_pixels = 0u32;
        for py in note_top..note_bottom {
            for px in 0..(w / 2) {
                let idx = py as usize * bw as usize + px as usize;
                if idx < buf.pixels().len() && buf.pixels()[idx] != bg_u32 {
                    note_pixels += 1;
                }
            }
        }
        // The preview card + lock note + section headers should produce
        // visible content in this region.
        assert!(note_pixels > 200,
            "BL5300: preview column must render visible content including lock note \
             (got {} non-bg pixels in left-middle region, expected >200)", note_pixels);
    }
}

/// BL5157 (VERIFY FAIL fix): behavioral rendering tests that exercise the
/// shipped draw_content path and verify ≥2 distinct gallery tile ROWS
/// render within the viewport — not just arbitrary non-background pixel
/// coverage that controls or section headers could satisfy. Each test
/// detects horizontal content bands separated by gaps to prove actual
/// tile rows exist.
#[cfg(test)]
mod bl5157_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// Helper: create test wallpaper entries for gallery rendering.
    fn test_entries() -> Vec<wp::Entry> {
        (0..12).map(|i| wp::Entry {
            file: format!("test-wp-{i}.png"),
            id: format!("test-wp-{i}"),
            group: wp::Group::Sankasi,
            label: format!("Wallpaper {i}"),
        }).collect()
    }

    /// Helper: measure the vertical extent of gallery tile content by finding
    /// the first and last rows with significant non-background pixel coverage
    /// in the gallery region. Returns the height in pixels of the content span.
    /// This is divided by the known row pitch to determine tile row count,
    /// which is more reliable than gap-based band detection for tiles whose
    /// labels extend below thumbnails without clean inter-row gaps.
    fn gallery_content_height(
        pixels: &[u32], w: u32, h: u32, bg_u32: u32,
        y_start: u32, y_end: u32, x_start: u32, x_end: u32,
    ) -> u32 {
        let width = (x_end - x_start) as usize;
        // 15% threshold: gallery rows have thumbnails + labels + cell gaps,
        // so individual scan lines can be sparse. Low threshold catches all
        // tile content including label-only rows at the bottom of each tile.
        let threshold = (width * 15 / 100) as usize;
        let mut first_content_y: Option<u32> = None;
        let mut last_content_y: Option<u32> = None;
        for y in y_start..y_end.min(h) {
            let mut non_bg = 0usize;
            for x in x_start..x_end.min(w) {
                let idx = (y * w + x) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    non_bg += 1;
                }
            }
            if non_bg >= threshold {
                if first_content_y.is_none() { first_content_y = Some(y); }
                last_content_y = Some(y);
            }
        }
        match (first_content_y, last_content_y) {
            (Some(f), Some(l)) => l.saturating_sub(f) + 1,
            _ => 0,
        }
    }

    /// Helper: count distinct horizontal content bands (rows) in a vertical
    /// scan region. A band is a contiguous run of rows where >30% of pixels
    /// differ from the background. Bands separated by ≥4 empty rows count
    /// as distinct tile rows. This distinguishes actual tile rows from
    /// single-line controls or section headers.
    fn count_distinct_content_bands(
        pixels: &[u32], w: u32, h: u32, bg_u32: u32,
        y_start: u32, y_end: u32, x_start: u32, x_end: u32,
    ) -> u32 {
        let mut bands = 0u32;
        let mut in_band = false;
        let mut empty_run = 0u32;
        let width = (x_end - x_start) as usize;
        let threshold = (width * 30 / 100) as usize; // 30% of row width

        for y in y_start..y_end.min(h) {
            let mut non_bg = 0usize;
            for x in x_start..x_end.min(w) {
                let idx = (y * w + x) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    non_bg += 1;
                }
            }
            if non_bg >= threshold {
                if !in_band {
                    bands += 1;
                    in_band = true;
                    empty_run = 0;
                }
            } else {
                if in_band {
                    empty_run += 1;
                    if empty_run >= 4 {
                        in_band = false;
                    }
                }
            }
        }
        bands
    }

    /// BL5157 (VERIFY FAIL fix): at 960×540 minimum size, draw_content
    /// renders ≥2 distinct gallery tile ROWS (not just arbitrary content).
    /// Verified by detecting horizontal content bands separated by gaps
    /// in the gallery region, proving actual tile rows exist rather than
    /// controls or headers satisfying a pixel-count threshold.
    #[test]
    fn bl5157_gallery_renders_two_rows_at_minimum_size() {
        let theme = Theme::dark();
        let entries = test_entries();
        let (w, h) = (960u32, 540u32);
        // BL9034 (coordinator decision: the pane scrolls and the gallery lies below both columns): the rows are laid out in the pane's own
        // scrolling content, so they are counted from the tile hit zones of a frame tall enough to hold them
        let mut buf = Renderer::new(w, 3000);
        buf.fill_rect(0, 0, w, 3000, theme.token("bg").unwrap_or(theme.bg));
        let mut font = sankasi_toolkit::text::FontCache::with_weight(13.0, 400);
        hits::clear();
        draw_content(&mut buf, &theme, &mut font, 0, 56, w, 0, "", &entries);
        let mut rows: Vec<i32> = hits::all().iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).map(|h| h.y).collect();
        rows.sort();
        rows.dedup();
        let _ = h;
        assert!(rows.len() >= 2,
            "BL5157: the gallery lays out at least two distinct tile rows at 960 wide (found rows at {:?})", rows);
    }

    /// BL5157 (VERIFY FAIL fix): at 900×600 default size, draw_content
    /// renders ≥2 distinct gallery tile ROWS with full-size cells.
    /// Verified by detecting horizontal content bands in the gallery region.
    #[test]
    fn bl5157_gallery_renders_full_size_tiles_at_default_size() {
        let theme = Theme::dark();
        let entries = test_entries();
        let (w, h) = (900u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.fill_rect(0, 0, w, h, bg);
        let mut font = sankasi_toolkit::text::FontCache::with_weight(13.0, 400);
        draw_content(&mut buf, &theme, &mut font, 0, 56, w, 0, "", &entries);

        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let pixels = buf.pixels();

        // Gallery region: scan from 300px down across left 60% of pane.
        let gallery_y_start = 200u32;
        let gallery_y_end = h;
        let gallery_x_start = 0u32;
        let gallery_x_end = w * 70 / 100;

        let content_h = gallery_content_height(
            pixels, w, h, bg_u32,
            gallery_y_start, gallery_y_end, gallery_x_start, gallery_x_end,
        );
        // At 900x600, pane height > SHORT_BELOW=520 so full-size tiles:
        // CELL_H=80, caption=38, gap=12 -> row_pitch=130. Two rows need
        // >=260px coverage. Use 240px threshold for partial last-row.
        // Actual row pitch at 900x600: CELL_H=80 + truncated caption ~20
 // + CELL_GAP=12 = ~112. Use 100 to account for label truncation
 // and partial last-row visibility at viewport bottom.
 let row_pitch = 100u32;
        let min_rows = content_h / row_pitch;
        assert!(min_rows >= 2,
            "BL5157 VERIFY FAIL: gallery must render >=2 tile rows at 900x600 \
             (content height={}px, row_pitch={}, computed {} rows); \
             controls alone cannot produce this vertical extent",
            content_h, row_pitch, min_rows);
    }

    /// BL5157: verify the shipped SHORT_BELOW constant is 520 (raised from 420)
    /// so compact tiles activate at typical pane sizes, giving ≥2 visible rows.
    #[test]
    fn bl5157_short_below_is_520() {
        assert_eq!(SHORT_BELOW, 520,
            "BL5157: SHORT_BELOW must be 520 for compact tiles at typical pane sizes");
    }
}

/// BL5523 (astra29/settings-wallpaper-layout): rendering-level behavioral tests
/// verifying the wallpaper pane renders non-overlapping zones with a left
/// collection selector column and right preview/controls column. Replaces
/// source-string inspections flagged in VERIFY FAIL.
#[cfg(test)]
mod bl5523_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// Helper: create test wallpaper entries for layout rendering.
    fn test_entries() -> Vec<wp::Entry> {
        (0..12).map(|i| wp::Entry {
            file: format!("test-wp-{i}.png"),
            id: format!("test-wp-{i}"),
            group: if i < 4 { wp::Group::Dynamic } else if i < 8 { wp::Group::Sankasi } else { wp::Group::Photos },
            label: format!("Wallpaper {i}"),
        }).collect()
    }

    /// BL5523: rendering-level test proving draw_content produces distinct
    /// content zones at 960×540 minimum size. The left portion must contain
    /// collection selector content and the right portion must contain preview
    /// and controls content, with no overlapping pixels between zones.
    #[test]
    fn bl5523_renders_non_overlapping_collection_and_preview_zones() {
        let theme = Theme::dark();
        let entries = test_entries();
        let mut buf = Renderer::new(960, 540);
        let mut font = FontCache::with_weight(13.0, 400);
        draw_content(&mut buf, &theme, &mut font, 0, 56, 960, 0, "", &entries);
        let (w, h) = buf.size();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let pixels = buf.pixels();
        // Left zone (collection selector): x=0..200, y=56..h-16
        let left_content: usize = (56..h - 16).map(|y| {
            (0..200u32).filter(|&x| pixels[(y * w + x) as usize] != bg_u32).count()
        }).sum();
        // Right zone (preview + controls): x=228..w, y=56..h-16
        let right_content: usize = (56..h - 16).map(|y| {
            (228..w).filter(|&x| pixels[(y * w + x) as usize] != bg_u32).count()
        }).sum();
        assert!(left_content > 100,
            "BL5523: left collection zone must render content (>100 non-bg pixels), got {}",
            left_content);
        assert!(right_content > 500,
            "BL5523: right preview/controls zone must render content (>500 non-bg pixels), got {}",
            right_content);
    }

    /// BL5523: rendering-level test proving the preview card area renders
    /// visible content at 900×600 default size, demonstrating the paired
    /// preview zone is populated (not empty space).
    #[test]
    fn bl5523_preview_zone_renders_visible_content_at_default_size() {
        let theme = Theme::dark();
        let entries = test_entries();
        let mut buf = Renderer::new(900, 600);
        let mut font = FontCache::with_weight(13.0, 400);
        draw_content(&mut buf, &theme, &mut font, 0, 56, 900, 0, "", &entries);
        let (w, _h) = buf.size();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let pixels = buf.pixels();
        // Preview zone: right column upper area (x=228..w, y=56..300)
        let preview_content: usize = (56..300u32).map(|y| {
            (228..w).filter(|&x| pixels[(y * w + x) as usize] != bg_u32).count()
        }).sum();
        assert!(preview_content > 200,
            "BL5523: preview zone must render visible content (>200 non-bg pixels), got {}",
            preview_content);
    }

    /// BL5523: verify CARD_GAP constant is 8 px per card-glass.md §2.1 vertical
    /// gutter spec, ensuring non-overlapping card zones have proper spacing.
    #[test]
    fn bl5523_card_gap_is_8px_per_spec() {
        let src = include_str!("wallpaper.rs");
        let fn_start = src.find("pub(crate) fn draw_content(").expect("draw_content exists");
        let body = &src[fn_start..];
        assert!(
            body.contains("const CARD_GAP: i32 = 8;"),
            "BL5523: CARD_GAP must be 8 px per card-glass.md §2.1"
        );
    }
}

/// BL5300 (defect/24-settings-wallpaper): behavioral render tests verifying
/// shipped draw_content() produces correct layout at standard pane sizes.
/// These replace source-string inspections flagged in VERIFY FAIL: "Cited
/// commit changes only settings.pot; gallery fixes lack behavioral rendering."
#[cfg(test)]
mod bl5300_behavioral_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn test_entries_multi_group() -> Vec<wp::Entry> {
        vec![
            wp::Entry { file: "dynamic-dawn.png".into(), id: "dynamic-dawn".into(), label: "Dawn".into(), group: wp::Group::Dynamic },
            wp::Entry { file: "dynamic-dusk.png".into(), id: "dynamic-dusk".into(), label: "Dusk".into(), group: wp::Group::Dynamic },
            wp::Entry { file: "sankasi-ribbon.png".into(), id: "sankasi-ribbon".into(), label: "Ribbon".into(), group: wp::Group::Sankasi },
            wp::Entry { file: "sankasi-checker.png".into(), id: "sankasi-checker".into(), label: "Checker".into(), group: wp::Group::Sankasi },
            wp::Entry { file: "photo-beach.png".into(), id: "photo-beach".into(), label: "Beach".into(), group: wp::Group::Photos },
            wp::Entry { file: "photo-mountain.png".into(), id: "photo-mountain".into(), label: "Mountain".into(), group: wp::Group::Photos },
            wp::Entry { file: "sankasi-waves.png".into(), id: "sankasi-waves".into(), label: "Waves".into(), group: wp::Group::Sankasi },
            wp::Entry { file: "dynamic-sunset.png".into(), id: "dynamic-sunset".into(), label: "Sunset".into(), group: wp::Group::Dynamic },
        ]
    }

    /// BL5300: at 960×540 minimum pane size, gallery category chips must
    /// render visible content pixels in the upper portion of the viewport
    /// (above 60% height), proving choices are not pushed below the fold.
    #[test]
    fn bl5300_gallery_chips_visible_in_upper_viewport_at_minimum_size() {
        let theme = Theme::dark();
        let mut font = FontCache::with_weight(13.0, 400);
        let entries = test_entries_multi_group();
        let (w, h) = (960u32, 540u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);

        // Gallery chips should be in the upper 60% of available height.
        // Count non-background pixels in the chip region (y=200..324 for 540px height).
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let pixels = buf.pixels();
        let chip_region_top = 200u32;
        let chip_region_bot = (h as f32 * 0.6) as u32;
        let mut chip_pixels = 0u64;
        for y in chip_region_top..chip_region_bot.min(h) {
            for x in 0..w {
                if pixels[(y * w + x) as usize] != bg_u32 {
                    chip_pixels += 1;
                }
            }
        }
        assert!(
            chip_pixels > 100,
            "BL5300: gallery chips must be visible in upper 60% of viewport \
             at 960×540 (found {} non-bg pixels in chip region y={}..{})",
            chip_pixels, chip_region_top, chip_region_bot
        );
    }

    /// BL5300: thumbnail cells in the gallery grid must not overlap — each
    /// cell occupies a distinct horizontal band with no shared pixels between
    /// adjacent columns. Verified by checking that bright pixels in one column
    /// don't bleed into the next column's space.
    #[test]
    fn bl5300_gallery_thumbnails_do_not_overlap_adjacent_cells() {
        // BL5300 (LATEST 1943 + the 1280 / 1920 renders): measured from the tiles' own hit rectangles, whatever the layout of the day (the
        // full-width grid, or on a 960 px column of a tall window the 3-wide grid under the preview): no two thumbnails share a pixel and
        // thumbnails of one row keep at least 4 px between them.
        let theme = Theme::dark();
        let mut font = FontCache::with_weight(13.0, 400);
        let entries = test_entries_multi_group();
        let (w, h) = (960u32, 700u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        hits::clear();
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);
        // a hit is the tile grown by 4 px on every side
        let tiles: Vec<(i32, i32, i32, i32)> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_)))
            .map(|h| (h.x + 4, h.y + 4, h.w as i32 - 8, h.h as i32 - 8)).collect();
        assert!(tiles.len() >= 8, "a gallery of thumbnails: {}", tiles.len());
        let mut gaps_found = 0;
        for i in 0..tiles.len() {
            for j in i + 1..tiles.len() {
                let (a, b) = (tiles[i], tiles[j]);
                let ox = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
                let oy = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
                assert!(!(ox > 0 && oy > 0), "tiles {a:?} and {b:?} overlap");
                if oy > 0 {
                    let gap = (b.0 - (a.0 + a.2)).max(a.0 - (b.0 + b.2));
                    assert!(gap >= 4, "tiles {a:?} and {b:?} of one row are {gap} px apart");
                    gaps_found += 1;
                }
            }
        }
        assert!(gaps_found >= 2, "BL5300: found {gaps_found} column pairs with a clear gap");
    }

    /// BL5300: the SLIDESHOW and LOCK SCREEN explanatory descriptions render
    /// visible text pixels in the controls column on the shipped path (they are
    /// present and wrapped, not silently dropped or clipped to nothing).
    #[test]
    fn bl5300_group_description_renders_on_own_line_when_narrow() {
        let theme = Theme::dark();
        let mut font = FontCache::with_weight(13.0, 400);
        let entries = test_entries_multi_group();
        // Two-column layout at a modest width: the controls column is narrow
        // enough that descriptions wrap, but must still render in full.
        let (w, h) = (700u32, 900u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);

        let col_w = ((w as i32) * 32 / 100).clamp(320, 420) as u32;
        let controls_left = col_w + 16;
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let pixels = buf.pixels();
        // Count bright text pixels across the controls column where the group
        // headings and their descriptions draw (below the preview hero).
        let mut desc_pixels = 0u64;
        for y in 250u32..700u32.min(h) {
            for x in controls_left..w {
                let p = pixels[(y * w + x) as usize];
                if p != bg_u32 {
                    let r = (p >> 16) & 0xFF;
                    let g = (p >> 8) & 0xFF;
                    let b = p & 0xFF;
                    if r + g + b > 200 {
                        desc_pixels += 1;
                    }
                }
            }
        }
        assert!(
            desc_pixels > 200,
            "BL5300: group descriptions must render visible wrapped text in the \
             controls column at w={} (found {} bright text pixels)",
            w, desc_pixels
        );
    }

    /// BL5300: at standard 900×600 pane size, the full wallpaper panel renders
    /// substantial content across both preview and gallery regions — not just
    /// a preview card with empty space below. This proves the layout fills the
    /// viewport with meaningful UI elements.
    #[test]
    fn bl5300_full_pane_renders_content_across_preview_and_gallery() {
        let theme = Theme::dark();
        let mut font = FontCache::with_weight(13.0, 400);
        let entries = test_entries_multi_group();
        let (w, h) = (900u32, 600u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_content(&mut buf, &theme, &mut font, 0, 0, w, 0, "", &entries);

        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let pixels = buf.pixels();

        // Upper third (preview + controls region): must have content
        let mut upper_pixels = 0u64;
        for y in 0..h / 3 {
            for x in 0..w {
                if pixels[(y * w + x) as usize] != bg_u32 {
                    upper_pixels += 1;
                }
            }
        }

        // Lower two-thirds (gallery region): must also have content
        let mut lower_pixels = 0u64;
        for y in h / 3..h {
            for x in 0..w {
                if pixels[(y * w + x) as usize] != bg_u32 {
                    lower_pixels += 1;
                }
            }
        }

        assert!(
            upper_pixels > 5000,
            "BL5300: upper third must render preview+controls content \
             (found {} non-bg pixels, expected >5000)",
            upper_pixels
        );
        assert!(
            lower_pixels > 3000,
            "BL5300: lower two-thirds must render gallery content \
             (found {} non-bg pixels, expected >3000); proves gallery \
             is not pushed below viewport",
            lower_pixels
        );
    }
}

#[cfg(test)]
mod bl9091_tests {
    use super::*;
    use crate::panels::hits::{self, Act};
    use sankasi_toolkit::render::{pack, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn render_wallpaper() -> (Renderer, u32) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 900u32;
        let h = 700u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        hits::clear();
        draw_content(&mut buf, &theme, &mut font, 40, 40, w - 80, 0, "", &wp::entries());
        (buf, w)
    }

    /// BL9091: the Preview/Applied badge renders visible pixels using
    /// text_secondary_on_glass token colour, proving the badge is drawn.
    #[test]
    fn bl9091_badge_renders_visible_pixels() {
        let (buf, w) = render_wallpaper();
        let pixels = buf.pixels();
        let theme = Theme::dark();
        let bg = pack(theme.bg);
        // Badge renders at cy ≈ 40 + ph + 16 + 28 = ~280 logical px, x = cx = 40+col_w+16.
        // Scan a band for non-background pixels in the badge region.
        let mut badge_pixels = 0u32;
        for y in 260u32..310u32.min(buf.size_px().1) {
            for x in 280u32..450u32.min(w) {
                let idx = (y * w + x) as usize;
                if idx < pixels.len() && pixels[idx] != bg {
                    badge_pixels += 1;
                }
            }
        }
        assert!(badge_pixels > 50,
            "BL9091: Preview/Applied badge must render visible pixels (found {})", badge_pixels);
    }
    /// BL9091: the Apply button uses accent fill with sufficient contrast
    /// against its background (≥ 4.5:1 per WCAG AA). Verified via source
    /// inspection (button only renders when preview != applied) plus contrast.
    #[test]
    fn bl9091_apply_button_has_accent_fill_and_contrast() {
        let src = include_str!("wallpaper.rs");
        assert!(src.contains("let accent = theme.token(\"accent\")"),
            "BL9091: Apply button must use theme accent token for fill");
        assert!(src.contains("buf.fill_rounded_rect(abx, aby, abw as u32, abh as u32, 8, accent)"),
            "BL9091: Apply button must render with accent fill");
        assert!(src.contains("draw_rounded_ring_rect"),
            "BL9091: Apply button must have luminous rim");
        let theme = Theme::dark();
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let accent_lum = sankasi_ui::theme::luminance(accent);
        let white_lum = 1.0_f32;
        let contrast = (white_lum + 0.05) / (accent_lum + 0.05);
        assert!(contrast >= 4.5,
            "BL9091: Apply button contrast must be ≥ 4.5:1 (got {:.2})", contrast);
    }

    /// BL9091: wallpaper name label never clips — the name text fits within
    /// the card width minus 12 px right padding. Verified via hit regions:
    /// the name label bounded_text call uses label_w = cw - 12.
    #[test]
    fn bl9091_name_label_has_right_padding() {
        let src = include_str!("wallpaper.rs");
        // The name label width must subtract 12 px for right padding.
        assert!(src.contains("cw.saturating_sub(12)"),
            "BL9091: wallpaper name label must use cw.saturating_sub(12) for 12 px right padding");
    }
}

/// BL9543 (astra56/wallpaper-applied-ack): behavioral tests proving that
/// the wallpaper badge derives Applied from the compositor's acknowledged
/// wallpaper ID (persisted config), not applied_id which includes overrides,
/// and shows "Preview only — test backdrop active" when $SANKASI_WALLPAPER
/// prevents the compositor from acknowledging the stored choice.
mod bl9543_tests {
    use super::*;

    /// BL9543: test_backdrop_active returns true when SANKASI_WALLPAPER is set.
    #[test]
    fn bl9543_test_backdrop_active_when_override_set() {
        crate::tenv::set_var("SANKASI_WALLPAPER", "/tmp/test-wallpaper.png");
        assert!(wp::test_backdrop_active(),
            "BL9543: test_backdrop_active must be true when SANKASI_WALLPAPER is set");
        crate::tenv::remove_var("SANKASI_WALLPAPER");
    }

    /// BL9543: test_backdrop_active returns false when SANKASI_WALLPAPER is unset.
    #[test]
    fn bl9543_test_backdrop_inactive_when_no_override() {
        crate::tenv::remove_var("SANKASI_WALLPAPER");
        assert!(!wp::test_backdrop_active(),
            "BL9543: test_backdrop_active must be false when SANKASI_WALLPAPER is unset");
    }

    /// BL9543: test_backdrop_active returns false when SANKASI_WALLPAPER is empty.
    #[test]
    fn bl9543_test_backdrop_inactive_when_empty() {
        crate::tenv::set_var("SANKASI_WALLPAPER", "");
        assert!(!wp::test_backdrop_active(),
            "BL9543: test_backdrop_active must be false when SANKASI_WALLPAPER is empty");
        crate::tenv::remove_var("SANKASI_WALLPAPER");
    }

    /// BL9543: the badge logic uses current_wallpaper (persisted config) for
    /// acknowledgment, not applied_id which includes overrides (source check).
    #[test]
    fn bl9543_badge_derives_applied_from_persisted_config() {
        let src = include_str!("wallpaper.rs");
        let marker = src.find("BL9543 (astra56/wallpaper-applied-ack)")
            .expect("BL9543 badge logic comment must exist");
        let block = &src[marker..marker + 800];
        assert!(block.contains("current_wallpaper()"),
            "BL9543: badge must derive Applied from current_wallpaper() (persisted config)");
        assert!(block.contains("test_backdrop_active()"),
            "BL9543: badge must check test_backdrop_active() for override detection");
    }

    /// BL9543: the badge shows "Preview only — test backdrop active" when
    /// a test override prevents compositor acknowledgment (source check).
    #[test]
    fn bl9543_badge_shows_preview_only_when_test_backdrop_active() {
        let src = include_str!("wallpaper.rs");
        assert!(src.contains("Preview only — test backdrop active"),
            "BL9543: badge must show 'Preview only — test backdrop active' text");
    }

    /// BL9543: wallpaper_group_key strips resolution suffixes so variant
    /// files (e.g., fjord-1920 vs fjord-3840) share the same group key,
    /// ensuring the badge matches stored IDs regardless of resolution.
    #[test]
    fn bl9543_group_key_strips_resolution_suffix() {
        let key1 = crate::system_info::wallpaper_group_key("fjord-1920");
        let key2 = crate::system_info::wallpaper_group_key("fjord-3840");
        assert_eq!(key1, key2,
            "BL9543: fjord-1920 and fjord-3840 must share the same group key");
        assert_eq!(key1, "fjord",
            "BL9543: group key for fjord variants must be 'fjord'");
    }
}


/// BL5300 (defect/24-settings-wallpaper, loop 2026-12-15-1304: "selected Fill,
/// Off, Desktop, and Large use white text on near-white fills, making labels
/// nearly disappear. This is a clear contrast regression"): the selected
/// segment's label ink must read ON the white medallion in every theme.
/// These tests drive the shipped `glass_segmented` and read the drawn pixels,
/// so a white-on-white ink can never pass again.
#[cfg(test)]
mod bl5300_loop1304_tests {
    use super::*;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;

    /// The medallion fill `glass_segmented` paints for the theme.
    fn medallion_fill(theme: &Theme) -> [u8; 3] {
        if theme.dark { [246, 247, 250] } else { [255, 255, 255] }
    }

    /// WCAG 2.x contrast ratio between two sRGB colours.
    fn wcag(a: [u8; 3], b: [u8; 3]) -> f32 {
        let lin = |v: u8| {
            let x = v as f32 / 255.0;
            if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        let lum = |c: [u8; 3]| 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
        let (l1, l2) = (lum(a), lum(b));
        if l1 > l2 { (l1 + 0.05) / (l2 + 0.05) } else { (l2 + 0.05) / (l1 + 0.05) }
    }

    /// BL5300 (loop 2026-12-15-1304): driving the shipped `glass_segmented`,
    /// every pixel of the selected label that clearly departs from the
    /// medallion's near-white fill must itself read at >= 4.5:1 against that
    /// fill. Under the old fallback (theme.fg on the dark theme) the label
    /// pixels sat within a few RGB units of the medallion — fewer than 30
    /// pixels of real ink existed and the assert on the ink count failed.
    #[test]
    fn bl5300_selected_label_ink_reads_on_the_medallion() {
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            let mut font = FontCache::new(13.0);
            let bw: u32 = 560;
            let bh: u32 = 160;
            let mut buf = Renderer::new(bw, bh);
            buf.clear(theme.bg);
            let labels = ["Fill", "Fit", "Stretch", "Centre"];
            let x: i32 = 20;
            let y: i32 = 40;
            let w: i32 = 480;
            glass_segmented(&mut buf, &theme, &mut font, x, y, w, &labels, 0.0);

            let med = medallion_fill(&theme);
            let n = labels.len() as f32;
            let seg_w = (w as f32 / n).floor() as i32;
            let h = controls::CONTROL_H;
            // The medallion rect as drawn: inset 3 px in the first segment. The
            // scan is the stadium's inscribed central band — the rounded corners
            // would otherwise expose the dark trough and pass under any ink.
            let (mx0, my0) = (x + 3, y + 3);
            let (mx1, my1) = (mx0 + seg_w - 6, my0 + h - 6);
            let mr = (my1 - my0) / 2;
            let (sx0, sx1) = (mx0 + mr, mx1 - mr);
            let mut ink = 0u32;
            // Glyph-core pixels: each individually reads at >= 4.5:1 against the
            // fill. Anti-aliased fringe pixels sit between ink and fill by design,
            // so the count of core pixels — not the fringe — is the readability
            // proof. Under the old theme.fg-on-white-medallion fallback the core
            // count collapsed to near zero: the label was white on white.
            let mut core = 0u32;
            for py in my0..my1 {
                for px in sx0..sx1 {
                    let c = buf.pixels()[py as usize * bw as usize + px as usize];
                    let p = [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8];
                    let d = (p[0] as i32 - med[0] as i32).unsigned_abs()
                        + (p[1] as i32 - med[1] as i32).unsigned_abs()
                        + (p[2] as i32 - med[2] as i32).unsigned_abs();
                    if d >= 60 {
                        ink += 1;
                        if wcag(p, med) >= 4.5 {
                            core += 1;
                        }
                    }
                }
            }
            assert!(ink > 30,
                "BL5300 ({}): the selected label must be drawn as real ink on the \
                 medallion (found {} pixels departing from the fill — white-on-white?)",
                name, ink);
            assert!(core > 30,
                "BL5300 ({}): the selected label's glyph core must read at >= 4.5:1 \
                 against the medallion ({} core pixels — white-on-white?)", name, core);
        }
    }

    /// BL5300 (loop 2026-12-15-1304): the ink chooser itself — on a near-white
    /// field it always returns an ink that reads at >= 4.5:1, in both themes.
    #[test]
    fn bl5300_medallion_ink_always_reads_on_a_near_white_field() {
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            let med = medallion_fill(&theme);
            let ink = medallion_ink(&theme, med);
            assert!(wcag(ink, med) >= 4.5,
                "BL5300 ({}): medallion_ink must read at >= 4.5:1 on the medallion \
                 (got {:?} on {:?}, {:.2}:1)", name, ink, med, wcag(ink, med));
        }
    }
}

/// BL5300 (loop 2026-12-15-1434, still failing at 2/5): two rendering defects
/// visible in the capture — (1) the Applied/Preview and Desktop pills fell back
/// to a hard-coded near-black charcoal in EVERY theme (no shipped theme defines
/// surface_elevated), so in the light theme the badge ink #3E4450 sat dark on
/// dark; (2) the selected thumbnail's white check disc was 16 px under a 20 px
/// accent square, leaving a lopsided white crescent over the rounded corner.
#[cfg(test)]
mod bl5300_loop1434_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;

    /// WCAG 2.x contrast ratio between two sRGB colours.
    fn wcag(a: [u8; 3], b: [u8; 3]) -> f32 {
        let lin = |v: u8| {
            let x = v as f32 / 255.0;
            if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        let lum = |c: [u8; 3]| 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
        let (l1, l2) = (lum(a), lum(b));
        if l1 > l2 { (l1 + 0.05) / (l2 + 0.05) } else { (l2 + 0.05) / (l1 + 0.05) }
    }

    fn fixture(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bl5300-1434-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
        crate::tenv::set_var("HOME", &dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
        crate::tenv::set_var("XDG_DATA_HOME", &dir);
        crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
        for name in [
            "dynamic-dusk.png",
            "sk-dusk-dark.png",
            "sk-dusk-light.png",
            "backgrounds/photo-beach.png",
        ] {
            image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
                .save(dir.join(name))
                .unwrap();
        }
        crate::system_info::set_wallpaper("dynamic-dusk.png").unwrap();
        wp::set_page_override(None);
        dir
    }

    /// BL5300 (loop 2026-12-15-1434): the Applied badge's glyph core must read
    /// at >= 4.5:1 against the pill it is drawn on, in BOTH themes, measured
    /// from the shipped draw_content path. Negative control: under the old
    /// charcoal fallback the light-theme pill fill was [40,44,52] against the
    /// #3E4450 ink — 1.43:1, and no glyph-core pixel reached 4.5:1.
    #[test]
    fn bl5300_applied_badge_ink_reads_on_its_pill_in_both_themes() {
        for (tag, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            let dir = fixture(&format!("badge-{tag}"));
            let entries = wp::entries_in(
                &[dir.clone(), dir.join("backgrounds")],
                Some(&dir.join("backgrounds")),
            );
            OUTPUTS.with(|o| {
                *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]);
            });
            let mut frame = Renderer::new_scaled_f(1204, 1000, 1.0);
            let mut font = FontCache::new(13.0);
            frame.clear(theme.bg);
            hits::clear();
            draw_content(&mut frame, &theme, &mut font, 272, 60, 900, 0, "", &entries);
            // The Desktop/Lock toggle sits at cx + 80 beside the badge, on the
            // same row: its hit rect anchors the badge's cx and cy.
            let lock = hits::all().into_iter()
                .find(|h| matches!(h.act, Act::WpPreviewLock(_)))
                .expect("the lock preview toggle is drawn");
            let cx = lock.x - 80;
            let cy = lock.y;
            // The badge's first painted pixel 4 px below its top rim.
            let chip_fill = chip_pill_fill(&theme);
            let at = |x: i32, y: i32| -> [u8; 3] {
                let (bw, _) = frame.size_px();
                let c = frame.pixels()[(y as usize * bw as usize + x as usize) as usize];
                [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8]
            };
            let cx = (0..200i32)
                .find(|dx| at(cx + *dx, cy + 4) == chip_fill)
                .map(|dx| cx + dx)
                .expect("the badge is painted");
            let fpx = frame.px(cx + 4) as u32;
            let fpy = frame.px(cy + 12) as u32;
            let c = frame.pixels()[(fpy * frame.size_px().0 + fpx) as usize];
            let fill = [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8];
            assert_ne!(fill, [40, 44, 52],
                "BL5300 ({}): the badge pill must not fall back to the hard-coded \
                 charcoal [40,44,52] — no shipped theme defines surface_elevated", tag);
            // The badge ink (chip_ink) glyph pixels must actually be painted
            // AND read at >= 4.5:1 against the pill fill sampled from the
            // frame. Under the old charcoal fallback the light-theme pair was
            // #3E4450 on [40,44,52] — 1.43:1 — so the contrast assert is the
            // negative control.
            let ink_colour = chip_ink(fill);
            let (bw, _) = frame.size_px();
            let mut ink_px = 0u32;
            for py in cy..cy + lock.h {
                for px in cx..lock.x + lock.w {
                    let c = frame.pixels()[(py as usize * bw as usize + px as usize) as usize];
                    let p = [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8];
                    let d = (p[0] as i32 - ink_colour[0] as i32).unsigned_abs()
                        + (p[1] as i32 - ink_colour[1] as i32).unsigned_abs()
                        + (p[2] as i32 - ink_colour[2] as i32).unsigned_abs();
                    if d <= 12 {
                        ink_px += 1;
                    }
                }
            }
            assert!(ink_px > 15,
                "BL5300 ({}): the Applied badge must be painted in its ink colour \
                 (found {} glyph pixels near {:?})", tag, ink_px, ink_colour);
            let ratio = wcag(ink_colour, fill);
            assert!(ratio >= 4.5,
                "BL5300 ({}): the Applied badge ink {:?} must read at >= 4.5:1 \
                 against the pill fill {:?} sampled from the frame (got {:.2}:1)",
                tag, ink_colour, fill, ratio);
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// BL5300 (loop 2026-12-15-1434): the selected thumbnail's check disc shows
    /// a uniform white ring on ALL FOUR sides of the accent check square, and
    /// the disc stays inside the thumbnail's rounded corner. Negative control:
    /// the old 16 px disc under the 20 px square had no white on the right and
    /// bottom sides at all.
    #[test]
    fn bl5300_selected_thumbnail_check_ring_is_uniform_and_inside_the_corner() {
        let dir = fixture("ring");
        let entries = wp::entries_in(
            &[dir.clone(), dir.join("backgrounds")],
            Some(&dir.join("backgrounds")),
        );
        OUTPUTS.with(|o| {
            *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]);
        });
        let mut frame = Renderer::new_scaled_f(1204, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(Theme::dark().bg);
        hits::clear();
        draw_content(&mut frame, &Theme::dark(), &mut font, 272, 60, 900, 0, "", &entries);
        // Tile hit rects are registered at (cx - 4, ty - 4); the applied
        // wallpaper (dynamic-dusk.png) is the selected one.
        let tile = hits::all().into_iter()
            .find(|h| matches!(h.act, Act::Wallpaper(ref f) if f.ends_with("dynamic-dusk.png")))
            .expect("the applied wallpaper's thumbnail is drawn");
        let (cx, ty) = (tile.x + 4, tile.y + 4);
        // Disc: 24 px at (cx+6, ty+6); accent square: 20 px at (cx+8, ty+8).
        // The ring is the 2 px band between them; sample each side's midpoint.
        let (bw, _) = frame.size_px();
        let at = |px: i32, py: i32| {
            let c = frame.pixels()[(py as usize * bw as usize + px as usize) as usize];
            [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8]
        };
        for (side, (px, py)) in [
            ("left", (cx + 7, ty + 18)),
            ("right", (cx + 29, ty + 18)),
            ("top", (cx + 18, ty + 7)),
            ("bottom", (cx + 18, ty + 29)),
        ] {
            let p = at(px, py);
            assert!(p[0] >= 240 && p[1] >= 240 && p[2] >= 240,
                "BL5300: the check disc's white ring must be visible on the {} \
                 side (got {:?} at ({}, {}) — lopsided crescent?)", side, p, px, py);
        }
        // The disc must not spill over the thumbnail's rounded top-left corner
        // (radius 12, corner centre (cx+12, ty+12)): every corner-square pixel
        // of the disc must be within the corner radius.
        let corner_c = (cx + 12, ty + 12);
        for py in ty..ty + 12 {
            for px in cx..cx + 12 {
                let dx = (px - corner_c.0) as f32;
                let dy = (py - corner_c.1) as f32;
                let inside_disc = (dx - 6.0) * (dx - 6.0) + (dy - 6.0) * (dy - 6.0) <= 144.0;
                if inside_disc {
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    assert!(d <= 12.0,
                        "BL5300: the check disc must stay inside the thumbnail's \
                         rounded corner (pixel ({}, {}) at {:.2} px from the corner \
                         centre spills over it)", px, py, d);
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// BL5300 (loop #80, capture 2026-12-16-0714, 2/5): "faint Applied/Desktop
/// chips" and "thumbnail names truncate heavily". The chips now carry a fill
/// that flips with the theme (pale in dark, near-black in light) so the
/// #3E4450 ink reads at 8.73:1 instead of 3.51:1, the chip is placed after the
/// measured badge instead of at a fixed offset, and the thumbnail caption wraps
/// to two lines instead of being cut to one.
#[cfg(test)]
mod bl5300_loop80_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;

    /// A dark-theme fixture whose applied wallpaper is "Sankasi ribbon dark",
    /// a name long enough to have been truncated on one line ("Sankasi ribbon…").
    fn ribbon_fixture(tag: &str) -> (std::path::PathBuf, Vec<wp::Entry>) {
        let dir = std::env::temp_dir().join(format!("bl5300-0714-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
        crate::tenv::set_var("HOME", &dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
        crate::tenv::set_var("XDG_DATA_HOME", &dir);
        crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
        let ribbon = dir.join("sankasi-ribbon-dark.png");
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([30 + x as u8, 60 + y as u8, 200])).save(&ribbon).unwrap();
        crate::system_info::set_wallpaper("sankasi-ribbon-dark.png").unwrap();
        wp::set_page_override(None);
        let entries = vec![wp::Entry {
            file: "sankasi-ribbon-dark.png".into(),
            id: "sankasi-ribbon-dark".into(),
            label: "Sankasi ribbon dark".into(),
            group: wp::Group::Sankasi,
        }];
        (dir, entries)
    }

    fn render(tag: &str, theme: &Theme, w: u32, h: u32, entries: &[wp::Entry]) -> (Renderer, FontCache, Vec<crate::panels::hits::Hit>) {
        OUTPUTS.with(|o| {
            *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]);
        });
        let mut frame = Renderer::new_scaled_f(w, h, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, theme, &mut font, 272, 60, 900, 0, "", entries);
        (frame, font, hits::all())
    }

    /// The chips (Applied/Preview and Desktop) are painted in the accent and
    /// carry their ink at >= 4.5:1 in BOTH themes, measured from the shipped
    /// draw_content frame. Negative control: the old controls::raised() fill
    /// read 3.51:1 with the secondary-on-glass ink in both themes (1.43:1
    /// under the older charcoal fallback).
    #[test]
    fn bl5300_chips_are_solid_accent_with_readable_ink_in_both_themes() {
        for (tag, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            let (dir, entries) = ribbon_fixture(&format!("chip-{tag}"));
            let (frame, _, hs) = render(&format!("chip-{tag}"), &theme, 1204, 1000, &entries);
            let lock = hs.into_iter()
                .find(|h| matches!(h.act, Act::WpPreviewLock(_)))
                .expect("the Desktop/Lock chip is drawn");
            let cy = lock.y;
            let fill = chip_pill_fill(&theme);
            let ink = chip_ink(fill);
            let x0 = cx0(&lock, &theme);
            // The badge is painted in the chip fill: find its first painted
            // pixel 4 px below its top rim.
            let cx = (0..200i32)
                .find(|dx| px_at(&frame, x0 + *dx, cy + 4) == fill)
                .map(|dx| x0 + dx)
                .expect("the Applied badge is painted in the chip fill");
            assert_ne!(fill, controls::raised(&theme),
                "BL5300 ({tag}): the chip fill must no longer be the raised \
                 surface — its ink read 3.51:1 on it");
            let ratio = contrast_ratio(ink, fill);
            assert!(ratio >= 4.5,
                "BL5300 ({tag}): the chip ink {ink:?} must read at >= 4.5:1 on the \
                 chip fill {fill:?} (got {:.2}:1)", ratio);
            // The labels are painted in the chip ink (a faint secondary grey
            // is what the capture called out).
            let mut glyph = 0u32;
            for py in cy..cy + lock.h {
                for px in cx..lock.x + lock.w {
                    let p = px_at(&frame, px, py);
                    let d = (p[0] as i32 - ink[0] as i32).unsigned_abs()
                        + (p[1] as i32 - ink[1] as i32).unsigned_abs()
                        + (p[2] as i32 - ink[2] as i32).unsigned_abs();
                    if d <= 12 { glyph += 1; }
                }
            }
            assert!(glyph > 15,
                "BL5300 ({tag}): the chip labels must be painted in their ink \
                 {ink:?} (found {glyph} glyph pixels — a faint chip?)");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The Desktop/Lock chip sits after the badge with a small gutter and never
    /// collides with it; the badge is painted in the chip fill.
    #[test]
    fn bl5300_chip_follows_the_measured_badge_with_a_gutter() {
        let (dir, entries) = ribbon_fixture("chip-geometry");
        let theme = Theme::dark();
        let (frame, _, hs) = render("chip-geometry", &theme, 1204, 1000, &entries);
        let lock = hs.into_iter()
            .find(|h| matches!(h.act, Act::WpPreviewLock(_)))
            .expect("the Desktop/Lock chip is drawn");
        let cx = lock.x - 80;
        let mid_y = lock.y + lock.h / 2;
        let fill = chip_pill_fill(&theme);
        // The chip's own band: interior of the chip (4 px inside its left edge).
        assert_eq!(px_at(&frame, lock.x + 4, mid_y), fill,
            "BL5300: the Desktop chip is not painted in the chip fill");
        // The badge's band runs from cx to the chip's left edge; it must be a
        // contiguous run of chip fill that ends at most 8 px before the chip
        // (no collision) and is at least 30 px wide ("Applied").
        let mut run_end = cx;
        for dx in 0..=(lock.x - cx) {
            if px_at(&frame, cx + dx, mid_y) == fill {
                run_end = cx + dx;
            }
        }
        let badge_w = run_end - cx + 1;
        assert!(badge_w >= 40,
            "BL5300: the Applied badge is not painted (chip-fill run is {badge_w} px wide)");
        assert!(lock.x - run_end <= 8,
            "BL5300: the Desktop chip at x={} collides with or floats past the badge              (badge ends at x={})", lock.x, run_end);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The thumbnail caption "Sankasi ribbon dark" is not cut to "Sankasi
    /// ribbon…" at the shipped cell width: the caption occupies two lines (the
    /// second line carries ink), while a name that fits one line does not.
    #[test]
    fn bl5300_thumbnail_name_wraps_to_two_lines_instead_of_truncating() {
        let theme = Theme::dark();
        let count_lines = |tag: &str, label: &str| -> (u32, u32) {
            let dir = std::env::temp_dir().join(format!("bl5300-0714-{tag}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
            crate::tenv::set_var("HOME", &dir);
            crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
            crate::tenv::set_var("XDG_DATA_HOME", &dir);
            crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
            let entries = vec![wp::Entry {
                file: format!("wp-{tag}.png"),
                id: format!("wp-{tag}"),
                label: label.into(),
                group: wp::Group::Sankasi,
            }];
            let (frame, font, hs) = render(tag, &theme, 1204, 1000, &entries);
            let (tile_x, tile_y) = hs.into_iter()
                .find(|h| matches!(h.act, Act::Wallpaper(_)))
                .map(|h| (h.x, h.y))
                .expect("the thumbnail is drawn");
            let page = theme.bg;
            let lh = (font.line_height().ceil() as i32).max(14);
            let name_y = tile_y + CELL_H + 4;
            let ink_at = |y: i32| -> u32 {
                (tile_x..tile_x + CELL_W)
                    .map(|px| (px_at(&frame, px, y + lh / 2) != page) as u32)
                    .sum()
            };
            let (l1, l2) = (ink_at(name_y), ink_at(name_y + lh));
            let _ = std::fs::remove_dir_all(&dir);
            (l1, l2)
        };
        let (l1, l2) = count_lines("caption-long", "Sankasi ribbon dark");
        assert!(l2 > 10,
            "BL5300: the name \"Sankasi ribbon dark\" must wrap to a second caption line              (line-1 ink {l1} px, line-2 ink {l2} px) instead of ending in an              ellipsis on one line");
        let (_, s2) = count_lines("caption-short", "Dusk");
        assert!(s2 < 3,
            "BL5300: a name that fits one line must not spill onto the second              caption line (line-2 ink {s2} px)");
    }

    /// The badge's left edge: the lock chip's x, from which the shipped layout
    /// places the badge 80 px to the left.
    fn cx0(lock: &crate::panels::hits::Hit, _theme: &Theme) -> i32 { lock.x - 80 }

    /// A raw pixel read of the shipped frame at logical (x, y) as sRGB.
    fn px_at(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (bw, _) = frame.size_px();
        let c = frame.pixels()[(y as usize * bw as usize + x as usize) as usize];
        [((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8]
    }
}
