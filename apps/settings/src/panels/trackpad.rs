//! BL9900 (owner/settings-mac-trackpad): the macOS-style Trackpad page — Settings' own destination for the
//! trackpad, beside (and after) the combined Mouse & Touchpad row.
//!
//! Layout per the reference (/srv/sankasi/design-review/mac-settings-1215/mac/trackpad.png): the trackpad
//! and the gesture-demo previews at the top, the Point & Click / Scroll & Zoom / More Gestures segmented tabs,
//! and on Point & Click a card with the Tracking speed slider (Slow/Fast), the Click slider (Light/Medium/Firm),
//! the Force Click and haptic feedback switch with its firm-press explanation, the Look up & data detectors and
//! Secondary click popup buttons, and the Tap to click switch with its "Tap with one finger" secondary text.
//! The page finishes with the Set Up Bluetooth Trackpad… and help buttons.
//!
//! Everything is drawn from real settings: the Tracking speed slider is the touchpad sensitivity (0.1–3.0) the
//! compositor applies through libinput, Tap to click writes the same tap-to-click flag the Mouse & Touchpad
//! section writes. The other tabs' contents still need their macOS reference, so they say where their controls
//! live instead of inventing a layout.
//!
//! Design rule (BL9956): every surface here is a SOLID material from the one central API (`sankasi_ui::material`)
//! — no glass on the body, the cards or the pop-up.

use super::hits::{self, Act};
use super::{caption_size, draw_text};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The tracking speed's range, as the touchpad sensitivity: 0.1 (Slow) to 3.0 (Fast), step 0.1.
const SPEED_MIN: f64 = 0.1;
const SPEED_MAX: f64 = 3.0;
/// The tick stops of the Tracking speed track: one every 10 % of the track.
const SPEED_STOPS: u8 = 10;
/// The tab of an index (clamped to the three tabs).
fn tab_name(tab: u8) -> &'static str {
    TABS[tab.min(2) as usize]
}

/// The Click slider's stops.
const CLICK_STOPS: u8 = 3;
/// The tabs of the page.
const TABS: [&str; 3] = ["Point & Click", "Scroll & Zoom", "More Gestures"];
/// The page's title.
const PAGE_TITLE: &str = "Trackpad";

thread_local! {
    /// The open help pop-up, with the anchor rect (the help button it opened from).
    static OPEN_HELP: std::cell::RefCell<Option<(i32, i32, u32, u32)>> = const { std::cell::RefCell::new(None) };
    /// Tests: the texts the page drew, in order (text, x, y), so the drawing tests can look at the labels.
    static TEXT_LOG: std::cell::RefCell<Vec<(String, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Open the help pop-up anchored on `anchor` (the help button rect that was clicked).
pub fn open_help(anchor: (i32, i32, u32, u32)) {
    OPEN_HELP.with(|p| *p.borrow_mut() = Some(anchor));
}

/// Close the open help pop-up.
pub fn close_help() {
    OPEN_HELP.with(|p| *p.borrow_mut() = None);
}

/// Tests: forget the drawn texts.
pub fn clear_text_log() {
    TEXT_LOG.with(|t| t.borrow_mut().clear());
}

/// Tests: the texts drawn since the last [`clear_text_log`].
pub fn drawn_text() -> Vec<(String, i32, i32)> {
    TEXT_LOG.with(|t| t.borrow().clone())
}

// ---------------------------------------------------------------------------
// Pure helpers (unit-tested below)
// ---------------------------------------------------------------------------

/// The click pressure label of a stop on the Click slider.
pub fn click_label(force: u8) -> &'static str {
    match force {
        0 => "Light",
        2 => "Firm",
        _ => "Medium",
    }
}

/// The popup-button text of the Look up & data detectors row for a trigger mode.
pub fn lookup_label(mode: u8) -> &'static str {
    if mode == 0 { "Force Click with One Finger" } else { "Click with One Finger" }
}

/// The popup-button text of the Secondary click row for a trigger mode.
pub fn secondary_label(mode: u8) -> &'static str {
    if mode == 0 { "Click with Two Fingers" } else { "Click with Three Fingers" }
}

/// The tracking speed (0.1–3.0, step 0.1) of a percentage along the track: 0 % = Slow, 100 % = Fast.
pub fn speed_for_pct(pct: u8) -> f64 {
    let sens = SPEED_MIN + pct as f64 / 100.0 * (SPEED_MAX - SPEED_MIN);
    (sens * 10.0).round() / 10.0
}

