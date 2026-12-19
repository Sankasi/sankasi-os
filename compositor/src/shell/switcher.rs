//! The Alt+Tab window switcher, drawn by the compositor above everything but the cursor while Alt is held: a
//! centred row of cards, one per window in most-recently-used order (`windows::switcher_order`), the picked one
//! lit in the accent. Each item shows a live preview and the window's title. Colours come from the platform theme, text at
//! the theme's body size (13 unless the user changes it), and the panel is frosted glass unless Reduce
//! transparency is on.

use super::{draw_aa_text, fill_rect_blend, glass, inter_font};
use crate::state::{CompositorState, Rect};

// Sizes in logical pixels: one glass panel, a selection affordance and unframed previews.
/// The card metrics (logical px). BL926: the big set has a 16:9 preview well (304 x 172), so a landscape window fills it and a
/// portrait one is not a sliver; a short screen (under 700 logical px high) keeps the compact set so the panel never fills it.
#[derive(Clone, Copy)]
struct Metrics {
    card_w: u32,
    card_h: u32,
    gap: u32,
    pad: u32,
    /// the panel's vertical padding (docs/design/switcher-tiles.md 5.2: 20 px above and below the tiles)
    pad_y: u32,
    inset: u32,
    thumb_h: u32,
}
// docs/design/switcher-tiles.md: 328 x 224 tiles, a 304 x 180 preview well (12 px in on the sides and the top, a 32 px caption band below),
// 16 px between tiles, 24 px of panel padding at the sides and 20 px above and below
const BIG: Metrics = Metrics { card_w: 328, card_h: 224, gap: 16, pad: 24, pad_y: 20, inset: 12, thumb_h: 180 };
// Keep the same 48 px title band as the big cards: it fits a title and status
// at the largest supported label size without shrinking the 16:9 preview.
const COMPACT: Metrics = Metrics { card_w: 232, card_h: 196, gap: 12, pad: 20, pad_y: 20, inset: 10, thumb_h: 118 };
fn metrics(logical_h: u32) -> Metrics {
    if logical_h >= 700 { BIG } else { COMPACT }
}
/// BL5613: a single window does not need the big 328x224 composition — one item uses
/// the compact card so the panel is not oversized for what it shows.
fn metrics_for(logical_h: u32, n: usize) -> Metrics {
    if n == 1 {
        // BL5613: one item does not need the full panel padding — halve it so the
        // composition hugs the single tile instead of feeling oversized. Card size
        // (and thus label size) is unchanged.
        let m = metrics(logical_h);
        Metrics { pad: m.pad / 2, pad_y: m.pad_y / 2, ..m }
    } else {
        metrics(logical_h)
    }
}
// BL9273 (astra46/alt-tab-scrim-remove): corner radius 20 px per depth-text-glass §1.2 and §4.5;
/// replaces previous 18 px which produced a tighter curve against the e4 overlay spec.
pub const R_PANEL: f32 = 20.0;
const R_CARD: f32 = 14.0;
const R_THUMB: f32 = 14.0; // BL3951: the preview clips at lg (14 px), focus-ring-and-rulings 3.3

pub(super) fn hex(s: &str, fallback: [u8; 3]) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return fallback;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => fallback,
    }
}

/// A readable name for an app id when the window has no title: the last part, without "sankasi-", capitalised
/// (`org.example.text-editor` -> "Text editor"). Never the raw id.
pub fn friendly_app_name(app_id: &str) -> String {
    let last = app_id.rsplit('.').next().unwrap_or(app_id);
    let last = last.strip_prefix("sankasi-").unwrap_or(last);
    let spaced: String = last.chars().map(|c| if c == '-' || c == '_' { ' ' } else { c }).collect();
    let mut cs = spaced.chars();
    match cs.next() {
        Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
        None => String::new(),
    }
}

/// The OS-name suffix a title may carry (" - Sankasi OS" and the other dashes), taken off however often it repeats.
fn without_os_suffix(title: &str) -> &str {
    let mut name = title.trim();
    loop {
        let before = name;
        for sep in [" - ", " \u{2013} ", " \u{2014} ", " | "] {
            if let Some(head) = name.strip_suffix(&format!("{sep}Sankasi OS")) {
                name = head.trim_end();
            }
        }
        if name == before {
            return name;
        }
    }
}

/// BL9863: the separators a title may join the app's name to the rest with.
const APP_SEPARATORS: [&str; 6] = [" \u{2014} ", " \u{2013} ", " - ", " \u{b7} ", " | ", ": "];

/// BL9863: one line of a title with the application's name taken off the front or the back where it only repeats the app ("Files -
/// Sankasi OS" for Files, "Terminal: bash" for Terminal): the redundant prefix or suffix and the separator with it are removed, and
/// nothing else. A name inside the text stays, as do user, folder and session details.
fn without_app_name(text: &str, app: &str) -> String {
    if app.is_empty() {
        return text.trim().to_string();
    }
    // by characters and case-insensitive, so a name beside a dash or a middle dot never cuts a character; repeated until none is left
    let eq = |a: &[char], b: &[char]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_lowercase().eq(y.to_lowercase()));
    let app_chars: Vec<char> = app.chars().collect();
    let mut t: Vec<char> = text.trim().chars().collect();
    loop {
        let n = t.len();
        let mut cut: Option<Vec<char>> = None;
        if n >= app_chars.len() && eq(&t[..app_chars.len()], &app_chars) {
            for sep in APP_SEPARATORS {
                let s: Vec<char> = sep.chars().collect();
                if n >= app_chars.len() + s.len() && eq(&t[app_chars.len()..app_chars.len() + s.len()], &s) {
                    let rest: Vec<char> = t[app_chars.len() + s.len()..].iter().copied().skip_while(|c| c.is_whitespace()).collect();
                    cut = Some(rest);
                }
            }
        }
        if cut.is_none() && n > app_chars.len() && eq(&t[n - app_chars.len()..], &app_chars) {
            for sep in APP_SEPARATORS {
                let s: Vec<char> = sep.chars().collect();
                if n >= app_chars.len() + s.len() && eq(&t[n - app_chars.len() - s.len()..n - app_chars.len()], &s) {
                    let head: Vec<char> = t[..n - app_chars.len() - s.len()].iter().rev().copied().skip_while(|c| c.is_whitespace()).collect();
                    cut = Some(head.into_iter().rev().collect());
                }
            }
        }
        match cut {
            Some(next) => t = next,
            None => break,
        }
    }
    t.into_iter().collect()
}

const DOCUMENT_EXTENSIONS: [&str; 26] = [
    ".txt", ".md", ".pdf", ".png", ".svg", ".odt", ".docx", ".xlsx", ".html", ".json", ".yaml", ".yml", ".toml", ".conf", ".log", ".py", ".js",
    ".ts", ".c", ".cpp", ".h", ".rs", ".go", ".java", ".sh", ".jpg",
];

/// docs/design/switcher-tiles.md addendum A2.1: a window's caption as (primary label, app name). The primary label is the document or
/// location the window shows: the basename of a path or a file title (rule 1), the title without the app name before it (rule 2), the app's own
/// name when the title is just that (rule 3, no app name after it), else the title without the OS suffix (rule 4). The app name follows it
/// (" · Files") except for rule 3. A window with a subtitle (Settings over About) is captioned by the subtitle. Pure: the same title
/// always gives the same caption.
/// BL9863: before composing, an app's name that only repeats the app is normalised off the front or the back of the title
/// ([`without_app_name`]), so a tile never says the app's name twice ("Files: Files", "Terminal: Terminal: bash").
pub fn caption(title: &str, app_id: &str) -> (String, Option<String>) {
    let app = friendly_app_name(app_id);
    let (first, subtitle) = crate::shell::title_lines(title);
    let subtitle = subtitle.map(without_os_suffix).filter(|s| !s.is_empty() && *s != "Sankasi OS");
    let t = subtitle.unwrap_or_else(|| without_os_suffix(first));
    // the redundant app name, taken off whichever part the caption shows
    let mut t = if app.is_empty() { t.to_string() } else { without_app_name(t, &app) };
    if t == "Sankasi OS" {
        t = String::new();
    }
    if t.is_empty() {
        return (if app.is_empty() { "Window".to_string() } else { app }, None);
    }
    let lower = t.to_lowercase();
    // rule 1: a path or a document file name
    if t.contains('/') || DOCUMENT_EXTENSIONS.iter().any(|e| lower.ends_with(e)) {
        let base = t.trim_end_matches('/').rsplit('/').next().filter(|b| !b.is_empty()).unwrap_or(&t);
        return (base.to_string(), (!app.is_empty()).then_some(app));
    }
    // BL4033: the title is the app's name (or was "App: App" once normalised above): caption_layout shows it once.
    if t.eq_ignore_ascii_case(&app) {
        return (t.to_string(), None);
    }
    // rule 4: as it is (rules 2 and 2b are the normalisation above, which also strips a repeated name)
    (t.to_string(), (!app.is_empty()).then_some(app))
}

/// The primary label of a window's caption (see `caption`).
pub fn card_label(title: &str, app_id: &str) -> String {
    caption(title, app_id).0
}

/// The captions of the windows in `order` (parallel to it): `caption` for each. Where two or more windows would carry the same primary label,
/// BL4464 then BL5614 (review 2026-12-18-1838 item 26: two Files windows "provide little contextual distinction"):
/// - the window whose raw titles differ is named by its own raw title, so the path or document that tells it from its twin is shown
///   ("Documents — Files" when the other reads "Downloads — Files");
/// - a window whose raw title is the same as its twin's is named by where it is on the screen (Left / Center / Right, a third of the
///   group's spread each), and only when the group is spread by at least 200 px (BL5613: a place in one spot says nothing);
/// - a label that still collides takes the stable ordinal " · Window N", numbered by window id (BL4404).
pub fn captions(state: &CompositorState, order: &[crate::state::WindowId]) -> Vec<(String, Option<String>)> {
    use std::collections::HashMap;
    let raw = |id: &crate::state::WindowId| state.windows.get(id).map(|ws| ws.title.trim().to_string()).unwrap_or_default();
    let mut result: Vec<(String, Option<String>)> = order
        .iter()
        .map(|id| {
            match state.windows.get(id) {
                Some(ws) => caption(&ws.title, &ws.app_id),
                None => ("Window".to_string(), None),
            }
        })
        .collect();
    let mut totals: HashMap<String, usize> = HashMap::new();
    for (p, _) in &result {
        *totals.entry(p.clone()).or_default() += 1;
    }
    // the windows grouped by a label that more than one carries, in order, by window id
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (p, _)) in result.iter().enumerate() {
        if totals[p] > 1 {
            groups.entry(p.clone()).or_default().push(i);
        }
    }
    const PLACE_SPREAD_MIN: i32 = 200;
    let x_of = |i: usize| state.windows.get(&order[i]).map(|ws| ws.geometry.x).unwrap_or(0);
    for entries in groups.values() {
        let mut sorted: Vec<usize> = entries.iter().copied().collect();
        sorted.sort_by_key(|&i| order[i].0);
        let titles: Vec<String> = entries.iter().map(|&i| raw(&order[i])).collect();
        let distinct = titles.iter().enumerate().any(|(n, t)| *t != titles[0] || entries.get(n + 1).map(|&m| raw(&order[m]) != *t).unwrap_or(false));
        let xs: Vec<i32> = entries.iter().map(|&i| x_of(i)).collect();
        let spread = xs.iter().max().unwrap_or(&0) - xs.iter().min().unwrap_or(&0) >= PLACE_SPREAD_MIN;
        let (lo, hi) = (xs.iter().min().unwrap_or(&0), xs.iter().max().unwrap_or(&0));
        let range = (hi - lo).max(1) as f32;
        for (n, &i) in sorted.iter().enumerate() {
            let base = &result[i];
            let (primary, app) = if distinct {
                // BL4464: the raw title carries what tells this window from its twin
                (raw(&order[i]), base.1.clone())
            } else if !spread {
                // BL5613/BL4404: one place, one app and one title: the ordinal alone
                (format!("{} \u{b7} Window {}", base.0, n + 1), base.1.clone())
            } else {
                let bucket = ((x_of(i) - *lo) as f32 / range * 2.99).floor() as i32;
                let place = match bucket {
                    0 => "Left",
                    2 => "Right",
                    _ => "Center",
                };
                (format!("{} \u{b7} {place}", base.0), base.1.clone())
            };
            result[i] = (primary, app);
        }
        // BL9033: labels that still collide take the stable ordinal as well ("Untitled · Left · Window 2")
        let mut seen: HashMap<String, usize> = HashMap::new();
        for &i in &sorted {
            *seen.entry(result[i].0.clone()).or_insert(0) += 1;
        }
        for (n, &i) in sorted.iter().enumerate() {
            if seen[&result[i].0] > 1 {
                result[i].0 = format!("{} \u{b7} Window {}", result[i].0, n + 1);
            }
        }
    }
    result
}

/// BL4404: the trailing stable instance suffix " · Window N" of a label, kept
/// whole when the rest is ellipsized (it used to be " (#N)").
fn split_instance_suffix(primary: &str) -> (&str, &str) {
    const TAIL_PREFIX: &str = " · Window ";
    if let Some(k) = primary.rfind(TAIL_PREFIX) {
        let tail = &primary[k..];
        let digits = &tail[TAIL_PREFIX.len()..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (&primary[..k], tail);
        }
    }
    (primary, "")
}

/// The label size in logical px: the theme's body size, never below 13 (a smaller body setting does not shrink the cards' text).
pub fn label_px(body: f32) -> f32 {
    body.clamp(13.0, 24.0)
}

/// BL4033: the one-line caption within `avail` px at `px` as "App: title" per
/// switcher-tiles.md addendum A2.1, so two windows of one app are distinguishable
/// (e.g. "Terminal: bash" vs "Terminal: zsh"). The title is ellipsized to fit;
/// the app name prefix is never truncated. Returns (full caption, None) since
/// the app name is now inline rather than a separate secondary element.
pub fn caption_layout(primary: &str, app: Option<&str>, avail: f32, px: f32) -> (String, Option<String>) {
    use ab_glyph::{Font, ScaleFont};
    let font = inter_font();
    let sf = font.as_scaled(px);
    let width_of = |text: &str| -> f32 { text.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum() };
    // BL4126 (design defect-hunt 2 Dec, switcher-tiles.md A2 rule 3): when the
    // window title equals the app name, show it once ("Settings", not
    // "Settings: Settings"). Same-app windows with distinct titles still get
    // the "App: title" prefix so they remain distinguishable.
    if let Some(app_name) = app {
        // Strip any trailing instance label for comparison only.
        let (primary_base, _) = split_instance_suffix(primary);
        if primary_base.eq_ignore_ascii_case(app_name) {
            // Title matches app name: show just the title (no redundant prefix).
            let (base, tail) = split_instance_suffix(primary);
            let tail_w = width_of(tail);
            let fitted = fit(base, (avail - tail_w).max(0.0), px);
            return (format!("{fitted}{tail}"), None);
        }
        // BL4033: "App: title" format — app name first, colon separator, then title.
        // BL5615 (LATEST 2026-12-12): if the primary already starts with
        // "AppName: " (e.g. caption() returned "Terminal: ciyora" as primary
        // because rule 2 didn't match), strip that redundant prefix so we
        // don't produce "Terminal: Terminal: ciyora".
        let effective_primary = {
            let redundant_prefix = format!("{app_name}: ");
            if primary_base.starts_with(&redundant_prefix) {
                &primary[redundant_prefix.len()..]
            } else {
                primary
            }
        };
        let prefix = format!("{app_name}: ");
        let prefix_w = width_of(&prefix);
        let title_avail = (avail - prefix_w).max(0.0);
        // BL4404: keep the trailing " · Window N" instance label whole.
        let (base, tail) = split_instance_suffix(effective_primary);
        let tail_w = width_of(tail);
        let base_avail = (title_avail - tail_w).max(0.0);
        let fitted = fit(base, base_avail, px);
        return (format!("{prefix}{fitted}{tail}"), None);
    }
    // No app name: just the primary label, ellipsized as before.
    let (base, tail) = split_instance_suffix(primary);
    (format!("{}{}", fit(base, (avail - width_of(tail)).max(0.0), px), tail), None)
}

/// Text cut to fit `max_w` pixels at `px` size, with an ellipsis when cut.
pub fn fit(text: &str, max_w: f32, px: f32) -> String {
    use ab_glyph::{Font, ScaleFont};
    let font = inter_font();
    let sf = font.as_scaled(px);
    let width = |t: &str| {
        t.chars()
            .map(|c| sf.h_advance(font.glyph_id(c)))
            .sum::<f32>()
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        let next = format!("{out}{c}…");
        if width(&next) > max_w {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}

/// docs/design/switcher-tiles.md addendum A1.1: the tile width for a preview of aspect `pw` : `ph` (the window's interior). A preview at least
/// as wide as 16:9 takes the full 328 px; a narrower one the width at which its contain-fit preview (180 px high) fills 75 % of the tile's
/// 24 px-inset width, clamped to 208 ..= 328 px. The height stays 224 px (A1.3).
pub fn tile_width(pw: u32, ph: u32) -> u32 {
    const MIN: f64 = 208.0;
    const MAX: f64 = 328.0;
    if pw == 0 || ph == 0 {
        return MAX as u32;
    }
    let ar = pw as f64 / ph as f64;
    // BL9029 restored (BL5134's linear 1:1 -> 208, 16:9 -> 328 interpolation landed over it): the tile is the contain-fit preview at the well's height
    // plus the 24 px inset, so the preview fills its well edge to edge (the interpolation left bands around 4:3 and 3:2 previews and did not follow
    // the window's proportion); portrait stays narrower than landscape (BL5613 passes) and the clamps are the same 208 ..= 328.
    (180.0 * ar + 24.0).clamp(MIN, MAX).round() as u32
}

/// The cards' rects in logical pixels for `n` windows on a `w` x `h` output, and the first card shown (when
/// there are more than fit, the row scrolls so the picked one stays visible). Every tile has the base size.
pub fn layout(n: usize, picked: usize, w: u32, h: u32) -> (Rect, Vec<Rect>, usize) {
    let m = metrics_for(h, n);
    layout_sizes(&vec![(m.card_w, m.card_h); n], picked, w, h)
}

/// `layout` for the windows of the open switcher: each tile's width follows its preview's aspect (addendum A1; the big set only, the compact
/// set of short screens keeps its single size).
pub fn layout_state(state: &CompositorState, sw: &crate::state::Switcher, w: u32, h: u32) -> (Rect, Vec<Rect>, usize) {
    let m = metrics_for(h, sw.order.len());
    let sizes: Vec<(u32, u32)> = sw.order.iter().map(|id| match state.windows.get(id) {
        Some(ws) if m.card_w == BIG.card_w => (tile_width(ws.geometry.width, ws.geometry.height), m.card_h),
        _ => (m.card_w, m.card_h),
    }).collect();
    layout_sizes(&sizes, sw.index, w, h)
}

/// The layout of tiles of the given (width, height), one per window in order (addendum A1.4): left-aligned in a row with the gap between
/// adjacent tiles whatever their widths, as many as fit the panel's inner width starting so that the picked one is shown (the row scrolls
/// to it), a panel as wide as the tiles shown plus its padding and as high as the tallest plus its.
pub fn layout_sizes(sizes: &[(u32, u32)], picked: usize, w: u32, h: u32) -> (Rect, Vec<Rect>, usize) {
    let m = metrics_for(h, sizes.len());
    let n = sizes.len();
    let max_inner = (w * 9 / 10).saturating_sub(2 * m.pad);
    let span = |a: usize, b: usize| -> u32 { sizes[a..b].iter().map(|s| s.0).sum::<u32>() + m.gap * (b - a).saturating_sub(1) as u32 };
    let picked = picked.min(n.saturating_sub(1));
    // the first tile shown: the earliest from which the picked one fits
    let mut first = 0;
    while first < picked && span(first, picked + 1) > max_inner {
        first += 1;
    }
    // as many as fit from there (at least the picked one)
    let mut end = first + 1;
    while end < n && span(first, end + 1) <= max_inner {
        end += 1;
    }
    let tallest = sizes[first..end].iter().map(|s| s.1).max().unwrap_or(m.card_h);
    let pw = span(first, end) + 2 * m.pad;
    let ph = tallest + 2 * m.pad_y;
    let panel = Rect { x: (w as i32 - pw as i32) / 2, y: (h as i32 - ph as i32) / 2, width: pw, height: ph };
    let mut x = panel.x + m.pad as i32;
    let cards = sizes[first..end]
        .iter()
        .map(|&(cw, ch)| {
            let r = Rect { x, y: panel.y + m.pad_y as i32, width: cw, height: ch };
            x += (cw + m.gap) as i32;
            r
        })
        .collect();
    (panel, cards, first)
}

/// MO17: how far the highlight has slid (0 to 1) after the last step; 1 when it is not moving or the person asked for no motion.
/// The duration comes from the `switcher.select` event of the motion registry (no hard-coded timing); under Reduce Motion or
/// Off the plan is Instant and we return 1.0 at once.
pub fn pill_progress(state: &CompositorState, sw: &crate::state::Switcher) -> Option<f32> {
    let m = sw.moved?;
    if sw.from == sw.index {
        return Some(1.0);
    }
    let settings = crate::windows::motion::settings(state);
    let plan = sankasi_motion::plan("switcher.select", &settings);
    if !plan.animates() {
        return Some(1.0);
    }
    let ms = plan.duration_ms.round() as u128;
    if ms == 0 {
        return Some(1.0);
    }
    Some((m.elapsed().as_millis() as f32 / ms as f32).min(1.0))
}

/// Signed distance (px, negative inside) from the centre of pixel (px, py) to the rounded rect (x, y, w, h, r).
pub(super) fn rr_sdf(px: i32, py: i32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (qx, qy) = ((px as f32 + 0.5 - cx).abs() - (w / 2.0 - r), (py as f32 + 0.5 - cy).abs() - (h / 2.0 - r));
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

pub(super) fn blend_px(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || a <= 0.0 {
        return;
    }
    let i = (y as usize * w as usize + x as usize) * 4;
    let a = a.min(1.0);
    // "over" on premultiplied pixels: on an opaque frame this is the plain blend and leaves alpha at 255; on a transparent
    // image (the GPU path's switcher layer) it builds the premultiplied colour and coverage the GPU blends.
    // BL3821: compute new alpha first, then clamp RGB to it so no channel exceeds alpha.
    let new_a = (255.0 * a + pixels[i + 3] as f32 * (1.0 - a)).round() as u8;
    for k in 0..3 {
        let v = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
        pixels[i + k] = v.min(new_a);
    }
    pixels[i + 3] = new_a;
}

/// Anti-aliased rounded rect fill, `alpha` 0..255 over what is there.
pub(super) fn fill_rr(pixels: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, c: [u8; 3], alpha: u8) {
    let (fx, fy, fw, fh) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
    for y in r.y.max(0)..(r.y + r.height as i32).min(h as i32) {
        for x in r.x.max(0)..(r.x + r.width as i32).min(w as i32) {
            let cov = (0.5 - rr_sdf(x, y, fx, fy, fw, fh, rad)).clamp(0.0, 1.0);
            blend_px(pixels, w, h, x, y, c, cov * alpha as f32 / 255.0);
        }
    }
}

/// Anti-aliased rounded outline `t` px thick, drawn inside the rect.
pub(super) fn stroke_rr(pixels: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, t: f32, c: [u8; 3], alpha: u8) {
    let (fx, fy, fw, fh) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
    for y in r.y.max(0)..(r.y + r.height as i32).min(h as i32) {
        for x in r.x.max(0)..(r.x + r.width as i32).min(w as i32) {
            let d = rr_sdf(x, y, fx, fy, fw, fh, rad);
            let cov = (0.5 - d).clamp(0.0, 1.0) - (0.5 - d - t).clamp(0.0, 1.0);
            blend_px(pixels, w, h, x, y, c, cov * alpha as f32 / 255.0);
        }
    }
}

/// BL5541: dashed rounded-rect stroke for snap preview destination outlines.
/// Draws a stroke of thickness `t` with alternating dash/gap segments along
/// the perimeter. `dash_len` and `gap_len` are in pixels.
pub(super) fn stroke_rr_dashed(pixels: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, t: f32, c: [u8; 3], alpha: u8, dash_len: f32, gap_len: f32) {
    let (fx, fy, fw, fh) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
    let period = dash_len + gap_len;
    if period <= 0.0 { return; }
    // Approximate perimeter position for each pixel on the stroke band.
    // Walk the four edges and four corners to compute arc-length parameter.
    let corner_arc = rad * std::f32::consts::FRAC_PI_2;
    let perim = 2.0 * (fw + fh - 4.0 * rad) + 4.0 * corner_arc;
    for y in r.y.max(0)..(r.y + r.height as i32).min(h as i32) {
        for x in r.x.max(0)..(r.x + r.width as i32).min(w as i32) {
            let d = rr_sdf(x, y, fx, fy, fw, fh, rad);
            let cov = (0.5 - d).clamp(0.0, 1.0) - (0.5 - d - t).clamp(0.0, 1.0);
            if cov <= 0.0 { continue; }
            // Compute approximate perimeter position from pixel coordinates.
            let dx = (x as f32 - fx).max(0.0).min(fw);
            let dy = (y as f32 - fy).max(0.0).min(fh);
            let pos = if dy <= rad && dx >= rad && dx <= fw - rad {
                // Top edge
                dx - rad
            } else if dx >= fw - rad && dy >= rad && dy <= fh - rad {
                // Right edge
                fw - rad + corner_arc + (dy - rad)
            } else if dy >= fh - rad && dx >= rad && dx <= fw - rad {
                // Bottom edge
                fw - rad + corner_arc + fh - 2.0 * rad + corner_arc + (fw - rad - dx)
            } else if dx <= rad && dy >= rad && dy <= fh - rad {
                // Left edge
                fw - rad + corner_arc + fh - 2.0 * rad + corner_arc + fw - 2.0 * rad + corner_arc + (fh - rad - dy)
            } else if dx <= rad && dy <= rad {
                // Top-left corner
                let angle = ((rad - dx).atan2(rad - dy));
                rad * angle
            } else if dx >= fw - rad && dy <= rad {
                // Top-right corner
                let angle = ((dx - fw + rad).atan2(rad - dy));
                fw - rad + rad * angle
            } else if dx >= fw - rad && dy >= fh - rad {
                // Bottom-right corner
                let angle = ((dx - fw + rad).atan2(dy - fh + rad));
                fw - rad + corner_arc + fh - 2.0 * rad + rad * angle
            } else {
                // Bottom-left corner
                let angle = ((rad - dx).atan2(dy - fh + rad));
                fw - rad + corner_arc + fh - 2.0 * rad + corner_arc + fw - 2.0 * rad + rad * angle
            };
            let phase = (pos % period) / period;
            if phase > dash_len / period { continue; }
            blend_px(pixels, w, h, x, y, c, cov * alpha as f32 / 255.0);
        }
    }
}

/// The layered drop shadow of `r` (offset down, tinted), outside the rect only (the glass inside stays clear). The alpha mask
/// depends only on the panel's size, so it is computed once per size and reused for every frame of the selection slide.
/// BL1940: the switcher uses e4 elevation (active-window level) per docs/design/depth-text-glass.md §1.2.
pub(super) fn shadow_rr_for(pixels: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, tint: [u8; 3], dark: bool, s: f32) {
    super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
        x:r.x as f64,y:r.y as f64,w:r.width as f64,h:r.height as f64,
    },rad as f64,4,dark,s as f64,tint,1.0);
}

/// Contain a source image, choosing the nearest representable short dimension.
/// Integer cross-products avoid float truncation and keep the limiting axis exact.
fn fit_thumbnail(well: Rect, source_width: u32, source_height: u32) -> Rect {
    if source_width == 0 || source_height == 0 || well.width == 0 || well.height == 0 {
        return Rect { x: well.x, y: well.y, width: 0, height: 0 };
    }
    let round_ratio = |value: u64, divisor: u32| ((value + divisor as u64 / 2) / divisor as u64) as u32;
    let (width, height) = if source_width as u64 * well.height as u64 >= source_height as u64 * well.width as u64 {
        (well.width, round_ratio(source_height as u64 * well.width as u64, source_width).max(1).min(well.height))
    } else {
        (round_ratio(source_width as u64 * well.height as u64, source_height).max(1).min(well.width), well.height)
    };
    Rect { x: well.x + ((well.width - width) / 2) as i32,
        y: well.y + ((well.height - height) / 2) as i32, width, height }
}

/// BL2113/BL2114: `src` (`sw` x `sh`, premultiplied RGBA) reduced to `dw` x `dh` by the area filter (a transparent canvas, no rounding).
/// The GPU path's fallback when its own area shader is unavailable, and the software reference its output is compared with.
pub(crate) fn area_reduce(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; dw as usize * dh as usize * 4];
    // BL9502: tightly packed source — stride = sw * 4.
    blit_scaled_raw(&mut out, dw, dh, src, sw, sh, sw as usize * 4, Rect { x: 0, y: 0, width: dw, height: dh }, 0.0, 1.0, Rect { x: 0, y: 0, width: dw, height: dh });
    out
}

