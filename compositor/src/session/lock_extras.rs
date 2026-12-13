//! BL2622 BL2623 BL2624 BL2625: the non-visual rules of the lock screen's extras. What is drawn (the card, the row, the indicator, the
//! popover) waits for the design team's spec; these are the decisions the drawing will read, each tested on its own: how many notifications show
//! and which are redacted and how one is dismissed (BL2622), when the media row shows (BL2623), when the battery mark shows and which
//! one (BL2624), and where the user popover sits (BL2625).

use super::battery_notify::BatteryInfo;
use super::lock_notices::{LockNotice, LockPolicy};
use std::time::Duration;

/// BL2622: at most this many notification summaries show on the lock screen.
pub const MAX_LOCK_NOTICES: usize = 5;

/// What the lock screen shows of one notification: its content, or only that there is one (the app icon and "Notification").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeView {
    Content { app: String, summary: String, body: String, time: u64 },
    Redacted { app: String, time: u64 },
}

/// BL2622: the notifications to show: none under `HideAll`; otherwise the first [`MAX_LOCK_NOTICES`], a sensitive one (or every one
/// under `HideContent`, the privacy default) reduced to its app and the word "Notification".
pub fn notice_views(policy: LockPolicy, notices: &[LockNotice]) -> Vec<NoticeView> {
    if policy == LockPolicy::HideAll {
        return Vec::new();
    }
    notices
        .iter()
        .take(MAX_LOCK_NOTICES)
        .map(|n| {
            if policy == LockPolicy::HideContent || n.sensitive {
                NoticeView::Redacted { app: n.app.clone(), time: n.time }
            } else {
                NoticeView::Content { app: n.app.clone(), summary: n.summary.clone(), body: n.body.clone(), time: n.time }
            }
        })
        .collect()
}

/// BL3506: the words a redacted notification shows on the lock screen when
/// privacy is on or the notification is sensitive. Only the app icon and this
/// generic label are displayed; no summary, body, or sender information leaks.
pub const REDACTED_LABEL: &str = "New notification";

/// BL2622: the notification body cut to two lines: `lines` are the body's wrapped lines; more than two end the second with an ellipsis.
pub fn two_lines(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = lines.iter().take(2).cloned().collect();
    if lines.len() > 2 {
        if let Some(last) = out.last_mut() {
            let t = last.trim_end().trim_end_matches('\u{2026}').to_string();
            *last = format!("{t}\u{2026}");
        }
    }
    out
}

/// BL2622: the Delete key (or a swipe to the right) dismisses notification `i` from the lock screen's list; returns whether it did. The
/// notification stays in the notification centre: only the lock view drops it.
pub fn dismiss(notices: &mut Vec<LockNotice>, i: usize) -> bool {
    if i < notices.len() {
        notices.remove(i);
        true
    } else {
        false
    }
}

/// BL2622: how long a dismissed notification slides out.
pub const DISMISS_SLIDE_MS: u64 = 180;

/// BL3463: a notification that arrives while the screen is locked enters over the `slow` token, 360 ms (look-and-feel.md section 9).
pub const NOTICE_ENTER_MS: u64 = 360;

/// BL2623: the media controls show while a player is active and the screen has been locked for at most this long.
pub const MEDIA_CONTROLS_MAX_LOCKED: Duration = Duration::from_secs(5 * 60);

/// BL2623: whether the media row shows.
pub fn media_controls_visible(player_active: bool, locked_for: Duration) -> bool {
    player_active && locked_for <= MEDIA_CONTROLS_MAX_LOCKED
}

/// What a player's play/pause button shows and does: the icon is the action it will take, and it changes at once on a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayPause {
    ShowsPause,
    ShowsPlay,
}

impl PlayPause {
    pub fn for_playing(playing: bool) -> PlayPause {
        if playing { PlayPause::ShowsPause } else { PlayPause::ShowsPlay }
    }
    /// The state after a click (the player's own answer follows and replaces it).
    pub fn toggled(self) -> PlayPause {
        match self {
            PlayPause::ShowsPause => PlayPause::ShowsPlay,
            PlayPause::ShowsPlay => PlayPause::ShowsPause,
        }
    }
}