/// The percentage along the track a sensitivity sits at (the thumb's drawn position). Sensitivities the 0.1
/// step does not name (an old config written by another scale) fall between stops; the track has no stop there.
/// The stop of a percentage is the nearest tenth, so the thumb of `pct_for_sensitivity(speed_for_pct(p))` is p.
pub fn pct_for_sensitivity(sens: f64) -> u8 {
    let r = (sens - SPEED_MIN) / (SPEED_MAX - SPEED_MIN) * 100.0;
    // The tiny nudge keeps a stop on its own tenth: 0.7 is 20.689655172413794 − a rounding hair under 20.7, and
    // the thumb of the stop must sit on that stop.
    let nudged = if r > 0.0 { r + 1e-4 } else { r };
    nudged.round().clamp(0.0, 100.0) as u8
}

/// The help pop-up's lines: what the page's controls do and where the related controls live.
pub fn help_lines() -> Vec<String> {
    vec![
        "Tracking speed is the touchpad sensitivity the compositor applies through libinput (Slow 0.1 to Fast 3.0).".into(),
        "Tap to click is the same tap-to-click setting as the Mouse & Touchpad pane in the sidebar.".into(),
        "Click pressure, Force Click and the two popup buttons are kept in the desktop settings; a trackpad without force support never force-clicks.".into(),
        "Scroll & Zoom and More Gestures need their macOS reference; their controls stay on the Mouse & Touchpad pane for now.".into(),
    ]
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// Draw the Trackpad page at (x, y) with content width `w`; returns the y just below the page.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
) -> i32 {
    let cfg = crate::desktop_config::load();
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let accent = theme.token("accent").unwrap_or(theme.accent);

    // The title.
    let title_y = y;
    let mut title_font = FontCache::with_weight(16.0, 600);
    log_text(PAGE_TITLE, x, title_y);
    draw_text(buf, &mut title_font, x, title_y, PAGE_TITLE, ink);
    let mut ry = title_y + title_font.line_height().ceil() as i32 + 12;

    // The previews: the trackpad outline and the gesture demo, side by side.
    let gap = 12i32;
    let pv_w = ((w as i32 - gap) / 2).max(40) as u32;
    let pv_h = 170u32;
    draw_trackpad_preview(buf, theme, x, ry, pv_w, pv_h);
    draw_gesture_preview(buf, theme, x + pv_w as i32 + gap, ry, pv_w, pv_h);
    ry += pv_h as i32 + 12;

    // The Point & Click / Scroll & Zoom / More Gestures segmented tabs.
    ry = draw_segmented_tabs(buf, theme, font, x, ry, w, cfg.trackpad_tab, accent, muted);

    match cfg.trackpad_tab.min(2) {
        0 => ry = draw_point_and_click(buf, theme, font, x, ry, w, &cfg, accent, muted),
        _ => ry = draw_tab_pending(buf, theme, font, x, ry, w, cfg.trackpad_tab, muted),
    }
    ry += 12;

    // The Set Up Bluetooth Trackpad… and help buttons at the foot of the page.
    let bottom = draw_footer(buf, theme, font, x, ry, w, ink, muted);

    // The open help pop-up draws over the page and owns the clicks outside it (the backdrop closes it).
    draw_help_overlay(buf, theme, font, x, y, w, bottom);
    bottom
}

/// A solid card of the page: the one central material's card body with its hairline (owner rule BL9956: no glass).
fn draw_solid_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32, radius: u32) {
    let m = sankasi_ui::material::Material::card(theme.dark);
    super::note_bottom(y + h as i32);
    buf.fill_rounded_rect(x, y, w, h, radius, m.body);
    if let Some(hairline) = m.hairline {
        let a = m.hairline_alpha;
        let blend = |c: [u8; 3]| [
            (c[0] as f32 * (1.0 - a) + hairline[0] as f32 * a) as u8,
            (c[1] as f32 * (1.0 - a) + hairline[1] as f32 * a) as u8,
            (c[2] as f32 * (1.0 - a) + hairline[2] as f32 * a) as u8,
        ];
        let rim = blend(m.body);
        // BL9967: one rounded outline that follows the card's own corners. The old hairline was four straight
        // edges over the rounded body, which read as a square box with four loose nicks at the corners.
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, y as f32, w as f32, h as f32, radius as f32, 1.0, rim);
    }
}