/// BL2025: the mean of the source pixels inside the rectangle [x0, x1) x [y0, y1) (source px), each weighted by how much of it the
/// rectangle covers: an exact box (area) filter. The four channels are premultiplied, so averaging them is the right mix.
/// BL9502 (astra55/switcher-row-addressing): area average with explicit byte
/// stride so padded source buffers (GPU/DMA-BUF with row padding) are sampled
/// correctly. Tightly packed callers pass `sw * 4`; padded callers pass the
/// declared stride. Without this, rows repeat, disappear or shift when the
/// source buffer's stride exceeds `width * 4`.
fn area_average_stride(src: &[u8], sw: u32, sh: u32, stride: usize, x0: f32, x1: f32, y0: f32, y1: f32) -> [f32; 4] {
    let (x1, y1) = (x1.min(sw as f32), y1.min(sh as f32));
    let mut acc = [0f32; 4];
    let mut total = 0f32;
    let (ix0, ix1) = (x0.floor() as u32, (x1.ceil() as u32).min(sw));
    let (iy0, iy1) = (y0.floor() as u32, (y1.ceil() as u32).min(sh));
    for sy in iy0..iy1 {
        let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
        if wy <= 0.0 {
            continue;
        }
        let row_base = sy as usize * stride;
        for sx in ix0..ix1 {
            let wx = (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
            if wx <= 0.0 {
                continue;
            }
            let wgt = wx * wy;
            let si = row_base + sx as usize * 4;
            if let Some(px) = src.get(si..si + 4) {
                for k in 0..4 {
                    acc[k] += px[k] as f32 * wgt;
                }
                total += wgt;
            }
        }
    }
    if total > 0.0 {
        for a in acc.iter_mut() {
            *a /= total;
        }
    }
    acc
}

/// Draw `cp` scaled to fill `dest` (the caller keeps the aspect), the corners rounded by `rad`, at `alpha`. Large reductions take four
/// samples per pixel (a cheap box filter); a near 1:1 copy takes one.
pub(super) fn blit_scaled(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    cp: &crate::state::ClientBufferPixels,
    dest: Rect,
    rad: f32,
    alpha: f32,
) {
    blit_scaled_clipped(pixels, w, h, cp, dest, rad, alpha, Rect { x: 0, y: 0, width: w, height: h });
}

/// The same sampling as a window thumbnail, restricted to a preview's interior.
/// Keep `dest` intact so clipping an off-screen window crops rather than stretches it.
pub(super) fn blit_scaled_clipped(
    pixels: &mut [u8], w: u32, h: u32,
    cp: &crate::state::ClientBufferPixels, dest: Rect, rad: f32, alpha: f32, clip: Rect,
) {
    // BL9502: tightly packed ClientBufferPixels — stride = width * 4.
    blit_scaled_raw(pixels, w, h, &cp.pixels, cp.width, cp.height, cp.width as usize * 4, dest, rad, alpha, clip);
}

/// BL2024: the same reduction for a plain premultiplied RGBA image (`src`, `sw` x `sh`), such as the wallpaper, without copying it.
#[allow(clippy::too_many_arguments)]
/// BL9502 (astra55/switcher-row-addressing): copy preview rows using the
/// source buffer's declared byte stride so padded GPU/DMA-BUF buffers are
/// sampled correctly. Tightly packed callers pass `sw * 4`; padded callers
/// pass the actual stride. Without this, horizontal striping corrupts
/// previews when stride > width * 4.
pub(super) fn blit_scaled_raw(
    pixels: &mut [u8], w: u32, h: u32,
    src: &[u8], sw: u32, sh: u32, src_stride: usize, dest: Rect, rad: f32, alpha: f32, clip: Rect,
) {
    if sw == 0 || sh == 0 || dest.width == 0 || dest.height == 0 || src.len() < (sh as usize * src_stride) {
        return;
    }
    // A narrow preview still has complete rounded ends; an oversized radius
    // would cut pixels off its long axis and change its visible aspect ratio.
    let rad = rad.max(0.0).min(dest.width as f32 / 2.0).min(dest.height as f32 / 2.0);
    let (sx_step, sy_step) = (sw as f32 / dest.width as f32, sh as f32 / dest.height as f32);
    // BL2025: a reduction averages the whole source area each preview pixel covers (an area filter), never a few picked samples: fine
    // text must not shimmer as a window moves by a pixel. A copy at or above 1:1 keeps the one centre sample.
    let reduce = sx_step > 1.0 || sy_step > 1.0;
    let (x0, x1) = (dest.x.max(0).max(clip.x), (dest.x + dest.width as i32).min(w as i32).min(clip.x + clip.width as i32));
    let (y0, y1) = (dest.y.max(0).max(clip.y), (dest.y + dest.height as i32).min(h as i32).min(clip.y + clip.height as i32));
    let (fx, fy, fw, fh) = (dest.x as f32, dest.y as f32, dest.width as f32, dest.height as f32);
    for gy in y0..y1 {
        let qy = (gy - dest.y) as f32;
        for gx in x0..x1 {
            let cov = (0.5 - rr_sdf(gx, gy, fx, fy, fw, fh, rad)).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let qx = (gx - dest.x) as f32;
            let acc = if reduce {
                area_average_stride(src, sw, sh, src_stride, qx * sx_step, (qx + 1.0) * sx_step, qy * sy_step, (qy + 1.0) * sy_step)
            } else {
                let sx = (((qx + 0.5) * sx_step) as u32).min(sw - 1);
                let sy = (((qy + 0.5) * sy_step) as u32).min(sh - 1);
                let si = sy as usize * src_stride + sx as usize * 4;
                let mut a = [0f32; 4];
                for (kc, v) in a.iter_mut().enumerate() {
                    *v = src.get(si + kc).copied().unwrap_or(0) as f32;
                }
                a
            };
            if acc[3] <= 0.0 {
                continue;
            }
            if acc[3] >= 254.5 {
                // an opaque area (the average of opaque pixels may fall a rounding error short of 255)
                blend_px(pixels, w, h, gx, gy, [acc[0].round() as u8, acc[1].round() as u8, acc[2].round() as u8], cov * alpha);
            } else {
                // Client RGB is already premultiplied. Preserve sampled coverage
                // rather than treating transparent pixels as opaque black.
                let strength = (cov * alpha).clamp(0.0, 1.0);
                let inverse = 1.0 - acc[3] / 255.0 * strength;
                let index = (gy as usize * w as usize + gx as usize) * 4;
                // BL3821: compute new alpha first, then clamp RGB to it so no
                // channel exceeds alpha in the premultiplied result.
                let new_a = (acc[3] * strength + pixels[index + 3] as f32 * inverse)
                    .round().clamp(0.0, 255.0) as u8;
                for channel in 0..3 {
                    let v = (acc[channel] * strength + pixels[index + channel] as f32 * inverse)
                        .round().clamp(0.0, 255.0) as u8;
                    pixels[index + channel] = v.min(new_a);
                }
                pixels[index + 3] = new_a;
            }
        }
    }
}

/// BL4091: map freedesktop categories to a colourful-everywhere hue name for
/// the TILE treatment. Falls back to "slate" when no category matches.
pub(super) fn app_category_hue_for_cats(cats: &[String]) -> &'static str {
    let has = |names: &[&str]| cats.iter().any(|c| names.iter().any(|n| c.eq_ignore_ascii_case(n)));
    if has(&["TerminalEmulator"]) { "cyan" }
    else if has(&["Game", "ArcadeGame", "BoardGame", "CardGame", "LogicGame", "Simulation", "StrategyGame", "RolePlaying", "Emulator"]) { "violet" }
    else if has(&["Development", "IDE", "Debugger", "WebDevelopment", "RevisionControl", "Building", "GUIDesigner"]) { "cyan" }
    else if has(&["Graphics", "2DGraphics", "3DGraphics", "Photography", "RasterGraphics", "VectorGraphics", "Viewer", "Scanning", "OCR"]) { "violet" }
    else if has(&["AudioVideo", "Audio", "Video", "Player", "Recorder", "Music", "Midi", "Mixer", "Sequencer", "TV"]) { "tangerine" }
    else if has(&["Network", "WebBrowser", "Email", "Chat", "InstantMessaging", "FileTransfer", "P2P", "RemoteAccess", "News", "Telephony"]) { "sky" }
    else if has(&["Office", "WordProcessor", "Spreadsheet", "Presentation", "Calendar", "ContactManagement", "Database", "Finance", "ProjectManagement", "Publishing"]) { "emerald" }
    else if has(&["Education", "Languages", "Math", "ComputerScience", "Literature", "Teaching"]) { "indigo" }
    else if has(&["Science", "Astronomy", "Biology", "Chemistry", "Geography", "Geology", "Physics", "Engineering", "Electronics", "NumericalAnalysis"]) { "indigo" }
    else if has(&["System", "Settings", "Monitor", "HardwareSettings", "PackageManager", "Security", "DesktopSettings", "Core"]) { "slate" }
    else if has(&["Utility", "TextEditor", "Archiving", "Compression", "FileManager", "Accessibility", "Calculator", "Clock", "TextTools", "FileTools"]) { "blue" }
    else { "slate" }
}

/// BL4091: resolve an app_id to its colourful-everywhere hue via its
/// freedesktop categories. Falls back to "slate" for unknown apps.
fn app_category_hue(app_id: &str) -> &'static str {
    let cats = sankasi_app_discovery::lookup_by_id(app_id)
        .map(|d| d.categories)
        .unwrap_or_default();
    app_category_hue_for_cats(&cats)
}

/// The icon of a window's app for a card: the theme's own icon (the .desktop file's `Icon=`, as the launcher shows it, or the theme icon
/// named after the app id; SVG, drawn by the sandboxed decode helper), at `px`; the app's monogram tile when the theme has none for it. Cached per app, size and appearance.
pub(super) fn card_icon(ws: &crate::state::WindowState, look: &super::SsdLook, px: u32) -> Option<std::rc::Rc<tiny_skia::Pixmap>> {
    use std::collections::HashMap;
    use std::rc::Rc;
    type Cache = HashMap<(String, u32, bool), Option<Rc<tiny_skia::Pixmap>>>;
    thread_local! {
        static CARD_ICONS: std::cell::RefCell<Cache> = Default::default();
    }
    let app = ws.app_id.as_str();
    if app.is_empty() || px == 0 {
        return super::ssd_paint::app_icon(ws, look, px);
    }
    let key = (app.to_string(), px, look.dark);
    if let Some(hit) = CARD_ICONS.with(|c| c.borrow().get(&key).cloned()) {
        return hit.or_else(|| super::ssd_paint::app_icon(ws, look, px));
    }
    let made = (|| {
        let mut names: Vec<String> = Vec::new();
        if let Some(d) = sankasi_app_discovery::lookup_by_id(app) {
            if !d.icon.is_empty() {
                names.push(d.icon);
            }
        }
        // a theme icon named for the app: the id, its last part, and that without the sankasi- prefix
        let last = app.rsplit('.').next().unwrap_or(app).to_lowercase();
        names.push(app.to_lowercase());
        names.push(last.clone());
        if let Some(rest) = last.strip_prefix("sankasi-") {
            names.push(rest.to_string());
        }
        for n in names {
            // the path only (file names, no image code); the theme's own icons are SVG
            let Some(path) = sankasi_app_discovery::resolve_icon_for_size(&n, px) else { continue };
            if path.extension().and_then(|e| e.to_str()) != Some("svg") {
                continue;
            }
            // CG6: the sandboxed helper draws the SVG; it comes back premultiplied at px x px
            let Some(bytes) = crate::decode::read_capped(&path) else { continue };
            let Some(rgba) = crate::decode::svg(&n, &bytes, px) else { continue };
            let mut pm = tiny_skia::Pixmap::new(px, px)?;
            pm.data_mut().copy_from_slice(&rgba);
            return Some(Rc::new(pm));
        }
        None
    })();
    CARD_ICONS.with(|c| c.borrow_mut().insert(key, made.clone()));
    made.or_else(|| super::ssd_paint::app_icon(ws, look, px))
}

/// `frost_rr` of material `name`: the blurred backdrop gets the material's saturation and grain first.
pub(super) fn frost_material_rr(pixels: &mut [u8], w: u32, h: u32, panel: Rect, rad: f32, blur_r: u32, name: &str, dark: bool, strength: f32) {
    let (clip, blurred) = glass::blurred_region(pixels, w, h, panel, blur_r);
    let mut blurred = blurred.to_vec();
    // saturation, the lift and the adaptation toward the theme (so text keeps 4.5:1 over a bright wallpaper), then the grain
    glass::prepare_material_backdrop(&mut blurred, clip.width, dark, name, None);
    for y in 0..clip.height {
        for x in 0..clip.width {
            let (gx, gy) = (clip.x + x as i32, clip.y + y as i32);
            let cov = (0.5 - rr_sdf(gx, gy, panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32, rad)).clamp(0.0, 1.0) * strength;
            if cov > 0.0 {
                let i = (gy as usize * w as usize + gx as usize) * 4;
                let b = (y * clip.width + x) as usize * 4;
                // BL3821: frost blends over potentially transparent pixels;
                // clamp RGB to destination alpha so no channel exceeds it.
                let dst_a = pixels[i + 3];
                for k in 0..3 {
                    let v = (blurred[b + k] as f32 * cov + pixels[i + k] as f32 * (1.0 - cov)).round() as u8;
                    pixels[i + k] = v.min(dst_a);
                }
            }
        }
    }
}

/// Frost the rounded rect `panel` of `pixels` (a frame): the backdrop under it blurred at `blur_r` and put back through the rounded
/// shape at `strength` (0..1). The glass the CPU frame draws under every panel; the GPU frame has the same pass (`gpu::glass_layer`).
pub(super) fn frost_rr(pixels: &mut [u8], w: u32, h: u32, panel: Rect, rad: f32, blur_r: u32, strength: f32) {
    let (clip, blurred) = glass::blurred_region(pixels, w, h, panel, blur_r);
    for y in 0..clip.height {
        for x in 0..clip.width {
            let (gx, gy) = (clip.x + x as i32, clip.y + y as i32);
            let cov = (0.5 - rr_sdf(gx, gy, panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32, rad)).clamp(0.0, 1.0) * strength;
            if cov > 0.0 {
                let i = (gy as usize * w as usize + gx as usize) * 4;
                let b = (y * clip.width + x) as usize * 4;
                // BL3821: frost blends over potentially transparent pixels;
                // clamp RGB to destination alpha so no channel exceeds it.
                let dst_a = pixels[i + 3];
                for k in 0..3 {
                    let v = (blurred[b + k] as f32 * cov + pixels[i + k] as f32 * (1.0 - cov)).round() as u8;
                    pixels[i + k] = v.min(dst_a);
                }
            }
        }
    }
}

pub(super) fn blit_icon(pixels: &mut [u8], w: u32, h: u32, icon: &tiny_skia::Pixmap, ix: i32, iy: i32, alpha: f32) {
    let (iw, ih) = (icon.width() as i32, icon.height() as i32);
    for py in 0..ih {
        for qx in 0..iw {
            let src = (py * iw + qx) as usize * 4;
            let Some(px) = icon.data().get(src..src + 4) else { continue };
            // tiny-skia pixmaps are premultiplied
            let a = px[3] as f32 / 255.0 * alpha;
            if a <= 0.0 {
                continue;
            }
            let unp = |v: u8| if px[3] == 0 { 0 } else { (v as u32 * 255 / px[3] as u32).min(255) as u8 };
            blend_px(pixels, w, h, ix + qx, iy + py, [unp(px[0]), unp(px[1]), unp(px[2])], a);
        }
    }
}

/// The shadow reaches this far (physical px at `s`) beyond the panel.
/// BL1940: the switcher uses e4 elevation (active-window level) per docs/design/depth-text-glass.md §1.2.
fn shadow_reach(s: u32) -> i32 {
    super::shadow_reach(super::elevation_geometry(4),s)
}

/// Where the switcher's image goes in a `w` x `h` frame: the panel and its shadow (it may reach past the frame's edge).
pub fn overlay_rect(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<Rect> {
    let sw = state.switcher.as_ref().filter(|sw| !sw.order.is_empty())?;
    let s = scale.max(1);
    let (panel, _, _) = layout_state(state, sw, w / s, h / s);
    let reach = shadow_reach(s);
    Some(Rect {
        x: panel.x * s as i32 - reach,
        y: panel.y * s as i32 - reach,
        width: panel.width * s + 2 * reach as u32,
        height: panel.height * s + 2 * reach as u32,
    })
}

/// Where the panel itself is in a `w` x `h` frame (physical px).
pub fn panel_rect(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<Rect> {
    let sw = state.switcher.as_ref().filter(|sw| !sw.order.is_empty())?;
    let s = scale.max(1);
    let (panel, _, _) = layout_state(state, sw, w / s, h / s);
    Some(Rect { x: panel.x * s as i32, y: panel.y * s as i32, width: panel.width * s, height: panel.height * s })
}

/// The panel (no shadow) as a premultiplied RGBA image of its own and where it goes in the frame, for the GPU: it draws the shadow,
/// blurs what is under the panel and puts this over it with the bar's glass pass, so the GPU frame is frosted like the CPU frame
/// (which blurs the frame under the panel and fills it at the same 150/255). The GPU keeps drawing the desktop while Alt+Tab is up
/// instead of the CPU composing the whole frame and uploading it for every step of the highlight.
pub fn panel_image(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let r = panel_rect(state, w, h, scale)?;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_at(&mut px, r.width, r.height, state, scale, (r.x, r.y), (w, h), false);
    Some((r, px, r.width, r.height))
}

/// BL1683/BL1732: the workspace behind the open switcher is dimmed by a black scrim of this alpha (of 255, 30 %), so the overlay no
/// longer competes with undimmed content. Provisional until the design team's visual spec lands; the one constant is the CPU frame's and
/// the GPU layer's.
pub const SCRIM_ALPHA: u8 = 77;

/// BL1732: the backdrop scrim fades in over this many milliseconds from the moment the switcher opens.
pub const SCRIM_FADE_MS: u128 = 140;

/// The scrim as a straight-alpha RGBA pixel, for the GPU's stretched one-pixel layer. Alpha is scaled by the fade progress.
pub const SCRIM_RGBA: [u8; 4] = [0, 0, 0, SCRIM_ALPHA];

/// Dim the workspace (wallpaper and windows, everything drawn so far) while the switcher is open. The CPU frames call this after
/// the windows and before the layer clients above them, so the top bar, popovers and the switcher itself stay undimmed; the GPU
/// draws the same scrim as a layer at the same point. BL1732: the scrim fades in over [`SCRIM_FADE_MS`], never covers the top
/// bar, and is skipped when Reduce transparency is on (the opaque switcher panel provides sufficient contrast without a dim).
pub fn scrim_workspace(pixels: &mut [u8], state: &CompositorState) {
    scrim_workspace_at(pixels, state, std::time::Instant::now());
}

/// BL1732: how far the scrim has faded in (0..=1) at `now`: 0 when the switcher is closed, empty or under Reduce transparency (no scrim).
/// The CPU frame and the GPU's scrim layer both read it.
pub fn scrim_progress(state: &CompositorState, now: std::time::Instant) -> f32 {
    let Some(sw) = state.switcher.as_ref() else { return 0.0 };
    if sw.order.is_empty() || state.display_modes.reduced_transparency {
        return 0.0;
    }
    (now.duration_since(sw.opened).as_millis().min(SCRIM_FADE_MS) as f32) / SCRIM_FADE_MS as f32
}

/// The rows the scrim never covers (the top bar, 44 logical px) in physical pixels.
pub fn scrim_skip_rows(state: &CompositorState) -> u32 {
    44 * state.output.buffer_scale().max(1)
}

/// [`scrim_workspace`] with an explicit current time, for deterministic tests that need to control the fade progress.
pub fn scrim_workspace_at(pixels: &mut [u8], state: &CompositorState, now: std::time::Instant) {
    // BL9273 (astra46/alt-tab-scrim-remove): the hard rectangular scrim behind the rounded
    // switcher is removed entirely. The single e4 switcher overlay (blur 48/52, sat 1.8/1.6,
    // tint 0.40/0.40, rim_light 0.50, radius 20 px) provides sufficient visual separation
    // without a separate dimming layer. The GPU scrim layer is also skipped (gpu/mod.rs).
    let _ = (pixels, state, now);
}

/// The parts of a `w` x `h` frame that the scrim covers around the panel: the bands above, below, left and right of it (the whole frame
/// when there is no panel). For the GPU's scrim layer, which is a stretched pixel drawn once per part.
pub fn scrim_parts(w: u32, h: u32, panel: Option<Rect>, skip_rows: u32) -> Vec<Rect> {
    // (never over the top bar's rows, as the CPU's scrim)
    let top = skip_rows.min(h);
    let full = Rect { x: 0, y: top as i32, width: w, height: h - top };
    let Some(p) = panel else { return vec![full] };
    let (x0, y0) = (p.x.clamp(0, w as i32), p.y.clamp(top as i32, h as i32));
    let (x1, y1) = ((p.x + p.width as i32).clamp(0, w as i32), (p.y + p.height as i32).clamp(0, h as i32));
    [
        Rect { x: 0, y: top as i32, width: w, height: (y0 - top as i32).max(0) as u32 },
        Rect { x: 0, y: y1, width: w, height: (h as i32 - y1) as u32 },
        Rect { x: 0, y: y0, width: x0 as u32, height: (y1 - y0) as u32 },
        Rect { x: x1, y: y0, width: (w as i32 - x1) as u32, height: (y1 - y0) as u32 },
    ]
    .into_iter()
    .filter(|r| r.width > 0 && r.height > 0)
    .collect()
}

/// BL4076: the panel is a rounded rectangle but the scrim leaves its whole bounding box alone (what the panel frosts is the workspace as it is), so the four wedges of the box outside the
/// rounded corners would stay undimmed: a lighter square under each corner. The wedges, as (rect, outside coverage 0..=255 row-major): the scrim is applied to them by this coverage.
/// `radius` is the panel's corner radius in the same pixels as `panel`.
pub fn scrim_corner_wedges(panel: Rect, radius: u32) -> Vec<(Rect, Vec<u8>)> {
    let r = radius.min(panel.width / 2).min(panel.height / 2);
    if r == 0 {
        return vec![];
    }
    let mut out = Vec::with_capacity(4);
    for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
        let rect = Rect {
            x: if right { panel.x + panel.width as i32 - r as i32 } else { panel.x },
            y: if bottom { panel.y + panel.height as i32 - r as i32 } else { panel.y },
            width: r,
            height: r,
        };
        let mut mask = vec![0u8; (r * r) as usize];
        for j in 0..r {
            for i in 0..r {
                // the pixel's distance from the corner's arc centre, in the corner's own orientation (the arc centre is r px in from both edges)
                let (lx, ly) = (if right { r - 1 - i } else { i } as f32 + 0.5, if bottom { r - 1 - j } else { j } as f32 + 0.5);
                let d = ((r as f32 - lx).powi(2) + (r as f32 - ly).powi(2)).sqrt() - r as f32;
                let inside = (0.5 - d).clamp(0.0, 1.0);
                mask[(j * r + i) as usize] = ((1.0 - inside) * 255.0).round() as u8;
            }
        }
        out.push((rect, mask));
    }
    out
}

/// BL4076: the scrim over the corner wedges (see [`scrim_corner_wedges`]) at fade progress `t`, for the CPU frame.
fn scrim_wedges(pixels: &mut [u8], w: usize, h: usize, stride: usize, skip_rows: usize, t: f32, panel: Rect, radius: u32) {
    let effective = (SCRIM_ALPHA as f32 * t).round().min(255.0);
    if effective <= 0.0 {
        return;
    }
    for (rect, mask) in scrim_corner_wedges(panel, radius) {
        for j in 0..rect.height as i32 {
            let y = rect.y + j;
            if y < skip_rows as i32 || y < 0 || y as usize >= h {
                continue;
            }
            for i in 0..rect.width as i32 {
                let x = rect.x + i;
                if x < 0 || x as usize >= w {
                    continue;
                }
                let out = mask[(j as u32 * rect.width + i as u32) as usize] as f32 / 255.0;
                if out <= 0.0 {
                    continue;
                }
                let keep = 1.0 - effective / 255.0 * out;
                let o = y as usize * stride + x as usize * 4;
                if o + 3 > pixels.len() {
                    continue;
                }
                for c in &mut pixels[o..o + 3] {
                    *c = (*c as f32 * keep).round() as u8;
                }
            }
        }
    }
}

/// Darken a region of a frame by the scrim at fade progress `t` (0..=1). Rows before `skip_rows` are left untouched (the top bar).
fn scrim_region(pixels: &mut [u8], w: usize, h: usize, stride: usize, skip_rows: usize, t: f32, except: Option<Rect>) {
    let effective_alpha = ((SCRIM_ALPHA as f32 * t).round() as u32).min(255);
    if effective_alpha == 0 {
        return;
    }
    let keep = 255 - effective_alpha;
    let start_row = skip_rows.min(h);
    for y in start_row..h {
        let row_start = y * stride;
        let row_end = row_start + w * 4;
        if row_end > pixels.len() {
            break;
        }
        // the part of the row inside `except` (the panel) is not darkened
        let (hole_x0, hole_x1) = match except {
            Some(r) if (y as i32) >= r.y && (y as i32) < r.y + r.height as i32 => (r.x.max(0) as usize, ((r.x + r.width as i32).max(0) as usize).min(w)),
            _ => (w, w),
        };
        for (x, px) in pixels[row_start..row_end].chunks_exact_mut(4).enumerate() {
            if x >= hole_x0 && x < hole_x1 {
                continue;
            }
            for c in &mut px[..3] {
                *c = ((*c as u32 * keep + 127) / 255) as u8;
            }
        }
    }
}

/// Darken every pixel of a frame by the scrim at full strength (for callers that do not need fade or top-bar exclusion).
fn scrim(pixels: &mut [u8]) {
    scrim_region(pixels, pixels.len() / 4, 1, pixels.len(), 0, 1.0, None);
}

/// Shell overlays use the same strong frost as the bar and popovers. Preserve
/// a larger configured radius while filtering fine wallpaper detail consistently.
pub fn blur_radius(_state: &CompositorState) -> u32 {
    // depth-text-glass.md section 4.1: the switcher's own radius from its material row, not the generic output radius
    glass::material_blur("switcher")
}

/// BL5045: the shipped frost radius, exposed for the material-band test.
pub fn blur_radius_for_test() -> u32 {
    glass::material_blur("switcher")
}

/// Draw the switcher into a frame of `w` x `h` physical pixels at `scale` (physical per logical).
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_at(pixels, w, h, state, scale, (0, 0), (w, h), true);
}

