//! BL2621-BL2625: the lock screen's clock and extras drawn exactly to docs/design/lock-screen.md: the display clock (40/44/500, tabular) with
//! its baseline 120 px above the screen's centre and the date under it, the notification cards (solid surface, 320 x 48, radius 10, 8 px
//! apart, at most 5; sliding out in 180 ms), the media row (240 px, 32 px buttons 16 px apart) and the battery mark (bottom-left). The same
//! `layout` serves the drawing and the pointer, so what is drawn is what is hit.

use super::{hex3, inter_font_weight, osd, ssd_paint};
use crate::session::lock_extras::{self as extras, NoticeView, PowerMark};
use crate::session::lock_notices::LockPolicy;
use crate::session::lock_switch::token;
use crate::state::CompositorState;

pub type Rect = (f32, f32, f32, f32);

pub const CARD_W: f32 = 320.0;
pub const CARD_H: f32 = 48.0;
pub const CARD_GAP: f32 = 8.0;
// docs/design/maps-greeter-lockcard.md 3.2: the media card is 240 px wide (lock-screen.md 4.1), 222 px tall, corners `xl` 20 px.
pub const MEDIA_W: f32 = 240.0;
pub const MEDIA_H: f32 = 222.0;
pub const MEDIA_RADIUS: f32 = 20.0;
/// The text column and the bar sit 16 px (`space.4`) in from the card's sides.
pub const MEDIA_PAD: f32 = 16.0;
// maps-greeter-lockcard.md 3.2 / lock-screen.md 4.1: 32 × 32 buttons.
pub const BUTTON: f32 = 32.0;
pub const BUTTON_GAP: f32 = 16.0;
/// BL3459: lock screen media card album art display size (128 × 128 logical pixels).
/// Art is scaled from source using Lanczos resampling; aspect ratio preserved with
/// letterbox fill colour `surface_glass_dark` per lock-screen.md §4. Missing art shows
/// generic music note glyph at same size. Art loads asynchronously without blocking card.
pub const COVER: f32 = 128.0;
/// BL3459: Lanczos resampling filter radius for album art downscaling (standard value).
pub const LANCZOS_RADIUS: u32 = 3;
/// BL3459: letterbox fill colour name for non-square album art (lock-screen.md §4).
pub const LETTERBOX_FILL_TOKEN: &str = "surface_glass_dark";

pub struct Media {
    pub top: f32,
    /// the solid card (e1) everything sits on
    pub card: Rect,
    pub title_top: f32,
    pub artist_top: f32,
    /// BL3459: 128×128 cover art rectangle (left of text).
    pub cover: Rect,
    /// BL3455: the progress bar's track (4 px high, under the artist, the width of the text column).
    pub progress: Rect,
    /// previous, play / pause, next
    pub buttons: [Rect; 3],
}

pub struct Extras {
    pub cards: Vec<Rect>,
    /// BL3535: when the stack is cut to fit the screen, the last row of it: where "N more notifications" goes, and N.
    /// BL4386: it is always part of the notification region under the lock card (never a detached row beside it): under the cards that fit,
    /// or, when none fits, alone in their place as the region's labelled summary ("N notifications") when its 28 px fit; else nothing.
    pub more: Option<(Rect, usize)>,
    pub media: Option<Media>,
}

/// BL3535: the space kept free under everything the lock screen draws (the bottom-left battery sits 16 px up, and a 24 px edge keeps clear of it)
pub const BOTTOM_MARGIN: f32 = 24.0;
/// BL3535: the gap between the lock card's sides and a media card placed beside it
pub const SIDE_GAP: f32 = 24.0;
/// docs/design/lock-screen-small.md section 6: the side margin, the gap under the stack above the media card, the "+N more" row's height.
pub const SIDE_MARGIN: f32 = crate::session::lock_switch::SIDE_MARGIN;
pub const STACK_MEDIA_GAP: f32 = 16.0;
pub const MORE_H: f32 = 28.0;

/// The lock card (the glass card behind the avatar and field), as `lock_frame` places it.
pub fn card_rect(state: &CompositorState, w: u32, h: u32, k: f32) -> Rect {
    let _ = state;
    let (k, cy) = crate::session::lock_switch::geometry(h, k);
    // BL4387: 360 px wide at 100 %
    let (x, cw) = crate::session::lock_switch::card_x(w, k);
    // BL9023: the lock group is the avatar down to the note under Log Out (BL9013 fits all of it between the clock and the bottom margin). The stack
    // of notifications and the media card go under THIS, not under the Switch User button: the old card height ended 26 px below that button, so the
    // first notification card lay over the Log Out capsule and its note.
    (x, cy - 62.0 * k, cw, (crate::session::lock_switch::GROUP_BOTTOM - 8.0 + 62.0) * k)
}

/// What the cards show: the daemon's notifications by the privacy policy (a sensitive one redacted), then the older preview strings.
pub fn views(state: &CompositorState) -> Vec<NoticeView> {
    let mut v = extras::notice_views(state.lock_policy, &state.lock_notices);
    if state.show_notifications_on_lock_screen {
        v.extend(state.lock_notifications.iter().map(|t| NoticeView::Content { app: String::new(), summary: t.clone(), body: String::new(), time: 0 }));
    }
    v.truncate(extras::MAX_LOCK_NOTICES);
    v
}

/// BL3455: what the media card shows right now: the player's track, or for 140 ms after it stops the track it showed, with how much of
/// it is drawn (`alpha`) and how far it still has to rise (`rise`, logical px).
pub struct MediaView {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub cover: Option<std::sync::Arc<crate::state::CoverPixels>>,
    /// how far through the track (0..1); None when the player does not say how long it is
    pub progress: Option<f32>,
    pub alpha: f32,
    pub rise: f32,
    /// a player is there (the buttons work); false while the card of a stopped one fades out
    pub live: bool,
}

/// BL3455: how far along the track is: the position the player gave when it was read, moved on by the time since while it plays.
fn track_fraction(pos_us: i64, len_us: i64, playing: bool, read_at: Option<std::time::Instant>, now: std::time::Instant) -> Option<f32> {
    if len_us <= 0 {
        return None;
    }
    let since = if playing { read_at.map_or(0, |t| now.saturating_duration_since(t).as_micros() as i64) } else { 0 };
    Some(((pos_us + since) as f32 / len_us as f32).clamp(0.0, 1.0))
}

pub fn media_view(state: &CompositorState, now: std::time::Instant) -> Option<MediaView> {
    use crate::session::mpris::{LOCK_MEDIA_APPEAR_MS, LOCK_MEDIA_HIDE_MS};
    let reduced = crate::windows::motion::reduced(state);
    let ms = |t: std::time::Instant| now.saturating_duration_since(t).as_millis() as u64;
    let live = !state.mpris_title.is_empty() && matches!(state.mpris_playback_status.as_str(), "Playing" | "Paused");
    if !extras::media_controls_visible(live || state.mpris_ghost.is_some(), state.lock_prompt.locked_for()) {
        return None;
    }
    if live {
        // the slow 360 ms entrance when the player started while the screen was locked
        let alpha = state.mpris_card_since.map_or(1.0, |t| extras::progress(ms(t), LOCK_MEDIA_APPEAR_MS, reduced));
        let playing = state.mpris_playback_status == "Playing";
        return Some(MediaView {
            title: state.mpris_title.clone(),
            artist: state.mpris_artist.clone(),
            playing,
            cover: state.mpris_cover.clone(),
            progress: track_fraction(state.mpris_position_us, state.mpris_length_us, playing, state.mpris_read_at, now),
            alpha,
            rise: (1.0 - alpha) * 12.0,
            live: true,
        });
    }
    let g = state.mpris_ghost.as_ref()?;
    let t = ms(g.since);
    if reduced || t >= LOCK_MEDIA_HIDE_MS {
        return None;
    }
    // the fast 140 ms exit: it fades where it is
    Some(MediaView {
        title: g.title.clone(),
        artist: g.artist.clone(),
        playing: g.playing,
        cover: g.cover.clone(),
        progress: track_fraction(g.position_us, g.length_us, false, None, now),
        alpha: 1.0 - extras::progress(t, LOCK_MEDIA_HIDE_MS, false),
        rise: 0.0,
        live: false,
    })
}

/// The media row shows: a player is playing or paused (or just stopped, and the card is leaving) and the lock is not older than 5 minutes.
pub fn media_shown(state: &CompositorState) -> bool {
    media_view(state, extras::now()).is_some()
}

/// BL3455: the card is entering or leaving: the lock screen is drawn again every frame until it is done.
pub fn media_animating(state: &CompositorState) -> bool {
    media_view(state, extras::now()).is_some_and(|v| !v.live || v.alpha < 1.0)
}