/// The page's card body: the central solid material's card body (owner rule BL9956: no glass).
pub(crate) fn card_body(theme: &Theme) -> [u8; 3] {
    sankasi_ui::material::Material::card(theme.dark).body
}

/// The left preview: the trackpad outline with its centre point, as in the reference.
fn draw_trackpad_preview(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    draw_solid_card(buf, theme, x, y, w, h, 10);
    let card_fill = card_body(theme);
    let outline = theme.token("text_primary").unwrap_or(theme.fg);
    let pad = 36i32;
    let bw = (w as i32 - pad * 2).max(40) as u32;
    let bh = (h as i32 - pad * 2).max(40) as u32;
    let bx = x + (w as i32 - bw as i32) / 2;
    let by = y + (h as i32 - bh as i32) / 2;
    // The rounded outline: the stroke, then the inside back to the card's fill.
    let r = 14u32;
    buf.fill_rounded_rect(bx, by, bw, bh, r, outline);
    buf.fill_rounded_rect(bx + 3, by + 3, bw.saturating_sub(6), bh.saturating_sub(6), r - 3, card_fill);
    // The centre point.
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let cx = bx as f32 + bw as f32 / 2.0;
    let cy = by as f32 + bh as f32 / 2.0;
    sankasi_toolkit::controls::aa_circle(buf, cx, cy, 6.0, accent);
}

/// The right preview: the gesture demo — a solid blue card with a window mock, a pointer and a two-finger
/// scroll trail, as in the reference.
fn draw_gesture_preview(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    // The reference's demo card is a blue tint of the accent; it stays a solid fill (owner rule BL9956).
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let mix = |c: [u8; 3], k: f32| [
        (c[0] as f32 * (1.0 - k) + accent[0] as f32 * k) as u8,
        (c[1] as f32 * (1.0 - k) + accent[1] as f32 * k) as u8,
        (c[2] as f32 * (1.0 - k) + accent[2] as f32 * k) as u8,
    ];
    let dark = |c: [u8; 3]| mix(c, 0.55);
    let light = |c: [u8; 3]| mix(c, 0.2);
    let blue = mix([20, 20, 24], 0.62);
    let blue_deep = dark([10, 12, 40]);
    let blue_light = light([120, 150, 220]);
    buf.fill_rounded_rect(x, y, w, h, 10, blue);
    // The window mock.
    let win_x = x + w as i32 / 8;
    let win_w = (w as i32 * 3 / 4).max(40) as u32;
    let win_y = y + 16;
    let win_h = h.saturating_sub(32);
    buf.fill_rounded_rect(win_x, win_y, win_w, win_h, 8, blue_deep);
    // Title-bar dots.
    let dot_y = win_y + 10;
    for (i, c) in [[255u8, 95, 87], [255, 189, 46], [39, 201, 63]].iter().enumerate() {
        sankasi_toolkit::controls::aa_circle(buf, (win_x + 14 + i as i32 * 12) as f32, dot_y as f32, 3.5, *c);
    }
    // The window's text lines and two tiles.
    let line = blue_light;
    for (i, frac) in [0.7f64, 0.55, 0.65, 0.5].iter().enumerate() {
        let ly = win_y + 20 + i as i32 * 11;
        buf.fill_rounded_rect(win_x + 12, ly, (win_w as f64 * frac) as u32, 4, 2, line);
    }
    let tile_y = win_y + win_h as i32 - 44;
    buf.fill_rounded_rect(win_x + 12, tile_y, 36, 30, 6, blue_light);
    buf.fill_rounded_rect(win_x + 56, tile_y, 36, 30, 6, blue_deep);
    buf.fill_rounded_rect(win_x + 56, tile_y, 36, 30, 6, [255u8, 122, 60]);
    // The pointer.
    let px = (x + w as i32 * 3 / 5) as f32;
    let py = (win_y + 26) as f32;
    buf.fill_rounded_rect(px as i32, py as i32, 2, 10, 0, [255u8, 255, 255]);
    buf.fill_rounded_rect(px as i32 + 2, py as i32 + 4, 8, 2, 0, [255u8, 255, 255]);
    buf.fill_rounded_rect(px as i32 + 2, py as i32 + 6, 2, 8, 0, [255u8, 255, 255]);
    // The gesture trail: a vertical dotted line under the window (a two-finger scroll).
    let trail = [214u8, 226, 247];
    let tx = x + w as i32 / 2;
    let ty = win_y + win_h as i32 + 6;
    let mut dy = 0;
    while ty + dy + 3 < y + h as i32 {
        buf.fill_rounded_rect(tx - 1, ty + dy, 3, 4, 1, trail);
        dy += 7;
    }
}