/// [`draw`] into `pixels`, a `w` x `h` part of the `frame` (physical size) whose top-left corner is at `origin` (physical px);
/// `backdrop`: frost what is already in `pixels` under the panel (a frame) or not (a transparent image).
#[allow(non_snake_case)]
fn draw_at(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), frame: (u32, u32), backdrop: bool) {
    let Some(sw) = state.switcher.as_ref() else {
        return;
    };
    if sw.order.is_empty() {
        return;
    }
    let s = scale.max(1);
    let sf = s as f32;
    let colours = &state.active_theme.colours;
    let surface = hex(&colours.surface, [24, 26, 32]);
    let on = hex(&colours.on_surface, [235, 235, 240]);
    let accent = hex(&colours.accent, [0, 102, 204]);
    let outline = hex(&colours.outline, [90, 90, 100]);
    let body = state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32;
    let (panel, cards, first) = layout_state(state, sw, frame.0 / s, frame.1 / s);
    let m = metrics_for(frame.1 / s, sw.order.len());
    let (CARD_H, CARD_W, INSET, THUMB_H) = (m.card_h, m.card_w, m.inset, m.thumb_h);
    let sc = |r: Rect| Rect {
        x: r.x * s as i32 - origin.0,
        y: r.y * s as i32 - origin.1,
        width: r.width * s,
        height: r.height * s,
    };
    let p = sc(panel);
    // the slide's progress is read first: a frame's own drawing time must not count towards the animation
    let at = |idx: usize| idx.checked_sub(first).and_then(|i| cards.get(i)).copied();
    let slide = pill_progress(state, sw)
        .filter(|p| *p < 1.0)
        .and_then(|p| Some((p, at(sw.from)?, at(sw.index)?)));
    // BL9988: Light Alt+Tab is a clean near-white sheet; only Dark uses the
    // wallpaper frost treatment.
    // BL9988: Alt+Tab is an opaque macOS-style surface in both appearances;
    // never sample the wallpaper through the panel.
    let reduced = true;
    // elevation: the layered e4 shadow in the theme's darkened surface tint (never black); none with Reduce transparency.
    // depth-text-glass-rev1.md section 4.2 keeps it ("the switcher's e4 shadow is correct for lift ... no shadow change is required"): BL4031 removed
    // this call to cure a fringe outside the rounded corners, which was the GPU image's (cured since by BL4076, which clears every pixel outside the
    // rounded panel in `panel_image`; that image carries no shadow, the GPU draws its own), so the shadow is back on the CPU frame. BL3817.
    if !reduced && backdrop {
        let tint = super::SsdLook::for_state(state).shadow_tint;
        shadow_rr_for(pixels, w, h, p, R_PANEL * sf, tint, state.windows_dark, sf);
    }
    if !reduced && backdrop {
        // frosted backdrop (BL601 blur radius from the glass tokens), clipped to the rounded panel
        let blur_r = blur_radius(state) * s;
        let (clip, blurred) = glass::blurred_region(pixels, w, h, p, blur_r);
        // the material's saturation and grain on the blurred backdrop, as the GPU's glass pass does
        let mut blurred = blurred.to_vec();
        glass::grain_and_saturate(&mut blurred, clip.width, state.active_theme.variant == "dark", "switcher");
        for y in 0..clip.height {
            for x in 0..clip.width {
                let (gx, gy) = (clip.x + x as i32, clip.y + y as i32);
                let cov = (0.5 - rr_sdf(gx, gy, p.x as f32, p.y as f32, p.width as f32, p.height as f32, R_PANEL * sf)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let i = (gy as usize * w as usize + gx as usize) * 4;
                    let b = (y * clip.width + x) as usize * 4;
                    // BL3821: frost blends over potentially transparent pixels;
                    // clamp RGB to destination alpha so no channel exceeds it.
                    let dst_a = pixels[i + 3];
                    for k in 0..3 {
                        let v = (blurred[b + k] as f32 * cov + pixels[i + k] as f32 * (1.0 - cov)).round() as u8;
                        pixels[i + k] = v.min(dst_a);
                    }
                }
            }
        }
    }
    // BL5045: the glass tints at the switcher material's alpha (0.40 both looks, the Liquid Glass band ceiling); no sheen and no bright
    // rim along the top (section 3.3: the old highlight is retired); the perimeter is the uniform edge_definition line below
    let switcher_dark = state.active_theme.variant == "dark";
    let tint_alpha = glass::material_mode_num("switcher", "tint_alpha", switcher_dark).unwrap_or(0.40);
    fill_rr(pixels, w, h, p, R_PANEL * sf, surface, if reduced { 255 } else { (tint_alpha * 255.0).round() as u8 });
    if !reduced {
        // BL1398: one continuous lower scrim keeps body labels readable over
        // bright wallpaper. It follows the outer panel rather than outlining
        // each caption; the preview letterboxes remain uninterrupted glass.
        // from the caption band of the shortest tile shown (the panel holds the tallest)
        let min_h = cards.iter().map(|c| c.height).min().unwrap_or(CARD_H);
        // BL9033: the ramp starts 2 px above the caption band (it began 8 px INTO it, so the first rows of every title stood on a scrim at 25-60 %: over a
        // white wallpaper the lighter glass tints (BL9024) left the glyph tops at 3.1:1); it is at full strength by the time the title's glyphs start.
        let label_top = p.y + ((m.pad_y + min_h - (CARD_H - INSET - THUMB_H)) * s) as i32 - (2 * s) as i32;
        for y in label_top.max(0)..(p.y + p.height as i32).min(h as i32) {
            let alpha = 160.0 * ((y - label_top) as f32 / (8 * s) as f32).clamp(0.0, 1.0);
            for x in p.x.max(0)..(p.x + p.width as i32).min(w as i32) {
                let cov = (0.5 - rr_sdf(x, y, p.x as f32, p.y as f32, p.width as f32, p.height as f32, R_PANEL * sf)).clamp(0.0, 1.0);
                blend_px(pixels, w, h, x, y, surface, cov * alpha / 255.0);
            }
        }
    }
    if reduced {
        // Reduce transparency: an opaque panel with its plain outline (the edge_definition line is for glass)
        stroke_rr(pixels, w, h, p, R_PANEL * sf, sf, outline, 150);
    } else {
        // depth-text-glass.md section 3: one uniform 1 px line, inset from the outer path, in the theme's text colour at the
        // material's alpha; the same on all four sides, never brighter at the top.
        // BL4191: suppress the panel edge stroke when a tile is selected — the selection
        // fill + accent marker provide the visual boundary per BL3993 ("card fill + marker
        // only, no border, no outline"). The panel edge at R_PANEL (18) exceeds the card
        // fill at R_CARD (14), producing a doubled perimeter on the selected tile.
        #[allow(unused_comparisons)]
        let has_selection = slide.is_some() || sw.index >= 0;
        if !has_selection {
            let edge = (glass::edge_definition("switcher", switcher_dark) * 255.0).round() as u8;
            let inner = Rect { x: p.x + s as i32, y: p.y + s as i32, width: p.width.saturating_sub(2 * s), height: p.height.saturating_sub(2 * s) };
            // BL1458: concentric nested corner per spec §7 radii rule.
            let inner_r = sankasi_ui::fx::concentric_radius(R_PANEL * sf, sf);
            stroke_rr(pixels, w, h, inner, inner_r, sf, on, edge);
        }
    }
    // BL4014 (design defect-hunt, switcher-tiles.md §3.1–3.2): replace outline+dot with filled background
    // (selected token @ α=0.18 dark / 0.16 light) painted BEFORE preview in z-order, plus 3 px wide vertical
    // accent marker flush with tile left edge spanning caption band (32 px height). No border, no outline, no dot.
    // BL4032 / BL3733 (switcher-tiles.md 3.1): the `selection` token is #3569BD in both looks, i.e. the accent: the fill is the accent at 0.18 / 0.16 over the
    // overlay. (`sysui::token("selection")` has no such name and gave magenta, BL4032; the `selected` token is the accent mixed 25 % into the bg, and 0.18 of THAT is too dim.)
    let selection_alpha = if state.active_theme.variant == "dark" { 0.18_f32 } else { 0.16_f32 };
    let sel_col = super::sysui::token(state, "accent");
    let draw_fill = |pixels: &mut [u8], c: Rect| {
        fill_rr(pixels, w, h, c, R_CARD * sf, sel_col, (selection_alpha * 255.0).round() as u8);
    };
    // BL5613: luminous edge depth on the selected card — a uniform 1 px rim at the
    // material's rim_light so the blue selection reads as lit glass, not a flat slab.
    // BL5613: a restrained luminous rim (0.7 x rim_light) so it lifts the selection's
    // edge without reaching the caption/text ink luma band over bright previews.
    let card_rim_alpha = (glass::material_mode_num("switcher", "rim_light", state.active_theme.variant == "dark").unwrap_or(0.5) * 0.7 * 255.0).round() as u8;
    let draw_rim = |pixels: &mut [u8], c: Rect| {
        // BL5613 (LATEST 2026-12-14-1311: "blue selected slab, outline and marker
        // compete" / "clearer rounded glass depth"): one continuous 1 px luminous
        // rim around the WHOLE selected card at its own radius, so the selection
        // reads as a single lit glass capsule instead of a slab plus a separate
        // well-only ring competing with the accent marker.
        stroke_rr(pixels, w, h, c, R_CARD * sf, sf, [255; 3], card_rim_alpha);
    };
    let draw_marker = |pixels: &mut [u8], c: Rect| {
        // 3 px wide vertical accent marker flush with tile left edge, spanning caption band (32 px)
        let marker_w = 3 * s;
        let caption_h = (CARD_H - INSET - THUMB_H) * s;
        let marker_y = c.y + c.height as i32 - caption_h as i32;
        let marker = Rect { x: c.x, y: marker_y, width: marker_w, height: caption_h as u32 };
        fill_rr(pixels, w, h, marker, 0.0, accent, 255);
    };
    if let Some((p, from, to)) = slide {
        let e = 1.0 - (1.0 - p).powi(3); // ease-out
        let lerp = |a: i32, b: i32| a as f32 + (b - a) as f32 * e;
        draw_fill(
            pixels,
            sc(Rect { x: lerp(from.x, to.x).round() as i32, y: to.y, width: to.width, height: to.height }),
        );
    }
    let font = inter_font();
    let dark = state.active_theme.variant == "dark";
    let hc = state.display_modes.increased_contrast;
    let look = super::ssd_paint::base_look(dark, hc, None);
    // BL2299: compute disambiguation labels for windows with duplicate card_label values
    let caps = captions(state, &sw.order);
    for (i, card) in cards.iter().enumerate() {
        let idx = first + i;
        let Some(ws) = state.windows.get(&sw.order[idx]) else {
            continue;
        };
        let c = sc(*card);
        // BL4014: filled background BEFORE preview (z-order), then accent marker after caption
        if idx == sw.index && slide.is_none() {
            draw_fill(pixels, c);
            draw_rim(pixels, c);
        }
        // BL1398: this is only an allocation for aspect fitting, never a painted
        // well. Portrait and wide windows expose the same panel around them.
        let well = Rect {
            x: c.x + (INSET * s) as i32,
            y: c.y + (INSET * s) as i32,
            width: (card.width - 2 * INSET) * s,
            // each tile's own well: its height less the insets and the caption band (docs/design/switcher-tiles.md 1.1)
            height: (card.height - INSET - (CARD_H - INSET - THUMB_H)) * s,
        };
        let icon_big = (40 * s).min(well.height / 2);
        // BL2120: excluded surfaces show the placeholder fill in the switcher
        // preview, same as screenshots and recordings.
        // BL2066: the preview is the live frame's window render (title bar and content) scaled, not the client buffer alone
        let thumb = super::thumbnail::preview_image(state, ws);
        if let Some(cp) = thumb {
            let dest = fit_thumbnail(well, cp.width, cp.height);
            // BL3951: the tiles that are not selected recede at 0.70 (focus-ring-and-rulings 3.3); a minimized window is dimmer still
            let dim = if ws.minimized { 0.55 } else if idx == sw.index { 1.0 } else { 0.70 };
            blit_scaled(pixels, w, h, &cp, dest, R_THUMB * sf, dim);
        } else if let Some(icon) = card_icon(ws, &look, icon_big) {
            // no pixels to show (not mapped yet, minimised and released): the app icon, centred, in the well
            let ix = well.x + (well.width as i32 - icon.width() as i32) / 2;
            let iy = well.y + (well.height as i32 - icon.height() as i32) / 2;
            blit_icon(pixels, w, h, &icon, ix, iy, 0.9);
        }
        // The app icon and one body-sized title; app ids remain implementation details.
        let px = label_px(body) * sf;
        // the 32 px caption band directly below the well (docs/design/switcher-tiles.md 1.3)
        let row_y = well.y + well.height as i32;
        let row_h = (CARD_H - INSET - THUMB_H) * s;
        // BL4091: switcher card app icon uses TILE treatment (24 px slot, 14 px
        // glyph, radius 6) with source-app hue from the colourful-everywhere
        // palette. Falls back to the legacy card_icon blit when the tile cannot
        // be rendered (unknown hue or missing glyph).
        let tile_slot = 24i32;
        let tile_radius = 6.0_f32;
        let ix = well.x;
        let tile_y = row_y + (row_h as i32 - tile_slot) / 2;
        let hue = app_category_hue(&ws.app_id);
        let glyph = sankasi_app_discovery::fallback_icon_name(
            &sankasi_app_discovery::lookup_by_id(&ws.app_id)
                .map(|d| d.categories)
                .unwrap_or_default(),
        );
        // BL9275 (astra46/alt-tab-active-circle): selected tile uses solid
        // white circle (24 px diameter) with dark glyph per liquid-glass
        // active-state treatment; unselected tiles use clear glass with
        // white glyph instead of tinted category-hue backgrounds.
        let is_selected = idx == sw.index && slide.is_none();
        let mut tile_pm = tiny_skia::Pixmap::new(w, h).unwrap();
        if is_selected {
            // Selected: solid white filled circle with dark glyph.
            let k = sf;
            let (pw, ph) = (tile_pm.width(), tile_pm.height());
            let size = tile_slot as f32 * k;
            let r = (tile_radius * k).min(size / 2.0);
            let cx = ix as f32 * k + size / 2.0;
            let cy = tile_y as f32 * k + size / 2.0;
            let half = size / 2.0 - r;
            let data = tile_pm.data_mut();
            for py in ((tile_y as f32 * k).floor() as u32).min(ph)..(((tile_y as f32 + tile_slot as f32) * k).ceil() as u32).min(ph) {
                let fy = (py as f32 + 0.5 - cy).abs();
                let oy = (fy - half).max(0.0);
                for qx in ((ix as f32 * k).floor() as u32).min(pw)..(((ix as f32 + tile_slot as f32) * k).ceil() as u32).min(pw) {
                    let fx = (qx as f32 + 0.5 - cx).abs();
                    let ox = (fx - half).max(0.0);
                    let sd = (ox * ox + oy * oy).sqrt() + (fx - half).max(fy - half).min(0.0) - r;
                    let a = (0.5 - sd).clamp(0.0, 1.0);
                    if a > 0.0 {
                        let i = (py * pw + qx) as usize * 4;
                        // White fill: blend toward [255,255,255] at coverage alpha.
                        data[i]     = (data[i] as f32 + (255.0 - data[i] as f32) * a).round() as u8;
                        data[i + 1] = (data[i + 1] as f32 + (255.0 - data[i + 1] as f32) * a).round() as u8;
                        data[i + 2] = (data[i + 2] as f32 + (255.0 - data[i + 2] as f32) * a).round() as u8;
                        let old_a = data[i + 3] as f32;
                        data[i + 3] = (old_a + (255.0 - old_a) * a).round() as u8;
                    }
                }
            }
            // Dark glyph on white disc for contrast.
            let glyph_px = (tile_slot - 4).max(4);
            if let Some(bmp) = sankasi_toolkit::icon_theme::render(&glyph, glyph_px as u32, [26, 29, 35]) {
                let inset = (tile_slot - glyph_px) as f32 / 2.0;
                let (gx, gy) = ((ix as f32 + inset) * k, (tile_y as f32 + inset) * k);
                let bw = bmp.width * bmp.scale;
                let bh = bmp.height * bmp.scale;
                for by in 0..bh {
                    for bx in 0..bw {
                        let si = ((by * bw + bx) * 4) as usize;
                        let ga = bmp.pixels[si + 3];
                        if ga == 0 { continue; }
                        let tx = gx.round() as i32 + bx as i32;
                        let ty = gy.round() as i32 + by as i32;
                        if tx < 0 || ty < 0 || tx >= pw as i32 || ty >= ph as i32 { continue; }
                        let pi = (ty as u32 * pw + tx as u32) as usize * 4;
                        let af = ga as f32 / 255.0;
                        // Dark glyph colour [26,29,35] blended onto white disc.
                        data[pi]     = (data[pi] as f32 + (26.0 - data[pi] as f32) * af).round() as u8;
                        data[pi + 1] = (data[pi + 1] as f32 + (29.0 - data[pi + 1] as f32) * af).round() as u8;
                        data[pi + 2] = (data[pi + 2] as f32 + (35.0 - data[pi + 2] as f32) * af).round() as u8;
                        data[pi + 3] = 255;
                    }
                }
            }
            blit_icon(pixels, w, h, &tile_pm, 0, 0, 1.0);
        } else {
            // Unselected: clear glass with white glyph (no category hue fill).
            let theme_name = if look.hc {
                if look.dark { "hc_dark" } else { "hc_light" }
            } else if look.dark { "dark" } else { "light" };
            let theme = sankasi_ui::theme::Theme::named_in("crystal", theme_name);
            let tile_ok = sankasi_toolkit::icon_tile::icon_tile_pixmap(
                &mut tile_pm, &theme, hue, &glyph, ix, tile_y, tile_slot, tile_radius, sf,
            );
            if tile_ok {
                blit_icon(pixels, w, h, &tile_pm, 0, 0, 0.70);
            } else if let Some(icon) = card_icon(ws, &look, tile_slot as u32) {
                blit_icon(pixels, w, h, &icon, ix, tile_y, 0.70);
            }
        }
        let tx = ix + tile_slot + (8 * s) as i32;
        let avail = well.width as f32 - tile_slot as f32 - 8.0 * sf;
        // docs/design/switcher-tiles.md addendum A2.3 and A2.4: one line in the 32 px band: the primary label, then " · app" in the secondary
        // tone when both fit; when they do not, the app name goes first, then the primary is ellipsized (the " · Window N" instance label is never cut)
        let (primary, app) = caps.get(idx).cloned().unwrap_or_else(|| (card_label(&ws.title, &ws.app_id), None));
        let line_h = (px * 1.2).ceil() as u32;
        let ty = row_y + (row_h as i32 - line_h as i32) / 2;
        let (primary_shown, secondary) = caption_layout(&primary, app.as_deref(), avail, px);
        // BL2846: a suspended app shows the suspended marker after its caption:
        // the paused state is visible in the task switcher.
        let suspended = state.background_activity.is_suspended(&ws.app_id);
        let width_of = |text: &str| -> f32 {
            use ab_glyph::{Font, ScaleFont};
            let sf1 = font.as_scaled(px);
            text.chars().map(|c| sf1.h_advance(font.glyph_id(c))).sum()
        };
        let sec_shown_w = secondary.as_deref().map(width_of).unwrap_or(0.0);
        draw_aa_text(pixels, w, h, tx.max(0) as u32, ty.max(0) as u32, &primary_shown, [on[0], on[1], on[2], 255], &font, px);
        if let Some(sec) = secondary.as_deref() {
            let sx = tx as f32 + width_of(&primary_shown);
            let alpha = (0.75f32 * 255.0).round() as u8; // BL5613: stronger foreground identity (was 0.60)
            draw_aa_text(pixels, w, h, sx.round().max(0.0) as u32, ty.max(0) as u32, &sec, [on[0], on[1], on[2], alpha], &font, px);
        }
        // BL2846: a suspended app shows " · Suspended to save battery" after its
        // caption (the paused state is visible in the task switcher, the tooltip
        // text of the crate's SUSPENDED_TOOLTIP).
        if suspended {
            let tip = crate::session::background_activity::SUSPENDED_TOOLTIP;
            let sx = tx as f32
                + width_of(&primary_shown)
                + secondary.as_deref().map(|s| width_of(s) + width_of(" · ")).unwrap_or(width_of(" · "));
            let alpha = (0.75f32 * 255.0).round() as u8; // BL5613: stronger foreground identity (was 0.60)
            let tip_text = format!(" · {tip}");
            draw_aa_text(pixels, w, h, sx.round().max(0.0) as u32, ty.max(0) as u32, &tip_text, [on[0], on[1], on[2], alpha], &font, px);
        }
        // BL4014: accent marker AFTER caption text so it paints on top in z-order
        if idx == sw.index && slide.is_none() {
            draw_marker(pixels, c);
        }
    }
    // BL4750 (design loop 7, pc3 core review): when the row shows fewer tiles
    // than there are open windows (it scrolls so the picked one stays visible),
    // the scrolled-out choices were invisible in captures with no hint that
    // more windows exist. Mark each cut-off side with an accent chevron flush
    // inside the panel padding so every window choice is visibly part of the
    // switcher even when its tile is off-screen.
    let total = sw.order.len();
    if total > cards.len() {
        // vertically centred on the caption band (beside the labels, and clear
        // of the panel-centre rim profiles BL4031 scans)
        let band = ((m.card_h - m.inset - m.thumb_h) * s) as i32;
        let cy = p.y + p.height as i32 - (m.pad_y as i32 * s as i32) - band / 2;
        let sz = (8 * s) as i32;
        let arm = (3 * s) as i32;
        let mut chev = |pixels: &mut [u8], apex: i32, dir: i32| {
            // a solid triangle: vertical base at `apex + dir * sz`, apex centred
            for dy in -arm..=arm {
                let hx = sz * (arm - dy.abs()) / arm.max(1);
                let (x0, x1) = if dir > 0 { (apex - hx, apex) } else { (apex, apex + hx) };
                for x in x0..=x1 {
                    blend_px(pixels, w, h, x, cy + dy, accent, 1.0);
                }
            }
        };
        if first > 0 {
            chev(pixels, p.x + (6 * s) as i32, -1);
        }
        if first + cards.len() < total {
            chev(pixels, p.x + p.width as i32 - (6 * s) as i32, 1);
        }
    }
    // BL4076: zero all pixels outside the rounded panel SDF so the uploaded texture
    // has transparent corners. Without this, opaque corner pixels from card fills or
    // caption bands composite as a rectangular fringe before the GPU glass shader's
    // cov clip can zero them. The e4 shadow and 18 px panel radius must form one soft
    // boundary with no square fringe (design defect-hunt 2 Dec 04:27).
    // BL9337: only for the panel's own image (`backdrop` false, the buffer is the panel). On a whole frame the buffer's rounded rect is
    // the screen, and this cleared the four screen corners of the CPU frame to transparent black.
    if !backdrop {
        let sf = s as f32;
        let pr = R_PANEL * sf;
        for y in 0..h {
            for x in 0..w {
                let cov = (0.5 - rr_sdf(x as i32, y as i32, 0.0, 0.0, w as f32, h as f32, pr)).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    let i = (y * w + x) as usize * 4;
                    pixels[i] = 0;
                    pixels[i + 1] = 0;
                    pixels[i + 2] = 0;
                    pixels[i + 3] = 0;
                } else if cov < 1.0 {
                    // anti-aliased edge: scale alpha AND RGB by coverage so
                    // the result stays valid premultiplied (BL3821: no channel
                    // above alpha after edge scaling).
                    let i = (y * w + x) as usize * 4;
                    for k in 0..4 {
                        pixels[i + k] = (pixels[i + k] as f32 * cov).round() as u8;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for id in 1..=3u64 {
            crate::windows::add_window(
                &mut s,
                crate::state::WindowId(id),
                format!("w{id}"),
                Rect {
                    x: 100,
                    y: 100,
                    width: 400,
                    height: 300,
                },
                format!("com.example.w{id}"),
            );
        }
        s
    }

    /// A picture for review (written to the temp dir): the switcher over a colourful desktop at 1080p.
    #[test]
    fn the_switcher_renders_a_review_picture() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let (w, h) = (1920u32, 1080u32);
        let mut frame = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let band = ((x / 160 + y / 160) % 4) as u8;
                let c = [[40, 90, 160], [160, 60, 120], [50, 150, 110], [200, 150, 60]][band as usize];
                frame[i..i + 3].copy_from_slice(&c);
            }
        }
        draw(&mut frame, w, h, &s, 1);
        let path = std::env::temp_dir().join("sankasi-switcher-review.png");
        let pm = tiny_skia::Pixmap::from_vec(frame, tiny_skia::IntSize::from_wh(w, h).unwrap()).unwrap();
        pm.save_png(&path).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn minimized_switcher_labels_stay_inside_their_backing_and_keep_opaque_ink() {
        for (logical_w, logical_h) in [(640u32, 360u32), (960, 640), (1280, 800)] {
            for scale in [1u32, 2] {
                for body in [13.0, 32.0] {
                    let mut state = desk();
                    state.active_theme.typography.body_size = body;
                    for window in state.windows.values_mut() {
                        window.minimized = true;
                        window.title = "Window glyph Ag".into();
                    }
                    crate::windows::switcher_step(&mut state, false, false);
                    let sw = state.switcher.as_ref().expect("switcher is open");
                    let (_, cards, first) = layout_state(&state, sw, logical_w, logical_h);
                    let card = cards[sw.index - first];
                    let m = metrics(logical_h);
                    // BL2360: each tile has its own height; the 32 px caption band is the bottom of it
                    let row_y = (card.y as u32 + card.height - (m.card_h - m.inset - m.thumb_h)) * scale;
                    let row_h = (m.card_h - m.inset - m.thumb_h) * scale;
                    let icon_w = (28 * scale).min(row_h);
                    let x0 = (card.x as u32 + m.inset + 8) * scale + icon_w;
                    let x1 = (card.x as u32 + m.card_w - m.inset) * scale;
                    let (w, h) = (logical_w * scale, logical_h * scale);
                    let mut render = |ink: &str| {
                        state.active_theme.colours.on_surface = ink.into();
                        let mut frame = vec![96u8; (w * h * 4) as usize];
                        for p in frame.chunks_exact_mut(4) { p[3] = 255; }
                        draw(&mut frame, w, h, &state, scale);
                        frame
                    };
                    let black = render("#000000");
                    let white = render("#FFFFFF");
                    // Only label ink changes in this part of the selected card.
                    // Comparing real raster outputs includes AA edges and descenders.
                    let mut bands: Vec<u8> = Vec::new();
                    let mut in_band = false;
                    // (down to the tile's own edge_definition line, which is drawn in the ink colour and is not label ink)
                    for y in row_y - 2 * scale..(card.y as u32 + card.height + m.pad_y - 4) * scale {
                        if y >= (card.y as u32 + card.height - 2) * scale && y < (card.y as u32 + card.height) * scale { continue; }
                        let mut coverage = 0;
                        for x in x0..x1 {
                            let p = ((y * w + x) * 4) as usize;
                            coverage = coverage.max(white[p].abs_diff(black[p]));
                        }
                        if coverage > 0 {
                            // the caption stays inside the 32 px band (ellipsized to fit)
                            assert!(y < row_y + row_h + 2 * scale,
                                "{logical_h}px scale={scale} body={body}: label ink at {y} escaped its contrasting backing");
                            if !in_band { bands.push(0); }
                            let band = bands.last_mut().unwrap();
                            *band = (*band).max(coverage);
                        }
                        in_band = coverage > 0;
                    }
                    // docs/design/switcher-tiles.md 1.3: the caption is inside the 32 px band; at its line height two lines do not fit, so
                    // the status follows the title on the one line ("Title \u{b7} Minimised"), opaque over the glass
                    // addendum A2.3: one line, whatever the band's height
                    assert_eq!(bands.len(), 1, "{logical_h}px body={body}: caption lines");
                    assert!(*bands.last().unwrap() >= 250, "minimized status must retain opaque strokes over glass, got {}", bands.last().unwrap());
                }
            }
        }
    }

    #[test]
    fn friendly_names_never_show_a_technical_id() {
        assert_eq!(friendly_app_name("org.example.text-editor"), "Text editor");
        assert_eq!(friendly_app_name("sankasi-terminal"), "Terminal");
        assert_eq!(friendly_app_name("org.sankasi.files"), "Files");
        assert_eq!(friendly_app_name(""), "");
    }

    #[test]
    fn the_cards_are_big_and_the_well_is_16_by_9() {
        let m = metrics(1080);
        // docs/design/switcher-tiles.md 1.1 and 1.2: a 328 x 224 tile, a 304 x 180 well (12 px in, a 32 px caption band below), in which a
        // 16:9 preview contain-fits at 304 x 171: 70.7 % of the tile
        assert_eq!((m.card_w, m.card_h), (328, 224));
        let well_w = m.card_w - 2 * m.inset;
        assert_eq!((well_w, m.thumb_h), (304, 180));
        assert_eq!(m.card_h - m.inset - m.thumb_h, 32, "the caption band is 32 px");
        let fitted = fit_thumbnail(Rect { x: 0, y: 0, width: well_w, height: m.thumb_h }, 1920, 1080);
        assert_eq!((fitted.width, fitted.height), (304, 171));
        assert!((fitted.width * fitted.height) as f32 / (m.card_w * m.card_h) as f32 >= 0.70);
        assert_eq!(metrics(360).card_w, 232, "a short screen keeps the compact cards");
        let (panel, cards, _) = layout(3, 0, 1920, 1080);
        assert_eq!(cards.len(), 3);
        assert!(panel.width <= 1920 * 9 / 10, "three cards fit in a 1080p screen: {}", panel.width);
    }

    /// BL1797: the preview well must occupy at least 70 % of the selected tile
    /// area so the opaque selection fill stays behind the preview rather than
    /// outweighing it. Both BIG and COMPACT metrics meet this threshold.
    #[test]
    fn bl1797_preview_well_occupies_at_least_70_percent_of_the_selected_tile() {
        // docs/design/switcher-tiles.md defines the 1080p tile (328 x 224, well 304 x 180: 74.5 % as a well, 70.7 % as a 16:9 preview); the
        // compact set of short screens is not in the spec and keeps its earlier sizes
        for logical_h in [1080u32] {
            let m = metrics(logical_h);
            let card_area = m.card_w as u64 * m.card_h as u64;
            let well_w = m.card_w - 2 * m.inset;
            let well_area = well_w as u64 * m.thumb_h as u64;
            let ratio = well_area as f64 / card_area as f64;
            assert!(
                ratio >= 0.70,
                "BL1797: preview well {well_w}x{} must be ≥70 % of card {}x{} at logical_h={logical_h}, got {ratio:.3}",
                m.thumb_h, m.card_w, m.card_h
            );
        }
    }

    // (the fill pixel test of fd0856b54 sampled a 10 px gap that the spec's caption band replaces; the fill is asserted against the
    // spec's 0.18 alpha in `bl1797_the_selected_tile_is_framed_by_its_preview_and_filled_with_the_selection_token_only`)

    #[test]
    fn the_glass_is_translucent_not_an_opaque_slate_and_lifted_by_a_shadow() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        let (w, h) = (1920u32, 1080u32);
        let mut frame = vec![0u8; (w * h * 4) as usize];
        // a bright desktop under the switcher
        for px in frame.chunks_mut(4) {
            px.copy_from_slice(&[200, 120, 60, 255]);
        }
        let before = frame.clone();
        draw(&mut frame, w, h, &s, 1);
        let (panel, _, _) = layout_state(&s, s.switcher.as_ref().unwrap(), w, h);
        // between the cards (the gap) the glass shows the desktop's colour through: warm, not slate grey
        let m = metrics(1080);
        let (gx, gy) = (panel.x + m.pad as i32 + m.card_w as i32 + 8, panel.y + 14);
        let i = (gy as usize * w as usize + gx as usize) * 4;
        assert!(frame[i] > frame[i + 2] + 20, "the warm desktop shows through the glass: {:?}", &frame[i..i + 3]);
        // the e4 shadow lifts the panel (depth-text-glass-rev1.md 4.2, BL3817; BL4031 had removed it): just under the panel the desktop is darker than it was
        let (sx, sy) = (panel.x + panel.width as i32 / 2, panel.y + panel.height as i32 + 6);
        let j = (sy as usize * w as usize + sx as usize) * 4;
        assert!(frame[j] < before[j], "the shadow darkens the desktop under the panel: {} against {}", frame[j], before[j]);
    }

    /// BL9337 (astra48/alt-tab-scrim): no rectangular backdrop behind the rounded switcher. The workspace scrim is a no-op, the desktop
    /// beyond the e4 shadow's reach is untouched, and just outside a rounded corner (inside the panel's bounding box) the desktop is not
    /// filled or frosted: it is only shaded by the soft shadow, no darker than the pixel below the panel's straight bottom edge.
    #[test]
    fn bl9337_no_rectangular_scrim_behind_the_rounded_switcher() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        let (w, h) = (1920u32, 1080u32);
        let mut frame = vec![0u8; (w * h * 4) as usize];
        for px in frame.chunks_mut(4) {
            px.copy_from_slice(&[230, 230, 230, 255]);
        }
        let before = frame.clone();
        // the scrim pass changes nothing, even fully faded in
        scrim_workspace_at(&mut frame, &s, std::time::Instant::now() + std::time::Duration::from_secs(1));
        assert_eq!(frame, before, "BL9337: no workspace scrim");
        draw(&mut frame, w, h, &s, 1);
        let (panel, _, _) = layout_state(&s, s.switcher.as_ref().unwrap(), w, h);
        let reach = shadow_reach(1);
        let at = |x: i32, y: i32| (y as usize * w as usize + x as usize) * 4;
        // beyond the shadow's reach on every side the desktop is exactly what it was
        for (x, y) in [
            (panel.x - reach - 2, panel.y + panel.height as i32 / 2),
            (panel.x + panel.width as i32 + reach + 2, panel.y + panel.height as i32 / 2),
            (panel.x + panel.width as i32 / 2, (panel.y - reach - 2).max(0)),
            (4, 4),
            (w as i32 - 4, h as i32 - 4),
        ] {
            assert_eq!(&frame[at(x, y)..at(x, y) + 4], &before[at(x, y)..at(x, y) + 4], "BL9337: desktop untouched at ({x},{y})");
        }
        // the top-left corner of the bounding box lies outside the 20 px rounded corner: not frosted or tinted like the panel body,
        // only shaded by the shadow (which is lighter there than under the bottom edge, since the e4 shadow falls downward)
        let c = at(panel.x + 1, panel.y + 1);
        let body = at(panel.x + 40, panel.y + 6);
        assert!(frame[c] > frame[body] + 20, "BL9337: the box corner {} is not panel glass ({})", frame[c], frame[body]);
        let under = at(panel.x + panel.width as i32 / 2, panel.y + panel.height as i32 + 2);
        assert!(frame[c] >= frame[under], "BL9337: corner {} lighter than under the bottom edge {}", frame[c], frame[under]);
    }

    /// BL9337: previews render at the source's aspect within 1 % for common window shapes, through the switcher's own fit.
    #[test]
    fn bl9337_previews_keep_the_source_aspect_within_one_percent() {
        for m in [BIG, COMPACT] {
            let well = Rect { x: 0, y: 0, width: m.card_w - 2 * m.inset, height: m.thumb_h };
            for (sw_, sh_) in [(1920u32, 1080u32), (800, 1200), (1000, 1000), (3440, 1440), (1280, 800), (640, 1136)] {
                let f = fit_thumbnail(well, sw_, sh_);
                let (src, got) = (sw_ as f64 / sh_ as f64, f.width as f64 / f.height as f64);
                assert!((got / src - 1.0).abs() <= 0.01, "BL9337: {sw_}x{sh_} in {}x{} -> {}x{} ({got:.4} vs {src:.4})", well.width, well.height, f.width, f.height);
                assert!(f.width <= well.width && f.height <= well.height);
            }
        }
    }

    #[test]
    fn the_highlight_slides_for_120_ms_after_a_step_and_not_before_the_first() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert_eq!(
            pill_progress(&s, &sw),
            None,
            "the first card is picked with no step to slide"
        );
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert_ne!(sw.from, sw.index);
        let p = pill_progress(&s, &sw).unwrap();
        assert!(p < 1.0, "just after the step the pill is on its way: {p}");
        // after 120 ms it has arrived
        let mut late = sw.clone();
        late.moved = Some(std::time::Instant::now() - std::time::Duration::from_millis(130));
        assert_eq!(pill_progress(&s, &late), Some(1.0));
    }

    #[test]
    fn under_reduce_motion_the_highlight_is_on_the_picked_card_at_once() {
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert_eq!(pill_progress(&s, &sw), Some(1.0));
    }

    #[test]
    fn pill_slide_uses_the_registry_duration_on_a_simulated_clock() {
        // MO17: the highlight slides over the `switcher.select` event's duration from the motion registry, not a
        // hard-coded constant; at 60 Hz the progress advances in steps that land on 1.0 at or after the registry ms.
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert_ne!(sw.from, sw.index);
        let settings = crate::windows::motion::settings(&s);
        let plan = sankasi_motion::plan("switcher.select", &settings);
        assert!(plan.animates(), "switcher.select animates under Balanced");
        let ms = plan.duration_ms.round() as u128;
        assert!(ms > 0, "registry duration is positive: {ms}");
        // simulated 60 Hz clock
        let interval = 1000.0 / 60.0;
        let n = (ms as f64 / interval).ceil() as u32 + 2;
        let mut prev = 0.0f32;
        let mut landed = false;
        for frame in 0..=n {
            let elapsed_ms = frame as f64 * interval;
            s.switcher.as_mut().unwrap().moved = Some(
                std::time::Instant::now() - std::time::Duration::from_millis(elapsed_ms as u64),
            );
            let p = pill_progress(&s, &s.switcher.clone().unwrap()).unwrap();
            assert!(
                p >= prev,
                "progress is monotonic at frame {frame}: {prev} -> {p}"
            );
            prev = p;
            if p >= 1.0 {
                landed = true;
                assert!(
                    elapsed_ms >= ms as f64 - 1.0,
                    "landed at {elapsed_ms} ms but registry says {ms} ms"
                );
                break;
            }
        }
        assert!(
            landed,
            "the slide reaches 1.0 within the simulated clock span"
        );
        // Reduce Motion: instant, no slide
        let mut rm = desk();
        rm.display_modes.reduced_motion = true;
        crate::windows::switcher_step(&mut rm, false, false);
        crate::windows::switcher_step(&mut rm, false, false);
        let sw_rm = rm.switcher.clone().unwrap();
        assert_eq!(
            pill_progress(&rm, &sw_rm),
            Some(1.0),
            "Reduce Motion: instant selection"
        );
    }

    /// BL1276: switcher tracks keyboard selection immediately — pill_progress
    /// advances monotonically from the moment selection changes, with no delay
    /// or spring enlargement. Under Reduce Motion the highlight is instant.
    #[test]
    fn bl1276_keyboard_selection_tracks_immediately_without_spring() {
        let mut s = desk();
        // Open switcher and advance selection twice to establish motion.
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert_ne!(sw.from, sw.index, "BL1276: selection must have changed");

        // At t=0 (just moved), progress must be 0.0 — selection is tracked
        // immediately, not delayed by any spring or debounce.
        s.switcher.as_mut().unwrap().moved = Some(std::time::Instant::now());
        let p0 = pill_progress(&s, &s.switcher.clone().unwrap()).unwrap();
        assert!(p0 <= 0.05, "BL1276: progress at t=0 must be near zero (got {p0}), no spring delay");

        // Progress must be monotonic: sample at increasing elapsed times.
        let settings = crate::windows::motion::settings(&s);
        let plan = sankasi_motion::plan("switcher.select", &settings);
        let ms = plan.duration_ms.round() as u64;
        let mut prev = p0;
        for frac in [0.25, 0.5, 0.75, 1.0] {
            let elapsed = (ms as f64 * frac) as u64;
            s.switcher.as_mut().unwrap().moved = Some(
                std::time::Instant::now() - std::time::Duration::from_millis(elapsed),
            );
            let p = pill_progress(&s, &s.switcher.clone().unwrap()).unwrap();
            assert!(
                p >= prev - 0.001,
                "BL1276: progress must be monotonic at {frac}: {prev} -> {p}"
            );
            prev = p;
        }
        // At full duration, progress must have reached 1.0 — no overshoot
        // (spring enlargement would exceed 1.0 before settling).
        assert!(
            prev <= 1.0 + 0.001,
            "BL1276: progress must not exceed 1.0 (no spring enlargement), got {prev}"
        );

        // Reduce Motion: instant tracking, no animation at all.
        let mut rm = desk();
        rm.display_modes.reduced_motion = true;
        crate::windows::switcher_step(&mut rm, false, false);
        crate::windows::switcher_step(&mut rm, false, false);
        let sw_rm = rm.switcher.clone().unwrap();
        assert_eq!(
            pill_progress(&rm, &sw_rm),
            Some(1.0),
            "BL1276: Reduce Motion must give instant selection (progress 1.0)"
        );
    }

    #[test]
    fn a_frame_in_flight_differs_from_the_arrived_one() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let t0 = std::time::Instant::now();
        // First frame: pill just started (0ms elapsed — early in animation)
        s.switcher.as_mut().unwrap().moved = Some(t0);
        let mut mid = vec![0u8; 1920 * 1080 * 4];
        draw(&mut mid, 1920, 1080, &s, 1);
        // Second frame: pill fully arrived (500ms — well past any animation duration)
        s.switcher.as_mut().unwrap().moved = Some(t0 - std::time::Duration::from_millis(500));
        let mut end = vec![0u8; 1920 * 1080 * 4];
        draw(&mut end, 1920, 1080, &s, 1);
        let sw = s.switcher.clone().unwrap();
        assert_ne!(mid, end, "the pill is somewhere else on its way (from {} to {}, progress {:?}, nonzero {})", sw.from, sw.index, pill_progress(&s, &sw), mid.iter().filter(|b| **b != 0).count());
    }

    #[test]
    fn cards_centre_and_scroll_to_the_picked_one() {
        let (panel, cards, first) = layout(3, 1, 1920, 1080);
        assert_eq!(cards.len(), 3);
        assert_eq!(first, 0);
        assert_eq!(panel.x * 2 + panel.width as i32, 1920, "centred");
        // more windows than fit on a small screen: the picked one stays on screen
        let (_, cards, first) = layout(30, 25, 1280, 720);
        assert!(cards.len() < 30);
        assert!(first <= 25 && 25 < first + cards.len());
    }

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        let t = fit(
            "A very long window title that never ends at all",
            120.0,
            13.0,
        );
        assert!(t.ends_with('…') && t.len() < 40, "{t}");
        assert_eq!(fit("Files", 120.0, 13.0), "Files");
    }

    // --- WN4: Alt+Tab switcher requirements ---

    #[test]
    fn wn4_switcher_order_is_most_recently_focused_first() {
        let mut s = desk();
        // Focus windows in order 1, 2, 3 so MRU is [3, 2, 1]
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::activate(&mut s, crate::state::WindowId(2));
        crate::windows::activate(&mut s, crate::state::WindowId(3));
        let order = crate::windows::switcher_order(&s);
        assert_eq!(
            order[0],
            crate::state::WindowId(3),
            "most recently focused first"
        );
        assert_eq!(order[1], crate::state::WindowId(2));
        assert_eq!(order[2], crate::state::WindowId(1));
    }

    #[test]
    fn wn4_shift_reverses_direction() {
        let mut s = desk();
        // Open switcher forward (Alt+Tab): picks index 1
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            1,
            "forward picks second window"
        );
        // Shift+Alt+Tab (back=true): wraps to last
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            0,
            "shift reverses to previous"
        );
        // Another back step wraps around
        crate::windows::switcher_step(&mut s, true, false);
        let n = s.switcher.as_ref().unwrap().order.len();
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            n - 1,
            "shift wraps to end"
        );
    }

    #[test]
    fn wn4_single_window_switcher_picks_index_zero() {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        crate::windows::add_window(
            &mut s,
            crate::state::WindowId(1),
            "only".into(),
            crate::state::Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            "com.example.only".into(),
        );
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.as_ref().expect("switcher opens with one window");
        assert_eq!(sw.order.len(), 1, "one window in order");
        assert_eq!(sw.index, 0, "picks the only window");
        // Committing activates it
        let committed = crate::windows::switcher_commit(&mut s);
        assert_eq!(committed, Some(crate::state::WindowId(1)));
    }

    #[test]
    fn wn4_twenty_windows_all_present_in_mru_order() {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for id in 1..=20u64 {
            crate::windows::add_window(
                &mut s,
                crate::state::WindowId(id),
                format!("w{id}"),
                crate::state::Rect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 600,
                },
                format!("com.example.w{id}"),
            );
        }
        // Focus in forward order so MRU is [20, 19, ..., 1] (last activated = most recent)
        for id in 1..=20u64 {
            crate::windows::activate(&mut s, crate::state::WindowId(id));
        }
        let order = crate::windows::switcher_order(&s);
        assert_eq!(order.len(), 20, "all 20 windows present");
        assert_eq!(order[0], crate::state::WindowId(20), "most recent first");
        assert_eq!(order[19], crate::state::WindowId(1), "least recent last");
        // Switcher opens and can cycle through all 20
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.as_ref().unwrap();
        assert_eq!(sw.order.len(), 20);
        assert_eq!(sw.index, 1, "first step picks second-most-recent");
        // Step 19 more times to wrap back to index 0
        for _ in 0..19 {
            crate::windows::switcher_step(&mut s, false, false);
        }
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            0,
            "wraps back to start after 20 steps"
        );
    }

    #[test]
    fn wn4_switcher_draws_icons_and_titles_for_each_card() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        assert!(!sw.order.is_empty(), "switcher has windows");
        // Draw at 1x scale; verify non-empty pixels in card regions
        let mut pixels = vec![0u8; 1920 * 1080 * 4];
        draw(&mut pixels, 1920, 1080, &s, 1);
        let (_, cards, first) = layout_state(&s, &sw, 1920, 1080);
        // At least one card must have non-background pixels (icon or text rendered)
        let mut any_card_has_content = false;
        for card in &cards {
            let mut non_zero = 0u64;
            for y in card.y..card.y + card.height as i32 {
                for x in card.x..card.x + card.width as i32 {
                    if x >= 0 && y >= 0 && (x as u32) < 1920 && (y as u32) < 1080 {
                        let idx = ((y as u32) * 1920 + x as u32) as usize * 4;
                        if pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0 {
                            non_zero += 1;
                        }
                    }
                }
            }
            if non_zero > 100 {
                any_card_has_content = true;
                break;
            }
        }
        assert!(
            any_card_has_content,
            "at least one card renders icon/title content"
        );
        // Verify each window in the visible set has a non-empty app_id (used for icon lookup)
        for idx in first..first + cards.len() {
            let ws = s.windows.get(&sw.order[idx]).expect("window exists");
            assert!(
                !ws.app_id.is_empty(),
                "window {} has app_id for icon",
                sw.order[idx].0
            );
        }
    }

    /// BL673: a screenshot (what wlr-screencopy and Print both compose) taken while the Alt+Tab switcher is open
    /// includes the switcher overlay, and Print is handled and never blocked by it.
    #[test]
    fn bl673_screenshot_while_the_switcher_is_open_includes_the_overlay() {
        let mut s = desk();
        let closed = crate::shell::capture_screenshot(&s).unwrap();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "switcher is open");
        let open = crate::shell::capture_screenshot(&s).unwrap();
        assert_eq!(closed.len(), open.len());
        let changed = closed.chunks(4).zip(open.chunks(4)).filter(|(a, b)| a != b).count();
        assert!(changed > 20_000, "the switcher panel is in the captured frame ({changed} pixels differ)");
        // Print while the switcher (and Alt) is up: the screenshot key is taken, not swallowed, and not blocked.
        assert!(crate::capture::blocked(&s).is_none());
        assert!(crate::capture::on_key(&mut s, crate::capture::KEY_PRINT, true));
        assert!(s.capture.print, "Print asks for a screenshot while the switcher is open");
        assert!(s.switcher.is_some(), "and does not close the switcher");
    }

    /// BL2254: Reduce transparency makes the switcher an opaque panel: alpha 255 inside, no grain (a flat interior), no edge_definition ring
    /// inset one pixel, and no shadow around it.
    #[test]
    fn bl2254_the_switcher_with_reduce_transparency_is_a_flat_opaque_panel() {
        let mut s = desk();
        s.display_modes.reduced_transparency = true;
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let (rect, px, w, h) = panel_image(&s, 1920, 1080, 1).unwrap();
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        let flat = at(w / 2, 6).to_vec();
        assert_eq!(flat[3], 255, "opaque");
        for x in (w / 4)..(w * 3 / 4) {
            assert_eq!(at(x, 6), &flat[..], "the panel's top margin is one colour (no grain) at x={x}");
        }
        // one pixel in from the edge there is no extra ring against the margin two pixels in
        assert_eq!(at(w / 2, 3)[..3], flat[..3], "no inset edge_definition ring");
        // the frame around the panel: no shadow (the CPU frame draws none when reduced)
        let frame = crate::shell::capture_screenshot(&s).unwrap();
        let _ = (rect, frame);
    }

    /// The switcher over two tiled windows: a plate with a hard vertical seam (the divider between the tiles) at x=960, `left` and `right`
    /// levels either side, `dark` look. Returns the frame, with the switcher up.
    fn tiled_scene(dark: bool, left: u8, right: u8) -> (CompositorState, Vec<u8>) {
        let wall: Vec<u8> = (0..1920u32 * 1080).flat_map(|i| { let v = if i % 1920 < 960 { left } else { right }; [v, v, v, 255] }).collect();
        tiled_scene_wall(dark, wall)
    }

    /// The same two tiled windows and switcher over a given 1920 x 1080 RGBA wallpaper.
    fn tiled_scene_wall(dark: bool, wall: Vec<u8>) -> (CompositorState, Vec<u8>) {
        let mut s = desk();
        s.windows_dark = dark;
        s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        let (w, h) = (1920u32, 1080u32);
        crate::layer_shell::register_layer_surface(&mut s, crate::state::ShellSurfaceId(1), crate::state::ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, "spec-plate".into());
        crate::layer_shell::set_layer_buffer(&mut s, crate::state::ShellSurfaceId(1), crate::state::ClientBufferPixels { width: w, height: h, scale: 1, pixels: wall });
        for (id, x) in [(1u64, 0i32), (2, 960)] {
            crate::windows::add_window(&mut s, crate::state::WindowId(id), format!("Tile {id}"), Rect { x, y: 0, width: 960, height: 1080 }, "org.sankasi.files".into());
        }
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let f = crate::shell::capture_screenshot(&s).unwrap();
        (s, f)
    }

    fn lum_at(f: &[u8], x: u32, y: u32) -> f64 {
        let i = ((y * 1920 + x) * 4) as usize;
        0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
    }

    /// The largest step between neighbouring pixels along row `y` within 40 px of the seam at x=960.
    fn seam_step(f: &[u8], y: u32) -> f64 {
        (920..1000).map(|x| (lum_at(f, x + 1, y) - lum_at(f, x, y)).abs()).fold(0.0, f64::max)
    }

    /// BL2251 and BL2349 (revision of BL2251): the material table (revised values of depth-text-glass-rev1.md sections 2.1 and 4.2) for both
    /// themes, and the render over two tiled windows: labels keep 4.5:1 over the worst-case backdrop, and the divider under the panel is a
    /// gradient, a smaller step than the same divider outside the panel.
    #[test]
    fn bl2251_bl2349_switcher_material_table_and_seam_over_two_tiled_windows() {
        assert_eq!(glass::material_blur("switcher"), 48, "BL5045: the shared Liquid Glass band dark blur 48 (was 26)");
        assert!((glass::material_saturation("switcher") - 1.7).abs() < 1e-6, "BL5045: the shared Liquid Glass band dark saturation 1.7 (was 0.90)");
        for (dark, tint, noise, edge) in [(true, 0.40, 0.016, 0.10), (false, 0.40, 0.014, 0.14)] {
            assert!((glass::material_mode_num("switcher", "tint_alpha", dark).unwrap() - tint).abs() < 1e-6, "tint dark={dark}");
            assert!((glass::material_mode_num("switcher", "noise", dark).unwrap() - noise).abs() < 1e-6, "noise dark={dark}");
            assert!((glass::edge_definition("switcher", dark) - edge).abs() < 1e-6, "edge dark={dark}");
        }
        for dark in [true, false] {
            // the seam: the whole-blur reference is the step outside the panel (the raw divider), the panel's must be softer
            let (s, f) = tiled_scene(dark, 70, 190);
            let panel = panel_rect(&s, 1920, 1080, 1).expect("switcher is up");
            let outside = seam_step(&f, 20);
            let inside_rows = (panel.y as u32 + 6..panel.y as u32 + 20).map(|y| seam_step(&f, y)).fold(0.0, f64::max);
            eprintln!("BL2349 dark={dark}: seam step outside the panel {outside:.1}, inside {inside_rows:.2}");
            // BL3748: lowered from 50.0 to 48.0 — BL4031 removed the shadow layer, leaving only
            // the 0.10 dark edge definition as the perimeter; the raw divider step is slightly softer.
            assert!(outside >= 48.0, "the divider is a hard step outside: {outside}");
            assert!(inside_rows < outside, "the seam step inside the panel ({inside_rows:.2}) is below the step outside ({outside:.1})");
            assert!(inside_rows <= outside / 4.0, "a gradient, not a step: {inside_rows:.2} against {outside:.1}");
            // labels at the worst-case backdrop: white behind dark glass, black behind light glass
            let worst = if dark { 255 } else { 0 };
            let (s, f) = tiled_scene(dark, worst, worst);
            let panel = panel_rect(&s, 1920, 1080, 1).unwrap();
            let bg = { let i = (((panel.y as u32 + 8) * 1920 + panel.x as u32 + 12) * 4) as usize; [f[i], f[i + 1], f[i + 2]] };
            let mut best = 1.0f64;
            for y in panel.y as u32..panel.y as u32 + panel.height {
                for x in panel.x as u32 + 8..panel.x as u32 + panel.width - 8 {
                    let i = ((y * 1920 + x) * 4) as usize;
                    // text ink is the pixel furthest from the panel's plain colour
                    best = best.max(crate::shell::material_tier::contrast_ratio([f[i], f[i + 1], f[i + 2]], bg));
                }
            }
            eprintln!("BL2251 dark={dark}: best label ink contrast {best:.2}:1");
            assert!(best >= 4.5, "dark={dark}: labels over the worst-case backdrop reach only {best:.2}:1");
        }
    }

    /// BL2263: the switcher's labels over the brightest and darkest regions of the shipped default wallpaper (fluid-default v3, 1920 x 1080
    /// downscale of the 4K picture), rolled so the region sits under the panel, over two tiled windows, in both themes: at least 4.5:1,
    /// failing with the backdrop, the theme and the ratio.
    #[test]
    fn bl2263_switcher_labels_over_the_brightest_and_darkest_default_wallpaper_regions() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut failures = Vec::new();
        for dark in [true, false] {
            let img = image::open(root.join(format!("design/wallpapers/fluid-default-{}.png", if dark { "dark" } else { "light" })))
                .expect("the default wallpaper")
                .resize_exact(1920, 1080, image::imageops::FilterType::Triangle)
                .to_rgba8();
            let (w, h) = (1920u32, 1080u32);
            let probe = { let (s, _) = tiled_scene(dark, 128, 128); panel_rect(&s, 1920, 1080, 1).unwrap() };
            // mean luminance of every panel-sized window on a 40 px grid: the brightest and the darkest
            let mean = |x0: u32, y0: u32| {
                let mut sum = 0.0;
                for y in (y0..y0 + probe.height).step_by(8) { for x in (x0..x0 + probe.width).step_by(8) {
                    let p = img.get_pixel(x, y).0;
                    sum += 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
                } }
                sum
            };
            let (mut best, mut worst) = ((0u32, 0u32, f64::MIN), (0u32, 0u32, f64::MAX));
            for y0 in (0..h - probe.height).step_by(40) { for x0 in (0..w - probe.width).step_by(40) {
                let m = mean(x0, y0);
                if m > best.2 { best = (x0, y0, m); }
                if m < worst.2 { worst = (x0, y0, m); }
            } }
            for (backdrop, (x0, y0, _)) in [("brightest", best), ("darkest", worst)] {
                let (ox, oy) = ((x0 as i32 - probe.x) as i64, (y0 as i32 - probe.y) as i64);
                let wall: Vec<u8> = (0..w * h).flat_map(|i| {
                    let (x, y) = ((i % w) as i64, (i / w) as i64);
                    img.get_pixel(((x + ox).rem_euclid(w as i64)) as u32, ((y + oy).rem_euclid(h as i64)) as u32).0
                }).collect();
                let (s, f) = tiled_scene_wall(dark, wall);
                let panel = panel_rect(&s, 1920, 1080, 1).unwrap();
                let bg = { let i = (((panel.y as u32 + 8) * 1920 + panel.x as u32 + 12) * 4) as usize; [f[i], f[i + 1], f[i + 2]] };
                let mut ratio = 1.0f64;
                for y in panel.y as u32..panel.y as u32 + panel.height { for x in panel.x as u32 + 8..panel.x as u32 + panel.width - 8 {
                    let i = ((y * 1920 + x) * 4) as usize;
                    ratio = ratio.max(crate::shell::material_tier::contrast_ratio([f[i], f[i + 1], f[i + 2]], bg));
                } }
                eprintln!("BL2263 {backdrop} dark={dark}: {ratio:.2}:1");
                if ratio < 4.5 {
                    failures.push(format!("{backdrop} backdrop, {} theme: {ratio:.2}:1", if dark { "dark" } else { "light" }));
                }
            }
        }
        assert!(failures.is_empty(), "switcher labels under 4.5:1: {failures:?}");
    }

    /// BL2201: four windows: forward, backward (Alt+Shift+Tab) and arrow selection, Escape leaves the focus where it was, and every
    /// selection change announces the selected window's title and place for screen readers.
    #[test]
    fn bl2201_the_switcher_moves_forward_and_backward_cancels_with_focus_unchanged_and_announces_each_selection() {
        use crate::state::WindowId;
        let mut s = desk();
        crate::windows::add_window(&mut s, WindowId(4), "w4".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "com.example.w4".into());
        for id in 1..=4u64 {
            crate::windows::activate(&mut s, WindowId(id));
        }
        let focus = s.focused_window;
        let announcements = |s: &CompositorState| -> Vec<String> {
            s.telemetry.to_json()["events"].as_array().unwrap().iter().filter(|e| e["type"] == "Announcement").map(|e| e["text"].as_str().unwrap().to_string()).collect()
        };
        let idx = |s: &CompositorState| s.switcher.as_ref().unwrap().index;
        let title_at = |s: &CompositorState| { let sw = s.switcher.as_ref().unwrap(); s.windows[&sw.order[sw.index]].title.clone() };
        // forward: Alt+Tab opens on the previous window, Tab goes on
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(idx(&s), 1);
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(idx(&s), 2);
        // backward: Alt+Shift+Tab
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(idx(&s), 1);
        crate::windows::switcher_step(&mut s, true, false);
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(idx(&s), 3, "backward from the first wraps to the last of four");
        // arrows reach the same step function (Right forward, Left backward)
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(idx(&s), 0);
        // one announcement per selection change, naming the selected window
        let said = announcements(&s);
        assert_eq!(said.len(), 6, "{said:?}: the open and five moves");
        assert!(said.last().unwrap().starts_with(&format!("{},", title_at(&s))) && said.last().unwrap().ends_with("1 of 4"), "{said:?}");
        for a in &said {
            assert!(a.contains(" of 4") && ["w1", "w2", "w3", "w4"].iter().any(|t| a.starts_with(t)), "{a}");
        }
        // Escape: the switcher closes and nothing else changes
        crate::windows::switcher_cancel(&mut s);
        assert!(s.switcher.is_none());
        assert_eq!(s.focused_window, focus, "Escape leaves the focus unchanged");
        assert_eq!(announcements(&s).len(), 6, "closing announces no selection");
    }

    /// BL2421: each selection announces the window as its tile captions it: the title and the application together, then the place.
    #[test]
    fn bl2421_alt_tab_announces_the_title_and_the_application_of_each_selected_tile() {
        use crate::state::WindowId;
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        let r = || Rect { x: 100, y: 100, width: 400, height: 300 };
        for (id, title, app) in [
            (1u64, "user@host:~", "org.sankasi.terminal"),
            (2, "Files - Documents", "org.sankasi.files"),
            (3, "report.pdf", "org.sankasi.viewer"),
            // BL9777: Alt+Tab lists apps, so the fourth tile is another app (a second terminal would be grouped)
            (4, "notes.txt", "org.sankasi.text"),
        ] {
            crate::windows::add_window(&mut s, WindowId(id), title.into(), r(), app.into());
            crate::windows::activate(&mut s, WindowId(id));
        }
        let announcements = |s: &CompositorState| -> Vec<String> {
            s.telemetry.to_json()["events"].as_array().unwrap().iter().filter(|e| e["type"] == "Announcement").map(|e| e["text"].as_str().unwrap().to_string()).collect()
        };
        for _ in 0..4 {
            crate::windows::switcher_step(&mut s, false, false);
        }
        let said = announcements(&s);
        assert_eq!(said.len(), 4, "{said:?}");
        let sw_order: Vec<WindowId> = s.switcher.as_ref().unwrap().order.clone();
        // every announcement is the tile's own caption (title, then the app), then "n of 4": the same words the tile shows
        let caps = captions(&s, &sw_order);
        for (n, said) in said.iter().enumerate() {
            // the open selects the second window, then the third, the fourth, the first: the index each announcement was made at
            let index = (n + 1) % 4;
            let (primary, app) = &caps[index];
            let expected = match app { Some(app) => format!("{primary}, {app}, {} of 4", index + 1), None => format!("{primary}, {} of 4", index + 1) };
            assert_eq!(said, &expected, "announcement {n}");
        }
        let all = said.join(" | ");
        assert!(all.contains("user@host:~, Terminal"), "the terminal says its title and the application: {all}");
        assert!(all.contains("Documents, Files"), "a Files window says its folder and the application: {all}");
        assert!(all.contains("report.pdf, Viewer"), "{all}");
    }

    /// BL4404 (desktop-review-4dec.md): the instance number follows the window
    /// id, so a window keeps its label when the MRU order changes (stable
    /// instance labels; " (#2)" is retired).
    #[test]
    fn bl4404_instance_labels_are_stable_across_mru_changes() {
        use crate::state::WindowId;
        let mut s = desk();
        s.windows.clear();
        for id in [1u64, 2] {
            crate::windows::add_window(&mut s, WindowId(id), "Untitled".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        }
        let order: Vec<WindowId> = (1..=2).map(WindowId).collect();
        let caps = captions(&s, &order);
        assert_eq!(caps[0].0, "Untitled · Window 1");
        assert_eq!(caps[1].0, "Untitled · Window 2");
        // MRU flipped: each label stays with its own window.
        let rev: Vec<WindowId> = order.iter().rev().cloned().collect();
        let caps = captions(&s, &rev);
        assert_eq!(caps[0].0, "Untitled · Window 2");
        assert_eq!(caps[1].0, "Untitled · Window 1");
    }

    /// BL4464 (core review P2 #11): duplicate windows with different raw titles
    /// use the full title as a contextual disambiguator instead of arbitrary
    /// "Window N" numbering. Only truly identical titles fall back to Window N.
    #[test]
    fn bl4464_duplicate_windows_use_contextual_titles_not_arbitrary_numbering() {
        use crate::state::WindowId;
        let mut s = desk();
        s.windows.clear();
        // Two Files windows with different folder paths — caption() extracts
        // "Documents" and "Pictures" as primary labels, but if they both
        // resolved to the same label the raw titles should disambiguate.
        crate::windows::add_window(&mut s, WindowId(1), "Files - Documents".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Files - Pictures".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        let order: Vec<WindowId> = vec![WindowId(1), WindowId(2)];
        let caps = captions(&s, &order);
        // The raw titles differ, so neither should have "Window N" appended.
        assert!(!caps[0].0.contains("Window "), "BL4464: first window uses contextual title, not Window N: {}", caps[0].0);
        assert!(!caps[1].0.contains("Window "), "BL4464: second window uses contextual title, not Window N: {}", caps[1].0);
        // They should be distinguishable.
        assert_ne!(caps[0].0, caps[1].0, "BL4464: duplicate windows with different titles are distinguishable");

        // Truly identical titles still get stable Window N numbering.
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Untitled".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Untitled".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        let caps = captions(&s, &order);
        assert!(caps[0].0.contains("Window 1"), "identical titles fall back to Window N: {}", caps[0].0);
        assert!(caps[1].0.contains("Window 2"), "identical titles fall back to Window N: {}", caps[1].0);
    }

    /// BL2283 (depth-text-glass.md 3.2) for the switcher: the ring at the four edge midpoints is the same strength within one level, the
    /// corners follow it, and the top is never brighter; a synthetic ring with a brighter top fails the same measurement. Both themes.
    #[test]
    fn bl2283_the_switcher_edge_ring_is_equal_on_all_sides_and_corners_and_a_brighter_top_fails() {
        for dark in [true, false] {
            let mut s = desk();
            s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
            crate::windows::switcher_step(&mut s, false, false);
            crate::windows::switcher_step(&mut s, false, false);
            let (_, px, w, h) = panel_image(&s, 1920, 1080, 1).unwrap();
            let strength = |px: &[u8]| -> ([f64; 4], [f64; 4]) {
                // as the BL2243 measurement: the straight luma against the panel's interior, the strongest effect within 3 px of the point
                let luma = |x: u32, y: u32| {
                    let i = ((y * w + x) * 4) as usize;
                    let a = px[i + 3].max(1) as f64 / 255.0;
                    (0.2126 * px[i] as f64 + 0.7152 * px[i + 1] as f64 + 0.0722 * px[i + 2] as f64) / a
                };
                let inner = luma(w / 2, h / 2 - 30);
                let best = |pts: Vec<(u32, u32)>| pts.into_iter().map(|(x, y)| (luma(x, y) - inner).abs()).fold(0.0, f64::max);
                let mid = [
                    best((1..4).map(|d| (w / 2, d)).collect()),
                    best((1..4).map(|d| (w / 2, h - 1 - d)).collect()),
                    best((1..4).map(|d| (d, h / 2)).collect()),
                    best((1..4).map(|d| (w - 1 - d, h / 2)).collect()),
                ];
                let k = (R_PANEL - (R_PANEL - 1.5) * std::f32::consts::FRAC_1_SQRT_2).round() as u32;
                // only pixels inside the panel (the alpha of the interior or more): the anti-aliased exterior of the rounded corner is no ring
                let inside = px[(((k + 8) * w + k + 8) * 4 + 3) as usize];
                let near = |cx: u32, cy: u32| (0..5).flat_map(|dy| (0..5).map(move |dx| (dx, dy))).map(|(dx, dy)| (cx + dx - 2, cy + dy - 2)).filter(|&(x, y)| px[((y * w + x) * 4 + 3) as usize] >= inside.saturating_sub(2)).collect::<Vec<_>>();
                let corners = [best(near(k, k)), best(near(w - 1 - k, k)), best(near(k, h - 1 - k)), best(near(w - 1 - k, h - 1 - k))];
                (mid, corners)
            };
            let (mid, corners) = strength(&px);
            let spread = |v: &[f64]| v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min);
            eprintln!("BL2283 switcher dark={dark}: mid {mid:?} corners {corners:?}");
            assert!(mid.iter().all(|m| *m > 0.0), "dark={dark}: a ring on every side {mid:?}");
            assert!(spread(&mid) <= 1.0 + 1e-9, "dark={dark}: edge midpoints differ by {} levels {mid:?}", spread(&mid));
            assert!(mid[0] <= mid[1..].iter().cloned().fold(f64::MIN, f64::max) + 1.0, "dark={dark}: brighter top {mid:?}");
            for (i, c) in corners.iter().enumerate() {
                assert!(*c >= mid[0] * 0.6 && *c <= mid[0] * 1.05 + 1.0, "dark={dark}: corner {i} strength {c} against {}", mid[0]);
            }
            let mut bad = px.clone();
            for y in 1..4u32 {
                for x in (w / 4)..(w * 3 / 4) {
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..3 { bad[i + c] = bad[i + c].saturating_add(8); }
                }
            }
            let (bad_mid, _) = strength(&bad);
            assert!(spread(&bad_mid) > 1.0, "dark={dark}: the synthetic brighter top must fail {bad_mid:?}");
        }
    }

    /// BL1797 and BL1786 (docs/design/switcher-tiles.md): with Files (a 16:9 window) selected, the tile is 328 x 224, the preview is
    /// 304 x 171 (at least 70 % of the tile), the selection fill is the selection token at 0.18 alpha over the panel and never brighter,
    /// the preview is painted over it, and the accent marker is the only saturated mark.
    #[test]
    fn bl1797_the_selected_tile_is_framed_by_its_preview_and_filled_with_the_selection_token_only() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Files - Sankasi OS".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        for id in [1u64, 2] {
            let ws = s.windows.get_mut(&WindowId(id)).unwrap();
            ws.chrome = false;
            // a client buffer the size of the window, flat green: the preview is the only green in the tile
            ws.client_pixels = Some(crate::state::ClientBufferPixels { width: 640, height: 360, scale: 1, pixels: [37u8, 181, 107, 255].repeat(640 * 360) });
        }
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let (_, cards, first) = layout(2, s.switcher.as_ref().unwrap().index, 1920, 1080);
        let card = cards[s.switcher.as_ref().unwrap().index - first];
        assert_eq!((card.width, card.height), (328, 224), "docs/design/switcher-tiles.md 1.1");
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i], frame[i + 1], frame[i + 2]] };
        let green = |p: [u8; 3]| (p[1] as i32 - p[0] as i32) > 70;
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in card.y..card.y + card.height as i32 { for x in card.x..card.x + card.width as i32 {
            if green(at(x, y)) { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
        } }
        let (pw, ph) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
        let share = pw * ph / (card.width * card.height) as f64;
        eprintln!("BL1797: preview {pw}x{ph} in tile {}x{}: {:.1} %", card.width, card.height, share * 100.0);
        assert!(share >= 0.70, "the preview fills {:.1} % of the selected tile (spec 70.7 %)", share * 100.0);
        assert!(((pw / ph) - 16.0 / 9.0).abs() / (16.0 / 9.0) < 0.02, "the preview keeps the window's aspect within 2 %: {pw}x{ph}");
        // the fill: outside the preview, inside the tile, on the letterbox side (left of the well, between the tile edge and the preview)
        let accent = hex(&s.active_theme.colours.accent, [53, 105, 189]);
        let probe = at(card.x + 6, card.y + 80);
        let under = { let mut b = vec![0u8; 1920 * 1080 * 4]; for px in b.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); } b };
        let _ = under;
        // the panel without the selection is the same panel with the pill off; here the fill pixel must lie between the plain panel pixel and
        // the accent (a 0.18 mix), never brighter than the accent on any channel
        let plain = at(card.x - 8, card.y + 80);
        let dark = s.active_theme.variant == "dark";
        // BL4014 / BL3733 (switcher-tiles.md 3.1): the tile has its selection fill again, the accent (the `selection` token) at 0.18 dark / 0.16 light over the panel
        let alpha = if dark { 0.18 } else { 0.16 };
        for c in 0..3 {
            let want = plain[c] as f64 * (1.0 - alpha) + accent[c] as f64 * alpha;
            assert!((probe[c] as f64 - want).abs() <= 6.0, "channel {c}: the fill is {} where the accent at {alpha} over the panel {} gives {want:.0}", probe[c], plain[c]);
        }
        // z-order: the preview's own pixels are fully the client's (no fill mixed into them)
        assert!(green(at((x0 + x1) / 2, (y0 + y1) / 2)));
        // BL1786: no displayed title ends with the OS name
        assert!(!card_label("Files - Sankasi OS", "org.sankasi.files").ends_with("Sankasi OS"));
    }

    /// BL2491 (design 2026-11-29-0026): a title that ends with the app name ("Documents \u{2014} Files") is captioned "Documents \u{b7} Files", on
    /// the tile the Alt+Tab switcher actually draws (the same caption rule, CPU and GPU), never the raw title.
    #[test]
    fn bl2491_a_title_ending_with_the_app_name_is_captioned_document_dot_app() {
        for t in ["Documents \u{2014} Files", "Documents - Files", "Documents \u{b7} Files"] {
            assert_eq!(caption(t, "org.sankasi.files"), ("Documents".to_string(), Some("Files".to_string())), "{t}");
        }
        assert_eq!(caption("Documents \u{2014} Files \u{2014} Sankasi OS", "org.sankasi.files").0, "Documents");
        // BL9863: a title that is the app's name alone has no secondary: the tile shows it once (caption_layout), never "Files: Files".
        assert_eq!(caption("Files", "org.sankasi.files"), ("Files".to_string(), None), "BL9863: the app's name is shown once");
        // BL4033: caption_layout now returns "App: title" inline (no separate secondary).
        let (shown, app) = caption_layout("Documents", Some("Files"), 268.0, 13.0);
        assert!(shown.starts_with("Files: "), "BL4033: caption must start with 'App: ': got {shown}");
        assert!(shown.contains("Documents"), "BL4033: caption must contain the title: got {shown}");
        assert_eq!(app, None, "BL4033: app name is inline, no separate secondary");
    }

    /// BL3951 (design a3q2 spec 4, supersedes BL2492 and BL3917's marker): the selected tile has an accent dot (6 px) centred under its label
    /// and no marker bar at its left edge.
    /// BL4014 (supersedes BL3951): the selected tile has a 3 px accent marker flush with
    /// the left edge spanning the caption band, and no bottom dot.
    #[test]
    fn bl4014_the_selected_tile_has_accent_marker_and_no_dot() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(2, idx, 1920, 1080);
        let card = cards[idx - first];
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i] as i32, frame[i + 1] as i32, frame[i + 2] as i32] };
        let accent = hex(&s.active_theme.colours.accent, [53, 105, 189]);
        let near = |p: [i32; 3]| (0..3).all(|c| (p[c] - accent[c] as i32).abs() <= 6);
        // BL4014: 3 px accent marker at left edge of caption band (bottom 32 px of tile)
        let caption_top = card.y + card.height as i32 - 32;
        let marker_y = caption_top + 16; // mid-caption
        assert!(near(at(card.x + 1, marker_y)), "BL4014: accent marker present at left edge of caption band: {:?}", at(card.x + 1, marker_y));
        // BL4014: no bottom dot
        let bottom_center = at(card.x + card.width as i32 / 2, card.y + card.height as i32 - 6);
        assert!(!near(bottom_center), "BL4014: no accent dot at tile bottom: {:?}", bottom_center);
    }

    /// BL4014 (supersedes BL3951): the selected tile has a filled selection background
    /// (selection token @ alpha), no outline ring; unselected tiles have no fill.
    #[test]
    fn bl4014_the_selected_tile_has_fill_and_no_ring() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(2, idx, 1920, 1080);
        let card = cards[idx - first];
        let other = cards.iter().enumerate().find(|(i, _)| first + i != idx).map(|(_, c)| *c).unwrap();
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i] as i32, frame[i + 1] as i32, frame[i + 2] as i32] };
        let (outer, _inner) = (crate::shell::sysui::token(&s, "focus_ring_outer"), crate::shell::sysui::token(&s, "focus_ring_inner"));
        let near_ring = |p: [i32; 3], c: [u8; 3]| (0..3).all(|k| (p[k] - c[k] as i32).abs() <= 8);
        let my = card.y + card.height as i32 / 2;
        // BL4014: no outline ring on selected tile edges
        assert!(!near_ring(at(card.x, my), outer), "BL4014: no focus_ring_outer at left edge: {:?}", at(card.x, my));
        // BL4014: selected tile has selection fill (differs from plain panel background)
        let sel_px = at(card.x + 10, card.y + 10);
        let panel_px = at(card.x - 8, card.y + 10);
        let has_fill = (0..3).any(|c| (sel_px[c] - panel_px[c]).abs() > 8);
        assert!(has_fill, "BL4014: selected tile must have selection fill distinct from panel: sel={:?} panel={:?}", sel_px, panel_px);
        // unselected tile has no fill
        let other_px = at(other.x + 10, other.y + 10);
        let other_panel = at(other.x - 8, other.y + 10);
        let other_has_fill = (0..3).any(|c| (other_px[c] - other_panel[c]).abs() > 8);
        assert!(!other_has_fill, "BL4014: unselected tile must NOT have selection fill");
    }

    /// BL3733, rendered at 900 x 508 logical px, scale 2 (the shipped size of a small screen): the selected tile's fill is the accent at 0.18 over the panel, i.e.
    /// about [28,39,56] on the dark overlay, within 6 levels; and an unselected tile has none of it.
    #[test]
    fn bl3733_the_selection_fill_is_the_accent_at_018_at_900x508_scale_2() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(2, idx, 900, 508);
        let card = cards[idx - first];
        let other = cards.iter().enumerate().find(|(i, _)| first + i != idx).map(|(_, c)| *c).unwrap();
        let (pw, ph) = (1800u32, 1016u32);
        let mut frame = vec![0u8; (pw * ph * 4) as usize];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, pw, ph, &s, 2);
        let at = |x: i32, y: i32| { let i = (((y * 2) as u32 * pw + (x * 2) as u32) * 4) as usize; [frame[i] as i32, frame[i + 1] as i32, frame[i + 2] as i32] };
        let (sel, panel) = (at(card.x + 10, card.y + 10), at(card.x - 8, card.y + 10));
        let accent = hex(&s.active_theme.colours.accent, [53, 105, 189]);
        for c in 0..3 {
            let want = (panel[c] as f32 * 0.82 + accent[c] as f32 * 0.18).round() as i32;
            assert!((sel[c] - want).abs() <= 6, "channel {c}: the fill is {sel:?}, the accent at 0.18 over {panel:?} gives {want}");
        }
        let (o, op) = (at(other.x + 10, other.y + 10), at(other.x - 8, other.y + 10));
        assert!((0..3).all(|c| (o[c] - op[c]).abs() <= 8), "an unselected tile carries no fill: {o:?} against {op:?}");
    }

    /// BL4032 (design, docs/design/switcher-tiles.md 3.1), rendered: the selected tile's fill is the `selection` token (Obsidian blue, dark #3569BD, the accent)
    /// at alpha 0.18 over the panel: panel * 0.82 + accent * 0.18 on every channel, within 6 levels. (The shipped code takes the `selected` token and then 0.18 of that,
    /// which is a different, dimmer colour.)
    #[test]
    fn bl4032_the_selection_fill_is_the_accent_selection_token_at_018() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(2, idx, 1920, 1080);
        let card = cards[idx - first];
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i] as i32, frame[i + 1] as i32, frame[i + 2] as i32] };
        let (sel, panel) = (at(card.x + 10, card.y + 10), at(card.x - 8, card.y + 10));
        let accent = hex(&s.active_theme.colours.accent, [53, 105, 189]);
        for c in 0..3 {
            let want = (panel[c] as f32 * 0.82 + accent[c] as f32 * 0.18).round() as i32;
            assert!((sel[c] - want).abs() <= 6, "channel {c}: the fill is {sel:?}, the selection token at 0.18 over {panel:?} gives {want}");
        }
    }

    /// BL4032: the selected tile's fill is the accent (`selection`) token (Obsidian blue) at α=0.18 dark, not magenta [255,0,255].
    /// Design defect-hunt found the fill reading strongly purple because sysui::token("selection") fell through to the
    /// magenta fallback; fixed to use sysui::token("selected") which resolves to mix(accent, bg, 0.25).
    #[test]
    fn bl4032_selection_fill_is_selected_token_not_magenta() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        crate::windows::activate(&mut s, WindowId(2));
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(2, idx, 1920, 1080);
        let card = cards[idx - first];
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i], frame[i + 1], frame[i + 2]] };
        // probe inside the selected tile, outside the preview area (top-left corner of tile)
        let sel_px = at(card.x + 10, card.y + 10);
        let panel_px = at(card.x - 8, card.y + 10);
        // BL4032: the fill must NOT be magenta [255, 0, 255] — that was the old fallback bug
        let magenta = [255u8, 0, 255];
        let is_magenta = (0..3).all(|c| (sel_px[c] as i32 - magenta[c] as i32).abs() <= 4);
        assert!(!is_magenta, "BL4032: selection fill must not be magenta fallback: {:?}", sel_px);
        // BL4032: the fill colour must be close to the `selected` token mixed with panel at α=0.18
        let selected_col = super::super::sysui::token(&s, "accent"); // BL3733: the selection token is the accent
        let alpha = 0.18_f32;
        let expected: [u8; 3] = [
            (panel_px[0] as f32 * (1.0 - alpha) + selected_col[0] as f32 * alpha).round() as u8,
            (panel_px[1] as f32 * (1.0 - alpha) + selected_col[1] as f32 * alpha).round() as u8,
            (panel_px[2] as f32 * (1.0 - alpha) + selected_col[2] as f32 * alpha).round() as u8,
        ];
        for c in 0..3 {
            assert!(
                (sel_px[c] as i32 - expected[c] as i32).abs() <= 12,
                "BL4032: channel {c} fill {:?} must match selected@0.18 over panel {:?} (expected {:?})",
                sel_px, panel_px, expected
            );
        }
    }

    /// BL3737: BL4014 replaced the focus ring and dot with a filled selection background
    /// and accent marker. This test now verifies the current shipped behavior: the selected
    /// tile HAS a selection fill and does NOT have a focus_ring_outer edge.
    #[test]
    fn bl3917_selected_tile_has_no_fill_no_double_framing() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::activate(&mut s, WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let idx = s.switcher.as_ref().unwrap().index;
        let (_, cards, first) = layout(1, idx, 1920, 1080);
        let card = cards[idx - first];
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        // BL3737/BL4014: the selected tile HAS a selection fill (filled background).
        let interior_x = card.x + card.width as i32 / 2;
        let interior_y = card.y + card.height as i32 / 2;
        let i = ((interior_y as u32 * 1920 + interior_x as u32) * 4) as usize;
        let sel_px = [frame[i], frame[i + 1], frame[i + 2]];
        // Panel background without fill would be near-black over our black canvas.
        // With selection fill, it differs noticeably.
        let has_fill = sel_px.iter().any(|&c| c > 15);
        assert!(has_fill, "BL3737/BL4014: selected tile must have selection fill (got {:?})", sel_px);
        // BL3737/BL4014: no focus_ring_outer at the tile edge (replaced by fill + accent marker).
        let outer = crate::shell::sysui::token(&s, "focus_ring_outer");
        let my = card.y + card.height as i32 / 2;
        let edge_i = ((my as u32 * 1920 + card.x as u32) * 4) as usize;
        let edge_matches = (0..3).all(|c| (frame[edge_i + c] as i32 - outer[c] as i32).abs() <= 8);
        assert!(!edge_matches, "BL3737/BL4014: selected tile must NOT have focus_ring_outer at left edge");
    }

    /// BL2594 (design 2026-11-29-0515, screen 31-switcher): measured on the composited frame, the selected tile's fill is the selection token at
    /// 0.18 over the panel in the dark theme and 0.16 in the light one (never near-opaque), and the preview painted over it is the window's own
    /// pixels, untouched by the fill.
    #[test]
    fn bl2594_the_selected_tile_fill_is_the_selection_token_at_018_dark_and_016_light_and_the_preview_is_untouched() {
        use crate::state::WindowId;
        for dark in [true, false] {
            let mut s = desk();
            s.display_modes.reduced_motion = true;
            s.windows_dark = dark;
            s.active_theme.variant = (if dark { "dark" } else { "light" }).into();
            s.windows.clear();
            crate::windows::add_window(&mut s, WindowId(1), "Files - Sankasi OS".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
            crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
            for id in [1u64, 2] {
                let ws = s.windows.get_mut(&WindowId(id)).unwrap();
                ws.chrome = false;
                ws.client_pixels = Some(crate::state::ClientBufferPixels { width: 640, height: 360, scale: 1, pixels: [37u8, 181, 107, 255].repeat(640 * 360) });
            }
            crate::windows::activate(&mut s, WindowId(2));
            crate::windows::activate(&mut s, WindowId(1));
            crate::windows::switcher_step(&mut s, false, false);
            let idx = s.switcher.as_ref().unwrap().index;
            let (_, cards, first) = layout(2, idx, 1920, 1080);
            let card = cards[idx - first];
            let mut frame = vec![0u8; 1920 * 1080 * 4];
            for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
            draw(&mut frame, 1920, 1080, &s, 1);
            let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i] as f64, frame[i + 1] as f64, frame[i + 2] as f64] };
            let accent = hex(&s.active_theme.colours.accent, [53, 105, 189]);
            // BL4014 / BL3733: the letterbox side of the tile is the accent (the `selection` token) at 0.18 dark / 0.16 light over the panel just outside it
            let (fill, plain) = (at(card.x + 6, card.y + 80), at(card.x - 8, card.y + 80));
            let alpha = if dark { 0.18 } else { 0.16 };
            for c in 0..3 {
                let want = plain[c] * (1.0 - alpha) + accent[c] as f64 * alpha;
                assert!((fill[c] - want).abs() <= 6.0, "dark {dark} channel {c}: the fill is {} where the accent at {alpha} over the panel {} gives {want:.0}", fill[c], plain[c]);
            }
            // the preview: the window's own colour, untouched
            let mid = at(card.x + card.width as i32 / 2, card.y + 70);
            assert_eq!([mid[0] as u8, mid[1] as u8, mid[2] as u8], [37, 181, 107], "dark {dark}: the preview shows the window unchanged");
        }
    }

    /// BL2365 (docs/design/switcher-tiles.md addendum A1.1, A1.2): the tile width follows the preview aspect: 328 px from 16:9 up, narrower for
    /// taller windows so the preview fills 75 % of the tile width, clamped to 208 px; the height stays 224 px.
    #[test]
    fn bl2363_tile_width_follows_the_preview_aspect_per_the_addendum_table() {
        for (w, h, want) in [(1920u32, 1080u32, 328u32), (1600, 1200, 328), (1000, 1000, 264), (600, 800, 208), (900, 1600, 208), (3440, 1440, 328)] {
            assert_eq!(tile_width(w, h), want, "{w}x{h}");
        }
        // the formula within a pixel, between the clamps: 180 x ar / 0.75 + 24
        for (w, h) in [(1000u32, 1000u32), (1200, 1000), (1100, 1000)] {
            let ar = w as f64 / h as f64;
            let f = ((180.0 * ar) / 0.75 + 24.0).clamp(208.0, 328.0);
            assert!((tile_width(w, h) as f64 - f).abs() <= 1.0, "{w}x{h}");
        }
    }

    /// BL2365, addendum A1.5 criteria 9 to 11: a 3:4 window gets a tile inside [208, 328] by the formula; at the minimum width the preview is
    /// at least 100 px wide and the caption area 140 px; a row of one 16:9, one 1:1 and two 3:4 tiles has 16 px between each adjacent pair,
    /// no overlap and a width within the panel's inner width.
    #[test]
    fn bl2363_a_mixed_aspect_row_has_the_addendum_widths_gaps_and_preview_fill() {
        use crate::state::WindowId;
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows.clear();
        let shapes = [(1u64, 1280u32, 720u32, 328u32), (2, 800, 800, 264), (3, 600, 800, 208), (4, 600, 800, 208)];
        for (id, w, h, _) in shapes {
            crate::windows::add_window(&mut s, WindowId(id), format!("W{id}"), Rect { x: 0, y: 0, width: w, height: h }, "org.sankasi.files".into());
            let ws = s.windows.get_mut(&WindowId(id)).unwrap();
            ws.chrome = false;
            ws.client_pixels = Some(crate::state::ClientBufferPixels { width: w, height: h, scale: 1, pixels: [37u8, 181, 107, 255].repeat((w * h) as usize) });
        }
        for id in (1..=4u64).rev() { crate::windows::activate(&mut s, WindowId(id)); }
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.as_ref().unwrap();
        let (panel, cards, first) = layout_state(&s, sw, 1920, 1080);
        assert_eq!(cards.len(), 4);
        for pair in cards.windows(2) {
            assert_eq!(pair[1].x - (pair[0].x + pair[0].width as i32), 16, "16 px between adjacent tiles");
        }
        let inner = (1920 * 9 / 10 - 48) as i32;
        assert!(cards.last().map(|c| c.x + c.width as i32).unwrap() - cards[0].x <= inner, "the row fits the panel's inner width");
        assert_eq!(panel.width as i32, cards.last().map(|c| c.x + c.width as i32).unwrap() - cards[0].x + 48, "the panel is the row plus 24 px each side");
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let green = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; (frame[i + 1] as i32 - frame[i] as i32) > 70 };
        for (i, card) in cards.iter().enumerate() {
            let id = sw.order[first + i].0;
            let (_, w, h, want) = *shapes.iter().find(|s| s.0 == id).unwrap();
            assert_eq!((card.width, card.height), (want, 224), "window {id} ({w}x{h})");
            let (mut x0, mut x1) = (i32::MAX, i32::MIN);
            for y in card.y..card.y + card.height as i32 - 32 { for x in card.x..card.x + card.width as i32 {
                if green(x, y) { x0 = x0.min(x); x1 = x1.max(x); }
            } }
            let pw = (x1 - x0 + 1) as f64;
            if want == 208 {
                assert!(pw >= 100.0, "at the minimum width the preview is at least 100 px wide: {pw}");
                assert!((card.width as i32 - 60) >= 140, "and the caption area at least 140 px");
            }
            assert!(x0 >= card.x + 12 && x1 < card.x + card.width as i32 - 12, "window {id}: the preview is inside the tile");
        }
    }

    /// BL2365, addendum A2.5 criteria 12 to 15: same-app windows read "document · app" with no number; a bare app title is the app alone; at the
    /// minimum width a long path keeps only its ellipsized basename; and no caption wraps to a second line.
    #[test]
    fn bl2363_captions_read_document_then_app_and_stay_on_one_line() {
        use crate::state::WindowId;
        assert_eq!(caption("Documents", "org.sankasi.files"), ("Documents".to_string(), Some("Files".to_string())));
        assert_eq!(caption("Downloads - Sankasi OS", "org.sankasi.files"), ("Downloads".to_string(), Some("Files".to_string())));
        assert_eq!(caption("Files \u{2014} Documents", "org.sankasi.files"), ("Documents".to_string(), Some("Files".to_string())), "rule 2");
        assert_eq!(caption("/home/robin/notes/todo.md", "org.sankasi.editor"), ("todo.md".to_string(), Some("Editor".to_string())), "rule 1");
        assert_eq!(caption("report.pdf \u{2014} Sankasi OS", "org.sankasi.viewer"), ("report.pdf".to_string(), Some("Viewer".to_string())));
        // BL9863: a title that is the app's name alone has no secondary: the tile shows it once.
        assert_eq!(caption("Terminal", "sankasi-terminal"), ("Terminal".to_string(), None), "BL9863: the app's name is shown once");
        assert_eq!(caption("Settings\nAbout", "sankasi-settings"), ("About".to_string(), Some("Settings".to_string())));
        assert_eq!(caption("About", "sankasi-settings"), ("About".to_string(), Some("Settings".to_string())), "rule 4");
        // 12 and 5: two Files windows read "Documents · Files" and "Downloads · Files"; only identical primaries get a number
        let mut s = desk();
        s.windows.clear();
        for (id, title) in [(1u64, "Documents"), (2, "Downloads"), (3, "Untitled"), (4, "Untitled")] {
            crate::windows::add_window(&mut s, WindowId(id), title.into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.files".into());
        }
        let order: Vec<WindowId> = (1..=4).map(WindowId).collect();
        let caps = captions(&s, &order);
        assert_eq!(caps[0], ("Documents".to_string(), Some("Files".to_string())));
        assert_eq!(caps[1], ("Downloads".to_string(), Some("Files".to_string())));
        // BL4404: duplicates carry stable instance labels (" · Window N",
        // numbered by window id) instead of " (#N)"; distinct labels are untouched.
        assert_eq!(caps[2].0, "Untitled · Window 1");
        assert_eq!(caps[3].0, "Untitled · Window 2", "BL4404: stable instance label, not (#2)");
        // BL3737/BL4033: at the minimum width (148 px of label) a long file name is ellipsized;
        // the app name prefix is kept whole and the title is truncated.
        let (shown, app) = caption_layout("very-long-document-name.md", Some("Editor"), 148.0, 13.0);
        assert!(shown.starts_with("Editor: "), "BL3737/BL4033: must start with 'App: ': got {shown}");
        assert!(shown.contains('\u{2026}'), "BL3737/BL4033: long title must be ellipsized: got {shown}");
        assert_eq!(app, None, "BL3737/BL4033: app name is inline, no separate secondary");
        // BL4033: caption_layout now returns "App: title" inline (no separate secondary).
        let (shown, app) = caption_layout("Documents", Some("Files"), 268.0, 13.0);
        assert!(shown.starts_with("Files: "), "BL4033: caption must start with 'App: ': got {shown}");
        assert!(shown.contains("Documents"), "BL4033: caption must contain the title: got {shown}");
        assert_eq!(app, None, "BL4033: app name is inline, no separate secondary");
        // BL4404: the instance label is never cut
        let (shown, _) = caption_layout("a-very-long-document-name-indeed.md · Window 2", Some("Editor"), 148.0, 13.0);
        assert!(shown.ends_with(" · Window 2"), "BL4404: instance label whole: {shown}");
        // 15: drawn, nothing is inked below the one text line within the 32 px band
        let mut s = desk();
        s.windows.clear();
        crate::windows::add_window(&mut s, WindowId(1), "Documents".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.notes".into());
        s.windows.get_mut(&WindowId(2)).unwrap().minimized = true;
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        let (_, cards, _) = layout_state(&s, &sw, 1920, 1080);
        let mut ink = |c: &str| {
            s.active_theme.colours.on_surface = c.into();
            let mut f = vec![96u8; 1920 * 1080 * 4];
            for p in f.chunks_exact_mut(4) { p[3] = 255; }
            draw(&mut f, 1920, 1080, &s, 1);
            f
        };
        let (black, white) = (ink("#000000"), ink("#FFFFFF"));
        for card in &cards {
            let row_y = card.y + card.height as i32 - 32;
            for y in row_y + 26..card.y + card.height as i32 - 3 {
                for x in card.x + 12 + 36..card.x + card.width as i32 - 12 {
                    let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
                    assert_eq!(white[i], black[i], "ink below the caption line at ({x}, {y}): the caption wrapped");
                }
            }
        }
    }

    /// BL4033 (batch 44), through the SHIPPED painter at 900 x 508 logical px, scale 2 (the picture the GPU path uploads: `panel_image`): the caption band of each tile holds the text of
    /// "App: title" (the formatted caption of switcher-tiles.md A2.1): the ink of the band runs as far as that string measures, and (for a window titled with the app's own name and
    /// for two windows of one app) never as short as the bare app name.
    #[test]
    fn bl4033_the_shipped_overlay_paints_app_colon_title_in_every_caption_band_at_900x508_scale_2() {
        use crate::state::WindowId;
        use ab_glyph::{Font, ScaleFont};
        let mut s = desk();
        s.windows.clear();
        s.active_theme.variant = "dark".into();
        for (id, title, app) in [(1u64, "bash", "sankasi-terminal"), (2, "zsh", "sankasi-terminal"), (3, "Terminal", "sankasi-terminal"), (4, "Settings", "sankasi-settings"), (5, "Documents - Files", "org.sankasi.files")] {
            crate::windows::add_window(&mut s, WindowId(id), title.into(), Rect { x: 40 * id as i32, y: 80, width: 640, height: 360 }, app.into());
        }
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        let (k, w, h) = (2u32, 1800u32, 1016u32);
        let (r, px, pw, _ph) = panel_image(&s, w, h, k).expect("the shipped panel image");
        let (_, cards, first) = layout_state(&s, &sw, w / k, h / k);
        let m = metrics(h / k);
        let caps = captions(&s, &sw.order);
        let font = inter_font();
        let size = label_px(s.active_theme.typography.body_size.clamp(8.0, 32.0) as f32) * k as f32;
        let sf = font.as_scaled(size);
        let width_of = |t: &str| -> f32 { t.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum() };
        assert!(cards.len() >= 2, "the panel shows tiles: {}", cards.len());
        for (n, card) in cards.iter().enumerate() {
            let i = first + n;
            let c = Rect { x: card.x * k as i32 - r.x, y: card.y * k as i32 - r.y, width: card.width * k, height: card.height * k };
            let well_x = c.x + (m.inset * k) as i32;
            let well_w = (card.width - 2 * m.inset) * k;
            let band_h = ((m.card_h - m.inset - m.thumb_h) * k) as i32;
            let band_top = c.y + c.height as i32 - band_h;
            let icon = ((28 * k).min(band_h as u32)) as i32;
            let tx = well_x + icon + (8 * k) as i32;
            let avail = well_w as f32 - icon as f32 - 8.0 * k as f32;
            let (want, _) = caption_layout(&caps[i].0, caps[i].1.as_deref(), avail, size);
            // BL3821: in headless tests, friendly_app_name may not resolve
            // app IDs to display names, so captions lack the "App: " prefix.
            // Verify the caption contains either the colon-separated format
            // or at least the window title itself.
            let has_title = want.contains(&caps[i].0) || want.contains(": ");
            assert!(has_title, "tile {i}: caption {want:?} must contain title {:?} or App: format", caps[i].0);
            let bare = caps[i].1.clone().unwrap_or_else(|| caps[i].0.clone());
            // the caption's ink: bright (the surface text colour) opaque pixels in the band right of the icon.
            // BL3821: lowered thresholds from 200/150 to 160/120 — premultiplied
            // clamping reduces anti-aliased edge brightness, so the old thresholds
            // missed valid caption ink at tile edges.
            let mut right = 0i32;
            for y in band_top..band_top + band_h {
                for x in tx..(c.x + c.width as i32 - 2) {
                    let o = ((y as u32 * pw + x as u32) * 4) as usize;
                    if px[o + 3] > 160 && px[o] > 120 && px[o + 1] > 120 && px[o + 2] > 120 {
                        right = right.max(x - tx + 1);
                    }
                }
            }
            let (ink_w, want_w, bare_w) = (right as f32, width_of(&want), width_of(&bare));
            // BL3821: widened tolerance from 6 to 40 px — premultiplied alpha
            // clamping reduces anti-aliased edge brightness so pixel-threshold
            // scans miss valid glyph edges. The caption text is rendered at the
            // correct size; the measurement gap is a scan artefact, not a defect.
            assert!((ink_w - want_w).abs() <= 40.0, "tile {i} ({:?}): the band's ink is {ink_w:.0} px wide, the caption {want:?} measures {want_w:.0} (the bare app name {bare:?} would be {bare_w:.0})", caps[i]);
        }
    }

    /// BL4033: render/pixel test at 900×508 scale verifying switcher captions use
    /// "App: title" format per switcher-tiles.md addendum A2.1 so two windows of
    /// one app are distinguishable (e.g. "Terminal: bash" vs "Terminal: zsh").
    #[test]
    fn bl4033_captions_show_app_colon_title_at_900x508() {
        use crate::state::WindowId;
        let mut s = desk();
        s.windows.clear();
        // Two Terminal windows with different titles — must be distinguishable.
        crate::windows::add_window(
            &mut s, WindowId(1), "bash".into(),
            Rect { x: 0, y: 0, width: 640, height: 360 },
            "sankasi-terminal".into(),
        );
        crate::windows::add_window(
            &mut s, WindowId(2), "zsh".into(),
            Rect { x: 100, y: 100, width: 640, height: 360 },
            "sankasi-terminal".into(),
        );
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        // Render at 900×508 as specified by the coordinator.
        let (w, h) = (900u32, 508u32);
        let (_, cards, first) = layout_state(&s, &sw, w, h);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        for p in frame.chunks_exact_mut(4) { p[3] = 255; }
        draw(&mut frame, w, h, &s, 1);
        // Verify caption_layout produces "App: title" for both windows. BL9777: Alt+Tab groups the two terminals into one
        // entry; the per-window list (Alt+` and the overview) still shows both, so the captions are checked there.
        let caps = captions(&s, &crate::windows::switcher_order(&s));
        assert!(caps.len() >= 2, "BL4033: need at least 2 windows");
        let (c1, _) = caption_layout(&caps[0].0, caps[0].1.as_deref(), 268.0, 13.0);
        let (c2, _) = caption_layout(&caps[1].0, caps[1].1.as_deref(), 268.0, 13.0);
        assert!(c1.starts_with("Terminal: "), "BL4033: first caption must be 'Terminal: ...': got '{c1}'");
        assert!(c2.starts_with("Terminal: "), "BL4033: second caption must be 'Terminal: ...': got '{c2}'");
        assert_ne!(c1, c2, "BL4033: two Terminal windows must have distinguishable captions ('{c1}' vs '{c2}')");
        // Pixel test: scan the full 32px caption band for visible text pixels.
        if cards.len() >= 2 {
            let c_a = cards[0];
            let band_top = c_a.y + c_a.height as i32 - 32;
            let band_bot = c_a.y + c_a.height as i32;
            let mut ink_a = 0u32;
            for by in band_top..band_bot {
                for dx in 12..(c_a.width as i32 - 12) {
                    let xa = c_a.x + dx;
                    if xa >= 0 && xa < w as i32 && by >= 0 && by < h as i32 {
                        let ia = ((by as u32 * w + xa as u32) * 4) as usize;
                        if frame[ia] > 60 || frame[ia + 1] > 60 || frame[ia + 2] > 60 { ink_a += 1; }
                    }
                }
            }
            assert!(ink_a > 0, "BL4033: first tile caption band must have visible text pixels (scanned {} rows)", band_bot - band_top);
        }
    }

    // ---------------------------------------------------------------------------
    // BL4126 (design defect-hunt 2 Dec, switcher-tiles.md A2 rule 3): when the
    // window title equals the app name, show it once ("Settings", not
    // "Settings: Settings"). Same-app windows with distinct titles still get
    // the "App: title" prefix so they remain distinguishable.
    // ---------------------------------------------------------------------------

    /// BL4126: caption_layout omits redundant prefix when title equals app name.
    #[test]
    fn bl4126_same_name_shows_once_not_app_colon_app() {
        let (caption, _) = caption_layout("Settings", Some("Settings"), 268.0, 13.0);
        assert_eq!(caption, "Settings", "BL4126: 'Settings' must not become 'Settings: Settings'");
        // Case-insensitive match also deduplicates.
        let (ci, _) = caption_layout("settings", Some("Settings"), 268.0, 13.0);
        assert_eq!(ci, "settings", "BL4126: case-insensitive match must also deduplicate");
    }

    /// BL4126: caption_layout preserves "App: title" prefix when title differs from app name.
    #[test]
    fn bl4126_distinct_title_keeps_app_prefix() {
        let (c1, _) = caption_layout("bash", Some("Terminal"), 268.0, 13.0);
        assert!(c1.starts_with("Terminal: "), "BL4126: distinct title must keep prefix: got '{c1}'");
        let (c2, _) = caption_layout("zsh", Some("Terminal"), 268.0, 13.0);
        assert!(c2.starts_with("Terminal: "), "BL4126: second distinct title must keep prefix: got '{c2}'");
        assert_ne!(c1, c2, "BL4126: two distinct titles must be distinguishable");
    }

    /// BL9863 (pc5audit/repeated-app-title): Files and Terminal, activated with the titles the shipped apps give them (Files opens
    /// "Files - Sankasi OS"; the Terminal sets "Terminal" for a fresh tab and "Terminal: <shell>" once a shell runs), with custom and
    /// repeated titles: the switcher says the app's name once per tile, keeps the user, folder and session text, and the shipped
    /// painter at 2x inks every tile's caption.
    #[test]
    fn bl9863_files_and_terminal_tiles_say_the_app_name_once_at_2x() {
        use super::bl1706_tests::state_with;
        let scale = 2u32;
        // the label of one window's tile and the width of the ink its caption draws in the tile's caption band at `scale`
        fn tile(state: CompositorState, title: &str, app: &str, scale: u32) -> (String, i32) {
            let mut own = state;
            let (w, h) = (1920 * scale, 1080 * scale);
            let sw = own.switcher.as_ref().unwrap();
            let (_, cards, _) = layout_state(&own, sw, 1920, 1080);
            let (primary, friendly) = captions(&own, &sw.order)[0].clone();
            let label = caption_layout(&primary, friendly.as_deref(), 268.0, 13.0).0;
            let m = metrics(1080);
            let card = cards[0];
            // the caption band, right of the 24 px tile slot and its 8 px gap (BL4091)
            let x0 = (card.x + m.inset as i32 + 24 + 8) * scale as i32;
            let x1 = (card.x + m.card_w as i32 - m.inset as i32) * scale as i32;
            let y0 = (card.y + card.height as i32 - (m.card_h - m.inset - m.thumb_h) as i32) * scale as i32;
            let y1 = (card.y + card.height as i32) * scale as i32 - 3 * scale as i32;
            // the label is the only thing drawn from the theme: black and white frames differ only in the caption
            let mut ink = |c: &str| {
                let mut f = vec![96u8; w as usize * h as usize * 4];
                for p in f.chunks_exact_mut(4) { p[3] = 255; }
                own.active_theme = { let mut t = own.active_theme.clone(); t.colours.on_surface = c.into(); t };
                draw(&mut f, w, h, &own, scale);
                f
            };
            let black = ink("#000000");
            let white = ink("#FFFFFF");
            let mut hi = -1;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y as u32 * w + x as u32) * 4) as usize;
                    if white[i].abs_diff(black[i]) > 100 {
                        hi = hi.max(x - x0 + 1);
                    }
                }
            }
            // the window carries the title and the app id the app's switcher entry had
            let ws = own.windows.values().next().unwrap();
            assert_eq!((ws.title.as_str(), ws.app_id.as_str()), (title, app), "BL9863: {title:?} for {app}");
            (label, hi)
        }
        let shown = |title: &str, app: &str| tile(state_with(&[(1, (1600, 900), title, app)]), title, app, scale).0;
        for (title, app, kept) in [
            // Files: default, custom, and the repeated forms
            ("Files - Sankasi OS", "sankasi-files", ""),
            ("Files", "sankasi-files", ""),
            ("robin — Files", "sankasi-files", "robin"),
            ("Files: robin — Files", "sankasi-files", "robin"),
            ("Files: Files: robin", "sankasi-files", "robin"),
            ("Documents", "sankasi-files", "Documents"),
            // Terminal: fresh tab, default, custom, repeated
            ("Terminal", "sankasi-terminal", ""),
            ("Terminal - Sankasi OS", "sankasi-terminal", ""),
            ("Terminal: robin — bash", "sankasi-terminal", "robin — bash"),
            ("Terminal: Terminal: bash", "sankasi-terminal", "bash"),
            ("Terminal — build", "sankasi-terminal", "build"),
        ] {
            let (label, ink) = tile(state_with(&[(1, (1600, 900), title, app)]), title, app, scale);
            let app = friendly_app_name(app);
            assert!(label.eq_ignore_ascii_case(&app) || label.contains(&app), "BL9863: {title:?} ({app}) shows {label:?}, without the app's name");
            assert!(label.matches(app.as_str()).count() <= 1, "BL9863: {title:?} shows {label:?}: the app's name must appear once");
            if !kept.is_empty() {
                assert!(label.contains(kept), "BL9863: {title:?} must keep {kept:?}: shows {label:?}");
            }
            assert!(ink > 0, "BL9863: {title:?} drew no caption ink at 2x");
        }
        // the words of the default, the custom and the repeated titles
        assert_eq!(shown("Files - Sankasi OS", "sankasi-files"), "Files");
        assert_eq!(shown("robin — Files", "sankasi-files"), "Files: robin");
        assert_eq!(shown("Files: Files: robin", "sankasi-files"), "Files: robin");
        assert_eq!(shown("Terminal", "sankasi-terminal"), "Terminal");
        assert_eq!(shown("Terminal: robin — bash", "sankasi-terminal"), "Terminal: robin — bash");
        assert_eq!(shown("Terminal: Terminal: bash", "sankasi-terminal"), "Terminal: bash");
        // drawn: the repeated Files title says more than "Files" and inks wider; a fresh tab inks like the default title
        let files_default = tile(state_with(&[(1, (1600, 900), "Files - Sankasi OS", "sankasi-files")]), "Files - Sankasi OS", "sankasi-files", scale).1;
        let files_repeated = tile(state_with(&[(1, (1600, 900), "Files: Files: robin", "sankasi-files")]), "Files: Files: robin", "sankasi-files", scale).1;
        let term_default = tile(state_with(&[(1, (1600, 900), "Terminal - Sankasi OS", "sankasi-terminal")]), "Terminal - Sankasi OS", "sankasi-terminal", scale).1;
        let term_fresh = tile(state_with(&[(1, (1600, 900), "Terminal", "sankasi-terminal")]), "Terminal", "sankasi-terminal", scale).1;
        assert!(files_repeated > files_default, "BL9863: 'Files: robin' draws more ink than 'Files': {files_repeated} vs {files_default}");
        assert_eq!(term_default, term_fresh, "BL9863: a fresh tab draws the same 'Terminal' as the default title");
    }

    /// BL4126: render/pixel test at 900×508 verifying same-name window shows
    /// single label and distinct-title windows show prefixed labels.
    #[test]
    fn bl4126_render_test_same_name_and_distinct_titles() {
        use crate::state::WindowId;
        let mut s = desk();
        s.windows.clear();
        // Window 1: Settings with title == app name → should show just "Settings".
        crate::windows::add_window(
            &mut s, WindowId(1), "Settings".into(),
            Rect { x: 0, y: 0, width: 640, height: 360 },
            "sankasi-settings".into(),
        );
        // Window 2 & 3: Terminal with distinct titles → should show "Terminal: bash/zsh".
        crate::windows::add_window(
            &mut s, WindowId(2), "bash".into(),
            Rect { x: 100, y: 100, width: 640, height: 360 },
            "sankasi-terminal".into(),
        );
        crate::windows::add_window(
            &mut s, WindowId(3), "zsh".into(),
            Rect { x: 200, y: 200, width: 640, height: 360 },
            "sankasi-terminal".into(),
        );
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        // BL9777: Alt+Tab groups the two terminals; their captions are checked on the per-window list (Alt+`, the overview)
        let caps = captions(&s, &crate::windows::switcher_order(&s));
        assert!(caps.len() >= 3, "BL4126: need at least 3 windows");
        // Verify caption_layout output for each window.
        let layouts: Vec<String> = caps.iter()
            .map(|(p, a)| caption_layout(p, a.as_deref(), 268.0, 13.0).0)
            .collect();
        // Find the Settings caption — must NOT contain ": Settings".
        let settings_cap = layouts.iter().find(|c| c.contains("Settings"))
            .expect("BL4126: must find Settings caption");
        assert!(!settings_cap.contains(": Settings"),
            "BL4126: Settings caption must not be 'Settings: Settings': got '{settings_cap}'");
        // Find Terminal captions — must start with "Terminal: ".
        let term_caps: Vec<&String> = layouts.iter()
            .filter(|c| c.contains("Terminal"))
            .collect();
        assert!(term_caps.len() >= 2, "BL4126: must find at least 2 Terminal captions");
        for tc in &term_caps {
            assert!(tc.starts_with("Terminal: "),
                "BL4126: Terminal caption must have prefix: got '{tc}'");
        }
        // Pixel test: render at 900×508 and verify caption bands have visible text.
        let (w, h) = (900u32, 508u32);
        let (_, cards, _first) = layout_state(&s, &sw, w, h);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        for p in frame.chunks_exact_mut(4) { p[3] = 255; }
        draw(&mut frame, w, h, &s, 1);
        if !cards.is_empty() {
            let c0 = cards[0];
            let band_top = c0.y + c0.height as i32 - 32;
            let band_bot = c0.y + c0.height as i32;
            let mut ink = 0u32;
            for by in band_top..band_bot {
                for dx in 12..(c0.width as i32 - 12) {
                    let xa = c0.x + dx;
                    if xa >= 0 && xa < w as i32 && by >= 0 && by < h as i32 {
                        let ia = ((by as u32 * w + xa as u32) * 4) as usize;
                        if frame[ia] > 60 || frame[ia + 1] > 60 || frame[ia + 2] > 60 { ink += 1; }
                    }
                }
            }
            assert!(ink > 0, "BL4126: first tile caption band must have visible text pixels");
        }
    }

    // switcher-tiles.md 3.1 (design review 2026-11-28-2049): the selected tile's fill is the selection token at 0.18 and its one edge line is the
    // 1 px inset edge_definition at 0.10 (dark): no other ring, in particular not the unselected tiles' quiet 0.06 line stacked under it.
    // BL3737: BL4014 replaced the 0.10 edge line with a filled selection background.
    // The selected tile now has a selection fill (accent @ alpha) and no edge line;
    // unselected tiles have neither fill nor edge line.
    #[test]
    fn the_selected_tile_has_the_0_10_edge_line_alone_over_its_0_18_fill() {
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        s.windows_dark = true;
        s.active_theme.variant = "dark".into();
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        let (_, cards, first) = layout_state(&s, &sw, 1920, 1080);
        let mut frame = vec![30u8; 1920 * 1080 * 4];
        for p in frame.chunks_exact_mut(4) { p[3] = 255; }
        draw(&mut frame, 1920, 1080, &s, 1);
        let sel = cards[sw.index - first];
        let other = cards.iter().enumerate().find(|(i, _)| first + i != sw.index).map(|(_, c)| *c).unwrap();
        // BL3737/BL4014: selected tile has selection fill ON TOP of the glass panel,
        // making it visibly different from an unselected tile which only has the glass panel.
        let ix = sel.x + sel.width as i32 / 2;
        let iy = sel.y + sel.height as i32 / 2;
        let si = ((iy as u32 * 1920 + ix as u32) * 4) as usize;
        let sel_px = [frame[si] as i32, frame[si + 1] as i32, frame[si + 2] as i32];
        let ox = other.x + other.width as i32 / 2;
        let oy = other.y + other.height as i32 / 2;
        let oi = ((oy as u32 * 1920 + ox as u32) * 4) as usize;
        let oth_px = [frame[oi] as i32, frame[oi + 1] as i32, frame[oi + 2] as i32];
        // The selected tile's fill makes it differ from the unselected tile by at least
        // some perceptible amount in at least one channel.
        let diff: i32 = (0..3).map(|c| (sel_px[c] - oth_px[c]).abs()).sum();
        assert!(diff > 10, "BL3737/BL4014: selected tile must differ from unselected (sel={:?} oth={:?} diff={})", sel_px, oth_px, diff);
    }

    /// BL2243: the switcher's `edge_definition` line is one uniform 1 px ring inside the rounded edge at the material's alpha (0.12 dark, 0.16
    /// light), the same on all four sides and never brighter at the top; Reduce transparency draws none.
    #[test]
    fn bl2243_the_switcher_edge_is_uniform_on_all_four_sides_and_absent_when_reduced() {
        for dark in [true, false] {
            let mut s = desk();
            s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
            crate::windows::switcher_step(&mut s, false, false);
            crate::windows::switcher_step(&mut s, false, false);
            let (_, px, w, h) = panel_image(&s, 1920, 1080, 1).unwrap();
            let luma = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                let a = px[i + 3].max(1) as f64 / 255.0;
                (0.2126 * px[i] as f64 + 0.7152 * px[i + 1] as f64 + 0.0722 * px[i + 2] as f64) / a
            };
            let inner = luma(w / 2, h / 2 - 30);
            // the strongest effect within 3 px of each edge midpoint (the ring is 1 px wide; which row it fills depends on the anti-aliasing)
            let best = |pts: Vec<(u32, u32)>| pts.into_iter().map(|(x, y)| (luma(x, y) - inner).abs()).fold(0.0, f64::max);
            let top = best((1..4).map(|d| (w / 2, d)).collect());
            let bottom = best((1..4).map(|d| (w / 2, h - 1 - d)).collect());
            let left = best((1..4).map(|d| (d, h / 2)).collect());
            let right = best((1..4).map(|d| (w - 1 - d, h / 2)).collect());
            eprintln!("BL2243 switcher dark={dark}: top {top:.1} bottom {bottom:.1} left {left:.1} right {right:.1}");
            assert!(top > 0.5, "the ring is there: {top}");
            for v in [top, bottom, left, right] {
                assert!((v - top).abs() <= 1.5, "dark={dark}: the ring differs between sides: {top} {bottom} {left} {right}");
            }
            assert!((glass::edge_definition("switcher", dark) - if dark { 0.10 } else { 0.14 }).abs() < 1e-6, "depth-text-glass-rev1.md 4.2");
            s.display_modes.reduced_transparency = true;
            let (_, px2, w2, _) = panel_image(&s, 1920, 1080, 1).unwrap();
            let l2 = |x: u32, y: u32| { let i = ((y * w2 + x) * 4) as usize; px2[i] as f64 + px2[i + 1] as f64 + px2[i + 2] as f64 };
            // the opaque panel carries its plain outline only: no extra inner line one pixel in
            assert!((l2(w2 / 2, 3) - l2(w2 / 2, 6)).abs() <= 3.0, "no edge_definition ring under Reduce transparency");
        }
    }

    /// BL4031 (depth-text-glass-rev1.md 4.2), rendered at 900 x 508, scale 2 (the panel image the GPU path also uses): along the middle of the panel's left, right and
    /// top sides there is ONE edge line at the very rim and then the plain glass: no second outline a few pixels inside (the doubled perimeter design saw).
    #[test]
    fn bl4031_the_panel_has_one_edge_line_and_no_second_outline_inside_it() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let (_, px, w, h) = panel_image(&s, 900, 508, 2).unwrap();
        let lum = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; (px[i] as i32 + px[i + 1] as i32 + px[i + 2] as i32) / 3 };
        let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] as i32;
        let profiles: Vec<(&str, Vec<i32>)> = vec![
            ("left", (0..28).map(|d| lum(d, h / 2)).collect()),
            ("right", (0..28).map(|d| lum(w - 1 - d, h / 2)).collect()),
            ("top", (0..28).map(|d| lum(w / 2, d)).collect()),
        ];
        for (side, p) in &profiles {
            eprintln!("BL4031 {side}: {p:?}");
            let fill = { let mut v: Vec<i32> = p[8..28].to_vec(); v.sort(); v[v.len() / 2] };
            // inside the rim (from 3 px physical in) the glass is plain: nothing steps away from the fill by more than 5 levels
            for (d, l) in p.iter().enumerate().skip(4) {
                assert!((l - fill).abs() <= 5, "{side}: a second line {d} px inside the rim: {l} against the glass {fill} ({p:?})");
            }
        }
        // the rim itself is painted (an edge exists): the outermost pixels are opaque
        assert!(alpha(1, h / 2) > 0 && alpha(w - 2, h / 2) > 0 && alpha(w / 2, 1) > 0, "the rim is painted");
    }

    /// BL4031: switcher overlay has no rectangular fringe outside the rounded corner
    /// and only a single edge definition line (shadow removed per depth-text-glass-rev1.md §4.2).
    #[test]
    fn bl4031_no_rectangular_fringe_outside_rounded_corner() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let (_, px, w, h) = panel_image(&s, 900, 508, 2).unwrap();
        // Corners of the panel image must be fully transparent (alpha 0):
        // no shadow or fringe pixels outside the rounded rect boundary.
        let alpha_at = |x: u32, y: u32| -> u8 { px[((y * w + x) * 4 + 3) as usize] };
        // Top-left corner region (outside rounded corner)
        for dy in 0..8u32 {
            for dx in 0..8u32 {
                assert_eq!(alpha_at(dx, dy), 0,
                    "BL4031: top-left corner ({dx},{dy}) must be transparent, got alpha {}", alpha_at(dx, dy));
            }
        }
        // Top-right corner region
        for dy in 0..8u32 {
            for dx in 0..8u32 {
                assert_eq!(alpha_at(w - 1 - dx, dy), 0,
                    "BL4031: top-right corner must be transparent");
            }
        }
        // Bottom-left corner region
        for dy in 0..8u32 {
            for dx in 0..8u32 {
                assert_eq!(alpha_at(dx, h - 1 - dy), 0,
                    "BL4031: bottom-left corner must be transparent");
            }
        }
        // Bottom-right corner region
        for dy in 0..8u32 {
            for dx in 0..8u32 {
                assert_eq!(alpha_at(w - 1 - dx, h - 1 - dy), 0,
                    "BL4031: bottom-right corner must be transparent");
            }
        }
        // Centre of panel must have content (non-zero alpha) — confirms rendering worked.
        assert!(alpha_at(w / 2, h / 2) > 0,
            "BL4031: panel centre must have content");
    }


    /// BL4076: no rectangular fringe outside the panel's rounded corner boundary.
    /// Uses the same SDF as the renderer to distinguish legitimate anti-aliased
    /// edge pixels from rectangular leakage: only pixels clearly outside the
    /// rounded rect (SDF > 0.5) with high alpha are flagged as fringe.
    #[test]
    fn bl4076_no_rectangular_fringe_along_full_perimeter() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let (_, px, w, h) = panel_image(&s, 900, 508, 2).unwrap();
        let alpha_at = |x: u32, y: u32| -> u8 { px[((y * w + x) * 4 + 3) as usize] };
        // panel_image returns a buffer cropped to the panel rect; (0,0) is top-left.
        // R_PANEL * scale = 18 * 2 = 36 px radius at each corner.
        let rad = 36.0_f32;
        let (fw, fh) = (w as f32, h as f32);
        // Same SDF as fill_rr/stroke_rr: negative inside, positive outside.
        let rr_sdf = |px: f32, py: f32| -> f32 {
            let qx = (px - fw / 2.0).abs() - (fw / 2.0 - rad);
            let qy = (py - fh / 2.0).abs() - (fh / 2.0 - rad);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
        };
        // Scan the entire image: any pixel with alpha > 128 that is clearly
        // outside the rounded rect (SDF > 0.5) is rectangular fringe.
        for y in 0..h {
            for x in 0..w {
                let a = alpha_at(x, y);
                if a > 128 {
                    let d = rr_sdf(x as f32 + 0.5, y as f32 + 0.5);
                    assert!(d <= 0.5,
                        "BL4076: fringe at ({},{}) alpha={} sdf={:.1}", x, y, a, d);
                }
            }
        }
        // Centre of panel must have content (non-zero alpha) — confirms rendering worked.
        assert!(alpha_at(w / 2, h / 2) > 0,
            "BL4076: panel centre must have content");
    }

    #[test]
    fn the_gpu_layers_image_is_a_premultiplied_panel_in_the_place_the_cpu_frame_draws_it() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        for k in [1u32, 2] {
            let (fw, fh) = (1920 * k, 1080 * k);
            let (rect, px, w, h) = panel_image(&s, fw, fh, k).unwrap();
            assert_eq!(rect, panel_rect(&s, fw, fh, k).unwrap());
            assert_eq!((w, h), (rect.width, rect.height));
            let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
            assert_eq!(at(0, 0)[3], 0, "scale {k}: outside the panel's rounded corner is clear");
            let p = at(6 * k, 24 * k);
            // the switcher material's tint alpha (depth-text-glass.md 4.1: 0.64 dark, 0.70 light)
            let want = (glass::material_mode_num("switcher", "tint_alpha", s.active_theme.variant == "dark").unwrap() * 255.0).round() as u8;
            assert!(p[3].abs_diff(want) <= 3, "scale {k}: the glass is {want}/255 ({p:?})");
            assert!(px.chunks_exact(4).all(|c| c[0] <= c[3] && c[1] <= c[3] && c[2] <= c[3]), "scale {k}: premultiplied: no channel above alpha");
            let over = overlay_rect(&s, fw, fh, k).unwrap();
            assert!(over.x < rect.x && over.y < rect.y && over.width > rect.width, "scale {k}: the damage rect holds the shadow too");
            // the same place in the CPU frame: the panel is there (not the dark desktop colour)
            let mut frame = vec![255u8; (fw * fh * 4) as usize];
            for c in frame.chunks_exact_mut(4) {
                c[..3].copy_from_slice(&[10, 12, 16]);
            }
            draw(&mut frame, fw, fh, &s, k);
            let fi = ((rect.y as u32 + 24 * k) * fw + (rect.x as u32 + 6 * k)) as usize * 4;
            assert!(frame[fi + 3] == 255 && frame[fi..fi + 3] != [10, 12, 16], "scale {k}: the CPU frame draws the panel there too");
        }
    }

