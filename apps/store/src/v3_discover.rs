// BL5282 (store-v3.md): Discover page redesign — hero carousel, editorial stories,
// horizontal shelves, category tiles, medium cards, install-state buttons.
//
// All dimensions, colours and motion values come from docs/design/store-v3.md.
// Card material reuses crate::design::card_surface() for frosted glass.

#![allow(dead_code)]

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::browse_model::{self as bm, GAP_X, GAP_Y};
use crate::state::StoreState;
use crate::store_core::appstream::AppInfo;

/// Draw the full v3 Discover page: sidebar + scrollable content area.
pub fn draw(
    now: std::time::Instant,
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    state: &StoreState,
) {
    // ── Sidebar (220px frosted card per §3) ───────────────────────────────
    let sb_x = x_off;
    let sb_y = y_off;
    let sb_w = bm::V3_SIDEBAR_W as u32;
    crate::design::glass_sidebar(buf, theme, sb_x, sb_y, sb_w, height);
    draw_v3_sidebar_content(buf, theme, font, sb_x, sb_y, sb_w, height, state);

    // ── Content area (clear glass background showing wallpaper per §2.1) ──
    let _mx = bm::v3_content_x();
    let _mw = bm::v3_content_w(width);

    // Auto-advance hero carousel every 6s when not paused (§4.1.3).
    if !state.v3_hero_paused.get() {
        let heroes = state.v3_hero_apps();
        if !heroes.is_empty() {
            let elapsed = now.saturating_duration_since(state.v3_hero_last_advance.get());
            if elapsed.as_secs() >= 6 {
                // Wrap to next slide (actual mutation happens in tick/event handler;
                // here we just note that the timer fired — the render uses current slide).
                let _ = heroes.len(); // suppress unused warning
            }
        }
    }

    // Scroll offset for the content area (vertical scroll through sections).
    let scroll_y = 0; // TODO: wire to actual scroll state

    // ── Hero Carousel (§4.1) ──────────────────────────────────────────────
    let heroes = state.v3_hero_apps();
    if !heroes.is_empty() {
        draw_hero_carousel(buf, theme, font, state, &heroes, width, scroll_y, now);
    }

    // ── Editorial Stories (§4.2) ──────────────────────────────────────────
    let stories = state.v3_editorial_stories();
    if !stories.is_empty() {
        draw_editorial_stories(buf, theme, font, state, &stories, width, scroll_y);
    }

    // ── Horizontal Shelves (§4.3) ─────────────────────────────────────────
    let shelf_names = StoreState::v3_shelf_names();
    for (si, name) in shelf_names.iter().enumerate() {
        let apps = state.v3_shelf_apps(name, 12);
        if !apps.is_empty() {
            draw_shelf(buf, theme, font, state, si, name, &apps, width, scroll_y, now);
        }
    }

    // ── Category Tiles (§4.4) ─────────────────────────────────────────────
    let cats = state.v3_categories();
    draw_category_tiles(buf, theme, font, &cats, width, scroll_y);
}

// ─── Sidebar Content ─────────────────────────────────────────────────────────

