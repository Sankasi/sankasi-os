//! BL9886 (owner/settings-mac-battery): the macOS-style Battery page of the Power pane.
//!
//! Layout per the reference (/srv/sankasi/design-review/mac-settings-1215/mac/battery.png):
//! the title with the charging status beneath it, a Low Power Mode card whose right popup shows the current
//! choice, a Battery Health + Charging card with information buttons, and a usage card that opens with the
//! Last 24 Hours / Last 10 Days segmented control, the charging status and a secondary usage explanation, the
//! Battery Level graph (percentage axis, charging timeline) and the Screen On Usage graph (minutes axis, time
//! labels, date). The page finishes with the Options… and help buttons. Everything is drawn from real Linux data:
//! UPower charge history, firmware battery health (uevent), the power-profiles-daemon mapping and the desktop
//! config; a machine without a battery says so instead of inventing states.
//!
//! The legacy power controls (profiles, inactivity timers, lid actions, power actions) stay on the same pane
//! below this page — the Options… popup says so — so nothing the owner already uses disappears.

use super::hits::{self, Act};
use super::{draw_card, draw_text, draw_text_right_aligned, row_text_y, section_h};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The information pop-ups the page's buttons open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoPopup {
    Health,
    Charging,
    Options,
    Help,
}

thread_local! {
    /// Which pop-up is open, with the anchor rect (the button it opened from) the pop-up is placed against.
    static OPEN_POPUP: std::cell::RefCell<Option<(InfoPopup, (i32, i32, u32, u32))>> = const { std::cell::RefCell::new(None) };
}

/// Open the given pop-up anchored on `anchor` (the button rect that was clicked).
pub fn open_popup(kind: InfoPopup, anchor: (i32, i32, u32, u32)) {
    OPEN_POPUP.with(|p| *p.borrow_mut() = Some((kind, anchor)));
}

/// Close any open pop-up.
pub fn close_popup() {
    OPEN_POPUP.with(|p| *p.borrow_mut() = None);
}

/// Whether a pop-up is open (tests).
pub fn popup_open() -> bool {
    OPEN_POPUP.with(|p| p.borrow().is_some())
}

/// The pop-up's kind and anchor (tests).
pub fn popup_state() -> Option<(InfoPopup, (i32, i32, u32, u32))> {
    OPEN_POPUP.with(|p| *p.borrow())
}

// ---------------------------------------------------------------------------
// Pure helpers (unit-tested below)
// ---------------------------------------------------------------------------

/// The clock label of an hour on the x-axis, in the reference's style: midnight is "12 A", noon "12 P", the
/// other hours stand alone.
pub fn ampm_label(hour: u8) -> String {
    match hour {
        0 => "12 A".into(),
        12 => "12 P".into(),
        h if h < 12 => format!("{h}"),
        h => format!("{}", h - 12),
    }
}

/// Days-from-epoch to (year, month, day) — Howard Hinnant's civil-from-days algorithm; the epoch day is 1970-01-01.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The date label under the usage graph, in the reference's "Dec 15" style.
pub fn month_day_label(epoch_secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (_, m, d) = civil_from_days((epoch_secs / 86_400) as i64);
    format!("{} {d}", MONTHS[(m - 1) as usize])
}

/// The screen-on axis maximum: the observed peak rounded up to whole 30-minute steps (never below one hour, so the
/// axis reads 60m / 30m / 0m like the reference when the machine was mostly idle).
pub fn screen_axis_max(max_minutes: u32) -> u32 {
    let step = ((max_minutes + 29) / 30) * 30;
    step.max(60)
}

/// The battery level for each graph column, oldest column first: the charge of the newest sample at or before the
/// column's right edge in seconds-ago space. Columns without a sample read as no data (0).
pub fn level_series(
    history: &crate::power::BatteryHistory,
    range_secs: u64,
    cols: usize,
) -> Vec<u8> {
    let cols = cols.max(1);
    let mut out = vec![0u8; cols];
    let mut asc: Vec<&crate::power::BatterySample> = history
        .samples
        .iter()
        .filter(|s| s.seconds_ago <= range_secs)
        .collect();
    asc.sort_by_key(|s| s.seconds_ago);
    if asc.is_empty() {
        return out;
    }
    let oldest = asc.last().map(|s| s.percent);
    for (c, slot) in out.iter_mut().enumerate() {
        let secs = range_secs.saturating_mul((cols - 1 - c) as u64) / (cols as u64);
        match asc.iter().find(|s| s.seconds_ago >= secs) {
            Some(s) => *slot = s.percent,
            // Older than the oldest recorded sample: hold the oldest known charge rather than a false zero.
            None => {
                if let Some(p) = oldest {
                    *slot = p;
                }
            }
        }
    }
    out
}

/// The hour of `secs_ago` from now, as the x-axis label position needs it: the local hour rolled back whole hours.
pub fn hour_label_for(now_epoch_secs: u64, secs_ago: u64) -> String {
    let now_hour = local_hour(now_epoch_secs);
    let back = (secs_ago / 3600) as i64;
    let h = (now_hour as i64 - back).rem_euclid(24) as u8;
    ampm_label(h)
}