/// The page's three-way segmented control (Point & Click / Scroll & Zoom / More Gestures), as in the reference;
/// not a notebook: it picks which page's card shows, it does not page the pane (BL2068).
fn draw_segmented_tabs(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    ry: i32,
    w: u32,
    selected: u8,
    accent: [u8; 3],
    muted: [u8; 3],
) -> i32 {
    let seg_h = 30i32;
    let track = theme.token("surface_variant").unwrap_or(theme.panel);
    buf.fill_rounded_rect(x, ry, w, seg_h as u32, 6, track);
    let cell = (w / 3) as i32;
    let lh = font.line_height().ceil() as i32;
    let divider = theme.token("border").unwrap_or([90, 95, 105]);
    for (i, label) in TABS.iter().enumerate() {
        let cx = x + i as i32 * cell;
        let cw = if i == 2 { w as i32 - 2 * cell } else { cell };
        let lw = font.measure(label).ceil() as i32;
        let text = if i as u8 == selected {
            buf.fill_rounded_rect(cx + 2, ry + 2, (cw - 4) as u32, seg_h as u32 - 4, 5, accent);
            theme.token("accent_fg").unwrap_or(theme.accent_fg)
        } else {
            muted
        };
        log_text(label, cx + (cw - lw) / 2, ry + (seg_h - lh) / 2);
        draw_text(buf, font, cx + (cw - lw) / 2, ry + (seg_h - lh) / 2, label, text);
        hits::add(cx, ry, cw as u32, seg_h as u32, Act::TrackpadTab(i as u8));
        // The dividers between the segments (over the track, not over the selected segment).
        if i < 2 {
            buf.fill_rect(cx + cw - 1, ry + 7, 1, (seg_h - 14) as u32, divider);
        }
    }
    ry + seg_h + 12
}