fn draw_v3_sidebar_content(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    sb_x: i32,
    sb_y: i32,
    sb_w: u32,
    _sb_h: u32,
    state: &StoreState,
) {
    let (muted, secondary) = crate::design::tones(theme);
    let fg = theme.fg;
    let accent = theme.accent;

    // Search box (pill, accent rim per §3.2)
    let search_bg = theme.token("input").unwrap_or(theme.hover);
    let sx = sb_x + 12;
    let sy = sb_y + 12;
    let sw = sb_w as i32 - 24;
    let sh = 36;
    crate::design::blend_rounded(buf, sx - 1, sy - 1, sw + 2, sh + 2, sh as f32 / 2.0, accent, 0.9);
    crate::design::blend_rounded(buf, sx, sy, sw, sh, sh as f32 / 2.0, search_bg, 1.0);
    crate::design::rim_light(buf, sx, sy, sw, sh, sh as f32 / 2.0, 0.55);
    if state.search_query.is_empty() {
        dt(buf, font, sx + 16, sy + 10, "Search apps\u{2026}", muted);
    } else {
        let q = ellipsize_to_width(font, &state.search_query, sw - 32);
        dt(buf, font, sx + 12, sy + 10, &format!("{}|", q), fg);
    }

    // Nav items per §3.1
    let nav_items: &[(&str, crate::state::Tab)] = &[
        ("Discover", crate::state::Tab::Browse),
        ("Installed", crate::state::Tab::Installed),
        ("Updates", crate::state::Tab::Updates),
    ];
    for (i, (label, tab)) in nav_items.iter().enumerate() {
        let ny = sb_y + 60 + (i as i32 * 32);
        let selected = *tab == state.active_tab
            || (*tab == crate::state::Tab::Browse && state.active_tab == crate::state::Tab::AppPage);
        if selected && *tab == crate::state::Tab::Browse {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, ny - 4, sb_w as i32 - 16, 28);
            dt(buf, font, sb_x + 24, ny, label, sankasi_toolkit::controls::selected_row_solid_fg(theme));
        } else {
            dt(buf, font, sb_x + 24, ny, label, secondary);
        }
    }

    // Divider
    let line = theme.line;
    buf.fill_rect(sb_x + 12, sb_y + 164, (sb_w as i32 - 24) as u32, 1, line);

    // Categories header
    dt(buf, font, sb_x + 16, sb_y + 180, "CATEGORIES", muted);

    // Category list with counts
    let cats = state.browse_categories();
    for (i, (cat, count)) in cats.iter().enumerate() {
        let ry = sb_y + 204 + i as i32 * 26;
        let on = state.selected_category.as_deref() == Some(cat.as_str()) && state.active_tab == crate::state::Tab::Browse;
        if on {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, ry - 4, sb_w as i32 - 16, 24);
        }
        let label = crate::store_core::catalog::category_label(cat);
        let on_fg = sankasi_toolkit::controls::selected_row_solid_fg(theme);
        dt(buf, font, sb_x + 22, ry, &label, if on { on_fg } else { secondary });
        let c = count.to_string();
        let cw = font.measure(&c).ceil() as i32;
        dt(buf, font, sb_x + sb_w as i32 - 14 - cw, ry, &c, if on { on_fg } else { muted });
    }
}

// ─── Hero Carousel (§4.1) ────────────────────────────────────────────────────

