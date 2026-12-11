// BL3149: Calendar event search — inserted into ui.rs by build script.
// This file is included verbatim; do not add mod declarations for it.

/// BL3149: search events by title, description, and location (attendees proxy).
/// Populates self.search_results with (uid, match_start_byte, match_end_byte).
pub fn search_events(&mut self) {
    let q = self.search_query.trim();
    self.search_results.clear();
    if q.is_empty() { return; }
    let ql = q.to_lowercase();
    for ev in &self.store.events {
        // Search title.
        if let Some(pos) = ev.title.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
            continue;
        }
        // Search description.
        if let Some(pos) = ev.description.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
            continue;
        }
        // Search location (attendees proxy — Event has no attendees field).
        if let Some(pos) = ev.location.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
        }
    }
}

/// BL3149: draw search results overlay below the toolbar when query is non-empty.
fn draw_search_results(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, sx: i32, w: i32, h: i32) {
    if self.search_query.trim().is_empty() { return; }
    let ry = TOOLBAR_H + 4;
    let rh = (h as i32 - ry).max(100);
    let surface = tok(theme, "popover");
    rrect(buf, (sx, ry, w - sx, rh), 10.0, surface);
    let border = tok(theme, "border");
    stroke(buf, (sx, ry, w - sx, rh), 10.0, border, surface);

    if self.search_results.is_empty() {
        // BL3149: empty state — title3 18 px text_secondary.
        let msg = "No events found";
        let mut t3 = FontCache::for_role(sankasi_toolkit::typography::Role::Title3);
        let mw = text_w(&t3, msg);
        let muted = tok(theme, "text_secondary");
        text_row(buf, &mut t3, sx + (w - sx - mw) / 2, ry, rh, msg, muted);
        return;
    }

    // Results list: each row shows date, time, title with highlighted match.
    let row_h: i32 = 40;
    let accent = tok(theme, "accent");
    let fg = tok(theme, "text_primary");
    let muted = tok(theme, "text_secondary");
    for (i, (uid, _ms, _me)) in self.search_results.iter().enumerate().take(20) {
        let y = ry + 8 + i as i32 * row_h;
        if y + row_h > ry + rh { break; }
        let Some(ev) = self.store.events.iter().find(|e| &e.uid == uid) else { continue; };
        // Date and time.
        let date_str = ev.start.format("%a %-d %b").to_string();
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
 let time_str = sankasi_ui::time_format::format_time_from_parts(ev.start.hour(), ev.start.minute());
        text(buf, &mut fonts.caption, sx + 12, y + 4, &date_str, muted);
        text(buf, &mut fonts.caption, sx + 12, y + 20, &time_str, muted);
        // Title with matched substring highlighted in accent.
        let title_x = sx + 100;
        let ql = self.search_query.trim().to_lowercase();
        let tl = ev.title.to_lowercase();
        if let Some(pos) = tl.find(&ql) {
            let before = &ev.title[..pos];
            let matched = &ev.title[pos..pos + self.search_query.trim().len()];
            let after = &ev.title[pos + self.search_query.trim().len()..];
            let bw = text_w(&fonts.body, before);
            text(buf, &mut fonts.body, title_x, y + 10, before, fg);
            text(buf, &mut fonts.body, title_x + bw, y + 10, matched, accent);
            let aw = text_w(&fonts.body, matched);
            text(buf, &mut fonts.body, title_x + bw + aw, y + 10, after, fg);
        } else {
            text(buf, &mut fonts.body, title_x, y + 10, &ev.title, fg);
        }
        // Hit region for clicking a result.
        self.hits.add((sx, y, w - sx, row_h), format!("search:result:{}", uid));
        // Divider between rows.
        if i + 1 < self.search_results.len().min(20) {
            buf.fill_rect(sx + 12, y + row_h - 1, w - sx - 24, 1, border);
        }
    }
}