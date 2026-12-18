//! BL10056: drawing the Discover sections (v3_sections holds their apps and geometry, shared with the click handling).

use std::cell::RefCell;

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::browse_model as bm;
use crate::state::StoreState;
use crate::store_core::appstream::AppInfo;
use crate::v3_sections::*;

/// A tile's one line: the app's own summary in plain words, else its category.
pub fn subtitle(app: &AppInfo) -> String {
    let s = crate::ui_browse::plain_summary(&app.summary);
    let s = s.trim().trim_end_matches('.').trim();
    if !s.is_empty() {
        return s.to_string();
    }
    let cats: Vec<String> = app.categories.iter().filter_map(|c| crate::store_core::catalog::map_to_freedesktop_category(c)).map(str::to_string).collect();
    cats.first().cloned().unwrap_or_else(|| "App".to_string())
}

// ─── What a frame drew (the tests read it) ─────────────────────────────────

/// One tile as drawn: its section, the text on it, whether a real icon image was painted, its capsule label and rect.
#[derive(Clone, Debug)]
pub struct DrawnTile {
    pub section: String,
    pub name: String,
    pub subtitle: String,
    pub icon: bool,
    pub button: String,
    pub rect: (i32, i32, i32, i32),
}

thread_local! {
    static DRAWN: RefCell<(Vec<String>, Vec<DrawnTile>)> = const { RefCell::new((Vec::new(), Vec::new())) };
    static FONTS: RefCell<Vec<((u32, u16), FontCache)>> = const { RefCell::new(Vec::new()) };
}

/// The section headers and tiles the last Discover frame on this thread drew.
pub fn last_drawn() -> (Vec<String>, Vec<DrawnTile>) {
    DRAWN.with(|d| d.borrow().clone())
}

/// BL5293 (loop #77): the tile name's size — the largest of 13/12/11 px (times the role scale `k`) whose
/// *measured* width fits the `tw` column; 11 px is the floor, below which the name ellipsises. Every step
/// is measured, not assumed: the shipped face's hinting is not monotonic, so 11 px can render wider than
/// 12 px for some strings.
pub(crate) fn tile_name_size(name: &str, tw: i32, k: f32) -> f32 {
    let fits = |size: f32| {
        let mut f = FontCache::with_weight(size * k, 600);
        f.measure(name).ceil() as i32 <= tw
    };
    for size in [13.0f32, 12.0, 11.0] {
        if fits(size) {
            return size;
        }
    }
    11.0
}


#[cfg(test)]
mod bl5293_loop77_tests {
    //! BL5293 (loop #77): the Discover toolbar's two symbols are vector glyphs in the primary ink,
    //! and a tile's name shrinks (13 -> 12 -> 11 px) before it truncates. Measured on the painted
    //! pixels and on the shipped font metrics, in the light and dark look alike (solid, no glass).

    use super::*;
    use crate::v3_discover::{toolbar_person_glyph, toolbar_slider_glyph};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn u32_to_rgb(p: u32) -> [u8; 3] {
        [(p >> 16) as u8, (p >> 8) as u8, (p & 0xFF) as u8]
    }