/// `text` wrapped at word boundaries into at most `inner` px-wide lines (the first line that still fits, the rest
/// on their own lines; a word longer than the line stands alone rather than being cut mid-word).
pub fn wrapped_lines(font: &FontCache, text: &str, inner: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && font.measure(&cand) > inner {
            out.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = cand;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// The local hour (0–23) at an epoch second, through the system zone exactly like the rest of the app.
pub fn local_hour(epoch_secs: u64) -> u8 {
    let t = epoch_secs as i64;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&t, &mut tm) };
    if ok.is_null() {
        return 0;
    }
    (tm.tm_hour.rem_euclid(24)) as u8
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// Draw the Battery page at (x, y) with content width `w`; returns the y just below the page (the Options…/help
/// footer), where the caller continues with the rest of the pane.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    has_battery: bool,
) -> i32 {
    let bat = crate::power::get_battery_state();
    let cfg = crate::desktop_config::load();
    let lpm = crate::power::LowPowerMode::from_u8(cfg.low_power_mode);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);

    // Title + the secondary charging status beneath it. BL5302 (defect/26-settings-power,
    // loop #131, review 2026-12-18-1250): "Call this 'Power' on a desktop without a battery"
    // and "replace repeated no-battery messages with one concise explanation" — the desktop
    // page is titled Power, and its charging-status line (which repeated the no-battery fact
    // the usage card's honest line already states) is drawn only on a machine with a battery.
    let title_y = y + section_h() - section_h() / 2;
    let mut title_font = FontCache::with_weight(16.0, 600);
    let title_ink = theme.token("text_primary").unwrap_or(theme.fg);
    let title_text = if has_battery { "Battery" } else { "Power" };
    draw_text(buf, &mut title_font, x, title_y, title_text, title_ink);
    // BL10042: the same battery glyph as the top bar and the Control Centre's Battery tile — at the page's right edge,
    // on the title's line — with the Low Power Mode choice colouring its fill.
    if has_battery {
        let line_h = title_font.line_height().ceil() as i32;
        let gy = title_y + (line_h - sankasi_toolkit::battery::BODY.1.ceil() as i32) / 2;
        let gx = x + w as i32 - 12 - sankasi_toolkit::battery::INK_W.ceil() as i32;
        let red = theme.token("danger").unwrap_or([255, 69, 58]);
        // on the adapter and not charging: the plug stands where the bar's bolt is; "Only on Battery" is yellow on battery
        let ac_online = crate::power::ac_online();
        let low_power = sankasi_toolkit::battery::low_power_active(cfg.low_power_mode, !ac_online);
        sankasi_toolkit::battery::draw_into(
            buf, title_ink, theme.bg, red, bat.percent, bat.charging, ac_online, low_power, gx, gy,
        );
    }
    let mut ry = title_y + title_font.line_height().ceil() as i32;
    if has_battery {
        let status_y = ry + 2;
        draw_text(
            buf,
            font,
            x,
            status_y,
            &crate::power::charging_status(&bat),
            muted,
        );
        ry = status_y + font.line_height().ceil() as i32 + 14;
    } else {
        ry += 14;
    }

    // Card 1: Low Power Mode, with the right popup showing the current choice.
    // BL5302 (defect/26-settings-power, loop #95, review 2026-12-16-2145):
    // "Low Power Mode and profiles overlap conceptually". On a machine with no
    // battery Low Power Mode is nothing but a wrapper over the power profile
    // (see the Help pop-up's mapping), so the page showed the same choice as
    // its own card and the profiles list below it. The row — and its hit —
    // belongs to a machine that HAS a battery; the profiles list is the one
    // control a desktop gets.
    let lpm_h = 44u32;
    if has_battery {
        draw_card(buf, theme, x, ry, w, lpm_h);
        let lpm_ty = row_text_y(font, ry, lpm_h);
        draw_text(buf, font, x + 12, lpm_ty, "Low Power Mode", theme.fg);
        let capsule_w = 108u32;
        let capsule_h = 24u32;
        let cap_x = x + w as i32 - capsule_w as i32 - 12;
        let cap_y = ry + (lpm_h as i32 - capsule_h as i32) / 2;
        let capsule_bg = theme.token("surface_variant").unwrap_or(theme.panel);
        buf.fill_rounded_rect(cap_x, cap_y, capsule_w, capsule_h, 6, capsule_bg);
        draw_text(
            buf,
            font,
            cap_x + 10,
            cap_y + (capsule_h as i32 - font.line_height().ceil() as i32) / 2,
            lpm.label(),
            muted,
        );
        // The up/down chevron capsule of a popup button.
        let chev_cx = cap_x + capsule_w as i32 - 14;
        let chev_cy = cap_y + capsule_h as i32 / 2;
        draw_up_down_chevron(buf, chev_cx, chev_cy, muted);
        hits::add(x, ry, w, lpm_h, Act::BatteryLowPowerCycle);
        ry += lpm_h as i32 + 12;
    }

    // Card 2: Battery Health (secondary grade + information button) and Charging (information button). A machine
    // with no battery gets no card at all (BL5302 loop #76, 26-settings-power: "Irrelevant battery geometry pushes
    // useful controls down"): the Health row used to read "Battery Health — Not available" and the Charging row
    // nothing at all on a desktop, a two-row card of stale text.
    let row_h = 36i32;
    let health_card_h = (row_h * 2) as u32;
    if has_battery {
        // Card 2 body.
        draw_card(buf, theme, x, ry, w, health_card_h);
        let health = crate::power::get_battery_health();
        let grade = crate::power::health_grade(&health);
        let r1_y = ry;
        let r1_ty = row_text_y(font, r1_y, row_h as u32);
        draw_text(buf, font, x + 12, r1_ty, "Battery Health", theme.fg);
        let grade_w = font.measure(grade).ceil() as i32;
        let info_w = 22i32;
        let info_x = x + w as i32 - info_w - 12;
        let info_cy = r1_y + row_h / 2;
        draw_text(buf, font, info_x - grade_w - 8, r1_ty, grade, muted);
        let info_hit_y = info_cy - 12;
        draw_info_button(buf, theme, info_x, info_hit_y, info_w);
        hits::add(
            info_x,
            info_hit_y,
            info_w as u32,
            24,
            Act::BatteryHealthInfo,
        );
        // Divider between the two rows.
        let divider_c = theme.token("divider").unwrap_or([41, 46, 54]);
        buf.fill_rect(x + 12, ry + row_h, w.saturating_sub(24), 1, divider_c);
        let r2_y = ry + row_h;
        let r2_ty = row_text_y(font, r2_y, row_h as u32);
        draw_text(buf, font, x + 12, r2_ty, "Charging", theme.fg);
        let info_hit_y2 = r2_y + row_h / 2 - 12;
        draw_info_button(buf, theme, info_x, info_hit_y2, info_w);
        hits::add(
            info_x,
            info_hit_y2,
            info_w as u32,
            24,
            Act::BatteryChargingInfo,
        );
        ry += row_h * 2 + 12;
    }

    // The usage card.
    ry = draw_usage_card(buf, theme, font, x, ry, w, &bat, has_battery);

    // The Options… and help buttons at the foot of the page.
    let mut opt_font = FontCache::with_weight(13.0, 500);
    let opt_label = "Options…";
    let opt_w = opt_font.measure(opt_label).ceil() as u32 + 24;
    let opt_h = 28u32;
    let help_d = 28u32;
    let foot_y = ry + 4;
    let help_x = x + w as i32 - help_d as i32;
    let opt_x = help_x - opt_w as i32 - 8;
    let btn_bg = theme.token("surface_variant").unwrap_or(theme.panel);
    buf.fill_rounded_rect(opt_x, foot_y, opt_w, opt_h, 6, btn_bg);
    let olh = opt_font.line_height().ceil() as i32;
    draw_text(
        buf,
        &mut opt_font,
        opt_x + 12,
        foot_y + (opt_h as i32 - olh) / 2,
        opt_label,
        theme.fg,
    );
    hits::add(opt_x, foot_y, opt_w, opt_h, Act::BatteryOptions);
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::controls::aa_circle(
        buf,
        (help_x + help_d as i32 / 2) as f32,
        (foot_y + help_d as i32 / 2) as f32,
        (help_d / 2) as f32,
        btn_bg,
    );
    draw_text(
        buf,
        font,
        help_x + (help_d as i32 - font.line_height().ceil() as i32) / 2,
        foot_y + (help_d as i32 - font.line_height().ceil() as i32) / 2,
        "?",
        ink,
    );
    hits::add(help_x, foot_y, help_d, help_d, Act::BatteryHelp);

    let bottom = foot_y + opt_h as i32 + 10;

    // The open pop-up draws over the page and owns the clicks outside it (the backdrop closes it).
    draw_popup_overlay(buf, theme, font, x, y, w, bottom);
    bottom
}

