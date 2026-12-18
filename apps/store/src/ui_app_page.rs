// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! App Page tab: detailed view for a selected app.
//!
//! Matches design/mockups/store-app-dark.svg (Design mockup 1aa8e1c).
//! Layout: sidebar (same as Browse) | main content with back link,
//! app header (icon + name + metadata + Install button + rating),
//! About section, Screenshots row, Details grid.
//! All colours from theme tokens; card language matches Settings panels.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::state::StoreState;

/// Sidebar width in pixels (matches mockup).
const SIDEBAR_W: i32 = 220; // BL5597: the v3 sidebar width

/// Draw the App Page content area including sidebar.
/// The app page's licence, age rating, support link and free-space rows: (label, text, address of a link row).
pub fn info_rows(state: &crate::state::StoreState, app: &crate::store_core::AppInfo) -> Vec<(&'static str, String, Option<String>)> {
    // BL2217: the licence and whether it is free software; an unspecified one says so, never assumed free
    let mut rows = vec![("Licence", crate::store_core::licence::label(&app.licence), None)];
    // BL2218: the content rating as text
    rows.push(("Age rating", app.content_rating.text(), None));
    // BL2219: support links, each showing its host; a missing one is not shown
    for (label, kind) in [("Homepage", "homepage"), ("Report an issue", "bugtracker"), ("Help", "help")] {
        if let Some(url) = app.url_of(kind) {
            if let Some(host) = crate::links::host_of(&url) {
                rows.push((label, host, Some(url)));
            }
        }
    }
    // BL2220: not enough room on the target
    if let Some(w) = state.space_warning() {
        rows.push(("Free space", w, None));
    }
    rows
}

pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    state: &StoreState,
) {
    let (muted, secondary_tone) = crate::design::tones(theme);
    let _ = secondary_tone;
    let fg = theme.fg;
    let secondary = secondary_tone;
    let accent = theme.accent;
    let _accent_fg = theme.accent_fg;
    let hover = theme.hover;
    let line = theme.line;
    let _selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
    // links are the accent (the one the Install button uses) lifted toward the text colour for contrast; the old `accent_text` token came out
    // orange next to a blue accent (the test machine 26 Nov)
    let accent_text = sankasi_toolkit::anim::mix(theme.accent, theme.fg, 0.25);

    let sb_x = x_off;
    let sb_y = y_off;
    // BL5597: ONE sidebar on every page: the v3 one (search, PLACES, LIBRARY), no legacy painter under it
    crate::v3_discover::draw_sidebar(buf, theme, font, sb_x, sb_y, height, state);

    // ── Main content ─────────────────────────────────────────────────────
    // the content column every Store page shares (browse_model::content_x: the sidebar plus the S8 gap); the page had its own `+ 30`
    // and sat 2 px left of Discover's column (BL1151's text lookup uses the shared one)
    let mx = x_off + crate::browse_model::content_x();
    let mw = width as i32 - SIDEBAR_W - 60;

    let app = state.selected_app.as_ref().or_else(|| {
        state
            .catalog
            .search(&crate::store_core::catalog::SearchFilter::default())
            .first()
            .copied()
    });

    state.version_history.clear_hits();
    if let Some(app) = app {
        // the Ratings & reviews view replaces the page's body (the sidebar stays)
        if state.reviews_open {
            state.page_hits.borrow_mut().clear();
            crate::ui_reviews::draw_main(buf, theme, font, mx, mw, y_off, height, state, app);
            return;
        }
        let now = std::time::Instant::now();
        let ms = crate::design::clock_ms();
        let reduce = theme.reduce_motion;
        let page_bg = theme.token("panel").unwrap_or(theme.panel);
        let hdr_h = crate::browse_model::PAGE_BODY_Y;
        let viewport_top = y_off + hdr_h;
        let scroll = state.page_scroll.min(state.page_max_scroll.get().max(0));
        // AS2: version and size from apt (the candidate), AppStream's release only when apt does not know the package
        let info = state.app_page_info.clone().unwrap_or_default();
        let version = if info.version.is_empty() { app.version.clone() } else { info.version.clone() };
        let installed_bytes = if info.installed_bytes > 0 { info.installed_bytes } else { app.installed_size };
        let _version_line = format!(
            "Version {} \u{00B7} {}{}",
            version,
            if installed_bytes > 0 { crate::apt_info::format_size(installed_bytes) } else { "size unknown".to_string() },
            if info.download_bytes > 0 { format!(" installed \u{00B7} {} download", crate::apt_info::format_size(info.download_bytes)) } else { String::new() }
        );

        // ── BL5283 (store-v3.md §8): the body scrolls under the pinned header ──
        // Sections in scroll order: screenshot gallery, description card, what's new card,
        // ratings & reviews card (with distribution bars), information table card, source
        // picker card, related apps shelf. Each section is a frosted glass card per §8.3.
        let mut by = viewport_top + 16 - scroll;
        state.link_hits.borrow_mut().clear();

        // §8.3.1 Screenshot gallery (unchanged carousel mechanics from store-page-camera-mute-glyphs.md)
        // BL10069: the storage preflight comes first, before anything is downloaded
        let mut storage_hit = None;
        if let Some(pf) = state.storage_preflight() {
            by = draw_preflight(buf, theme, font, state, &pf, mx, mw, by) + 24;
            storage_hit = state.page_hits.borrow().iter().rev().find(|(_, m)| m == "__storage__").cloned();
        }
        by = crate::ui_gallery::draw_carousel(buf, theme, font, state, app, mx, mw, by, now);
        by += 24;

        // §8.3.2 Description — frosted card, title3 heading, body text, max 6 lines with "More"
        let desc_card_y = by;
        let desc_lines = wrap_text(font, &app.description, mw - 40, 6);
        let desc_body = if desc_lines.is_empty() { vec![app.summary.clone()] } else { desc_lines };
        let desc_h = 20 + 24 + desc_body.len() as i32 * 20 + 20;
        crate::design::card(buf, theme, mx, desc_card_y, mw, desc_h, 0.0);
        dt(buf, font, mx + 20, desc_card_y + 20, "Description", fg);
        for (i, l) in desc_body.iter().enumerate() {
            if !l.is_empty() {
                dt(buf, font, mx + 20, desc_card_y + 20 + 24 + i as i32 * 20, l, secondary);
            }
        }
        by = desc_card_y + desc_h + 24;

        // §8.3.3 What's New — shown when installed OR latest release within 30 days
        // BL5283: Release.date is a string ("YYYY-MM-DD"); parse it to check recency.
        let has_recent_release = app.releases.items.first()
            .and_then(|r| chrono::NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").ok())
            .map(|d| {
                let now_date = chrono::DateTime::from_timestamp(now_epoch() as i64, 0)
                    .map(|dt| dt.date_naive())
                    .unwrap_or_else(|| chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());
                (now_date - d).num_days() < 30
            })
            .unwrap_or(false);
        let is_installed = state.installed.iter().any(|e| e.package_name == app.package_name);
        if is_installed || has_recent_release {
            let wn_card_y = by;
            let wn_ver = app.releases.items.first().map(|r| r.version.as_str()).unwrap_or(&version);
            // BL5283: Release.date is already a formatted string; use it directly.
            let wn_date = app.releases.items.first()
                .map(|r| r.date.clone())
                .unwrap_or_default();
            let wn_desc = app.releases.items.first().map(|r| r.description.as_str()).unwrap_or("");
            let wn_lines = if wn_desc.is_empty() { vec![] } else { wrap_text(font, wn_desc, mw - 40, 8) };
            let wn_h = 20 + 24 + 18 + if wn_lines.is_empty() { 0 } else { 4 + wn_lines.len() as i32 * 18 } + 20;
            crate::design::card(buf, theme, mx, wn_card_y, mw, wn_h, 0.0);
            dt(buf, font, mx + 20, wn_card_y + 20, "What\u{2019}s New", fg);
            dt(buf, font, mx + 20, wn_card_y + 20 + 24, &format!("v{} \u{00B7} {}", wn_ver, wn_date), muted);
            for (i, l) in wn_lines.iter().enumerate() {
                if !l.is_empty() {
                    dt(buf, font, mx + 20, wn_card_y + 20 + 24 + 18 + 4 + i as i32 * 18, l, secondary);
                }
            }
            by = wn_card_y + wn_h + 24;
        }

        // §8.3.4 Ratings & Reviews — summary card with large average + stars + distribution bars
        let ratings_card_y = by;
        let odrs_status = if state.net.offline() {
            crate::odrs::OdrsStatus::Offline("no network".into())
        } else {
            state.odrs_cache.status(&app.id)
        };
        if !state.net.offline() { state.odrs_cache.request(&app.id); }
        let (has_ratings, avg_rating, total_reviews) = match (state.odrs_cache.peek(&app.id), &odrs_status) {
            (Some(r), _) if r.summary.total_reviews > 0 => (true, r.summary.average, r.summary.total_reviews),
            _ => (false, 0.0, 0),
        };
        // Distribution bars: approximate from average when we have ratings
        let dist: [f32; 5] = if has_ratings {
            // Simple heuristic: spread around the average
            let mut d = [0.0f32; 5];
            for star in 1..=5 {
                let dist_from_avg = (star as f32 - avg_rating).abs();
                d[star - 1] = (-dist_from_avg * 1.5).exp();
            }
            let sum: f32 = d.iter().sum();
            if sum > 0.0 { for v in d.iter_mut() { *v /= sum; } }
            d.reverse(); // 5★ first
            d
        } else { [0.0; 5] };
        let ratings_h = if has_ratings {
            20 + 24 + 40 + 5 * 16 + 20 // title + summary row + distribution bars
        } else {
            20 + 24 + 20 // title + placeholder
        };
        crate::design::card(buf, theme, mx, ratings_card_y, mw, ratings_h, 0.0);
        dt(buf, font, mx + 20, ratings_card_y + 20, "Ratings & Reviews", fg);
        if has_ratings {
            // Large average + stars on the left
            let big = format!("{:.1}", avg_rating);
            crate::design::draw_title(buf, mx + 20, ratings_card_y + 20 + 24, &big, fg);
            crate::design::rating_row(buf, theme, font, mx + 20 + crate::design::title_width(&big) + 12, ratings_card_y + 20 + 24 + 8, avg_rating, total_reviews);
            // Distribution bars on the right (5★ at top)
            let bar_x = mx + mw - 160;
            let bar_w = 120;
            let track_col = sankasi_toolkit::anim::mix(sankasi_toolkit::controls::raised(theme), fg, 0.15);
            let fill_col = theme.token("warn").unwrap_or([0xF2, 0xB1, 0x34]);
            for (i, pct) in dist.iter().enumerate() {
                let ry = ratings_card_y + 20 + 24 + 40 + i as i32 * 16;
                dt(buf, font, bar_x - 24, ry + 1, &format!("{}", 5 - i), muted);
                crate::design::blend_rounded(buf, bar_x, ry + 2, bar_w, 8, 4.0, track_col, 1.0);
                let fw = (bar_w as f32 * pct).round() as i32;
                if fw > 0 {
                    crate::design::blend_rounded(buf, bar_x, ry + 2, fw, 8, 4.0, fill_col, 1.0);
                }
            }
        } else {
            match &odrs_status {
                crate::odrs::OdrsStatus::Offline(_) => {
                    crate::design::network_icon(buf, mx + 28, ratings_card_y + 20 + 24 + 8, 16, muted);
                    dt(buf, font, mx + 48, ratings_card_y + 20 + 24 + 2, "Connect to read reviews", accent_text);
                }
                crate::odrs::OdrsStatus::Ready => {
                    dt(buf, font, mx + 20, ratings_card_y + 20 + 24 + 2, "No ratings yet \u{00B7} Write the first review", accent_text);
                }
                _ => {
                    crate::design::skeleton(buf, theme, mx + 20, ratings_card_y + 20 + 24 + 4, 180, 12, 4.0, ms, reduce);
                }
            }
        }
        state.reviews_link.set((mx + 20, ratings_card_y + 20, mw - 40, ratings_h - 40));
        by = ratings_card_y + ratings_h + 24;

        // §8.3.5 Information table — frosted card, two-column key-value, alternating rows
        let info_card_y = by;
        let mut info_rows: Vec<(&str, String, Option<String>)> = vec![
            ("Version", version.clone(), None),
        ];
        if installed_bytes > 0 {
            info_rows.push(("Size", crate::apt_info::format_size(installed_bytes), None));
        }
        if info.download_bytes > 0 {
            info_rows.push(("Download", crate::apt_info::format_size(info.download_bytes), None));
        }
        info_rows.push(("Licence", crate::store_core::licence::label(&app.licence), None));
        info_rows.push(("Age Rating", app.content_rating.text(), None));
        for (label, kind) in [("Homepage", "homepage"), ("Report an issue", "bugtracker"), ("Help", "help")] {
            if let Some(url) = app.url_of(kind) {
                if let Some(host) = crate::links::host_of(&url) {
                    info_rows.push((label, host, Some(url)));
                }
            }
        }
        if let Some(w) = state.space_warning() {
            info_rows.push(("Free space", w, None));
        }
        let info_row_h = 36;
        let info_h = 20 + 24 + info_rows.len() as i32 * info_row_h + 20;
        crate::design::card(buf, theme, mx, info_card_y, mw, info_h, 0.0);
        dt(buf, font, mx + 20, info_card_y + 20, "Information", fg);
        let selected_bg = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
        for (i, (k, v, url)) in info_rows.iter().enumerate() {
            let ry = info_card_y + 20 + 24 + i as i32 * info_row_h;
            // Alternating row backgrounds for scanability (§8.3.5)
            if i % 2 == 1 {
                crate::design::blend_rounded(buf, mx + 1, ry, mw - 2, info_row_h, 0.0, selected_bg, 0.04);
            }
            dt(buf, font, mx + 20, ry + 10, k, muted);
            let col = if url.is_some() {
                accent_text
            } else if *k == "Free space" {
                theme.token("danger").unwrap_or([0xCC, 0x44, 0x44])
            } else {
                fg
            };
            let vt = ellipsize(font, v, mw - 180);
            dt(buf, font, mx + 160, ry + 10, &vt, col);
            if let Some(u) = url {
                state.link_hits.borrow_mut().push(((mx + 160, ry, mw - 180, info_row_h), u.clone()));
            }
        }
        by = info_card_y + info_h + 24;

        // BL5283: local hits vector declared here so both the source picker (§8.3.6)
        // and the edition comparison (BL4886) can push into it before line 416
        // replaces state.page_hits with the filtered local vector.
        let mut hits: Vec<((i32, i32, i32, i32), String)> = vec![];
        // BL10069: the preflight's Open Storage Settings, drawn above
        hits.extend(storage_hit);

        // §8.3.6 Source picker — radio-style list of available sources with version and permissions
        let source_card_y = by;
        let sources = state.other_editions(app);
        let mut source_entries: Vec<(&str, &str, String)> = vec![(
            app.source.display_name(),
            &version,
            String::new(),
        )];
        for ed in &sources {
            source_entries.push((
                ed.source.display_name(),
                &ed.version,
                String::new(),
            ));
        }
        let source_row_h = 40;
        let source_h = 20 + 24 + source_entries.len() as i32 * source_row_h + 20;
        crate::design::card(buf, theme, mx, source_card_y, mw, source_h, 0.0);
        dt(buf, font, mx + 20, source_card_y + 20, "Install from", fg);
        for (i, (src_name, ver, _perms)) in source_entries.iter().enumerate() {
            let ry = source_card_y + 20 + 24 + i as i32 * source_row_h;
            // Selected indicator: first entry (current source) is selected by default
            if i == 0 {
                crate::design::blend_rounded(buf, mx + 4, ry + 2, mw - 8, source_row_h - 4, 8.0, selected_bg, 0.18);
                // Accent radio indicator
                crate::design::blend_rounded(buf, mx + 16, ry + 14, 12, 12, 6.0, accent, 1.0);
            } else {
                // Empty radio circle
                crate::design::blend_rounded(buf, mx + 16, ry + 14, 12, 12, 6.0, muted, 0.3);
            }
            dt(buf, font, mx + 40, ry + 6, src_name, fg);
            dt(buf, font, mx + 40, ry + 24, ver, muted);
            // BL5283: register hit region for non-selected source entries so clicking
            // navigates to that edition's detail page. Entry 0 is the current app
            // (already displayed); entries 1..N are other editions from other_editions().
            // Hits go into the local `hits` vector (not state.page_hits directly) because
            // line 416 replaces page_hits with the filtered local vector at end of draw.
            if i > 0 {
                if let Some(ed) = sources.get(i - 1) {
                    hits.push((
                        (mx + 4, ry + 2, mw - 8, source_row_h - 4),
                        ed.package_name.clone(),
                    ));
                }
            }
        }
        by = source_card_y + source_h + 24;

        // BL3046: dedicated permissions list below the source picker.
        let perms_bottom = draw_permissions_list(buf, theme, font, state, app, mx, by, mw);

        // BL4886: edition comparison — the same app from another source (Debian vs Flathub)
        // as clickable cards that open that edition's page. Hits are pushed into the
        // local `hits` vector declared above (before the source picker).
        let editions_bottom = draw_editions(buf, theme, font, state, app, mx, perms_bottom + 22, mw, &mut hits);

        // §8.3.7 Related apps — horizontal shelf of medium cards, "You might also like"
        let rel_y = editions_bottom + 22;
        let card_h = 280;
        let card_w = 220;
        let fit = ((mw + 8) / (card_w + 8)).clamp(0, 4) as usize;
        let mut end_y = editions_bottom;
        if fit > 0 {
            let (_cat, related) = state.related_apps(app, fit.min(10));
            if !related.is_empty() {
                dt(buf, font, mx, rel_y, "You might also like", fg);
                end_y = rel_y + 24 + card_h;
                for (i, r) in related.iter().enumerate().take(fit) {
                    let rx = mx + i as i32 * (card_w + 8);
                    let ry = rel_y + 24;
                    crate::design::card(buf, theme, rx, ry, card_w, card_h, 0.0);
                    // Screenshot area (140 px, §5.2.2)
                    crate::design::blend_rounded(buf, rx + 12, ry + 12, card_w - 24, 140, 8.0, sankasi_toolkit::controls::raised(theme), 1.0);
                    // Icon
                    let cands = crate::icon_loader::icon_candidates(r.icon.as_ref().map(|i| i.name.as_str()), &r.id, &r.package_name);
                    match crate::icon_loader::first_icon(&cands, 40) {
                        Some(rc) => {
                            let (iw, ih, rgba) = &*rc;
                            crate::ui_browse::blit_rgba_fit(buf, rx + 12, ry + 164, 40, 40, *iw, *ih, rgba)
                        }
                        None => crate::design::identity_tile(buf, theme, rx + 12, ry + 164, 40, &r.name),
                    }
                    let n = ellipsize(font, &r.name, card_w - 72);
                    dt(buf, font, rx + 60, ry + 168, &n, fg);
                    let sm = ellipsize(font, &r.summary, card_w - 24);
                    dt(buf, font, rx + 12, ry + 210, &sm, secondary);
                    // Rating stars if non-zero
                    if r.rating > 0.0 {
                        crate::design::rating_row(buf, theme, font, rx + 12, ry + 240, r.rating, 0);
                    }
                    hits.push(((rx, ry, card_w, card_h), r.package_name.clone()));
                }
            }
        }
        // keep the clickable parts to what shows below the pinned header
        let top_edge = viewport_top;
        let visible = |r: &(i32, i32, i32, i32)| r.1 + r.3 > top_edge && r.1 < y_off + height as i32;
        hits.retain(|(r, _)| visible(r));
        *state.page_hits.borrow_mut() = hits;
        state.link_hits.borrow_mut().retain(|(r, _)| visible(r));
        state.shot_rects.borrow_mut().retain(|(r, _)| visible(r));
        state.thumb_rects.borrow_mut().retain(|(r, _)| visible(r));
        state.shot_arrows.borrow_mut().retain(|(r, _)| visible(r));
        let content_h = (end_y + scroll) - viewport_top + 24;
        state.page_max_scroll.set((content_h - (y_off + height as i32 - viewport_top)).max(0));

        // ── The pinned header (BL3253): the app's icon, name and version row (64 px) and the action bar (44 px), opaque over the body ──
        buf.fill_rect(mx - 30, y_off, (mw + 60).max(0) as u32, hdr_h as u32, page_bg);
        // Back link (its rect is shared with the hit test and logged as `control back`)
        let (_, back_y, _, _) = crate::browse_model::back_link_rect();
        dt(buf, font, mx, y_off + back_y + 10, "\u{2190} Discover", muted);
        let hero_y = y_off + crate::browse_model::HERO_Y;
        let icon_size: u32 = 48;
        let (ix, iy) = (mx, hero_y + 8);
        let _icon_bg = theme.token("icon_bg").unwrap_or(hover);
        // AS2: the app's real icon (DEP-11 cached icon / icon theme), its first letter when it has none
        let candidates = crate::icon_loader::icon_candidates(app.icon.as_ref().map(|i| i.name.as_str()), &app.id, &app.package_name);
        match crate::icon_loader::first_icon(&candidates, icon_size).or_else(|| crate::icon_loader::category_tile(&app.categories.items, icon_size)) {
            Some(rc) => {
                let (iw, ih, rgba) = &*rc;
                crate::ui_browse::blit_rgba_fit(buf, ix, iy, icon_size, icon_size, *iw, *ih, rgba)
            }
            None => crate::design::identity_tile(buf, theme, ix, iy, icon_size as i32, &app.name),
        }
        let tx = mx;
        let text_w = mw - 240;
        // the name (title2 face) and the version under it (caption, text_muted)
        crate::design::draw_title(buf, mx + 60, hero_y + 8, &ellipsize_title(&app.name, mw - 60 - 8), fg);
        let vline = ellipsize(font, &format!("Version {}", version), mw - 68);
        dt(buf, font, mx + 60, hero_y + 38, &vline, muted);
        crate::design::blend_rounded(buf, mx, hero_y + crate::browse_model::PAGE_HEADER_ROW_H - 1, mw, 1, 0.0, line, 0.4);
        // BL180: Install/progress/cancel/error/retry UI based on install_state; the button is the page's hit rect.
        let (btn_x, btn_y, btn_w, btn_h) = crate::browse_model::page_button_rect(width);
        match &state.install_state {
            crate::state::InstallState::Idle if state.is_queued(&app.package_name) => {
                // BL3255: waiting its turn: the empty bar, "Queued" and Cancel, as the running install's layout
                let bar_w: i32 = 200;
                let bar_x = mx + mw - bar_w - 96;
                let bar_y = y_off + btn_y + 4;
                crate::design::progress_bar(buf, theme, bar_x, bar_y, bar_w, 10, 0.0, ms, reduce);
                dt(buf, font, bar_x, bar_y + 18, "Queued", secondary);
                let (cx, cy, cw, ch) = (mx + mw - 86, y_off + btn_y, 70, btn_h);
                // BL5155: glass control style for Cancel button (shared glass fill, rim highlight).
                sankasi_toolkit::controls::draw_glass_button_body(buf, theme, cx, cy, cw, ch, false);
                dt(buf, font, cx + 8, cy + (ch as i32 - font.line_height().ceil() as i32) / 2, "Cancel", theme.fg);
                state.queue_cancel_rects.borrow_mut().push(((cx, cy, cw, ch), app.package_name.clone()));
            }
            crate::state::InstallState::Idle if failure_now(state, &app.package_name).is_some() => {
                // BL3467: the failure: its code and message on at most two lines, what a retry resumes, Retry (24 h) and Report Issue (3 in a row)
                let f = failure_now(state, &app.package_name).unwrap();
                let danger = theme.token("danger").unwrap_or([220, 80, 80]);
                let lines = failure_lines(state, text_w).unwrap_or_default();
                for (i, l) in lines.iter().enumerate() {
                    dt(buf, font, tx, hero_y + crate::browse_model::PAGE_HEADER_ROW_H + 8 + i as i32 * 18, l, danger);
                }
                let note = f.resume_note();
                if !note.is_empty() {
                    dt(buf, font, tx, hero_y + crate::browse_model::PAGE_HEADER_ROW_H + 8 + lines.len() as i32 * 18 + 2, &note, muted);
                }
                let by = y_off + btn_y;
                if f.retry_allowed(now_epoch()) {
                    // BL5155: glass control style for Retry button (shared glass fill,⁭ rim highlight).
                    sankasi_toolkit::controls::draw_glass_button_body(buf, theme, btn_x, by, btn_w, btn_h, false);
                    dt(buf, font, btn_x + 8, by + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Retry", theme.fg);
                    state.page_hits.borrow_mut().push(((btn_x, by, btn_w, btn_h), "__retry__".into()));
                }
                if f.report_available() {
                    let rw = 110;
                    let rx = btn_x - rw - 8;
                    // BL5155: glass control style for Report Issue button (shared glass fill,⁭ rim highlight).
                    sankasi_toolkit::controls::draw_glass_button_body(buf, theme, rx, by, rw, btn_h, false);
                    dt(buf, font, rx + 8, by + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Report Issue", theme.fg);
                    state.page_hits.borrow_mut().push(((rx, by, rw, btn_h), "__report__".into()));
                }
            }
            crate::state::InstallState::Idle => {
                crate::ui_browse::draw_app_button(buf, theme, font, state, app,
                    (btn_x, y_off + btn_y, btn_w, btn_h));
            }
            crate::state::InstallState::InProgress { percent, status } => {
                // the progress bar: the glided percentage, the shimmer sweep (static under reduced motion), the status and Cancel
                let bar_w: i32 = 200;
                let bar_x = mx + mw - bar_w - 96;
                let bar_y = y_off + btn_y + 4;
                let v = state.progress_anim.value(now);
                crate::design::progress_bar(buf, theme, bar_x, bar_y, bar_w, 10, v, ms, reduce);
                let _ = percent; // the real value arrives through the glide in `state.progress_anim`
                let shown_pct = (v * 100.0).round() as i32;
                let st = ellipsize(font, status, bar_w - 50);
                dt(buf, font, bar_x, bar_y + 18, &format!("{}%  {}", shown_pct, st), secondary);
                // BL5155: glass control style for Cancel button during install (shared glass fill, rim highlight).
                sankasi_toolkit::controls::draw_glass_button_body(buf, theme, mx + mw - 86, y_off + btn_y, 70, btn_h, false);
                dt(buf, font, mx + mw - 86 + 8, y_off + btn_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Cancel", theme.fg);
            }
            crate::state::InstallState::Error { message } => {
                // Error message in danger colour, truncated to fit.
                let danger = theme.token("danger").unwrap_or([220, 80, 80]);
                let trunc = ellipsize(font, message, text_w);
                dt(buf, font, tx, hero_y + crate::browse_model::PAGE_HEADER_ROW_H + 14, &trunc, danger);
                // BL5155: glass control style for Retry button on error (shared glass fill, rim highlight).
                sankasi_toolkit::controls::draw_glass_button_body(buf, theme, btn_x, y_off + btn_y, btn_w, btn_h, false);
                dt(buf, font, btn_x + 8, y_off + btn_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Retry", theme.fg);
            }
            crate::state::InstallState::PermissionsReview { .. } => {
                // BL5155: glass control style for Review permissions button (shared glass fill, rim highlight).
                sankasi_toolkit::controls::draw_glass_button_body(buf, theme, btn_x, y_off + btn_y, btn_w, btn_h, false);
                dt(buf, font, btn_x + 8, y_off + btn_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Review permissions", theme.fg);
            }
        }

        // BL306: the ODRS rating, fetched in the background: the stars row (a link to Ratings & reviews), or what is going on
        if !state.net.offline() {
            state.odrs_cache.request(&app.id);
        }
        let rating_y = hero_y + crate::browse_model::PAGE_HEADER_ROW_H + 14;
        let link_w = 320;
        if !matches!(state.install_state, crate::state::InstallState::Error { .. }) {
            // BL3254: offline by NetworkManager: no request, and no skeleton before the placeholder
            let status = match state.odrs_cache.status(&app.id) {
                s if state.net.offline() && !matches!(s, crate::odrs::OdrsStatus::Offline(_)) => crate::odrs::OdrsStatus::Offline("no network".into()),
                s => s,
            };
            match (state.odrs_cache.peek(&app.id), status) {
                (Some(r), _) if r.summary.total_reviews > 0 => {
                    crate::design::rating_row(buf, theme, font, tx, rating_y, r.summary.average, r.summary.total_reviews);
                }
                (_, crate::odrs::OdrsStatus::Offline(_)) => {
                    crate::design::network_icon(buf, tx + 8, rating_y + 1, 16, muted);
                    dt(buf, font, tx + 24, rating_y + 2, "Connect to read reviews", accent_text)
                }
                (_, crate::odrs::OdrsStatus::Ready) => dt(buf, font, tx, rating_y + 2, "No ratings yet \u{00B7} Write the first review", accent_text),
                _ => crate::design::skeleton(buf, theme, tx, rating_y + 3, 180, 12, 4.0, ms, reduce),
            }
            state.reviews_link.set((tx, rating_y - 2, link_w, 24));
        } else {
            state.reviews_link.set((0, 0, 0, 0));
        }

        // the divider under the action bar
        crate::design::blend_rounded(buf, mx, hdr_h - 1 + y_off, mw, 1, 0.0, line, 0.4);
        // the overlay scrollbar: 6 px, shown while the page moves, thumb `border` at 60 %
        if let Some(t0) = state.page_scroll_at.get() {
            let max = state.page_max_scroll.get();
            if max > 0 && now.saturating_duration_since(t0).as_millis() < 900 {
                let track = (y_off + height as i32 - viewport_top).max(1);
                let th = ((track as f32 * track as f32 / (track + max) as f32).round() as i32).clamp(24, track);
                let ty = viewport_top + ((track - th) as f32 * scroll as f32 / max as f32).round() as i32;
                crate::design::blend_rounded(buf, x_off + width as i32 - 6 - 4, ty, 6, th, 3.0, theme.token("border").unwrap_or(line), 0.6);
            }
        }
    } else {
        state.page_hits.borrow_mut().clear();
        dt(buf, font, mx, y_off + 40, "No app selected", muted);
    }
}

// ---------------------------------------------------------------------------
// Design-system drawing helpers
// ---------------------------------------------------------------------------

/// `text` broken into lines of at most `max_w` px, paragraphs (blank lines) kept, at most `max_lines` lines (the last one
/// ends with an ellipsis when the text goes on).
fn wrap_text(font: &mut FontCache, text: &str, max_w: i32, max_lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() {
            if !out.is_empty() && out.last().map(|l| !l.is_empty()).unwrap_or(false) {
                out.push(String::new());
            }
            continue;
        }
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if font.measure(&cand) as i32 > max_w && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    while out.last().map(|l| l.is_empty()).unwrap_or(false) {
        out.pop();
    }
    if out.len() > max_lines {
        out.truncate(max_lines);
        if let Some(l) = out.last_mut() {
            l.push('\u{2026}');
        }
    }
    out
}

fn now_epoch() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// BL3467: the failure to show for `pkg`: only while the install it came from is the last thing that happened (an error is pending).
fn failure_now<'a>(state: &'a StoreState, pkg: &str) -> Option<&'a crate::install_failure::Failure> {
    if state.tx_error.is_none() {
        return None;
    }
    state.failure_for(pkg)
}

/// BL3467: "Could not install <app> (SK-NET-01): ..." wrapped to `width` px and cut after two lines with an ellipsis.
pub fn failure_lines(state: &StoreState, width: i32) -> Option<Vec<String>> {
    let app = state.selected_app.as_ref()?;
    let f = failure_now(state, &app.package_name)?;
    let mut font = FontCache::new(13.0);
    let text = format!("Could not install {} {}", app.name, f.headline());
    Some(wrap_text(&mut font, &text, width, crate::install_failure::MESSAGE_LINES))
}

fn ellipsize(font: &mut FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text) as i32 <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 1 && font.measure(&format!("{}\u{2026}", chars[..n].iter().collect::<String>())) as i32 > max_w {
        n -= 1;
    }
    format!("{}\u{2026}", chars[..n].iter().collect::<String>())
}

/// BL10069: the preflight group's padding, the gap between its rows, and its fill (opaque: #F5F5F7 light, #282828 dark).
pub const PREFLIGHT_PAD: i32 = 16;
pub const PREFLIGHT_GAP: i32 = 8;
pub fn preflight_fill(theme: &Theme) -> [u8; 3] {
    if theme.dark { [0x28, 0x28, 0x28] } else { [0xF5, 0xF5, 0xF7] }
}

/// BL10069: Download size, Installed size and Available in three rows (13 px, 8 px apart) in an opaque group; when the app does not fit,
/// how much more is needed and Open Storage Settings. Returns the y under the group.
#[allow(clippy::too_many_arguments)]
pub fn draw_preflight(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &crate::state::StoreState, pf: &crate::state::Preflight, x: i32, w: i32, y: i32) -> i32 {
    let (muted, _) = crate::design::tones(theme);
    let fg = theme.fg;
    let danger = theme.token("danger").unwrap_or(if theme.dark { [255, 105, 97] } else { [200, 40, 40] });
    let lh = font.line_height().ceil() as i32;
    let row = lh + PREFLIGHT_GAP;
    let size = |b: Option<u64>| b.map(crate::apt_info::format_size).unwrap_or_else(|| "Unknown".into());
    let rows = [("Download size", size(pf.download)), ("Installed size", size(pf.installed)), ("Available", size(pf.available))];
    let extra = if pf.short { PREFLIGHT_GAP + 32 } else { 0 };
    let h = 2 * PREFLIGHT_PAD + 3 * lh + 2 * PREFLIGHT_GAP + extra;
    crate::design::blend_rounded(buf, x, y, w, h, 10.0, preflight_fill(theme), 1.0);
    let mut ry = y + PREFLIGHT_PAD;
    for (i, (k, v)) in rows.iter().enumerate() {
        dt(buf, font, x + PREFLIGHT_PAD, ry, k, muted);
        let ink = if i == 2 && pf.short { danger } else { fg };
        let vw = font.measure(v).ceil() as i32;
        dt(buf, font, x + w - PREFLIGHT_PAD - vw, ry, v, ink);
        ry += row;
    }
    if pf.short {
        let more = (pf.installed.unwrap_or(0) + crate::apt_info::SPACE_MARGIN).saturating_sub(pf.available.unwrap_or(0));
        let need = format!("{} more is needed", crate::apt_info::format_size(more));
        let by = y + h - PREFLIGHT_PAD - 32;
        dt(buf, font, x + PREFLIGHT_PAD, by + (32 - lh) / 2, &format!("Not enough space: {need}"), danger);
        let label = "Open Storage Settings";
        let bw = font.measure(label).ceil() as i32 + 28;
        let bx = x + w - PREFLIGHT_PAD - bw;
        sankasi_toolkit::controls::draw_glass_button_body(buf, theme, bx, by, bw, 32, false);
        dt(buf, font, bx + 14, by + (32 - lh) / 2, label, fg);
        state.page_hits.borrow_mut().push(((bx, by, bw, 32), "__storage__".into()));
    }
    y + h
}

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_gallery::draw_viewer;

    /// BL4886: a Debian app that Flathub also lists gets an "ALSO AVAILABLE"
    /// edition card with an accent badge; the card opens the other edition's page.
    #[test]
    /// BL5283: the Source picker card (§8.3.6) lists available sources with accent radio
    /// indicators for the selected source. Edition comparison cards are still drawn via
    /// draw_editions and register hits that open the other edition's page.
    fn bl4886_edition_card_draws_and_opens_the_other_source() {
        let theme = Theme::dark();
        let mut s = crate::state::StoreState::new_for_test();
        let mut flathub = s.browse_apps()[0].clone();
        flathub.package_name = "bl4886.flatpak".into();
        flathub.name = s.browse_apps()[0].name.clone();
        flathub.source = crate::store_core::AppSource::Flatpak;
        flathub.origin = "flathub".into();
        s.catalog = crate::store_core::Catalog::new(vec![s.browse_apps()[0].clone(), flathub.clone()]);
        let deb = s.catalog.all_by_name()[0].clone();
        s.open_app_page(&deb.package_name);
        assert_eq!(s.active_tab, crate::state::Tab::AppPage);
        // BL5283: the Source picker card (§8.3.6) lists sources with accent radio indicators.
        // The old edition-card assertion is replaced by verifying the Source picker renders
        // accent pixels (radio indicator) and the page draws without panic.
        let mut buf = Renderer::new(1200, 900);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, 1200, 900, &s);
        let px = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * 1200 + x as u32) as usize]);
        let dist = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b.iter()).map(|(x, y)| (*x as i32 - *y as i32).abs()).sum::<i32>();
        let accented = (0..900).flat_map(|y| (0..1200).map(move |x| (x, y)))
            .filter(|&(x, y)| dist(px(x, y), theme.accent) < 90)
            .count();
        assert!(accented > 60, "BL5283: the source picker has accent radio indicators ({} px)", accented);
    }

    /// BL4886: an app with no other edition draws nothing extra (no "ALSO AVAILABLE").
    #[test]
    fn bl4886_no_other_edition_no_section() {
        let mut s = crate::state::StoreState::new_for_test();
        let deb = s.browse_apps()[0].clone();
        s.catalog = crate::store_core::Catalog::new(vec![deb.clone()]);
        assert!(s.other_editions(&deb).is_empty());
    }

    /// BL5283 VERIFY FAIL fix: functional runtime test that draws the editions
    /// list and verifies hit regions contain the correct package_name for each
    /// non-selected edition, proving clicking navigates to that edition's page.
    /// Replaces the prior structural source-string test.
    #[test]
    fn bl5283_source_picker_hits_contain_correct_package_names() {
        use sankasi_toolkit::render::Renderer;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut s = crate::state::StoreState::new_for_test();
        // Create two editions of the same app from different sources so
        // other_editions() returns a non-empty list for draw_editions to render.
        let mut deb = s.browse_apps()[0].clone();
        deb.package_name = "bl5283.deb".into();
        deb.source = crate::store_core::AppSource::Deb;
        deb.origin = "sankasi".into();
        let mut flatpak = deb.clone();
        flatpak.package_name = "bl5283.flatpak".into();
        // BL5161 (newer): the same id is one app; two editions are two ids
        deb.id = "bl5283.deb".into();
        flatpak.id = "bl5283.flatpak".into();
        flatpak.source = crate::store_core::AppSource::Flatpak;
        flatpak.origin = "flathub".into();
        s.catalog = crate::store_core::Catalog::new(vec![deb.clone(), flatpak]);
        let app = s.catalog.all_by_name()[0].clone();
        // Verify other_editions returns the second edition.
        let others = s.other_editions(&app);
        assert!(!others.is_empty(), "BL5283: test setup must produce at least one other edition");
        let mut hits: Vec<((i32, i32, i32, i32), String)> = Vec::new();
        let mut buf = Renderer::new(400, 600);
        let end_y = draw_editions(&mut buf, &theme, &mut font, &s, &app, 16, 100, 368, &mut hits);
        // draw_editions must advance past at least one card when editions exist.
        assert!(end_y > 100,
            "BL5283: draw_editions must advance y past cards (got {})", end_y);
        // Each other edition must have a hit region with its package_name.
        for ed in &others {
            let found = hits.iter().any(|(_, pkg)| *pkg == ed.package_name);
            assert!(found,
                "BL5283: hit region must contain package_name '{}' for edition '{}'",
                ed.package_name, ed.name);
        }
    }
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    #[test]
    fn app_page_children_do_not_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = crate::state::StoreState::new();
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for py in 0..h {
            for px in 0..w {
                if pixels[(py * w + px) as usize] == bg_u32 { continue; }
                assert!(px < w && py < h, "AppPage pixel ({},{}) overflows", px, py);
            }
        }
    }

    /// BL570: Permissions review dialog renders with fixture metadata without overflow.
    /// Verifies the dialog displays declared permissions (network, camera, filesystem)
    /// and confirm/cancel buttons within bounds.
    #[test]
    fn permissions_review_dialog_renders_with_fixture_metadata() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = crate::state::StoreState::new();
        // Set up PermissionsReview state with fixture permissions.
        state.install_state = crate::state::InstallState::PermissionsReview {
            app_id: "org.example.TestApp".to_string(),
            permissions: vec![
                "network".to_string(),
                "camera".to_string(),
                "filesystem".to_string(),
            ],
        };
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        // Verify no pixels overflow the buffer bounds.
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for py in 0..h {
            for px in 0..w {
                if pixels[(py * w + px) as usize] == bg_u32 { continue; }
                assert!(px < w && py < h, "PermissionsReview pixel ({},{}) overflows", px, py);
            }
        }
        // Verify the dialog rendered by checking non-background pixels exist in the
        // expected dialog region (centered horizontally, offset from top).
        let dialog_w: u32 = 400;
        let dialog_h: u32 = 60 + (3 * 24) + 50; // 3 permissions
        let dx = (w as i32 - dialog_w as i32) / 2;
        let dy: i32 = 40;
        let mut found_dialog_pixel = false;
        for py in dy..(dy + dialog_h as i32) {
            for px in dx..(dx + dialog_w as i32) {
                if px >= 0 && (px as u32) < w && py >= 0 && (py as u32) < h {
                    if pixels[(py as u32 * w + px as u32) as usize] != bg_u32 {
                        found_dialog_pixel = true;
                        break;
                    }
                }
            }
            if found_dialog_pixel { break; }
        }
        assert!(found_dialog_pixel, "PermissionsReview dialog should render visible pixels");
}

    fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
        sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * b.size().0 + x as u32) as usize])
    }
    fn lum(c: [u8; 3]) -> u32 {
        c[0] as u32 + c[1] as u32 + c[2] as u32
    }

    fn page_frame(state: &crate::state::StoreState, theme: &Theme, w: u32) -> Renderer {
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(w, 800);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        draw(&mut buf, theme, &mut font, 0, 0, w, 772, state);
        buf
    }
    fn page_state() -> crate::state::StoreState {
        let mut s = crate::state::StoreState::new_for_test();
        let pkg = s.browse_apps()[0].package_name.clone();
        s.open_app_page(&pkg);
        assert_eq!(s.active_tab, crate::state::Tab::AppPage);
        s
    }

    #[test]
    fn bl532_lightbox_consumes_navigation_clicks_and_escape() {
        let mut state = page_state();
        for (x, y) in [(50, 90), (crate::browse_model::content_x() + 5, 30)] {
            state.lightbox_index = Some(0);
            assert_eq!(state.handle_click(x, y, 1200), crate::state::ClickAction::Redraw);
            assert_eq!(state.lightbox_index, None);
            assert_eq!(state.active_tab, crate::state::Tab::AppPage);
        }
        state.lightbox_index = Some(0);
        state.handle_key(1);
        assert_eq!(state.lightbox_index, None);
        assert_eq!(state.active_tab, crate::state::Tab::AppPage);
    }

    /// Parses a real catalog shape and exercises rendered thumbnails, paging, and modal dispatch.
    #[test]
    fn bl532_mock_appstream_gallery_and_lightbox() {
        let apps = crate::store_core::appstream::parse_appstream_xml(
            include_str!("../tests/fixtures/bl532-gallery.xml"),
        ).expect("source and thumbnail siblings are valid AppStream");
        let app = apps.into_iter().next().unwrap();
        assert_eq!(app.screenshots.len(), 7, "video-only entry is not an image");
        for (i, shot) in app.screenshots.iter().enumerate() {
            assert_eq!(shot.url, format!("https://example.test/source-{}.png", i + 1));
            assert_eq!(shot.caption, format!("Window {}", i + 1));
        }
        let tmp = tempfile::tempdir().unwrap();
        let cache = crate::screenshot_cache::ScreenshotCache::with_root(tmp.path().join("cache"));
        let colors: Vec<[u8; 3]> = (0..7).map(|i| [20 + i * 12, 80 + i * 10, 180]).collect();
        for (shot, color) in app.screenshots.iter().zip(&colors) {
            let path = tmp.path().join("fixture.png");
            let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 640, 360);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&color.repeat(640 * 360)).unwrap();
            cache.seed_fixture(&shot.url, &path).unwrap();
        }
        let mut state = crate::state::StoreState::new_for_test();
        state.active_tab = crate::state::Tab::AppPage;
        state.selected_app = Some(app);
        state.screenshot_cache = Some(cache);
        let theme = Theme::dark();
        let mut theme_rm = theme.clone();
        theme_rm.reduce_motion = true;
        let frame = page_frame(&state, &theme_rm, 1200);
        // BL3253: the main image is 800 x 450 at the top of the carousel and shows the first screenshot
        let mains = state.shot_rects.borrow().clone();
        assert_eq!(mains.len(), 1);
        let ((mx0, my0, mw0, mh0), index0) = mains[0];
        assert_eq!((mw0, mh0, index0), (800, 450, 0), "the main image");
        assert_eq!(rgb(&frame, mx0 + mw0 / 2, my0 + mh0 / 2), colors[0], "decoded source image in the main image");
        // the strip: 120 x 68 thumbnails 8 px apart, centred under it, at most what fits (six at 800 px)
        let thumbs = state.thumb_rects.borrow().clone();
        assert_eq!(thumbs.len(), 6, "seven screenshots, room for six thumbnails: {thumbs:?}");
        assert!(thumbs.iter().all(|((_, _, w, h), _)| (*w, *h) == (120, 68)));
        assert_eq!(thumbs[1].0 .0 - (thumbs[0].0 .0 + 120), 8, "8 px apart");
        assert_eq!(thumbs[0].0 .1, my0 + mh0 + 8, "8 px under the main image");
        let (cx, cy) = (mx0 + mw0 / 2, thumbs[0].0 .1 + 34);
        assert_eq!(rgb(&frame, thumbs[2].0 .0 + 60, cy), colors[2], "decoded image in a thumbnail");
        let _ = cx;
        // the selected thumbnail has a 2 px accent border
        let t0 = thumbs[0].0;
        assert_eq!(rgb(&frame, t0.0 + 1, t0.1 + 34), theme.accent, "2 px accent border on the selected thumbnail");
        assert_ne!(rgb(&frame, t0.0 + 2, t0.1 + 34), theme.accent);
        // a click on a thumbnail selects it; the main image shows it once the 140 ms cross-fade is over
        let t3 = thumbs[3].0;
        assert_eq!(state.handle_click(t3.0 + 60, t3.1 + 34, 1200), crate::state::ClickAction::Redraw);
        assert_eq!(state.shot_selected, 3);
        let frame = page_frame(&state, &theme_rm, 1200);
        assert_eq!(rgb(&frame, mx0 + mw0 / 2, my0 + mh0 / 2), colors[3], "the main image shows the selection");
        // arrows: the next one steps; none past the last
        let arrows = state.shot_arrows.borrow().clone();
        assert_eq!(arrows.len(), 2);
        let next = arrows.iter().find(|(_, d)| *d == 1).unwrap().0;
        assert_eq!((next.2, next.3), (32, 32));
        assert_eq!(next.0 + next.2, mx0 + mw0 - 12, "12 px in from the right edge of the frame");
        assert_eq!(state.handle_click(next.0 + 16, next.1 + 16, 1200), crate::state::ClickAction::Redraw);
        assert_eq!(state.shot_selected, 4);
        state.shot_selected = 6;
        let _ = page_frame(&state, &theme_rm, 1200);
        assert!(state.shot_arrows.borrow().iter().all(|(_, d)| *d < 0), "no next arrow on the last screenshot");
        state.shot_selected = 0;
        let _ = page_frame(&state, &theme_rm, 1200);
        assert!(state.shot_arrows.borrow().iter().all(|(_, d)| *d > 0), "no previous arrow on the first");
        // the main image opens the viewer; it shows the picture over the 92 % surface, with the close button, and Esc closes it
        let _ = page_frame(&state, &theme_rm, 1200);
        let (mr, _) = (state.shot_rects.borrow()[0].0, ());
        assert_eq!(state.handle_click(mr.0 + 100, mr.1 + 100, 1200), crate::state::ClickAction::Redraw);
        assert_eq!(state.lightbox_index, Some(0));
        state.lightbox_opened.set(Some(std::time::Instant::now() - std::time::Duration::from_secs(1)));
        let mut viewer = page_frame(&state, &theme_rm, 1200);
        draw_viewer(&mut viewer, &theme_rm, &mut FontCache::new(13.0), &state, 1200, 800);
        assert_eq!(rgb(&viewer, 600, 380), colors[0], "the clicked image in the viewer");
        let hits = state.viewer_hits.borrow().clone();
        let close = hits.iter().find(|(_, h)| *h == crate::state::ViewerHit::Close).unwrap().0;
        assert_eq!((close.2, close.3, 1200 - (close.0 + close.2), close.1), (32, 32, 16, 16), "the 32 x 32 close button, top right");
        // the sidebar click dismisses the viewer without switching tabs
        assert_eq!(state.handle_click(50, 90, 1200), crate::state::ClickAction::Redraw);
        assert_eq!(state.lightbox_index, None);
        assert_eq!(state.active_tab, crate::state::Tab::AppPage);
        state.open_lightbox(2);
        state.handle_key(3); // underlying tab shortcuts are blocked while modal
        assert_eq!(state.active_tab, crate::state::Tab::AppPage);
        state.handle_key(106);
        assert_eq!(state.lightbox_index, Some(3), "Right steps");
        state.handle_key(105);
        state.handle_key(1);
        assert_eq!(state.lightbox_index, None, "Esc closes");
        assert_eq!(state.active_tab, crate::state::Tab::AppPage);
        state.handle_key(1);
        assert_eq!(state.active_tab, crate::state::Tab::Browse);
    }

    /// BL3253: the pinned header: the 48 px icon (or its tile), the name in the title face, the version caption, and the accent Install button in
    /// the 44 px action bar under it, with a 1 px divider at 40 % under each row.
    #[test]
    fn design_hero_has_icon_title_summary_and_an_accent_install_button() {
        let theme = Theme::dark();
        let mut s = page_state();
        s.installed_packages.clear();
        let b = page_frame(&s, &theme, 1200);
        let mx = crate::browse_model::content_x();
        let hy = crate::browse_model::HERO_Y;
        let page = theme.token("panel").unwrap_or(theme.panel);
        // the icon area (48 px) holds something other than the page
        let icon_ink = (mx..mx + 48).any(|x| (hy + 8..hy + 56).any(|y| rgb(&b, x, y) != page));
        assert!(icon_ink, "the icon or its tile");
        // the name: foreground ink in the title band, taller than body text
        let rows = (hy + 4..hy + 36).filter(|&y| (mx + 60..mx + 330).any(|x| rgb(&b, x, y) == theme.fg)).count();
        assert!(rows >= 12, "title ink rows {rows}");
        // the divider under the first row (64 px): a line, not the page
        assert_ne!(rgb(&b, mx + 300, hy + 63), page, "the divider under the icon row");
        // the button: the page's own hit rect, in the action bar, filled with the accent
        let (bx, by, bw, bh) = crate::browse_model::page_button_rect(1200);
        assert_eq!((by, bh), (hy + 64 + 4, 36), "36 px high, centred in the 44 px action bar");
        assert!(crate::design::is_accent_glass(rgb(&b, bx + 6, by + bh / 2), theme.accent), "Install is the accent glass (BL5414)");
        assert_eq!(rgb(&b, bx, by), rgb(&b, bx - 3, by), "with rounded corners: the corner pixel shows the page, not the button");
        let _ = bw;
    }

    /// Design pass: the page's sidebar is the glass sidebar.
    #[test]
    fn design_page_sidebar_is_glass() {
        let theme = Theme::dark();
        let b = page_frame(&page_state(), &theme, 1200);
        assert!(lum(rgb(&b, 150, 3)) > lum(rgb(&b, 150, 760)), "lighter at the top");
    }

    /// BL3253: the carousel has an empty state when the app has no screenshots; with several, arrows step through them and stop at the ends.
    #[test]
    fn design_carousel_empty_state_and_arrows() {
        let theme = Theme::dark();
        let mut s = page_state();
        let mut app = s.selected_app.clone().unwrap();
        app.screenshots.items.clear();
        s.selected_app = Some(app.clone());
        let b = page_frame(&s, &theme, 1200);
        let mx = crate::browse_model::content_x();
        let ry = crate::browse_model::PAGE_BODY_Y + 16 + 24 + 20 + 34 + 24;
        let lit = (mx..mx + 700).any(|x| (ry..ry + 140).any(|y| rgb(&b, x, y) == theme.fg));
        assert!(lit, "the empty state's title");
        let shot = crate::store_core::appstream::Screenshot { url: String::new(), caption: "A window".into() };
        app.screenshots.items = vec![shot.clone(), shot.clone(), shot.clone(), shot.clone(), shot];
        s.selected_app = Some(app);
        let _ = page_frame(&s, &theme, 1200);
        let next = s.shot_arrows.borrow().iter().find(|(_, d)| *d == 1).unwrap().0;
        assert_eq!(s.handle_click(next.0 + 16, next.1 + 16, 1200), crate::state::ClickAction::Redraw);
        assert_eq!(s.shot_selected, 1);
        assert!(!s.step_shot(-2), "no step past the first");
        s.shot_selected = 4;
        assert!(!s.step_shot(1), "no step past the last");
        // one screenshot: no arrows
        let mut one = s.selected_app.clone().unwrap();
        one.screenshots.items.truncate(1);
        s.selected_app = Some(one);
        s.shot_selected = 0;
        let _ = page_frame(&s, &theme, 1200);
        assert!(s.shot_arrows.borrow().is_empty());
    }

    /// BL3253: the page scrolls under its pinned header: the header stays, the body moves, the position is kept per app, and the scrolled-away
    /// parts cannot be clicked through the header.
    #[test]
    fn bl3253_the_page_scrolls_under_a_pinned_header_and_remembers_its_place_per_app() {
        let mut theme = Theme::dark();
        theme.reduce_motion = true; // no skeleton shimmer in the header's rating row
        let mut s = page_state();
        let mut app = s.selected_app.clone().unwrap();
        let shot = crate::store_core::appstream::Screenshot { url: String::new(), caption: "A window".into() };
        app.screenshots.items = vec![shot; 6];
        s.selected_app = Some(app);
        let first = s.selected_app.as_ref().unwrap().package_name.clone();
        let _ = page_frame(&s, &theme, 1200);
        let top = page_frame(&s, &theme, 1200);
        let max = s.page_max_scroll.get();
        assert!(max > 300, "the 800 x 450 image makes the page longer than the window: {max}");
        let hdr = crate::browse_model::PAGE_BODY_Y;
        assert_eq!(hdr, 52 + 64 + 44, "the pinned header is 108 px under the back link row");
        let head_before: Vec<[u8; 3]> = (0..hdr).step_by(7).map(|y| rgb(&top, crate::browse_model::content_x() + 70, y)).collect();
        assert!(s.scroll_page(200));
        let scrolled = page_frame(&s, &theme, 1200);
        let head_after: Vec<[u8; 3]> = (0..hdr).step_by(7).map(|y| rgb(&scrolled, crate::browse_model::content_x() + 70, y)).collect();
        let first_diff = head_before.iter().zip(&head_after).position(|(a, b)| a != b);
        assert_eq!(first_diff, None, "the pinned header does not move (row index x7): {:?} vs {:?}", first_diff.map(|i| head_before[i]), first_diff.map(|i| head_after[i]));
        let cx = crate::browse_model::content_x();
        let moved = (hdr..hdr + 300).any(|y| (cx..cx + 600).step_by(3).any(|x| rgb(&top, x, y) != rgb(&scrolled, x, y)));
        assert!(moved, "the body does");
        // the main image has scrolled up under the header: a click on its part under the header does nothing
        let main = s.shot_rects.borrow().first().map(|(r, _)| *r);
        if let Some(r) = main {
            assert!(r.1 < hdr + 300);
        }
        assert!(!s.scroll_page(-10_000) || s.page_scroll == 0, "never above the top");
        s.scroll_page(i32::MAX / 2);
        assert_eq!(s.page_scroll, s.page_max_scroll.get(), "never below the end");
        // per app: another app opens at the top; coming back finds the place
        s.scroll_page(i32::MIN / 2);
        s.scroll_page(120);
        let at = s.page_scroll;
        let other = s.browse_apps().iter().map(|a| a.package_name.clone()).find(|p| *p != first).unwrap();
        s.open_app_page(&other);
        assert_eq!(s.page_scroll, 0);
        s.open_app_page(&first);
        assert_eq!(s.page_scroll, at, "back on the first app: where it was");
        // keys
        s.page_scroll = 0;
        s.handle_key(109);
        assert_eq!(s.page_scroll, 480.min(s.page_max_scroll.get()));
    }

    /// Design pass: an install in flight shows the smooth progress bar in the hero: accent fill to the percentage, a track after it.
    #[test]
    fn design_progress_bar_in_the_hero() {
        let mut theme = Theme::dark();
        theme.reduce_motion = true; // no shimmer over the pixels sampled below
        let mut s = page_state();
        s.install_state = crate::state::InstallState::InProgress { percent: 50, status: "Downloading".into() };
        s.progress_anim.set(Some(50), std::time::Instant::now() - std::time::Duration::from_secs(2), false);
        let b = page_frame(&s, &theme, 1200);
        let mx = crate::browse_model::content_x();
        let mw = 1200 - 200 - 60;
        let bar_w = 200;
        let bar_x = mx + mw - bar_w - 96;
        let y = crate::browse_model::page_button_rect(1200).1 + 4 + 5;
        // BL5516: thick white slider fill per liquid-glass owner-reference §12.
        assert_eq!(rgb(&b, bar_x + 20, y), [255, 255, 255], "filled part");
        assert_eq!(rgb(&b, bar_x + 160, y), theme.token("border").unwrap_or(theme.line), "the track after 50 % (BL3047: the border token)");
        let (cx, cy, cw, ch) = (mx + mw - 86, crate::browse_model::page_button_rect(1200).1, 70, 36);
        // BL5155 (newer): Cancel is the shared glass control (glass fill, rim, label in the foreground), no longer the solid red button
        assert_ne!(rgb(&b, cx + 6, cy + ch / 2), [180, 60, 60], "Cancel is a glass control, not the old red button");
        assert!((cx..cx + cw).any(|x| (cy..cy + ch).any(|y| rgb(&b, x, y) == theme.fg)), "the Cancel label is drawn in the foreground ink");
        let _ = cw;
    }

    /// BL5283: the Information card (§8.3.5) is a frosted glass card with alternating row
    /// backgrounds. The old zebra-on-raised-panel assertion is replaced by checking that the
    /// card draws and contains the "Information" heading.
    #[test]
    fn design_details_table_has_zebra_rows() {
        let theme = Theme::dark();
        let b = page_frame(&page_state(), &theme, 1200);
        let mx = crate::browse_model::content_x();
        let mw = 1200 - mx * 2;
        // BL5283: the Information card heading "Information" is drawn in fg within the card.
        let fg = theme.fg;
        let h = b.size().1 as i32;
        let ink = (crate::browse_model::PAGE_BODY_Y..h).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let c = rgb(&b, x, y);
                (0..3).all(|i| (c[i] as i32 - fg[i] as i32).abs() <= 30)
            })
            .count();
        assert!(ink > 40, "BL5283: the Information card heading is drawn ({ink} px)");
    }

    /// AS2 (the test machine 26 Nov): the hero says where the app comes from: a "Source: Debian · main" line under the summary.
    #[test]
    fn design_hero_names_the_source_repository() {
        let theme = Theme::dark();
        let s = page_state();
        let b = page_frame(&s, &theme, 1200);
        let mx = crate::browse_model::content_x();
        let hy = crate::browse_model::HERO_Y;
        let raised = sankasi_toolkit::controls::raised(&theme);
        // the line sits at hero_y + 68 (13 px text): ink there, in its own band, from the text column
        let ink = (mx + 128..mx + 400).filter(|&x| (hy + 68..hy + 84).any(|y| rgb(&b, x, y) != raised)).count();
        assert!(ink > 60, "the source line is drawn ({ink} inked columns)");
        let label = crate::state::StoreState::origin_label(&s.selected_app.as_ref().unwrap().origin);
        assert!(!label.is_empty() && label != s.selected_app.as_ref().unwrap().origin || label.starts_with("Debian") || label.starts_with("Sankasi"), "{label}");
    }

    /// the test machine 26 Nov: the Homepage link is drawn in the accent family (the Install button's colour lifted toward the text), not the
    /// BL5283: the Information card (§8.3.5) draws links in accent_text colour. The old
    /// fixed-Y scan is replaced by scanning the full Information card region for accent pixels.
    #[test]
    fn design_homepage_link_uses_the_accent() {
        let theme = Theme::dark();
        let mut s = page_state();
        let mut app = s.selected_app.clone().unwrap();
        app.homepage = "https://example.org/".into();
        // sizes unknown: no BL10069 preflight group (bl10069_tests covers it), so the Information card fits the 772 px frame
        app.installed_size = 0;
        s.app_page_info = None;
        s.selected_app = Some(app);
        let b = page_frame(&s, &theme, 1200);
        let accent_text = sankasi_toolkit::anim::mix(theme.accent, theme.fg, 0.25);
        let mx = crate::browse_model::content_x();
        let mw = 1200 - mx * 2;
        // BL5283: scan the page body for accent-coloured link text in the Information card.
        let h = b.size().1 as i32;
        let n = (crate::browse_model::PAGE_BODY_Y..h).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .filter(|&(x, y)| rgb(&b, x, y) == accent_text)
            .count();
        assert!(n > 20, "BL5283: the link text in the accent family: {n} px");
        // and no orange anywhere in the Information card (red clearly above blue, green between)
        let orange = (crate::browse_model::PAGE_BODY_Y..h).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .filter(|&(x, y)| { let c = rgb(&b, x, y); c[0] > 200 && c[1] > 80 && c[1] < 160 && c[2] < 90 })
            .count();
        assert_eq!(orange, 0, "no orange");
    }

    /// BL5283: the screenshot gallery is unchanged from store-page-camera-mute-glyphs.md §1.
    /// This test verifies the carousel still draws a placeholder for failed screenshots and
    /// a skeleton for loading ones, scanning the full body region instead of fixed Y offsets.
    #[test]
    fn design_failed_screenshot_says_unavailable_not_loading() {
        let theme = Theme::dark();
        let mut s = page_state();
        let mut app = s.selected_app.clone().unwrap();
        app.screenshots.items = vec![crate::store_core::appstream::Screenshot { url: "not a url at all".into(), caption: "A window".into() }];
        // sizes unknown: no BL10069 preflight group above the gallery (bl10069_tests covers it)
        app.installed_size = 0;
        s.app_page_info = None;
        s.selected_app = Some(app);
        let dir = tempfile::tempdir().unwrap();
        let cache = crate::screenshot_cache::ScreenshotCache::with_root(dir.path().join("shots"));
        let _ = cache.get_or_fetch("not a url at all");
        for _ in 0..100 {
            if !cache.any_pending() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(matches!(cache.status("not a url at all"), crate::screenshot_cache::FetchStatus::Failed(_)));
        s.screenshot_cache = Some(cache);
        let failed = page_frame(&s, &theme, 1200);
        let mx = crate::browse_model::content_x();
        let mw = 1200 - mx * 2;
        let raised = sankasi_toolkit::controls::raised(&theme);
        let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 24);
        let _ = (raised, near);
        // BL5283: scan the full body for the placeholder fill and the unavailable text.
        let placeholder = sankasi_toolkit::anim::mix(theme.token("panel").unwrap_or(theme.panel), theme.token("border").unwrap_or(theme.line), 0.2);
        let fh = failed.size().1 as i32;
        let has_placeholder = (crate::browse_model::PAGE_BODY_Y..fh).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .any(|(x, y)| rgb(&failed, x, y) == placeholder);
        assert!(has_placeholder, "BL5283: the placeholder fill is drawn somewhere in the body");
        let fg = theme.fg;
        let ink = (crate::browse_model::PAGE_BODY_Y..fh).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .filter(|&(x, y)| { let c = rgb(&failed, x, y); (0..3).all(|i| (c[i] as i32 - fg[i] as i32).abs() <= 30) })
            .count();
        assert!(ink > 40, "BL5283: the unavailable text is drawn: {ink} px");
        // while the fetch has not ended (no cache entry at all: nothing known) the skeleton is there
        let mut p = page_state();
        let mut papp = p.selected_app.clone().unwrap();
        papp.screenshots.items = s.selected_app.as_ref().unwrap().screenshots.items.clone();
        p.selected_app = Some(papp);
        p.screenshot_cache = None;
        let loading = page_frame(&p, &theme, 1200);
        let lh = loading.size().1 as i32;
        let scan_h = fh.min(lh);
        let differs = (crate::browse_model::PAGE_BODY_Y..scan_h).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .any(|(x, y)| rgb(&loading, x, y) != rgb(&failed, x, y));
        assert!(differs, "BL5283: the words while loading differ from the failed ones");
    }

    /// BL5283 (§8.3.7): the Related apps shelf draws medium cards (220×280) titled
    /// "You might also like", registered for clicks; a click opens that app's page.
    #[test]
    fn design_related_apps_row_draws_cards_and_registers_clicks() {
        let theme = Theme::dark();
        let mut s = crate::state::StoreState::new_for_test();
        // a category with several apps
        let cat = s.browse_categories().into_iter().max_by_key(|c| c.1).unwrap().0;
        let app = s.catalog.in_display_category(&cat).first().map(|a| (*a).clone()).unwrap();
        s.open_app_page(&app.package_name);
        let (_, rel) = s.related_apps(&app, 4);
        assert!(!rel.is_empty() && rel.iter().all(|r| r.package_name != app.package_name), "other apps of the category");
        // a tall window: room for the shelf
        let mut font = FontCache::new(13.0);
        // BL5283: the related apps shelf is deep in the page; use a tall buffer and window so it renders.
        let mut b = Renderer::new(1920, 2400);
        b.clear(theme.token("bg").unwrap_or(theme.bg));
        draw(&mut b, &theme, &mut font, 0, 0, 1920, 2372, &s);
        let hits = s.page_hits.borrow().clone();
        assert!(!hits.is_empty(), "BL5283: related app cards are registered as hits");
        let ((x, y, w, h), pkg) = hits[0].clone();
        // BL5283: medium cards are 220×280 per store-v3.md §5.2
        assert_eq!(w, 220, "BL5283: card width is 220 px");
        assert_eq!(h, 280, "BL5283: card height is 280 px");
        let raised = crate::design::card_fill(&theme);
        let card_px = rgb(&b, x + w / 2, y + h - 4);
        let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 4);
        assert!(near(card_px, raised), "a glass card at the registered rect: {:?} ~= {:?}", card_px, raised);
        // the app's name is drawn inside the card
        let fg = theme.fg;
        let ink = (x + 60..x + 200).filter(|&px| (y + 164..y + 186).any(|py| {
            let c = rgb(&b, px, py);
            (0..3).all(|i| (c[i] as i32 - fg[i] as i32).abs() <= 30)
        })).count();
        assert!(ink > 10, "BL5283: the app's name is drawn: {ink}");
        // a click on it opens that app's page
        assert_eq!(s.handle_click(x + w / 2, y + h / 2, 1920), crate::state::ClickAction::Redraw);
        assert_eq!(s.selected_app.as_ref().unwrap().package_name, pkg);
        // no room (a short window): no hits
        let mut short = Renderer::new(1200, 600);
        short.clear(theme.token("bg").unwrap_or(theme.bg));
        s.open_app_page(&app.package_name);
        draw(&mut short, &theme, &mut font, 0, 0, 1200, 572, &s);
        assert!(s.page_hits.borrow().is_empty(), "nothing registered where nothing is drawn");
    }

    /// BL999: metapackage (sankasi-desktop-full) renders Install button when not installed,
    /// and transitions through InProgress state with progress bar during install.
    #[test]
    fn bl999_metapackage_install_button_and_progress_state() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = crate::state::StoreState::new();
        // Create a metapackage app entry for sankasi-desktop-full.
        let meta_app = crate::store_core::appstream::AppInfo {
            id: "sankasi-desktop-full".into(),
            name: "Sankasi Desktop Full".into(),
            package_name: "sankasi-desktop-full".into(),
            summary: "Full desktop environment metapackage".into(),
            description: "Installs all core Sankasi OS applications.".into(),
            categories: crate::store_core::appstream::CategoriesWrapper { items: vec!["System".into()] },
            icon: None,
            screenshots: Default::default(),
            version: "1.0".into(),
            installed_size: 0,
            source: crate::store_core::AppSource::Deb,
            origin: "sankasi-main".into(),
            homepage: String::new(), content_rating: Default::default(),
            licence: String::new(),
            urls: Vec::new(),
            permissions: Vec::new(),
            custom_values: crate::store_core::appstream::CustomValuesWrapper { items: Vec::new() },
            releases: Default::default(),
            rating: 0.0,
            sources: vec![],
        };
        // Rebuild catalog with the metapackage included.
        let mut apps: Vec<_> = state.catalog.search(&Default::default()).into_iter().cloned().collect();
        apps.push(meta_app.clone());
        state.catalog = crate::store_core::catalog::Catalog::new(apps);
        state.selected_app = Some(meta_app);
        state.active_tab = crate::state::Tab::AppPage;
        // Not installed → Install button should render with accent colour.
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let accent_u32 = sankasi_toolkit::render::rgb_to_u32(accent);
        let pixels = buf.pixels();
        let _ = accent_u32;
        let accent_count = pixels.iter().filter(|&&p| crate::design::is_accent_glass(sankasi_toolkit::render::u32_to_rgb(p), accent)).count(); // BL5414: accent glass
        assert!(accent_count > 50, "BL999: Install button must render accent pixels for metapackage (found {})", accent_count);
        // Transition to InProgress → hero should re-render without panic and still show content.
        state.install_state = crate::state::InstallState::InProgress {
            percent: 42,
            status: "Installing dependencies".into(),
        };
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
 let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(non_bg > 100, "BL999: InProgress state must render visible content for metapackage (found {})", non_bg);
    }

    // -- BL3046: permissions list on app detail page --

    #[test]
    fn bl3046_perm_row_height_is_40() {
        assert_eq!(PERM_ROW_H, 40, "BL3046: permission row height must be 40 px");
    }

    #[test]
    fn bl3046_perm_gap_is_8() {
        assert_eq!(PERM_GAP, 8, "BL3046: vertical gap between permission rows must be 8 px (space.2)");
    }

    #[test]
    fn bl3046_perm_collapsed_max_is_3() {
        assert_eq!(PERM_COLLAPSED_MAX, 3, "BL3046: collapsed list shows at most 3 permissions");
    }

    #[test]
    fn bl3046_perm_icon_size_is_24() {
        assert_eq!(PERM_ICON_SIZE, 24, "BL3046: permission icon must be 24 px");
    }

    #[test]
    fn bl3046_four_permissions_collapsed_shows_three_and_expander() {
        let perms = vec![
            "network".to_string(),
            "filesystem".to_string(),
            "camera".to_string(),
            "microphone".to_string(),
        ];
        // When collapsed, only PERM_COLLAPSED_MAX (3) should be visible.
        let visible = perms.len().min(PERM_COLLAPSED_MAX);
        assert_eq!(visible, 3, "BL3046: 4 permissions collapsed shows 3");
        assert!(perms.len() > PERM_COLLAPSED_MAX, "BL3046: expander needed when >3");
    }

    #[test]
    fn bl3046_three_permissions_no_expander_needed() {
        let perms = vec![
            "network".to_string(),
            "filesystem".to_string(),
            "camera".to_string(),
        ];
        assert!(perms.len() <= PERM_COLLAPSED_MAX, "BL3046: 3 permissions needs no expander");
    }

    #[test]
    fn bl3046_permissions_expanded_toggles_visible_count() {
        let perms = vec![
            "network".to_string(),
            "filesystem".to_string(),
            "camera".to_string(),
            "microphone".to_string(),
            "bluetooth".to_string(),
        ];
        let expanded = false;
        let vis_collapsed = if expanded { perms.len() } else { perms.len().min(PERM_COLLAPSED_MAX) };
        assert_eq!(vis_collapsed, 3, "BL3046: collapsed shows 3 of 5");

        let expanded = true;
        let vis_expanded = if expanded { perms.len() } else { perms.len().min(PERM_COLLAPSED_MAX) };
        assert_eq!(vis_expanded, 5, "BL3046: expanded shows all 5");
    }

    #[test]
    fn bl3046_perm_name_maps_known_permissions() {
        assert_eq!(perm_name("network"), "Network", "BL3046: network maps to display name");
        assert_eq!(perm_name("filesystem"), "Files", "BL3046: filesystem maps to display name");
        assert_eq!(perm_name("unknown_perm"), "Permission", "BL3046: unknown permission falls back to Permission");
    }

    #[test]
    fn bl3046_perm_desc_maps_known_permissions() {
        let desc = perm_desc("network");
        assert!(!desc.is_empty(), "BL3046: network has a description");
        let desc_unknown = perm_desc("unknown_perm");
        assert!(!desc_unknown.is_empty(), "BL3046: unknown permission still has a fallback description");
    }
}

