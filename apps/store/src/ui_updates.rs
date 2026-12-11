//! Updates tab: sidebar navigation + available updates list + up-to-date section.
//!
//! Matches design/mockups/store-updates-dark.svg (Design mockup 1aa8e1c).
//! Layout: 200px sidebar | main content with title, count, Update All button,
//! update card rows (icon, name, author, changelog, version delta, size, Update button),
//! divider, Up to Date compact list, last-checked timestamp.
//! All colours from theme tokens; card language matches Settings panels.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::state::{StoreState, Tab, UpdateHit};

/// Sidebar width in pixels (matches mockup).
const SIDEBAR_W: i32 = 200;

/// Give each version its own width budget. A long installed build ID must not
/// push the entire available version out of the row. Keep identifying suffixes.
pub(crate) fn version_delta(font: &mut FontCache, installed: &str, available: &str, width: i32) -> String {
    fn fit(font: &mut FontCache, text: &str, width: i32) -> String {
        if font.measure(text) <= width as f32 { return text.to_string(); }
        if font.measure("…") > width as f32 { return String::new(); }
        let chars: Vec<char> = text.chars().collect();
        let mut tail = 10.min(chars.len().saturating_sub(1) / 2);
        let mut head = chars.len() - tail;
        loop {
            let value = format!("{}…{}", chars[..head].iter().collect::<String>(), chars[chars.len()-tail..].iter().collect::<String>());
            if font.measure(&value) <= width as f32 { return value; }
            if head > 0 { head -= 1; } else if tail > 0 { tail -= 1; } else { return String::new(); }
        }
    }
    let installed = if installed.is_empty() { "Unknown" } else { installed };
    let available = if available.is_empty() { "Unknown" } else { available };
    let room = width - font.measure(" → ").ceil() as i32;
    if room <= 0 { return String::new(); }
    let old_width = font.measure(installed).ceil() as i32;
    let new_width = font.measure(available).ceil() as i32;
    let left = if old_width < room / 2 { old_width }
        else if new_width < room / 2 { room - new_width }
        else { room / 2 };
    format!("{} → {}", fit(font, installed, left), fit(font, available, room-left))
}