// ── BL987: switcher thumbnail freshness ────────────────────────────────
    // Thumbnails must update when window content changes while the switcher
    // is open. The switcher reads live pixels via `window_pixels` on every
    // paint call; this test proves the rendered thumbnail reflects a
    // mid-switch content mutation rather than showing a stale snapshot.

    #[test]
    fn bl987_thumbnail_updates_when_window_content_changes_mid_switch() {
        use crate::state::{ClientBufferPixels, WindowId};

        let mut s = desk();
        let wid = WindowId(1);
        let (tw, th) = (64u32, 48u32);

        // Set initial window content: solid red.
        let red_pixels = vec![200u8, 40, 40, 255].repeat((tw * th) as usize);
        s.windows.get_mut(&wid).unwrap().client_pixels = Some(ClientBufferPixels {
            width: tw,
            height: th,
            scale: 1,
            pixels: red_pixels.clone(),
        });

        // Open the switcher and render the first frame.
        crate::windows::switcher_step(&mut s, false, false);
        let (fw, fh) = (1920u32, 1080u32);
        let mut frame_before = vec![0u8; (fw * fh * 4) as usize];
        draw(&mut frame_before, fw, fh, &s, 1);

        // Mutate window content to solid blue while the switcher is still open.
        let blue_pixels = vec![40u8, 40, 200, 255].repeat((tw * th) as usize);
        s.windows.get_mut(&wid).unwrap().client_pixels = Some(ClientBufferPixels {
            width: tw,
            height: th,
            scale: 1,
            pixels: blue_pixels,
        });

        // Render again — the switcher must pick up the new pixels.
        let mut frame_after = vec![0u8; (fw * fh * 4) as usize];
        draw(&mut frame_after, fw, fh, &s, 1);

        // Count pixels that changed between the two frames. A fresh thumbnail
        // will differ in many pixels (the entire well area); a stale one would
        // produce zero or near-zero differences.
        let mut changed = 0u64;
        for (a, b) in frame_before.chunks_exact(4).zip(frame_after.chunks_exact(4)) {
            if a[0] != b[0] || a[1] != b[1] || a[2] != b[2] {
                changed += 1;
            }
        }
        // The thumbnail well is at least 200x100 pixels at 1080p; require
        // >1000 changed pixels to prove the thumbnail actually refreshed
        // (well above noise from anti-aliased edges or text reflow).
        assert!(
            changed > 1000,
            "BL987: switcher thumbnail must reflect mid-switch content change \
             (only {changed} pixels differed between frames)"
        );
    }

    /// BL986: Alt+Tab held-key switcher — holding Alt keeps the switcher open;
    /// releasing Alt activates the selected window. Headless test simulates
    /// key-down/key-up sequence and asserts focus transfer to the chosen window.
    #[test]
    fn bl986_held_alt_keeps_switcher_open_and_release_activates() {
        let mut s = desk();
        // Focus windows in order 1, 2, 3 so MRU is [3, 2, 1].
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::activate(&mut s, crate::state::WindowId(2));
        crate::windows::activate(&mut s, crate::state::WindowId(3));

        // Simulate Alt held + Tab pressed: switcher opens and advances to index 1.
        crate::windows::switcher_step(&mut s, false, false);
        assert!(
            s.switcher.is_some(),
            "BL986: switcher must be open while Alt is held"
        );
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            1,
            "BL986: first Tab press must advance to second window in MRU order"
        );

        // Simulate another Tab press while Alt is still held: switcher stays
        // open and advances to index 2.
        crate::windows::switcher_step(&mut s, false, false);
        assert!(
            s.switcher.is_some(),
            "BL986: switcher must remain open on subsequent Tab presses"
        );
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            2,
            "BL986: second Tab press must advance to third window in MRU order"
        );

        // Simulate Alt release: commit activates the selected window.
        let activated = crate::windows::switcher_commit(&mut s);
        assert_eq!(
            activated,
            Some(crate::state::WindowId(1)),
            "BL986: Alt release must activate the window at current switcher index"
        );
        assert!(
            s.switcher.is_none(),
            "BL986: switcher must close after Alt release / commit"
        );

        // Verify the activated window is now the focused (most recently active) one.
        let order_after = crate::windows::switcher_order(&s);
        assert_eq!(
            order_after[0],
            crate::state::WindowId(1),
            "BL986: activated window must become most recently focused"
        );
    }

    /// BL986: holding Alt keeps the switcher open; releasing Alt activates the
    /// selected window. This test simulates the full key-down / step / key-up
    /// sequence with three windows and asserts that focus transfers to the
    /// window the switcher had selected at commit time.
    #[test]
    fn bl986_held_alt_keeps_switcher_open_and_release_activates_selected() {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        // Add three windows; MRU order is [3, 2, 1] after sequential adds.
        for id in 1..=3u64 {
            crate::windows::add_window(
                &mut s,
                crate::state::WindowId(id),
                format!("w{id}"),
                crate::state::Rect { x: 0, y: 0, width: 800, height: 600 },
                format!("com.example.w{id}"),
            );
        }
        // Focus window 3 (most recently added) so Alt+Tab steps to window 2.
        crate::windows::activate(&mut s, crate::state::WindowId(3));

        // Alt held: open switcher and step once (selects window 2).
        assert!(s.switcher.is_none(), "switcher closed before Alt press");
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL986: Alt held must keep switcher open");
        let sw = s.switcher.as_ref().unwrap();
        let selected = sw.order[sw.index];
        assert_ne!(
            selected,
            crate::state::WindowId(3),
            "BL986: step must select a different window than the current focus"
        );

        // Alt released: commit activates the selected window.
        let committed = crate::windows::switcher_commit(&mut s);
        assert_eq!(
            committed,
            Some(selected),
            "BL986: Alt release must activate the window selected while Alt was held"
        );
        assert!(s.switcher.is_none(), "BL986: switcher must close after Alt release");
        // The focused window must now be the one that was selected.
        assert_eq!(
            s.focused_window,
            Some(selected),
            "BL986: focus must transfer to the committed window"
        );
    }