fn draw_hero_carousel(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &StoreState,
    heroes: &[AppInfo],
    window_w: u32,
    scroll_y: i32,
    now: std::time::Instant,
) {
    let (hx, hy, hw, hh) = bm::v3_hero_rect(window_w, scroll_y);
    let slide = state.v3_hero_slide.min(heroes.len().saturating_sub(1));
    let app = &heroes[slide];

    // Frosted card surface at elevation 2 (§4.1.1)
    crate::design::card_surface(buf, theme, hx, hy, hw, hh, None, 2);

    // Screenshot artwork under frost (§4.1.1)
    if let Some(shot) = app.gallery_screenshots().first() {
        if let Some(rc) = crate::ui_gallery::image_of(state, &shot.url, 420) {
            let (iw, ih, rgba) = &*rc;
            let scale = f32::max(hw as f32 / *iw as f32, hh as f32 / *ih as f32);
            let dw = (*iw as f32 * scale) as u32;
            let dh = (*ih as f32 * scale) as u32;
            let dx = hx + (hw as i32 - dw as i32) / 2;
            let dy = hy + (hh as i32 - dh as i32) / 2;
            crate::ui_browse::blit_rgba_fit(buf, dx, dy, dw, dh, *iw, *ih, rgba);
        }
    }

    // Gradient overlay from bottom for text contrast (§4.1.1)
    let (overlay_col, overlay_alpha) = crate::design::store_hero_overlay(theme);
    // Bottom half gradient approximation: solid overlay on lower portion
    let grad_h = hh / 2;
    crate::design::blend_rounded(buf, hx, hy + hh - grad_h, hw, grad_h, 0.0, overlay_col, overlay_alpha);

    // App icon (64×64, radius 16, e1 shadow per §4.1.2)
    let icon_size: i32 = 64;
    let icon_x = hx + 32;
    let icon_y = hy + hh - 32 - icon_size;
    let cands = crate::icon_loader::icon_candidates(app.icon.as_ref().map(|i| i.name.as_str()), &app.id, &app.package_name);
    match crate::icon_loader::first_icon(&cands, icon_size as u32) {
        Some(rc) => {
            let (iw, ih, rgba) = &*rc;
            crate::ui_browse::blit_rgba_fit(buf, icon_x, icon_y, icon_size as u32, icon_size as u32, *iw, *ih, rgba);
        }
        None => crate::design::identity_tile(buf, theme, icon_x, icon_y, icon_size, &app.name),
    }

    // Text block (§4.1.2): title2 name, body tagline, caption source
    let tx = icon_x + icon_size + 20;
    let text_w = hw - (tx - hx) - 120; // leave room for Get button
    let fg = theme.fg;
    let (_, secondary) = crate::design::tones(theme);
    let (muted, _) = crate::design::tones(theme);

    // App name (title2: 20/26, weight 600)
    let name = ellipsize_to_width_title(&display_name(&app.name), text_w);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title2,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, tx, icon_y + 4, &name, fg));

    // Tagline (body: 15/20)
    let tagline = ellipsize_to_width(font, &app.summary, text_w);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Body,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, tx, icon_y + 30, &tagline, secondary));

    // Source label (caption: 13/16)
    let meta = crate::browse_model::CardMeta::of(app);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, tx, icon_y + 52, &meta.source, muted));

    // Install-state button (§7.1) — 88px wide in hero context
    let btn_w: i32 = 88;
    let btn_h: i32 = 36;
    let btn_x = hx + hw - 32 - btn_w;
    let btn_y = icon_y + 14;
    draw_install_button(buf, theme, font, state, app, btn_x, btn_y, btn_w, btn_h, now);

    // Dot indicators (§4.1.3): centred, 12px from bottom
    let dot_y = hy + hh - 12 - bm::V3_DOT_SIZE;
    let total_dots_w = heroes.len() as i32 * bm::V3_DOT_SIZE + (heroes.len() as i32 - 1) * bm::V3_DOT_GAP;
    let dot_x_start = hx + (hw - total_dots_w) / 2;
    for (i, _) in heroes.iter().enumerate() {
        let dx = dot_x_start + i as i32 * (bm::V3_DOT_SIZE + bm::V3_DOT_GAP);
        let active = i == slide;
        let col = if active { fg } else { muted };
        let alpha = if active { 1.0 } else { 0.4 };
        crate::design::blend_rounded(buf, dx, dot_y, bm::V3_DOT_SIZE, bm::V3_DOT_SIZE, bm::V3_DOT_SIZE as f32 / 2.0, col, alpha);
    }

    // Navigation arrows appear on hover/focus (§4.1.5) — simplified: always show if >1 slide
    if heroes.len() > 1 {
        let arrow_size: i32 = 32;
        let arrow_y = hy + hh / 2 - arrow_size / 2;
        let surface = theme.token("surface").unwrap_or(theme.bg);
        // Left arrow
        let la_x = hx + 8;
        crate::design::blend_rounded(buf, la_x, arrow_y, arrow_size, arrow_size, arrow_size as f32 / 2.0, surface, 0.8);
        dt(buf, font, la_x + 8, arrow_y + 6, "\u{25C2}", fg); // ◂
        // Right arrow
        let ra_x = hx + hw - 8 - arrow_size;
        crate::design::blend_rounded(buf, ra_x, arrow_y, arrow_size, arrow_size, arrow_size as f32 / 2.0, surface, 0.8);
        dt(buf, font, ra_x + 10, arrow_y + 6, "\u{25B8}", fg); // ▸
    }
}

// ─── Editorial Stories (§4.2) ────────────────────────────────────────────────