/// Draw the Updates tab including sidebar and main content.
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
    let accent_fg = theme.accent_fg;
    let hover = theme.hover;
    let line = theme.line;
    let _selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
    let _ok = theme.ok;

    // ── Sidebar ────────────────────────────────────────────────────────
    let sb_x = x_off;
    let sb_y = y_off;
    // design pass: the glass sidebar (soft tint, hairline edge), as Settings and Files
    crate::design::glass_sidebar(buf, theme, sb_x, sb_y, SIDEBAR_W as u32, height);

    let search_bg = theme.token("input").unwrap_or(hover);
    crate::design::blend_rounded(buf, sb_x + 12, sb_y + 12, 176, 32, 10.0, search_bg, 1.0);
    dt(buf, font, sb_x + 28, sb_y + 22, "Search apps\u{2026}", muted);

    let nav_items: &[(&str, Tab)] = &[
        ("Discover", Tab::Browse),
        ("Installed", Tab::Installed),
        ("Updates", Tab::Updates),
    ];
    for (i, (label, tab)) in nav_items.iter().enumerate() {
        let ny = sb_y + 56 + (i as i32 * 28);

        if *tab == state.active_tab {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, ny - 4, 184, 28);
            dt(buf, font, sb_x + 24, ny, label, sankasi_toolkit::controls::selected_row_solid_fg(theme));
        } else {
            dt(buf, font, sb_x + 24, ny, label, secondary);
        }
        if *tab == Tab::Installed {
            crate::design::installed_count_badge(
                buf, theme, font, sb_x, ny, state.installed.len(),
                if state.active_tab == Tab::Installed {
                    sankasi_toolkit::controls::selected_row_solid_fg(theme)
                } else {
                    secondary
                },
            );
        }
    }
    crate::ui_nav_badge::draw(buf, theme, font, sb_x, sb_y, state, std::time::Instant::now());
    buf.fill_rect(sb_x + 12, sb_y + 144, 176, 1, line);
    dt(buf, font, sb_x + 16, sb_y + 164, "CATEGORIES", muted);
    let categories = ["Productivity", "Internet", "Graphics", "Media", "Development", "System"];
    for (i, cat) in categories.iter().enumerate() {
        dt(buf, font, sb_x + 24, sb_y + 186 + (i as i32 * 22), cat, secondary);
    }

    // ── Main content: the update list, scrolled; the header band is drawn over it afterwards ──────────────
    let mx = x_off + SIDEBAR_W + 30;
    let mw = width as i32 - SIDEBAR_W - 60;
    let now = std::time::Instant::now();
    let ms = crate::design::clock_ms();
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let raised = sankasi_toolkit::controls::raised(theme);
    let warn = theme.token("warn").unwrap_or([0xE0, 0xA0, 0x40]);
    let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
    let mut hits: Vec<((i32, i32, i32, i32), UpdateHit)> = Vec::new();
    let scroll = state.updates_scroll.min(state.updates_max_scroll.get().max(0));
    let top = y_off + HEADER_H - scroll;
    let mut y = top + 4;
    let busy = state.update_all_progress.is_some() || state.updating.is_some();

    // banners: a restart is needed; the last upgrade failed
    if let Some(pkgs) = &state.reboot_required {
        crate::design::card(buf, theme, mx, y, mw, 52, 0.0);
        crate::design::blend_rounded(buf, mx + 10, y + 12, 4, 28, 2.0, warn, 1.0);
        dt(buf, font, mx + 24, y + 9, "Restart required to finish updating", fg);
        let detail = if pkgs.is_empty() { "Some updated components only take effect after a restart.".to_string() } else { format!("Changed: {}", pkgs.iter().take(4).cloned().collect::<Vec<_>>().join(", ")) };
        let d = ellipsize(font, &detail, mw - 48);
        dt(buf, font, mx + 24, y + 28, &d, muted);
        y += 60;
    }
    if let Some(err) = &state.update_all_error {
        crate::design::card(buf, theme, mx, y, mw, 40, 0.0);
        crate::design::blend_rounded(buf, mx + 10, y + 10, 4, 20, 2.0, danger, 1.0);
        let e = ellipsize(font, err, mw - 48);
        dt(buf, font, mx + 24, y + 12, &e, danger);
        y += 48;
    }

    if state.updates.is_empty() {
        let last = state.update_checked_at().map(|t| format!("Last checked {}", crate::updates::describe_updated_local(t, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|n| n.as_secs()).unwrap_or(0)))).unwrap_or_else(|| "Not checked yet".to_string());
        crate::design::empty_state(buf, theme, font, mx, y, mw, 150, "Everything is up to date", &last);
        y += 162;
    }

    // BL2636: Select All checkbox at the top of the update list (only when there are updates).
    if !state.updates.is_empty() {
        let sa_x = mx;
        let sa_y = y;
        let sa_size = 18;
        let all_selected = state.selected_updates.len() == state.updates.len();
        let box_bg = if all_selected { accent } else { theme.token("icon_bg").unwrap_or(hover) };
        crate::design::blend_rounded(buf, sa_x, sa_y, sa_size, sa_size, 4.0, box_bg, 1.0);
        if all_selected {
            // checkmark: two short lines forming a tick inside the box
            buf.fill_rect(sa_x + 4, sa_y + 9, 4, 2, accent_fg);
            buf.fill_rect(sa_x + 7, sa_y + 5, 2, 6, accent_fg);
        }
        dt(buf, font, sa_x + sa_size + 8, sa_y + 2, "Select All", fg);
        hits.push(((sa_x, sa_y, mw, sa_size + 4), UpdateHit::SelectAll));
        y += sa_size + 12;
    }

    // BL2636: iterate groups in priority order (Security > SankasiOs > Apps), not the display label order.
    for group in [crate::updates::UpdateGroup::Security, crate::updates::UpdateGroup::SankasiOs, crate::updates::UpdateGroup::Apps] {
        let mut items: Vec<&crate::state::UpdateEntry> = state.updates.iter().filter(|u| u.group == group).collect();
        if items.is_empty() {
            continue;
        }
        // BL2636: sort alphabetically within each priority group.
        items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let total: u64 = items.iter().map(|u| u.download_bytes).sum();
        let size = crate::updates::format_total(total);
        let head = format!("{}  \u{00B7}  {}{}", group.label().to_uppercase(), items.len(), if size.is_empty() { String::new() } else { format!("  \u{00B7}  {size}") });
        let hc = if group == crate::updates::UpdateGroup::Security { warn } else { muted };
        dt(buf, font, mx, y + 6, &head, hc);
        y += 28;
        for u in items {
            let expanded = state.expanded_update.as_deref() == Some(u.package_name.as_str());
            // BL1754: the chevron and the notes' height are one progress; the notes stay while the row closes
            let frac = crate::disclosure_motion::fraction(&u.package_name, expanded, theme.reduce_motion, now);
            let notes = if expanded || frac > 0.0 { state.notes_for(&u.package_name) } else { None };
            let note_lines: Vec<String> = match &notes {
                Some(crate::state::Notes::Ready(b)) => b.iter().take(6).map(|l| ellipsize(font, &format!("\u{2022} {l}"), mw - 100)).collect(),
                Some(crate::state::Notes::Loading) | None => vec!["Loading what's new\u{2026}".to_string()],
                Some(crate::state::Notes::Unavailable) => vec!["No changelog is available for this update.".to_string()],
            };
            let notes_h = 14 + note_lines.len() as i32 * 17;
            let h = ROW_H + (notes_h as f64 * frac).round() as i32;
            if y + h >= y_off + HEADER_H && y <= y_off + height as i32 {
                crate::design::card(buf, theme, mx, y, mw, h, 0.0);
                // BL2636: 32×32 px icon per spec.
                let cands = crate::icon_loader::icon_candidates(None, &u.package_name, &u.package_name);
                match crate::icon_loader::first_icon(&cands, 32) {
                    Some(rc) => {
                        let (iw, ih, rgba) = &*rc;
                        crate::ui_browse::blit_rgba_fit(buf, mx + 14, y + 14, 32, 32, *iw, *ih, rgba)
                    }
                    None => crate::design::identity_tile(buf, theme, mx + 14, y + 14, 32, &u.name),
                }
                // BL2636: security updates marked with a shield icon in accent colour beside the app icon.
                if u.group == crate::updates::UpdateGroup::Security {
                    let sx = mx + 50;
                    let sy = y + 16;
                    buf.fill_rect(sx, sy, 12, 2, accent);
                    buf.fill_rect(sx + 1, sy + 2, 10, 2, accent);
                    buf.fill_rect(sx + 2, sy + 4, 8, 2, accent);
                    buf.fill_rect(sx + 3, sy + 6, 6, 2, accent);
                    buf.fill_rect(sx + 4, sy + 8, 4, 2, accent);
                    buf.fill_rect(sx + 5, sy + 10, 2, 2, accent);
                }
                let name = ellipsize(font, &u.name, mw / 2 - 90);
                dt(buf, font, mx + 70, y + 12, &name, fg);
                draw_disclosure_chevron(buf, (mx + 70 + font.measure(&name).ceil() as i32 + 14) as f32, (y + 19) as f32, frac as f32, muted);
                let delta = version_delta(font, &u.current_version, &u.new_version, mw / 2 - 90);
                dt(buf, font, mx + 70, y + 32, &delta, muted);
                // the middle: what it is, and the size
                let mid_x = mx + mw / 2;
                let blurb = state.update_snippet(u);
                if !blurb.is_empty() {
                    let b = ellipsize(font, &blurb, mw / 2 - 200);
                    dt(buf, font, mid_x, y + 12, &b, secondary);
                }
                let sz = crate::updates::format_total(u.download_bytes);
                let sz = if sz.is_empty() { "size unknown".to_string() } else { format!("{sz} download") };
                dt(buf, font, mid_x, y + 32, &sz, muted);
                // the button, or this package's progress
                let (bx, by, bw, bh) = (mx + mw - 16 - 84, y + 18, 84, 28);
                if state.updating.as_ref().is_some_and(|(p, _, _)| *p == u.package_name) {
                    let v = state.progress_anim.value(now);
                    crate::design::progress_bar(buf, theme, bx - 40, by + 10, bw + 40, 8, v, ms, theme.reduce_motion);
                    // BL1756: the label is the static half of the indicator when the shimmer is paused (Reduce motion)
                    dt(buf, font, bx - 40, by + 22, "Updating\u{2026}", muted);
                } else if state.update_all_progress.is_some() {
                    // BL2636: per-item status indicators during bulk update.
                    let _ = busy;
                    let status_label = match state.update_item_status.get(&u.package_name) {
                        Some(crate::state::ItemUpdateStatus::Done) => ("Done", accent),
                        Some(crate::state::ItemUpdateStatus::Installing) => ("Installing\u{2026}", accent),
                        Some(crate::state::ItemUpdateStatus::Downloading) => ("Downloading\u{2026}", secondary),
                        Some(crate::state::ItemUpdateStatus::Error(_)) => ("Error", warn),
                        Some(crate::state::ItemUpdateStatus::Queued) | None => ("Queued", muted),
                    };
                    dt(buf, font, bx + 10, by + 6, status_label.0, status_label.1);
                } else {
                    crate::design::button_themed_enabled(buf, theme, font, bx, by, bw, bh, "Update", if state.updating.is_some() { theme.token("icon_bg").unwrap_or(hover) } else { accent }, if state.updating.is_some() { muted } else { accent_fg }, state.updating.is_none());
                    hits.push(((bx, by, bw, bh), UpdateHit::Update(u.package_name.clone())));
                }
                if frac > 0.0 {
                    for (i, l) in note_lines.iter().enumerate() {
                        // a line shows once the row has grown past it
                        if y + ROW_H + 4 + i as i32 * 17 + 17 <= y + h {
                            dt(buf, font, mx + 62, y + ROW_H + 4 + i as i32 * 17, l, secondary);
                        }
                    }
                }
                // the row itself toggles "What's new" (registered before the button, so the button wins)
                hits.insert(0, ((mx, y, mw, h), UpdateHit::Row(u.package_name.clone())));
            }
            y += h + 8;
        }
        y += 8;
    }

    // ── Settings of the checker ─────────────────────────────────────────────
    y += 4;
    buf.fill_rect(mx, y, mw as u32, 1, line);
    y += 14;
    let last = state.update_checked_at().map(|t| format!("Last checked {}", crate::updates::describe_updated_local(t, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|n| n.as_secs()).unwrap_or(0)))).unwrap_or_else(|| "Not checked yet".to_string());
    dt(buf, font, mx, y, &last, muted);
    y += 28;
    // Automatic security updates: a switch
    dt(buf, font, mx, y, "Automatic security updates", fg);
    dt(buf, font, mx, y + 18, "Install security patches automatically via unattended-upgrades", secondary);
    // the shared toolkit switch (40 x 22 pill from the control spec), right-aligned with the 4 px margin the old toggle had
    let (tx, ty, tw, th) = (mx + mw - 44, y + 3, 40, 22);
    sankasi_toolkit::controls::draw_switch(buf, theme, tx, ty, if state.auto_security_updates { 1.0 } else { 0.0 }, false);
    hits.push(((tx, ty, tw, th), UpdateHit::AutoSecurity));
    y += 52;
    // How often the background check runs: Daily / Weekly / Manual (a segmented control)
    dt(buf, font, mx, y, "Check for updates", fg);
    dt(buf, font, mx, y + 18, "How often the Store looks for updates in the background and tells you", secondary);
    let seg_w = 84;
    let seg_x0 = mx + mw - 3 * seg_w - 4;
    crate::design::blend_rounded(buf, seg_x0 - 2, y - 2, 3 * seg_w + 4, 32, 10.0, mix3(raised, fg, 0.10), 1.0);
    for (i, (label, sched)) in [("Daily", crate::state::AutoUpdateSchedule::Daily), ("Weekly", crate::state::AutoUpdateSchedule::Weekly), ("Manual", crate::state::AutoUpdateSchedule::Manual)].iter().enumerate() {
        let sx = seg_x0 + i as i32 * seg_w;
        let on = state.auto_update_schedule == *sched;
        if on {
            crate::design::blend_rounded(buf, sx, y, seg_w, 28, 8.0, accent, 1.0);
        }
        let lw = font.measure(label) as i32;
        dt(buf, font, sx + (seg_w - lw) / 2, y + 6, label, if on { accent_fg } else { secondary });
        hits.push(((sx, y, seg_w, 28), UpdateHit::Schedule(*sched)));
    }
    y += 44;
    if let Some(error) = &state.update_schedule_error {
        let message = ellipsize(font, error, mw);
        dt(buf, font, mx, y, &message, danger);
        y += 24;
    }

    // scrolling: how far the content can move
    let content_h = y - top;
    state.updates_max_scroll.set((content_h - (height as i32 - HEADER_H)).max(0));

    // ── The header band over the scrolled content ────────────────────────────
    buf.fill_rect(sb_x + SIDEBAR_W, y_off, (width as i32 - SIDEBAR_W).max(0) as u32, HEADER_H as u32, bg);
    if !crate::browse_model::unified() {
        dt(buf, font, mx, y_off + 28, "Updates", fg);
    }
    let summary = if state.updates.is_empty() {
        "Everything is up to date".to_string()
    } else {
        let sec = state.updates.iter().filter(|u| u.group == crate::updates::UpdateGroup::Security).count();
        let total = crate::updates::format_total(state.updates.iter().map(|u| u.download_bytes).sum());
        format!("{} update{}{}{}", state.updates.len(), if state.updates.len() == 1 { "" } else { "s" }, if total.is_empty() { String::new() } else { format!(" \u{00B7} {total}") }, if sec > 0 { format!(" \u{00B7} {sec} security") } else { String::new() })
    };
    // BL2216: after a cancelled run the line says what happened
    let summary = match &state.update_summary { Some(s) if state.update_all_progress.is_none() => format!("{s} \u{00B7} {summary}"), _ => summary };
    // BL3465: while the batch runs the line says which package it is on
    let summary = progress_line(state).unwrap_or(summary);
    dt(buf, font, mx, y_off + 48, &summary, muted);
    // Check now, and Update All (or its progress)
    let (cx, cy, cw, ch) = (mx + mw - 110 - 12 - 110, y_off + 16, 110, 32);
    if state.update_all_progress.is_some() {
        // BL2216: while Update All runs the button beside it cancels it (after the package running now)
        let cancelling = state.update_cancel.load(std::sync::atomic::Ordering::SeqCst);
        crate::design::button_themed_enabled(buf, theme, font, cx, cy, cw, ch, if cancelling { "Cancelling" } else { "Cancel" }, theme.token("icon_bg").unwrap_or(hover), if cancelling { muted } else { fg }, !cancelling);
        hits.push(((cx, cy, cw, ch), UpdateHit::CancelUpdateAll));
    } else {
        crate::design::button_themed(buf, theme, font, cx, cy, cw, ch, "Check now", theme.token("icon_bg").unwrap_or(hover), fg);
        hits.push(((cx, cy, cw, ch), UpdateHit::CheckNow));
    }
    let (ux, uy, uw, uh) = (mx + mw - 110, y_off + 16, 110, 32);
    if let Some(pct) = state.update_all_progress {
        let v = state.progress_anim.value(now).max(pct as f32 / 100.0 * 0.0);
        crate::design::progress_bar(buf, theme, ux - 10, uy + 12, uw + 10, 8, v, ms, theme.reduce_motion);
    } else if !state.updates.is_empty() {
        let can = state.updating.is_none() && !state.offline_now();
        crate::design::button_themed_enabled(buf, theme, font, ux, uy, uw, uh, "Update All", if !can { theme.token("icon_bg").unwrap_or(hover) } else { accent }, if !can { muted } else { accent_fg }, can);
        hits.push(((ux, uy, uw, uh), UpdateHit::UpdateAll));
    } else {
        // BL3465: nothing to update: the button is there, dimmed, and takes no click
        crate::design::button_themed_enabled(buf, theme, font, ux, uy, uw, uh, "Update All", theme.token("icon_bg").unwrap_or(hover), muted, false);
    }
    // BL3465: the aggregate bar, 4 px, along the foot of the header band: the packages done over all of them (it never goes back)
    if let (Some(_), Some((cur, tot))) = (state.update_all_progress, state.update_step) {
        crate::design::progress_bar(buf, theme, mx, y_off + HEADER_H - 4, mw, 4, cur.saturating_sub(1) as f32 / tot.max(1) as f32, ms, theme.reduce_motion);
    }
    // the header covers rows that scrolled under it: their hit rects must not reach into the band
    hits.retain(|((_, ry, _, rh), h)| matches!(h, UpdateHit::CheckNow | UpdateHit::UpdateAll | UpdateHit::CancelUpdateAll) || ry + rh > y_off + HEADER_H);
    for (r, _) in hits.iter_mut() {
        if r.1 < y_off + HEADER_H && r.1 + r.3 > y_off + HEADER_H && r.1 != y_off + 16 {
            let cut = y_off + HEADER_H - r.1;
            r.1 += cut;
            r.3 -= cut;
        }
    }
    *state.update_hits.borrow_mut() = hits;
    // BL3469: offline, the pointer on a disabled Update All or row Update says why
    if state.offline_now() {
        let (px, py) = state.pointer.get();
        if let Some(r) = state.update_hits.borrow().iter().find(|(r, h)| matches!(h, UpdateHit::UpdateAll | UpdateHit::Update(_)) && crate::browse_model::in_rect(*r, px, py)).map(|(r, _)| *r) {
            crate::design::draw_tooltip(buf, theme, font, (r.0 + r.2 - 150).max(r.0 - 60), r.1 + r.3 + 6, &[crate::state::CONNECT_TO_INSTALL.to_string()]);
        }
    }
    draw_done_note(buf, theme, font, state, mx, mw, y_off + height as i32, now);
}