/// BL2624: what the lock screen's power mark is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerMark {
    /// the battery outline filled to `percent`, with the percentage beside it
    Battery { percent: u8, charging: bool },
    /// the plug that replaces the battery on AC at 95 % and over
    Plug,
}

/// BL2624: the mark to show, if any: only with a battery, and then when it is under 30 % or charging; on AC at 95 % or more the plug.
pub fn power_mark(info: &BatteryInfo) -> Option<PowerMark> {
    if !info.present {
        return None;
    }
    if info.on_ac && info.percent >= 95 {
        return Some(PowerMark::Plug);
    }
    (info.percent < 30 || info.charging).then_some(PowerMark::Battery { percent: info.percent, charging: info.charging })
}

/// BL2624: how many of the outline's `width` px the fill covers at `percent` (the outline's interior).
pub fn battery_fill_px(width: u32, percent: u8) -> u32 {
    (width as f32 * percent.min(100) as f32 / 100.0).round() as u32
}

/// BL2625: the user popover's avatar circle and gap, and the place of the popover above the Switch User button.
pub const POPOVER_AVATAR: f32 = 64.0;
pub const POPOVER_GAP: f32 = 12.0;

/// BL2625: the popover of `users` avatars in one row, centred over the button (`bx`, `by`, `bw`) and its bottom edge `gap` above the button's
/// top, clamped inside the screen (`sw` wide). Returns (x, y, w, h) in the units given.
pub fn user_popover_rect(users: usize, pad: f32, gap_above: f32, bx: f32, by: f32, bw: f32, sw: f32) -> (f32, f32, f32, f32) {
    let n = users.max(1) as f32;
    let w = n * POPOVER_AVATAR + (n - 1.0) * POPOVER_GAP + 2.0 * pad;
    let h = POPOVER_AVATAR + 2.0 * pad;
    let x = (bx + bw / 2.0 - w / 2.0).clamp(0.0, (sw - w).max(0.0));
    (x, by - gap_above - h, w, h)
}


// ---- BL2622: the dismiss slide-out and the swipe (docs/design/lock-screen.md 3.3, 3.4) ----------------------------------------------

/// The standard ease cubic-bezier(0.2, 0.8, 0.2, 1) at time fraction `t`.
pub fn ease_standard(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.2f32, 0.8f32, 0.2f32, 1.0f32);
    let bez = |a: f32, b: f32, u: f32| 3.0 * (1.0 - u).powi(2) * u * a + 3.0 * (1.0 - u) * u * u * b + u.powi(3);
    let t = t.clamp(0.0, 1.0);
    // solve x(u) = t by bisection
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// How far a dismissed card has gone `ms` into its slide-out: (offset as a fraction of its width, opacity). Reduced motion: gone at once.
pub fn dismiss_pose(ms: u64, reduced: bool) -> (f32, f32) {
    if reduced || ms >= DISMISS_SLIDE_MS {
        return (1.0, 0.0);
    }
    let e = ease_standard(ms as f32 / DISMISS_SLIDE_MS as f32);
    (e, 1.0 - e)
}

pub const SWIPE_DISTANCE: f32 = 80.0;
pub const SWIPE_VELOCITY: f32 = 300.0;
pub const SWIPE_RESISTANCE: f32 = 0.4;
pub const SWIPE_CANCEL_MS: u64 = 140;

/// A swipe on a notification card: starts at a press, follows the pointer, ends at the release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swipe {
    pub index: usize,
    x0: f32,
    last_x: f32,
    last_t_ms: f32,
    first_t_ms: f32,
    pub dx: f32,
    /// px per second over the last move
    pub velocity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeEnd {
    /// released past the distance, or flicked fast enough to the right: the card slides out
    Dismiss,
    /// released short: the card returns to its place in 140 ms
    Cancel,
}

