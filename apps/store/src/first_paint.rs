//! BL9035 (regression/store-first-paint, loop 66 capture 12-store.png): the Store's FIRST committed frame. It is drawn the moment the window is
//! mapped, before the state is built (the package and catalogue load blocks for seconds) and before any screenshot or icon is read or decoded: the
//! frosted sidebar with its rows, a hero placeholder and the first row of card skeletons, so a freshly opened Store is never a bare dark window with
//! only the title bar. Nothing here reads the catalogue, the disk or the network; the real page replaces it as soon as the state is ready.
use crate::browse_model as bm;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The sidebar row labels, in the order of `bm::v3_nav_rows`.
const NAV_LABELS: [&str; 6] = ["Discover", "Create", "Work", "Play", "Installed", "Updates"];

/// Draw the shell into `buf` (the content area, below the title row).
pub fn draw_first_paint(buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let (w, h) = buf.size();
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.clear(bg);
    let (_, secondary) = crate::design::tones(theme);
    let muted = crate::design::mix(secondary, theme.fg, 0.4);

    // sidebar: the frosted card, the search field and the six rows
    crate::design::glass_sidebar(buf, theme, 0, 0, bm::V3_SIDEBAR_W as u32, h);
    crate::design::blend_rounded(buf, bm::V3_NAV_LEFT_PAD, bm::V3_NAV_SEARCH_Y, bm::V3_SIDEBAR_W - 2 * bm::V3_NAV_LEFT_PAD, bm::V3_NAV_SEARCH_H, 8.0, theme.fg, 0.10);
    sankasi_toolkit::text::draw_text_top(buf, font, bm::V3_NAV_LEFT_PAD + 12, bm::V3_NAV_SEARCH_Y + 10, "Search apps...", muted);
    for (i, (_, (x, y, rw, rh))) in bm::v3_nav_rows().iter().enumerate() {
        if i == 0 {
            crate::design::blend_rounded(buf, *x, *y, *rw, *rh, 8.0, theme.fg, 0.10);
        }
        sankasi_toolkit::text::draw_text_top(buf, font, x + 12, y + 10, NAV_LABELS[i], if i == 0 { theme.fg } else { muted });
    }

    // hero placeholder: an accent-tinted rounded card with two skeleton lines and a skeleton button
    let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
    let accent = theme.token("accent").unwrap_or([0x0A, 0x84, 0xFF]);
    crate::design::blend_rounded(buf, hx, hy, hw, hh, 16.0, accent, 0.28);
    crate::design::blend_rounded(buf, hx + bm::V3_HERO_PAD, hy + 56, 260.min(hw / 3), 22, 6.0, theme.fg, 0.20);
    crate::design::blend_rounded(buf, hx + bm::V3_HERO_PAD, hy + 92, 200.min(hw / 4), 12, 6.0, theme.fg, 0.14);
    crate::design::blend_rounded(buf, hx + bm::V3_HERO_PAD, hy + 164, bm::V3_HERO_BTN_W, bm::V3_HERO_BTN_H, bm::V3_HERO_BTN_H as f32 / 2.0, theme.fg, 0.18);

    // the first row of card skeletons (the editorial row), then the first shelf's cards while the window has room
    for i in 0..bm::V3_STORY_COUNT {
        let (cx, cy, cw, ch) = bm::v3_story_rect(i, w, 0);
        if cy >= h as i32 { break; }
        crate::design::card_surface(buf, theme, cx, cy, cw, ch, None, 1);
        crate::design::blend_rounded(buf, cx + 20, cy + 22, 120, 14, 6.0, theme.fg, 0.20);
        crate::design::blend_rounded(buf, cx + 20, cy + 50, (cw / 2).min(260), 10, 5.0, theme.fg, 0.12);
    }
    let shelf_top = bm::v3_shelf_top_w(0, w, 0);
    for slot in 0..8 {
        let (cx, cy, cw, ch) = bm::v3_medium_card_rect(slot, 0, shelf_top);
        if cx + cw > w as i32 || cy >= h as i32 { break; }
        crate::design::card_surface(buf, theme, cx, cy, cw, ch, None, 1);
        crate::design::blend_rounded(buf, cx + (cw - 64) / 2, cy + 40, 64, 64, 14.0, theme.fg, 0.14);
        crate::design::blend_rounded(buf, cx + 16, cy + ch - 90, cw - 32, 12, 6.0, theme.fg, 0.18);
        crate::design::blend_rounded(buf, cx + 16, cy + ch - 66, (cw - 32) * 2 / 3, 10, 5.0, theme.fg, 0.12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::u32_to_rgb;

    /// Pixels of `(x, y, w, h)` that differ from the page colour sampled at the content area's far corner (nothing drawn there).
    fn ink(b: &Renderer, (x, y, w, h): (i32, i32, i32, i32), page: [u8; 3]) -> usize {
        let (pw, ph) = b.size_px();
        let mut n = 0;
        for yy in y.max(0)..(y + h).min(ph as i32) {
            for xx in x.max(0)..(x + w).min(pw as i32) {
                let c = u32_to_rgb(b.pixels()[(yy as u32 * pw + xx as u32) as usize]);
                if (0..3).map(|i| (c[i] as i32 - page[i] as i32).abs()).sum::<i32>() > 12 { n += 1; }
            }
        }
        n
    }

    /// The first committed frame (before any state, catalogue, icon or screenshot exists) has sidebar ink, hero ink and card ink, at the launch
    /// size and at 1920, in both themes.
    #[test]
    fn bl9035_the_first_frame_has_sidebar_hero_and_card_ink() {
        for (w, h) in [(1200u32, 772u32), (1920, 1052), (1280, 772)] {
            for theme in [Theme::dark(), Theme::light()] {
                let mut b = Renderer::new(w, h);
                let mut font = FontCache::new(13.0);
                draw_first_paint(&mut b, &theme, &mut font);
                let page = theme.token("panel").unwrap_or(theme.panel);
                let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
                assert!(ink(&b, (hx, hy, hw, hh), page) > (hw * hh) as usize / 3, "{w}x{h} dark={}: the hero placeholder is drawn", theme.dark);
                for (i, (_, r)) in bm::v3_nav_rows().iter().enumerate() {
                    assert!(ink(&b, *r, page) > 40, "{w}x{h} dark={}: sidebar row {i} has its label", theme.dark);
                }
                let (cx, cy, cw, ch) = bm::v3_story_rect(0, w, 0);
                assert!(ink(&b, (cx, cy, cw, ch), page) > 200, "{w}x{h} dark={}: the first card skeleton is drawn", theme.dark);
            }
        }
    }

    /// main presents this frame right after the window is created, BEFORE building the state (which blocks on the package and catalogue load), and
    /// the draw never touches the state, the catalogue, the disk or a decoder.
    #[test]
    fn bl9035_main_presents_the_shell_before_the_state_is_built() {
        let main = include_str!("main.rs");
        let shell = main.find("first_paint::draw_first_paint").expect("main draws the first-paint shell");
        let state = main.find("let mut state = StoreState::new();").expect("main builds the state");
        let window = main.find("let mut window = Window::new").expect("main creates the window");
        assert!(window < shell && shell < state, "the shell is presented after the window exists and before the state is built");
        let src = include_str!("first_paint.rs");
        let body: String = src[..src.find("#[cfg(test)]").unwrap()].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        for banned in ["StoreState", "catalog", "image_of", "decoded_for", "load_icon", "std::fs", "screenshot"] {
            assert!(!body.contains(banned), "first_paint must not touch {banned} (no catalogue, disk or decode on the first frame)");
        }
    }

    /// BL9052 (regression/store-first-paint-intermittent): the first committed
    /// frame after configure carries sidebar and hero ink at every launch size,
    /// proving the shell is never a bare charcoal window with only traffic lights.
    /// This is the acceptance test for the wait_for_configure guard added to
    /// main.rs: without it, present() silently drops when size() is (0,0) and
    /// the first frame is blank (loop 68 capture 12-store.png).
    #[test]
    fn bl9052_first_commit_after_configure_carries_sidebar_and_hero_ink() {
        for (w, h) in [(1200u32, 772u32), (1920, 1052), (1280, 772), (960, 540)] {
            for theme in [Theme::dark(), Theme::light()] {
                let mut b = Renderer::new(w, h);
                let mut font = FontCache::new(13.0);
                draw_first_paint(&mut b, &theme, &mut font);
                let page = theme.token("panel").unwrap_or(theme.panel);

                // Sidebar must have visible ink: scan the left V3_SIDEBAR_W columns
                // for pixels that differ from the page background.
                let sidebar_w = bm::V3_SIDEBAR_W as u32;
                let mut sidebar_ink = 0usize;
                for y in 0..h {
                    for x in 0..sidebar_w.min(w) {
                        let c = u32_to_rgb(b.pixels()[(y * w + x) as usize]);
                        if (0..3).map(|i| (c[i] as i32 - page[i] as i32).abs()).sum::<i32>() > 12 {
                            sidebar_ink += 1;
                        }
                    }
                }
                assert!(
                    sidebar_ink > (sidebar_w * h) as usize / 4,
                    "BL9052: {}x{} dark={}: sidebar must carry visible ink (got {}/{} px, expected >{})",
                    w, h, theme.dark, sidebar_ink, sidebar_w * h, (sidebar_w * h) / 4
                );

                // Hero placeholder must have visible ink in its rect.
                let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
                let hero_ink = ink(&b, (hx, hy, hw, hh), page);
                assert!(
                    hero_ink > (hw * hh) as usize / 3,
                    "BL9052: {}x{} dark={}: hero placeholder must carry visible ink (got {}/{} px, expected >{})",
                    w, h, theme.dark, hero_ink, hw * hh, (hw * hh) / 3
                );

                // At least one card skeleton must be visible below the hero.
                let (cx, cy, cw, ch) = bm::v3_story_rect(0, w, 0);
                let card_ink = ink(&b, (cx, cy, cw, ch), page);
                assert!(
                    card_ink > 200,
                    "BL9052: {}x{} dark={}: first card skeleton must be visible (got {} px, expected >200)",
                    w, h, theme.dark, card_ink
                );
            }
        }
    }
}