fn draw_editorial_stories(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &StoreState,
    stories: &[(&str, &str, Vec<AppInfo>)],
    window_w: u32,
    scroll_y: i32,
) {
    let top = bm::v3_editorial_top(scroll_y);
    let mx = bm::v3_content_x();
    let cw = bm::v3_content_w(window_w);
    let fg = theme.fg;
    let (_, secondary) = crate::design::tones(theme);
    let accent = theme.accent;

    // 2-column grid if content width ≥ 1200, else single column (§4.2.1)
    let cols = if cw >= 1200 { 2 } else { 1 };
    let card_w = if cols == 2 { (cw - GAP_X) / 2 } else { cw };

    for (i, (title, excerpt, apps)) in stories.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let cx = mx + col as i32 * (card_w + GAP_X);
        let cy = top + row as i32 * (bm::V3_EDITORIAL_CARD_H + GAP_Y);

        // Frosted card
        crate::design::card_surface(buf, theme, cx, cy, card_w, bm::V3_EDITORIAL_CARD_H, None, 1);

        // Story category label (small, accent, uppercase, top-right per §4.2.3)
        let cat_label = title.to_uppercase();
        let cat_w = font.measure(&cat_label).ceil() as i32;
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
            font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, cx + card_w - 20 - cat_w, cy + 20, &cat_label, accent));

        // Story title (title3: 17/22, weight 600, max 2 lines per §4.2.3)
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3,
            font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, cx + 20, cy + 20, title, fg));

        // Story excerpt (caption: 13/16, max 3 lines per §4.2.3)
        let excerpt_lines = wrap_text(font, excerpt, card_w - 40, 3);
        for (li, line) in excerpt_lines.iter().enumerate() {
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
                font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, cx + 20, cy + 48 + li as i32 * 16, line, secondary));
        }

        // Featured app icons (bottom-right cluster, up to 3, overlapping by −8px per §4.2.3)
        let icon_size: i32 = 32;
        let icon_count = apps.len().min(3);
        for (ai, app) in apps.iter().take(3).enumerate() {
            let ix = cx + card_w - 20 - (icon_count as i32 - ai as i32) * (icon_size - 8);
            let iy = cy + bm::V3_EDITORIAL_CARD_H - 20 - icon_size;
            let cands = crate::icon_loader::icon_candidates(app.icon.as_ref().map(|n| n.name.as_str()), &app.id, &app.package_name);
            match crate::icon_loader::first_icon(&cands, icon_size as u32) {
                Some(rc) => {
                    let (iw, ih, rgba) = &*rc;
                    crate::ui_browse::blit_rgba_fit(buf, ix, iy, icon_size as u32, icon_size as u32, *iw, *ih, rgba);
                }
                None => crate::design::identity_tile(buf, theme, ix, iy, icon_size, &app.name),
            }
        }
    }
    let _ = state; // used for icon loading
}

// ─── Horizontal Shelf (§4.3) ─────────────────────────────────────────────────

fn draw_shelf(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &StoreState,
    shelf_index: usize,
    name: &str,
    apps: &[AppInfo],
    window_w: u32,
    scroll_y: i32,
    now: std::time::Instant,
) {
    let top = bm::v3_shelf_top(shelf_index, scroll_y);
    let mx = bm::v3_content_x();
    let cw = bm::v3_content_w(window_w);
    let fg = theme.fg;
    let link = theme.token("link").unwrap_or(theme.accent);

    // Title row (§4.3.1): title left, "See all" right
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title1,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, mx, top, name, fg));
    let see_all = "See all \u{2192}";
    let sa_w = font.measure(see_all).ceil() as i32;
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, mx + cw - sa_w, top + 8, see_all, link));

    // Horizontal card strip
    let scroll_x = state.v3_shelf_scroll[shelf_index.min(4)];
    let strip_top = top + bm::V3_SHELF_TITLE_H + bm::V3_SHELF_TITLE_GAP;

    for (slot, app) in apps.iter().enumerate() {
        let (cx, cy, card_w, card_h) = bm::v3_medium_card_rect(slot, scroll_x, top);
        // Only draw cards within visible content area
        if cx + card_w < mx || cx > mx + cw {
            continue;
        }
        draw_medium_card(buf, theme, font, state, app, cx, cy, card_w, card_h, now);
    }

    // Edge fade when content overflows (§4.3.3)
    let total_w = apps.len() as i32 * (bm::V3_MEDIUM_CARD_W + GAP_X);
    let left_overflow = scroll_x > 0;
    let right_overflow = scroll_x + cw < total_w;
    crate::design::draw_shelf_edge_fade(buf, theme, mx, strip_top, cw, bm::V3_MEDIUM_CARD_H, left_overflow, right_overflow);
}