/// BL3465: how the batch ended ("4 updated, 1 failed"), a card at the foot of the page that enters at `slow` (360 ms: it fades in as it
/// rises 12 px) and goes after 8 s; under Reduce Motion it is simply there.
pub fn draw_done_note(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, mx: i32, mw: i32, bottom: i32, now: std::time::Instant) {
    let Some((text, at)) = &state.update_done_note else { return };
    let ms = now.saturating_duration_since(*at).as_millis() as u64;
    if ms >= crate::state::UPDATE_NOTE_SHOWN_MS {
        return;
    }
    let t = if theme.reduce_motion { 1.0 } else { (ms as f32 / crate::state::UPDATE_NOTE_ENTER_MS as f32).clamp(0.0, 1.0) };
    let t = 1.0 - (1.0 - t).powi(3);
    if t <= 0.0 {
        return;
    }
    let (w, h) = (320.min(mw), 44);
    let (x, y) = (mx + mw - w, bottom - 24 - h + ((1.0 - t) * 12.0).round() as i32);
    let raised = sankasi_toolkit::controls::raised(theme);
    crate::design::blend_rounded(buf, x, y, w, h, 10.0, raised, t);
    crate::design::blend_rounded(buf, x + 12, y + 14, 4, 16, 2.0, if text.contains("failed") { theme.token("danger").unwrap_or(theme.danger) } else { theme.ok }, t);
    let shown = ellipsize(font, text, w - 40);
    let ink = sankasi_toolkit::anim::mix(theme.token("bg").unwrap_or(theme.bg), theme.fg, t);
    dt(buf, font, x + 26, y + 13, &shown, ink);
}