    /// The two header controls carry vector glyphs — the settings button a three-line slider, the
    /// account button a person silhouette — drawn inside their 16 px box in the primary ink in both
    /// looks, with nothing painted outside the box.
    #[test]
    fn bl5293_the_toolbar_symbols_are_vector_glyphs_in_both_looks() {
        for theme in [Theme::dark(), Theme::light()] {
            let glyph = |draw: fn(&mut Renderer, i32, i32, [u8; 3])| {
                let mut buf = Renderer::new(48, 48);
                buf.clear(theme.bg);
                draw(&mut buf, 16, 16, theme.fg);
                let (w, _) = buf.size();
                let w = w as usize;
                let near = |x: usize, y: usize| {
                    let c = u32_to_rgb(buf.pixels()[y * w + x]);
                    (0..3).all(|k| (c[k] as i32 - theme.fg[k] as i32).abs() <= 96)
                };
                // the box is (16,16)..(32,32): strong ink only inside it (1 px AA allowance)
                let mut outside = 0;
                let mut inside = 0;
                let mut rows = [0usize; 4];
                for y in 12..36 {
                    for x in 12..36 {
                        if near(x, y) {
                            if x >= 15 && x < 33 && y >= 15 && y < 33 {
                                inside += 1;
                                rows[((y - 16) / 4) as usize] += 1;
                            } else {
                                outside += 1;
                            }
                        }
                    }
                }
                assert!(inside > 40, "{:?}: the glyph drew too little ink ({inside} px)", theme.dark);
                assert_eq!(outside, 0, "{:?}: the glyph paints outside its box ({outside} px)", theme.dark);
                (rows, inside)
            };
            // the slider: three lines — ink in the top, middle and bottom thirds of the box
            let (rows, _) = glyph(toolbar_slider_glyph);
            assert!(rows[0] > 4 && rows[1] > 4 && rows[2] > 4,
                "{:?}: the settings glyph is not three lines (ink rows {rows:?})", theme.dark);
            // the person: a head disc over shoulders — ink in both halves of the box
            let (rows, _) = glyph(toolbar_person_glyph);
            let top: usize = rows[0] + rows[1];
            let bottom: usize = rows[2] + rows[3];
            assert!(top > 8 && bottom > 8,
                "{:?}: the account glyph is not a head over shoulders (ink rows {rows:?})", theme.dark);
        }
    }

    /// A tile name takes the largest of 13/12/11 px semibold whose measured width fits the column, so a
    /// long name reads at 12 px instead of clipping at 13; only a name that fits no step is ellipsised.
    #[test]
    fn bl5293_tile_names_shrink_before_they_truncate() {
        let name = "A Very Long Application Name That Will Not Fit";
        let width = |s: f32| {
            let mut f = FontCache::with_weight(s, 600);
            f.measure(name).ceil() as i32
        };
        let (w13, w12, w11) = (width(13.0), width(12.0), width(11.0));
        // a column that fits the 12-px rendering but not 13 px picks 12 (not 11, which may be wider)
        assert!(w13 > w12, "the test name must fit at 12 px but not 13: {w13}/{w12}");
        assert_eq!(tile_name_size(name, w12, 1.0), 12.0, "a column that fits only at 12 px takes 12 px");
        // a very narrow column floors at 11 (draw_tile then ellipsises)
        assert_eq!(tile_name_size(name, w12.min(w13.min(w11)) - 1, 1.0), 11.0, "a column below every size floors at 11 px");
        // a short name at the shipped column keeps the full 13 px
        let mut short = FontCache::with_weight(13.0, 600);
        let short_w = short.measure("Firefox").ceil() as i32;
        assert_eq!(tile_name_size("Firefox", short_w, 1.0), 13.0, "a name that fits keeps 13 px");
        // and the shrink helps a long real-world name: one that clips at 13 px reads in full at 12
        let long = "System Monitor - Process Viewer";
        let mut f13 = FontCache::with_weight(13.0, 600);
        let mut f12 = FontCache::with_weight(12.0, 600);
        let (l13, l12) = (f13.measure(long).ceil() as i32, f12.measure(long).ceil() as i32);
        assert!(l13 > l12, "the long name must be narrower at 12 px than 13: {l13}/{l12}");
        assert_eq!(tile_name_size(long, l12, 1.0), 12.0, "a column that fits the long name only at 12 px takes 12 px");
    }
}

fn with_font<R>(size: f32, weight: u16, f: impl FnOnce(&mut FontCache) -> R) -> R {
    let key = ((size * 64.0).round() as u32, weight);
    let mut font = FONTS
        .with(|c| {
            let mut c = c.borrow_mut();
            c.iter().position(|(k, _)| *k == key).map(|i| c.swap_remove(i).1)
        })
        .unwrap_or_else(|| FontCache::with_weight(size, weight));
    let r = f(&mut font);
    FONTS.with(|c| c.borrow_mut().push((key, font)));
    r
}

fn ellipsize(font: &FontCache, text: &str, max_w: i32) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if font.measure(text).ceil() as i32 <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && font.measure(&format!("{s}\u{2026}")).ceil() as i32 > max_w {
        s.pop();
    }
    format!("{}\u{2026}", s.trim_end())
}

// ─── Drawing ────────────────────────────────────────────────────────────────