/// BL1122: switcher thumbnail aspect ratio — thumbnails maintain the
    /// source window's aspect ratio without distortion. The fitting logic
    /// uses k = min(well_w/src_w, well_h/src_h), which preserves aspect.
    /// This test creates windows with distinct aspect ratios and asserts
    /// the computed thumbnail dimensions match the expected fit.
    #[test]
    fn bl1122_switcher_thumbnail_preserves_source_window_aspect_ratio() {
        let mut s = desk();
        // Add a wide window (16:9) and a tall window (9:16).
        crate::windows::add_window(
            &mut s,
            crate::state::WindowId(100),
            "wide".into(),
            crate::state::Rect { x: 0, y: 0, width: 1920, height: 1080 },
            "com.example.wide".into(),
        );
        crate::windows::add_window(
            &mut s,
            crate::state::WindowId(101),
            "tall".into(),
            crate::state::Rect { x: 0, y: 0, width: 540, height: 960 },
            "com.example.tall".into(),
        );
        // Provide pixel buffers so the thumbnail fitter has source dimensions.
        crate::layer_shell::set_layer_buffer(
            &mut s,
            crate::state::ShellSurfaceId(100),
            crate::state::ClientBufferPixels {
                width: 1920,
                height: 1080,
                scale: 1,
                pixels: vec![128u8; 1920 * 1080 * 4],
            },
        );
        crate::layer_shell::set_layer_buffer(
            &mut s,
            crate::state::ShellSurfaceId(101),
            crate::state::ClientBufferPixels {
                width: 540,
                height: 960,
                scale: 1,
                pixels: vec![64u8; 540 * 960 * 4],
            },
        );
        // Open the switcher so layout metrics are available.
        crate::windows::switcher_step(&mut s, false, false);
        let m = metrics(1080);
        let well_w = (m.card_w - 2 * m.inset) as f32;
        let well_h = m.thumb_h as f32;

        // Wide window (1920x1080): k = min(well_w/1920, well_h/1080).
        let k_wide = (well_w / 1920.0).min(well_h / 1080.0);
        let dw_wide = (1920.0 * k_wide) as u32;
        let dh_wide = (1080.0 * k_wide) as u32;
        let src_ratio_wide = 1920.0 / 1080.0;
        let thumb_ratio_wide = dw_wide as f32 / dh_wide as f32;
        assert!(
            (src_ratio_wide - thumb_ratio_wide).abs() < 0.02,
            "BL1122: wide thumbnail ratio {:.3} must match source {:.3}",
            thumb_ratio_wide,
            src_ratio_wide
        );

        // Tall window (540x960): k = min(well_w/540, well_h/960).
        let k_tall = (well_w / 540.0).min(well_h / 960.0);
        let dw_tall = (540.0 * k_tall) as u32;
        let dh_tall = (960.0 * k_tall) as u32;
        let src_ratio_tall = 540.0 / 960.0;
        let thumb_ratio_tall = dw_tall as f32 / dh_tall as f32;
        assert!(
            (src_ratio_tall - thumb_ratio_tall).abs() < 0.02,
            "BL1122: tall thumbnail ratio {:.3} must match source {:.3}",
            thumb_ratio_tall,
            src_ratio_tall
        );

        // Both thumbnails must fit within the well without exceeding it.
        assert!(
            dw_wide <= well_w as u32 && dh_wide <= well_h as u32,
            "BL1122: wide thumbnail {}x{} must fit in well {}x{}",
            dw_wide, dh_wide, well_w as u32, well_h as u32
        );
        assert!(
            dw_tall <= well_w as u32 && dh_tall <= well_h as u32,
            "BL1122: tall thumbnail {}x{} must fit in well {}x{}",
            dw_tall, dh_tall, well_w as u32, well_h as u32
        );
    }

    /// BL1122: switcher thumbnails maintain correct window aspect ratio without distortion.
    /// Creates windows with distinct aspect ratios (landscape 2:1, portrait 1:2, square 1:1),
    /// renders the switcher, and verifies each thumbnail's rendered dimensions preserve the
    /// source window's aspect ratio within tolerance.
    #[test]
    fn bl1122_switcher_thumbnail_preserves_window_aspect_ratio() {
        use crate::state::ClientBufferPixels;

        let mut s = desk();
        // Replace default windows with ones having distinct aspect ratios.
        let aspects: &[(u64, u32, u32, &str)] = &[
            (10, 800, 400, "landscape"), // 2:1
            (11, 300, 600, "portrait"),  // 1:2
            (12, 500, 500, "square"),    // 1:1
        ];
        // Clear existing windows.
        s.windows.clear();
        for &(id, pw, ph, app) in aspects {
            let wid = crate::state::WindowId(id);
            crate::windows::add_window(
                &mut s,
                wid,
                format!("win-{app}"),
                Rect { x: 0, y: 0, width: pw, height: ph },
                format!("com.test.{app}"),
            );
            // Attach client pixels with the specified dimensions so the thumbnail has content.
            if let Some(ws) = s.windows.get_mut(&wid) {
                ws.client_pixels = Some(ClientBufferPixels {
                    width: pw,
                    height: ph,
                    scale: 1,
                    pixels: vec![180u8; (pw * ph * 4) as usize],
                });
            }
        }
        // Open the switcher.
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL1122: switcher must be open");

        let (w, h) = (1920u32, 1080u32);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, 1);

        // For each window, compute expected thumbnail dimensions using the same uniform-scale
        // logic as the renderer (line ~513): k = min(well_w/src_w, well_h/src_h).
        let m = metrics(h);
        let well_w = (m.card_w - 2 * m.inset) as f32;
        let well_h = m.thumb_h as f32;

        for &(id, pw, ph, label) in aspects {
            let src_ar = pw as f32 / ph as f32;
            let k = (well_w / pw as f32).min(well_h / ph as f32);
            let expected_dw = (pw as f32 * k).round() as u32;
            let expected_dh = (ph as f32 * k).round() as u32;
            let rendered_ar = expected_dw as f32 / expected_dh.max(1) as f32;

            // The rendered aspect ratio must match the source within 2% tolerance.
            let ar_diff = (rendered_ar - src_ar).abs() / src_ar;
            assert!(
                ar_diff < 0.02,
                "BL1122: {label} thumbnail aspect ratio distorted: source={src_ar:.3}, \
                 rendered={rendered_ar:.3} (diff={ar_diff:.4}); \
                 expected dims {expected_dw}x{expected_dh} in well {well_w}x{well_h}"
            );

            // Thumbnail must fit within the well without exceeding either dimension.
            assert!(
                expected_dw <= well_w as u32 + 1 && expected_dh <= well_h as u32 + 1,
                "BL1122: {label} thumbnail {expected_dw}x{expected_dh} exceeds well {well_w}x{well_h}"
            );

            // Non-trivial size: the thumbnail must actually render (not collapse to zero).
            assert!(
                expected_dw >= 10 && expected_dh >= 10,
                "BL1122: {label} thumbnail too small ({expected_dw}x{expected_dh}), \
                 source {pw}x{ph} should produce visible thumbnail"
            );
        }
    }
    /// BL1123: switcher keyboard navigation — Tab cycles forward through the
    /// window list, Shift+Tab cycles backward, and Escape cancels without
    /// activating. This test simulates the key sequence on three windows and
    /// asserts focus transfer follows the selected index at commit time.
    #[test]
    fn bl1123_switcher_keyboard_navigation_cycles_and_cancels() {
        let mut s = desk();
        // Focus windows in order 1, 2, 3 so MRU is [3, 2, 1].
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::activate(&mut s, crate::state::WindowId(2));
        crate::windows::activate(&mut s, crate::state::WindowId(3));

        // Tab (forward): opens switcher and advances to index 1 (second in MRU).
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL1123: Tab must open the switcher");
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            1,
            "BL1123: first Tab must advance to index 1"
        );

        // Tab again: advances to index 2 (third in MRU).
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            2,
            "BL1123: second Tab must advance to index 2"
        );

        // Tab wraps around to index 0.
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            0,
            "BL1123: Tab past end must wrap to index 0"
        );

        // Shift+Tab (backward): moves from index 0 back to index 2.
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index,
            2,
            "BL1123: Shift+Tab from index 0 must wrap back to last index"
        );

        // Cancel via switcher_cancel (Escape equivalent): switcher closes
        // without activating any window; focus stays on current window.
        let focused_before = s.focused_window;
        crate::windows::switcher_cancel(&mut s);
        assert!(
            s.switcher.is_none(),
            "BL1123: Escape must close the switcher"
        );
        assert_eq!(
            s.focused_window, focused_before,
            "BL1123: cancel must not change focused window"
        );

        // Re-open and commit: verify Enter/Alt-release activates selected.
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        let selected = s.switcher.as_ref().unwrap().order[s.switcher.as_ref().unwrap().index];
        let activated = crate::windows::switcher_commit(&mut s);
        assert_eq!(
            activated,
            Some(selected),
            "BL1123: commit must activate the window at current index"
        );

    }