/// The Point & Click card: every control of the reference's card, in its order.
fn draw_point_and_click(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    ry: i32,
    w: u32,
    cfg: &crate::desktop_config::DesktopConfig,
    accent: [u8; 3],
    muted: [u8; 3],
) -> i32 {
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let divider = theme.token("border").unwrap_or([41, 46, 54]);

    let cap = caption_size();
    let lh = font.line_height().ceil() as i32;
    let label_h = lh;
    let caption_h = FontCache::new(cap).line_height().ceil() as i32;
    // BL9967: the slider row is tall enough for the caption line under its track, so the hairline that separates
    // the rows falls below "Slow/Fast" and "Light/Medium/Firm" instead of through them.
    let slider_row = slider_row_h(label_h, caption_h);
    let switch_row = label_h + caption_h + 10; // label + explanation
    let popup_row = 44;

    // Rows, separated by hairlines with a 12 px pad at the head and foot of the card.
    let rows_h = slider_row * 2 + switch_row + popup_row * 2 + 28;
    let card_h = rows_h + 12 + 12;
    draw_solid_card(buf, theme, x, ry, w, card_h as u32, 10);
    let cx = x + 16;
    let cw = w.saturating_sub(32);
    let mut cy = ry + 12;

    // The slider rows share one track geometry: right-aligned, a little over half the row's width.
    let track_w = (cw as f32 * 0.62) as u32;
    let track_x = cx + cw as i32 - track_w as i32;

    // Row 1: Tracking speed — label left, slider right with tick stops and Slow/Fast beneath.
    let speed = cfg.touchpad_sensitivity.clamp(SPEED_MIN, SPEED_MAX);
    draw_slider_row(
        buf,
        theme,
        font,
        cx,
        cy,
        cw,
        "Tracking speed",
        track_x,
        track_w,
        slider_row,
        pct_for_sensitivity(speed),
        SPEED_STOPS,
        &["Slow", "Fast"],
        accent,
        ink,
        muted,
        Act::TrackpadTrackingSpeedPct(0),
    );
    cy += slider_row;
    buf.fill_rect(cx, cy, cw, 1, divider);

    // Row 2: Click — label left, slider right with Light/Medium/Firm beneath.
    let force = cfg.trackpad_click_force.min(2);
    let click_mid = [
        click_label(0),
        click_label(1),
        click_label(2),
    ];
    draw_slider_row(
        buf,
        theme,
        font,
        cx,
        cy,
        cw,
        "Click",
        track_x,
        track_w,
        slider_row,
        force * 50,
        CLICK_STOPS,
        &click_mid,
        accent,
        ink,
        muted,
        Act::TrackpadClickForce(0),
    );
    cy += slider_row;
    buf.fill_rect(cx, cy, cw, 1, divider);

    // Row 3: Force Click and haptic feedback — label + firm-press explanation, switch right.
    let r3 = cy;
    log_text("Force Click and haptic feedback", cx, r3);
    draw_text(buf, font, cx, r3, "Force Click and haptic feedback", ink);
    let mut f = FontCache::new(cap);
    let explanation = "Click then press firmly for Quick Look, Look up, and variable speed media controls; haptic feedback needs a precision trackpad.";
    let shown = super::fit_row_text(&mut f, explanation, cw - 64);
    draw_text(buf, &mut f, cx, r3 + label_h + 4, &shown, muted);
    let (tx, ty) = switch_slot(cx, cw, r3, switch_row);
    super::draw_toggle(buf, tx, ty, cfg.trackpad_force_click_feedback, theme);
    hits::add_keyed(cx, r3, cw, switch_row as u32, Act::TrackpadForceClickToggle, "trackpad-force-click".into());
    cy += switch_row;
    buf.fill_rect(cx, cy, cw, 1, divider);

    // Row 4: Look up & data detectors — popup button right.
    let r4 = cy;
    draw_popup_row(
        buf,
        theme,
        font,
        cx,
        r4,
        cw,
        popup_row,
        "Look up & data detectors",
        lookup_label(cfg.trackpad_lookup_mode),
        Act::TrackpadLookupCycle,
        ink,
        muted,
    );
    cy += popup_row;
    buf.fill_rect(cx, cy, cw, 1, divider);

    // Row 5: Secondary click — popup button right.
    let r5 = cy;
    draw_popup_row(
        buf,
        theme,
        font,
        cx,
        r5,
        cw,
        popup_row,
        "Secondary click",
        secondary_label(cfg.trackpad_secondary_click),
        Act::TrackpadSecondaryCycle,
        ink,
        muted,
    );
    cy += popup_row;
    buf.fill_rect(cx, cy, cw, 1, divider);

    // Row 6: Tap to click — secondary text under the label, switch right.
    let r6 = cy;
    log_text("Tap to click", cx, r6);
    draw_text(buf, font, cx, r6, "Tap to click", ink);
    let mut f = FontCache::new(cap);
    log_text("Tap with one finger", cx, r6 + label_h + 4);
    draw_text(buf, &mut f, cx, r6 + label_h + 4, "Tap with one finger", muted);
    let (tx, ty) = switch_slot(cx, cw, r6, switch_row);
    super::draw_toggle(buf, tx, ty, cfg.tap_to_click, theme);
    hits::add_keyed(cx, r6, cw, switch_row as u32, Act::TrackpadTapToClickToggle, "trackpad-tap-to-click".into());

    ry + card_h as i32
}

/// A tab whose macOS reference has not landed yet: say where its controls live.
fn draw_tab_pending(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    ry: i32,
    w: u32,
    tab: u8,
    muted: [u8; 3],
) -> i32 {
    let lh = font.line_height().ceil() as i32;
    let name = tab_name(tab);
    let line = format!("The {name} controls stay on the Mouse & Touchpad pane until the macOS reference lands.");
    let second = "Natural scrolling, two-finger scroll and the gesture switches there cover the same settings today.";
    let card_h = (lh + 4 + lh + 24) as u32;
    draw_solid_card(buf, theme, x, ry, w, card_h, 10);
    let mut f = FontCache::new(caption_size());
    let a = super::fit_row_text(&mut f, &line, w - 32);
    let b = super::fit_row_text(&mut f, second, w - 32);
    log_text(&a, x + 16, ry + 12);
    log_text(&b, x + 16, ry + 12 + lh + 4);
    draw_text(buf, &mut f, x + 16, ry + 12, &a, muted);
    draw_text(buf, font, x + 16, ry + 12 + lh + 4, &b, muted);
    ry + card_h as i32
}