/// Draw every section under the hero. `scroll` holds the page scroll and any banner shift; `view_bottom` is the lowest row
/// content may use (the footer is below it). Tiles cut by the top or the bottom of the view are not drawn half.
#[allow(clippy::too_many_arguments)]
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &FontCache, state: &StoreState, window_w: u32, scroll: i32, view_top: i32, view_bottom: i32, now: std::time::Instant) {
    let sections = state.v3_sections();
    let counts: Vec<usize> = sections.iter().map(|s| s.apps.len()).collect();
    let tops = tops(&counts, window_w, scroll);
    let k = font.role_scale();
    let fg = theme.token("text_primary").unwrap_or(theme.fg);
    let (_, secondary_tone) = crate::design::tones(theme);
    let secondary = crate::design::mix(secondary_tone, fg, 0.35);
    let accent = theme.token("link").or(theme.token("accent")).unwrap_or(theme.accent);
    let mut headers = Vec::new();
    let mut drawn = Vec::new();
    let inside = |y: i32, h: i32| y >= view_top && y + h <= view_bottom;
    for (section, &top) in sections.iter().zip(&tops) {
        // the header: 22 pt bold title, See All at the right
        if inside(top, HEADER_H) {
            headers.push(section.title.to_string());
            with_font(22.0 * k, 700, |f| {
                let y = top + (HEADER_H - f.line_height().round() as i32) / 2;
                sankasi_toolkit::text::draw_text_top(buf, f, bm::v3_content_x(), y, section.title, fg);
            });
            let (sx, sy, sw, sh) = see_all_rect(window_w, top);
            crate::design::register_focus_button(buf, sx, sy, sw, sh, "See All", true);
            let hover = sankasi_toolkit::hover::level(buf, (sx, sy, sw, sh), theme.reduce_motion);
            with_font(13.0 * k, 400, |f| {
                let tw = f.measure("See All").ceil() as i32;
                let ink = crate::design::mix(accent, fg, 0.25 * hover);
                sankasi_toolkit::text::draw_text_top(buf, f, sx + sw - tw, sy + (sh - f.line_height().round() as i32) / 2, "See All", ink);
            });
        }
        let n = shown(section.apps.len(), window_w);
        let c = cols(window_w);
        for (i, app) in section.apps.iter().take(n).enumerate() {
            let t = tile_rect(i, window_w, top);
            if !inside(t.1, t.3) {
                continue;
            }
            drawn.push(draw_tile(buf, theme, k, state, section.title, app, t, fg, secondary, accent, now));
            // a hairline between the rows, under the text (as the App Store's lockup lists)
            if i / c + 1 < rows_of(section.apps.len(), window_w) as usize {
                let lx = t.0 + ICON + 12;
                let ly = t.1 + t.3 + ROW_GAP / 2;
                crate::design::blend_rounded(buf, lx, ly, t.2 - ICON - 12, 1, 0.0, fg, 0.10);
            }
        }
    }
    DRAWN.with(|d| *d.borrow_mut() = (headers, drawn));
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(
    buf: &mut Renderer,
    theme: &Theme,
    k: f32,
    state: &StoreState,
    section: &str,
    app: &AppInfo,
    t: (i32, i32, i32, i32),
    fg: [u8; 3],
    secondary: [u8; 3],
    accent: [u8; 3],
    now: std::time::Instant,
) -> DrawnTile {
    let (x, y, w, h) = t;
    // the whole tile opens the app's page: a soft wash on hover
    crate::design::register_focus_button(buf, x, y, w - BUTTON_W - 8, h, &app.name, true);
    let hover = sankasi_toolkit::hover::level(buf, (x - 6, y, w - BUTTON_W - 2, h), theme.reduce_motion);
    if hover > 0.0 {
        crate::design::blend_rounded(buf, x - 6, y + 2, w - BUTTON_W - 2, h - 4, 12.0, fg, 0.06 * hover);
    }
    // the icon: the app's own from the icon cache; its category's tile or the generic app icon when it has none;
    // a neutral rounded square only while nothing resolves (the cache is still being filled)
    let (ix, iy, isz, _) = icon_rect(t);
    let px = (isz as f32 * buf.scale_f()).ceil() as u32;
    let img = crate::icon_loader::first_icon(&icon_names(app), px)
        .or_else(|| crate::icon_loader::category_tile(&app.categories.iter().cloned().collect::<Vec<_>>(), px))
        .or_else(|| crate::icon_loader::generic_icon(px));
    let icon = match img {
        Some(rc) => {
            let (iw, ih, rgba) = &*rc;
            crate::ui_browse::blit_rgba_fit(buf, ix, iy, isz as u32, isz as u32, *iw, *ih, rgba);
            true
        }
        None => {
            crate::design::blend_rounded(buf, ix, iy, isz, isz, 14.0, fg, 0.10);
            false
        }
    };
    // the text column: name and one line (12 regular, secondary). BL5293 (loop #77, "Application
    // names truncate aggressively"): the name takes the first of 13/12/11 px semibold that fits the
    // column — a long name reads at 11 px instead of clipping at 13 — and the column itself gains
    // the 4 px the icon gap and the capsule margin gave up.
    let tx = ix + isz + 10;
    let tw = w - (tx - x) - BUTTON_W - 8;
    let name_size = tile_name_size(app.name.trim(), tw, k);
    let name = with_font(name_size * k, 600, |f| {
        let s = ellipsize(f, app.name.trim(), tw);
        let lh = f.line_height().round() as i32;
        sankasi_toolkit::text::draw_text_top(buf, f, tx, y + h / 2 - lh - 1, &s, fg);
        s
    });
    let sub = with_font(12.0 * k, 400, |f| {
        let s = ellipsize(f, &subtitle(app), tw);
        sankasi_toolkit::text::draw_text_top(buf, f, tx, y + h / 2 + 2, &s, secondary);
        s
    });
    // the capsule: Get (or Open, Installed, Queued...)
    let (bx, by, bw, bh) = button_rect(t);
    let (state_label, enabled) = state.app_button_state(app);
    let label = if state_label == "Install" { "Get" } else { state_label };
    let installing_this = state.installing.as_ref().is_some_and(|(p, _, _)| *p == app.package_name);
    if installing_this {
        let frac = state.progress_anim.value(now);
        crate::design::draw_progress_ring(buf, theme, bx + bw / 2, by + bh / 2, Some(frac as f32 / 100.0), crate::design::clock_ms(), theme.reduce_motion);
    } else {
        crate::design::register_focus_button(buf, bx, by, bw, bh, label, enabled);
        let level = if enabled { sankasi_toolkit::hover::level(buf, (bx, by, bw, bh), theme.reduce_motion) } else { 0.0 };
        let wash = if theme.dark { [255u8, 255, 255] } else { [0u8, 0, 0] };
        let a = if enabled { 0.12 + 0.08 * level } else { 0.06 };
        crate::design::blend_rounded(buf, bx, by, bw, bh, bh as f32 / 2.0, wash, a);
        let face = crate::design::mix(theme.bg, wash, a);
        let ink = if enabled { sankasi_ui::theme::tune_contrast(accent, face, 4.5) } else { secondary };
        with_font(13.0 * k, 700, |f| {
            let s = ellipsize(f, label, bw - 12);
            let lw = f.measure(&s).ceil() as i32;
            let lh = f.line_height().round() as i32;
            sankasi_toolkit::text::draw_text_top(buf, f, bx + (bw - lw) / 2, by + (bh - lh) / 2, &s, ink);
        });
    }
    DrawnTile { section: section.to_string(), name, subtitle: sub, icon, button: label.to_string(), rect: t }
}

/// Loading: grey tiles where the first four sections' tiles will be, so the layout does not jump when the catalogue arrives.
pub fn draw_skeletons(buf: &mut Renderer, theme: &Theme, window_w: u32, scroll: i32, view_bottom: i32, ms: f64) {
    let n = cols(window_w) * ROWS;
    let counts = vec![n; 4];
    for top in tops(&counts, window_w, scroll) {
        for i in 0..n {
            let t = tile_rect(i, window_w, top);
            if t.1 + t.3 <= view_bottom {
                crate::design::skeleton_card(buf, theme, t.0, t.1, t.2, t.3, ms);
            }
        }
    }
}