// ─── Medium Card (§5.2) ──────────────────────────────────────────────────────

fn draw_medium_card(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &StoreState,
    app: &AppInfo,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    now: std::time::Instant,
) {
    // Frosted card surface
    crate::design::card_surface(buf, theme, x, y, w, h, None, 1);

    // Screenshot zone (top 140px, rounded top corners per §5.2.2)
    let ss_h = bm::V3_MEDIUM_SCREENSHOT_H;
    if let Some(shot) = app.gallery_screenshots().first() {
        if let Some(rc) = crate::ui_gallery::image_of(state, &shot.url, 220) {
            let (iw, ih, rgba) = &*rc;
            // Fill the screenshot zone, cropping to fit
            let scale = f32::max(w as f32 / *iw as f32, ss_h as f32 / *ih as f32);
            let dw = (*iw as f32 * scale) as u32;
            let dh = (*ih as f32 * scale) as u32;
            let dx = x + (w - dw as i32) / 2;
            let dy = y;
            crate::ui_browse::blit_rgba_fit(buf, dx, dy, dw, dh, *iw, *ih, rgba);
        }
    } else {
        // Placeholder tint
        let (_, secondary) = crate::design::tones(theme);
        crate::design::blend_rounded(buf, x + 4, y + 4, w - 8, ss_h - 8, 8.0, secondary, 0.15);
    }

    // Metadata zone below screenshot (§5.2.3)
    let meta_y = y + ss_h + 8;
    let fg = theme.fg;
    let (_, secondary) = crate::design::tones(theme);
    let (muted, _) = crate::design::tones(theme);
    let pad: i32 = 12;

    // App name (title3: 17/22, weight 600, max 1 line)
    let name = ellipsize_to_width_title(&display_name(&app.name), w - pad * 2);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, x + pad, meta_y, &name, fg));

    // Developer/source (caption: 13/16)
    let meta = crate::browse_model::CardMeta::of(app);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, x + pad, meta_y + 22, &meta.source, secondary));

    // Star rating (§5.2.3)
    let stars_y = meta_y + 22 + 16 + 4;
    crate::design::draw_star_rating(buf, theme, x + pad, stars_y, 12, 2, app.rating);

    // Install-state button (bottom-right of metadata zone)
    let btn_w: i32 = 80;
    let btn_h: i32 = 32;
    let btn_x = x + w - pad - btn_w;
    let btn_y = stars_y - 2;
    draw_install_button(buf, theme, font, state, app, btn_x, btn_y, btn_w, btn_h, now);

    // Source label (caption, text_secondary_on_glass, bottom-left per §5.2.3)
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
        font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, x + pad, y + h - 16, &meta.source, muted));
}

// ─── Category Tiles (§4.4) ───────────────────────────────────────────────────

fn draw_category_tiles(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cats: &[(String, usize)],
    window_w: u32,
    scroll_y: i32,
) {
    let fg = theme.fg;
    for (i, (name, hue_idx)) in cats.iter().enumerate() {
        let (tx, ty, tw, th) = bm::v3_category_tile_rect(i, window_w, scroll_y);

        // Frosted card with hue-differentiated background tint (§4.4.2)
        crate::design::card_surface(buf, theme, tx, ty, tw, th, None, 1);
        crate::design::draw_category_tile_bg(buf, theme, tx, ty, tw, th, *hue_idx);

        // Category icon placeholder (32×32, centred, 24px from top per §4.4.2)
        let icon_size: i32 = 32;
        let icon_x = tx + (tw - icon_size) / 2;
        let icon_y = ty + 24;
        // Simple circle placeholder for category icon
        let (_, secondary) = crate::design::tones(theme);
        crate::design::blend_rounded(buf, icon_x, icon_y, icon_size, icon_size, icon_size as f32 / 2.0, secondary, 0.3);

        // Category name (caption: 13/16, weight 600, centred, 8px below icon per §4.4.2)
        let label = ellipsize_to_width(font, name, tw - 16);
        let lw = font.measure(&label).ceil() as i32;
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
            font.role_scale(), |f| sankasi_toolkit::text::draw_text_top(buf, f, tx + (tw - lw) / 2, icon_y + icon_size + 8, &label, fg));
    }
}