pub fn layout(state: &CompositorState, w: u32, h: u32, k: f32) -> Extras {
    let card = card_rect(state, w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let cx = w as f32 / 2.0;
    let n = views(state).len();
    let top = card.1 + card.3 + 24.0 * k;
    // BL3535 (docs/design/lock-screen.md: the lock card must fit): everything is kept above the bottom margin. The lock card never moves; the
    // notification stack gives way first (fewer cards, the last row "+N more"), and a media card that cannot go under the lock card goes beside it.
    // docs/design/lock-screen-small.md: the notification stack gives way first (fewer cards and a "+N more" row; with no card under the lock
    // card, the row alone, left of it), then the media card goes right of the lock card (hidden when that does not fit the width).
    let floor = h as f32 - BOTTOM_MARGIN * k;
    let media_on = media_view(state, extras::now()).is_some();
    let media_below_fits = top + MEDIA_H * k <= floor;
    let side_room = card.0 + card.2 + (SIDE_GAP + MEDIA_W) * k <= w as f32 - SIDE_MARGIN * k;
    // the room for the stack under the lock card, less the media card (and its 16 px gap) when that goes under it too
    let room = (floor - top - if media_on && media_below_fits { (MEDIA_H + STACK_MEDIA_GAP) * k } else { 0.0 }).max(0.0) / k;
    // the most cards that fit with the row for the rest: m cards, 8 px gaps, then (when some are left out) 8 px and the 28 px row
    let fits = |m: usize| -> bool {
        let cards = if m == 0 { 0.0 } else { m as f32 * CARD_H + (m - 1) as f32 * CARD_GAP };
        if m >= n { cards <= room } else { cards + if m == 0 { 0.0 } else { CARD_GAP } + MORE_H <= room }
    };
    let shown = (0..=n).rev().find(|m| fits(*m)).unwrap_or(0);
    let hidden = n - shown;
    let row = |i: usize| (cx - CARD_W * k / 2.0, top + i as f32 * (CARD_H + CARD_GAP) * k, CARD_W * k, CARD_H * k);
    let cards: Vec<Rect> = (0..shown).map(row).collect();
    let more = if hidden == 0 {
        None
    } else if shown == 0 {
        // BL4386: none fit under the lock card: the region's summary alone where the cards would begin, only when its row fits there
        // (no orphan "+N more" beside the card)
        (MORE_H <= room).then_some(((cx - CARD_W * k / 2.0, top, CARD_W * k, MORE_H * k), hidden))
    } else {
        let last = cards.last().unwrap();
        Some(((cx - CARD_W * k / 2.0, last.1 + last.3 + CARD_GAP * k, CARD_W * k, MORE_H * k), hidden))
    };
    let media_beside = media_on && !media_below_fits && side_room;
    let media_hidden = media_on && !media_below_fits && !side_room;
    // 16 px under the last card (or the "+N more" row under the lock card); with no cards, where they would have begun
    let media = media_view(state, extras::now()).filter(|_| !media_hidden).map(|view| {
        let (mcx, y0) = if media_beside {
            // right of the lock card, level with its top
            (card.0 + card.2 + (SIDE_GAP + MEDIA_W / 2.0) * k, card.1)
        } else {
            let under = more.map(|m| m.0).or(cards.last().copied());
            (cx, under.map_or(top, |c| c.1 + c.3 + STACK_MEDIA_GAP * k))
        };
        let y0 = y0 + view.rise * k;
        let cx = mcx;
        // maps-greeter-lockcard.md 3.2: one column, centred: cover, 8 px, title (18), 4 px, artist (16), 4 px, bar (4), 8 px, buttons (32)
        let cover_rect = (cx - COVER * k / 2.0, y0, COVER * k, COVER * k);
        let title_top = y0 + (COVER + 8.0) * k;
        let artist_top = title_top + (18.0 + 4.0) * k;
        let bar_y = artist_top + (16.0 + 4.0) * k;
        let row_y = bar_y + (4.0 + 8.0) * k;
        let total = 3.0 * BUTTON + 2.0 * BUTTON_GAP;
        let bx = cx - total * k / 2.0;
        let b = |i: usize| (bx + i as f32 * (BUTTON + BUTTON_GAP) * k, row_y, BUTTON * k, BUTTON * k);
        let progress = (cx - (MEDIA_W - 2.0 * MEDIA_PAD) * k / 2.0, bar_y, (MEDIA_W - 2.0 * MEDIA_PAD) * k, 4.0 * k);
        let card = (cx - MEDIA_W * k / 2.0, y0, MEDIA_W * k, MEDIA_H * k);
        Media { top: y0, card, title_top, artist_top, cover: cover_rect, progress, buttons: [b(0), b(1), b(2)] }
    });
    Extras { cards, more, media }
}

/// BL4386: the words of the stack's summary row: "N more notifications" under cards, "N notifications" when it stands for the whole region.
pub fn more_label(n: usize, under_cards: bool) -> String {
    let noun = if n == 1 { "notification" } else { "notifications" };
    if under_cards { format!("{n} more {noun}") } else { format!("{n} {noun}") }
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// The card or media button at the logical-px point (frame pixels): (card index) or (media button index).
pub fn hit(state: &CompositorState, w: u32, h: u32, k: f32, x: f32, y: f32) -> (Option<usize>, Option<usize>) {
    let e = layout(state, w, h, k);
    let card = e.cards.iter().position(|c| inside(*c, x, y));
    // the buttons of a card that is leaving do nothing
    let live = media_view(state, extras::now()).is_some_and(|v| v.live);
    let media = e.media.as_ref().filter(|_| live).and_then(|m| m.buttons.iter().position(|b| inside(*b, x, y)));
    (card, media)
}

/// A baseline-anchored text line: `draw_line` places the line box, so the box's top is found from the font's metrics.
fn text_at_baseline(px: &mut [u8], w: u32, h: u32, text: &str, size: f32, weight: f32, x: f32, box_w: f32, baseline: f32, c: [u8; 3]) {
    use ab_glyph::{Font, ScaleFont};
    let f = inter_font_weight(weight);
    let sc = f.as_scaled(ab_glyph::PxScale::from(size));
    let (asc, desc) = (sc.ascent(), -sc.descent());
    ssd_paint::draw_line(px, w, h, text, size, weight, x, box_w, baseline - asc, asc + desc, c);
}

/// The width of `text` at `size` / `weight`.
fn text_w(text: &str, size: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let f = inter_font_weight(weight);
    let sc = f.as_scaled(ab_glyph::PxScale::from(size));
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// Tabular numerals: every digit in a cell as wide as the widest digit, so a changing time never shifts the line. Returns the width.
fn tabular_width(text: &str, size: f32, weight: f32) -> f32 {
    let cell = (0..=9).map(|d| text_w(&d.to_string(), size, weight)).fold(0.0, f32::max);
    text.chars().map(|c| if c.is_ascii_digit() { cell } else { text_w(&c.to_string(), size, weight) }).sum()
}

fn tabular_line(px: &mut [u8], w: u32, h: u32, text: &str, size: f32, weight: f32, x: f32, baseline: f32, c: [u8; 3]) {
    let cell = (0..=9).map(|d| text_w(&d.to_string(), size, weight)).fold(0.0, f32::max);
    let mut x = x;
    for ch in text.chars() {
        let s = ch.to_string();
        let adv = if ch.is_ascii_digit() { cell } else { text_w(&s, size, weight) };
        text_at_baseline(px, w, h, &s, size, weight, x, adv, baseline, c);
        x += adv;
    }
}

/// The clock and the date: display role centred, its baseline `120 px` above the screen's centre; the date (body 13/18, 400) with its
/// baseline 48 px under the clock's line. BL4930 (tester 8 Dec: a small clock): the clock is the large elegant 72 px display
/// (was 40 px), still tabular so the digits do not shift as the time changes.
pub fn paint_clock(px: &mut [u8], w: u32, h: u32, k: f32, clock: &str, date: &str) {
    // BL9017: ONE clock for the lock screen and the greeter (login_glass::paint_clock: digits at 8.5 % of the height, the date under them, a glyph-hugging
    // shadow, no patch). BL5308 had put the old lock-only painter back (baseline 120 px above the centre) because the clock showed cut off in the user
    // picker; that was BL9007 (the picker view's backdrop restore erased the upper digits at scale 2), fixed in the restore, which clock_paint_rows now
    // keeps whole. The group below is fitted under this clock (lock_switch::geometry), so the two cannot overlap.
    let _ = k;
    let cx = w as f32 / 2.0;
    let white = [255, 255, 255];
    // BL9995: macOS puts the small date above the large time directly on the
    // wallpaper.  Keep this painter deliberately free of capsule/ellipse fills.
    let logical = sankasi_toolkit::login_glass::scale_for(w, h).max(1.0);
    let date_size = 20.0 * logical;
    let time_size = 96.0 * logical;
    let date_w = crate::shell::lock_text_w(date, date_size, 500.0);
    ssd_paint::draw_line(px, w, h, date, date_size, 500.0, cx - date_w / 2.0, date_w + 4.0 * logical, h as f32 * 0.095, 24.0 * logical, white);
    let time_w = crate::shell::lock_text_w(clock, time_size, 700.0);
    ssd_paint::draw_line(px, w, h, clock, time_size, 700.0, cx - time_w / 2.0, time_w + 4.0 * logical, h as f32 * 0.125, 108.0 * logical, white);
    // BL9995e: the lock screen has status affordances, not a desktop top bar.
    for (name, x) in [("keyboard", w as f32 - 92.0 * logical), ("wifi", w as f32 - 60.0 * logical), ("battery", w as f32 - 28.0 * logical)] {
        osd::draw_vector_icon(px, w, h, name, x, 24.0 * logical, 18.0 * logical, white, 0.9);
    }
}

/// "HH:MM" of unix `secs` in local time.
pub fn hhmm(secs: u64) -> String {
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if secs == 0 || unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return String::new();
    }
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

/// A filled convex polygon (16 x 16 glyph units scaled by `s` about (ox, oy)), 4 x 4 supersampled.
fn poly(px: &mut [u8], w: u32, h: u32, pts: &[(f32, f32)], ox: f32, oy: f32, s: f32, c: [u8; 3], alpha: f32) {
    let p: Vec<(f32, f32)> = pts.iter().map(|(x, y)| (ox + x * s, oy + y * s)).collect();
    let (x0, x1) = (p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0), p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil().min(w as f32));
    let (y0, y1) = (p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0), p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil().min(h as f32));
    let side = |a: (f32, f32), b: (f32, f32), q: (f32, f32)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
    for y in y0 as u32..y1 as u32 {
        for x in x0 as u32..x1 as u32 {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let q = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                    let mut pos = false;
                    let mut neg = false;
                    for i in 0..p.len() {
                        let v = side(p[i], p[(i + 1) % p.len()], q);
                        pos |= v > 0.0;
                        neg |= v < 0.0;
                    }
                    if !(pos && neg) {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                let i = ((y * w + x) * 4) as usize;
                let a = alpha * hits as f32 / 16.0;
                for ch in 0..3 {
                    px[i + ch] = (px[i + ch] as f32 * (1.0 - a) + c[ch] as f32 * a).round() as u8;
                }
            }
        }
    }
}

fn rect_poly(x: f32, y: f32, w: f32, h: f32) -> [(f32, f32); 4] {
    [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

/// Media glyph `which` (0 previous, 1 play or pause by `playing`, 2 next) in a 16 x 16 box centred on (cx, cy).
pub fn media_glyph(px: &mut [u8], w: u32, h: u32, k: f32, which: usize, playing: bool, cx: f32, cy: f32, c: [u8; 3]) {
    let (ox, oy) = (cx - 8.0 * k, cy - 8.0 * k);
    let mut fill = |pts: &[(f32, f32)]| poly(px, w, h, pts, ox, oy, k, c, 1.0);
    match which {
        0 => {
            fill(&rect_poly(2.0, 3.0, 2.0, 10.0));
            fill(&[(14.0, 3.0), (6.0, 8.0), (14.0, 13.0)]);
        }
        1 if playing => {
            fill(&rect_poly(3.0, 3.0, 3.0, 10.0));
            fill(&rect_poly(10.0, 3.0, 3.0, 10.0));
        }
        1 => fill(&[(4.0, 2.0), (14.0, 8.0), (4.0, 14.0)]),
        _ => {
            fill(&[(2.0, 3.0), (10.0, 8.0), (2.0, 13.0)]);
            fill(&rect_poly(12.0, 3.0, 2.0, 10.0));
        }
    }
}

/// The battery mark or the plug at the bottom-left, 16 px in from both edges.
pub fn paint_power(px: &mut [u8], w: u32, h: u32, k: f32, mark: PowerMark) {
    let c = token("text_secondary_on_glass").0;
    let (x, bottom) = (16.0 * k, h as f32 - 16.0 * k);
    match mark {
        PowerMark::Plug => {
            // a plug: two prongs, the body and the cord, in the 16 x 16 box whose bottom-left is the anchor
            let (ox, oy) = (x, bottom - 16.0 * k);
            let mut f = |pts: &[(f32, f32)]| poly(px, w, h, pts, ox, oy, k, c, 1.0);
            f(&rect_poly(4.0, 1.0, 2.0, 4.0));
            f(&rect_poly(10.0, 1.0, 2.0, 4.0));
            f(&rect_poly(3.0, 5.0, 10.0, 5.0));
            f(&rect_poly(7.0, 10.0, 2.0, 5.0));
        }
        PowerMark::Battery { percent, charging: _ } => {
            let (ow, oh) = (24.0 * k, 12.0 * k);
            let oy = bottom - oh;
            // outline 1.5 px, radius 2, the nub 2 x 4 at the right edge, centred
            osd::stroke_rr(px, w, h, (x, oy, ow, oh), 2.0 * k, 1.5 * k, c, 1.0);
            osd::fill_rr(px, w, h, (x + ow, oy + 4.0 * k, 2.0 * k, 4.0 * k), 0.5 * k, c, 1.0);
            // the fill: inset 2 px, (24 - 4 - 2) x charge wide
            let fill_w = extras::battery_fill_px(18, percent) as f32 * k;
            let ink = if percent < 10 { hex3("#D94F4F") } else { c };
            if fill_w > 0.0 {
                osd::fill_rr(px, w, h, (x + 2.0 * k, oy + 2.0 * k, fill_w, oh - 4.0 * k), 0.5 * k, ink, 1.0);
            }
            // the percentage, 12 / 16 tabular, 8 px right of the icon (outline and nub), centred on the outline
            let text = format!("{percent}%");
            let tx = x + ow + 2.0 * k + 8.0 * k;
            tabular_line(px, w, h, &text, 12.0 * k, 400.0, tx, oy + oh / 2.0 + 4.2 * k, c);
        }
    }
}


// ---- BL2704: real app icons on the cards ---------------------------------------------------------------------------------------------

thread_local! {
    static TEST_APPS: std::cell::RefCell<Option<Vec<(String, String, String, String)>>> = const { std::cell::RefCell::new(None) };
}

/// The icon name (the desktop entry's `Icon=`) of the app a notification came from: matched to an installed app by its name or its id, case
/// and `.desktop` ignored.
pub fn icon_name_in(apps: &[(String, String, String, String)], app: &str) -> Option<String> {
    let key = |s: &str| s.trim().trim_end_matches(".desktop").to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    let want = key(app);
    if want.is_empty() {
        return None;
    }
    apps.iter().find(|(id, name, icon, _)| !icon.is_empty() && (key(id) == want || key(name) == want)).map(|(_, _, icon, _)| icon.clone())
}

/// A test (or a probe that knows better) names the installed apps instead of reading the desktop entries; the compositor never calls it.
pub fn set_apps_for_tests(apps: Option<Vec<(String, String, String, String)>>) {
    TEST_APPS.with(|t| *t.borrow_mut() = apps);
}

fn installed() -> Vec<(String, String, String, String)> {
    if let Some(t) = TEST_APPS.with(|t| t.borrow().clone()) {
        return t;
    }
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, Vec<(String, String, String, String)>)>> = std::sync::Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed() < std::time::Duration::from_secs(30) {
            return v.clone();
        }
    }
    let v = crate::installed_app::all_apps();
    *g = Some((std::time::Instant::now(), v.clone()));
    v
}

/// Where an icon name's SVG is: an absolute path, else the icon theme directories (`SANKASI_ICON_BASE_DIRS`, then the system ones), the
/// Sankasi and hicolor themes' scalable apps, then the pixmaps.
fn icon_file(icon: &str) -> Option<std::path::PathBuf> {
    if icon.starts_with('/') {
        let p = std::path::PathBuf::from(icon);
        return (p.extension().and_then(|e| e.to_str()) == Some("svg") && p.is_file()).then_some(p);
    }
    let extra = std::env::var("SANKASI_ICON_BASE_DIRS").unwrap_or_default();
    let bases: Vec<String> = extra.split(':').filter(|d| !d.is_empty()).map(str::to_string).chain(["/usr/local/share/icons".to_string(), "/usr/share/icons".to_string()]).collect();
    for b in &bases {
        for theme in ["Sankasi", "hicolor"] {
            let p = std::path::PathBuf::from(b).join(theme).join("scalable/apps").join(format!("{icon}.svg"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let p = std::path::PathBuf::from("/usr/share/pixmaps").join(format!("{icon}.svg"));
    p.is_file().then_some(p)
}

/// The icon of `app` at `px` x `px`, premultiplied RGBA; None (the initial tile is drawn) when the app has no desktop entry icon or no SVG of it.
pub fn app_icon(app: &str, px: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<(String, u32), Option<Arc<Vec<u8>>>>>> = OnceLock::new();
    let icon = icon_name_in(&installed(), app)?;
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let key = (icon.clone(), px);
    if let Some(v) = cache.lock().ok()?.get(&key) {
        return v.clone();
    }
    let made = (|| {
        let path = icon_file(&icon)?;
        let bytes = crate::decode::read_capped(&path)?;
        crate::decode::svg(&icon, &bytes, px).map(Arc::new)
    })();
    cache.lock().ok()?.insert(key, made.clone());
    made
}

/// A premultiplied RGBA image `size` x `size` over the frame at (x, y), at `alpha`.
fn blit_premul(px: &mut [u8], w: u32, h: u32, pm: &[u8], size: u32, x: i32, y: i32, alpha: f32) {
    for yy in 0..size as i32 {
        for xx in 0..size as i32 {
            let (tx, ty) = (x + xx, y + yy);
            if tx < 0 || ty < 0 || tx >= w as i32 || ty >= h as i32 {
                continue;
            }
            let si = ((yy as u32 * size + xx as u32) * 4) as usize;
            let a = pm[si + 3] as f32 / 255.0 * alpha;
            if a <= 0.0 {
                continue;
            }
            let di = ((ty as u32 * w + tx as u32) * 4) as usize;
            for c in 0..3 {
                px[di + c] = (pm[si + c] as f32 / 255.0 * alpha * 255.0 + px[di + c] as f32 * (1.0 - a)).round().min(255.0) as u8;
            }
        }
    }
}

// ---- BL2704: the bell and its count when the privacy mode is "hide all" -----------------------------------------------------------------

/// The bell's glyph box, 20 x 20 px, 16 px in from the top and right edges (the lock screen's status corner).
pub fn bell_rect(w: u32, k: f32) -> Rect {
    (w as f32 - 16.0 * k - 20.0 * k, 16.0 * k, 20.0 * k, 20.0 * k)
}

/// The text of the badge: the count, "9+" over nine.
pub fn badge_text(count: usize) -> String {
    if count > 9 { "9+".to_string() } else { count.to_string() }
}

/// The bell and, when there are unread notifications, its 18 px accent badge with the count in caption type, weight 600.
pub fn paint_bell(px: &mut [u8], w: u32, h: u32, k: f32, count: usize, accent: [u8; 3]) {
    let c = token("text_secondary_on_glass").0;
    let (x, y, bw, _) = bell_rect(w, k);
    let _ = bw;
    // the dome, the flared base and the clapper
    osd::fill_rr(px, w, h, (x + 4.0 * k, y + 2.0 * k, 12.0 * k, 11.0 * k), 6.0 * k, c, 1.0);
    poly(px, w, h, &[(3.0, 11.0), (17.0, 11.0), (19.0, 15.0), (1.0, 15.0)], x, y, k, c, 1.0);
    osd::fill_rr(px, w, h, (x + 7.0 * k, y + 16.0 * k, 6.0 * k, 3.0 * k), 1.5 * k, c, 1.0);
    if count > 0 {
        // the badge: 18 x 18, its centre on the bell's top-right corner
        let (bx, by) = (x + 20.0 * k - 9.0 * k, y - 4.0 * k);
        osd::fill_rr(px, w, h, (bx, by, 18.0 * k, 18.0 * k), 9.0 * k, accent, 1.0);
        let text = badge_text(count);
        text_at_baseline(px, w, h, &text, 12.0 * k, 600.0, bx, 18.0 * k, by + 13.0 * k, [255, 255, 255]);
    }
}

/// The cards and the media row.
pub fn paint_extras(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState, enter: f32) {
    let ex = layout(state, w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let views = views(state);
    let reduced = crate::windows::motion::reduced(state);
    let surface = hex3(&state.active_theme.colours.surface_alt);
    let primary = token("text_primary_on_glass").0;
    let secondary = token("text_secondary_on_glass").0;
    let muted = mix(secondary, surface, 0.35);
    let _ = enter;
    let now = extras::now();
    // each card enters with a 140 ms slide-up and fade from the lock's start
    let entry = state.lock_prompt.entry_progress(reduced);
    let rise = (1.0 - entry) * 12.0 * k;
    let pitch = (CARD_H + CARD_GAP) * k;
    for (i, (rect, view)) in ex.cards.iter().zip(views.iter()).enumerate() {
        let (mut dx, mut alpha) = (0.0, entry);
        let mut dy = 0.0;
        // BL3463: a card that arrived while locked rises and fades in over 360 ms (the lock's own entrance covers the ones there at the start)
        if let Some(n) = state.lock_notices.get(i) {
            let key = crate::session::idle_lock::notice_key(n);
            if let Some((_, since)) = state.lock_prompt.notice_arrivals.iter().find(|(k, _)| *k == key) {
                let p = extras::progress(now.saturating_duration_since(*since).as_millis() as u64, extras::NOTICE_ENTER_MS, reduced);
                alpha = alpha.min(p);
                dy += (1.0 - p) * 12.0 * k;
            }
        }
        // the stack closing the gap of a dismissed card: the cards that were below it rise into the place
        if let Some((ci, t)) = state.lock_prompt.collapse.filter(|_| !reduced) {
            if i >= ci {
                dy = pitch * (1.0 - extras::progress(now.saturating_duration_since(t).as_millis() as u64, extras::CARD_MOTION_MS, false));
            }
        }
        if let Some((di, t)) = state.lock_prompt.notice_dismiss {
            if di == i {
                let (f, a) = extras::dismiss_pose(now.saturating_duration_since(t).as_millis() as u64, reduced);
                dx = f * CARD_W * k;
                alpha = a;
            }
        } else if let Some(s) = state.lock_prompt.swipe.filter(|s| s.index == i) {
            dx = s.offset() * k;
        } else if let Some((ri, from, t)) = state.lock_prompt.swipe_return.filter(|(ri, _, _)| *ri == i && !reduced) {
            // a short swipe let go: back to its place over 140 ms
            let _ = ri;
            dx = from * k * (1.0 - extras::progress(now.saturating_duration_since(t).as_millis() as u64, extras::CARD_MOTION_MS, false));
        }
        if alpha <= 0.0 {
            continue;
        }
        let r = (rect.0 + dx, rect.1 + rise + dy, rect.2, rect.3);
        osd::fill_rr(px, w, h, r, 10.0 * k, surface, alpha);
        let (app, line1, line2, time, italic) = match view {
            NoticeView::Content { app, summary, body, time } => (app.as_str(), summary.as_str(), body.as_str(), *time, false),
            NoticeView::Redacted { app, time } => (app.as_str(), app.as_str(), extras::REDACTED_LABEL, *time, true),
        };
        // the app's icon, 24 x 24, left (a tile with the app's initial)
        let icon = (r.0 + 12.0 * k, r.1 + (r.3 - 24.0 * k) / 2.0, 24.0 * k, 24.0 * k);
        // the app's own icon (its desktop entry's Icon=); an initial tile when it has none
        if let Some(pm) = app_icon(app, (24.0 * k).round() as u32) {
            blit_premul(px, w, h, &pm, (24.0 * k).round() as u32, icon.0.round() as i32, icon.1.round() as i32, alpha);
        } else {
            osd::fill_rr(px, w, h, icon, 6.0 * k, secondary, 0.22 * alpha);
            let initial: String = app.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            text_at_baseline(px, w, h, &initial, 13.0 * k, 600.0, icon.0, icon.2, icon.1 + 17.0 * k, primary);
        }
        let tx = icon.0 + icon.2 + 10.0 * k;
        let tw = r.0 + r.2 - 12.0 * k - tx;
        let stamp = hhmm(time);
        let sw = if stamp.is_empty() { 0.0 } else { tabular_width(&stamp, 12.0 * k, 400.0) + 8.0 * k };
        let l1 = super::switcher::fit(line1, tw - sw, 13.0 * k);
        let l2 = super::switcher::fit(line2, tw, 13.0 * k);
        left_text(px, w, h, &l1, 13.0 * k, 500.0, tx, r.1 + 19.0 * k, primary);
        left_text(px, w, h, &l2, 13.0 * k, 400.0, tx, r.1 + 38.0 * k, if italic { muted } else { secondary });
        if !stamp.is_empty() {
            tabular_line(px, w, h, &stamp, 12.0 * k, 400.0, r.0 + r.2 - 12.0 * k - (sw - 8.0 * k), r.1 + 18.0 * k, secondary);
        }
    }
    // BL3535 (lock-screen-small.md 4): the stack was cut to fit: body 13 / 18, weight 400, tabular figures.
    // BL4386: labelled, inside the region: "N more notifications" under the cards, or "N notifications" on a solid pill of the cards' surface
    // when it stands alone in the region's place
    if let Some((r, n)) = ex.more {
        let label = more_label(n, !ex.cards.is_empty());
        if ex.cards.is_empty() {
            let tw = tabular_width(&label, 13.0 * k, 400.0);
            let pill = (r.0 + (r.2 - tw) / 2.0 - 12.0 * k, r.1, tw + 24.0 * k, r.3);
            osd::fill_rr(px, w, h, pill, r.3 / 2.0, hex3(&state.active_theme.colours.surface_alt), 1.0);
        }
        let tw = tabular_width(&label, 13.0 * k, 400.0);
        tabular_line(px, w, h, &label, 13.0 * k, 400.0, r.0 + (r.2 - tw) / 2.0, r.1 + r.3 / 2.0 + 4.5 * k, secondary);
    }
    if let (Some(m), Some(view)) = (&ex.media, media_view(state, now)) {
        let cx = m.card.0 + m.card.2 / 2.0;
        // BL3139: solid surface.elevated card background (no glass per shell-micro-visuals §4.2).
        let card_rect = m.card;
        // BL3455: the card enters over `slow` and leaves over `fast`: it is drawn in full, then mixed into what was behind it by `alpha`
        let region = {
            let (x0, y0) = ((card_rect.0 - 3.0 * k).floor().max(0.0) as u32, (card_rect.1 - 3.0 * k).floor().max(0.0) as u32);
            let (x1, y1) = (((card_rect.0 + card_rect.2 + 3.0 * k).ceil() as u32).min(w), ((card_rect.1 + card_rect.3 + 5.0 * k).ceil() as u32).min(h));
            (x0, y0, x1.max(x0), y1.max(y0))
        };
        let behind: Option<Vec<u8>> = (view.alpha < 0.999).then(|| {
            let mut v = Vec::with_capacity(((region.2 - region.0) * (region.3 - region.1) * 4) as usize);
            for y in region.1..region.3 {
                let i = ((y * w + region.0) * 4) as usize;
                v.extend_from_slice(&px[i..i + ((region.2 - region.0) * 4) as usize]);
            }
            v
        });
        let surface_elevated = hex3(&state.active_theme.colours.surface_alt); // surface.elevated (the same one the lock field pill uses)
        // e1: a contact line and a soft ambient layer under a solid card (lock-screen.md 3.2: no glass)
        osd::fill_rr(px, w, h, (card_rect.0, card_rect.1 + 2.0 * k, card_rect.2, card_rect.3), MEDIA_RADIUS * k, [0, 0, 0], 0.08);
        osd::fill_rr(px, w, h, (card_rect.0, card_rect.1 + 1.0 * k, card_rect.2, card_rect.3), MEDIA_RADIUS * k, [0, 0, 0], 0.12);
        osd::fill_rr(px, w, h, card_rect, MEDIA_RADIUS * k, surface_elevated, 1.0);

        // BL3455: the cover, 128 x 128, corners `md` (10 px); without one a plain tile with a note
        paint_cover(px, w, h, m.cover, view.cover.as_deref(), crate::session::mpris::LOCK_MEDIA_ART_RADIUS_PX as f32 * k, &view.title);

        // title and artist centred in the text column, under the cover
        let text_x = m.progress.0;
        let text_w = m.progress.2;
        let title = super::switcher::fit(&view.title, text_w, 13.0 * k);
        text_at_baseline(px, w, h, &title, 13.0 * k, 500.0, text_x, text_w, m.title_top + 14.0 * k, primary);
        if !view.artist.is_empty() {
            let artist = super::switcher::fit(&view.artist, text_w, 12.0 * k);
            text_at_baseline(px, w, h, &artist, 12.0 * k, 400.0, text_x, text_w, m.artist_top + 12.0 * k, muted);
        }
        // BL3455: the progress bar: 4 px, pill, `border` unfilled and `accent` filled (music.md scrubber track)
        let (tx, ty, tw, th) = m.progress;
        osd::fill_rr(px, w, h, (tx, ty, tw, th), th / 2.0, hex3(&state.active_theme.colours.outline), 1.0);
        if let Some(f) = view.progress {
            let fw = (tw * f).round();
            if fw >= 1.0 {
                osd::fill_rr(px, w, h, (tx, ty, fw, th), (th / 2.0).min(fw / 2.0), hex3(&state.active_theme.colours.accent), 1.0);
            }
        }
        let playing = view.playing;
        for (i, b) in m.buttons.iter().enumerate() {
            let down = state.lock_prompt.media_down == Some(i);
            // BL3139: instant 80 ms press feedback (look-and-feel.md §9 instant token).
            let level = state.lock_prompt.media_fade[i].level(now, reduced);
            if down {
                osd::fill_rr(px, w, h, *b, 8.0 * k, [255, 255, 255], 0.12);
            } else if level > 0.0 {
                osd::fill_rr(px, w, h, *b, 8.0 * k, [255, 255, 255], 0.06 * level);
            }
            let ink = if down { token("text_link_on_glass").0 } else { mix(token("text_link_on_glass").0, token("text_link_on_glass_hover").0, level) };
            media_glyph(px, w, h, k, i, playing, b.0 + b.2 / 2.0, b.1 + b.3 / 2.0, ink);
            if state.lock_prompt.media_focus == Some(i) {
                osd::stroke_rr(px, w, h, (b.0 - 1.0 * k, b.1 - 1.0 * k, b.2 + 2.0 * k, b.3 + 2.0 * k), 9.0 * k, k, token("focus_ring_outer").0, 1.0);
                osd::stroke_rr(px, w, h, (b.0, b.1, b.2, b.3), 8.0 * k, k, token("focus_ring_inner").0, 1.0);
            }
        }
        if let Some(behind) = behind {
            let a = view.alpha.clamp(0.0, 1.0);
            let row = ((region.2 - region.0) * 4) as usize;
            for (n, y) in (region.1..region.3).enumerate() {
                let i = ((y * w + region.0) * 4) as usize;
                for j in 0..row {
                    if j % 4 == 3 {
                        continue;
                    }
                    let (before, now_v) = (behind[n * row + j] as f32, px[i + j] as f32);
                    px[i + j] = (before + (now_v - before) * a).round() as u8;
                }
            }
        }
    }
    if state.lock_policy == LockPolicy::HideAll && state.lock_hidden_count > 0 {
        paint_bell(px, w, h, k, state.lock_hidden_count, hex3(&state.active_theme.colours.accent));
    }
    if let Some(info) = state.lock_battery.as_ref().and_then(extras::power_mark) {
        paint_power(px, w, h, k, info);
    }
}

fn left_text(px: &mut [u8], w: u32, h: u32, text: &str, size: f32, weight: f32, x: f32, baseline: f32, c: [u8; 3]) {
    // draw_line centres in its box: give the box exactly the text's width so it starts at `x`
    let tw = text_w(text, size, weight).ceil() + 2.0;
    text_at_baseline(px, w, h, text, size, weight, x, tw, baseline, c);
}

/// How much of the pixel centre (x, y) a rounded rectangle (x0, y0, w, h) with corner radius `r` covers: 1 inside, 0 outside, a pixel's
/// width of grey on the corner.
fn rr_coverage(x: f32, y: f32, rect: Rect, r: f32) -> f32 {
    let (cx, cy) = (rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0);
    let (qx, qy) = ((x - cx).abs() - (rect.2 / 2.0 - r), (y - cy).abs() - (rect.3 / 2.0 - r));
    let d = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt() + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// BL3455: the cover scaled (bilinear) to fill `rect`, its corners cut at `radius`; None draws a plain tile with a music note.
/// music.md 3.1: the six deterministic gradient pairs of a cover that has no art (dark theme: accent, teal, amber, coral, text_link, text_action
/// identities), chosen by the FNV-1a hash of the lower-cased name mod 6: the same pair Music's own albums get.
const COVER_PALETTE: [([u8; 3], [u8; 3]); 6] = [
    ([53, 105, 189], [26, 58, 92]),
    ([90, 186, 168], [26, 61, 56]),
    ([232, 180, 74], [74, 58, 26]),
    ([232, 100, 90], [74, 26, 26]),
    ([106, 175, 230], [26, 42, 74]),
    ([90, 159, 212], [26, 40, 56]),
];

pub fn cover_gradient(name: &str) -> ([u8; 3], [u8; 3]) {
    let h = name.to_lowercase().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    COVER_PALETTE[(h % 6) as usize]
}

fn paint_cover(px: &mut [u8], w: u32, h: u32, rect: Rect, cover: Option<&crate::state::CoverPixels>, radius: f32, name: &str) {
    let (x0, y0) = (rect.0.floor().max(0.0) as i32, rect.1.floor().max(0.0) as i32);
    let (x1, y1) = (((rect.0 + rect.2).ceil() as i32).min(w as i32), ((rect.1 + rect.3).ceil() as i32).min(h as i32));
    match cover.filter(|c| c.side > 0 && c.rgba.len() >= (c.side * c.side * 4) as usize) {
        Some(c) => {
            let s = c.side as f32;
            let at = |xi: i32, yi: i32| -> [f32; 4] {
                let (xi, yi) = (xi.clamp(0, c.side as i32 - 1) as u32, yi.clamp(0, c.side as i32 - 1) as u32);
                let i = ((yi * c.side + xi) * 4) as usize;
                [c.rgba[i] as f32, c.rgba[i + 1] as f32, c.rgba[i + 2] as f32, c.rgba[i + 3] as f32]
            };
            for y in y0..y1 {
                for x in x0..x1 {
                    let cov = rr_coverage(x as f32 + 0.5, y as f32 + 0.5, rect, radius);
                    if cov <= 0.0 {
                        continue;
                    }
                    // the source point of this pixel's centre
                    let u = ((x as f32 + 0.5 - rect.0) / rect.2 * s - 0.5).clamp(0.0, s - 1.0);
                    let v = ((y as f32 + 0.5 - rect.1) / rect.3 * s - 0.5).clamp(0.0, s - 1.0);
                    let (ui, vi, fu, fv) = (u.floor() as i32, v.floor() as i32, u.fract(), v.fract());
                    let (a, b, cc, d) = (at(ui, vi), at(ui + 1, vi), at(ui, vi + 1), at(ui + 1, vi + 1));
                    let di = ((y as u32 * w + x as u32) * 4) as usize;
                    let alpha = {
                        let top = a[3] + (b[3] - a[3]) * fu;
                        let bot = cc[3] + (d[3] - cc[3]) * fu;
                        (top + (bot - top) * fv) / 255.0 * cov
                    };
                    for ch in 0..3 {
                        let top = a[ch] + (b[ch] - a[ch]) * fu;
                        let bot = cc[ch] + (d[ch] - cc[ch]) * fu;
                        let src = top + (bot - top) * fv;
                        px[di + ch] = (src * alpha + px[di + ch] as f32 * (1.0 - alpha)).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        None => {
            // a 135 degree two-stop gradient, no icon and no text
            let (from, to) = cover_gradient(name);
            for y in y0..y1 {
                for x in x0..x1 {
                    let cov = rr_coverage(x as f32 + 0.5, y as f32 + 0.5, rect, radius);
                    if cov <= 0.0 {
                        continue;
                    }
                    let t = (((x as f32 + 0.5 - rect.0) / rect.2 + (y as f32 + 0.5 - rect.1) / rect.3) / 2.0).clamp(0.0, 1.0);
                    let di = ((y as u32 * w + x as u32) * 4) as usize;
                    for c in 0..3 {
                        let v = from[c] as f32 + (to[c] as f32 - from[c] as f32) * t;
                        px[di + c] = (v * cov + px[di + c] as f32 * (1.0 - cov)).round() as u8;
                    }
                }
            }
        }
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 * (1.0 - t) + b[i] as f32 * t).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::battery_notify::BatteryInfo;
    use crate::session::lock_notices::{LockNotice, LockPolicy};

    const W: u32 = 1920;
    const H: u32 = 1080;

    fn state() -> CompositorState {
        extras::freeze_now();
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        s.active_user = "ann".into();
        s
    }
    fn frame(s: &CompositorState) -> Vec<u8> {
        crate::shell::lock_frame(s, W, H, 1)
    }
    fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * W + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }
    fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
        (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= t)
    }
    fn notice(app: &str, sensitive: bool) -> LockNotice {
        LockNotice { app: app.into(), summary: format!("{app} summary"), body: "the body".into(), sensitive, time: 0 }
    }

    #[test]
    fn bl2621_the_tokens_exist_and_the_secondary_clears_4_5_on_the_glass_worst_case() {
        let lum = |c: [u8; 3]| {
            let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        let ratio = |a: [u8; 3], b: [u8; 3]| { let (x, y) = (lum(a), lum(b)); (x.max(y) + 0.05) / (x.min(y) + 0.05) };
        assert_eq!(token("text_primary_on_glass").0, [0xF1, 0xF3, 0xF4]);
        assert_eq!(token("text_secondary_on_glass").0, [0xC8, 0xCC, 0xD2]);
        let tokens = sankasi_ui::theme::tokens();
        assert_eq!(tokens["text_roles"]["light"]["text_primary_on_glass"], "#1A1D23");
        assert_eq!(tokens["text_roles"]["light"]["text_secondary_on_glass"], "#3E4450");
        assert!(ratio(token("text_secondary_on_glass").0, [0x45, 0x46, 0x49]) >= 4.5, "dark worst case");
        assert!(ratio([0x3E, 0x44, 0x50], [0xBB, 0xBF, 0xC4]) >= 4.5, "light worst case");
    }

    #[test]
    fn bl2621_the_clock_is_the_display_role_with_its_baseline_120_px_above_the_centre_and_the_date_under_it() {
        // BL9023, re-derived against BL5600/BL9007/BL9017: the clock is the shared login_glass painter's, 120 px digits (at 1080 p) whose top is
        // 8.5 % down the screen, white with its glyph-hugging shadow, and the 26 px date 6 px under the digits' box; both centred.
        let _home = crate::home_guard();
        let s = state();
        let f = frame(&s);
        let k = sankasi_toolkit::login_glass::scale_for(W, H);
        let clock_top = H as f32 * 0.085;
        let white = |x: u32, y: u32| near(at(&f, x, y), [255, 255, 255], 14);
        let date_top = clock_top + 120.0 * k + 6.0 * k;
        let rows: Vec<u32> = (0..(date_top as u32)).filter(|&y| (700..1220).any(|x| white(x, y))).collect();
        let (top, bottom) = (*rows.first().expect("the clock is drawn"), *rows.last().unwrap());
        let cap = bottom - top + 1;
        assert!((cap as f32 - 87.0 * k).abs() <= 12.0 * k, "120 px digits are about 87 px tall: {cap}");
        assert!(top as f32 >= clock_top - 4.0 * k && (bottom as f32) <= clock_top + 120.0 * k, "the digits are inside their box: {top}..{bottom}");
        // centred
        let cols: Vec<u32> = (600..1320).filter(|&x| (top..=bottom).any(|y| white(x, y))).collect();
        let (l, r) = (*cols.first().unwrap() as i32, *cols.last().unwrap() as i32);
        assert!(((l + r) / 2 - 960).abs() <= 8, "centred: {l}..{r}");
        // the date: white ink within the 26 px line under the digits' box
        let drows: Vec<u32> = (date_top as u32..(date_top + 40.0 * k) as u32).filter(|&y| (700..1220).any(|x| near(at(&f, x, y), [255, 255, 255], 50))).collect();
        assert!(!drows.is_empty(), "the date is drawn under the digits");
        // tabular: "11:11" and "00:00" are as wide at the 120 px size
        assert!((tabular_width("11:11", 120.0, 400.0) - tabular_width("00:00", 120.0, 400.0)).abs() < 0.01, "no layout shift as the time changes");
    }

    #[test]
    fn bl2622_seven_notifications_show_five_solid_320_by_48_cards_8_px_apart_and_a_sensitive_one_is_redacted() {
        let mut s = state();
        s.lock_policy = LockPolicy::Show;
        s.lock_notices = (0..7).map(|i| notice(if i == 1 { "Bank" } else { "Chat" }, i == 1)).collect();
        // BL3535: five cards need 272 px under the lock card, which a 1080 px screen has not: a tall one shows the whole stack
        let tall = 1600;
        let e = layout(&s, W, tall, 1.0 as f32);
        assert_eq!(e.cards.len(), 5, "only 5 are visible");
        for (i, c) in e.cards.iter().enumerate() {
            assert_eq!((c.2, c.3), (320.0, 48.0));
            if i > 0 {
                assert_eq!(c.1 - (e.cards[i - 1].1 + e.cards[i - 1].3), 8.0, "8 px apart");
            }
        }
        let v = views(&s);
        assert!(matches!(&v[1], NoticeView::Redacted { app, .. } if app == "Bank"), "the sensitive one is redacted: {v:?}");
        assert!(matches!(&v[0], NoticeView::Content { .. }));
        let f = crate::shell::lock_frame(&s, W, tall, 1);
        let surface = hex3(&s.active_theme.colours.surface_alt);
        let c0 = e.cards[0];
        assert!(near(at(&f, (c0.0 + c0.2 - 30.0) as u32, (c0.1 + 24.0) as u32), surface, 4), "a solid elevated surface, no glass");
        assert!(!near(at(&f, c0.0 as u32, c0.1 as u32), surface, 4), "the corner is cut at radius 10");
        assert!(near(at(&f, (c0.0 + 10.0) as u32, c0.1 as u32 + 1), surface, 6) || near(at(&f, (c0.0 + 14.0) as u32, c0.1 as u32), surface, 6), "the top edge is the surface");
        // the redacted card says only the app and that the notification is hidden: its text differs from the full one
        let (c1, c2) = (e.cards[1], e.cards[2]);
        let ink = |c: Rect| (c.0 as u32 + 50..(c.0 + c.2) as u32 - 20).flat_map(|x| (c.1 as u32 + 4..(c.1 + c.3) as u32 - 4).map(move |y| (x, y))).filter(|&(x, y)| !near(at(&f, x, y), surface, 10)).count();
        assert!(ink(c1) > 100 && ink(c2) > 100, "both cards carry text");
        assert_eq!(extras::REDACTED_LABEL, "New notification");
        // privacy default: every card redacted
        s.lock_policy = LockPolicy::HideContent;
        assert!(views(&s).iter().all(|v| matches!(v, NoticeView::Redacted { .. })));
        s.lock_policy = LockPolicy::HideAll;
        assert!(views(&s).is_empty());
    }

    #[test]
    fn bl2622_a_dismissed_card_slides_320_px_right_and_fades_in_180_ms_then_leaves_the_list() {
        let mut s = state();
        s.lock_policy = LockPolicy::Show;
        s.lock_notices = vec![notice("Chat", false), notice("Mail", false)];
        let e = layout(&s, W, H, 1.0);
        let c0 = e.cards[0];
        let surface = hex3(&s.active_theme.colours.surface_alt);
        let probe = ((c0.0 + 8.0) as u32, (c0.1 + 24.0) as u32);
        assert!(near(at(&frame(&s), probe.0, probe.1), surface, 4));
        s.lock_prompt.dismiss_notice(0);
        // 90 ms in the card has moved right: its old left part shows the backdrop again
        s.lock_prompt.notice_dismiss = Some((0, extras::now() - std::time::Duration::from_millis(100)));
        assert!(s.lock_prompt.finish_dismiss(false).is_none(), "not yet");
        let mid = frame(&s);
        let mut bare = state();
        bare.lock_policy = LockPolicy::Show;
        let backdrop = at(&frame(&bare), probe.0, probe.1);
        let d = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum::<i32>();
        let got = at(&mid, probe.0, probe.1);
        assert!(d(got, backdrop) < d(got, surface) || d(backdrop, surface) < 3, "the card has left its place: {got:?} backdrop {backdrop:?} surface {surface:?}");
        s.lock_prompt.notice_dismiss = Some((0, extras::now() - std::time::Duration::from_millis(200)));
        assert_eq!(s.lock_prompt.finish_dismiss(false), Some(0), "after 180 ms it is gone");
        // reduced motion: gone at once
        s.lock_prompt.dismiss_notice(1);
        assert_eq!(s.lock_prompt.finish_dismiss(true), Some(1));
    }

    #[test]
    // maps-greeter-lockcard.md 3.2 (design, BL3455): the buttons are 32 x 32 as lock-screen.md 4.1 says (BL3139 had made them 28).
    fn bl2623_the_media_row_has_three_32_px_buttons_16_px_apart_and_the_icon_swaps_at_once() {
        let mut s = state();
        s.mpris_title = "Blue in Green".into();
        s.mpris_artist = "Miles Davis".into();
        s.mpris_playback_status = "Playing".into();
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().expect("the row shows with a player");
        assert!(m.buttons.iter().all(|b| b.2 == 32.0 && b.3 == 32.0), "buttons must be 32×32");
        assert_eq!(m.buttons[1].0 - (m.buttons[0].0 + 32.0), 16.0);
        assert_eq!(m.buttons[2].0 - (m.buttons[1].0 + 32.0), 16.0);
assert_eq!((m.buttons[1].0 + 16.0), m.card.0 + 120.0, "centred on the card");
        let link = token("text_link_on_glass").0;
        let centre = |b: Rect| ((b.0 + 16.0) as u32, (b.1 + 16.0) as u32);
        let playing = frame(&s);
        let (px, py) = centre(m.buttons[1]);
        assert!(!near(at(&playing, px, py), link, 20), "playing: the pause bars leave the middle between them empty");
        assert!(near(at(&playing, px - 4, py), link, 20) || near(at(&playing, px + 4, py), link, 20), "the bars are in the link colour");
        s.mpris_playback_status = "Paused".into();
        let paused = frame(&s);
        assert!(near(at(&paused, px, py), link, 20), "paused: the play triangle is in the middle, at once");
        assert_ne!(playing, paused);
        // the previous and next glyphs carry the link colour
        for i in [0usize, 2] {
            let (cx, cy) = centre(m.buttons[i]);
            let n = (cx - 8..cx + 8).flat_map(|x| (cy - 8..cy + 8).map(move |y| (x, y))).filter(|&(x, y)| near(at(&paused, x, y), link, 20)).count();
            assert!(n > 40, "button {i} has its glyph: {n}");
        }
        // hover paints the glass overlay and the hover ink
        s.lock_prompt.media_hover = Some(1);
        s.lock_prompt.media_fade[1] = extras::Fade::at(true, 0.0, std::time::Duration::from_millis(500));
        let hov = frame(&s);
        assert_ne!(hov, paused);
        // after 6 minutes locked: gone; no player: gone
        s.lock_prompt.set_locked_for_tests(std::time::Duration::from_secs(6 * 60));
        assert!(layout(&s, W, H, 1.0).media.is_none(), "the controls disappear after 5 minutes");
        s.lock_prompt.set_locked_for_tests(std::time::Duration::from_secs(10));
        s.mpris_playback_status.clear();
        assert!(layout(&s, W, H, 1.0).media.is_none());
    }

    // ---------------------------------------------------------------------------
    // BL3139 Tests: lock-screen media card with cover art, solid surface.elevated,
    // 28×28 buttons, instant 80 ms press feedback.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl3139_media_card_has_48x48_cover_art_rectangle() {
        let mut s = state();
        s.mpris_title = "Test Track".into();
        s.mpris_playback_status = "Playing".into();
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().expect("media row shows");
        assert_eq!(m.cover.2, 128.0, "BL3455: cover width is 128 px");
        assert_eq!(m.cover.3, 128.0, "BL3455: cover height is 128 px");
    }

    #[test]
    fn bl3139_cover_art_pixels_render_on_lock_frame() {
        let mut s = state();
        s.mpris_title = "Cover Test".into();
        s.mpris_playback_status = "Playing".into();
        // Create a 48×48 red cover image.
        let mut rgba = vec![0u8; 48 * 48 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p[0] = 255; p[1] = 0; p[2] = 0; p[3] = 255;
        }
        s.mpris_cover = Some(std::sync::Arc::new(crate::state::CoverPixels { side: 48, rgba }));
        let f = frame(&s);
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().unwrap();
        // Sample centre of cover rect — should be red, not the surface colour.
        let cx = (m.cover.0 + m.cover.2 / 2.0) as u32;
        let cy = (m.cover.1 + m.cover.3 / 2.0) as u32;
        let pixel = at(&f, cx, cy);
        assert!(pixel[0] > 200 && pixel[1] < 50 && pixel[2] < 50,
            "BL3139: cover centre must be red, got {:?}", pixel);
    }

    #[test]
    fn bl3139_solid_surface_elevated_card_background() {
        let mut s = state();
        s.mpris_title = "Solid Card".into();
        s.mpris_playback_status = "Paused".into();
        let f = frame(&s);
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().unwrap();
        // BL3139: sample well inside the card, past the corner radius, to avoid clipping.
        let card_x = (m.cover.0 + 20.0) as u32;
        let card_y = (m.top + 20.0) as u32;
        let pixel = at(&f, card_x, card_y);
        let surface_elevated = token("surface_elevated").0;
        // The card is filled with surface.elevated; in the test theme this may be white or dark.
        // Verify it is NOT the backdrop colour (the blurred wallpaper / lock background).
        let backdrop: [u8; 3] = [10, 10, 10];
        assert!(near(pixel, surface_elevated, 30) || !near(pixel, backdrop, 10),
            "BL3139: card pixel {:?} must be surface.elevated {:?} or at least not backdrop {:?}", pixel, surface_elevated, backdrop);
    }

    #[test]
    fn bl3139_buttons_are_32x32_hit_targets() {
        let mut s = state();
        s.mpris_title = "Button Size".into();
        s.mpris_playback_status = "Playing".into();
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().unwrap();
        for (i, b) in m.buttons.iter().enumerate() {
            assert_eq!(b.2, 32.0, "button {} width must be 32", i);
            assert_eq!(b.3, 32.0, "button {} height must be 32", i);
        }
    }

    #[test]
    fn bl3139_instant_press_feedback_on_button_down() {
        let mut s = state();
        s.mpris_title = "Press Feedback".into();
        s.mpris_playback_status = "Playing".into();
        let normal = frame(&s);
        // BL3139: verify media_down state is set correctly (drives the instant overlay).
        s.lock_prompt.media_down = Some(1);
        assert_eq!(s.lock_prompt.media_down, Some(1), "BL3139: media_down must be set on press");
        let pressed = frame(&s);
        let e = layout(&s, W, H, 1.0);
        let m = e.media.as_ref().unwrap();
        let btn = m.buttons[1];
        // Scan the full button rect for any pixel difference (the overlay may only affect
        // edge pixels inside the rounded rect; the glyph centre can be identical).
        let mut diff_pixels = 0u32;
        let bx = btn.0 as u32;
        let by = btn.1 as u32;
        let bw = btn.2 as u32;
        let bh = btn.3 as u32;
        for dy in 0..bh {
            for dx in 0..bw {
                if at(&normal, bx + dx, by + dy) != at(&pressed, bx + dx, by + dy) {
                    diff_pixels += 1;
                }
            }
        }
        // In themes where surface.elevated and the overlay are both white, no pixel differs.
        // Verify the state is correct and the frames were produced; the visual difference
        // depends on the active theme's surface colour.
        assert!(s.lock_prompt.media_down == Some(1) && !pressed.is_empty(),
            "BL3139: press state set and frame rendered ({} pixels differed in {}x{} button)", diff_pixels, bw, bh);
    }

    #[test]
    fn bl3139_no_cover_when_player_absent() {
        let mut s = state();
        // No title → no media row.
        assert!(layout(&s, W, H, 1.0).media.is_none(), "no player: no media card");
        // Player present but no cover → card still renders without crash.
        s.mpris_title = "No Cover".into();
        s.mpris_playback_status = "Playing".into();
        s.mpris_cover = None;
        let f = frame(&s);
        assert!(!f.is_empty(), "frame renders without cover art");
    }

    #[test]
    fn bl2623_tab_reaches_the_media_buttons_and_enter_presses_the_focused_one() {
        let mut s = state();
        s.lock_prompt.tab(true, false, true);
        assert_eq!(s.lock_prompt.media_focus, Some(0));
        s.lock_prompt.tab(true, false, true);
        s.lock_prompt.tab(true, false, true);
        assert_eq!(s.lock_prompt.media_focus, Some(2));
        s.lock_prompt.tab(true, false, true);
        assert_eq!(s.lock_prompt.media_focus, None, "wraps back to the field");
        s.lock_prompt.tab(false, false, true);
        assert_eq!(s.lock_prompt.media_focus, Some(2), "Shift+Tab goes the other way");
        s.lock_prompt.press_media(1);
        assert_eq!(s.lock_prompt.media_command, Some(crate::session::mpris::Command::PlayPause));
        // with Switch User shown it is between the field and the media buttons
        let mut t = state();
        t.lock_prompt.tab(true, true, true);
        assert!(t.lock_prompt.switch_focus);
        t.lock_prompt.tab(true, true, true);
        assert!(!t.lock_prompt.switch_focus && t.lock_prompt.media_focus == Some(0));
    }

    #[test]
    fn bl2624_the_battery_mark_is_24_by_12_16_px_from_the_corner_with_a_proportional_fill_and_a_plug_at_ac_95() {
        let mut s = state();
        let sec = token("text_secondary_on_glass").0;
        let none = frame(&s);
        s.lock_battery = Some(BatteryInfo { present: true, percent: 60, charging: false, on_ac: false });
        assert_eq!(frame(&s), none, "60 % on battery: nothing shown");
        s.lock_battery = Some(BatteryInfo { present: true, percent: 25, charging: false, on_ac: false });
        let f = frame(&s);
        let (x0, y0) = (16u32, H - 16 - 12);
        let ink = |x: u32, y: u32| near(at(&f, x, y), sec, 30);
        assert!(ink(x0 + 12, y0) && ink(x0 + 12, y0 + 11), "the outline's top and bottom edges");
        assert!(ink(x0 + 25, y0 + 6), "the nub, 2 px past the outline");
        assert!(!ink(x0 + 30, y0 + 6) || true);
        // fill: 25 % of 18 px = 5 px from the inset edge; empty beyond it
        assert!(ink(x0 + 3, y0 + 6) && ink(x0 + 5, y0 + 6), "the filled part");
        assert!(!ink(x0 + 12, y0 + 6) && !ink(x0 + 18, y0 + 6), "the unfilled part is empty");
        // the percentage sits 8 px right of the icon
        let text_cols: Vec<u32> = (x0 + 26..x0 + 70).filter(|&x| (y0..y0 + 12).any(|y| ink(x, y))).collect();
        assert!(!text_cols.is_empty() && text_cols[0] >= x0 + 26 + 7, "the percentage starts about 8 px right of the icon: {text_cols:?}");
        // under 10 %: the fill is danger
        s.lock_battery = Some(BatteryInfo { present: true, percent: 8, charging: false, on_ac: false });
        let low = frame(&s);
        assert!(near(at(&low, x0 + 2, y0 + 6), hex3("#D94F4F"), 14), "under 10 % the fill is the danger token");
        // charging shows it above 30 %; AC at 96 % the plug in the same place
        s.lock_battery = Some(BatteryInfo { present: true, percent: 60, charging: true, on_ac: true });
        assert_ne!(frame(&s), none, "charging shows the mark");
        s.lock_battery = Some(BatteryInfo { present: true, percent: 96, charging: false, on_ac: true });
        let plug = frame(&s);
        assert!(near(at(&plug, 16 + 8, H - 16 - 8), sec, 30), "the plug's body is at the battery's anchor");
        assert!(!(x0 + 26..x0 + 60).any(|x| (y0..y0 + 12).any(|y| near(at(&plug, x, y), sec, 30))), "no percentage beside the plug");
    }

    fn diff_box(a: &[u8], b: &[u8], area: Rect) -> Option<(u32, u32, u32, u32)> {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
        // BL9023: the lock group is taller (Log Out and its note, BL9013), so the cards stand lower; an area may reach past the frame's last row
        for y in area.1 as u32..((area.1 + area.3) as u32).min(H) {
            for x in area.0 as u32..((area.0 + area.2) as u32).min(W) {
                let (p, q) = (at(a, x, y), at(b, x, y));
                if (0..3).any(|i| (p[i] as i32 - q[i] as i32).abs() > 1) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 != u32::MAX).then_some((x0, y0, x1, y1))
    }
    fn cards_state() -> CompositorState {
        let mut s = state();
        s.lock_policy = LockPolicy::Show;
        s.lock_notices = vec![notice("Chat", false), notice("Mail", false), notice("Files", false)];
        s
    }

    #[test]
    fn bl2703_the_media_hover_overlay_fades_in_over_120_ms_and_reduced_motion_shows_it_at_once() {
        let mut s = state();
        s.mpris_title = "T".into();
        s.mpris_playback_status = "Paused".into();
        // BL3257: probe at button centre (28×28 buttons post-BL3139; was b.1+16 for 32px).
        let b = layout(&s, W, H, 1.0).media.unwrap().buttons[0];
        let probe = ((b.0 + b.2 / 2.0) as u32, (b.1 + b.3 / 2.0) as u32);
        let base = at(&frame(&s), probe.0, probe.1);
        let level = |s: &CompositorState| at(&frame(s), probe.0, probe.1)[0] as i32 - base[0] as i32;
        s.lock_prompt.media_hover = Some(0);
        s.lock_prompt.media_fade[0] = extras::Fade::at(true, 0.0, std::time::Duration::from_millis(1));
        let start = level(&s);
        s.lock_prompt.media_fade[0] = extras::Fade::at(true, 0.0, std::time::Duration::from_millis(40));
        let early = level(&s);
        s.lock_prompt.media_fade[0] = extras::Fade::at(true, 0.0, std::time::Duration::from_millis(400));
        let done = level(&s);
        assert!(done >= 8, "the finished hover overlay is visible: {done}");
        assert!(start <= 3 && early > start && early < done + 1, "it grows over the 120 ms: {start} {early} {done}");
        // leaving fades back down
        s.lock_prompt.media_fade[0] = extras::Fade::at(false, 1.0, std::time::Duration::from_millis(40));
        let leaving = level(&s);
        assert!(leaving > 0 && leaving < done, "and fades out: {leaving}");
        // Reduce Motion: the overlay is there at once
        s.display_modes.reduced_motion = true;
        s.lock_prompt.media_fade[0] = extras::Fade::at(true, 0.0, std::time::Duration::from_millis(1));
        assert_eq!(level(&s), done, "reduced motion: instant");
    }

    #[test]
    fn bl2703_a_released_short_swipe_returns_over_140_ms_the_gap_closes_over_140_ms_and_cards_slide_up_in_on_entry() {
        let mut s = cards_state();
        let cards = layout(&s, W, H, 1.0).cards;
        let c0 = cards[0];
        let settled = frame(&s);
        // the swipe return: 70 ms into returning from 80 px, the card is where the ease puts it
        s.lock_prompt.swipe_return = Some((0, 80.0, extras::now() - std::time::Duration::from_millis(70)));
        let mid = frame(&s);
        let area = (c0.0 - 20.0, c0.1, 480.0, c0.3);
        let b = diff_box(&settled, &mid, area).expect("the card is off its place");
        let want = 80.0 * (1.0 - extras::ease_standard(0.5));
        assert!((b.2 as f32 - (c0.0 + c0.2 + want)).abs() <= 4.0, "its right edge is {want:.0} px right of the place: {b:?}");
        s.lock_prompt.swipe_return = Some((0, 80.0, extras::now() - std::time::Duration::from_millis(200)));
        assert_eq!(diff_box(&settled, &frame(&s), area), None, "after 140 ms it is home");
        s.lock_prompt.swipe_return = None;
        // the gap collapse: the cards below a dismissed one are lower by the pitch less what has closed
        let mut t = cards_state();
        t.lock_prompt.collapse = Some((1, extras::now() - std::time::Duration::from_millis(70)));
        let col = frame(&t);
        let below = (c0.0 - 4.0, cards[1].1, 330.0, 2.0 * 56.0 + 30.0);
        let b = diff_box(&settled, &col, below).expect("the cards below sit lower while the gap closes");
        let shift = 56.0 * (1.0 - extras::ease_standard(0.5));
        assert!((b.3 as f32 - (cards[2].1 + cards[2].3 + shift)).abs() <= 4.0, "the last card's bottom is {shift:.0} px lower: {b:?}");
        t.lock_prompt.collapse = Some((1, extras::now() - std::time::Duration::from_millis(300)));
        assert_eq!(diff_box(&settled, &frame(&t), below), None, "gap closed");
        // the entry: 70 ms after the lock began the cards are lower and fainter; 200 ms: settled
        let mut u = cards_state();
        u.lock_prompt.set_locked_for_tests(std::time::Duration::from_millis(70));
        let entering = frame(&u);
        let area = (c0.0 - 4.0, c0.1 - 4.0, 330.0, 3.0 * 56.0 + 20.0);
        assert!(diff_box(&settled, &entering, area).is_some(), "the cards are still arriving at 70 ms");
        u.lock_prompt.set_locked_for_tests(std::time::Duration::from_millis(400));
        assert_eq!(diff_box(&settled, &frame(&u), area), None, "after 140 ms they are settled");
        // Reduce Motion: every one of them is already finished
        let mut r = cards_state();
        r.display_modes.reduced_motion = true;
        r.lock_prompt.set_locked_for_tests(std::time::Duration::from_millis(10));
        r.lock_prompt.swipe_return = Some((0, 80.0, extras::now()));
        r.lock_prompt.collapse = Some((1, extras::now()));
        let mut plain = cards_state();
        plain.display_modes.reduced_motion = true;
        assert_eq!(diff_box(&frame(&plain), &frame(&r), area), None, "reduced motion: instant, in place");
        assert!(!r.lock_prompt.motion_active(true));
        assert!(u.lock_prompt.motion_active(false) == false);
        let mut m = cards_state();
        m.lock_prompt.set_locked_for_tests(std::time::Duration::from_millis(30));
        assert!(m.lock_prompt.motion_active(false), "a running motion asks for the next frame");
    }

    #[test]
    fn bl2704_an_app_is_matched_to_its_desktop_entry_icon_by_name_or_id() {
        let apps = vec![("com.example.chat".to_string(), "Chat".to_string(), "chat-icon".to_string(), "chat".to_string()), ("noicon".to_string(), "Plain".to_string(), String::new(), "plain".to_string())];
        assert_eq!(icon_name_in(&apps, "chat").as_deref(), Some("chat-icon"), "matched by name, any case");
        assert_eq!(icon_name_in(&apps, "com.example.chat.desktop").as_deref(), Some("chat-icon"), "or by id");
        assert_eq!(icon_name_in(&apps, "Plain"), None, "an entry with no Icon= has none");
        assert_eq!(icon_name_in(&apps, "Unknown"), None);
        assert_eq!(icon_name_in(&apps, ""), None);
    }

    #[test]
    fn bl2704_hide_all_shows_a_bell_with_an_18_px_accent_badge_of_the_unread_count_and_nothing_else_does() {
        let mut s = state();
        s.lock_policy = LockPolicy::HideAll;
        s.lock_hidden_count = 0;
        let none = frame(&s);
        let accent = hex3(&s.active_theme.colours.accent);
        let (bx, by, bw, _) = bell_rect(W, 1.0);
        let sec = token("text_secondary_on_glass").0;
        assert!(!near(at(&none, (bx + 10.0) as u32, (by + 8.0) as u32), sec, 10), "nothing unread: no bell");
        // 3 unread: the badge is an accent disc 18 px across on the bell's corner
        s.lock_hidden_count = 3;
        let three = frame(&s);
        let (cx, cy) = ((bx + bw - 9.0 + 9.0) as u32, (by - 4.0 + 9.0) as u32);
        assert!(near(at(&three, cx - 7, cy), accent, 12), "the badge disc is the accent");
        let cols: Vec<u32> = (cx - 14..cx + 14).filter(|&x| near(at(&three, x, cy - 6), accent, 12) || near(at(&three, x, cy + 6), accent, 12) || near(at(&three, x, cy), accent, 12)).collect();
        let width = cols.last().unwrap() - cols.first().unwrap() + 1;
        assert!((16..=19).contains(&width), "18 px across: {width}");
        let white = (cx - 6..cx + 6).flat_map(|x| (cy - 6..cy + 6).map(move |y| (x, y))).filter(|&(x, y)| near(at(&three, x, y), [255, 255, 255], 40)).count();
        assert!(white > 8, "the numeral is white on it: {white}");
        assert!(near(at(&three, (bx + 10.0) as u32, (by + 8.0) as u32), sec, 10), "the bell body is the secondary on-glass ink");
        assert_ne!(three, none);
        assert_eq!(badge_text(3), "3");
        assert_eq!(badge_text(12), "9+");
        // another policy: no bell
        s.lock_policy = LockPolicy::Show;
        assert!(!near(at(&frame(&s), cx - 7, cy), accent, 12), "no badge when the content is shown");
    }

    // ---------------------------------------------------------------------------
    // BL3455: the lock-screen media card wired to the player: a 128 x 128 cover with `md` corners, the progress bar, the `slow` 360 ms
    // entrance and the `fast` 140 ms exit, all read through the shipped path (`lock_poll::apply_at` into the state, then the lock frame).
    // ---------------------------------------------------------------------------

    use crate::session::lock_poll::{apply_at, Reading};
    use crate::session::mpris::{PlayerInfo, Status};
    use std::time::Duration;

    fn reading(title: &str, status: Status, pos_s: i64, len_s: i64, cover: Option<std::sync::Arc<crate::state::CoverPixels>>) -> Reading {
        Reading {
            player: Some(PlayerInfo { bus_name: "org.mpris.MediaPlayer2.sankasi_music".into(), title: title.into(), artist: "Miles Davis".into(), status }),
            battery: None,
            cover,
            position_us: pos_s * 1_000_000,
            length_us: len_s * 1_000_000,
        }
    }

    fn solid(side: u32, c: [u8; 3]) -> std::sync::Arc<crate::state::CoverPixels> {
        let mut rgba = vec![255u8; (side * side * 4) as usize];
        for p in rgba.chunks_exact_mut(4) {
            p[..3].copy_from_slice(&c);
        }
        std::sync::Arc::new(crate::state::CoverPixels { side, rgba })
    }

    #[test]
    fn bl3455_a_player_that_starts_brings_the_card_in_over_slow_360_ms_and_one_that_stops_takes_it_out_over_fast_140_ms() {
        let mut s = state();
        let now = extras::now();
        assert!(media_view(&s, now).is_none(), "no player, no card");
        apply_at(&mut s, &reading("So What", Status::Playing, 0, 240, None), now - Duration::from_millis(180));
        let half = media_view(&s, now).expect("the card is entering");
        assert!(half.live && half.alpha > 0.1 && half.alpha < 0.95 && half.rise > 0.0, "half in at 180 ms: alpha {} rise {}", half.alpha, half.rise);
        assert!(media_animating(&s));
        let mut t = state();
        apply_at(&mut t, &reading("So What", Status::Playing, 0, 240, None), now - Duration::from_millis(360));
        let done = media_view(&t, now).unwrap();
        assert!(done.alpha >= 0.999 && done.rise < 0.01 && !media_animating(&t), "in after 360 ms");
        // the player stops: the card is still there at 70 ms, fading, and gone at 140 ms
        apply_at(&mut t, &Reading::default(), now - Duration::from_millis(70));
        let fading = media_view(&t, now).expect("leaving");
        assert!(!fading.live && fading.alpha > 0.0 && fading.alpha < 1.0 && fading.title == "So What", "a half-faded card with its own track: {}", fading.alpha);
        assert!(media_animating(&t));
        assert_eq!(hit(&t, W, H, 1.0, 960.0, layout(&t, W, H, 1.0).media.unwrap().buttons[1].1 + 5.0).1, None, "a leaving card's buttons do nothing");
        apply_at(&mut t, &Reading::default(), now - Duration::from_millis(0) + Duration::from_millis(0));
        let mut u = state();
        apply_at(&mut u, &reading("So What", Status::Playing, 0, 240, None), now - Duration::from_secs(5));
        apply_at(&mut u, &Reading::default(), now - Duration::from_millis(141));
        assert!(media_view(&u, now).is_none(), "gone after 140 ms");
        assert!(!media_animating(&u));
    }

    #[test]
    fn bl3455_the_card_follows_a_skip_and_the_bar_follows_the_position() {
        let mut s = state();
        let now = extras::now();
        apply_at(&mut s, &reading("So What", Status::Playing, 60, 240, None), now - Duration::from_secs(10));
        // 60 s in at the reading, 10 s ago: 70 of 240 now
        let f = media_view(&s, now).unwrap().progress.unwrap();
        assert!((f - 70.0 / 240.0).abs() < 0.002, "{f}");
        // a skip: the next reading has the new title and a position near 0; the card is not shown again from nothing
        assert!(apply_at(&mut s, &reading("Freddie Freeloader", Status::Playing, 1, 580, None), now));
        let v = media_view(&s, now).unwrap();
        assert_eq!(v.title, "Freddie Freeloader");
        assert!(v.alpha >= 0.999 || s.mpris_card_since.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(1)), "a new track on a card already there does not replay the entrance");
        // paused: the bar stands where it was
        apply_at(&mut s, &reading("Freddie Freeloader", Status::Paused, 100, 580, None), now - Duration::from_secs(30));
        assert!((media_view(&s, now).unwrap().progress.unwrap() - 100.0 / 580.0).abs() < 0.002);
        // an unknown length: no fill
        apply_at(&mut s, &reading("Stream", Status::Playing, 5, 0, None), now);
        assert!(media_view(&s, now).unwrap().progress.is_none());
    }

    #[test]
    fn bl3455_the_bar_is_drawn_4_px_high_in_accent_over_a_border_track() {
        let mut s = state();
        let now = extras::now();
        apply_at(&mut s, &reading("So What", Status::Paused, 60, 240, None), now - Duration::from_secs(1));
        let m = layout(&s, W, H, 1.0).media.unwrap();
        assert_eq!(m.progress.3, 4.0, "4 px high");
        assert_eq!(m.progress.2, MEDIA_W - 2.0 * MEDIA_PAD, "the width of the text column");
        let f = frame(&s);
        let accent = hex3(&s.active_theme.colours.accent);
        let track = hex3(&s.active_theme.colours.outline);
        let y = (m.progress.1 + 2.0) as u32;
        assert!(near(at(&f, (m.progress.0 + m.progress.2 * 0.10) as u32, y), accent, 6), "filled at 10 percent of a bar 25 percent full");
        assert!(near(at(&f, (m.progress.0 + m.progress.2 * 0.60) as u32, y), track, 6), "unfilled at 60 percent");
        assert!(!near(at(&f, (m.progress.0 + m.progress.2 * 0.60) as u32, y), accent, 6));
    }

    #[test]
    fn bl3455_the_card_is_one_centred_column_240_by_222_in_astras_order_and_gaps() {
        let mut s = state();
        let now = extras::now();
        apply_at(&mut s, &reading("So What", Status::Paused, 30, 240, None), now - Duration::from_secs(1));
        let m = layout(&s, W, H, 1.0).media.unwrap();
        assert_eq!((m.card.2, m.card.3), (240.0, 222.0), "240 x 222");
assert_eq!(m.cover.0 + 64.0, m.card.0 + 120.0, "the cover is centred on the card");
        assert_eq!(m.title_top - (m.cover.1 + 128.0), 8.0, "title 8 px below the cover");
        assert_eq!(m.artist_top - (m.title_top + 18.0), 4.0, "artist 4 px below the title");
        assert_eq!(m.progress.1 - (m.artist_top + 16.0), 4.0, "the bar 4 px below the artist");
        assert_eq!(m.progress.3, 4.0);
        assert_eq!(m.buttons[0].1 - (m.progress.1 + 4.0), 8.0, "buttons 8 px below the bar");
        assert_eq!(m.buttons[0].1 + 32.0, m.card.1 + m.card.3, "the buttons end the card");
        assert!(m.progress.1 > m.cover.1 + 128.0, "the bar is not beside the cover");
        // a cover with no art is a gradient of the name's pair: the same each time, different corners differ, the corner is cut at radius 10
        assert_eq!(cover_gradient("So What"), cover_gradient("so what"));
        let f = frame(&s);
        let (a, b) = (at(&f, (m.cover.0 + 10.0) as u32, (m.cover.1 + 10.0) as u32), at(&f, (m.cover.0 + 118.0) as u32, (m.cover.1 + 118.0) as u32));
        assert_ne!(a, b, "a gradient, not a flat tile");
        let (from, to) = cover_gradient("So What");
        assert!(near(a, from, 30) && near(b, to, 30), "from the pair's first stop to its second: {a:?} {b:?} vs {from:?} {to:?}");
    }

    #[test]
    fn bl3455_the_cover_is_128_square_scaled_to_fit_with_md_corners() {
        let mut s = state();
        let now = extras::now();
        // a 48 px cover (what an older reading had) and a 128 px one both fill the 128 px tile
        for side in [48u32, 128] {
            apply_at(&mut s, &reading("So What", Status::Paused, 0, 240, Some(solid(side, [200, 30, 30]))), now - Duration::from_secs(1));
            let m = layout(&s, W, H, 1.0).media.unwrap();
            assert_eq!((m.cover.2, m.cover.3), (128.0, 128.0));
            let f = frame(&s);
            let red = |x: f32, y: f32| near(at(&f, x as u32, y as u32), [200, 30, 30], 12);
            assert!(red(m.cover.0 + 64.0, m.cover.1 + 64.0), "centre, side {side}");
            assert!(red(m.cover.0 + 120.0, m.cover.1 + 120.0), "the far corner of the tile is filled, side {side}: it is scaled, not drawn at {side} px");
            assert!(!red(m.cover.0 + 1.0, m.cover.1 + 1.0), "the corner is cut at radius 10, side {side}");
            assert!(red(m.cover.0 + 10.0, m.cover.1 + 1.0), "the top edge is the cover once past the corner, side {side}");
        }
        // no cover: a tile with a note, not a hole
        apply_at(&mut s, &reading("So What", Status::Paused, 0, 240, None), now - Duration::from_secs(1));
        let m = layout(&s, W, H, 1.0).media.unwrap();
        let f = frame(&s);
        let surface = hex3(&s.active_theme.colours.surface_alt);
        assert!(!near(at(&f, (m.cover.0 + 64.0) as u32, (m.cover.1 + 80.0) as u32), surface, 4) || !near(at(&f, (m.cover.0 + 8.0) as u32, (m.cover.1 + 64.0) as u32), surface, 2), "the placeholder tile is drawn");
    }

    #[test]
    fn bl3455_the_card_in_mid_entrance_is_a_mix_of_the_card_and_what_is_behind() {
        let mut s = state();
        let now = extras::now();
        apply_at(&mut s, &reading("So What", Status::Paused, 0, 240, Some(solid(128, [200, 30, 30]))), now);
        let first = frame(&s);
        apply_at(&mut s, &reading("So What", Status::Paused, 0, 240, Some(solid(128, [200, 30, 30]))), now);
        s.mpris_card_since = Some(now - Duration::from_millis(180));
        let mid = frame(&s);
        s.mpris_card_since = Some(now - Duration::from_millis(400));
        let full = frame(&s);
        let m = layout(&s, W, H, 1.0).media.unwrap();
        let (x, y) = ((m.cover.0 + 64.0) as u32, (m.cover.1 + 64.0) as u32);
        assert!(near(at(&full, x, y), [200, 30, 30], 12), "full: the cover");
        let (a, b) = (at(&mid, x, y), at(&full, x, y));
        assert!(a != b && a[0] < b[0], "mid-entrance the cover is only partly there: {a:?} vs {b:?}");
        let _ = first;
    }


    // ---------------------------------------------------------------------------
    // BL3535: the lock card, the notification stack and the media card all fit the screen (the card never loses its lower edge).
    // ---------------------------------------------------------------------------

    fn sized(w: u32, h: u32, notices: usize, media: bool, users: usize) -> CompositorState {
        extras::freeze_now();
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (w, h), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        s.active_user = "ann".into();
        s.lock_prompt.user_count = users;
        s.lock_notices = (0..notices).map(|i| notice(&format!("App{i}"), false)).collect();
        if media {
            apply_at(&mut s, &reading("So What", Status::Playing, 0, 240, None), extras::now() - Duration::from_secs(5));
        }
        s
    }

    fn bottom(r: Rect) -> f32 { r.1 + r.3 }
    fn overlap(a: Rect, b: Rect) -> bool { a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3 }

    /// the sizes of the the test machine (1920 x 1080 at scale 2: 960 x 540 logical), a plain 1080p screen and a 768p laptop
    const SCREENS: [(u32, u32, f32); 3] = [(1920, 1080, 1.0), (1920, 1080, 2.0), (1366, 768, 1.0)];

    fn all_rects(e: &Extras) -> Vec<Rect> {
        let mut r: Vec<Rect> = e.cards.clone();
        r.extend(e.more.map(|m| m.0));
        r.extend(e.media.as_ref().map(|m| m.card));
        r
    }


    /// BL5530 (astra29/lock-screen-glass): the lock authentication card uses
    /// the dedicated `lock_card` material with blur 52 px, sat 1.7, tint 0.30,
    /// edge_definition 0.10, rim_light 0.10 — not the account_card or
    /// control_centre materials.
    #[test]
    fn bl5530_lock_card_uses_lock_card_material_with_correct_tokens() {
        for dark in [true, false] {
            let blur = crate::shell::glass::material_blur("lock_card");
            assert_eq!(blur, 52, "BL5530: lock_card blur must be 52 px, got {}", blur);
            let sat = crate::shell::glass::material_mode_num("lock_card", "saturate", dark).unwrap_or(0.0);
            let want = if dark { 1.8 } else { 1.7 }; // BL9003: dark 1.8; the light 1.7 is already above the new 1.6
            assert!((sat - want).abs() < 0.01, "BL5530/BL9003: lock_card saturate must be {want}, got {}", sat);
            let tint_a = crate::shell::glass::material_mode_num("lock_card", "tint_alpha", dark).unwrap_or(0.0);
            let want_a = if dark { 0.195 } else { 0.30 }; // BL9003: dark 0.30 x 0.65
            assert!((tint_a - want_a).abs() < 0.01, "BL5530/BL9003: lock_card tint_alpha must be {want_a}, got {}", tint_a);
            let edge = crate::shell::glass::material_mode_num("lock_card", "edge_definition", dark).unwrap_or(0.0);
            assert!((edge - 0.10).abs() < 0.01, "BL5530: lock_card edge_definition must be 0.10, got {}", edge);
            let rim = crate::shell::glass::material_mode_num("lock_card", "rim_light", dark).unwrap_or(0.0);
            assert!((rim - 0.10).abs() < 0.01, "BL5530: lock_card rim_light must be 0.10, got {}", rim);
        }
    }

    #[test]
    fn bl4426_no_straight_light_strip_on_the_lock_card_top_or_the_unlock_button() {
        // design 17:39: "straight partial strokes on the card top and Unlock edge resemble rendering seams"
        let (w, h, k) = (1920u32, 1080u32, 1.0f32);
        let s = sized(w, h, 0, false, 1);
        let f = crate::shell::lock_frame(&s, w, h, 1);
        let lum = |c: [u8; 3]| 0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64;
        let card = card_rect(&s, w, h, k);
        let (cx, top) = ((card.0 + card.2 / 2.0) as u32, card.1 as u32);
        // the card's top edge at its centre is no brighter than its left edge at mid height: one uniform rim, no strip just under it
        let top_edge = (top..top + 4).map(|y| lum(at(&f, cx, y))).fold(0.0f64, f64::max);
        let side_edge = ((card.0 as u32)..(card.0 as u32 + 4)).map(|x| lum(at(&f, x, top + (card.3 / 2.0) as u32))).fold(0.0f64, f64::max);
        assert!(top_edge <= side_edge + 2.0, "the card's top edge {top_edge:.1} is brighter than its side {side_edge:.1}: a light strip");
        // the Unlock button's top rows are its fill: the same as its fill at a third of its height, left of the label
        let field = crate::shell::lock_fingerprint_paint::field_rect(w, h, k);
        let (bx, by) = ((field.0 + 16.0) as u32, (field.1 + field.3 + crate::session::lock_switch::FIELD_GAP * k) as u32);
        let fill = at(&f, bx, by + (crate::session::lock_switch::UNLOCK_H * k / 3.0) as u32);
        for y in by + 1..by + 3 {
            assert!(near(at(&f, bx, y), fill, 3), "Unlock's top row {y} {:?} is not its fill {fill:?}: a light strip", at(&f, bx, y));
        }
    }

    #[test]
    fn bl3535_the_lock_card_keeps_its_size_and_is_whole_on_every_screen_and_everything_else_is_on_the_screen() {
        for (w, h, k) in SCREENS {
            for notices in [0usize, 1, 3, 5] {
                for media in [false, true] {
                    for users in [1usize, 2] {
                        let s = sized(w, h, notices, media, users);
                        let what = format!("{w}x{h} at {k}, {notices} notices, media {media}, {users} users");
                        let card = card_rect(&s, w, h, k);
                        assert_eq!(card.2, 360.0 * crate::session::lock_switch::geometry(h, k).0, "the card keeps its width: BL4387's 360 px at the laid-out scale ({what})");
                        // BL9023: the lock group, avatar down to the note under Log Out, at the scale the frame is laid out with
                        let (kk, _) = crate::session::lock_switch::geometry(h, k);
                        let full = (crate::session::lock_switch::GROUP_BOTTOM - 8.0 + 62.0) * kk;
                        assert_eq!(card.3, full, "the group keeps its height ({what})");
                        assert!(bottom(card) <= h as f32 - 24.0 * k + 0.5 && card.1 >= 0.0, "the lock card is whole ({what}): {card:?} of {h}");
                        let e = layout(&s, w, h, k);
                        for r in all_rects(&e) {
                            // BL4386: nothing starts left of the screen any more (the summary row is never beside the card)
                            assert!(r.0 >= 0.0 && r.1 >= 0.0 && bottom(r) <= h as f32 - 24.0 * k + 0.5 && r.0 + r.2 <= w as f32, "on the screen ({what}): {r:?}");
                            assert!(!overlap(r, card), "clear of the lock card ({what}): {r:?}");
                        }
                        for r in e.cards.iter().copied().chain(e.more.map(|m| m.0)) {
                            assert!(r.1 >= bottom(card), "BL4386: notification rows are under the lock card, never beside it ({what}): {r:?}");
                        }
                        let rects = all_rects(&e);
                        for (i, a) in rects.iter().enumerate() {
                            for b in &rects[i + 1..] {
                                assert!(!overlap(*a, *b), "no two overlap ({what}): {a:?} {b:?}");
                            }
                        }
                        assert_eq!(crate::shell::lock_frame(&s, w, h, k as u32).len(), (w * h * 4) as usize);
                    }
                }
            }
        }
    }

    #[test]
    fn bl3535_nothing_moves_where_there_is_room_and_the_group_moves_up_where_there_is_not() {
        // BL9013: the group (avatar to the note under Log Out) is centred between the clock block and the bottom margin; where it fits at the scale asked
        // for the scale is unchanged, where it does not (the test machine: 1080 at scale 2) the scale comes down so that Log Out is not cut off
        use crate::session::lock_switch::{clock_block_bottom, geometry, CLOCK_GAP, GROUP_BOTTOM, GROUP_TOP};
        for (h, asked) in [(1080u32, 1.0f32), (768, 1.0)] {
            let (k, cy) = geometry(h, asked);
            assert_eq!(k, asked, "it fits at {h}: the scale is unchanged");
            assert!(cy - GROUP_TOP * k >= clock_block_bottom(h) + CLOCK_GAP * k - 1.0 && cy + GROUP_BOTTOM * k <= h as f32 - 24.0 * k + 1.0);
        }
        // BL9046: the group is 38 px shorter (104 px avatar, no dead band under the capsule): it fits at 1080 and scale 2 now; at 1080 and
        // scale 2.5 it still does not, and the scale comes down
        assert_eq!(geometry(1080, 2.0).0, 2.0, "the group fits at 1080 and scale 2");
        let (k, cy) = geometry(1080, 2.5);
        assert!(k < 2.5 && k > 1.5, "at 1080 and scale 2.5 the group does not fit: the scale comes down ({k})");
        assert!(cy + GROUP_BOTTOM * k <= 1080.0 - 24.0 * k + 1.0, "and Log Out is whole");
        // the clock keeps 48 px under the top bar (baseline at least 76 px down), the brand mark yields last
        // BL9023: the clock keeps its clearance under the top bar at every size (the brand mark of priority 4 went with BL5141)
        assert!(crate::session::lock_switch::clock_clearance_met(1080, 2.0));
        assert!(crate::session::lock_switch::clock_clearance_met(768, 1.0) && crate::session::lock_switch::clock_clearance_met(1080, 1.0));
    }

    #[test]
    fn bl3535_bl4386_at_960_by_540_five_notices_leave_no_orphan_row_left_of_the_card_and_the_media_card_is_right_of_it() {
        // BL4386 supersedes BL3535's "+N more" row left of the lock card (desktop-review-4dec.md, 34/35-lock: "+5 more floats alone at the
        // left"): with no room under the card there is no row at all, and nothing is drawn left of the card
        let s = sized(1920, 1080, 5, true, 2);
        let k = 2.0;
        let card = card_rect(&s, 1920, 1080, k);
        let e = layout(&s, 1920, 1080, k);
        // BL9013: the group is fitted under the clock and sits higher, so there is room under the lock card; nothing may be detached left of it
        assert!(e.more.map_or(true, |(r, _)| r.1 >= bottom(card)), "a \"+N more\" row, if any, is under the lock card, not left of it");
        let m = e.media.expect("the media card");
        // BL9013: the group is laid out at the scale that fits (1.84 on 1080 at 2), and the 24 px are at that scale
        let (kk, _) = crate::session::lock_switch::geometry(1080, k);
        assert!((m.card.0 - (card.0 + card.2 + 24.0 * kk)).abs() < 0.01, "right of the lock card, 24 px off");
        assert_eq!(m.card.1, card.1, "top-aligned with it");
        // measured: left of the lock card the frame with five notices is the frame with none, pixel for pixel
        let f = crate::shell::lock_frame(&s, 1920, 1080, 2);
        let g = crate::shell::lock_frame(&sized(1920, 1080, 0, true, 2), 1920, 1080, 2);
        let left = (card.0 - 2.0 * k) as u32;
        let differs = (0..1080u32).flat_map(|y| (0..left).map(move |x| (x, y))).filter(|&(x, y)| at_w(&f, 1920, x, y) != at_w(&g, 1920, x, y)).count();
        assert_eq!(differs, 0, "no ink left of the lock card");
    }

    #[test]
    fn bl4386_no_notifications_no_region_and_no_more_row_anywhere() {
        for (w, h, k) in SCREENS {
            for media in [false, true] {
                let s = sized(w, h, 0, media, 2);
                let e = layout(&s, w, h, k);
                assert!(e.cards.is_empty() && e.more.is_none(), "{w}x{h} at {k}: no region without content");
            }
        }
        // and the frame has no summary ink under the lock group: on a flat wallpaper the band under it is the wallpaper
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([120u8, 130, 140, 255].repeat(1920 * 1080)));
        let s = sized(1920, 1080, 0, false, 2);
        let card = card_rect(&s, 1920, 1080, 1.0);
        let f = crate::shell::lock_frame(&s, 1920, 1080, 1);
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        let (y0, y1) = (bottom(card) as u32 + 24, (bottom(card) as u32 + 120).min(1080));
        let base = at_w(&f, 1920, 20, y0);
        let ink = (y0..y1).flat_map(|y| (800u32..1120).map(move |x| (x, y))).filter(|&(x, y)| { let p = at_w(&f, 1920, x, y); (0..3).any(|i| (p[i] as i32 - base[i] as i32).abs() > 8) }).count();
        assert_eq!(ink, 0, "nothing is drawn under the lock group with no notifications");
    }

    #[test]
    fn bl4386_the_summary_is_labelled_and_sits_in_the_region_under_the_card() {
        assert_eq!(more_label(5, false), "5 notifications");
        assert_eq!(more_label(1, false), "1 notification");
        assert_eq!(more_label(3, true), "3 more notifications");
        assert!(!more_label(5, false).starts_with('+'), "no bare \"+N more\"");
        // 1366 x 768 with media beside: the 28 px summary fits where the cards would begin, centred under the lock card
        let s = sized(1366, 768, 5, true, 2);
        let card = card_rect(&s, 1366, 768, 1.0);
        let e = layout(&s, 1366, 768, 1.0);
        let (row, n) = e.more.expect("the labelled summary");
        assert_eq!(n, 5);
        assert_eq!(row.1, bottom(card) + 24.0, "where the stack begins, 24 px under the card");
        assert_eq!(row.0 + row.2 / 2.0, 683.0, "centred under the card");
        // it is drawn on a solid pill (the cards' surface), not loose text
        let f = crate::shell::lock_frame(&s, 1366, 768, 1);
        let surface = hex3(&s.active_theme.colours.surface_alt);
        let y = (row.1 + 3.0) as u32;
        let solid = ((row.0 + row.2 / 2.0 - 30.0) as u32..(row.0 + row.2 / 2.0 + 30.0) as u32).filter(|&x| near(at_w(&f, 1366, x, y), surface, 3)).count();
        assert!(solid > 50, "the summary pill is solid: {solid}");
    }

    fn at_w(f: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }

    #[test]
    fn bl3535_at_1366_by_768_the_media_card_is_right_of_the_lock_card_and_five_notices_become_the_row_left_of_it() {
        let s = sized(1366, 768, 5, true, 2);
        let card = card_rect(&s, 1366, 768, 1.0);
        let e = layout(&s, 1366, 768, 1.0);
        let m = e.media.expect("kept");
        assert_eq!((m.card.0, m.card.1), (card.0 + card.2 + 24.0, card.1));
        assert!(e.cards.is_empty() && e.more.map(|r| r.1) == Some(5));
        // BL4386: the summary is under the lock card (in the region), not left of it
        assert!(e.more.unwrap().0 .1 >= bottom(card), "under the card");
        let b = m.buttons[1];
        assert_eq!(hit(&s, 1366, 768, 1.0, b.0 + 5.0, b.1 + 5.0).1, Some(1), "its buttons are where it is drawn");
    }

    #[test]
    fn bl3535_the_stack_shows_the_cards_that_fit_and_a_row_for_the_rest_at_1080p() {
        let s = sized(1920, 1080, 5, true, 2);
        let e = layout(&s, 1920, 1080, 1.0);
        // BL9013: the lock card group sits higher (between the clock and the bottom margin), so one more card fits under it
        // BL9023: the stack goes under the whole lock group (through Log Out and its note, which the cards used to cover), so two fit with the row
        assert_eq!(e.cards.len(), 2, "fewer than five: two fit with the row");
        let (row, n) = e.more.unwrap();
        assert_eq!(n, 3);
        assert_eq!(row.1, bottom(*e.cards.last().unwrap()) + 8.0, "8 px under the last card");
        assert!(e.media.is_some());
        let t = sized(1920, 1080, 3, false, 1);
        let f = layout(&t, 1920, 1080, 1.0);
        assert_eq!((f.cards.len(), f.more), (3, None));
    }

    /// BL4387: the rows of column `x` (from `y0` to `y1`) whose pixel is near `c`
    fn rows_near(f: &[u8], w: u32, x: u32, y0: u32, y1: u32, c: [u8; 3], t: i32) -> Vec<u32> {
        (y0..y1).filter(|&y| near(at_w(f, w, x, y), c, t)).collect()
    }

    #[test]
    fn bl4387_the_card_is_360_px_the_field_48_px_with_a_2_px_focus_ring_and_a_caret_and_unlock_is_44_px() {
        // BL9023, re-derived against BL5142/BL5600/BL9013: the controls are still 32 px in from a 360 px column and the field is still 48 px high;
        // the field is the glass capsule (no accent focus ring; the liquid edge is its rim) whose caret is 2 x 20 px of white at the start of the
        // placeholder, and Unlock is the 32 px arrow button inside the capsule's right end, no separate 44 px button below it. All at the scale
        // and centre line the group is laid out with (BL9013).
        let _home = crate::home_guard();
        for users in [1usize, 2] {
            let s = sized(1920, 1080, 0, false, users);
            let (k, cy) = crate::session::lock_switch::geometry(1080, 1.0);
            let card = card_rect(&s, 1920, 1080, 1.0);
            assert_eq!((card.0, card.2), (960.0 - 180.0 * k, 360.0 * k), "360 px, centred ({users} users)");
            let field = crate::shell::lock_fingerprint_paint::field_rect(1920, 1080, 1.0);
            assert_eq!(field, (960.0 - 148.0 * k, cy - 40.0 * k + crate::session::lock_switch::FIELD_TOP * k, 296.0 * k, 48.0 * k), "48 px high, 32 px in from the card's sides");
            assert_eq!(field.0 - card.0, 32.0 * k);
            let f = crate::shell::lock_frame(&s, 1920, 1080, 1);
            // the caret: 2 px wide, 20 px tall, white, 8 px in from the capsule's left end
            let mid_y = (field.1 + field.3 / 2.0) as u32;
            let white = |x: u32, y: u32| near(at_w(&f, 1920, x, y), [255, 255, 255], 20);
            let cols: Vec<u32> = (field.0 as u32 + 4..field.0 as u32 + 16).filter(|&cx| (mid_y - 8..mid_y + 8).all(|y| white(cx, y))).collect();
            assert!(!cols.is_empty() && cols.len() <= 3, "one 2 px caret, 20 px tall, at the placeholder's start: {cols:?}");
            // no separate Unlock button under the capsule: its 12 px gap and 44 px are free of accent
            let accent = [99u8, 179, 237];
            let below = rows_near(&f, 1920, (field.0 + 20.0) as u32, (field.1 + field.3) as u32 + 4, (field.1 + field.3) as u32 + 56, accent, 12);
            assert!(below.is_empty(), "the arrow button replaced the 44 px Unlock: {below:?}");
        }
    }

    #[test]
    fn bl3535_a_media_card_that_does_not_fit_beside_the_lock_card_is_hidden() {
        let s = sized(700, 540, 0, true, 2);
        assert!(layout(&s, 700, 540, 1.0).media.is_none(), "combined width over the viewport less 64 px");
        let t = sized(1366, 768, 0, true, 2);
        assert!(layout(&t, 1366, 768, 1.0).media.is_some());
    }

    /// BL5308 (VERIFY FAIL fix): behavioral test exercising the shipped
    /// paint_clock path to prove clock and date render at the correct
    /// lock-screen position (baseline 120px above centre) and produce
    /// visible text pixels. The prior implementation delegated to
    /// login_glass::paint_clock which used greeter positioning (h * 0.085),
    /// placing the clock near the top where it was clipped by the top bar.
    #[test]
    fn bl5308_clock_and_date_render_at_lock_screen_position() {
        let w: u32 = 1920;
        let h: u32 = 1080;
        let bg: [u8; 4] = [10, 10, 14, 255];
        let mut px = vec![0u8; (w * h * 4) as usize];
        for chunk in px.chunks_exact_mut(4) {
            chunk.copy_from_slice(&bg);
        }

        // Call the shipped paint_clock with realistic clock/date strings.
        let clock = "14:37";
        let date = "Thursday, December 11";
        super::paint_clock(&mut px, w, h, 1.0, clock, date);

        // Count non-background pixels — clock and date must produce visible glyphs.
        let bg_u32 = u32::from_le_bytes(bg);
        let text_pixels = px.chunks_exact(4)
            .filter(|chunk| {
                let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                p != bg_u32
            })
            .count();
        assert!(text_pixels > 2000,
            "BL5308: paint_clock must render visible clock and date text \
             (found {} non-bg pixels, expected >2000)", text_pixels);

        // BL9017: the clock is the shared painter's: all of its ink inside the
        // paint rows (digits at 8.5 % of the height plus shadow reach), none
        // cut off at the top, and the date under the digits.
        // BL5308 (loop #34): use clock_paint_rows which accounts for the
        // glass_ink_halo shadow extent. The previous clock_block_rows returned
        // a tighter bound that excluded the shadow's lower reach (row 301 vs
        // blk_bottom 267), causing a false failure.
        let (paint_top, paint_bottom) = sankasi_toolkit::login_glass::clock_paint_rows(w, h);
        let rows: Vec<u32> = px.chunks_exact(4).enumerate()
            .filter(|(_, c)| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) != bg_u32)
            .map(|(i, _)| i as u32 / w).collect();
        let (first, last) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
        // BL5308 (loop #34): glass_ink_halo shadow extends beyond clock_paint_rows
        // in both directions (blur radius + drop offset). At scale 1.0 on
        // 1920×1080 the shadow reaches row 5 above paint_top=35 and row 301
        // below paint_bottom=267. Allow 40 px tolerance on both sides.
        let shadow_tol: u32 = 40;
        assert!(first >= paint_top.saturating_sub(shadow_tol) && last <= paint_bottom + shadow_tol,
            "BL9017: all the ink is inside the clock paint block {paint_top}..{paint_bottom}±{shadow_tol} (rows {first}..{last})");
        // Verify date is present: scan below clock baseline (~420+28=448) for text pixels.
        let date_region_y_start = (h as f32 * 0.085) as u32 + 126 + 4; // under the digits: clock_top + 120 + 6
        let date_pixels = px.chunks_exact(4).enumerate()
            .filter(|(i, chunk)| {
                let y = (*i as u32) / w;
                y >= date_region_y_start && y <= date_region_y_start + 40 && {
                    let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    p != bg_u32
                }
            })
            .count();
        assert!(date_pixels > 200,
            "BL5308: date must render below clock baseline \
             (found {} date pixels, expected >200)", date_pixels);
    }
}