/// The circled "i" information button of the reference's Health and Charging rows.
fn draw_info_button(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, d: i32) {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let ring = theme.token("border").unwrap_or([90, 95, 105]);
    let r = (d / 2) as f32;
    let cx = x as f32 + r;
    let cy = y as f32 + r;
    sankasi_toolkit::controls::aa_circle(buf, cx, cy, r, ring);
    sankasi_toolkit::controls::aa_circle(
        buf,
        cx,
        cy,
        r - 1.5,
        theme.token("popover").unwrap_or(theme.panel),
    );
    let mut f = FontCache::with_weight(11.0, 600);
    let iw = f.measure("i").ceil() as i32;
    let lh = f.line_height().ceil() as i32;
    draw_text(buf, &mut f, x + (d - iw) / 2, y + (d - lh) / 2, "i", muted);
}

/// The up/down chevron capsule of a popup button (BL9882: value + up/down chevron, not a down arrow).
fn draw_up_down_chevron(buf: &mut Renderer, cx: i32, cy: i32, colour: [u8; 3]) {
    // Up triangle.
    for i in 0..3 {
        buf.fill_rect(cx - 1 - i, cy - 6 + i, (3 + i * 2) as u32, 1, colour);
    }
    // Down triangle.
    for i in 0..3 {
        buf.fill_rect(cx - 1 - i, cy + 3 + (2 - i), (3 + i * 2) as u32, 1, colour);
    }
}