impl Swipe {
    pub fn begin(index: usize, x: f32, t_ms: f32) -> Swipe {
        Swipe { index, x0: x, last_x: x, last_t_ms: t_ms, first_t_ms: t_ms, dx: 0.0, velocity: 0.0 }
    }
    /// The pointer moved to `x` at `t_ms`. Only rightward movement counts: a left swipe does nothing.
    pub fn moved(&mut self, x: f32, t_ms: f32) {
        self.dx = (x - self.x0).max(0.0);
        let dt = (t_ms - self.last_t_ms).max(1.0) / 1000.0;
        self.velocity = (x - self.last_x) / dt;
        self.last_x = x;
        self.last_t_ms = t_ms;
    }
    /// The card's drawn offset: linear up to the threshold, then at 0.4 of the pointer's travel (rubber-band, no spring).
    pub fn offset(&self) -> f32 {
        if self.dx <= SWIPE_DISTANCE { self.dx } else { SWIPE_DISTANCE + (self.dx - SWIPE_DISTANCE) * SWIPE_RESISTANCE }
    }
    /// The release.
    pub fn end(&self) -> SwipeEnd {
        if self.dx >= SWIPE_DISTANCE || (self.dx > 0.0 && self.velocity >= SWIPE_VELOCITY) {
            SwipeEnd::Dismiss
        } else {
            SwipeEnd::Cancel
        }
    }
}


thread_local! {
    static NOW: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// The clock the lock screen's motions read: the real one, except in a test that froze it (a frame takes longer than a 140 ms motion).
pub fn now() -> std::time::Instant {
    NOW.with(|c| c.get()).unwrap_or_else(std::time::Instant::now)
}

/// Monotonic milliseconds for swipe velocity tracking. Uses a fixed epoch
/// (process start) so deltas between consecutive calls are stable.
pub fn lock_now_ms() -> f32 {
    use std::sync::OnceLock;
    static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
    let epoch = EPOCH.get_or_init(std::time::Instant::now);
    now().duration_since(*epoch).as_secs_f32() * 1000.0
}

/// A test freezes `now()` at this moment on its thread.
#[cfg(test)]
pub fn freeze_now() {
    NOW.with(|c| c.set(Some(std::time::Instant::now())));
}

// ---- BL2703: the lock screen's small motions (docs/design/lock-screen.md 3.2, 3.4, 4.4) ---------------------------------------------

/// The media buttons' hover overlay fades in and out over this long (ease-out).
pub const HOVER_FADE_MS: u64 = 120;
/// A card's entry slide-up and fade, a released short swipe's return, and the stack's gap collapse after a dismissal.
pub const CARD_MOTION_MS: u64 = 140;

/// Ease-out: fast at first, settling (1 - (1 - t)^3).
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// 0..1 progress of a motion `ms` long that began `elapsed_ms` ago, eased as `ease_standard`; `reduced` motion is already finished.
pub fn progress(elapsed_ms: u64, ms: u64, reduced: bool) -> f32 {
    if reduced { 1.0 } else { ease_standard(elapsed_ms as f32 / ms as f32) }
}

/// A 0..1 level that eases toward its target over [`HOVER_FADE_MS`] (a hover overlay): changing the target starts from where it is now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fade {
    target: bool,
    from: f32,
    since: Option<std::time::Instant>,
}