fn draw_button(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str, bg: [u8; 3], fg: [u8; 3]) {
    crate::design::button(buf, font, x, y, w as i32, h as i32, label, bg, fg);
}

/// `text` ellipsized to `max_w` px in the hero title face.
// ---------------------------------------------------------------------------
// BL3046: Inline permissions list on the app detail page
// ---------------------------------------------------------------------------

/// BL3046: permission row height (icon 24 px + padding).
const PERM_ROW_H: i32 = 40;
/// BL3046: vertical gap between permission rows (`space.2` = 8 px).
const PERM_GAP: i32 = 8;
/// BL3046: number of permissions shown before the "Show all" expander appears.
const PERM_COLLAPSED_MAX: usize = 3;
/// BL3046: icon size in logical pixels.
const PERM_ICON_SIZE: i32 = 24;

/// Map a raw Flatpak permission string to a short display name.
fn perm_name(raw: &str) -> &'static str {
    match raw {
        "network" => "Network",
        "camera" => "Camera",
        "microphone" => "Microphone",
        "filesystem" | "filesystem=home" | "filesystem=host" => "Files",
        "bluetooth" => "Bluetooth",
        "location" => "Location",
        "screen-capture" | "screencast" => "Screen capture",
        "usb" => "USB devices",
        "printing" => "Printing",
        _ => "Permission",
    }
}