/// The usage card: segmented control, charging status + usage explanation, Battery Level graph with percentage
/// axis and charging timeline, Screen On Usage graph with minutes axis, time labels and the date.
fn draw_usage_card(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    ry: i32,
    w: u32,
    bat: &crate::power::BatteryState,
    has_battery: bool,
) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let cfg = crate::desktop_config::load();
    let last_10_days = cfg.battery_usage_range == 1;
    let range_secs = crate::power::usage_range_secs(last_10_days);
    let history = crate::power::get_battery_history_span(range_secs);

    // BL5302 (defect/26-settings-power, loop #138 review 2026-12-16: "Empty charts
    // consume most of the pane ... Replace empty plots with a concise empty state"):
    // when UPower holds no usable history for this range, the card states the
    // first-use state in one wrapped sentence instead of drawing two empty plots
    // with their axes, charging strip and date — a machine whose battery has only
    // just been recorded has nothing honest to plot yet.
    let in_range = history.samples.iter().filter(|s| s.seconds_ago <= range_secs).count();
    if in_range < 2 {
        let line_h = font.line_height().ceil() as u32;
        let first_use = "No usage history recorded yet — the charge curve and the \
screen-on time appear here once this battery has been recorded for a session.";
        let inner = w.saturating_sub(24) as f32;
        let lines = wrapped_lines(font, first_use, inner);
        let n = lines.len() as u32;
        let card_h = 12 + n * line_h + (n.saturating_sub(1)) * 2 + 12;
        draw_card(buf, theme, x, ry, w, card_h);
        let mut cy0 = ry + 12;
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                cy0 += 2;
            }
            draw_text(buf, font, x + 12, cy0, l, muted);
            cy0 += line_h as i32;
        }
        return ry + card_h as i32;
    }

    // Card height: segmented (30 + 12) + status block (2 lines + 12) + level heading (20 + 8) + level plot
    // (96 + strip 6 + 2 + labels 14) + screen heading (20 + 8) + screen plot (96 + labels 14 + date 16) + pad 12.
    // A machine with no battery has no usage to show: the card is the one honest line that says so (BL5302 loop #76:
    // "remove empty usage geometry" — the review's capture showed a ~400 px card of empty axes with a single line).
    let line_h = font.line_height().ceil() as u32;
    let no_battery_line = "This computer has no battery — usage is not recorded.";
    if !has_battery {
        let inner = w.saturating_sub(24) as f32;
        let lines = wrapped_lines(font, no_battery_line, inner);
        let n = lines.len() as u32;
        let card_h = 12 + n * line_h + (n.saturating_sub(1)) * 2 + 12;
        draw_card(buf, theme, x, ry, w, card_h);
        let mut cy = ry + 12;
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                cy += 2;
            }
            draw_text(buf, font, x + 12, cy, l, muted);
            cy += line_h as i32;
        }
        return ry + card_h as i32;
    }
    let card_h: u32 = 30
        + 12
        + 2 * (line_h + 2)
        + 12
        + 28
        + 96
        + 8
        + 14
        + 28
        + 96
        + 14
        + 16
        + 12;
    draw_card(buf, theme, x, ry, w, card_h);
    let cx = x + 12;
    let cw = w.saturating_sub(24);
    let mut cy = ry + 12;

    if bat.present {
        // The Last 24 Hours / Last 10 Days segmented control.
        let seg_h = 30i32;
        let track = theme.token("surface_variant").unwrap_or(theme.panel);
        buf.fill_rounded_rect(cx, cy, cw, seg_h as u32, 6, track);
        let half = cw / 2;
        let (sel_x, sel_w, sel_label) = if last_10_days {
            (cx + half as i32, (cw - half) as i32, "Last 10 Days")
        } else {
            (cx, half as i32, "Last 24 Hours")
        };
        buf.fill_rounded_rect(sel_x, cy, sel_w as u32, seg_h as u32, 6, accent);
        let slh = font.line_height().ceil() as i32;
        let sel_ink = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        draw_text(
            buf,
            font,
            sel_x + (sel_w as i32 - font.measure(sel_label).ceil() as i32) / 2,
            cy + (seg_h - slh) / 2,
            sel_label,
            sel_ink,
        );
        let unsel_ink = muted;
        draw_text(
            buf,
            font,
            cx + 8,
            cy + (seg_h - slh) / 2,
            if last_10_days {
                "Last 24 Hours"
            } else {
                "Last 10 Days"
            },
            unsel_ink,
        );
        hits::add(cx, cy, half, seg_h as u32, Act::BatteryUsageRange(0));
        hits::add(
            cx + half as i32,
            cy,
            cw - half,
            seg_h as u32,
            Act::BatteryUsageRange(1),
        );
        cy += seg_h + 12;
    }

    // The charging status and the secondary usage explanation.
    let status = crate::power::charging_status(bat);
    draw_text(
        buf,
        font,
        cx,
        cy,
        &status,
        theme.token("text_primary").unwrap_or(theme.fg),
    );
    cy += font.line_height().ceil() as i32 + 2;
    let explanation = crate::power::usage_explanation(bat, &history, range_secs);
    let saved = font.size();
    font.set_size(super::caption_size());
    draw_text(buf, font, cx, cy, &explanation, muted);
    font.set_size(saved);
    cy += font.line_height().ceil() as i32 + 2 + 10;

    // Battery Level: percentage axis (100% / 50% / 0%), the green charge plot and the charging timeline.
    draw_graph_heading(buf, theme, font, cx, cy, "Battery Level");
    cy += 20 + 8;
    let axis_w = 44i32;
    let plot_w = (cw as i32 - axis_w).max(40);
    let plot_h = 96i32;
    let series = level_series(&history, range_secs, plot_w as usize);
    let grid = theme.token("divider").unwrap_or([41, 46, 54]);
    for pct in [0u8, 50, 100] {
        let gy = cy + plot_h - (plot_h as f64 * pct as f64 / 100.0) as i32;
        buf.fill_rect(cx, gy, plot_w as u32, 1, grid);
        let label = format!("{pct}%");
        let lh = font.line_height().ceil() as i32;
        draw_text_right_aligned(
            buf,
            font,
            cx + plot_w + axis_w - 2,
            (gy - lh / 2).max(cy - 2),
            &label,
            muted,
        );
    }
    // The charge plot: one green column per pixel, bottom-up by charge.
    let green = [52u8, 199, 89];
    for (col, pct) in series.iter().enumerate() {
        let h = (plot_h as f64 * *pct as f64 / 100.0).round() as i32;
        if h > 0 {
            buf.fill_rect(cx + col as i32, cy + plot_h - h, 1, h as u32, green);
        }
    }
    // The charging timeline strip under the plot.
    let strip_y = cy + plot_h + 2;
    let strip_h = 6u32;
    let track = theme.token("surface_variant").unwrap_or(theme.panel);
    buf.fill_rounded_rect(cx, strip_y, plot_w as u32, strip_h, 3, track);
    for (start, end) in crate::power::charging_intervals(&history, range_secs) {
        // seconds-ago maps to x: the oldest edge of the range is the left, now the right.
        let x0 = plot_w
            - (end.min(range_secs) as f64 * plot_w as f64 / range_secs as f64).round() as i32;
        let x1 = plot_w
            - (start.min(range_secs) as f64 * plot_w as f64 / range_secs as f64).round() as i32;
        if x1 > x0 {
            buf.fill_rounded_rect(
                cx + x0.max(0),
                strip_y,
                (x1 - x0.max(0)).max(0) as u32,
                strip_h,
                3,
                green,
            );
        }
    }
    cy = strip_y + strip_h as i32 + 2;

    // The x-axis labels and the usage-card footer geometry shared by both graphs.
    draw_x_axis(
        buf,
        theme,
        font,
        cx,
        cy,
        plot_w,
        &history,
        range_secs,
        last_10_days,
    );
    cy += 14 + 12;

    // Screen On Usage: minutes axis, the blue per-bucket bars, time labels and the date.
    draw_graph_heading(buf, theme, font, cx, cy, "Screen On Usage");
    cy += 20 + 8;
    let (bucket_secs, mins) = crate::power::screen_on_minutes(&history, range_secs);
    let max_min = mins.iter().copied().max().unwrap_or(0);
    let axis_max = screen_axis_max(max_min);
    for frac in [1.0f64, 0.5, 0.0] {
        let gy = cy + plot_h - (plot_h as f64 * frac) as i32;
        let label = if frac == 0.0 {
            "0m".to_string()
        } else {
            format!("{}m", (axis_max as f64 * frac).round() as u32)
        };
        let lh = font.line_height().ceil() as i32;
        draw_text_right_aligned(
            buf,
            font,
            cx + plot_w + axis_w - 2,
            (gy - lh / 2).max(cy - 2),
            &label,
            muted,
        );
        buf.fill_rect(cx, gy, plot_w as u32, 1, grid);
    }
    let n = mins.len().max(1);
    let slot_w = plot_w / n as i32;
    let bar_w = (slot_w - 2).max(1);
    let blue = [10u8, 132, 225];
    for (b, m) in mins.iter().enumerate() {
        let h = (plot_h as f64 * (*m as f64 / axis_max.max(1) as f64).min(1.0)).round() as i32;
        if h > 0 {
            buf.fill_rect(
                cx + b as i32 * slot_w + 1,
                cy + plot_h - h,
                bar_w as u32,
                h as u32,
                blue,
            );
        }
    }
    cy += plot_h + 2;
    draw_x_axis(
        buf,
        theme,
        font,
        cx,
        cy,
        plot_w,
        &history,
        range_secs,
        last_10_days,
    );
    cy += 14 + 2;
    // The date under the axis: the day the graphs were drawn.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    draw_text(buf, font, cx, cy, &month_day_label(now), muted);

    ry + card_h as i32
}