/// BL3465: "Updating 2 of 5" while Update All runs.
pub fn progress_line(state: &StoreState) -> Option<String> {
    match (state.update_all_progress, state.update_step) {
        (Some(_), Some((cur, tot))) => Some(format!("Updating {cur} of {tot}")),
        _ => None,
    }
}

/// Height of the fixed header band (title, summary, buttons).
const HEADER_H: i32 = 72;
/// Height of a collapsed update row.
const ROW_H: i32 = 64;

/// The disclosure chevron: right-pointing closed, down-pointing open, turned by `fraction` of 90 degrees.
fn draw_disclosure_chevron(buf: &mut Renderer, cx: f32, cy: f32, fraction: f32, colour: [u8; 3]) {
    let (sin, cos) = (fraction * std::f32::consts::FRAC_PI_2).sin_cos();
    // the arms of a ">" about its centre: (-2,-4) -> (2,0) -> (-2,4)
    let pts = [((-2.0f32, -4.0f32), (2.0f32, 0.0f32)), ((2.0, 0.0), (-2.0, 4.0))];
    for ((x0, y0), (x1, y1)) in pts {
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            sankasi_toolkit::controls::aa_circle(buf, cx + x * cos - y * sin, cy + x * sin + y * cos, 0.9, colour);
        }
    }
}