/// Where a switch sits: right-aligned, vertically centred in its row (the shared 40 x 22 switch).
fn switch_slot(x: i32, w: u32, row_y: i32, row_h: i32) -> (i32, i32) {
    (x + w as i32 - 40, row_y + (row_h - 22) / 2)
}

/// A slider row: the label at the left, the slider at the right with its tick stops and the stop captions beneath.
/// `pct` is 0..=100; the `stops` captions are spread beneath the track (first left, last right, the rest centred).
#[allow(clippy::too_many_arguments)]
fn draw_slider_row(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cx: i32,
    cy: i32,
    _cw: u32,
    label: &str,
    track_x: i32,
    track_w: u32,
    row_h: i32,
    pct: u8,
    stops: u8,
    captions: &[&str],
    accent: [u8; 3],
    ink: [u8; 3],
    muted: [u8; 3],
    act_family: Act,
) {
    let lh = font.line_height().ceil() as i32;
    // BL9967: the label, the track band and the captions each sit inside the row (top pad, label, gap, band,
    // caption, bottom pad); the caller sizes the row with slider_row_h so nothing overflows into the next one.
    let label_y = cy + SLIDER_PAD;
    log_text(label, cx, label_y);
    draw_text(buf, font, cx, label_y, label, ink);
    // The track band: the label line plus the gap, the 20 px thumb centred in it.
    let track_y = cy + SLIDER_PAD + lh + SLIDER_GAP;
    draw_slider(buf, theme, track_x, track_y, track_w, pct, accent);
    // One stop per tick: the hit of stop `i` covers its slice of the track; the speed's stop `i` is the track's
    // i * 100 / (stops - 1) percent, the click's is pressure `i`.
    let denom = (stops - 1).max(1) as f64;
    let click = matches!(act_family, Act::TrackpadClickForce(_));
    for i in 0..stops {
        let pct_i = (i as f64 / denom * 100.0).round() as u8;
        let seg_x = track_x + (track_w as f64 * (i as f64 / denom)) as i32;
        let seg_end = if i + 1 == stops {
            track_x + track_w as i32
        } else {
            track_x + (track_w as f64 * ((i + 1) as f64 / denom)) as i32
        };
        let act = if click { Act::TrackpadClickForce(i) } else { Act::TrackpadTrackingSpeedPct(pct_i) };
        hits::add(seg_x, cy, (seg_end - seg_x).max(1) as u32, row_h as u32, act);
    }
    // The captions beneath the track: inside the row, above the separator the caller draws under it.
    let cap_y = track_y + SLIDER_BAND;
    let mut f = FontCache::new(caption_size());
    let n = captions.len();
    for (i, cap) in captions.iter().enumerate() {
        let wpx = f.measure(cap).ceil() as i32;
        let t = if n == 1 { 0.5 } else { i as f64 / (n - 1) as f64 };
        let centre = track_x + (track_w as f64 * t) as i32;
        let tx = (centre - wpx / 2).clamp(track_x, track_x + track_w as i32 - wpx);
        log_text(cap, tx, cap_y);
        draw_text(buf, &mut f, tx, cap_y, cap, muted);
    }
}

/// BL9967: the pad above the label and below the captions of a slider row.
pub const SLIDER_PAD: i32 = 8;
/// BL9967: the gap between a slider row's label line and its track.
pub const SLIDER_GAP: i32 = 6;
/// BL9967: the track band's height (the 20 px thumb inside it).
pub const SLIDER_BAND: i32 = 22;

/// BL9967: how tall a slider row must be for its label, track and end captions to sit inside it.
pub fn slider_row_h(label_h: i32, caption_h: i32) -> i32 {
    SLIDER_PAD * 2 + label_h + SLIDER_GAP + SLIDER_BAND + caption_h
}