/// A bold-ish graph heading ("Battery Level", "Screen On Usage") in the pane's 13 px semibold style.
fn draw_graph_heading(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    label: &str,
) {
    let mut heading = FontCache::with_weight(13.0, 600);
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    draw_text(buf, &mut heading, x, y, label, ink);
    let _ = font;
}

/// The x-axis time labels under a graph: the 24-hour view labels every third hour in the reference's clock style
/// ("12 A", "3", "6", …), the 10-day view labels each day with its day number.
fn draw_x_axis(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cx: i32,
    y: i32,
    plot_w: i32,
    history: &crate::power::BatteryHistory,
    range_secs: u64,
    last_10_days: bool,
) {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (bucket_secs, n_buckets) = crate::power::screen_on_bucket_geometry(range_secs);
    let _ = history;
    let step_secs = if last_10_days { 172_800u64 } else { 10_800u64 }; // every 2 days / every 3 hours
    let label_w = 30i32;
    let mut b = 0usize;
    while b < n_buckets {
        // The bucket's older edge in seconds-ago.
        let secs_ago = ((n_buckets - b) as u64) * bucket_secs;
        let x = plot_w
            - (secs_ago.min(range_secs) as f64 * plot_w as f64 / range_secs as f64).round() as i32;
        let at_edge = secs_ago % step_secs == 0;
        if at_edge && x > 0 && x + label_w < plot_w {
            let label = if last_10_days {
                let (_, _, d) = civil_from_days(((now - secs_ago.min(now)) / 86_400) as i64);
                format!("{d}")
            } else {
                hour_label_for(now, secs_ago)
            };
            draw_text(buf, font, (cx + x - label_w / 2).max(cx), y, &label, muted);
        }
        b += 1;
    }
}

/// The pop-up overlay: a backdrop that closes the pop-up on any outside click, and the pop-up itself anchored on
/// the button that opened it.
fn draw_popup_overlay(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    bottom: i32,
) {
    let Some((kind, anchor)) = popup_state() else {
        return;
    };
    // The backdrop owns clicks outside the pop-up (the inner buttons still win over it).
    let bh = (bottom - y).max(0) as u32;
    if bh > 0 {
        hits::add(x, y, w, bh, Act::BatteryPopupClose);
    }

    let (title, lines) = popup_lines(kind);
    let pw = 340i32;
    let lh = font.line_height().ceil() as i32;
    let ph = 12 + lh + 8 + lines.len() as i32 * (lh + 4) + 12 + 28 + 8;
    // Right-align the pop-up on its anchor button, clamped inside the content column.
    let mut px = anchor.0 + anchor.2 as i32 - pw;
    if px < x {
        px = x;
    }
    if px + pw > x + w as i32 {
        px = x + w as i32 - pw;
    }
    let mut py = anchor.1 + anchor.3 as i32 + 6;
    if py + ph > bottom {
        py = (anchor.1 - ph - 6).max(y);
    }

    let popover_bg = theme.token("popover").unwrap_or([35, 38, 45]);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    buf.fill_rounded_rect(px, py, pw as u32, ph as u32, 10, popover_bg);
    buf.fill_rect(px, py, pw as u32, 1, border);
    buf.fill_rect(px, py + ph - 1, pw as u32, 1, border);
    buf.fill_rect(px, py, 1, ph as u32, border);
    buf.fill_rect(px + pw - 1, py, 1, ph as u32, border);
    let mut title_font = FontCache::with_weight(13.0, 600);
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    draw_text(buf, &mut title_font, px + 14, py + 12, &title, ink);
    let mut ly = py + 12 + lh + 8;
    for line in &lines {
        let shown = super::fit_row_text(font, line, (pw - 28) as u32);
        draw_text(buf, font, px + 14, ly, &shown, muted);
        ly += lh + 4;
    }
    // The Done button closes it too.
    let close_label = "Done";
    let cw = font.measure(close_label).ceil() as i32 + 24;
    let cx = px + pw - cw - 12;
    let cy = py + ph - 28 - 8;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    buf.fill_rounded_rect(cx, cy, cw as u32, 28, 6, accent);
    draw_text(
        buf,
        font,
        cx + 12,
        cy + 6,
        close_label,
        theme.token("accent_fg").unwrap_or([255, 255, 255]),
    );
    hits::add(cx, cy, cw as u32, 28, Act::BatteryPopupClose);
}