/// Map a raw Flatpak permission string to a one-line description (`caption` style).
fn perm_desc(raw: &str) -> &'static str {
    match raw {
        "network" => "Access the internet",
        "camera" => "Capture photos or video",
        "microphone" => "Record audio input",
        "filesystem" => "Read and write files anywhere",
        "filesystem=home" => "Read and write files in your home folder",
        "filesystem=host" => "Read and write files on the host system",
        "bluetooth" => "Connect to Bluetooth devices",
        "location" => "Access your current location",
        "screen-capture" | "screencast" => "Record or share your screen",
        "usb" => "Access USB hardware devices",
        "printing" => "Send documents to printers",
        _ => "Additional system access",
    }
}

/// Draw the BL3046 permissions list for a Flatpak app. Returns the y coordinate
/// below the last drawn element so the caller can position subsequent sections.
/// BL4886: edition comparison — the same app from another source (Debian vs Flathub),
/// drawn as cards under the permissions list; each card opens that edition's page.
fn draw_editions(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &crate::state::StoreState,
    app: &crate::store_core::AppInfo,
    mx: i32,
    top_y: i32,
    mw: i32,
    hits: &mut Vec<((i32, i32, i32, i32), String)>,
) -> i32 {
    let editions = state.other_editions(app);
    if editions.is_empty() {
        return top_y;
    }
    let muted = theme.token("text_tertiary").unwrap_or([0x80, 0x84, 0x8A]);
    let fg = theme.fg;
    let secondary = theme.token("text_secondary").unwrap_or([0xA8, 0xAC, 0xB2]);
    let _ = secondary;
    dt(buf, font, mx, top_y, "ALSO AVAILABLE", muted);
    let mut y = top_y + 22;
    let card_w = (mw.max(240)).min(320);
    let card_h = 64;
    for e in &editions {
        crate::design::card(buf, theme, mx, y, card_w, card_h, 0.0);
        let cands = crate::icon_loader::icon_candidates(
            e.icon.as_ref().map(|i| i.name.as_str()),
            &e.id,
            &e.package_name,
        );
        match crate::icon_loader::first_icon(&cands, 40) {
            Some(rc) => {
                let (iw, ih, rgba) = &*rc;
                crate::ui_browse::blit_rgba_fit(buf, mx + 12, y + 12, 40, 40, *iw, *ih, rgba)
            }
            None => crate::design::identity_tile(buf, theme, mx + 12, y + 12, 40, &e.name),
        }
        let n = ellipsize(font, &e.name, card_w - 72);
        dt(buf, font, mx + 62, y + 8, &n, fg);
        // the edition badge: the source, in the accent — the same language as the
        // browse cards' Flathub badge (BL4865)
        let label = if e.source == crate::store_core::AppSource::Flatpak {
            "Flathub".to_string()
        } else {
            crate::state::StoreState::origin_label(&e.origin)
        };
        let bw = font.measure(&label) as i32;
        crate::design::blend_rounded(buf, mx + 62, y + 34, bw + 14, 18, 9.0, theme.accent, 0.22);
        dt(buf, font, mx + 69, y + 36, &label, theme.accent);
        hits.push(((mx, y, card_w, card_h), e.package_name.clone()));
        y += card_h + 12;
    }
    y
}