fn mix3(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    sankasi_toolkit::anim::mix(a, b, t)
}

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

fn ellipsize(font: &mut FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text) as i32 <= max_w {
        return text.to_string();
    }
    let ell = "\u{2026}";
    let avail = max_w - font.measure(ell) as i32;
    if avail <= 0 {
        return ell.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let prefix: String = chars[..mid].iter().collect();
        if font.measure(&prefix) as i32 <= avail {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    format!("{}{}", chars[..lo].iter().collect::<String>(), ell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ClickAction, Notes, UpdateEntry};
    use crate::updates::UpdateGroup;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
        sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * b.size().0 + x as u32) as usize])
    }

    fn entry(pkg: &str, group: UpdateGroup, dl: u64) -> UpdateEntry {
        UpdateEntry {
            name: pkg.to_string(),
            package_name: pkg.to_string(),
            current_version: "1.0".into(),
            new_version: "1.1".into(),
            group,
            download_bytes: dl,
            summary: format!("The {pkg} package"),
            ..Default::default()
        }
    }

    fn state_with(updates: Vec<UpdateEntry>) -> crate::state::StoreState {
        let mut s = crate::state::StoreState::new_for_test();
        s.updates = updates;
        s.active_tab = Tab::Updates;
        s
    }

    fn frame(s: &crate::state::StoreState, theme: &Theme, w: u32, h: u32) -> Renderer {
        let mut font = FontCache::new(13.0);
        let mut b = Renderer::new(w, h);
        b.clear(theme.token("bg").unwrap_or(theme.bg));
        draw(&mut b, theme, &mut font, 0, 0, w, h - 28, s);
        b
    }

    fn rect_of(s: &crate::state::StoreState, want: &UpdateHit) -> (i32, i32, i32, i32) {
        s.update_hits.borrow().iter().find(|(_, h)| h == want).map(|(r, _)| *r).unwrap_or_else(|| panic!("no hit {want:?}"))
    }

    #[test]
    fn updates_children_do_not_overflow() {
        let theme = Theme::dark();
        let s = state_with(vec![entry("a", UpdateGroup::Apps, 1_000_000)]);
        let _ = frame(&s, &theme, 1200, 800);
    }

    /// The tab groups updates (Sankasi OS, Apps, Security) with a header each (count and size), a row per update with the version
    /// change and size, an Update button per row, and Update All and Check now in the header.
    #[test]
    fn updates_are_grouped_with_buttons_and_header_actions() {
        let theme = Theme::dark();
        let s = state_with(vec![
            entry("sankasi-files", UpdateGroup::SankasiOs, 2_000_000),
            entry("firefox-esr", UpdateGroup::Apps, 70_000_000),
            entry("libssl3", UpdateGroup::Security, 1_500_000),
        ]);
        let b = frame(&s, &theme, 1200, 800);
        let hits = s.update_hits.borrow().clone();
        let btn = |p: &str| hits.iter().find(|(_, h)| *h == UpdateHit::Update(p.to_string())).map(|(r, _)| *r).unwrap();
        // order (BL2636: security first, then the system's own, then apps), each below the previous
        let (a, f, l) = (btn("sankasi-files"), btn("firefox-esr"), btn("libssl3"));
        assert!(l.1 < a.1 && a.1 < f.1, "group order, security first: security {l:?}, Sankasi OS {a:?}, apps {f:?}");
        // the buttons are accent pills
        for r in [a, f, l] {
            assert_eq!(rgb(&b, r.0 + 6, r.1 + r.3 / 2), theme.accent, "Update is the accent at {r:?}");
        }
        let ua = rect_of(&s, &UpdateHit::UpdateAll);
        assert_eq!(rgb(&b, ua.0 + 6, ua.1 + ua.3 / 2), theme.accent, "Update All");
        let cn = rect_of(&s, &UpdateHit::CheckNow);
        assert!(cn.0 + cn.2 < ua.0, "Check now sits left of Update All");
        // a group header (muted text) sits above each group's first row
        let header_ink = |r: (i32, i32, i32, i32)| (230..400).filter(|&x| (r.1 - 36..r.1 - 8).any(|y| rgb(&b, x, y) != theme.token("bg").unwrap_or(theme.bg))).count();
        assert!(header_ink(f) > 20, "the Apps header");
    }

    /// The automatic-security-updates control is the shared toolkit switch: a 40 x 22 pill (round ends), its knob on the left when
    /// off and on the right (white) over an accent track when on; the hit rect is the switch itself.
    #[test]
    fn auto_security_is_the_shared_pill_switch() {
        let theme = Theme::dark();
        for on in [false, true] {
            let mut s = state_with(vec![]);
            s.auto_security_updates = on;
            let b = frame(&s, &theme, 1200, 1400);
            let (x, y, w, h) = rect_of(&s, &UpdateHit::AutoSecurity);
            assert_eq!((w, h), (40, 22), "the spec size");
            let panel = rgb(&b, x - 6, y + h / 2);
            assert_ne!(rgb(&b, x + w / 2, y + 1), panel, "the track is drawn");
            assert_eq!(rgb(&b, x, y), panel, "round end: the box corner is not painted");
            let white = [255, 255, 255];
            if on {
                assert_eq!(rgb(&b, x + w - 11, y + h / 2), white, "knob on the right");
                assert_eq!(rgb(&b, x + 6, y + h / 2), theme.accent, "accent track");
            } else {
                assert_eq!(rgb(&b, x + 11, y + h / 2), white, "knob on the left");
                assert_ne!(rgb(&b, x + w - 6, y + h / 2), theme.accent, "muted track");
            }
        }
    }

    /// Clicks: an Update button upgrades that package (and marks it busy), Update All starts everything, a row opens its "What's new",
    /// Check now asks for a re-read, the security switch flips.
    #[test]
    fn update_clicks_start_the_right_thing() {
        let theme = Theme::dark();
        let mut s = state_with(vec![entry("kalk", UpdateGroup::Apps, 163_000), entry("vim", UpdateGroup::Apps, 900_000)]);
        let _ = frame(&s, &theme, 1200, 800);
        let r = rect_of(&s, &UpdateHit::Update("vim".into()));
        assert_eq!(s.handle_click(r.0 + r.2 / 2, r.1 + r.3 / 2, 1200), ClickAction::Update("vim".into()));
        assert_eq!(s.updating.as_ref().map(|u| u.0.as_str()), Some("vim"));
        // while one runs, a second Update does nothing
        let _ = frame(&s, &theme, 1200, 800);
        let r2 = rect_of(&s, &UpdateHit::Update("kalk".into()));
        assert_eq!(s.handle_click(r2.0 + r2.2 / 2, r2.1 + r2.3 / 2, 1200), ClickAction::None);
        s.updating = None;
        let _ = frame(&s, &theme, 1200, 800);
        let ua = rect_of(&s, &UpdateHit::UpdateAll);
        assert_eq!(s.handle_click(ua.0 + 5, ua.1 + 5, 1200), ClickAction::UpdateAll);
        assert!(s.update_all_progress.is_some());
        s.update_all_progress = None;
        let _ = frame(&s, &theme, 1200, 800);
        let cn = rect_of(&s, &UpdateHit::CheckNow);
        assert_eq!(s.handle_click(cn.0 + 5, cn.1 + 5, 1200), ClickAction::CheckUpdates);
        let sw = rect_of(&s, &UpdateHit::AutoSecurity);
        let before = s.auto_security_updates;
        assert_eq!(s.handle_click(sw.0 + 5, sw.1 + 5, 1200), ClickAction::SetAutoSecurity(!before));
    }

    /// A row opens "What's new": the changelog bullets under it (loading and unavailable are said too); the row grows.
    #[test]
    fn a_row_expands_to_its_changelog() {
        let theme = Theme::dark();
        let mut s = state_with(vec![entry("kalk", UpdateGroup::Apps, 163_000), entry("vim", UpdateGroup::Apps, 900_000)]);
        let closed = frame(&s, &theme, 1200, 800);
        let second_closed = rect_of(&s, &UpdateHit::Update("vim".into()));
        let row = s.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::Row("kalk".into())).map(|(r, _)| *r).unwrap();
        // BL3001: tapping a row opens the changelog bottom sheet; the inline expansion is `toggle_update_row`
        assert_eq!(s.handle_click(row.0 + 100, row.1 + 20, 1200), ClickAction::Redraw);
        assert_eq!(s.changelog_sheet_pkg.as_deref(), Some("kalk"));
        s.close_changelog_sheet();
        s.toggle_update_row("kalk");
        assert_eq!(s.expanded_update.as_deref(), Some("kalk"));
        s.update_notes.lock().unwrap().insert("kalk".into(), Notes::Ready(vec!["Fix the crash on start".into(), "Faster search".into()]));
        // BL1754: the row opens on the geometry.quick spring: let it settle before looking at the open row
        std::thread::sleep(std::time::Duration::from_millis(900));
        let open = frame(&s, &theme, 1200, 800);
        let second_open = rect_of(&s, &UpdateHit::Update("vim".into()));
        assert!(second_open.1 > second_closed.1 + 30, "the next row moved down: {second_closed:?} -> {second_open:?}");
        let ink = (292..600).filter(|&x| (row.1 + 66..row.1 + 100).any(|y| rgb(&open, x, y) != rgb(&closed, x, y))).count();
        assert!(ink > 40, "the bullets are drawn under the row: {ink}");
        // toggling again closes it
        s.toggle_update_row("kalk");
        assert_eq!(s.expanded_update, None);
    }

    /// A restart-required banner (warn marker) appears when the system needs one; the empty state says everything is up to date.
    #[test]
    fn reboot_banner_and_the_empty_state() {
        let theme = Theme::dark();
        let warn = theme.token("warn").unwrap_or([0xE0, 0xA0, 0x40]);
        let mut s = state_with(vec![entry("libc6", UpdateGroup::Apps, 1)]);
        let none = frame(&s, &theme, 1200, 800);
        s.reboot_required = Some(vec!["libc6".into()]);
        let with = frame(&s, &theme, 1200, 800);
        let marker = |b: &Renderer| (76..160).filter(|&y| rgb(b, 230 + 11, y) == warn).count();
        assert!(marker(&with) > 15 && marker(&none) == 0, "the banner's marker bar: {} vs {}", marker(&with), marker(&none));
        // no updates: an empty state card, no Update All
        let e = state_with(vec![]);
        let b = frame(&e, &theme, 1200, 800);
        assert!(!e.update_hits.borrow().iter().any(|(_, h)| *h == UpdateHit::UpdateAll), "no Update All with nothing to update");
        let raised = crate::design::card_fill(&theme);
        assert_eq!(rgb(&b, 260, 200), raised, "the empty state card");
    }

    /// The upgrade in flight shows a progress bar on its row (instead of its button) and the others wait.
    #[test]
    fn the_running_update_shows_a_progress_bar() {
        let mut theme = Theme::dark();
        theme.reduce_motion = true;
        let mut s = state_with(vec![entry("kalk", UpdateGroup::Apps, 163_000), entry("vim", UpdateGroup::Apps, 900_000)]);
        s.updating = Some(("kalk".into(), 50, "Installing".into()));
        s.progress_anim.set(Some(50), std::time::Instant::now() - std::time::Duration::from_secs(2), false);
        let b = frame(&s, &theme, 1200, 800);
        let hits = s.update_hits.borrow().clone();
        assert!(!hits.iter().any(|(_, h)| *h == UpdateHit::Update("kalk".into())), "no button while it runs");
        let vim = hits.iter().find(|(_, h)| *h == UpdateHit::Update("vim".into())).map(|(r, _)| *r).unwrap();
        // vim's button is the muted one (not accent) while another update runs
        assert_ne!(rgb(&b, vim.0 + 6, vim.1 + vim.3 / 2), theme.accent);
        // BL5516: thick white slider fill per liquid-glass owner-reference §12.
        let row = hits.iter().find(|(_, h)| *h == UpdateHit::Row("kalk".into())).map(|(r, _)| *r).unwrap();
        let fill = (row.0 + row.2 - 140..row.0 + row.2 - 16).filter(|&x| rgb(&b, x, row.1 + 28) == [255, 255, 255]).count();
        assert!(fill > 20, "the bar's fill: {fill}");
    }

    /// A long list scrolls: the wheel moves the rows up, the header band stays, nothing scrolls past either end.
    #[test]
    fn a_long_list_scrolls_under_the_header() {
        let theme = Theme::dark();
        let many: Vec<UpdateEntry> = (0..30).map(|i| entry(&format!("pkg{i:02}"), UpdateGroup::Apps, 1_000_000)).collect();
        let mut s = state_with(many);
        let _ = frame(&s, &theme, 1200, 800);
        assert!(s.updates_max_scroll.get() > 400, "content is taller than the window: {}", s.updates_max_scroll.get());
        let first = rect_of(&s, &UpdateHit::Update("pkg00".into())).1;
        s.scroll_updates(40);
        let _ = frame(&s, &theme, 1200, 800);
        let moved = rect_of(&s, &UpdateHit::Update("pkg00".into()));
        assert_eq!(first - moved.1, 40, "the first row moved up 40 px");
        s.scroll_updates(-5000);
        assert_eq!(s.updates_scroll, 0, "not above the first row");
        s.scroll_updates(1_000_000);
        assert_eq!(s.updates_scroll, s.updates_max_scroll.get(), "not past the end");
        // a row under the header band cannot be clicked through it
        let _ = frame(&s, &theme, 1200, 800);
        assert!(s.update_hits.borrow().iter().all(|((_, y, _, h), hit)| matches!(hit, UpdateHit::CheckNow | UpdateHit::UpdateAll) || y + h > HEADER_H));
    }

    /// The background check's schedule is a segmented control with the chosen one filled.
    #[test]
    fn the_schedule_control_marks_the_chosen_one() {
        let theme = Theme::dark();
        let mut s = state_with(vec![]);
        s.auto_update_schedule = crate::state::AutoUpdateSchedule::Weekly;
        let b = frame(&s, &theme, 1200, 800);
        let r = |sc| rect_of(&s, &UpdateHit::Schedule(sc));
        let (d, w, m) = (r(crate::state::AutoUpdateSchedule::Daily), r(crate::state::AutoUpdateSchedule::Weekly), r(crate::state::AutoUpdateSchedule::Manual));
        assert!(d.0 < w.0 && w.0 < m.0, "Daily, Weekly, Manual left to right");
        // BL5516: thick white slider fill per liquid-glass owner-reference §12.
        assert_eq!(rgb(&b, w.0 + 6, w.1 + 4), [255, 255, 255], "the chosen one is filled");
        assert_ne!(rgb(&b, d.0 + 6, d.1 + 4), theme.accent);
    }

    /// Light themes: the Updates rows (and its toggles) take the toolkit's raised colour, not a dark `raised` role.
    #[test]
    fn rows_are_light_in_light_themes() {
        let theme = Theme::named("light");
        assert!(!theme.dark);
        let mut s = crate::state::StoreState::new_for_test();
        s.updates = vec![entry("kalk", UpdateGroup::Apps, 163_000)];
        s.active_tab = Tab::Updates;
        let b = frame(&s, &theme, 1200, 800);
        let row = s.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::Row("kalk".into())).map(|(r, _)| *r).unwrap();
        let c = rgb(&b, row.0 + 400, row.1 + row.3 - 6);
        assert_eq!(c, crate::design::card_fill(&theme));
        assert!(c.iter().map(|v| *v as u32).sum::<u32>() > 600, "a light row: {c:?}");
    }

    /// BL1754: the chevron turn and the height of the opened notes are one progress, over ten frames; Reduce motion is instant.
    #[test]
    fn bl1754_chevron_and_notes_height_share_one_timeline() {
        crate::disclosure_motion::reset();
        let mut theme = Theme::dark();
        let mut s = state_with(vec![entry("kalk", UpdateGroup::Apps, 163_000), entry("vim", UpdateGroup::Apps, 900_000)]);
        let lines: Vec<String> = (1..=6).map(|i| format!("Change number {i}")).collect();
        s.update_notes.lock().unwrap().insert("kalk".into(), Notes::Ready(lines));
        let _ = frame(&s, &theme, 1200, 800);
        let row_of = |s: &crate::state::StoreState| s.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::Row("kalk".into())).map(|(r, _)| *r).unwrap();
        // BL3001: a tap opens the changelog sheet now; the inline notes open through `toggle_update_row`
        s.toggle_update_row("kalk");
        let full = (14 + 6 * 17) as f64;
        let mut last = 0.0;
        for i in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(16));
            let _ = frame(&s, &theme, 1200, 800);
            let r = row_of(&s);
            let height_fraction = (r.3 - ROW_H) as f64 / full;
            let chevron = crate::disclosure_motion::drawn("kalk").unwrap();
            assert!((chevron - height_fraction).abs() <= 0.02, "frame {i}: chevron {chevron} vs height {height_fraction}");
            assert!(chevron >= last && chevron <= 1.0, "frame {i}: no overshoot, no step back");
            last = chevron;
        }
        assert!(last > 0.0, "it moved");
        // Reduce motion: closing is an instant state
        theme.reduce_motion = true;
        s.toggle_update_row("kalk");
        let _ = frame(&s, &theme, 1200, 800);
        assert_eq!(row_of(&s).3, ROW_H, "the notes are gone at once");
        assert_eq!(crate::disclosure_motion::drawn("kalk"), Some(0.0));
    }
}