/// The reference's slider: a thin track with the accent fill up to the thumb, tick stops and a round thumb.
fn draw_slider(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, pct: u8, accent: [u8; 3]) {
    let track = theme.token("surface_variant").unwrap_or(theme.panel);
    let th = 4u32;
    buf.fill_rounded_rect(x, y, w, th, 2, track);
    let fill_w = (w as f64 * pct as f64 / 100.0) as u32;
    if fill_w > 0 {
        buf.fill_rounded_rect(x, y, fill_w.min(w), th, 2, accent);
    }
    // The thumb: the end of the fill, a white circle with a ring.
    let cx = x as f32 + fill_w.min(w) as f32;
    let cy = y as f32 + th as f32 / 2.0;
    let ring = theme.token("border").unwrap_or([90, 95, 105]);
    let thumb = theme.token("text_primary").unwrap_or([255u8, 255, 255]);
    let thumb = if theme.dark { [246u8, 246, 246] } else { thumb };
    sankasi_toolkit::controls::aa_circle(buf, cx, cy, 10.0, ring);
    sankasi_toolkit::controls::aa_circle(buf, cx, cy, 8.5, thumb);
}

/// A popup-button row: the label at the left, the capsule with its value and chevron at the right.
fn draw_popup_row(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    cx: i32,
    ry: i32,
    cw: u32,
    row_h: i32,
    label: &str,
    value: &str,
    act: Act,
    ink: [u8; 3],
    muted: [u8; 3],
) {
    let lh = font.line_height().ceil() as i32;
    let label_y = super::row_text_y(font, ry, row_h as u32);
    log_text(label, cx, label_y);
    draw_text(buf, font, cx, label_y, label, ink);
    // The capsule: right-aligned, its text in the muted colour (the reference's value text), its chevron in a
    // 20 px well at its right end.
    let mut vf = FontCache::with_weight(13.0, 500);
    let vw = vf.measure(value).ceil() as i32;
    let capsule_w = vw + 10 + 30;
    let capsule_h = 28i32;
    let cap_x = cx + cw as i32 - capsule_w;
    let cap_y = ry + (row_h - capsule_h) / 2;
    let well = theme.token("surface_variant").unwrap_or(theme.panel);
    buf.fill_rounded_rect(cap_x, cap_y, capsule_w as u32, capsule_h as u32, 6, well);
    log_text(value, cap_x + 10, cap_y + (capsule_h - lh) / 2);
    draw_text(buf, &mut vf, cap_x + 10, cap_y + (capsule_h - lh) / 2, value, muted);
    // The up/down chevron in its well.
    let chev_cx = cap_x + capsule_w - 15;
    let chev_cy = cap_y + capsule_h / 2;
    for i in 0..3 {
        buf.fill_rect(chev_cx - 1 - i, chev_cy - 5 + i, (3 + i * 2) as u32, 1, muted);
        buf.fill_rect(chev_cx - 1 - i, chev_cy + 2 + (2 - i), (3 + i * 2) as u32, 1, muted);
    }
    hits::add(cap_x, cap_y, capsule_w as u32, capsule_h as u32, act);
}

/// The Set Up Bluetooth Trackpad… and help buttons at the foot of the page, right-aligned as in the reference.
fn draw_footer(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    ry: i32,
    w: u32,
    ink: [u8; 3],
    muted: [u8; 3],
) -> i32 {
    let help_d = 28u32;
    let btn_h = 28u32;
    let btn_bg = theme.token("surface_variant").unwrap_or(theme.panel);
    let foot_y = ry + 4;
    let help_x = x + w as i32 - help_d as i32;
    // The optional button's label with the real glyph set.
    let mut opt_font = FontCache::with_weight(13.0, 500);
    let opt_label = "Set Up Bluetooth Trackpad…";
    let lh = opt_font.line_height().ceil() as i32;
    let opt_w = opt_font.measure(opt_label).ceil() as i32 + 24;
    let opt_x = help_x - opt_w as i32 - 8;
    buf.fill_rounded_rect(opt_x, foot_y, opt_w as u32, btn_h, 6, btn_bg);
    log_text(opt_label, opt_x + 12, foot_y + (btn_h as i32 - lh) / 2);
    draw_text(buf, &mut opt_font, opt_x + 12, foot_y + (btn_h as i32 - lh) / 2, opt_label, ink);
    hits::add_keyed(opt_x, foot_y, opt_w as u32, btn_h, Act::TrackpadBluetoothSetup, "trackpad-setup-bluetooth".into());
    // The help button: the real help glyph on the same capsule.
    if sankasi_toolkit::icon_theme::render_scaled("help-circle", 18, 1, muted).is_none() {
        draw_text(buf, font, help_x + (help_d as i32 - font.line_height().ceil() as i32) / 2, foot_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "?", muted);
    } else if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled("help-circle", 18, 1, muted) {
        sankasi_toolkit::icons::blit_icon(buf, &bmp, help_x + (help_d as i32 - 18) / 2, foot_y + (btn_h as i32 - 18) / 2);
    }
    hits::add_keyed(help_x, foot_y, help_d, help_d, Act::TrackpadHelp, "trackpad-help".into());
    foot_y + btn_h as i32 + 10
}