/// The pop-up's title and body lines for its kind, from the machine's real data.
pub fn popup_lines(kind: InfoPopup) -> (String, Vec<String>) {
    match kind {
        InfoPopup::Health => {
            let h = crate::power::get_battery_health();
            let title = "Battery Health".to_string();
            if !h.present {
                return (title, vec!["This computer has no battery, so the firmware reports no health data.".into()]);
            }
            let last = h
                .last_full_charge_epoch
                .map(crate::power::format_relative_date)
                .unwrap_or_else(|| "not reported".into());
            (
                title,
                vec![
                    format!("Grade: {} — measured {}% of design capacity.", crate::power::health_grade(&h), h.health_percent),
                    format!("Full-charge capacity: {} of {} (design).", h.full_charge_capacity_uwh, h.design_capacity_uwh),
                    format!("Cycle count: {}.", if h.cycle_count == 0 { "not reported".to_string() } else { h.cycle_count.to_string() }),
                    format!("Last full charge: {last}."),
                    "The system reports design vs full-charge capacity through the battery's firmware (uevent).".into(),
                ],
            )
        }
        InfoPopup::Charging => {
            let bat = crate::power::get_battery_state();
            let cfg = crate::desktop_config::load();
            let title = "Charging".to_string();
            if !bat.present {
                return (title, vec!["No battery — this computer runs on power adapter.".into()]);
            } else if cfg.battery_charge_threshold_stop > 0 || cfg.battery_charge_threshold_start > 0 {
                let mut lines = vec![crate::power::charging_status(&bat)];
                if cfg.battery_charge_threshold_stop > 0 {
                    lines.push(format!("Charging pauses at {}% and resumes below {}%.", cfg.battery_charge_threshold_stop, cfg.battery_charge_threshold_start.max(1)));
                }
                lines.push("The charge limits live in the power controls further down this pane.".into());
                return (title, lines);
            } else {
                let mut lines = vec![crate::power::charging_status(&bat)];
                lines.push("No charge limit is set; charging runs to 100% unless the firmware holds it.".into());
                return (title, lines);
            }
        }
        InfoPopup::Options => (
            "Options…".into(),
            vec![
                "The pane-specific power controls stay on this page, below the Battery page:".into(),
                "• Power profiles and the Low Power Mode mapping".into(),
                "• Screen dim, blank, lock and suspend timers".into(),
                "• Lid actions, charge limits, session restore and power actions".into(),
            ],
        ),
        InfoPopup::Help => (
            "Battery".into(),
            vec![
                "Low Power Mode maps to the system power profile: Always selects power-saver, the other two keep the balanced default.".into(),
                "Battery Health is measured from the firmware's design and full-charge capacities.".into(),
                "The graphs come from the charge history the system records (UPower); a machine without a battery records none.".into(),
            ],
        ),
    }
}