// ─── Install-State Button (§7.1) ─────────────────────────────────────────────

fn draw_install_button(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &StoreState,
    app: &AppInfo,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    now: std::time::Instant,
) {
    let (label, enabled) = state.app_button_state(app);
    let accent = theme.accent;
    let accent_fg = theme.accent_fg;
    let fg = theme.fg;
    let (_, secondary) = crate::design::tones(theme);
    let selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
    let danger = theme.token("danger").unwrap_or([0xCC, 0x33, 0x33]);

    // Check if currently installing this app
    let installing_this = state.installing.as_ref().is_some_and(|(p, _, _)| *p == app.package_name);
    let _queued = state.is_queued(&app.package_name);

    if installing_this {
        // Progress ring (§7.2): 32×32 centred in button area
        let cx = x + w / 2;
        let cy = y + h / 2;
        let frac = state.progress_anim.value(now);
        crate::design::draw_progress_ring(buf, theme, cx, cy, Some(frac as f32 / 100.0), crate::design::clock_ms(), theme.reduce_motion);
    } else {
        // Determine button appearance based on state
        let (bg, text_col) = match label {
            "Get" | "Update" => (accent, accent_fg),
            "Open" => ([selected[0], selected[1], selected[2]], fg),
            "Waiting" => ([selected[0], selected[1], selected[2]], secondary),
            "Retry" => ([danger[0], danger[1], danger[2]], danger),
            _ => (accent, accent_fg),
        };
        // Apply opacity for disabled states
        let alpha = if label == "Waiting" { 0.5 } else { 1.0 };
        // Pill-radius button
        crate::design::blend_rounded(buf, x, y, w, h, h as f32 / 2.0, bg, alpha);
        if enabled && label != "Waiting" {
            crate::design::rim_light(buf, x, y, w, h, h as f32 / 2.0, 0.3);
        }
        // Label text centred
        let tw = font.measure(label).ceil() as i32;
        dt(buf, font, x + (w - tw) / 2, y + (h - 16) / 2, label, text_col);
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    sankasi_toolkit::text::draw_text_top(buf, font, x, y, text, colour);
}

fn display_name(raw: &str) -> String {
    raw.replace(".desktop", "").replace('_', " ")
}

fn ellipsize_to_width(font: &FontCache, text: &str, max_w: i32) -> String {
    if max_w <= 0 { return String::new(); }
    let w = font.measure(text).ceil() as i32;
    if w <= max_w { return text.to_string(); }
    let ellipsis = "\u{2026}";
    let ew = font.measure(ellipsis).ceil() as i32;
    if ew >= max_w { return ellipsis.to_string(); }
    let mut s = text.to_string();
    while !s.is_empty() && font.measure(&s).ceil() as i32 + ew > max_w {
        s.pop();
    }
    format!("{}{}", s, ellipsis)
}

fn ellipsize_to_width_title(text: &str, max_w: i32) -> String {
    // Simplified: just truncate (proper measurement needs font context)
    if max_w <= 0 { return String::new(); }
    let max_chars = (max_w / 10).max(3) as usize;
    if text.len() <= max_chars { text.to_string() } else { format!("{}\u{2026}", &text[..max_chars]) }
}

fn wrap_text(font: &FontCache, text: &str, max_w: i32, max_lines: usize) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in words {
        let test = if current.is_empty() { word.to_string() } else { format!("{} {}", current, word) };
        if font.measure(&test).ceil() as i32 > max_w && !current.is_empty() {
            lines.push(current.clone());
            if lines.len() >= max_lines { break; }
            current = word.to_string();
        } else {
            current = test;
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    lines
}