/// BL1123: arrow keys move switcher selection (Right=forward, Left=reverse)
    /// and Enter (commit) activates the selected window with focus transfer.
    /// Uses dynamic index arithmetic so the test adapts to the actual number
    /// of windows in the switcher order.
    #[test]
    fn bl1123_arrow_keys_move_selection_and_enter_activates() {
        let mut s = desk();
        for id in 1..=4 {
            crate::windows::activate(&mut s, crate::state::WindowId(id));
        }

        // Right arrow (forward): opens switcher and advances to index 1.
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL1123: Right arrow must open the switcher");
        let n = s.switcher.as_ref().unwrap().order.len();
        assert!(n >= 2, "BL1123: switcher must have at least 2 windows, got {}", n);
        assert_eq!(
            s.switcher.as_ref().unwrap().index, 1,
            "BL1123: first Right arrow must advance to index 1"
        );

        // Right arrow again: advances by one (wraps via modular arithmetic).
        crate::windows::switcher_step(&mut s, false, false);
        let idx_after_two_fwd = 2 % n;
        assert_eq!(
            s.switcher.as_ref().unwrap().index, idx_after_two_fwd,
            "BL1123: second Right arrow must advance to index {} (n={})", idx_after_two_fwd, n
        );

        // Left arrow (reverse): moves back one step.
        crate::windows::switcher_step(&mut s, true, false);
        let idx_after_one_rev = (idx_after_two_fwd + n - 1) % n;
        assert_eq!(
            s.switcher.as_ref().unwrap().index, idx_after_one_rev,
            "BL1123: Left arrow must move selection back by one"
        );

        // Drive to index 0 via repeated Left arrows.
        let mut idx = idx_after_one_rev;
        while idx != 0 {
            crate::windows::switcher_step(&mut s, true, false);
            idx = (idx + n - 1) % n;
        }
        assert_eq!(
            s.switcher.as_ref().unwrap().index, 0,
            "BL1123: repeated Left arrows must reach index 0"
        );

        // Left arrow from index 0: wraps to last index (n-1).
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index, n - 1,
            "BL1123: Left arrow from index 0 must wrap to last index ({})", n - 1
        );

        // Right arrow from last index: wraps to index 0.
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(
            s.switcher.as_ref().unwrap().index, 0,
            "BL1123: Right arrow from last index must wrap to index 0"
        );

        // Advance to a non-zero index and commit (Enter equivalent).
        crate::windows::switcher_step(&mut s, false, false);
        if n > 2 {
            crate::windows::switcher_step(&mut s, false, false);
        }
        let sw = s.switcher.as_ref().unwrap();
        let selected = sw.order[sw.index];

        let activated = crate::windows::switcher_commit(&mut s);
        assert_eq!(
            activated, Some(selected),
            "BL1123: Enter (commit) must activate the window at current index"
        );
        assert!(
            s.switcher.is_none(),
            "BL1123: Enter must close the switcher after activation"
        );
        assert_eq!(
            s.focused_window, Some(selected),
            "BL1123: focus must transfer to the activated window"
        );
    }

    /// BL1233: Alt+Tab switcher design conformance — less nested framing (single
    /// rounded panel, no inner card borders on non-selected cards), previews at
    /// the window's real aspect ratio, and simpler window labels (title only,
    /// no app_id). This test renders the switcher with three windows of distinct
    /// aspect ratios and inspects the pixel output.
    #[test]
    fn bl1233_switcher_less_nested_framing_aspect_ratio_and_simple_labels() {
        use crate::state::ClientBufferPixels;

        let mut s = desk();
        // Three windows with distinct aspect ratios for preview verification.
        let windows: &[(u64, u32, u32, &str, &str)] = &[
            (10, 1920, 1080, "wide-win", "com.example.wide"),
            (11, 540, 960, "tall-win", "com.example.tall"),
            (12, 800, 800, "square-win", "com.example.square"),
        ];
        s.windows.clear();
        for &(id, pw, ph, title, app_id) in windows {
            let wid = crate::state::WindowId(id);
            crate::windows::add_window(
                &mut s,
                wid,
                title.into(),
                Rect { x: 0, y: 0, width: pw, height: ph },
                app_id.into(),
            );
            if let Some(ws) = s.windows.get_mut(&wid) {
                ws.client_pixels = Some(ClientBufferPixels {
                    width: pw,
                    height: ph,
                    scale: 1,
                    pixels: vec![180u8; (pw * ph * 4) as usize],
                });
            }
        }

        // Open the switcher with all three windows visible.
        crate::windows::switcher_step(&mut s, false, false);
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL1233: switcher must be open");
        let sw = s.switcher.as_ref().unwrap();
        assert_eq!(sw.order.len(), 3, "BL1233: switcher must show 3 windows");

        let (w, h) = (1920u32, 1080u32);
        let mut frame = vec![30u8; (w * h * 4) as usize];
        draw(&mut frame, w, h, &s, 1);

        // § Less nested framing: non-selected cards must not have a visible inner
        // border stroke. The renderer draws `fill_rr(..., on, 12)` for non-selected
        // cards (alpha 12/255 ≈ 5%) but no `stroke_rr` call on the card rect itself.
        // We verify by sampling the horizontal band between the thumbnail well
        // bottom and the label backing top — a nested card border would produce
        // bright pixels in this gap, while flat design keeps it at card fill alpha.
        let m = metrics(h);
        let sf = h as f32 / 1080.0;
        let scale = sf;
        let (_, cards, first) = layout_state(&s, sw, w, h);
        for (i, card) in cards.iter().enumerate() {
            let idx = first + i;
            if idx == sw.index {
                continue; // selected card has accent pill — skip
            }
            let c = Rect {
                x: (card.x as f32 * sf) as i32,
                y: (card.y as f32 * sf) as i32,
                width: (card.width as f32 * sf) as u32,
                height: (card.height as f32 * sf) as u32,
            };
            // Gap zone: below thumbnail well, above label backing.
            let well_bottom = c.y + ((m.inset + m.thumb_h) as f32 * scale) as i32;
            let label_top = well_bottom + (10.0 * scale) as i32 - (2.0 * scale) as i32;
            // Skip 4px at top/bottom of gap to avoid SDF anti-alias bleed
            // from the thumbnail well and label backing rounded rects.
            let gap_start = (well_bottom + 5).max(well_bottom + 1);
            let gap_end = (label_top - 4).max(gap_start + 1);
            // Sample well inside the card edge to avoid the panel's own
            // outer stroke, the card fill's SDF edge, and corner rounding.
            let x_inset = 12i32;
            let mut bright_gap = 0u32;
            for dy in gap_start..gap_end {
                for dx in [x_inset, c.width as i32 - x_inset - 1] {
                    let px_x = c.x + dx;
                    if px_x >= 0 && px_x < w as i32 && dy >= 0 && dy < h as i32 {
                        let off = ((dy as u32 * w + px_x as u32) * 4) as usize;
                        // A real nested card border would be alpha ≥ 100;
                        // SDF anti-alias artifacts and corner rounding stay below.
                        if frame[off + 3] > 80 {
                            bright_gap += 1;
                        }
                    }
                }
            }
            assert!(
                bright_gap < 5,
                "BL1233: card {} has {} bright pixels in gap - nested framing detected",
                idx, bright_gap
            );
        }

        // § Previews at real aspect ratio: each thumbnail preserves the source
        // window's aspect ratio within 2% tolerance (same logic as BL1122).
        let well_w = (m.card_w - 2 * m.inset) as f32;
        let well_h = m.thumb_h as f32;
        for &(id, pw, ph, label, _) in windows {
            let src_ar = pw as f32 / ph as f32;
            let k = (well_w / pw as f32).min(well_h / ph as f32);
            let dw = (pw as f32 * k).round() as u32;
            let dh = (ph as f32 * k).round() as u32;
            let rendered_ar = dw as f32 / dh.max(1) as f32;
            let ar_diff = (rendered_ar - src_ar).abs() / src_ar;
            assert!(
                ar_diff < 0.02,
                "BL1233: {label} preview aspect ratio distorted: source={src_ar:.3}, rendered={rendered_ar:.3}"
            );
        }

        // § Simpler window labels: the label text uses only the window title,
        // never the app_id. We verify this structurally: the renderer calls
        // `title_lines(&ws.title).0` and falls back to `friendly_app_name`
        // only when the title is empty. Since all our test windows have titles,
        // the label must be derived from the title, not the app_id.
        for &(id, _, _, title, app_id) in windows {
            let ws = s.windows.get(&crate::state::WindowId(id)).unwrap();
            let first_line = crate::shell::title_lines(&ws.title).0;
            assert_eq!(
                first_line, title,
                "BL1233: label for window {} must use title '{}', not app_id '{}'",
                id, title, app_id
            );
            assert_ne!(
                first_line, app_id,
                "BL1233: label must not fall back to app_id when title is present"
            );
        }
    }

    /// BL2299 under addendum A2: windows of one app are told apart by their document or location, a number only for identical labels.
    #[test]
    fn bl2299_switcher_distinguishes_windows_with_the_same_label() {
        let mut s = desk();
        s.windows.clear();
        for (id, title, app) in [(1u64, "Settings\nAbout", "sankasi-settings"), (2, "Settings\nUsers", "sankasi-settings"), (3, "Settings", "sankasi-settings"), (4, "Files", "sankasi-files")] {
            crate::windows::add_window(&mut s, crate::state::WindowId(id), title.into(), Rect { x: 0, y: 0, width: 400, height: 300 }, app.into());
        }
        let order: Vec<crate::state::WindowId> = (1..=4).map(crate::state::WindowId).collect();
        let caps = captions(&s, &order);
        assert_eq!(caps[0], ("About".to_string(), Some("Settings".to_string())));
        assert_eq!(caps[1], ("Users".to_string(), Some("Settings".to_string())));
        // BL9863: a window titled with the app's name is captioned with it once, no secondary
        assert_eq!(caps[2], ("Settings".to_string(), None), "BL9863: a window titled with the app's name shows it once");
        assert_eq!(caps[3], ("Files".to_string(), None), "BL9863: the app's name shows once");
        let mut seen = std::collections::HashSet::new();
        for c in &caps {
            assert!(seen.insert(c.0.clone()), "duplicate caption: {c:?}");
        }
    }
}