impl Fade {
    pub fn level(&self, now: std::time::Instant, reduced: bool) -> f32 {
        let to = if self.target { 1.0 } else { 0.0 };
        match self.since {
            Some(t) if !reduced => {
                let e = ease_out(now.duration_since(t).as_millis() as f32 / HOVER_FADE_MS as f32);
                self.from + (to - self.from) * e
            }
            _ => to,
        }
    }
    pub fn set(&mut self, target: bool, now: std::time::Instant, reduced: bool) {
        if self.target != target {
            self.from = self.level(now, reduced);
            self.target = target;
            self.since = Some(now);
        }
    }
    pub fn active(&self, now: std::time::Instant) -> bool {
        self.since.is_some_and(|t| now.duration_since(t).as_millis() < HOVER_FADE_MS as u128)
    }
    /// A test: the fade `ago` into a move to `target` from `from`.
    #[cfg(test)]
    pub fn at(target: bool, from: f32, ago: std::time::Duration) -> Fade {
        Fade { target, from, since: now().checked_sub(ago) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(app: &str, s: &str) -> LockNotice {
        LockNotice { app: app.into(), summary: s.into(), body: "body".into(), sensitive: app == "Bank", time: 0 }
    }

    #[test]
    fn bl2622_seven_notifications_show_five_and_sensitive_ones_are_redacted() {
        let list: Vec<LockNotice> = (0..7).map(|i| n(if i % 2 == 0 { "Bank" } else { "Chat" }, &format!("m{i}"))).collect();
        let v = notice_views(LockPolicy::Show, &list);
        assert_eq!(v.len(), 5, "only 5 are visible");
        assert!(matches!(&v[0], NoticeView::Redacted { app, .. } if app == "Bank"), "the sensitive one is redacted: {v:?}");
        assert!(matches!(&v[1], NoticeView::Content { summary, .. } if summary == "m1"));
        let all = notice_views(LockPolicy::HideContent, &list);
        assert!(all.iter().all(|x| matches!(x, NoticeView::Redacted { .. })), "the privacy default redacts every one");
        assert!(notice_views(LockPolicy::HideAll, &list).is_empty());
    }

    #[test]
    fn bl2622_a_body_is_cut_to_two_lines_and_delete_dismisses_one_notification() {
        let lines: Vec<String> = ["one", "two", "three"].iter().map(|s| s.to_string()).collect();
        assert_eq!(two_lines(&lines), vec!["one".to_string(), "two\u{2026}".to_string()]);
        assert_eq!(two_lines(&lines[..2]), vec!["one".to_string(), "two".to_string()]);
        let mut list = vec![n("A", "1"), n("B", "2"), n("C", "3")];
        assert!(dismiss(&mut list, 1));
        assert_eq!(list.iter().map(|x| x.app.as_str()).collect::<Vec<_>>(), ["A", "C"]);
        assert!(!dismiss(&mut list, 5));
        assert_eq!(DISMISS_SLIDE_MS, 180);
    }

    #[test]
    fn bl2623_the_media_row_shows_with_a_player_for_five_minutes_and_the_icon_swaps_at_once() {
        assert!(media_controls_visible(true, Duration::from_secs(10)));
        assert!(media_controls_visible(true, Duration::from_secs(300)));
        assert!(!media_controls_visible(true, Duration::from_secs(6 * 60)), "after 6 minutes the controls are gone");
        assert!(!media_controls_visible(false, Duration::from_secs(1)), "no player, no controls");
        let playing = PlayPause::for_playing(true);
        assert_eq!(playing, PlayPause::ShowsPause);
        assert_eq!(playing.toggled(), PlayPause::ShowsPlay);
        assert_eq!(PlayPause::for_playing(false).toggled(), PlayPause::ShowsPause);
    }

    #[test]
    fn bl2624_the_power_mark_shows_under_30_percent_or_charging_and_a_plug_on_ac_at_95() {
        let b = |present, percent, charging, on_ac| BatteryInfo { present, percent, charging, on_ac };
        assert_eq!(power_mark(&b(true, 25, false, false)), Some(PowerMark::Battery { percent: 25, charging: false }));
        assert_eq!(power_mark(&b(true, 60, false, false)), None, "above 30 % and not charging: nothing");
        assert_eq!(power_mark(&b(true, 60, true, true)), Some(PowerMark::Battery { percent: 60, charging: true }));
        assert_eq!(power_mark(&b(true, 96, false, true)), Some(PowerMark::Plug), "AC at 96 %: the plug");
        assert_eq!(power_mark(&b(true, 96, true, true)), Some(PowerMark::Plug));
        assert_eq!(power_mark(&b(false, 0, false, false)), None, "a desktop has none");
        assert_eq!(battery_fill_px(24, 25), 6);
        assert_eq!(battery_fill_px(24, 100), 24);
    }

    #[test]
    fn bl2625_the_user_popover_sits_centred_above_the_button_inside_the_screen() {
        let (x, y, w, h) = user_popover_rect(3, 12.0, 8.0, 880.0, 600.0, 160.0, 1920.0);
        assert_eq!(w, 3.0 * 64.0 + 2.0 * 12.0 + 24.0);
        assert_eq!(h, 64.0 + 24.0);
        assert_eq!(x + w / 2.0, 880.0 + 80.0, "centred over the button");
        assert_eq!(y + h, 600.0 - 8.0, "its bottom edge is above the button");
        let (x, ..) = user_popover_rect(8, 12.0, 8.0, 10.0, 600.0, 160.0, 1920.0);
        assert_eq!(x, 0.0, "clamped to the screen's left edge");
    }

    #[test]
    fn bl2622_the_slide_out_is_180_ms_with_the_standard_ease_and_the_swipe_has_its_thresholds() {
        let (x0, a0) = dismiss_pose(0, false);
        assert!(x0.abs() < 1e-3 && (a0 - 1.0).abs() < 1e-3, "starts in place, opaque");
        let (x, a) = dismiss_pose(90, false);
        assert!(x > 0.5 && x < 1.0 && (x + a - 1.0).abs() < 1e-5, "half way through: more than half gone ({x}, {a})");
        assert_eq!(dismiss_pose(180, false), (1.0, 0.0));
        assert_eq!(dismiss_pose(10, true), (1.0, 0.0), "reduced motion: removed at once");
        assert!((ease_standard(0.0)).abs() < 1e-3 && (ease_standard(1.0) - 1.0).abs() < 1e-3);
        // 100 px right, slowly: dismiss; 50 px slowly: cancel; 50 px fast: dismiss; left: nothing
        let go = |dx: f32, ms: f32| {
            let mut s = Swipe::begin(0, 200.0, 0.0);
            s.moved(200.0 + dx, ms);
            s
        };
        assert_eq!(go(100.0, 2000.0).end(), SwipeEnd::Dismiss);
        assert_eq!(go(50.0, 2000.0).end(), SwipeEnd::Cancel);
        assert_eq!(go(50.0, 100.0).end(), SwipeEnd::Dismiss, "500 px/s flick");
        assert_eq!(go(-120.0, 100.0).end(), SwipeEnd::Cancel, "a left swipe does nothing");
        // rubber band: past 80 px the card follows at 0.4
        assert_eq!(go(60.0, 2000.0).offset(), 60.0);
        assert!((go(180.0, 2000.0).offset() - (80.0 + 40.0)).abs() < 1e-3);
    }

    #[test]
    fn bl2703_a_fade_eases_over_120_ms_and_turning_around_starts_from_where_it_is_and_reduced_motion_is_instant() {
        let t0 = std::time::Instant::now();
        let mut f = Fade::default();
        assert_eq!(f.level(t0, false), 0.0);
        f.set(true, t0, false);
        let mid = f.level(t0 + std::time::Duration::from_millis(60), false);
        assert!(mid > 0.5 && mid < 1.0, "ease-out: past half way at half the time ({mid})");
        assert!((f.level(t0 + std::time::Duration::from_millis(130), false) - 1.0).abs() < 1e-3);
        assert!(f.active(t0 + std::time::Duration::from_millis(100)) && !f.active(t0 + std::time::Duration::from_millis(130)));
        // leaving half way down starts from the level it had
        let t1 = t0 + std::time::Duration::from_millis(60);
        f.set(false, t1, false);
        assert!((f.level(t1, false) - mid).abs() < 1e-3);
        assert!(f.level(t1 + std::time::Duration::from_millis(30), false) < mid);
        let mut r = Fade::default();
        r.set(true, t0, true);
        assert_eq!(r.level(t0, true), 1.0, "reduced: at once");
        assert_eq!(progress(10, CARD_MOTION_MS, true), 1.0);
        assert!(progress(70, CARD_MOTION_MS, false) > 0.5 && progress(200, CARD_MOTION_MS, false) > 0.999);
    }
}