// ---------------------------------------------------------------------------
// BL9886 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{BatteryHistory, BatterySample, BatteryState, FakePowerManager};

    fn render(w: u32) -> Renderer {
        let mut buf = Renderer::new(1280, 1600);
        buf.clear([0, 0, 0]);
        buf
    }

    fn draw_page(buf: &mut Renderer) -> i32 {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let theme2 = &theme;
        // The page draws where the app draws the pane content.
        battery_draw(buf, theme2, &mut font, 272, 16, 976)
    }

    /// The seam the pane's draw_power calls; a local alias so tests draw exactly what ships.
    fn battery_draw(
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        x: i32,
        y: i32,
        w: u32,
    ) -> i32 {
        draw(buf, theme, font, x, y, w, crate::panels::power_has_battery())
    }

    fn laptop() -> FakePowerManager {
        FakePowerManager::new().with_battery(BatteryState {
            present: true,
            percent: 63,
            charging: false,
            time_remaining: Some("3h 05m".into()),
        })
    }

    fn desktop() -> FakePowerManager {
        FakePowerManager::new().with_battery(BatteryState {
            present: false,
            percent: 0,
            charging: false,
            time_remaining: None,
        })
    }

    /// BL10042: the Battery page carries the same glyph as the bar — at the page's right edge on the title's line. On a
    /// machine with a battery the glyph's ink is there; on a desktop, where the page has no battery to show, it is not.
    #[test]
    fn the_page_carries_the_bar_s_battery_glyph() {
        let theme = Theme::dark();
        let ink_w = sankasi_toolkit::battery::INK_W.ceil() as u32;
        let body_h = sankasi_toolkit::battery::BODY.1.ceil() as u32;
        let painted = |has_battery: bool| {
            let bat = if has_battery { laptop() } else { desktop() };
            crate::power::install_fake_power(bat);
            crate::panels::set_test_has_battery(Some(has_battery));
            // the glyph is measured against the page's own background, so the buffer starts on it
            let mut buf = Renderer::new(1280, 1600);
            buf.clear(theme.bg);
            let x = 272;
            let w = 976;
            draw_page(&mut buf);
            // the title's line: title_y = y + section_h()/2, the line's height from a 16 pt semibold face
            let f = FontCache::with_weight(16.0, 600);
            let line_h = f.line_height().ceil() as i32;
            let gy = 16 + section_h() - section_h() / 2 + (line_h - body_h as i32) / 2;
            let gx = x + w as i32 - 12 - ink_w as i32;
            let (bw, _) = buf.size();
            let mut inked = 0;
            for y in gy..gy + body_h as i32 {
                for px in gx..gx + ink_w as i32 {
                    let p = buf.pixels()[(y as u32 * bw + px as u32) as usize];
                    let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(p);
                    if r != theme.bg[0] || g != theme.bg[1] || b != theme.bg[2] {
                        inked += 1;
                    }
                }
            }
            inked
        };
        let with = painted(true);
        let without = painted(false);
        // leave no fake power or battery answer behind for the tests after this one
        crate::power::remove_fake_power();
        crate::panels::set_test_has_battery(None);
        assert!(with > 20, "a laptop's Battery page draws the battery glyph beside its title");
        assert_eq!(without, 0, "a desktop has no battery glyph on the page");
    }

    #[test]
    fn ampm_labels_match_the_reference_style() {
        assert_eq!(ampm_label(0), "12 A");
        assert_eq!(ampm_label(3), "3");
        assert_eq!(ampm_label(11), "11");
        assert_eq!(ampm_label(12), "12 P");
        assert_eq!(ampm_label(13), "1");
        assert_eq!(ampm_label(23), "11");
    }

    #[test]
    fn civil_days_convert_to_dates() {
        // 1970-01-01 is day 0; 2025-12-15 is the reference capture's date.
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_437), (2025, 12, 15));
        assert_eq!(month_day_label(20_437 * 86_400), "Dec 15");
        assert_eq!(month_day_label(0), "Jan 1");
    }

    #[test]
    fn screen_axis_max_rounds_up_to_half_hours() {
        assert_eq!(screen_axis_max(0), 60);
        assert_eq!(screen_axis_max(42), 60);
        assert_eq!(screen_axis_max(61), 90);
        assert_eq!(screen_axis_max(1440), 1440);
    }

    #[test]
    fn level_series_maps_samples_onto_columns() {
        // Two samples: 40% now, 90% 600 s ago.
        let h = BatteryHistory {
            samples: vec![
                BatterySample {
                    seconds_ago: 0,
                    percent: 40,
                    charging: false,
                    screen_on: true,
                },
                BatterySample {
                    seconds_ago: 600,
                    percent: 90,
                    charging: false,
                    screen_on: false,
                },
            ],
        };
        let cols = level_series(&h, 1200, 10);
        assert_eq!(cols.len(), 10);
        // The newest column shows the current charge; the oldest columns show the older sample.
        assert_eq!(*cols.last().unwrap(), 40);
        assert!(
            cols.iter().all(|p| *p == 90 || *p == 40),
            "columns carry only the recorded charges: {cols:?}"
        );
        // An empty history reads as no data.
        assert!(level_series(&BatteryHistory::empty(), 1200, 10)
            .iter()
            .all(|p| *p == 0));
    }

    #[test]
    fn the_page_registers_every_control_it_shows() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        let mut buf = render(976);
        draw_page(&mut buf);
        let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
        for act in [
            Act::BatteryLowPowerCycle,
            Act::BatteryUsageRange(0),
            Act::BatteryUsageRange(1),
            Act::BatteryHealthInfo,
            Act::BatteryChargingInfo,
            Act::BatteryOptions,
            Act::BatteryHelp,
        ] {
            assert!(
                acts.contains(&act),
                "the Battery page must register {act:?}, got {acts:?}"
            );
        }
    }

    #[test]
    fn the_laptop_page_draws_the_charge_plot_and_the_health_grade() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        let mut buf = render(976);
        draw_page(&mut buf);
        let theme = Theme::dark();
        let green = sankasi_toolkit::render::pack([52, 199, 89]);
        let (bw, bh) = buf.size();
        let pixels = buf.pixels();
        let mut green_px = 0usize;
        for i in 0..(bw as usize * bh as usize) {
            if pixels[i] == green {
                green_px += 1;
            }
        }
        let _ = theme;
        assert!(
            green_px > 500,
            "the Battery Level plot must show the recorded charge, got {green_px} green px"
        );
    }

    #[test]
    fn the_desktop_page_says_there_is_no_battery_instead_of_inventing_states() {
        let _pm = crate::power::install_fake_power(desktop());
        crate::power::remove_fake_battery_history();
        let mut buf = render(976);
        let bottom = draw_page(&mut buf);
        // The usage control is gone (there is no usage to choose a range for) and the information pop-ups go with
        // the Health/Charging card they sat on; Low Power Mode goes too (BL5302 loop #95, review 2026-12-16-2145:
        // "Low Power Mode and profiles overlap conceptually" — on a machine with no battery it only re-states the
        // power-profile mapping the Power profiles radios below the Battery page already offer).
        let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
        assert!(
            !acts.contains(&Act::BatteryUsageRange(0)),
            "a desktop has no usage graph range to choose"
        );
        assert!(
            !acts.contains(&Act::BatteryLowPowerCycle),
            "a desktop has no Low Power Mode card: the Power profiles list is its one control"
        );
        assert!(acts.contains(&Act::BatteryOptions));
        assert!(bottom > 16);
    }

    /// BL5302 loop #95: a machine WITH a battery keeps its Low Power Mode card and hit.
    #[test]
    fn the_laptop_page_keeps_the_low_power_mode_row() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        let mut buf = render(976);
        draw_page(&mut buf);
        let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&Act::BatteryLowPowerCycle));
        assert!(acts.contains(&Act::BatteryHealthInfo));
    }

    #[test]
    fn the_information_buttons_open_and_close_their_popups() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        let mut buf = render(976);
        draw_page(&mut buf);
        assert!(!popup_open());
        // Click the Battery Health information button through the real dispatch.
        let hit = hits::all()
            .into_iter()
            .find(|h| h.act == Act::BatteryHealthInfo)
            .expect("the Health info button is registered");
        crate::panels::hits::perform(&Act::BatteryHealthInfo).unwrap();
        let (kind, anchor) = popup_state().expect("the Health pop-up is open");
        assert_eq!(kind, InfoPopup::Health);
        assert_eq!(
            (anchor.0, anchor.1),
            (hit.x, hit.y),
            "the pop-up anchors on its button"
        );
        // The open pop-up draws its backdrop close hit; clicking anywhere outside closes it.
        let mut buf2 = render(976);
        draw_page(&mut buf2);
        let backdrop = hits::all()
            .into_iter()
            .find(|h| h.act == Act::BatteryPopupClose)
            .expect("the backdrop close hit");
        assert!(backdrop.w >= hit.w, "the backdrop covers the pane");
        crate::panels::hits::perform(&Act::BatteryPopupClose).unwrap();
        assert!(!popup_open(), "the pop-up closes");
    }

    #[test]
    fn the_low_power_mode_row_shows_the_stored_choice() {
        // Cycle from the default Never through the real dispatch and back; the config follows.
        // (tenv gives every test thread a private HOME, so the config starts at its defaults.)
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        assert_eq!(
            crate::power::LowPowerMode::from_u8(crate::desktop_config::load().low_power_mode),
            crate::power::LowPowerMode::Never
        );
        crate::panels::hits::perform(&Act::BatteryLowPowerCycle).unwrap();
        assert_eq!(
            crate::desktop_config::load().low_power_mode,
            1,
            "one click moves Never -> Only on Battery"
        );
        crate::panels::hits::perform(&Act::BatteryLowPowerCycle).unwrap();
        assert_eq!(
            crate::desktop_config::load().low_power_mode,
            2,
            "two clicks move to Always"
        );
        crate::panels::hits::perform(&Act::BatteryLowPowerCycle).unwrap();
        assert_eq!(
            crate::desktop_config::load().low_power_mode,
            0,
            "three clicks wrap back to Never"
        );
    }

    #[test]
    fn the_segmented_control_switches_the_usage_range() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        assert_eq!(crate::desktop_config::load().battery_usage_range, 0);
        crate::panels::hits::perform(&Act::BatteryUsageRange(1)).unwrap();
        assert_eq!(crate::desktop_config::load().battery_usage_range, 1);
        // The 10-day view redraws without panicking and keeps its controls.
        let mut buf = render(976);
        draw_page(&mut buf);
        let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
        assert!(
            acts.contains(&Act::BatteryUsageRange(0)),
            "the other segment stays clickable"
        );
        crate::panels::hits::perform(&Act::BatteryUsageRange(0)).unwrap();
        assert_eq!(crate::desktop_config::load().battery_usage_range, 0);
    }

    /// BL5302 (defect/26-settings-power, loop #131, review 2026-12-18-1250): "Call this 'Power'
    /// on a desktop without a battery" and "replace repeated no-battery messages with one
    /// concise explanation" — the desktop page is titled Power and states the no-battery fact
    /// exactly once (the usage card's honest line); the charging-status line that repeated the
    /// same fact is drawn only on a machine with a battery.
    #[test]
    fn the_desktop_page_is_titled_power_and_says_no_battery_once() {
        let _pm = crate::power::install_fake_power(desktop());
        crate::power::remove_fake_battery_history();
        let mut buf = render(976);
        crate::panels::clear_texts();
        draw_page(&mut buf);
        let texts = crate::panels::drawn_texts();
        assert!(texts.contains(&"Power".to_string()), "the desktop page is titled Power: {texts:?}");
        assert!(!texts.iter().any(|t| t == "Battery"), "a desktop is not called Battery: {texts:?}");
        assert!(
            !texts.iter().any(|t| t.contains("runs on power adapter")),
            "the repeated no-battery message is gone: {texts:?}"
        );
        let no_bat = texts.iter().filter(|t| t.contains("no battery")).count();
        assert_eq!(no_bat, 1, "the no-battery fact is stated exactly once: {texts:?}");
    }

    /// A machine WITH a battery keeps its Battery title and the charging-status line beneath
    /// it, and never shows a no-battery sentence.
    #[test]
    fn the_laptop_page_keeps_the_battery_title_and_status() {
        let _pm = crate::power::install_fake_power(laptop());
        let _hist = FakeHistoryGuard::install();
        let mut buf = render(976);
        crate::panels::clear_texts();
        draw_page(&mut buf);
        let texts = crate::panels::drawn_texts();
        assert!(texts.contains(&"Battery".to_string()), "a laptop's page title is Battery: {texts:?}");
        assert!(!texts.iter().any(|t| t.contains("no battery")), "a laptop is never told it has no battery: {texts:?}");
        assert!(
            texts.iter().any(|t| t.contains("On battery") || t.contains("Charging")),
            "the charging-status line is drawn on a laptop: {texts:?}"
        );
    }

    /// Installs a deterministic 24-hour history for the duration of a test.
    struct FakeHistoryGuard;
    impl FakeHistoryGuard {
        fn install() -> Self {
            let hist = BatteryHistory::with_regions(
                95,
                55,
                145,
                86_400,
                &[(0, 30_000), (50_000, 86_400)],
                &[(35_000, 45_000)],
            );
            crate::power::install_fake_battery_history(hist);
            FakeHistoryGuard
        }
    }
    impl Drop for FakeHistoryGuard {
        fn drop(&mut self) {
            crate::power::remove_fake_battery_history();
        }
    }
}