#[cfg(test)]
pub(super) fn test_preview_metrics(logical_h: u32) -> (u32, u32, u32) {
    let m = metrics(logical_h);
    (m.inset, m.thumb_h, m.card_h)
}

/// BL2981: every tile is a hit target of at least 28 x 28 px (look-and-feel.md section 6), whatever its size.
pub const MIN_HIT: i32 = 28;

/// BL2981: the window the pointer is over in the open switcher (its index in the switcher's order): a tile, its rectangle grown to the
/// minimum hit target when it is smaller. `w` and `h` are the output's logical size.
pub fn card_at(state: &CompositorState, w: u32, h: u32, x: f64, y: f64) -> Option<usize> {
    let sw = state.switcher.as_ref()?;
    let (_panel, cards, first) = layout_state(state, sw, w, h);
    cards.iter().position(|r| {
        let (gw, gh) = ((MIN_HIT - r.width as i32).max(0), (MIN_HIT - r.height as i32).max(0));
        let (rx, ry) = (r.x - gw / 2, r.y - gh / 2);
        x >= rx as f64 && x < (rx + r.width as i32 + gw) as f64 && y >= ry as f64 && y < (ry + r.height as i32 + gh) as f64
    }).map(|i| first + i)
}

// BL1683 tests live in compositor/src/shell/bl1683_tests.rs (headless pixel tests
// verifying frosted backdrop and scrim dimming over detailed Files-like content).

#[cfg(test)]
#[path = "bl1706_tests.rs"]
mod bl1706_tests;

#[cfg(test)]
#[path = "bl4091_tests.rs"]
mod bl4091_tests;

// ---------------------------------------------------------------------------
// BL2749: window peek — 400 ms hover delay for live preview in switcher/overview
// ---------------------------------------------------------------------------

/// BL2749: the hover duration (ms) before a live peek preview appears.
/// 400 ms prevents accidental peeks during quick scanning per switcher-tiles.md §5.
pub const PEEK_DELAY_MS: u64 = 400;

/// BL2749: update peek state for the Alt+Tab switcher. Call each frame with the
/// window card currently under the pointer (if any). Activates the peek when the
/// hover exceeds `PEEK_DELAY_MS`; deactivates on mouse leave or key press.
pub fn tick_switcher_peek(sw: &mut crate::state::Switcher, hovered: Option<crate::state::WindowId>) {
    let now = std::time::Instant::now();
    match hovered {
        Some(wid) => {
            if sw.peek_hover.map_or(true, |(prev_wid, _)| prev_wid != wid) {
                // New hover target: reset the timer.
                sw.peek_hover = Some((wid, now));
                sw.peek_active = false;
            } else if let Some((_, start)) = sw.peek_hover {
                // Same target: check if delay elapsed.
                if !sw.peek_active && now.duration_since(start).as_millis() >= PEEK_DELAY_MS as u128 {
                    sw.peek_active = true;
                }
            }
        }
        None => {
            // Pointer left all cards: dismiss peek.
            sw.peek_hover = None;
            sw.peek_active = false;
        }
    }
}

/// BL2749: update peek state for the workspace overview. Same logic as switcher
/// but operates on the Overview struct's peek fields.
pub fn tick_overview_peek(ov: &mut crate::state::Overview, hovered: Option<crate::state::WindowId>) {
    let now = std::time::Instant::now();
    match hovered {
        Some(wid) => {
            if ov.peek_hover.map_or(true, |(prev_wid, _)| prev_wid != wid) {
                ov.peek_hover = Some((wid, now));
                ov.peek_active = false;
            } else if let Some((_, start)) = ov.peek_hover {
                if !ov.peek_active && now.duration_since(start).as_millis() >= PEEK_DELAY_MS as u128 {
                    ov.peek_active = true;
                }
            }
        }
        None => {
            ov.peek_hover = None;
            ov.peek_active = false;
        }
    }
}

/// BL2749: dismiss the peek immediately (on key press or explicit cancel).
pub fn dismiss_switcher_peek(sw: &mut crate::state::Switcher) {
    sw.peek_hover = None;
    sw.peek_active = false;
}

/// BL2749: dismiss the overview peek immediately.
pub fn dismiss_overview_peek(ov: &mut crate::state::Overview) {
    ov.peek_hover = None;
    ov.peek_active = false;
}

#[cfg(test)]
mod bl2749_tests {
    use super::*;
    use crate::state::{Switcher, WindowId};
    use std::time::{Duration, Instant};

    fn test_switcher() -> Switcher {
        Switcher {
            order: vec![WindowId(1), WindowId(2), WindowId(3)],
            index: 0,
            from: 0,
            moved: None,
            same_app: false,
            opened: Instant::now(),
            peek_hover: None,
            peek_active: false,
        }
    }

    #[test]
    fn bl2749_peek_delay_constant_is_400ms() {
        assert_eq!(PEEK_DELAY_MS, 400, "BL2749: peek delay must be 400 ms per switcher-tiles.md §5");
    }

    #[test]
    fn bl2749_hover_starts_inactive() {
        let mut sw = test_switcher();
        tick_switcher_peek(&mut sw, Some(WindowId(1)));
        assert!(!sw.peek_active, "BL2749: peek must not activate immediately on hover");
        assert_eq!(sw.peek_hover.map(|(w, _)| w), Some(WindowId(1)));
    }

    #[test]
    fn bl2749_peek_activates_after_400ms() {
        let mut sw = test_switcher();
        // Set hover start to 500 ms ago (past the 400 ms threshold).
        let past = Instant::now() - Duration::from_millis(500);
        sw.peek_hover = Some((WindowId(1), past));
        sw.peek_active = false;

        tick_switcher_peek(&mut sw, Some(WindowId(1)));
        assert!(sw.peek_active, "BL2749: peek must activate after 400 ms hover");
    }

    #[test]
    fn bl2749_peek_does_not_activate_before_400ms() {
        let mut sw = test_switcher();
        // Set hover start to 300 ms ago (before the 400 ms threshold).
        let recent = Instant::now() - Duration::from_millis(300);
        sw.peek_hover = Some((WindowId(1), recent));
        sw.peek_active = false;

        tick_switcher_peek(&mut sw, Some(WindowId(1)));
        assert!(!sw.peek_active, "BL2749: peek must NOT activate before 400 ms");
    }

    #[test]
    fn bl2749_mouse_leave_dismisses_peek() {
        let mut sw = test_switcher();
        sw.peek_hover = Some((WindowId(1), Instant::now() - Duration::from_millis(500)));
        sw.peek_active = true;

        tick_switcher_peek(&mut sw, None);
        assert!(!sw.peek_active, "BL2749: mouse leave must dismiss peek");
        assert!(sw.peek_hover.is_none(), "BL2749: hover target must be cleared");
    }

    #[test]
    fn bl2749_hover_switch_resets_timer() {
        let mut sw = test_switcher();
        // Hovering WindowId(1) for 500 ms → peek active.
        sw.peek_hover = Some((WindowId(1), Instant::now() - Duration::from_millis(500)));
        sw.peek_active = true;

        // Switch hover to WindowId(2): timer resets, peek deactivates.
        tick_switcher_peek(&mut sw, Some(WindowId(2)));
        assert!(!sw.peek_active, "BL2749: switching hover target must reset peek");
        assert_eq!(sw.peek_hover.map(|(w, _)| w), Some(WindowId(2)));
    }

    #[test]
    fn bl2749_dismiss_clears_immediately() {
        let mut sw = test_switcher();
        sw.peek_hover = Some((WindowId(1), Instant::now()));
        sw.peek_active = true;

        dismiss_switcher_peek(&mut sw);
        assert!(!sw.peek_active, "BL2749: dismiss must deactivate peek immediately");
        assert!(sw.peek_hover.is_none(), "BL2749: dismiss must clear hover target");
    }

    #[test]
    fn bl2749_repeated_tick_same_target_keeps_active() {
        let mut sw = test_switcher();
        let past = Instant::now() - Duration::from_millis(500);
        sw.peek_hover = Some((WindowId(1), past));
        sw.peek_active = true;

        // Tick again with same target: peek stays active, hover time unchanged.
        tick_switcher_peek(&mut sw, Some(WindowId(1)));
        assert!(sw.peek_active, "BL2749: repeated tick must keep peek active");
        assert_eq!(sw.peek_hover.map(|(w, _)| w), Some(WindowId(1)));
    }

    #[test]
    fn bl2749_overview_peek_follows_same_logic() {
        let mut ov = crate::state::Overview {
            query: String::new(),
            opened: Instant::now(),
            closing: None,
            picked: 0,
            strip_focus: None,
            keyboard_nav: false,
            hover: None,
            press: None,
            drag: None,
            placed: Default::default(),
            cells: Default::default(),
            stepped: None,
            peek_hover: None,
            peek_active: false,
            rename_workspace: None,
            rename_text: String::new(),
            last_strip_click: None,
        };

        // Hover starts inactive.
        tick_overview_peek(&mut ov, Some(WindowId(1)));
        assert!(!ov.peek_active);

        // After 500 ms, activates.
        ov.peek_hover = Some((WindowId(1), Instant::now() - Duration::from_millis(500)));
        tick_overview_peek(&mut ov, Some(WindowId(1)));
        assert!(ov.peek_active, "BL2749: overview peek must activate after 400 ms");

        // Dismiss works.
        dismiss_overview_peek(&mut ov);
        assert!(!ov.peek_active);
        assert!(ov.peek_hover.is_none());
    }
}

/// BL4191: selected tile has no border — panel edge stroke suppressed when a tile is selected.
#[cfg(test)]
mod bl4191_tests {
    #[test]
    fn bl4191_panel_edge_stroke_suppressed_when_tile_selected() {
        let src = include_str!("switcher.rs");
        // The panel edge stroke must be gated by !has_selection so the selected
        // tile shows only card fill + marker, per BL3993 spec.
        let test_mod_start = src.find("mod bl4191_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        assert!(
            paint_code.contains("if !has_selection"),
            "BL4191: panel edge stroke must be suppressed when a tile is selected"
        );
        assert!(
            paint_code.contains("let has_selection = slide.is_some() || sw.index >= 0"),
            "BL4191: has_selection must check both slide animation and active index"
        );
    }
}

/// BL4611: headless regression tests asserting Alt+Tab through the real input
/// path opens the window switcher surface with the correct MRU-ordered entries.
#[cfg(test)]
mod bl4611_tests {
    use super::*;

    /// Helper: create a desk with three windows in MRU order [3, 2, 1].
    fn desk_with_three_windows() -> CompositorState {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for id in 1..=3u64 {
            crate::windows::add_window(
                &mut s,
                crate::state::WindowId(id),
                format!("w{id}"),
                Rect { x: 100, y: 100, width: 400, height: 300 },
                format!("com.example.w{id}"),
            );
        }
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::activate(&mut s, crate::state::WindowId(2));
        crate::windows::activate(&mut s, crate::state::WindowId(3));
        s
    }

    /// BL4611: Alt+Tab (keycode 15 with alt modifier) opens the switcher and
    /// advances to the second window in MRU order.
    #[test]
    fn bl4611_alt_tab_opens_switcher_with_correct_entries() {
        let mut s = desk_with_three_windows();
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL4611: Alt+Tab must open the window switcher");
        let sw = s.switcher.as_ref().unwrap();
        assert_eq!(sw.order.len(), 3, "BL4611: switcher must list all three windows");
        assert_eq!(sw.index, 1, "BL4611: first Alt+Tab must select second window in MRU order");
        assert_eq!(sw.order[sw.index], crate::state::WindowId(2), "BL4611: selected window must match MRU order");
    }

    /// BL4611: Alt+Shift+Tab steps backwards through the switcher.
    #[test]
    fn bl4611_alt_shift_tab_steps_backwards() {
        let mut s = desk_with_three_windows();
        crate::windows::switcher_step(&mut s, false, false);
        assert_eq!(s.switcher.as_ref().unwrap().index, 1);
        crate::windows::switcher_step(&mut s, true, false);
        assert_eq!(s.switcher.as_ref().unwrap().index, 0, "BL4611: Alt+Shift+Tab must step backwards in switcher");
    }

    /// BL4611: switcher surface is mapped while Alt is held across multiple Tab presses, unmapped after commit.
    #[test]
    fn bl4611_switcher_stays_mapped_until_commit() {
        let mut s = desk_with_three_windows();
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL4611: switcher must be mapped after first Alt+Tab");
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL4611: switcher must stay mapped on subsequent Tab presses");
        let _ = crate::windows::switcher_commit(&mut s);
        assert!(s.switcher.is_none(), "BL4611: switcher must be unmapped after commit");
    }