/// Wrap `text` to words that fit `max` px (a pop-up's body lines).
fn wrap_to_width(font: &mut FontCache, text: &str, max: u32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if font.measure(&next).ceil() as u32 > max && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// The help pop-up overlay: a backdrop that closes the pop-up on any outside click, and the pop-up itself.
fn draw_help_overlay(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    bottom: i32,
) {
    let Some(anchor) = OPEN_HELP.with(|p| p.borrow().clone()) else { return };
    // The backdrop owns clicks outside the pop-up (the pop-up's own controls are registered after it and win).
    let bh = (bottom - y).max(0);
    if bh > 0 {
        hits::add(x, y, w, bh as u32, Act::TrackpadPopupClose);
    }

    let lines = help_lines();
    let pw = 380i32;
    let lh = font.line_height().ceil() as i32;
    // Wrap every line to the pop-up's width.
    let inner = pw - 28;
    let mut wrapped: Vec<String> = Vec::new();
    let mut wf = FontCache::new(font.size());
    for line in &lines {
        wrapped.extend(wrap_to_width(&mut wf, line, inner as u32));
    }
    let ph = 12 + lh + 8 + wrapped.len() as i32 * (lh + 4) + 12 + 28 + 12;
    // Right-aligned on its anchor button, clamped inside the content column; above the anchor if it does not fit below.
    let mut px = anchor.0 + anchor.2 as i32 - pw;
    px = px.max(x);
    if px + pw > x + w as i32 {
        px = (x + w as i32 - pw).max(x);
    }
    let mut py = anchor.1 + anchor.3 as i32 + 6;
    if py + ph > bottom {
        py = (anchor.1 - ph - 6).max(y);
    }

    // Solid pop-up material (owner rule BL9956: no glass on popovers).
    let m = sankasi_ui::material::Material::popover(theme.dark);
    #[cfg(test)]
    log_text("help-pop-up", px, py);
    buf.fill_rounded_rect(px, py, pw as u32, ph as u32, 10, m.body);
    if let Some(hairline) = m.hairline {
        let a = m.hairline_alpha;
        let rim = [
            (m.body[0] as f32 * (1.0 - a) + hairline[0] as f32 * a) as u8,
            (m.body[1] as f32 * (1.0 - a) + hairline[1] as f32 * a) as u8,
            (m.body[2] as f32 * (1.0 - a) + hairline[2] as f32 * a) as u8,
        ];
        buf.fill_rect(px, py, pw as u32, 1, rim);
        buf.fill_rect(px, py + ph - 1, pw as u32, 1, rim);
        buf.fill_rect(px, py, 1, ph as u32, rim);
        buf.fill_rect(px + pw - 1, py, 1, ph as u32, rim);
    }
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let mut title_font = FontCache::with_weight(13.0, 600);
    draw_text(buf, &mut title_font, px + 14, py + 12, PAGE_TITLE, ink);
    let mut ly = py + 12 + lh + 8;
    for line in &wrapped {
        draw_text(buf, font, px + 14, ly, line, muted);
        ly += lh + 4;
    }
    // The Done button closes it too.
    let close_label = "Done";
    let cw = font.measure(close_label).ceil() as i32 + 24;
    let cx = px + pw - cw - 12;
    let cy = py + ph - 28 - 12;
    let accent = theme.token("accent").unwrap_or(theme.accent);
    buf.fill_rounded_rect(cx, cy, cw as u32, 28, 6, accent);
    log_text(close_label, cx + 12, cy + (28 - lh) / 2);
    draw_text(buf, font, cx + 12, cy + (28 - lh) / 2, close_label, theme.token("accent_fg").unwrap_or(theme.accent_fg));
    hits::add(cx, cy, cw as u32, 28, Act::TrackpadPopupClose);
}

/// Tests: log what the page wrote at (x, y) — the same hook the drawing tests read with [`drawn_text`].
pub(crate) fn log_text(text: &str, x: i32, y: i32) {
    TEXT_LOG.with(|t| t.borrow_mut().push((text.to_string(), x, y)));
}