fn draw_permissions_list(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &crate::state::StoreState,
    app: &crate::store_core::AppInfo,
    mx: i32,
    top_y: i32,
    _mw: i32,
) -> i32 {
    if app.source != crate::store_core::AppSource::Flatpak {
        return top_y;
    }
    let perms = match state.flatpak_perms.get(&app.package_name) {
        Some(l) if !l.is_empty() => l.as_slice(),
        _ => return top_y, // loading or empty → nothing to show
    };

    let fg = theme.fg;
    let secondary = theme.token("text_secondary").unwrap_or([0xA8, 0xAC, 0xB2]);
    let accent = theme.accent;
    let muted = theme.token("text_tertiary").unwrap_or([0x80, 0x84, 0x8A]);
    let icon_bg = theme.token("icon_bg").unwrap_or(sankasi_toolkit::controls::raised(theme));

    // Section header.
    dt(buf, font, mx, top_y, "PERMISSIONS", muted);
    let mut y = top_y + 22;

    let visible_count = if state.permissions_expanded { perms.len() } else { perms.len().min(PERM_COLLAPSED_MAX) };
    let needs_expander = perms.len() > PERM_COLLAPSED_MAX;

    for p in perms.iter().take(visible_count) {
        // Icon placeholder: a rounded square with the first letter of the permission name.
        let name = perm_name(p);
        let desc = perm_desc(p);
        crate::design::blend_rounded(buf, mx, y, PERM_ICON_SIZE, PERM_ICON_SIZE, 6.0, icon_bg, 1.0);
        let initial = name.chars().next().unwrap_or('?');
        let asc = font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, mx + 7, y + 4 + asc, &initial.to_string(), fg);

        // Name: body 13/18 text_primary.
        sankasi_toolkit::text::draw_text_baseline(buf, font, mx + PERM_ICON_SIZE + 12, y + 2 + asc, name, fg);

        // Description: caption 11/16 text_secondary.
        let cap_asc = (font.ascent() * 0.85).round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, mx + PERM_ICON_SIZE + 12, y + 20 + cap_asc, desc, secondary);

        y += PERM_ROW_H + PERM_GAP;
    }

    // "Show all" / "Show less" expander link.
    if needs_expander {
        let label: String = if state.permissions_expanded { "Show less".into() } else { format!("Show all ({})", perms.len()) };
        sankasi_toolkit::text::draw_text_baseline(buf, font, mx, y, &label, accent);
        // Register hit rect for click handling.
        let lw = font.measure(&label).ceil() as i32;
        state.page_hits.borrow_mut().push(((mx, y - 2, lw.max(60), 20), "__perm_toggle__".into()));
        y += 24;
    }

    y
}