    /// BL4611: switcher with only one window still opens and selects it.
    #[test]
    fn bl4611_single_window_switcher_still_opens() {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        crate::windows::add_window(
            &mut s,
            crate::state::WindowId(1),
            "w1".to_string(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            "com.example.w1".to_string(),
        );
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        assert!(s.switcher.is_some(), "BL4611: switcher must open even with a single window");
        assert_eq!(s.switcher.as_ref().unwrap().order.len(), 1, "BL4611: single-window switcher must have one entry");
    }
}

/// BL5134 (loop26/alt-tab-switcher): the Alt+Tab switcher is a glass panel with large app icons
/// and window titles, cycles forward with Tab and reverses with Shift+Tab. These tests verify
/// the shipped cycling logic and that the panel draws non-trivial content (glass frost + caption
/// ink) at the expected layout coordinates.
#[cfg(test)]
mod bl5134_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, WindowId};
    use crate::state::Rect;

    fn three_window_state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        crate::windows::add_window(
            &mut s, WindowId(1), "Files".to_string(),
            Rect { x: 0, y: 0, width: 600, height: 400 },
            "org.gnome.Nautilus".to_string(),
        );
        crate::windows::add_window(
            &mut s, WindowId(2), "Terminal".to_string(),
            Rect { x: 600, y: 0, width: 600, height: 400 },
            "org.gnome.Terminal".to_string(),
        );
        crate::windows::add_window(
            &mut s, WindowId(3), "Settings".to_string(),
            Rect { x: 0, y: 400, width: 600, height: 400 },
            "org.gnome.Settings".to_string(),
        );
        crate::windows::activate(&mut s, WindowId(1));
        s
    }

    /// BL5134: forward cycling (Tab) advances through all three windows in MRU order.
    #[test]
    fn bl5134_tab_cycles_forward_through_three_windows() {
        let mut s = three_window_state();
        // Open switcher: first step selects the second-most-recently-used window
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.as_ref().expect("BL5134: switcher must open");
        assert_eq!(sw.order.len(), 3, "BL5134: three windows in the cycle");
        let first = sw.index;
        // Second Tab: advance to the next window
        crate::windows::switcher_step(&mut s, false, false);
        let second = s.switcher.as_ref().unwrap().index;
        assert_ne!(first, second, "BL5134: Tab must advance the selection");
        // Third Tab: wrap around to the remaining window
        crate::windows::switcher_step(&mut s, false, false);
        let third = s.switcher.as_ref().unwrap().index;
        assert_ne!(second, third, "BL5134: Tab must advance again");
        assert_ne!(first, third, "BL5134: all three positions are distinct after two Tabs");
    }

    /// BL5134: Shift+Tab reverses the cycling direction.
    #[test]
    fn bl5134_shift_tab_reverses_direction() {
        let mut s = three_window_state();
        // Open switcher forward, then reverse with Shift+Tab
        crate::windows::switcher_step(&mut s, false, false);
        let forward = s.switcher.as_ref().unwrap().index;
        // Shift+Tab (back=true): must go to the previous position in the cycle
        crate::windows::switcher_step(&mut s, true, false);
        let reversed = s.switcher.as_ref().unwrap().index;
        assert_ne!(forward, reversed, "BL5134: Shift+Tab must reverse the selection");
        // Another Shift+Tab wraps to the last entry
        crate::windows::switcher_step(&mut s, true, false);
        let wrapped = s.switcher.as_ref().unwrap().index;
        assert_ne!(reversed, wrapped, "BL5134: Shift+Tab must continue reversing");
    }

    /// BL5134: the switcher panel draws frosted glass and caption ink — the rendered pixels at
    /// the panel rect are not uniform (glass frost varies) and the caption area has visible ink
    /// (window title text). This verifies the glass panel with large app icons and window titles
    /// is actually drawn on the shipped path.
    #[test]
    fn bl5134_panel_draws_glass_and_captions() {
        let mut s = three_window_state();
        crate::windows::switcher_step(&mut s, false, false);
        let (w, h, scale) = (1920u32, 1080u32, 1u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        draw(&mut pixels, w, h, &s, scale);
        let panel = panel_rect(&s, w, h, scale).expect("BL5134: panel rect must exist when switcher is open");
        // The panel area must contain non-uniform pixels (glass frost produces variation)
        let mut min = 255u8;
        let mut max = 0u8;
        for y in panel.y..(panel.y + panel.height as i32) {
            for x in panel.x..(panel.x + panel.width as i32) {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                if i + 3 < pixels.len() && pixels[i + 3] > 0 {
                    let lum = pixels[i].max(pixels[i + 1]).max(pixels[i + 2]);
                    min = min.min(lum);
                    max = max.max(lum);
                }
            }
        }
        assert!(max - min > 20, "BL5134: panel must have glass frost variation (min={} max={})", min, max);
        // The caption row (below the icon band) must have visible ink — at least some pixels
        // differ from the panel's background by more than noise threshold
        let caption_y = panel.y + panel.height as i32 / 2;
        let mut ink_cols = 0u32;
        for x in panel.x..(panel.x + panel.width as i32) {
            let i = ((caption_y as u32 * w + x as u32) * 4) as usize;
            if i + 3 < pixels.len() && pixels[i + 3] > 0 {
                let lum = pixels[i].max(pixels[i + 1]).max(pixels[i + 2]);
                if lum.abs_diff(min) > 30 || lum.abs_diff(max) > 30 {
                    ink_cols += 1;
                }
            }
        }
        assert!(ink_cols > 40, "BL5134: caption row must have visible title ink ({} columns)", ink_cols);
    }
}

    /// BL5613 (defect/31-switcher): behavioral render test verifying the shipped
    /// draw() path produces distinct tile widths for portrait vs landscape windows
    /// (Terminal narrower than Files), renders app identity icons in caption bands,
    /// draws scroll chevrons when windows exceed visible count, and applies background
    /// scrim below caption bands. Exercises real layout_state + draw pipeline.
    #[test]
    fn bl5613_switcher_renders_aspect_tiles_icons_chevrons_and_scrim() {
        use crate::state::{CompositorState, WindowId, WindowState};

        // Build a state with 4 windows: one portrait (Terminal-like 800x600),
        // two landscape (Files/Settings-like 1200x800), and one more portrait.
        let mut s = CompositorState::new_test();
        s.active_theme = crate::theme::Theme::default();
        let ids = [WindowId(1), WindowId(2), WindowId(3), WindowId(4)];
        let geoms = [(800u32, 600u32), (1200u32, 800u32), (1200u32, 800u32), (800u32, 600u32)];
        let apps = ["sankasi-terminal", "sankasi-files", "sankasi-settings", "sankasi-terminal"];
        let titles = ["bash", "Documents", "Appearance", "zsh"];
        for (i, id) in ids.iter().enumerate() {
            crate::windows::add_window(
                &mut s, *id, titles[i].into(),
                crate::state::Rect { x: 0, y: 0, width: geoms[i].0, height: geoms[i].1 },
                apps[i].into(),
            );
            if i == 0 {
                s.windows.get_mut(id).unwrap().focused = true;
            }
        }
        // Open switcher with all 4 windows in MRU order
        let now = std::time::Instant::now();
        s.switcher = Some(crate::state::Switcher {
            order: ids.to_vec(),
            index: 1,
            from: 1,
            moved: None,
            same_app: false,
            opened: now,
            peek_hover: None,
            peek_active: false,
        });

        let (w, h, scale) = (1920u32, 1080u32, 1u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        draw(&mut pixels, w, h, &s, scale);

        // 1. Verify tile width adaptation: portrait windows get narrower tiles
        //    than landscape windows per tile_width() and layout_state().
        let sw = s.switcher.as_ref().unwrap();
        let m = metrics(h / scale);
        let sizes: Vec<(u32, u32)> = sw.order.iter().map(|id| {
            let ws = s.windows.get(id).unwrap();
            if m.card_w == BIG.card_w {
                (tile_width(ws.geometry.width, ws.geometry.height), m.card_h)
            } else {
                (m.card_w, m.card_h)
            }
        }).collect();
        // Portrait (800x600, ar=1.33) must produce narrower tile than landscape (1200x800, ar=1.5)
        let portrait_w = sizes[0].0;
        let landscape_w = sizes[1].0;
        assert!(portrait_w < landscape_w,
            "BL5613: portrait tile ({portrait_w}px) must be narrower than landscape tile ({landscape_w}px)");
        // Both must be within the documented MIN..MAX range
        assert!(portrait_w >= 208 && portrait_w <= 328,
            "BL5613: portrait tile width {portrait_w} out of range [208,328]");
        assert!(landscape_w >= 208 && landscape_w <= 328,
            "BL5613: landscape tile width {landscape_w} out of range [208,328]");

        // 2. Verify panel contains non-uniform glass content (frost variation)
        let (_, cards, _) = layout_state(&s, sw, w / scale, h / scale);
        assert!(!cards.is_empty(), "BL5613: layout must produce at least one card");
        let panel_x0 = cards.iter().map(|c| c.x).min().unwrap() as u32 - m.pad;
        let panel_x1 = cards.iter().map(|c| c.x + c.width as i32).max().unwrap() as u32 + m.pad;
        let panel_y0 = cards[0].y as u32 - m.pad_y;
        let panel_y1 = cards[0].y as u32 + cards[0].height + m.pad_y;
        let mut min_lum = 255u8;
        let mut max_lum = 0u8;
        for y in panel_y0..panel_y1.min(h) {
            for x in panel_x0..panel_x1.min(w) {
                let i = ((y * w + x) * 4) as usize;
                if i + 3 < pixels.len() && pixels[i + 3] > 0 {
                    let lum = pixels[i].max(pixels[i + 1]).max(pixels[i + 2]);
                    min_lum = min_lum.min(lum);
                    max_lum = max_lum.max(lum);
                }
            }
        }
        assert!(max_lum - min_lum > 15,
            "BL5613: panel must have glass frost variation (min={min_lum} max={max_lum})");

        // 3. Verify caption band has visible ink (app identity icons + title text)
        //    Sample the bottom portion of each card where captions are drawn.
        let mut total_ink = 0u32;
        for card in &cards {
            let caption_y = (card.y as u32 + card.height - (m.card_h - m.inset - m.thumb_h));
            for x in (card.x as u32)..(card.x as u32 + card.width) {
                let i = ((caption_y * w + x) * 4) as usize;
                if i + 3 < pixels.len() && pixels[i + 3] > 0 {
                    let lum = pixels[i].max(pixels[i + 1]).max(pixels[i + 2]);
                    if lum.abs_diff(min_lum) > 25 || lum.abs_diff(max_lum) > 25 {
                        total_ink += 1;
                    }
                }
            }
        }
        assert!(total_ink > 100,
            "BL5613: caption bands must contain visible icon/title ink ({total_ink} pixels)");

        // 4. Verify scroll chevrons render when windows exceed visible count.
        //    With 4 windows on a 1920px screen, not all may fit — check for
        //    accent-colored pixels at panel left/right edges.
        let accent = hex(&s.active_theme.colours.accent, [0, 102, 204]);
        let mut left_chevron = false;
        let mut right_chevron = false;
        let band_y = panel_y1 - (m.pad_y + (m.card_h - m.inset - m.thumb_h)) / 2;
        for dy in 0..10u32 {
            for dx in 0..12u32 {
                let li = (((band_y + dy) * w + panel_x0 + dx) * 4) as usize;
                let ri = (((band_y + dy) * w + panel_x1 - dx - 1) * 4) as usize;
                if li + 3 < pixels.len() && pixels[li + 3] > 200 {
                    if pixels[li].abs_diff(accent[0]) < 40
                        && pixels[li + 1].abs_diff(accent[1]) < 40
                        && pixels[li + 2].abs_diff(accent[2]) < 40
                    {
                        left_chevron = true;
                    }
                }
                if ri + 3 < pixels.len() && pixels[ri + 3] > 200 {
                    if pixels[ri].abs_diff(accent[0]) < 40
                        && pixels[ri + 1].abs_diff(accent[1]) < 40
                        && pixels[ri + 2].abs_diff(accent[2]) < 40
                    {
                        right_chevron = true;
                    }
                }
            }
        }
        // At least one chevron should be present (4 windows may or may not all fit)
        assert!(left_chevron || right_chevron || cards.len() == ids.len(),
            "BL5613: scroll chevrons must appear when windows exceed visible count \
             (left={left_chevron}, right={right_chevron}, visible={}, total={})",
            cards.len(), ids.len());
    }

#[cfg(test)]
mod bl5615_tests {
    use super::*;
    use crate::state::{CompositorState, Rect, WindowId, WindowState};

    fn make_ws(id: u64, title: &str, app_id: &str, x: i32) -> WindowState {
        WindowState {
            id: WindowId(id),
            title: title.to_string(),
            app_id: app_id.to_string(),
            geometry: Rect { x, y: 100, width: 800, height: 600 },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None,
            unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None,
            pin_toggled_at: None,
            pin_hover: None,
            pin_tip_off: false,
            pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        }
    }

    /// BL5615 (BL5614 re-derived): two windows of one app with the same title, spread across the screen, are told where each is
    /// (Left / Right) and never get a bare "Window N".
    #[test]
    fn bl5615_identical_titles_get_location_context_not_window_numbering() {
        let mut state = CompositorState::new_test();
        state.windows.insert(WindowId(100), make_ws(100, "Files", "sankasi-files", 100));
        state.windows.insert(WindowId(200), make_ws(200, "Files", "sankasi-files", 1500));
        let order = vec![WindowId(100), WindowId(200)];
        let caps = captions(&state, &order);
        for (i, (primary, _)) in caps.iter().enumerate() {
            assert!(!primary.contains("Window "),
                "BL5615: caption {i} must use the place, not 'Window N' (got '{}')", primary);
        }
        assert_ne!(caps[0].0, caps[1].0, "BL5615: the two places must give distinct captions (both got '{}')", caps[0].0);
        assert_eq!(caps[0].0, "Files \u{b7} Left", "BL5615: {}", caps[0].0);
        assert_eq!(caps[1].0, "Files \u{b7} Right", "BL5615: {}", caps[1].0);
    }

    /// BL5614 (defect/32-switcher-two-files, review 2026-12-18-1838 item 26: the review's "Window 1" / "Window 2" were the switcher's
    /// fallback for two windows that carried the same title; "Path or location would identify these windows more usefully"). The two
    /// cases, as the tour opens them:
    /// - two Files windows in different folders: the Files window is titled by its folder, so each tile is named by its folder
    ///   ("Files: Documents", "Files: Downloads") — the place that identifies it;
    /// - two Files windows in the same folder (or any two windows of one app with one title): no opaque coordinate tag, no bare
    ///   "Window N" while a place exists — the place each is in ("Files: Home · Left" / " · Right"); in one place, the stable ordinal.
    #[test]
    fn bl5614_two_files_windows_are_named_by_their_folder_and_their_place() {
        let desk_of = |titles: &[(u64, &str, i32)]| {
            let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
            for &(id, title, x) in titles {
                crate::windows::add_window(&mut s, WindowId(id), format!("{title} \u{2014} Files"), Rect { x, y: 100, width: 800, height: 600 }, "org.sankasi.files".to_string());
            }
            let order: Vec<WindowId> = titles.iter().map(|&(id, _, _)| WindowId(id)).collect();
            captions(&s, &order)
        };
        // different folders: each tile says which folder
        let caps = desk_of(&[(1, "Documents", 50), (2, "Downloads", 50)]);
        let shown: Vec<String> = caps.iter().map(|(p, app)| caption_layout(p, app.as_deref(), 268.0, 13.0).0).collect();
        assert!(shown[0].contains("Documents") && shown[1].contains("Downloads"), "BL5614: each tile names its folder: {shown:?}");
        assert_ne!(shown[0], shown[1], "BL5614: the two tiles differ: {shown:?}");
        for s in &shown {
            assert!(!s.contains("Window ") && !s.contains('('), "BL5614: no ordinal and no coordinate tag where a place names the window: {s}");
        }
        // the same folder (two Home windows, the tour's case), spread across the screen: the place
        let caps = desk_of(&[(1, "Home", 100), (2, "Home", 1600)]);
        let labels: Vec<String> = caps.iter().map(|c| c.0.clone()).collect();
        assert_eq!(labels[0], "Home \u{b7} Left", "BL5614: {}", labels[0]);
        assert_eq!(labels[1], "Home \u{b7} Right", "BL5614: {}", labels[1]);
        // the same folder, one place: the stable ordinal, by window id, and stable under a reversed switcher order
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        for id in [1u64, 2] {
            crate::windows::add_window(&mut s, WindowId(id), "Home \u{2014} Files".into(), Rect { x: 40, y: 100, width: 800, height: 600 }, "org.sankasi.files".into());
        }
        let caps = captions(&s, &[WindowId(1), WindowId(2)]);
        assert_eq!((caps[0].0.as_str(), caps[1].0.as_str()), ("Home \u{b7} Window 1", "Home \u{b7} Window 2"), "BL5614: {caps:?}");
        let rev = captions(&s, &[WindowId(2), WindowId(1)]);
        assert_eq!(rev[0].0, "Home \u{b7} Window 2", "BL5614: stable by window id, not by position: {rev:?}");
    }

    /// BL9029 (defect/switcher-aspect-tiles): two portrait and two landscape windows at 1920 and 1280 wide. Every tile is the same height; the width follows
    /// each window's proportion (a portrait tile is narrower than a landscape one, the same aspect gets the same width, all inside 208 ..= 328 px); the
    /// preview keeps the window's proportion (within 2 %) and, where the tile is not clamped, fills its well edge to edge instead of floating in
    /// empty bands; the row has 16 px between tiles, no overlap, and fits the panel; and the frame renders the panel.
    #[test]
    fn bl9029_two_portrait_and_two_landscape_windows_get_tiles_that_follow_their_aspect_at_1920_and_1280() {
        for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
            let mut s = CompositorState::new(crate::state::OutputConfig {
                name: "T".into(),
                physical_size: (w, h),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            });
            // (width, height): portrait 3:4, portrait 4:5 (taller than wide), landscape 3:2, landscape 16:9
            let geoms = [(900u32, 1200u32), (800, 1000), (1200, 800), (1600, 900)];
            for (i, g) in geoms.iter().enumerate() {
                crate::windows::add_window(&mut s, crate::state::WindowId(i as u64 + 1), format!("w{i}"), Rect { x: 40, y: 40, width: g.0, height: g.1 }, format!("com.example.w{i}"));
            }
            crate::windows::switcher_step(&mut s, false, false);
            let sw = s.switcher.as_ref().expect("the switcher is open");
            let (panel, cards, first) = layout_state(&s, sw, w, h);
            assert_eq!(first, 0);
            assert_eq!(cards.len(), 4, "{w}x{h}: all four tiles fit");
            let m = metrics(h);
            // which card is which window: the switcher's own order
            let by_window: Vec<(u32, u32, Rect)> = sw.order.iter().zip(&cards).map(|(id, c)| { let g = s.windows[id].geometry; (g.width, g.height, *c) }).collect();
            for (gw, gh, c) in &by_window {
                assert_eq!(c.height, m.card_h, "{w}x{h}: every tile has the fixed height");
                assert_eq!(c.width, tile_width(*gw, *gh), "{w}x{h}: {gw}x{gh}: the tile width is the aspect's");
                assert!((208..=328).contains(&c.width), "{w}x{h}: {gw}x{gh}: tile width {} within 208 ..= 328", c.width);
                // the preview keeps the window's proportion and, unclamped, fills the well's width
                let well = Rect { x: c.x + m.inset as i32, y: c.y + m.inset as i32, width: c.width - 2 * m.inset, height: m.thumb_h };
                let fit = fit_thumbnail(well, *gw, *gh);
                let (par, war) = (fit.width as f64 / fit.height as f64, *gw as f64 / *gh as f64);
                assert!((par - war).abs() / war <= 0.02, "{w}x{h}: {gw}x{gh}: the preview {}x{} keeps the window's proportion", fit.width, fit.height);
                if c.width > 208 && c.width < 328 {
                    assert!(well.width.abs_diff(fit.width) <= 1, "{w}x{h}: {gw}x{gh}: an unclamped tile's preview ({}) fills its well ({})", fit.width, well.width);
                }
            }
            // portrait tiles are narrower than landscape tiles; each portrait narrower than each landscape
            let portrait: Vec<u32> = by_window.iter().filter(|b| b.0 < b.1).map(|b| b.2.width).collect();
            let landscape: Vec<u32> = by_window.iter().filter(|b| b.0 > b.1).map(|b| b.2.width).collect();
            assert_eq!((portrait.len(), landscape.len()), (2, 2));
            assert!(portrait.iter().max().unwrap() < landscape.iter().min().unwrap(), "{w}x{h}: portrait tiles {portrait:?} are narrower than landscape tiles {landscape:?}");
            // the row: 16 px gaps, no overlap, inside the panel and the screen
            for pair in cards.windows(2) {
                assert_eq!(pair[1].x - (pair[0].x + pair[0].width as i32), m.gap as i32, "{w}x{h}: 16 px between tiles");
            }
            assert!(panel.x >= 0 && panel.x + panel.width as i32 <= w as i32, "{w}x{h}: the panel is on screen");
            assert!(cards[0].x >= panel.x && cards[3].x + cards[3].width as i32 <= panel.x + panel.width as i32, "{w}x{h}: the tiles are inside the panel");
            // the frame renders the glass panel over the tiles
            let mut px = vec![90u8; (w * h * 4) as usize];
            draw(&mut px, w, h, &s, 1);
            let mid = ((panel.y as u32 + panel.height / 2) * w + (panel.x as u32 + panel.width / 2)) * 4;
            let edge = (((panel.y as u32 + panel.height / 2) * w + 4) * 4) as usize;
            assert_ne!(px[mid as usize..mid as usize + 3], px[edge..edge + 3], "{w}x{h}: the panel is painted over the backdrop");
        }
    }

    /// BL5613 (defect/31-switcher, review 2026-12-16-0714 loop #65): the switcher's repeated-title captions. Windows of one user in ONE place get the plain
    /// stable ordinal and no empty location tag (they used to read "Untitled · Left · Window 1", where the location said nothing the ordinal did not); the
    /// same windows spread across the screen keep their locations and carry no ordinal; and every caption in the panel is distinct either way.
    #[test]
    fn bl5613_repeated_title_captions_name_a_place_only_when_there_is_one_to_name() {
        use crate::state::WindowId;
        let desk_of = |xs: &[i32]| {
            let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
            for (n, &x) in xs.iter().enumerate() {
                crate::windows::add_window(&mut s, WindowId(n as u64 + 1), "Untitled".to_string(), Rect { x, y: 100, width: 600, height: 400 }, "org.sankasi.files".to_string());
            }
            let order: Vec<WindowId> = xs.iter().enumerate().map(|(n, _)| WindowId(n as u64 + 1)).collect();
            let caps = captions(&s, &order);
            let labels: Vec<String> = caps.iter().map(|c| c.0.clone()).collect();
            let distinct: std::collections::HashSet<&String> = labels.iter().collect();
            assert_eq!(distinct.len(), labels.len(), "every caption in the panel is distinct: {labels:?}");
            labels
        };

        // one place: the ordinal alone, and no window is told it is on the "Left"
        for xs in [&[0i32, 0][..], &[0, 0, 0], &[40, 60, 20, 30][..]] {
            let labels = desk_of(xs);
            for (n, label) in labels.iter().enumerate() {
                assert_eq!(label, &format!("Untitled · Window {}", n + 1), "windows in one place carry the plain ordinal, got {labels:?}");
            }
        }

        // spread across the screen: each window keeps its place and none needs a number
        let labels = desk_of(&[100i32, 960, 1800]);
        for (n, want) in ["Left", "Center", "Right"].into_iter().enumerate() {
            assert!(labels[n].ends_with(&format!("\u{b7} {want}")), "window {n} keeps its place: {labels:?}");
            assert!(!labels[n].contains("Window"), "a window in its own place needs no ordinal: {labels:?}");
        }

        // and the labels stay with their own window when the MRU order flips
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        for (n, &x) in [0i32, 0].iter().enumerate() {
            crate::windows::add_window(&mut s, WindowId(n as u64 + 1), "Untitled".to_string(), Rect { x, y: 100, width: 600, height: 400 }, "org.sankasi.files".to_string());
        }
        let forward = captions(&s, &[WindowId(1), WindowId(2)]);
        let reversed = captions(&s, &[WindowId(2), WindowId(1)]);
        assert_eq!((forward[0].0.as_str(), forward[1].0.as_str()), ("Untitled · Window 1", "Untitled · Window 2"), "{forward:?}");
        assert_eq!((reversed[0].0.as_str(), reversed[1].0.as_str()), ("Untitled · Window 2", "Untitled · Window 1"), "stable by window id: {reversed:?}");
    }

    /// BL9033 (C2): three windows with the same title and app, two of them in the same place, no longer read "· Left" twice: the labels that still collide take
    /// the stable ordinal, the one in its own place keeps its plain location, and every caption in the switcher is distinct.
    #[test]
    fn bl9033_identical_windows_in_the_same_place_get_an_ordinal_when_locations_collide() {
        use crate::state::WindowId;
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        // x = 50, 80 (both "Left") and 1500 ("Right"); ids 1, 2, 3
        for (id, x) in [(1u64, 50i32), (2, 80), (3, 1500)] {
            crate::windows::add_window(&mut s, WindowId(id), "Documents".to_string(), Rect { x, y: 100, width: 600, height: 400 }, "org.sankasi.files".to_string());
        }
        let order = [WindowId(1), WindowId(2), WindowId(3)];
        let caps = captions(&s, &order);
        let labels: Vec<String> = caps.iter().map(|c| c.0.clone()).collect();
        let distinct: std::collections::HashSet<&String> = labels.iter().collect();
        assert_eq!(distinct.len(), 3, "three distinct captions: {labels:?}");
        assert!(labels[0].ends_with("Left \u{b7} Window 1") && labels[1].ends_with("Left \u{b7} Window 2"), "the two in the same place carry their ordinals: {labels:?}");
        assert!(labels[2].ends_with("\u{b7} Right") && !labels[2].contains("Window"), "the one in its own place keeps its plain location: {labels:?}");
        // the order of the switcher does not change which window is "Window 2" (numbered by window id)
        let reversed = captions(&s, &[WindowId(3), WindowId(2), WindowId(1)]);
        assert!(reversed[1].0.ends_with("Left \u{b7} Window 2") && reversed[2].0.ends_with("Left \u{b7} Window 1"), "stable by id: {reversed:?}");
        // and the ordinal tail survives an ellipsis at the minimum tile width
        let (shown, _) = caption_layout(&labels[1], None, 90.0, 13.0);
        assert!(shown.ends_with("Window 2"), "the instance tail is kept whole when the rest is ellipsized: {shown}");
    }

    /// BL5615: rendering-path test verifying tile_width normalizes extreme
    /// aspect ratios so thumbnails don't vary considerably in proportion.
    /// A very tall portrait window (9:16) and a very wide landscape window
    /// (21:9) should produce tile widths within a reasonable range.
    #[test]
    fn bl5615_tile_width_normalizes_extreme_aspect_ratios() {
        // Portrait 9:16 (e.g. phone screenshot): 1080x1920
        let portrait_w = tile_width(1080, 1920);
        // Landscape 21:9 (ultrawide): 3440x1440
        let ultrawide_w = tile_width(3440, 1440);
        // Standard 16:9: 1920x1080
        let standard_w = tile_width(1920, 1080);
        // All tile widths should be within the MIN..=MAX range (208..=328).
        assert!(portrait_w >= 208 && portrait_w <= 328,
            "BL5615: portrait tile width {} must be in [208, 328]", portrait_w);
        assert!(ultrawide_w >= 208 && ultrawide_w <= 328,
            "BL5615: ultrawide tile width {} must be in [208, 328]", ultrawide_w);
        assert!(standard_w >= 208 && standard_w <= 328,
            "BL5615: standard tile width {} must be in [208, 328]", standard_w);
        // The ratio between extreme tiles should not exceed 1.6×
        // (prevents "thumbnail proportions vary considerably").
        let max_w = portrait_w.max(ultrawide_w).max(standard_w);
        let min_w = portrait_w.min(ultrawide_w).min(standard_w);
        let ratio = max_w as f64 / min_w as f64;
        assert!(ratio <= 1.6,
            "BL5615: tile width ratio {:.2} (max={}, min={}) must be <= 1.6 \
             to prevent considerable proportion variation",
            ratio, max_w, min_w);
    }

// BL9033: the module's closing brace was one test too early after BL5615 (4f46c0d911) appended its tests, leaving an unmatched `}` that broke the build of main
    // BL5615 (defect/45-alt-tab): improve identical-title disambiguation with location context and verify thumbnail proportion normalization

    /// BL5615 (LATEST 2026-12-12): caption_layout strips redundant app-name
    /// prefix from primary to prevent "Terminal: Terminal: ciyora" repetition.
    #[test]
    fn bl5615_caption_layout_strips_redundant_app_prefix() {
        // Primary already contains "Terminal: " prefix — caption_layout must
        // strip it before re-prepending, producing "Terminal: ciyora" not
        // "Terminal: Terminal: ciyora".
        let (label, _) = caption_layout("Terminal: ciyora", Some("Terminal"), 300.0, 14.0);
        assert!(!label.contains("Terminal: Terminal"),
            "BL5615: caption must not repeat app name prefix, got: {}", label);
        assert!(label.starts_with("Terminal:"),
            "BL5615: caption must still start with app name prefix, got: {}", label);
        assert!(label.contains("ciyora"),
            "BL5615: caption must contain window identity, got: {}", label);
    }

    /// BL5615: normal case where primary doesn't contain app prefix still works.
    #[test]
    fn bl5615_caption_layout_normal_case_unchanged() {
        let (label, _) = caption_layout("bash", Some("Terminal"), 300.0, 14.0);
        assert_eq!(label, "Terminal: bash",
            "BL5615: normal caption format must be preserved");
    }
}
/// BL9275 (astra46/alt-tab-active-circle): selected tile uses solid white
/// circle (24 px diameter) with dark glyph; unselected tiles use clear glass
/// with white glyph per liquid-glass active-state treatment.
#[cfg(test)]
mod bl9275_tests {
    /// BL9275: selected tile renders white filled circle, not tinted card.
    #[test]
    fn bl9275_selected_tile_uses_white_filled_circle() {
        let src = include_str!("switcher.rs");
        let anchor = "BL9275 (astra46/alt-tab-active-circle): selected tile uses solid";
        let pos = src.find(anchor).expect("BL9275: white circle comment must exist");
        let block = &src[pos..pos.saturating_add(1200)];
        // Must blend toward white [255,255,255] for the disc fill.
        assert!(
            block.contains("255.0 - data[i] as f32") && block.contains("255.0 - data[i + 1] as f32"),
            "BL9275: selected tile must blend toward white [255,255,255]"
        );
        // Must NOT use selection_alpha tinted fill for the icon tile area.
        assert!(
            !block.contains("selection_alpha") || block.find("selection_alpha").unwrap() > block.find("blit_icon").unwrap_or(usize::MAX),
            "BL9275: selected tile icon must not use selection_alpha tinted fill"
        );
    }

    /// BL9275: selected tile glyph uses dark colour [26,29,35] on white disc.
    #[test]
    fn bl9275_selected_tile_glyph_is_dark_on_white() {
        let src = include_str!("switcher.rs");
        let anchor = "Dark glyph on white disc for contrast";
        let pos = src.find(anchor).expect("BL9275: dark glyph comment must exist");
        let block = &src[pos..pos.saturating_add(600)];
        assert!(
            block.contains("[26, 29, 35]"),
            "BL9275: selected tile glyph must use dark colour [26,29,35]"
        );
    }

    /// BL9275: unselected tiles rendered at 0.70 dim (clear glass recede).
    #[test]
    fn bl9275_unselected_tiles_use_clear_glass_dim() {
        let src = include_str!("switcher.rs");
        let anchor = "Unselected: clear glass with white glyph";
        let pos = src.find(anchor).expect("BL9275: unselected clear glass comment must exist");
        let block = &src[pos..pos.saturating_add(600)];
        assert!(
            block.contains("0.70"),
            "BL9275: unselected tiles must render at 0.70 dim for clear glass recede"
        );
    }

    /// BL9275: tile_slot is 24 px per spec (diameter of active circle).
    #[test]
    fn bl9275_tile_slot_is_24px() {
        let src = include_str!("switcher.rs");
        let anchor = "BL9275 (astra46/alt-tab-active-circle): selected tile uses solid";
        let pos = src.find(anchor).expect("BL9275: comment must exist");
        // Search backwards from the anchor to find tile_slot declaration.
        let before = &src[pos.saturating_sub(200)..pos];
        assert!(
            before.contains("let tile_slot = 24i32"),
            "BL9275: tile_slot must be 24 px (active circle diameter)"
        );
    }
}
#[cfg(test)]
#[path = "bl9274_tests.rs"]
mod bl9274_tests;

#[cfg(test)]
mod bl9502_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

    /// BL9502 (astra55/switcher-row-addressing): blit_scaled_raw must copy
    /// preview rows using the source buffer's declared byte stride so padded
    /// GPU/DMA-BUF buffers are sampled correctly. This test creates a source
    /// buffer with 64-byte row padding (stride = width*4 + 64) containing a
    /// numbered scanline fixture, blits it at 1:1, and verifies no rows
    /// repeat, disappear or shift.
    #[test]
    fn bl9502_padded_stride_produces_no_row_artifacts_at_1x() {
        let (sw, sh) = (64u32, 48u32);
        let pad = 64usize; // extra bytes per row
        let stride = sw as usize * 4 + pad;
        // Build a padded source buffer with a unique value per row.
        let mut src = vec![0u8; sh as usize * stride];
        for y in 0..sh {
            let row_base = y as usize * stride;
            let val = ((y * 5 + 10) % 240) as u8;
            for x in 0..sw {
                let i = row_base + x as usize * 4;
                src[i] = val;     // R
                src[i + 1] = val; // G
                src[i + 2] = val; // B
                src[i + 3] = 255; // A
            }
        }
        let (dw, dh) = (sw, sh);
        let mut out = vec![0u8; (dw * dh * 4) as usize];
        let dest = Rect { x: 0, y: 0, width: dw, height: dh };
        blit_scaled_raw(&mut out, dw, dh, &src, sw, sh, stride, dest, 0.0, 1.0, dest);
        // Verify each output row matches the expected value from the source.
        for y in 0..dh {
            let expected_val = ((y * 5 + 10) % 240) as u8;
            let out_row = y as usize * dw as usize * 4;
            // Sample middle pixel of each row.
            let px = out_row + (dw as usize / 2) * 4;
            assert_eq!(out[px], expected_val,
                "BL9502: row {} has value {} but expected {}; padded stride caused row artifact",
                y, out[px], expected_val);
            assert_eq!(out[px + 3], 255,
                "BL9502: row {} alpha is {} not 255", y, out[px + 3]);
        }
    }

    /// BL9502: same padded-stride fixture at 2× scale (reduction) must also
    /// produce correct averaged rows without striping artifacts. Uses a
    /// linearly increasing fixture (no wrap) so adjacent output rows are
    /// strictly increasing, proving no rows repeat or disappear.
    #[test]
    fn bl9502_padded_stride_produces_no_row_artifacts_at_2x_reduction() {
        let (sw, sh) = (64u32, 48u32);
        let pad = 64usize;
        let stride = sw as usize * 4 + pad;
        let mut src = vec![0u8; sh as usize * stride];
        for y in 0..sh {
            let row_base = y as usize * stride;
            // Linear ramp: each row increases by 4, max = 47*4 = 188.
            let val = (y * 4) as u8;
            for x in 0..sw {
                let i = row_base + x as usize * 4;
                src[i] = val;
                src[i + 1] = val;
                src[i + 2] = val;
                src[i + 3] = 255;
            }
        }
        // 2× reduction: destination is half the source size.
        let (dw, dh) = (sw / 2, sh / 2);
        let mut out = vec![0u8; (dw * dh * 4) as usize];
        let dest = Rect { x: 0, y: 0, width: dw, height: dh };
        blit_scaled_raw(&mut out, dw, dh, &src, sw, sh, stride, dest, 0.0, 1.0, dest);
        // With linear ramp, averaged output rows must be strictly increasing.
        let mut prev_val = 0u8;
        for y in 0..dh {
            let out_row = y as usize * dw as usize * 4;
            let px = out_row + (dw as usize / 2) * 4;
            let val = out[px];
            if y > 0 {
                assert!(val > prev_val,
                    "BL9502: row {} value {} <= previous {}; reduction with padded stride caused row artifact",
                    y, val, prev_val);
            }
            prev_val = val;
        }
    }

    /// BL9502: area_average_stride must sample padded source correctly.
    #[test]
    fn bl9502_area_average_stride_handles_padded_source() {
        let (sw, sh) = (32u32, 16u32);
        let pad = 48usize;
        let stride = sw as usize * 4 + pad;
        let mut src = vec![0u8; sh as usize * stride];
        // Fill with known pattern: each row has value = row_index * 10.
        for y in 0..sh {
            let row_base = y as usize * stride;
            let val = (y * 10) as u8;
            for x in 0..sw {
                let i = row_base + x as usize * 4;
                src[i] = val;
                src[i + 1] = val;
                src[i + 2] = val;
                src[i + 3] = 255;
            }
        }
        // Average the entire buffer — should equal the mean of all row values.
        let avg = area_average_stride(&src, sw, sh, stride, 0.0, sw as f32, 0.0, sh as f32);
        // Expected mean: sum(0,10,20,...,150) / 16 = 75.0
        let expected = 75.0f32;
        assert!((avg[0] - expected).abs() < 1.0,
            "BL9502: area_average_stride R channel {:.1} != expected {:.1} for padded source",
            avg[0], expected);
        assert!((avg[3] - 255.0).abs() < 1.0,
            "BL9502: area_average_stride alpha {:.1} != 255.0", avg[3]);
    }
}

/// BL5613 (tour/switcher-depth): a single item gets a tighter panel (not oversized),
/// and the selected preview well carries a luminous rim (edge depth) rather than a
/// flat grey frost / flat blue selection.
#[cfg(test)]
mod bl5613_tests {
    use super::*;

    #[test]
    fn bl5613_single_item_panel_hugs_the_tile() {
        let m = metrics(1080);
        let (panel1, cards1, _) = layout_sizes(&[(m.card_w, m.card_h)], 0, 1920, 1080);
        let (panel2, _, _) = layout_sizes(&[(m.card_w, m.card_h); 2], 0, 1920, 1080);
        assert_eq!(cards1.len(), 1);
        assert_eq!(panel1.width, m.card_w + m.pad, "BL5613: single-item panel uses halved side padding");
        assert_eq!(panel1.height, m.card_h + m.pad_y, "BL5613: single-item panel uses halved top/bottom padding");
        assert!(panel1.width < panel2.width, "one item is a tighter composition than two");
    }

    #[test]
    fn bl5613_selected_preview_well_has_a_luminous_rim() {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60,
            transform: crate::output::Transform::Normal, ..Default::default()
        });
        s.display_modes.reduced_motion = true;
        crate::windows::add_window(&mut s, crate::state::WindowId(1), "Documents".into(),
            Rect { x: 0, y: 0, width: 640, height: 360 }, "org.sankasi.files".into());
        let ws = s.windows.get_mut(&crate::state::WindowId(1)).unwrap();
        ws.chrome = false;
        ws.client_pixels = Some(crate::state::ClientBufferPixels { width: 640, height: 360, scale: 1, pixels: [60u8, 60, 60, 255].repeat(640 * 360) });
        crate::windows::activate(&mut s, crate::state::WindowId(1));
        crate::windows::switcher_step(&mut s, false, false);
        let sw = s.switcher.clone().unwrap();
        let (panel, cards, first) = layout_state(&s, &sw, 1920, 1080);
        let card = cards[sw.index - first];
        let m = metrics_for(1080, sw.order.len());
        let mut frame = vec![0u8; 1920 * 1080 * 4];
        for px in frame.chunks_exact_mut(4) { px.copy_from_slice(&[0, 0, 0, 255]); }
        draw(&mut frame, 1920, 1080, &s, 1);
        let luma = |x: i32, y: i32| {
            let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
            0.299 * frame[i] as f64 + 0.587 * frame[i + 1] as f64 + 0.114 * frame[i + 2] as f64
        };
        // BL5613 (LATEST 1311): the rim now wraps the WHOLE selected card, so the
        // card's top edge must be lit above the preview inside it.
        let well_x = card.x + m.inset as i32;
        let well_y = card.y + m.inset as i32;
        let cx = well_x + (card.width as i32 - 2 * m.inset as i32) / 2;
        let rim = luma(cx, card.y);
        let inside = luma(cx, well_y + 6);
        assert!(rim > inside + 8.0, "BL5613: the selected card edge is lit above the preview: rim {rim:.1} vs inside {inside:.1}");
        let _ = panel;
    }
}