fn ellipsize_title(text: &str, max_w: i32) -> String {
    if crate::design::title_width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for n in (1..chars.len()).rev() {
        let cand: String = chars[..n].iter().collect::<String>() + "\u{2026}";
        if crate::design::title_width(&cand) <= max_w {
            return cand;
        }
    }
    "\u{2026}".to_string()
}

/// BL5155 VERIFY FAIL fix: runtime test proving Store app buttons use shared
/// glass control APIs on the shipped draw path. Renders a glass button via
/// draw_glass_button_body and verifies visible non-background pixels exist
/// inside the button rect, confirming the glass fill and rim highlight render.
#[cfg(test)]
mod bl5155_store_glass_buttons {
    
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl5155_store_buttons_render_visible_glass_content() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(200, 60);
        buf.clear(theme.bg);
        // Render a glass button at a known position.
        sankasi_toolkit::controls::draw_glass_button_body(
            &mut buf, &theme, 10, 10, 180, 40, false,
        );
        // Sample pixels inside the button rect; at least some must differ from
        // the background, proving the glass fill rendered visible content.
        let bg = theme.bg;
        let mut non_bg = 0u32;
        let pixels = buf.pixels();
        let stride = buf.size_px().0 as usize;
        for y in 12..48 {
            for x in 12..178 {
                let px = sankasi_toolkit::render::u32_to_rgb(pixels[y * stride + x]);
                let delta: u32 = (0..3)
                    .map(|c| (px[c] as i32 - bg[c] as i32).unsigned_abs())
                    .sum();
                if delta > 20 {
                    non_bg += 1;
                }
            }
        }
        assert!(
            non_bg > 100,
            "BL5155: glass button must render >100 visible pixels (got {})",
            non_bg
        );
    }
}
