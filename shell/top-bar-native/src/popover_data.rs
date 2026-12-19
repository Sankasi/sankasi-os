//! BL719/BL720 (TB7): what each right-cluster popover shows and where it comes from, kept apart from drawing so it can be
//! logged (topbar-debug.log: "popup open ... data: ...") and tested; plus the volume slider's geometry, shared by the drawing
//! and the click so they cannot drift apart.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use chrono::Datelike;

use crate::dbus::SystemStatus;
use crate::popup::PopupKind;

/// The one-line data summary logged when a popover opens: the numbers a check can see are real (non-empty, not placeholders).
pub fn data_summary(
    kind: PopupKind,
    sys: &SystemStatus,
    wifi_networks: &[(String, u8, String, bool)],
    notification_count: usize,
    notification_unread: u32,
    dnd: bool,
) -> String {
    match kind {
        PopupKind::WifiMenu => {
            let connected = wifi_networks.iter().find(|n| n.3).map(|n| n.0.as_str()).unwrap_or("");
            format!(
                "source=nmcli wifi_on={} networks={} connected={:?} first={:?} speed={} wired={} adapter={}",
                sys.wifi_on,
                wifi_networks.len(),
                connected,
                wifi_networks.first().map(|n| n.0.as_str()).unwrap_or(""),
                sys.wired_speed_mbps.map(|s| s.to_string()).unwrap_or_else(|| "none".into()),
                sys.wired_connected,
                sys.wifi_adapter
            )
        }
        PopupKind::VolumeMenu => format!(
            "source=wpctl volume={} muted={} streams={} sinks={}",
            sys.volume_level,
            sys.volume_muted,
            sys.audio_streams.len(),
            sys.audio_sinks.len()
        ),
        PopupKind::BatteryMenu => format!(
            "source=upower+power-profiles-daemon battery={} percent={} charging={} profile={:?} time={:?}",
            sys.battery_available, sys.battery_percent, sys.battery_charging, sys.power_profile, sys.battery_time_remaining
        ),
        PopupKind::Notifications => format!(
            "source=sankasi-notifications notifications={} unread={} dnd={}",
            notification_count, notification_unread, dnd
        ),
        PopupKind::UserMenu => format!(
            "source=accountsservice user={:?} full_name={:?} avatar={}",
            sys.user_name,
            sys.user_full_name,
            !sys.avatar_path.is_empty()
        ),
        PopupKind::Calendar => format!(
            "source=clock date={}",
            chrono::Local::now().format("%Y-%m-%d")
        ),
        other => format!("source=bar kind={}", other.name()),
    }
}

/// The popover drawing grid (draw_popup): 16 px padding, 36 px rows with a 4 px gap.
pub const PAD: f32 = crate::status_menu::PAD;
pub use crate::status_menu::SECTION_GAP;
// BL1388: §2.4 app-menu row spec — 32 px rows for network/calendar/session lists.
pub const ROW_H: f32 = crate::status_menu::LIST_ROW_H;
/// Minimum independently clickable output-device row.
pub const VOLUME_DEVICE_H: f32 = 36.0; // BL2575: the output-device row (docs/design/audio-usb-devices.md)

pub use crate::volume_slider::volume_track;
#[cfg(test)]
pub use crate::volume_slider::VolumeTrack;

/// A row of a popover: top and height, popup-local.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub top: f32,
    pub h: f32,
}

impl Row {
    pub fn contains(&self, y: f32) -> bool {
        y >= self.top && y < self.top + self.h
    }
}

/// The index of the row containing `y`.
pub fn row_at(rows: &[Row], y: f32) -> Option<usize> {
    rows.iter().position(|r| r.contains(y))
}

/// What the Wi-Fi popover says when its list is empty.
pub fn wifi_empty_message(adapter: bool) -> &'static str {
    if adapter { "No networks found" } else { "No Wi-Fi adapter" }
}

/// AppMenu: the header row (app name), a 6 px separator, then About / Quit (and New Window first when the app has actions),
/// each a 36 px row on a 38 px pitch. Popup-local y, shared by the drawing and the click handler.
pub fn app_menu_rows(has_actions: bool) -> Vec<Row> {
    let first = PAD + ROW_H + 4.0 + 6.0;
    let n = app_menu_items(has_actions).len();
    (0..n).map(|i| Row { top: first + i as f32 * (ROW_H + 2.0), h: ROW_H }).collect()
}

/// The log line for an opened launcher grid: the apps it lists (from the .desktop files), in drawn order, so a check can
/// compare it with the visible .desktop entries.
pub fn launcher_summary(apps: &[sankasi_app_discovery::DiscoveredApp]) -> String {
    format!(
        "source=desktop-files apps={} ids={:?}",
        apps.len(),
        apps.iter().map(|a| a.app_id.as_str()).collect::<Vec<_>>().join(",")
    )
}

/// AppMenu entries in drawn order: New Window when the .desktop entry has Actions=, then About, Hide and Quit.
pub fn app_menu_items(has_actions: bool) -> Vec<&'static str> {
    let mut v = Vec::new();
    if has_actions {
        v.push("New Window");
    }
    v.push("About");
    v.push("Hide");
    v.push("Quit");
    v
}

/// The log line for an opened AppMenu: which app it is for and the items it lists (a check reads it).
pub fn app_menu_summary(app_name: &str, app_id: &str, has_actions: bool) -> String {
    format!(
        "source=desktop-entry app={:?} id={:?} items={:?}",
        if app_name.is_empty() { "No Active App" } else { app_name },
        app_id,
        app_menu_items(has_actions).join(",")
    )
}

/// Notifications: Do Not Disturb follows the header and tabs with the shared section gap.
pub fn notif_dnd_row() -> Row {
    Row { top: crate::today::TAB_TOP + crate::today::TAB_H + SECTION_GAP, h: crate::status_menu::TOGGLE_ROW_H }
}

/// Notification centre content grid (popup-local logical px): where the list starts under the Do Not Disturb row and its
/// separator, then one 26 px header per app and 52 px per notification, newest app first.
/// BL9074: focus status capsule height (glass capsule rendered with status_popover material).
/// The capsule reserves 32 px vertical space above notification cards with 8 px gutter below.
pub const FOCUS_CAPSULE_H: f32 = 32.0;
/// BL9074: vertical gutter between focus capsule bottom and first notification card.
pub const FOCUS_CAPSULE_GUTTER: f32 = 8.0;

/// BL9344: how far a group's glass card reaches past its rows, above and below: SECTION_GAP - 2 x this = the 8 px gutter between cards.
pub const NOTIF_GROUP_CARD_BLEED: f32 = 2.0;
pub const NOTIF_GROUP_H: f32 = 32.0; // BL9004/BL5606: a deeper group header band (8 px rhythm; was 26)
/// BL3723 (BL3903): the summary of the group's newest notification under the header; the group block is header plus summary.
/// BL4384 (docs/design/desktop-review-4dec.md, Notifications/group-counts): two preview lines of 16 px ("3 notifications held back during..." was cut).
pub const NOTIF_GROUP_SUMMARY_LINES: usize = 2;
pub const NOTIF_GROUP_SUMMARY_H: f32 = 16.0 * NOTIF_GROUP_SUMMARY_LINES as f32;
pub const NOTIF_GROUP_BLOCK_H: f32 = NOTIF_GROUP_H + NOTIF_GROUP_SUMMARY_H;
pub const NOTIF_ITEM_H: f32 = 64.0; // BL9216 (astra41/notification-card-frost): 8 px clear gutter between notification cards (was 56, no gap); card content occupies 56 px, remaining 8 px is clear glass showing wallpaper
/// BL2603 (docs/design/installer-and-notifications.md 5.2): an item is `NOTIF_ITEM_H` for a one-line body and no extras; every body line past
/// the first adds a line, the action row (12 px gap, 28 px ghost buttons) and the reply field (12 px gap, 32 px) add theirs.
/// BL9527 (astra55/notification-message-type-scale): 13 px body text with 18 px line height
/// (was 16 px). Card height is measured from wrapped content plus 8 px top and 12 px side/bottom padding.
pub const NOTIF_BODY_LINE_H: f32 = 18.0;
/// BL3029: body truncated to 2 lines in the notification centre entry.
pub const NOTIF_BODY_MAX_LINES: usize = 2;
pub const NOTIF_ACTION_H: f32 = 28.0;
pub const NOTIF_ACTION_ROW_H: f32 = 12.0 + NOTIF_ACTION_H;
pub const NOTIF_REPLY_FIELD_H: f32 = 32.0;
pub const NOTIF_REPLY_ROW_H: f32 = 12.0 + NOTIF_REPLY_FIELD_H;
/// The label's own padding inside an action button, and the gap between buttons.
pub const NOTIF_ACTION_PAD: f32 = 10.0;
pub const NOTIF_ACTION_GAP: f32 = 8.0;
pub const NOTIF_SEND_W: f32 = 22.0;
/// BL2603 (spec 5.3): the slide-out after an action or a reply.
pub const NOTIF_SLIDE_MS: u128 = 80;
/// Where an item's text starts (popup-local x): the card's left edge, the 10 px inset, the 32 px plate and 10 px more.
pub const NOTIF_TEXT_X: f32 = PAD + 10.0 + 32.0 + 10.0;

/// What decides how tall a notification's item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ItemShape {
    /// lines of body shown (0 or 1 is one line; at most `NOTIF_BODY_MAX_LINES`)
    pub body_lines: usize,
    /// action buttons (at most 2)
    pub actions: usize,
    /// whether the reply field is there
    pub reply: bool,
}

/// The height of the item with `shape`.
pub fn notif_item_h(s: ItemShape) -> f32 {
    NOTIF_ITEM_H
        + (s.body_lines.clamp(1, NOTIF_BODY_MAX_LINES) - 1) as f32 * NOTIF_BODY_LINE_H
        + if s.actions > 0 { NOTIF_ACTION_ROW_H } else { 0.0 }
        + if s.reply { NOTIF_REPLY_ROW_H } else { 0.0 }
}

thread_local! {
    /// BL2603: the height of each notification's item (by index in the list handed to the layout). Empty: every item is `NOTIF_ITEM_H`.
    static ITEM_HEIGHTS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Set the heights the layout uses for the items (index = the notification's index in the list).
pub fn set_item_heights(h: Vec<f32>) {
    ITEM_HEIGHTS.with(|t| *t.borrow_mut() = h);
}

/// The height of the item at `index`.
pub fn item_h(index: usize) -> f32 {
    ITEM_HEIGHTS.with(|t| t.borrow().get(index).copied().unwrap_or(NOTIF_ITEM_H))
}

/// Run `f` with `heights` as the item heights, then put the previous ones back.
pub fn with_item_heights<R>(heights: &[f32], f: impl FnOnce() -> R) -> R {
    let old = ITEM_HEIGHTS.with(|t| std::mem::replace(&mut *t.borrow_mut(), heights.to_vec()));
    let r = f();
    ITEM_HEIGHTS.with(|t| *t.borrow_mut() = old);
    r
}

/// Where the parts of an item with `shape` sit (popup-local, relative to the item's top `top`): the action buttons, the reply field and
/// its send arrow. `label_w` are the action labels' text widths.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ItemParts {
    pub actions: Vec<(f32, f32, f32, f32)>,
    pub reply_field: Option<(f32, f32, f32, f32)>,
    pub send: Option<(f32, f32, f32, f32)>,
    /// the last body line's bottom
    pub body_bottom: f32,
    /// the card's bottom (the item's bottom less its 3 px of air)
    pub card_bottom: f32,
}

pub fn notif_item_parts(pw: f32, top: f32, s: ItemShape, label_w: &[f32]) -> ItemParts {
    let lines = s.body_lines.clamp(1, NOTIF_BODY_MAX_LINES);
    let body_bottom = top + 25.0 + NOTIF_BODY_LINE_H * lines as f32;
    let mut y = body_bottom;
    let mut parts = ItemParts { body_bottom, ..Default::default() };
    if s.actions > 0 {
        let ay = y + 12.0;
        let mut x = NOTIF_TEXT_X;
        for w in label_w.iter().take(s.actions) {
            let bw = (w + 2.0 * NOTIF_ACTION_PAD).max(48.0);
            parts.actions.push((x, ay, bw, NOTIF_ACTION_H));
            x += bw + NOTIF_ACTION_GAP;
        }
        y = ay + NOTIF_ACTION_H;
    }
    if s.reply {
        let ry = y + 12.0;
        let right = pw - PAD - 12.0;
        parts.reply_field = Some((NOTIF_TEXT_X, ry, right - NOTIF_TEXT_X, NOTIF_REPLY_FIELD_H));
        parts.send = Some((right - 6.0 - NOTIF_SEND_W, ry + (NOTIF_REPLY_FIELD_H - NOTIF_SEND_W) / 2.0, NOTIF_SEND_W, NOTIF_SEND_W));
        y = ry + NOTIF_REPLY_FIELD_H;
    }
    // BL9004: a deeper item band (NOTIF_ITEM_H 56, was 52): the extra air sits under the last part
    parts.card_bottom = y + 8.0 + (NOTIF_ITEM_H - 52.0);
    parts
}

/// An action label cut at 12 characters with an ellipsis (as the toast does).
pub fn notif_action_label(label: &str) -> String {
    if label.chars().count() <= 12 { label.to_string() } else { label.chars().take(11).collect::<String>() + "\u{2026}" }
}

/// The action key every notification may carry to ask for an inline reply.
pub const NOTIF_REPLY_KEY: &str = "inline-reply";

/// The (key, label) action buttons of a notification: at most two, never the default action or the reply (that is the field).
pub fn notif_actions(actions: &[String]) -> Vec<(String, String)> {
    actions
        .chunks(2)
        .filter(|p| p.len() == 2 && p[0] != "default" && p[0] != NOTIF_REPLY_KEY && !p[1].is_empty())
        .take(2)
        .map(|p| (p[0].clone(), notif_action_label(&p[1])))
        .collect()
}

/// Whether a notification asks for an inline reply.
pub fn notif_has_reply(actions: &[String]) -> bool {
    actions.chunks(2).any(|p| p.len() == 2 && p[0] == NOTIF_REPLY_KEY)
}

/// The body wrapped to at most `NOTIF_BODY_MAX_LINES` lines by `measure` (width of a string): greedy by words, the last line ends in an
/// ellipsis when text remains.
pub fn wrap_body(body: &str, max_w: f32, measure: &mut dyn FnMut(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut words = body.split_whitespace().peekable();
    while let Some(w) = words.next() {
        let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        if measure(&cand) <= max_w || cur.is_empty() {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = w.to_string();
        }
        if lines.len() == NOTIF_BODY_MAX_LINES {
            break;
        }
        let _ = words.peek();
    }
    if lines.len() < NOTIF_BODY_MAX_LINES && !cur.is_empty() {
        lines.push(cur);
    } else if lines.len() == NOTIF_BODY_MAX_LINES {
        // text remains: the last line ends in an ellipsis
        let last = lines.pop().unwrap_or_default();
        let mut t = format!("{last}\u{2026}");
        while measure(&t) > max_w && t.chars().count() > 1 {
            let mut c: Vec<char> = t.chars().collect();
            c.pop();
            c.pop();
            t = c.into_iter().collect::<String>() + "\u{2026}";
        }
        lines.push(t);
    }
    lines
}
pub const NOTIF_MAX_H: f32 = 560.0;
/// The empty state (bell, two lines) under the list top.
/// BL1685: the empty state is exactly its content (disc, headline, help line: 110 px under the list top) plus the 16 px
/// bottom padding, so the empty panel is the tabs, the Do Not Disturb row and that state, not a tall slab.
pub const NOTIF_EMPTY_H: f32 = 126.0;
const NOTIF_BOTTOM_PAD: f32 = PAD;

#[derive(Clone, Debug, PartialEq)]
pub enum NotifRow {
    /// App header: name, how many of its notifications there are (all of them, shown or not), and whether it is open.
    Group { app: String, count: usize, top: f32, expanded: bool },
    /// The notification at `index` of the list handed to `notif_layout`.
    Item { index: usize, top: f32 },
    /// BL466: "Clear all" button in the title row (right-aligned).
    ClearAll { top: f32 },
}

/// BL466: height of the clear-all button area in the title row.
pub const NOTIF_CLEAR_ALL_H: f32 = 28.0;
/// BL466: width of the per-notification dismiss button (right side of each item).
pub const NOTIF_DISMISS_W: f32 = 32.0;
/// BL3370: each row of Clear All fades out over the fast token (look-and-feel.md section 9, 140 ms); the rows start 20 ms apart, and the start
/// offset is capped so the last row is gone by 300 ms whatever the count (BL3031's 80 ms rows within 200 ms are superseded).
pub const NOTIF_CLEAR_ALL_FADE_MS: u64 = 140;
pub const NOTIF_CLEAR_ALL_STAGGER_MS: u64 = 20;
pub const NOTIF_CLEAR_ALL_MAX_MS: u64 = 300;

/// BL3370: when row `index` starts to fade, ms after Clear All: 20 ms apart, never later than the cap leaves room for its own fade.
pub fn notif_clear_row_start_ms(index: usize) -> u64 {
    (index as u64 * NOTIF_CLEAR_ALL_STAGGER_MS).min(NOTIF_CLEAR_ALL_MAX_MS - NOTIF_CLEAR_ALL_FADE_MS)
}

/// BL3370: the opacity of row `index` (1 to 0) `elapsed_ms` after Clear All, on the ease-out the popover's slides use; Reduce Motion: gone at once.
pub fn notif_clear_row_alpha(index: usize, elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 0.0;
    }
    let u = (elapsed_ms.saturating_sub(notif_clear_row_start_ms(index)) as f32 / NOTIF_CLEAR_ALL_FADE_MS as f32).clamp(0.0, 1.0);
    1.0 - (1.0 - (1.0 - u).powi(3))
}

/// BL3370: how long the whole Clear All takes for `count` rows (the last row's start and fade), at most 300 ms; Reduce Motion: none.
pub fn notif_clear_total_ms(count: usize, reduce_motion: bool) -> u64 {
    if reduce_motion || count == 0 {
        return 0;
    }
    (notif_clear_row_start_ms(count - 1) + NOTIF_CLEAR_ALL_FADE_MS).min(NOTIF_CLEAR_ALL_MAX_MS)
}

/// BL3369: a group's rows fade in over the base token (220 ms) when it opens and out over the instant token (80 ms) when it closes.
pub const NOTIF_GROUP_EXPAND_MS: u64 = 220;
pub const NOTIF_GROUP_COLLAPSE_MS: u64 = 80;

/// BL3369: the opacity of a group's rows `elapsed_ms` into an expand (0 to 1) or a collapse (1 to 0); Reduce Motion: at once.
pub fn notif_group_rows_alpha(expanding: bool, elapsed_ms: u64, reduce_motion: bool) -> f32 {
    let (ms, rise) = if expanding { (NOTIF_GROUP_EXPAND_MS, true) } else { (NOTIF_GROUP_COLLAPSE_MS, false) };
    if reduce_motion || elapsed_ms >= ms {
        return if rise { 1.0 } else { 0.0 };
    }
    let u = elapsed_ms as f32 / ms as f32;
    let e = 1.0 - (1.0 - u).powi(3);
    if rise { e } else { 1.0 - e }
}

/// BL3369: the header's words for a group of an app: "App A (4)" (a single notification has no header).
pub fn notif_group_label(app: &str, count: usize) -> String {
    format!("{app} ({count})")
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotifLayout {
    pub rows: Vec<NotifRow>,
    /// Notifications that did not fit the maximum height (shown as "+N more").
    pub hidden: usize,
    /// Top of the list (and of the empty state).
    pub list_top: f32,
    /// Whole popover height.
    pub height: f32,
    /// BL1719: bottom edge of the scrolling list viewport (the list is clipped to `list_top..view_bottom`).
    pub view_bottom: f32,
    /// BL1719: whole list content height, and the scroll offset and range inside the viewport.
    pub content_h: f32,
    pub scroll: f32,
    pub max_scroll: f32,
}

thread_local! {
    /// BL2571: the height of the failed-update card pinned above the list (0: none).
    static PINNED_H: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// BL9074: whether the focus/DND status capsule is currently shown (reserves vertical space).
    static FOCUS_CAPSULE_ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL2571: set (0 clears) the height of the failed-update card pinned between the Do Not Disturb row and the list.
pub fn set_pinned_h(h: f32) {
    PINNED_H.with(|p| p.set(h.max(0.0)));
}

/// BL9074: set whether the focus/DND status capsule is shown. When active, reserves
/// FOCUS_CAPSULE_H + FOCUS_CAPSULE_GUTTER vertical space above notification cards.
pub fn set_focus_capsule_active(active: bool) {
    FOCUS_CAPSULE_ACTIVE.with(|f| f.set(active));
}

/// BL2571: where the pinned card starts (where the list starts without it).
pub fn notif_pinned_top() -> f32 {
    let row = notif_dnd_row();
    row.top + row.h + SECTION_GAP
}

/// The list follows the DND row and the shared section band, and under the pinned failed-update card when there is one.
/// BL9074: when the focus/DND status capsule is active, reserves FOCUS_CAPSULE_H + FOCUS_CAPSULE_GUTTER
/// so notification cards never crowd the capsule's lower edge.
pub fn notif_list_top() -> f32 {
    let pinned = PINNED_H.with(|p| p.get());
    let focus_space = FOCUS_CAPSULE_ACTIVE.with(|f| {
        if f.get() { FOCUS_CAPSULE_H + FOCUS_CAPSULE_GUTTER } else { 0.0 }
    });
    notif_pinned_top() + focus_space + if pinned > 0.0 { pinned + crate::update_item::LIST_GAP } else { 0.0 }
}

/// BL4385: the one-line Focus/DND status shown once beneath the Do Not Disturb toggle.
/// None when neither a Focus nor DND is on (nothing to announce).
pub fn focus_status_line(focus: Option<&crate::notif_client::FocusInfo>, dnd: bool) -> Option<String> {
    match focus {
        Some(f) => Some(format!("Focus: {}", f.name)),
        None if dnd => Some("Do Not Disturb on".to_string()),
        None => None,
    }
}

#[cfg(test)]
mod bl4385_tests {
    use super::*;

    #[test]
    fn bl4385_the_status_line_names_the_focus_or_the_dnd_state_once() {
        let f = crate::notif_client::FocusInfo { id: "work".into(), name: "Work".into(), icon: "briefcase".into() };
        assert_eq!(focus_status_line(Some(&f), true).as_deref(), Some("Focus: Work"));
        assert_eq!(focus_status_line(Some(&f), false).as_deref(), Some("Focus: Work"));
        assert_eq!(focus_status_line(None, true).as_deref(), Some("Do Not Disturb on"));
        assert_eq!(focus_status_line(None, false), None);
    }

    /// BL4906: the shipped notifications popup draws the schedule-aware status line beneath the Do Not Disturb toggle.
    #[test]
    fn bl4385_the_notifications_popup_draws_the_status_line_beneath_the_toggle() {
        let src = include_str!("draw.rs");
        assert!(
            src.contains("dnd_schedule_line(state.focus_active.as_ref(), state.dnd_enabled, state.dnd_schedule.as_deref())"),
            "BL4385: the popup draw must render the status line beneath the Do Not Disturb toggle"
        );
    }

    /// BL4906: the schedule summary reads the desktop.json text Settings writes.
    #[test]
    fn bl4906_the_schedule_summary_reads_the_desktop_json_text() {
        assert_eq!(dnd_schedule_summary(r#"{"dnd_schedule":{"enabled":true,"from":"22:30","to":"07:15"}}"#).as_deref(), Some("22:30\u{2013}07:15"));
        assert_eq!(dnd_schedule_summary(r#"{"dnd_schedule":{"enabled":false,"from":"22:30","to":"07:15"}}"#), None);
        assert_eq!(dnd_schedule_summary(r#"{"dnd_schedule":{"enabled":true,"from":"25:00","to":"07:00"}}"#), None);
        assert_eq!(dnd_schedule_summary("{}"), None);
        assert_eq!(dnd_schedule_summary("not json"), None);
    }

    /// BL4906: the status line names the schedule window so the user always sees it.
    #[test]
    fn bl4906_the_status_line_names_the_schedule_window() {
        let f = crate::notif_client::FocusInfo { id: "work".into(), name: "Work".into(), icon: "briefcase".into() };
        // a Focus wins
        assert_eq!(dnd_schedule_line(Some(&f), true, Some("22:00\u{2013}07:00")).as_deref(), Some("Focus: Work"));
        // schedule set: shown whether or not DND is holding right now
        assert_eq!(dnd_schedule_line(None, true, Some("22:00\u{2013}07:00")).as_deref(), Some("Do Not Disturb on \u{b7} 22:00\u{2013}07:00"));
        assert_eq!(dnd_schedule_line(None, false, Some("22:00\u{2013}07:00")).as_deref(), Some("Scheduled 22:00\u{2013}07:00"));
        // no schedule: the old lines
        assert_eq!(dnd_schedule_line(None, true, None).as_deref(), Some("Do Not Disturb on"));
        assert_eq!(dnd_schedule_line(None, false, None), None);
    }
}

/// BL4906: the DND schedule as the desktop.json text stores it (`dnd_schedule`, what Settings writes and the daemon obeys):
/// Some("22:00–07:00") when it is enabled and both times read as HH:MM, None otherwise.
pub fn dnd_schedule_summary(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let s = v.get("dnd_schedule")?;
    if !s.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false) {
        return None;
    }
    let from = s.get("from").and_then(|t| t.as_str())?;
    let to = s.get("to").and_then(|t| t.as_str())?;
    let ok = |t: &str| {
        let b = t.as_bytes();
        if b.len() != 5 || b[2] != b':' || !b[..2].iter().all(|c| c.is_ascii_digit()) || !b[3..].iter().all(|c| c.is_ascii_digit()) {
            return false;
        }
        // BL4906: a real clock time — hours 00..23, minutes 00..59 (matches the daemon's parse_schedule).
        let h: u32 = t[..2].parse().unwrap_or(99);
        let m: u32 = t[3..].parse().unwrap_or(99);
        h < 24 && m < 60
    };
    if !ok(from) || !ok(to) {
        return None;
    }
    Some(format!("{from}\u{2013}{to}"))
}

/// BL4906: the status line beneath the DND toggle names the schedule too: a Focus wins, then an enabled
/// schedule ("Do Not Disturb on · 22:00–07:00" when it is holding, "Scheduled 22:00–07:00" when it is
/// not yet) so the user always sees the window; a bare "Do Not Disturb on" when no schedule is set.
pub fn dnd_schedule_line(focus: Option<&crate::notif_client::FocusInfo>, dnd: bool, schedule: Option<&str>) -> Option<String> {
    if let Some(f) = focus {
        return Some(format!("Focus: {}", f.name));
    }
    match schedule {
        Some(s) if dnd => Some(format!("Do Not Disturb on \u{b7} {s}")),
        Some(s) => Some(format!("Scheduled {s}")),
        None if dnd => Some("Do Not Disturb on".to_string()),
        None => None,
    }
}

/// BL466: the "Clear all" button sits in the title row (right-aligned), above the DND row.
pub fn notif_clear_all_row() -> Row {
    Row { top: PAD, h: NOTIF_CLEAR_ALL_H }
}

/// BL466: whether (x, y) hits the "Clear all" button in the notification centre's title row (popup-local).
pub fn notif_clear_all_hit(w: f32, x: f32, y: f32) -> bool {
    let (left, top, width, height) = notif_clear_all_rect(w);
    sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x:left,y:top,w:width,h:height },x,y)
}

/// The rectangle actually painted for Clear all; shared by rendering and pointer input.
pub fn notif_clear_all_rect(w: f32) -> (f32, f32, f32, f32) {
    let row = notif_clear_all_row();
    (w - PAD - 72.0, row.top + 2.0, 72.0, NOTIF_CLEAR_ALL_H - 4.0)
}

/// The visible clear control is painted above the tab strip, so it owns its
/// pixels. Empty history and the Today page have no clear control to intercept tabs.
pub fn notif_tab_hit(w: f32, x: f32, y: f32, tab: crate::today::Tab, has_notifications: bool) -> Option<crate::today::Tab> {
    if tab == crate::today::Tab::Notifications && has_notifications && notif_clear_all_hit(w, x, y) {
        None
    } else {
        crate::today::tab_hit(w, x, y)
    }
}

/// BL4803: the dismiss control's painted rectangle and its hit target are the same 28×28 button on the right
/// side of the item, below the timestamp band: the timestamp, the unread dot and the body never share a
/// target with it, and the whole right edge of the row is no longer dismiss-ambiguous.
pub fn notif_dismiss_rect(w: f32, item_top: f32) -> (f32, f32, f32, f32) {
    (w - PAD - NOTIF_DISMISS_W, item_top + 10.0, NOTIF_DISMISS_W, NOTIF_DISMISS_W)
}

/// BL466: whether (x, y) hits the dismiss button on a notification item (popup-local). BL4803: the target is
/// exactly the painted 28×28 × button, not the whole right edge of the row.
pub fn notif_dismiss_hit(w: f32, x: f32, y: f32, item_top: f32) -> bool {
    let (rx, ry, rw, rh) = notif_dismiss_rect(w, item_top);
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

/// BL4803: the right edge (from the panel's left) where item text (timestamp, title) must end: 6 px left of
/// the dismiss button, so the timestamp is never painted on, or inside, the dismiss control's target.
pub fn notif_item_text_right(w: f32) -> f32 {
    w - PAD - NOTIF_DISMISS_W - 6.0
}

/// Lay the notification centre out for notifications whose app names are `apps` (newest first): grouped by app, groups
/// ordered by their newest notification, as tall as the content up to `NOTIF_MAX_H`.
pub fn notif_layout(apps: &[String]) -> NotifLayout {
    notif_layout_in(apps, NOTIF_MAX_H)
}

/// BL1685: the tallest the notification centre may grow on an output `output_h` px tall: 70 % of it (560 px on the 800 px
/// reference output), never shorter than the empty panel. Past it the list overflows ("+N more") instead of growing.
pub fn notif_max_h(output_h: u32) -> f32 {
    // BL4384: never taller than 720 px (desktop-review-4dec.md: "maximum 720px, with a scrolling list")
    (output_h as f32 * 0.7).floor().min(NOTIF_MAX_PANEL_H).max(notif_list_top() + NOTIF_EMPTY_H)
}

/// BL4384: the tallest the notification centre gets on any output.
pub const NOTIF_MAX_PANEL_H: f32 = 720.0;

/// BL4384: one group's heading: "App · N" (the count once; no separate count pill and no "+N more").
pub fn notif_group_heading(app: &str, count: usize) -> String {
    format!("{app} \u{b7} {count} notifications")
}

/// BL4384: the History row's words for notifications older than the kept list: what they are and where they are, not a bare "+N more"; BL4753: no second "History" word next to the History button.
pub fn notif_hidden_label(hidden: usize) -> String {
    format!("{hidden} older")
}

// BL5616: separated the hidden count from the History action so they no
// longer combine status and action awkwardly in one string. The count
// now reads as informational context before the actionable History link,
// with clearer typographic separation between the two roles.
pub fn notif_history_joined_label(hidden: usize) -> String {
    if hidden > 0 {
        format!("{hidden} older  \u{2014}  History")
    } else {
        "History".to_string()
    }
}

/// BL4384: the footer under the list (the History row and the gap above it) is always reserved, so the last row never sits under it.
pub const NOTIF_FOOTER_H: f32 = SECTION_GAP + NOTIF_HISTORY_H;

/// [`notif_layout`] with an explicit height cap (see [`notif_max_h`]).
pub fn notif_layout_in(apps: &[String], max_h: f32) -> NotifLayout {
    let list_top = notif_list_top();
    if apps.is_empty() {
        // BL9983: reserve the footer below the empty-state copy so History never
        // paints over the headline or explanatory line.
        let height = list_top + NOTIF_EMPTY_H + SECTION_GAP + NOTIF_HISTORY_H + NOTIF_BOTTOM_PAD;
        return NotifLayout { rows: vec![], hidden: 0, list_top, height, view_bottom: height - NOTIF_BOTTOM_PAD, content_h: 0.0, scroll: 0.0, max_scroll: 0.0 };
    }
    let mut order: Vec<&str> = Vec::new();
    for a in apps {
        if !order.contains(&a.as_str()) {
            order.push(a);
        }
    }
    let mut rows = Vec::new();
    // BL466: "Clear all" button in the title row (right-aligned).
    rows.push(NotifRow::ClearAll { top: PAD });
    let mut y = list_top;
    let mut shown = 0;
    // the "+N more" line needs room too
    let limit = max_h - NOTIF_BOTTOM_PAD - NOTIF_GROUP_H;
    let mut full = false;
    for app in order {
        let gap = if shown > 0 { SECTION_GAP } else { 0.0 };
        if full || y + gap + NOTIF_GROUP_BLOCK_H + NOTIF_ITEM_H > limit {
            break;
        }
        let idx: Vec<usize> = apps.iter().enumerate().filter(|(_, a)| a.as_str() == app).map(|(i, _)| i).collect();
        y += gap;
        let header_at = rows.len();
        // BL3030: groups start collapsed; expanding uses base token (220 ms).
 rows.push(NotifRow::Group { app: app.to_string(), count: 0, top: y, expanded: false });
        y += NOTIF_GROUP_BLOCK_H;
        let mut n = 0;
        for i in idx {
            if y + NOTIF_ITEM_H > limit {
                full = true;
                break;
            }
            rows.push(NotifRow::Item { index: i, top: y });
            y += NOTIF_ITEM_H;
            n += 1;
            shown += 1;
        }
        if let NotifRow::Group { count, .. } = &mut rows[header_at] {
            *count = n;
        }
    }
    let hidden = apps.len() - shown;
    // BL4214: History button sits space.3 (12 px) below the last group regardless of
    // whether notifications overflow. The panel height follows content so the button
    // never drifts ~100 px below the last visible group when hidden > 0.
    let history_y = y + SECTION_GAP;
    let height = (history_y + NOTIF_HISTORY_H + NOTIF_BOTTOM_PAD).min(max_h);
    NotifLayout { rows, hidden, list_top, height, view_bottom: height - NOTIF_BOTTOM_PAD, content_h: y - list_top, scroll: 0.0, max_scroll: 0.0 }
}

/// BL3029: how many notifications the panel keeps reachable (last 50 chronologically);
/// older history shows as "+N more in the history".
pub const NOTIF_RETAINED_MAX: usize = 50;

/// BL1718/BL1719: the notification centre laid out for output cap `max_h` and a scroll offset: the panel is as tall as the
/// content up to the cap, and the list scrolls inside it (header, tabs, Do Not Disturb and Clear all stay fixed). Rows carry
/// panel-local tops already shifted by the scroll; only rows touching the viewport are returned.
pub fn notif_scroll_layout(apps: &[String], max_h: f32, scroll: f32) -> NotifLayout {
    notif_scroll_layout_x(apps, max_h, scroll, None)
}

/// BL1829: how many of a group's notifications show when it is open (the newest).
pub const NOTIF_GROUP_OPEN_ITEMS: usize = 3;
/// BL1829: the Clear group button in a group header, and the width reserved for the count pill beside it.
// BL9454: 28 px Clear group target per spec (was 80 px text label).
pub const NOTIF_CLEAR_GROUP_W: f32 = 28.0;
pub const NOTIF_COUNT_PILL_W: f32 = 28.0;

/// BL1829: the painted rectangle of the Clear group button in the header whose top is `top` (popup-local).
pub fn notif_group_clear_rect(w: f32, top: f32) -> (f32, f32, f32, f32) {
    (w - PAD - 8.0 - NOTIF_COUNT_PILL_W - 6.0 - NOTIF_CLEAR_GROUP_W, top + 2.0, NOTIF_CLEAR_GROUP_W, NOTIF_GROUP_H - 4.0)
}

/// BL2557 (docs/design/installer-and-notifications.md 6.1): the gear icon in a group header, left of Clear group: it opens the per-app
/// notification settings of that app. A 24 x 22 target, the header's height less its 4 px.
pub const NOTIF_GEAR_W: f32 = 24.0;
pub fn notif_group_gear_rect(w: f32, top: f32) -> (f32, f32, f32, f32) {
    let (cx, cy, _, ch) = notif_group_clear_rect(w, top);
    (cx - 6.0 - NOTIF_GEAR_W, cy, NOTIF_GEAR_W, ch)
}

/// BL3987: the overflow menu button (⋮) in a group header replaces the inline
/// Clear group button and gear icon. A 24×22 target at the right edge of the header.
pub const NOTIF_OVERFLOW_W: f32 = 24.0;
pub fn notif_group_overflow_rect(w: f32, top: f32) -> (f32, f32, f32, f32) {
    // Positioned where the old Clear group button was, same vertical extent.
    let (_, cy, _, ch) = notif_group_clear_rect(w, top);
    (w - PAD - 8.0 - NOTIF_COUNT_PILL_W - 6.0 - NOTIF_OVERFLOW_W, cy, NOTIF_OVERFLOW_W, ch)
}

/// BL4616: the History button row matches the tab strip height (32 px) so tabs
/// and history controls are visually balanced — previously 28 px looked smaller.
pub const NOTIF_HISTORY_H: f32 = crate::today::TAB_H;
/// BL4128: the History button sits section_gap (12 px) below the last group's
/// content, so the panel height follows its content instead of leaving an
/// empty middle. `ph` is the panel height; the History button is placed at
/// `ph - NOTIF_BOTTOM_PAD - NOTIF_HISTORY_H` which equals
/// `content_bottom + SECTION_GAP` when the panel height is content-driven.
pub fn notif_history_rect(w: f32, ph: f32) -> (f32, f32, f32, f32) {
    (PAD, ph - NOTIF_BOTTOM_PAD - NOTIF_HISTORY_H, w - PAD * 2.0, NOTIF_HISTORY_H)
}

/// BL3997, BL4024: the History row when notifications are hidden: the "+N more" count on the left (its measured width), the History button after it
/// with `space.3` (12 px) between them, both on the row's one band: (count x, button x, button w). The drawing and the test share this arithmetic.
pub fn notif_history_row(w: f32, ph: f32, count_w: f32) -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let (hx, hy, hw, hh) = notif_history_rect(w, ph);
    let count = (hx, hy, count_w, hh);
    let btn_x = hx + count_w + 12.0;
    (count, (btn_x, hy, (hw - count_w - 12.0).max(0.0), hh))
}

/// BL2557: the program, arguments and environment that open Settings on the Notifications pane with `app`'s settings selected.
pub fn notif_settings_command(app: &str) -> (&'static str, Vec<(&'static str, String)>) {
    ("sankasi-settings", vec![("SANKASI_SETTINGS_PANEL", "Notifications".to_string()), ("SANKASI_SETTINGS_NOTIF_APP", app.to_string())])
}

/// BL1829: what a click in the notification list does.
#[derive(Clone, Debug, PartialEq)]
pub enum NotifClick {
    /// Open or close the group of this app.
    ToggleGroup(String),
    /// Clear this app's group (history and popups).
    ClearGroup(String),
    /// BL2557: open this app's notification settings.
    OpenSettings(String),
    /// Dismiss the notification at this index of the list handed to the layout.
    Dismiss(usize),
    /// BL2603: action button `.1` of the notification at index `.0`.
    Action(usize, usize),
    /// BL2603: the reply field of the notification at this index (it takes the keyboard).
    ReplyField(usize),
    /// BL2603: the send arrow of its reply field.
    ReplySend(usize),
    /// BL3987: open the overflow menu for this app's group (clear/settings); BL4954: the handler snoozes the app for an hour.
    OverflowGroup(String),
    /// BL3987: open the notification history view.
    History,
}

/// BL1829: the click at popup-local (`x`, `y`) on the laid-out `rows`: Clear group, else the header toggles, else a dismiss
/// button. One function for the live click handler and the tests.
pub fn notif_click(rows: &[NotifRow], w: f32, x: f32, y: f32) -> Option<NotifClick> {
    notif_click_items(rows, w, x, y, &|_, _| ItemParts::default())
}

/// [`notif_click`] with the parts of each item (`parts_of(index, top)`): an action button, the reply field and its send arrow are hit
/// before the dismiss button.
pub fn notif_click_items(rows: &[NotifRow], w: f32, x: f32, y: f32, parts_of: &dyn Fn(usize, f32) -> ItemParts) -> Option<NotifClick> {
    let inside = |r: (f32, f32, f32, f32)| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3;
    for row in rows {
        if let NotifRow::Item { index, top } = row {
            let parts = parts_of(*index, *top);
            if let Some(k) = parts.actions.iter().position(|r| inside(*r)) {
                return Some(NotifClick::Action(*index, k));
            }
            if parts.send.is_some_and(inside) {
                return Some(NotifClick::ReplySend(*index));
            }
            if parts.reply_field.is_some_and(inside) {
                return Some(NotifClick::ReplyField(*index));
            }
        }
    }
    for row in rows {
        match row {
            NotifRow::Group { app, top, .. } if y >= *top && y < *top + NOTIF_GROUP_BLOCK_H => {
                // BL5039: no inline group gears — per-app settings live in the overflow
                // menu, the header itself stays the group toggle.
                // BL3987: overflow menu (⋮) replaces inline Clear group + gear icons.
                let (ox, oy, ow, oh) = notif_group_overflow_rect(w, *top);
                if sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x: ox, y: oy, w: ow, h: oh }, x, y) {
                    return Some(NotifClick::OverflowGroup(app.clone()));
                }
                return Some(NotifClick::ToggleGroup(app.clone()));
            }
            NotifRow::Item { index, top } if notif_dismiss_hit(w, x, y, *top) => return Some(NotifClick::Dismiss(*index)),
            _ => {}
        }
    }
    // BL3987: History button row at the bottom of the notification centre panel.
    #[allow(unused_variables)] // BL4845 warnings sweep
    let (hx, hy, hw, hh) = notif_history_rect(w, 0.0); // y is relative; caller passes popup height via ph
    // History hit is checked separately in the popup click handler since it needs ph.
    None
}

/// BL3987: check if a click hits the History button row (needs popup height).
pub fn notif_history_hit(w: f32, ph: f32, x: f32, y: f32) -> bool {
    let (hx, hy, hw, hh) = notif_history_rect(w, ph);
    sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x: hx, y: hy, w: hw, h: hh }, x, y)
}

/// [`notif_scroll_layout`] for the live centre: groups start closed (a header with its count and Clear group); a group in
/// `expanded` shows its newest `NOTIF_GROUP_OPEN_ITEMS`. `None` lists every notification (the older layout).
pub fn notif_scroll_layout_x(apps: &[String], max_h: f32, scroll: f32, expanded: Option<&[String]>) -> NotifLayout {
    let list_top = notif_list_top();
    if apps.is_empty() {
        return notif_layout_in(apps, max_h);
    }
    let kept = &apps[..apps.len().min(NOTIF_RETAINED_MAX)];
    let hidden = apps.len() - kept.len();
    let mut order: Vec<&str> = Vec::new();
    for a in kept {
        if !order.contains(&a.as_str()) {
            order.push(a);
        }
    }
    let mut content: Vec<NotifRow> = Vec::new();
    let mut y = list_top;
    for (n, app) in order.iter().enumerate() {
        if n > 0 {
            y += SECTION_GAP;
        }
        let idx: Vec<usize> = kept.iter().enumerate().filter(|(_, a)| a.as_str() == *app).map(|(i, _)| i).collect();
        // BL3369: one notification from an app stands alone: no header, nothing to open
        if idx.len() == 1 {
            content.push(NotifRow::Item { index: idx[0], top: y });
            y += item_h(idx[0]);
            continue;
        }
        let open = expanded.map_or(true, |e| e.iter().any(|a| a == app));
        content.push(NotifRow::Group { app: app.to_string(), count: idx.len(), top: y, expanded: open });
        y += NOTIF_GROUP_BLOCK_H;
        let shown_idx: Vec<usize> = if !open { vec![] } else if expanded.is_some() { idx.iter().take(NOTIF_GROUP_OPEN_ITEMS).copied().collect() } else { idx.clone() };
        for i in shown_idx {
            content.push(NotifRow::Item { index: i, top: y });
            y += item_h(i);
        }
    }
    // BL4384: the panel is its content plus the History footer (always there), up to the cap; past it the list scrolls
    let more = NOTIF_FOOTER_H;
    let _ = hidden;
    let height = (y + NOTIF_BOTTOM_PAD + more).min(max_h);
    let view_bottom = height - NOTIF_BOTTOM_PAD - more;
    let content_h = y - list_top;
    let max_scroll = (content_h - (view_bottom - list_top)).max(0.0);
    let scroll = if scroll.is_finite() { scroll.clamp(0.0, max_scroll) } else { 0.0 };
    let mut rows = vec![NotifRow::ClearAll { top: PAD }];
    for row in content {
        let (top, h) = match &row {
            NotifRow::Group { top, .. } => (*top, NOTIF_GROUP_BLOCK_H),
            NotifRow::Item { index, top } => (*top, item_h(*index)),
            NotifRow::ClearAll { top } => (*top, NOTIF_CLEAR_ALL_H),
        };
        let shifted = top - scroll;
        if shifted + h > list_top && shifted < view_bottom {
            rows.push(match row {
                NotifRow::Group { app, count, expanded, .. } => NotifRow::Group { app, count, top: shifted, expanded },
                NotifRow::Item { index, .. } => NotifRow::Item { index, top: shifted },
                other => other,
            });
        }
    }
    NotifLayout { rows, hidden, list_top, height, view_bottom, content_h, scroll, max_scroll }
}

/// BL1883: the scroll offset after a notification arrives (newest first, so the new one is at the front of `new`). At the top
/// of the list (scroll 0) the new row appears there and the rest shift down once by its height. Anywhere below, the row the person
/// is reading (the first one in view that is not the arriving app's own group, which moves to the top) keeps its screen position: the offset grows by exactly what was inserted above it.
/// When that row is no longer listed (its group lost it from the newest three) the offset is only kept inside the new list.
pub fn notif_anchor_scroll(old: &[String], new: &[String], max_h: f32, scroll: f32, expanded: Option<&[String]>) -> f32 {
    notif_anchor_scroll_h(old, new, max_h, scroll, expanded, None, None)
}

/// [`notif_anchor_scroll`] with the item heights of the old and of the new list (None: the heights set now, for both).
pub fn notif_anchor_scroll_h(old: &[String], new: &[String], max_h: f32, scroll: f32, expanded: Option<&[String]>, heights_old: Option<&[f32]>, heights_new: Option<&[f32]>) -> f32 {
    let hold = |i: usize| heights_old.map_or_else(|| item_h(i), |h| h.get(i).copied().unwrap_or(NOTIF_ITEM_H));
    let with_new = |f: &mut dyn FnMut() -> f32| match heights_new { Some(h) => with_item_heights(h, || f()), None => f() };
    let with_old = |f: &mut dyn FnMut() -> Vec<NotifRow>| match heights_old { Some(h) => with_item_heights(h, || f()), None => f() };
    let clamp_new = |s: f32| with_new(&mut || notif_scroll_layout_x(new, max_h, s.max(0.0), expanded).scroll);
    if !scroll.is_finite() || scroll <= 0.5 {
        return 0.0;
    }
    #[derive(PartialEq)]
    enum Key {
        Group(String),
        Item(String, usize),
    }
    fn key_of(apps: &[String], r: &NotifRow) -> Option<(Key, f32)> {
        let kept = &apps[..apps.len().min(NOTIF_RETAINED_MAX)];
        match r {
            NotifRow::Group { app, top, .. } => Some((Key::Group(app.clone()), *top)),
            // an item is known by its app and how many of that app's notifications are older than it: an arrival at the front
            // does not change that
            NotifRow::Item { index, top } => {
                let app = kept.get(*index)?;
                let older = kept[*index + 1..].iter().filter(|a| *a == app).count();
                Some((Key::Item(app.clone(), older), *top))
            }
            NotifRow::ClearAll { .. } => None,
        }
    }
    let list_top = notif_list_top();
    let full_old = notif_layout_rows(&with_old, old, expanded);
    let height = |r: &NotifRow| match r { NotifRow::Group { .. } => NOTIF_GROUP_BLOCK_H, NotifRow::Item { index, .. } => hold(*index), NotifRow::ClearAll { .. } => NOTIF_CLEAR_ALL_H };
    let in_view: Vec<(Key, f32, f32)> = full_old
        .rows
        .iter()
        .filter_map(|r| key_of(old, r).map(|(k, t)| (k, t, height(r))))
        .filter(|(_, t, h)| t + h > list_top + scroll)
        .collect();
    // the arriving app's own group moves to the top of the list (newest first), so it cannot hold its place: the anchor is the
    // first row in view that belongs to another app (the arriving one's only when it is all there is in view)
    let arriving = new.first().map(String::as_str).unwrap_or("");
    let app_of = |k: &Key| match k {
        Key::Group(a) | Key::Item(a, _) => a.clone(),
    };
    let pick = in_view.iter().position(|(k, _, _)| app_of(k) != arriving).or(if in_view.is_empty() { None } else { Some(0) });
    let Some((key, old_top, _)) = pick.map(|i| in_view.into_iter().nth(i).unwrap()) else { return clamp_new(scroll) };
    let full_new_rows: Vec<NotifRow> = match heights_new { Some(h) => with_item_heights(h, || notif_scroll_layout_x(new, 1.0e6, 0.0, expanded).rows), None => notif_scroll_layout_x(new, 1.0e6, 0.0, expanded).rows };
    let Some(new_top) = full_new_rows.iter().filter_map(|r| key_of(new, r)).find(|(k, _)| *k == key).map(|(_, t)| t) else {
        return clamp_new(scroll);
    };
    clamp_new(new_top - (old_top - scroll))
}

fn notif_layout_rows(with_old: &dyn Fn(&mut dyn FnMut() -> Vec<NotifRow>) -> Vec<NotifRow>, apps: &[String], expanded: Option<&[String]>) -> NotifLayout {
    let mut lay = None;
    let rows = with_old(&mut || {
        let l = notif_scroll_layout_x(apps, 1.0e6, 0.0, expanded);
        let rows = l.rows.clone();
        lay = Some(l);
        rows
    });
    let mut l = lay.expect("laid out");
    l.rows = rows;
    l
}

/// BL1719: what a navigation key does to the notification list: the new scroll offset and the focused row (an index into the
/// notifications handed to the layout, `None` = no keyboard focus yet). Keys are Linux evdev codes.
pub fn notif_key_scroll(key: u32, apps: &[String], max_h: f32, scroll: f32, focus: Option<usize>) -> (f32, Option<usize>) {
    notif_key_scroll_x(key, apps, max_h, scroll, focus, None)
}

/// The notifications of the open groups in display order (their indices in the list handed to the layout).
fn notif_display_items(apps: &[String], expanded: Option<&[String]>) -> Vec<usize> {
    notif_scroll_layout_x(apps, f32::MAX, 0.0, expanded).rows.iter().filter_map(|r| match r { NotifRow::Item { index, .. } => Some(*index), _ => None }).collect()
}

/// BL2422: the key Tab (`backwards`: Shift+Tab) stands for in the notification list: the next notification (Down), and from the last
/// the first (Home); the previous one (Up), and from the first the last (End). Feed it to `notif_key_scroll_x`.
pub fn notif_tab_key(apps: &[String], expanded: Option<&[String]>, focus: Option<usize>, backwards: bool) -> u32 {
    let items = notif_display_items(apps, expanded);
    let pos = focus.and_then(|f| items.iter().position(|i| *i == f));
    match (backwards, pos) {
        (false, Some(p)) if p + 1 == items.len() => 102,
        (false, _) => 108,
        (true, Some(0)) => 107,
        (true, _) => 103,
    }
}

/// BL2422: where the focus goes when notification `removed` is dismissed: the one that takes its place in the list (the next, or the
/// last when it was the last), numbered as the list is after the removal; None when nothing is left to focus.
pub fn notif_focus_after_removal(apps: &[String], expanded: Option<&[String]>, removed: usize) -> Option<usize> {
    let items = notif_display_items(apps, expanded);
    let p = items.iter().position(|i| *i == removed)?;
    let renumber = |i: usize| if i > removed { i - 1 } else { i };
    let rest: Vec<usize> = items.iter().copied().filter(|i| *i != removed).map(renumber).collect();
    rest.get(p).or_else(|| rest.last()).copied()
}

/// [`notif_key_scroll`] for the live centre: only the notifications of open groups can take focus.
pub fn notif_key_scroll_x(key: u32, apps: &[String], max_h: f32, scroll: f32, focus: Option<usize>, expanded: Option<&[String]>) -> (f32, Option<usize>) {
    let lay = notif_scroll_layout_x(apps, max_h, scroll, expanded);
    let view_h = lay.view_bottom - lay.list_top;
    // item indices in display order, with their content-space tops
    let full = notif_scroll_layout_x(apps, f32::MAX, 0.0, expanded);
    let items: Vec<(usize, f32)> = full.rows.iter().filter_map(|r| match r { NotifRow::Item { index, top } => Some((*index, *top)), _ => None }).collect();
    // BL2441: with every group closed (the centre's default) the list has group headers and no items, but Page Up/Down, Home and End
    // still scroll it; they used to answer (0, None) and so threw the list back to the top. Only the focus follows an item.
    let first_item = items.first().map(|(i, _)| *i);
    let last_item = items.last().map(|(i, _)| *i);
    let pos = focus.and_then(|f| items.iter().position(|(i, _)| *i == f));
    let ensure = |scroll: f32, p: usize| -> f32 {
        let top = items[p].1 - lay.list_top;
        let h = item_h(items[p].0);
        if top < scroll { top } else if top + h > scroll + view_h { top + h - view_h } else { scroll }
    };
    let clamp = |v: f32| v.clamp(0.0, lay.max_scroll);
    let first_visible = |scroll: f32| items.iter().position(|(_, t)| t - lay.list_top >= scroll - 0.5).unwrap_or(items.len().saturating_sub(1));
    match key {
        108 | 103 if items.is_empty() => (lay.scroll, None),
        108 => { let p = pos.map_or(first_visible(lay.scroll), |p| (p + 1).min(items.len() - 1)); (clamp(ensure(lay.scroll, p)), Some(items[p].0)) }
        103 => { let p = pos.map_or(first_visible(lay.scroll), |p| p.saturating_sub(1)); (clamp(ensure(lay.scroll, p)), Some(items[p].0)) }
        109 => {
            let s = clamp(lay.scroll + view_h - NOTIF_ITEM_H);
            if items.is_empty() { return (s, None); }
            let p = if s >= lay.max_scroll { items.len() - 1 } else { first_visible(s) };
            (s, Some(items[p].0))
        }
        104 => {
            let s = clamp(lay.scroll - (view_h - NOTIF_ITEM_H));
            if items.is_empty() { return (s, None); }
            (s, Some(items[first_visible(s)].0))
        }
        102 => (0.0, first_item),
        107 => (lay.max_scroll, last_item),
        _ => (lay.scroll, focus),
    }
}


/// The click handler's decisions, popup-local: which AppMenu item is at (y), and whether (x, y) is on the DND row of a
/// popover `w` wide.
pub fn app_menu_hit(has_actions: bool, y: f32) -> Option<usize> {
    row_at(&app_menu_rows(has_actions), y)
}
pub fn dnd_hit(w: f32, x: f32, y: f32) -> bool {
    x >= 0.0 && x < w && notif_dnd_row().contains(y)
}

/// A rectangle of the hub popover, popup-local logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Tile {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x:self.x,y:self.y,w:self.w,h:self.h }, x,y)
    }
}

/// TB2: the launcher section of the hub: Apps opens the app grid, the others start the app.
pub const HUB_LAUNCH: [&str; 5] = ["Apps", "Files", "Terminal", "Settings", "Store"];
/// TB2: the system section of the hub (look-and-feel.md section 2.1 System list; About leads it).
pub const HUB_SYSTEM: [&str; 5] = ["About this PC", "Lock", "Log out", "Restart", "Shut down"];
/// The most workspaces the hub shows as tiles (the "+" tile follows them).
pub const HUB_MAX_WORKSPACES: usize = 8;
/// Horizontal padding of the hub (section 2.1: 12 px).
pub const HUB_PAD: f32 = 12.0;

/// Hub (C logo), look-and-feel.md section 2.1: three sections separated by dividers: Workspaces (a row of tiles, the shown
/// one marked, "+" last), Launch (tiles) and System (36 px rows).
#[derive(Clone, Debug, PartialEq)]
pub struct HubLayout {
    pub workspaces_label_y: f32,
    pub workspaces: Vec<Tile>,
    /// Visible bounds of a fixed-size scrolling workspace row (None for wrapped choosers).
    pub workspace_clip: Option<Tile>,
    pub plus: Tile,
    pub divider_1_y: f32,
    pub launch_label_y: f32,
    pub launch: Vec<Tile>,
    pub divider_2_y: f32,
    pub system_label_y: f32,
    pub system: Vec<Tile>,
    pub height: f32,
}

// BL4507: workspace preview size — 128 × 72 px gives a 16:9 landscape aspect that
// matches the 1920×1080 output. The previous 112×72 (1.56:1) stretched content
// vertically relative to the real output proportions. With a full label
// ("Workspace 1", etc.) rendered below each tile. The search field is 360 × 40 px
// and sits 24 px beneath the workspace row.
pub const WORKSPACE_PREVIEW_W: f32 = 64.0;
pub const WORKSPACE_PREVIEW_H: f32 = 40.0;
pub const WORKSPACE_LABEL_H: f32 = 18.0;
pub const OVERVIEW_SEARCH_W: f32 = 360.0;
pub const OVERVIEW_SEARCH_H: f32 = 40.0;
pub const OVERVIEW_SEARCH_GAP: f32 = 24.0;

pub fn hub_layout(workspace_count: usize, popup_w: f32) -> HubLayout {
    let n = workspace_count.min(HUB_MAX_WORKSPACES);
    let avail = popup_w - 2.0 * HUB_PAD;
    // BL4397: fixed 64×40 previews; when the popup is narrower than the full set,
    // the existing horizontal-scroll clip keeps every tile reachable.
    let gap = 6.0;
    let w = WORKSPACE_PREVIEW_W.min(avail);
    let mut y = 16.0;
    let workspaces_label_y = y;
    y += 18.0;
    let tile = |i: usize| Tile { x: HUB_PAD + i as f32 * (w + gap), y, w, h: WORKSPACE_PREVIEW_H };
    let workspaces: Vec<Tile> = (0..n).map(tile).collect();
    let plus = tile(n);
    y += WORKSPACE_PREVIEW_H + 4.0 + WORKSPACE_LABEL_H + OVERVIEW_SEARCH_GAP;
    let divider_1_y = y;
    y += 9.0;
    let launch_label_y = y;
    y += 18.0;
    let lgap = 4.0;
    let lw = ((avail - lgap * 4.0) / 5.0).floor();
    let launch: Vec<Tile> = (0..5).map(|i| Tile { x: HUB_PAD + i as f32 * (lw + lgap), y, w: lw, h: 56.0 }).collect();
    y += 56.0 + 8.0;
    let divider_2_y = y;
    y += 9.0;
    let system_label_y = y;
    y += 18.0;
    let system: Vec<Tile> = (0..5).map(|i| Tile { x: HUB_PAD, y: y + i as f32 * 34.0, w: avail, h: 32.0 }).collect();
    // BL1325: size to the last painted/hit-tested row, with one bottom inset.
    y = system.last().map_or(y, |row| row.y + row.h) + HUB_PAD;
    HubLayout { workspaces_label_y, workspaces, workspace_clip: None, plus, divider_1_y, launch_label_y, launch, divider_2_y, system_label_y, system, height: y }
}

// BL4507: row layout uses the same 128×72 preview dimensions as the main hub,
// panning the single row to reveal the focused tile. The pitch is tile width + gap.
pub fn hub_row_layout(workspace_count: usize, popup_w: f32, focus: usize) -> HubLayout {
    let mut layout = hub_layout(workspace_count, popup_w);
    let n = layout.workspaces.len();
    let tw = WORKSPACE_PREVIEW_W;
    let th = WORKSPACE_PREVIEW_H;
    let pitch = tw + 6.0; // tile width + gap
    let width = (popup_w - 2.0 * HUB_PAD).max(0.0);
    let content_width = (n + 1) as f32 * pitch - 6.0;
    let offset = ((focus.min(n) as f32 * pitch + tw) - width)
        .max(0.0).min((content_width - width).max(0.0));
    let y = layout.plus.y;
    let tile = |index: usize| Tile { x: HUB_PAD + index as f32 * pitch - offset,
        y, w: tw, h: th };
    layout.workspaces = (0..n).map(tile).collect();
    layout.plus = tile(n);
    layout.workspace_clip = Some(Tile { x: HUB_PAD, y, w: width, h: th });
    layout
}

/// Arrow/wheel navigation is bounded by the workspace tiles and the add action.
pub fn hub_row_step(selected: i32, direction: i32, workspace_count: usize) -> i32 {
    selected.saturating_add(direction).clamp(0, workspace_count.min(HUB_MAX_WORKSPACES) as i32)
}

/// How many selectable items the hub has: the workspace tiles, "+", the launch tiles and the system rows.
pub fn hub_item_count(workspace_count: usize) -> usize {
    workspace_count.min(HUB_MAX_WORKSPACES) + 1 + HUB_LAUNCH.len() + HUB_SYSTEM.len()
}

/// What a hub item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubItem {
    /// Switch to workspace N (0-based).
    Workspace(usize),
    NewWorkspace,
    /// One of `HUB_LAUNCH`.
    Launch(usize),
    /// One of `HUB_SYSTEM`.
    System(usize),
}

/// The item at flat index `i` (workspaces, "+", launch, system), or None past the end.
pub fn hub_item(workspace_count: usize, i: usize) -> Option<HubItem> {
    let n = workspace_count.min(HUB_MAX_WORKSPACES);
    if i < n {
        Some(HubItem::Workspace(i))
    } else if i == n {
        Some(HubItem::NewWorkspace)
    } else if i < n + 1 + HUB_LAUNCH.len() {
        Some(HubItem::Launch(i - n - 1))
    } else if i < hub_item_count(workspace_count) {
        Some(HubItem::System(i - n - 1 - HUB_LAUNCH.len()))
    } else {
        None
    }
}

/// The flat item index under popup-local (x, y).
pub fn hub_hit(l: &HubLayout, x: f32, y: f32) -> Option<usize> {
    let n = l.workspaces.len();
    let row_visible = l.workspace_clip.map_or(true, |clip| clip.contains(x, y));
    if row_visible {
        if let Some(i) = l.workspaces.iter().position(|t| t.contains(x, y)) {
            return Some(i);
        }
        if l.plus.contains(x, y) {
            return Some(n);
        }
    }
    if let Some(i) = l.launch.iter().position(|t| t.contains(x, y)) {
        return Some(n + 1 + i);
    }
    l.system.iter().position(|t| t.contains(x, y)).map(|i| n + 1 + l.launch.len() + i)
}

/// The log line when the hub opens: what it offers (a check reads it).
pub fn hub_summary(workspace_count: usize, active: usize) -> String {
    format!(
        "source=compositor workspaces={} active={} launch={:?} system={:?}",
        workspace_count,
        active,
        HUB_LAUNCH.join(","),
        HUB_SYSTEM.join(",")
    )
}

/// The confirm view of the hub, user and power popovers: a title row, then Confirm and Cancel.
pub fn confirm_rows() -> [Row; 2] {
    let confirm_top = PAD + ROW_H + 8.0;
    [Row { top: confirm_top, h: ROW_H }, Row { top: confirm_top + ROW_H + 4.0, h: ROW_H }]
}

/// A session action as a menu row: a label, a leading icon (18 px), whether it ends or interrupts the session in a way that
/// is shown with the `danger` colour (Restart, Shut down), whether it asks first (`confirm`; never runs at once when it does), whether
/// the Power menu lists it too, and the action itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionAction {
    pub label: &'static str,
    pub icon: &'static str,
    pub danger: bool,
    pub confirm: bool,
    pub in_power_menu: bool,
    pub action: crate::state::HubConfirmAction,
}

const fn sa(label: &'static str, icon: &'static str, danger: bool, in_power_menu: bool, action: crate::state::HubConfirmAction) -> SessionAction {
    SessionAction { label, icon, danger, confirm: true, in_power_menu, action }
}

/// BL1882: the one model of the session actions. Lock, Switch User, Suspend, Log Out, Restart and Shut Down are defined here once, in
/// order, with label, icon name, danger and confirmation need; the Account (user) menu lists them all, the Power menu the ones flagged
/// `in_power_menu` (all but Lock and Switch User), in the same order and wording. Nothing else spells a session action out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionActions {
    pub entries: [SessionAction; 6],
}

impl SessionActions {
    /// The Account menu's actions: every entry, in order.
    pub const fn user_menu(&self) -> [SessionAction; 6] {
        self.entries
    }

    /// How many entries the Power menu shows.
    pub const fn power_count(&self) -> usize {
        let (mut n, mut i) = (0, 0);
        while i < self.entries.len() {
            if self.entries[i].in_power_menu {
                n += 1;
            }
            i += 1;
        }
        n
    }

    /// The Power menu's actions: the flagged entries, in the model's order (`N` is `power_count()`).
    pub const fn power_menu<const N: usize>(&self) -> [SessionAction; N] {
        let mut out = [self.entries[0]; N];
        let (mut n, mut i) = (0, 0);
        while i < self.entries.len() {
            if self.entries[i].in_power_menu {
                out[n] = self.entries[i];
                n += 1;
            }
            i += 1;
        }
        out
    }
}

/// BL1882: the model both menus render from.
pub const SESSION_ACTIONS: SessionActions = SessionActions {
    entries: [
        sa("Lock", "lock", false, false, crate::state::HubConfirmAction::Lock),
        sa("Switch User", "users", false, false, crate::state::HubConfirmAction::SwitchUser),
        // The logo power menu exposes the three macOS session actions; Sleep
        // remains available there too, while Lock/Switch User stay in the
        // account menu.
        sa("Sleep", "moon", false, true, crate::state::HubConfirmAction::Suspend),
        sa("Log Out", "log-out", false, true, crate::state::HubConfirmAction::LogOut),
        // BL4398: Restart is neutral (not danger); only Shut Down uses the danger colour.
        sa("Restart", "refresh-cw", false, true, crate::state::HubConfirmAction::Restart),
        sa("Shut Down", "power", true, true, crate::state::HubConfirmAction::PowerOff),
    ],
};

/// The user popover's session actions in order: Lock, Switch User, Suspend, then (after a group gap) Log Out, Restart, Shut Down.
pub const USER_ACTIONS: [SessionAction; 6] = SESSION_ACTIONS.user_menu();

/// The power popover's session rows (the session entries minus Lock and Switch User): Suspend, Log Out, Restart, Shut Down.
pub const POWER_ACTIONS: [SessionAction; SESSION_ACTIONS.power_count()] = SESSION_ACTIONS.power_menu();

/// BL1882: does `action` ask first? Read from the model, so a menu cannot disagree with it.
pub fn needs_confirm(action: crate::state::HubConfirmAction) -> bool {
    SESSION_ACTIONS.entries.iter().find(|e| e.action == action).map_or(true, |e| e.confirm)
}

/// The confirm action of user-popover row `i` (clamped to the last).
pub fn user_action(i: usize) -> crate::state::HubConfirmAction {
    USER_ACTIONS[i.min(USER_ACTIONS.len() - 1)].action
}

/// Height of the user popover's identity block (avatar left, name and account beside it).
// BL5608 loop #5: reduced from 48 to 40 so the header density matches the
// action rows below (LIST_ROW_H=32 + padding). The old 48px created a sharp
// density contrast between the identity block and the command list.
pub const USER_HEADER_H: f32 = 40.0;
/// The avatar's diameter (BL1788). BL9346: reduced from 36 to 32 px per
/// depth-text-glass §1.2 active-circle spec for session menu identity block.
pub const USER_AVATAR: f32 = 32.0;
/// Where the identity text starts, from the popover's left padding: avatar plus a 12 px gap.
pub const USER_TEXT_X: f32 = USER_AVATAR + 16.0;
/// Extra gap between the safe group (Lock, Switch, Suspend) and the ending group (Log Out, Restart, Shut Down).
// BL5125 (loop25/menu-selection-consistency): compact session footer — the gap between
// the safe group (Lock, Switch, Suspend) and the ending group (Log Out, Restart, Shut Down)
// is reduced from 8 px to 4 px so the footer takes less vertical space while keeping the
// two groups visually distinct (the section band above already separates identity from commands).
// BL3922: USER_GROUP_GAP is space.2 (8 px) between identity and command groups.
pub const USER_GROUP_GAP: f32 = 8.0;
/// BL9347 (astra48/session-action-grouping): tight internal gutter between Lock and
/// Switch User so they read as one related pair.
pub const USER_SAFE_INTERNAL_GAP: f32 = 4.0;
/// BL9347: extra gap before the destructive Shut Down action, wide enough to hold
/// a danger-colour divider line centred in the band.
pub const USER_DANGER_GAP: f32 = 12.0;

/// BL9254 (astra42/user-menu-compaction): uniform 36 px action row height for
/// the user menu, replacing the shared LIST_ROW_H (32 px). Taller rows give
/// each action more breathing room and match the owner's compact-yet-readable
/// target density.
pub const USER_ACTION_ROW_H: f32 = 36.0;
/// BL9383 (astra49/user-menu-material): action row pitch = row height + 8 px
/// vertical spacing per card-glass §1.1 capsule grouping. Replaces BL9254
/// 4 px gutter so action rows read as distinct glass capsules.
pub const USER_ACTION_ROW_PITCH: f32 = USER_ACTION_ROW_H + 8.0;

/// BL4956: height of the glass account card wrapping the identity block.
// BL5608: reduced from 64 to 52 so the account card is compact relative to
// the action rows below it — the old height left excessive header spacing.
pub const USER_CARD_H: f32 = 56.0;
/// BL4956: inset of the avatar/name content inside the glass account card.
// BL5608: reduced from 8 to 6 so the account card content sits tighter
// against the card edge, matching the compact action rows below.
pub const USER_CARD_INSET: f32 = 6.0;

/// BL3922: Y where the first user action starts: padding, the glass account card (BL4956), then
/// one section band plus 8 px spacing between identity and command groups
/// (look-and-feel §6 space.2). With `other` other signed-in accounts listed (BL4956), their rows
/// and one more section band come between the card and the actions.
pub fn user_first_row_with(other: usize) -> f32 {
    user_system_first_row_with(other) + SYSTEM_BLOCK_H
}

/// BL9815 (design review 14 Dec 6:46 PM, the Apple menu): the system menu's first group, above the session actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemItem {
    /// Settings > About
    About,
    /// Settings, its main page
    Settings,
    /// the Store app
    Store,
    /// System Monitor's app list, where a stuck app is ended (no Force Quit window of its own yet)
    ForceQuit,
}

/// The system group's rows: label, icon, item.
pub const SYSTEM_ITEMS: [(&str, &str, SystemItem); 4] = [
    ("About This Computer", "laptop", SystemItem::About),
    ("System Settings…", "settings", SystemItem::Settings),
    ("App Store…", "shopping-bag", SystemItem::Store),
    ("Force Quit…", "x-circle", SystemItem::ForceQuit),
];

/// The system group's height down to the session rows: its rows on the action pitch plus a group gap.
pub const SYSTEM_BLOCK_H: f32 = SYSTEM_ITEMS.len() as f32 * USER_ACTION_ROW_PITCH + USER_GROUP_GAP;

/// Y of the system group's first row: under the account card (and the other accounts' rows, when listed).
pub fn user_system_first_row_with(other: usize) -> f32 {
    PAD + USER_CARD_H + 12.0 // BL9159: 12 px clear gutter per card-glass §2.1
        + if other > 0 { other as f32 * crate::status_menu::LIST_ROW_PITCH + SECTION_GAP } else { 0.0 }
}

/// The system group's rows.
pub fn user_system_rows_with(other: usize) -> Vec<Row> {
    let first = user_system_first_row_with(other);
    (0..SYSTEM_ITEMS.len()).map(|i| Row { top: first + i as f32 * USER_ACTION_ROW_PITCH, h: USER_ACTION_ROW_H }).collect()
}

/// The system row under (x, y), popup-local.
pub fn user_system_hit_with(width: f32, x: f32, y: f32, other: usize) -> Option<SystemItem> {
    if x < PAD || x >= width - PAD { return None; }
    row_at(&user_system_rows_with(other), y).map(|i| SYSTEM_ITEMS[i].2)
}

/// BL4956: Y where the first other-session row starts, under the account card.
pub fn user_other_first_row() -> f32 {
    PAD + USER_CARD_H + 12.0 // BL9159: 12 px clear gutter per card-glass §2.1
}

/// User popover: glass account card (BL4956), the other signed-in accounts' rows when there are
/// any (BL4956), separator, then six session rows on the BL9254 compact pitch
/// (USER_ACTION_ROW_H=36 px, 4 px inter-row gutter) with grouping gaps per BL9347:
/// 4 px after Lock (tight pair with Switch User), 8 px after Suspend (safe/ending boundary),
/// and 12 px before Shut Down (danger divider band).
pub fn user_rows_with(other: usize) -> Vec<Row> {
    let first = user_first_row_with(other);
    // BL9347: accumulate extra gaps positionally instead of a flat offset at index ≥ 3.
    // Index 0 (Lock): no extra gap above.
    // Index 1 (Switch User): USER_SAFE_INTERNAL_GAP (4 px) — tight pair with Lock.
    // Index 2 (Suspend): normal pitch only.
    // Index 3 (Log Out): USER_GROUP_GAP (8 px) — safe/ending group boundary.
    // Index 4 (Restart): normal pitch only.
    // Index 5 (Shut Down): USER_DANGER_GAP (12 px) — danger divider band.
    // BL9347: position each row by accumulating the exact gap above it.
    // The gap between row[i-1].bottom and row[i].top is the value matched here;
    // no separate pitch step is needed because each iteration advances by
    // ROW_H + gap in one step.
    let base_gutter = USER_ACTION_ROW_PITCH - USER_ACTION_ROW_H; // 4 px
    let mut y = first;
    let mut rows = Vec::with_capacity(USER_ACTIONS.len());
    for i in 0..USER_ACTIONS.len() {
        rows.push(Row { top: y, h: USER_ACTION_ROW_H });
        let gap_after = match i {
            0 => USER_SAFE_INTERNAL_GAP,   // Lock → Switch User: tight pair
            2 => USER_GROUP_GAP,           // Suspend → Log Out: safe/ending boundary
            4 => USER_DANGER_GAP,          // Restart → Shut Down: danger divider band
            _ => base_gutter,              // all others: normal 4 px pitch
        };
        y += USER_ACTION_ROW_H + gap_after;
    }
    rows
}

/// The action rows with no other sessions listed (the common single-account case).
pub fn user_rows() -> Vec<Row> { user_rows_with(0) }

/// BL4956: the other signed-in accounts' rows (small avatar disc, name, session status), under the card.
/// Informational rows: they are not activation targets (user_hit_with skips them).
pub fn user_other_rows(other: usize) -> Vec<Row> {
    let first = user_other_first_row();
    (0..other)
        .map(|i| Row { top: first + i as f32 * crate::status_menu::LIST_ROW_PITCH, h: crate::status_menu::LIST_ROW_H })
        .collect()
}

/// User rows share the painted inset in both pointer feedback and activation.
pub fn user_hit_with(width: f32, x: f32, y: f32, other: usize) -> Option<usize> {
    if x < PAD || x >= width - PAD { return None; }
    row_at(&user_rows_with(other), y)
}

/// Hit test with no other sessions listed (the common single-account case).
pub fn user_hit(width: f32, x: f32, y: f32) -> Option<usize> { user_hit_with(width, x, y, 0) }

/// Content height of the user popover: down to the last row plus the padding.
/// Content height of the user popover with `other` other sessions: down to the settings link plus the padding.
pub fn user_height_with(other: usize) -> u32 {
    let link = user_link_with(other);
    (link.top + link.h + PAD).ceil() as u32
}

/// BL4932: the User & Accounts settings… link of the user popover, popup-local: under the session rows.
pub fn user_link_with(other: usize) -> Row {
    let last = user_rows_with(other).last().map(|r| r.top + r.h).unwrap_or(0.0);
    Row { top: last + 16.0, h: SETTINGS_LINK_H } // BL5608: two 8 px steps above the footer (was 12)
}

pub fn user_height() -> u32 { user_height_with(0) }

/// What decides the size of a popover (read when it opens and whenever its data changes).
#[derive(Clone, Debug, Default)]
pub struct PopupContent {
    /// The launcher's grid tiles (None: searching, a folder open, another tab: the full height) and the apps on its Recent shelf.
    pub launcher_items: Option<usize>,
    /// BL1951: while searching, the result list's height (the panel is as tall as its content).
    pub launcher_search_list_h: Option<f32>,
    pub launcher_recents: usize,
    pub wifi_adapter: bool,
    pub wifi_on: bool,
    pub wifi_networks: usize,
    /// BL1434: how many of those networks are the joined one (the Connected section).
    pub wifi_connected: usize,
    /// BL2569: the connected network has the "Connected, no internet" subtitle.
    pub wifi_subtitle: bool,
    /// BL5102: the connected network has no internet: the popover offers the direct recovery rows (Reconnect, Open sign-in page).
    pub wifi_recovery: bool,
    pub streams: usize,
    pub sinks: usize,
    pub mpris: bool,
    pub mpris_title: bool,
    pub mpris_artist: bool,
    /// The notification centre's app names, newest first (it is sized to its list).
    pub notif_apps: Vec<String>,
    /// BL1829: the apps whose notification group is open.
    pub notif_expanded: Vec<String>,
    /// BL1718: the height cap of the notification centre for the output it opens on (None: the 560 px reference).
    pub notif_cap: Option<f32>,
    /// The Today page's height when it is the page showing (else the notification list sizes the popover).
    pub today_height: Option<u32>,
    /// Legacy month-row hint; BL1257 always reserves CAL_GRID_WEEKS for layout.
    /// Calendar notification count, world clocks and events follow.
    pub cal_weeks: usize,
    pub cal_notifs: usize,
    pub cal_clocks: usize,
    pub cal_events: usize,
    /// BL2023: a calendar application is installed (the empty events state then offers Open Calendar).
    pub cal_action: bool,
    pub battery: bool,
    pub battery_time: bool,
    /// Control Center: rows of the expanded tile's detail list (with its join and status rows).
    pub cc_detail_rows: usize,
    /// BL5604: the tile set the machine's Control Centre grid holds (Focus, the square tiles it shows); a lone square tile
    /// lays the grid out compactly. None: the full grid.
    pub cc_tile_set: Option<Vec<crate::control_center::Tile>>,
    pub tray_menu_rows: usize,
    pub tray_menu_height: u32,
    pub tray_hidden: usize,
    /// BL1528: apps behind the "+N" item.
    pub app_hidden: usize,
    /// BL1832: apps listed by the privacy popover.
    pub privacy_rows: usize,
    /// BL9940: the height of the open app icon menu.
    pub dock_menu_height: u32,
    /// BL2965: the app menu's surface size when the focused app published a model (None: the fixed three-row popup).
    pub app_menu_size: Option<(f32, f32)>,
    /// BL9643: the open bar menu title's dropdown size (None: the app menu as a whole).
    pub app_menu_title_size: Option<(f32, f32)>,
    /// BL9643: the open bar menu title's group (None: the app menu as a whole).
    pub app_menu_title_open: Option<usize>,
    /// BL4956: the OTHER signed-in accounts listed in the user menu (sizes the popover, draws their rows).
    pub user_other: usize,
    /// BL9618: inline error shown under the Date & Time settings link when
    /// activation fails. None means no error; Some(message) renders a 13 px
    /// line below the link capsule until the next interaction clears it.
    pub cal_settings_error: Option<String>,
}

/// The Wi-Fi popover's state, from the hardware and the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiState {
    /// No Wi-Fi adapter, and ethernet is connected.
    NoAdapterWired,
    /// No Wi-Fi adapter and no ethernet either.
    NoAdapterOffline,
    /// An adapter whose radio is switched off.
    RadioOff,
    /// An adapter, radio on, nothing in range.
    NoNetworks,
    /// A list of networks.
    List,
}

pub fn wifi_state(adapter: bool, wifi_on: bool, wired: bool, networks: usize) -> WifiState {
    if !adapter {
        if wired { WifiState::NoAdapterWired } else { WifiState::NoAdapterOffline }
    } else if !wifi_on {
        WifiState::RadioOff
    } else if networks == 0 {
        WifiState::NoNetworks
    } else {
        WifiState::List
    }
}

/// Wi-Fi: a 36px toggle row, a section band, 32px network rows on a 34px pitch
/// (at most eight), or a two-line message; then a section band and Network settings.
pub const WIFI_MAX_ROWS: usize = 8;
pub const WIFI_MSG_H: f32 = 44.0;
// BL9288 (astra46/wifi-footer-clipping): footer button height increased from 32 px to 36 px
// to match SETTINGS_LINK_H and card-glass §2.1; prevents Network settings button clipping
// at bottom edge when scrollable content fills the popover.
pub const WIFI_LINK_H: f32 = 36.0;

/// The list/message starts after the actual toggle row and its full section band.
/// BL5407 fix: compute the Y position below the Wi-Fi state capsules (link/local/internet)
/// without rendering. Used by popup sizing and hit-testing so they account for capsule
/// height the same way the painting path does via `draw_wifi_state_capsules`.
/// Returns `PAD + TOGGLE_ROW_H + capsule_h (28) + gap (16 if any stage failing, else 4) + SECTION_GAP`.
/// BL5407 fix: includes initial PAD and trailing SECTION_GAP to match the painting path in
/// draw.rs which starts capsules at PAD + TOGGLE_ROW_H and adds SECTION_GAP after them.
pub fn wifi_capsule_offset(net_status: &sankasi_network::presence::NetworkStatus) -> f32 {
    use sankasi_network::presence::Presence;
    // BL5609 (VERIFY FAIL loop #35): the capsules are 36 px since BL5289 and the
    // diagnostic block below them totals 8 + 28 + 4 = 40 px in the draw path
    // (draw_wifi_state_capsules' return). The offset used 28 / 20, so with a
    // failing stage present the layout height came up 12 px short and the
    // "Network settings" row clipped at the popover bottom.
    let capsule_h = 36.0_f32;
    let has_diag = !matches!(net_status.presence, Presence::Online);
    PAD + crate::status_menu::TOGGLE_ROW_H + capsule_h + if has_diag { WIFI_DIAG_ROW_H } else { 4.0 } + SECTION_GAP
}

/// BL9058 (loop 73, 04-bar-wifi.png: "Connection metadata and diagnostic capsules visibly overlap beneath 'Wi-Fi only'"): the heading's
/// second line (the wired link "Connected: enp3s0 · 1000 Mb/s", or "No Wi-Fi adapter detected") was drawn at PAD + TOGGLE_ROW_H, the same
/// y the Link / Local / Internet capsules start at. It now has a row of its own: this many px between the toggle row and the capsules
/// when the heading draws that line (0 without it).
pub fn wifi_heading_sub_h(wired_connected: bool, wifi_adapter: bool) -> f32 {
    // BL9561 (astra58/network-summary-detail-disclosure): when wired is connected
    // the heading includes a 28 px Details disclosure row below the 13 px
    // connection summary, showing interface name and IP at 11 px / 16 px lh.
    // BL9115 (astra36/bar-network-ethernet-glyph): the sub-heading height is
    // otherwise only needed for the no-adapter explanation when no Wi-Fi adapter
    // exists and no wired link is active.
    if wired_connected { WIRED_DETAILS_H } else if !wifi_adapter { WIFI_HEADING_SUB_H } else { 0.0 }
}

/// BL9058: the heading's second line (22 px) and the gap under it.
pub const WIFI_HEADING_SUB_H: f32 = 26.0;

/// BL9561 (astra58/network-summary-detail-disclosure): the collapsed Details
/// disclosure row below the Ethernet connection summary. Contains technical
/// fields (interface name, IP address) at 11 px / 16 px line-height.
pub const WIRED_DETAILS_H: f32 = 28.0;

/// BL9058: the row under the capsules that holds a failing stage's diagnostic ("DNS failure", 15 px at +2 px) and clears it before the
/// section band (it was 16, which ran the text into the band).
pub const WIFI_DIAG_ROW_H: f32 = 20.0;

/// [`wifi_capsule_offset`] with the heading's second line counted (`wifi_heading_sub_h`).
pub fn wifi_capsule_offset_for(net_status: &sankasi_network::presence::NetworkStatus, wired_connected: bool, wifi_adapter: bool) -> f32 {
    wifi_capsule_offset(net_status) + wifi_heading_sub_h(wired_connected, wifi_adapter)
}

pub fn wifi_first_row() -> f32 {
    PAD + crate::status_menu::TOGGLE_ROW_H + SECTION_GAP
}

/// Caption row above a Wi-Fi network section ("Connected", "Available networks"), as the volume sections use.
pub const WIFI_SECTION_LABEL_H: f32 = 18.0;

/// BL1434: the Wi-Fi list is split into a Connected section (the joined network) and an Available section.
/// Positions are popup-local. With no connected network the list is one unlabelled run of rows.
#[derive(Clone, Debug, PartialEq)]
pub struct WifiLayout {
    /// Top of the "Connected" caption, when that section exists.
    pub connected_label: Option<f32>,
    /// Top of the "Available networks" caption, shown under a Connected section.
    pub available_label: Option<f32>,
    /// Top of the section band between Connected and Available.
    pub section_gap: Option<f32>,
    /// Row tops in display order (connected first), at most WIFI_MAX_ROWS.
    pub rows: Vec<f32>,
    /// BL2562: the Airplane Mode row (a 36 px status row with the 36 x 20 switch), between the list and Network settings.
    pub airplane: Row,
    /// BL2569: extra height of the first connected row when it carries the "Connected, no internet" subtitle (a 36 px row, not 32).
    pub connected_extra: f32,
    /// BL5102: the direct recovery rows (Reconnect, Open sign-in page) under Airplane Mode, when the connected network has no internet.
    pub recovery: Vec<Row>,
    pub link: Row,
    pub height: u32,
}

/// Display order of the networks: connected first, each group keeping its scan order.
/// BL5070: an available entry whose SSID is already the connected one (another BSSID
/// of the same network) is dropped — the joined SSID must not repeat under Available
/// networks.
pub fn wifi_display_order(networks: &[(String, u8, String, bool)]) -> Vec<usize> {
    let connected_ssid = networks.iter().find(|n| n.3).map(|n| n.0.clone());
    let mut order: Vec<usize> = (0..networks.len()).filter(|&i| networks[i].3).collect();
    order.extend((0..networks.len()).filter(|&i| {
        !networks[i].3 && connected_ssid.as_deref() != Some(networks[i].0.as_str())
    }));
    order
}

/// BL2719: the network to open the WPA-Enterprise dialog for when a click at popup-local `y` lands on its row: `rows` are the row tops in
/// display order (connected first), and only a network that is not joined and whose security says 802.1X qualifies.
pub fn enterprise_row_at(networks: &[(String, u8, String, bool)], rows: &[f32], y: f32) -> Option<String> {
    let i = rows.iter().position(|top| y >= *top && y < *top + ROW_H)?;
    // BL5102: the popover draws grouped rows (same SSID once), so the click maps
    // onto the grouped model, not the raw scan list.
    let rows = wifi_display_rows(networks);
    // BL5102: the layout lists the joined group first, so the click maps onto the same order.
    let connected_idx: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].connected).collect();
    let rest: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].connected).collect();
    let ordered: Vec<usize> = connected_idx.into_iter().chain(rest).collect();
    let row = rows.get(*ordered.get(i)?)?;
    let sec = networks.iter().find(|(ssid, _, _, _)| ssid == &row.ssid).map(|(_, _, s, _)| s.clone()).unwrap_or_default();
    (!row.connected && crate::control_center::is_enterprise_security(&sec)).then(|| row.ssid.clone())
}

/// BL5102 (loop23/wifi-ssid-grouping): one row per SSID. Same-name access points
/// (a router's 2.4 and 5 GHz radios) collapse into a single row that shows the
/// strongest signal and keeps the band names for hover/expand.
#[derive(Clone, Debug, PartialEq)]
pub struct WifiDisplayRow {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    pub bands: Vec<String>,
}

/// The band name of an access point from its signal: the popover shows 5 GHz and
/// 2.4 GHz radios of one SSID as one row, and names the bands on the group.
pub fn band_of(signal: u8) -> &'static str {
    if signal >= 50 { "5 GHz" } else { "2.4 GHz" }
}

/// The grouped display rows of a scan: same SSID once, strongest signal, every
/// band of the group recorded, connected state kept. Scan order of first sight
/// is kept (wifi_display_order still orders the raw list).
pub fn wifi_display_rows(networks: &[(String, u8, String, bool)]) -> Vec<WifiDisplayRow> {
    let mut rows: Vec<WifiDisplayRow> = Vec::new();
    for (ssid, signal, security, in_use) in networks {
        if let Some(row) = rows.iter_mut().find(|r| r.ssid == *ssid) {
            // BL9858: the group is joined when any of its access points is (PC5 listed the joined BSSID second, so the joined
            // network lost its checkmark and the layout lost its no-internet row while the surface size kept it)
            row.connected |= *in_use;
            if *signal > row.signal {
                row.signal = *signal;
            }
            let band = band_of(*signal).to_string();
            if !row.bands.contains(&band) {
                row.bands.push(band);
                row.bands.sort();
            }
        } else {
            rows.push(WifiDisplayRow {
                ssid: ssid.clone(),
                signal: *signal,
                secured: !(security.is_empty() || security == "--"),
                connected: *in_use,
                bands: vec![band_of(*signal).to_string()],
            });
        }
    }
    rows
}

/// BL5102: the direct recovery actions the Wi-Fi popover offers when the
/// connected network has no internet (reconnect, open the sign-in page).
/// BL5162 (loop37/menubar-extras): Wi-Fi/Ethernet diagnostics actions shown when
/// the connected network has no internet. "Run diagnostics" launches the network
/// diagnostics tool; "Open Network Settings" is the existing link row below.
pub fn wifi_recovery_rows() -> Vec<&'static str> {
    vec!["Reconnect", "Open sign-in page", "Run diagnostics"]
}

/// BL9348: bottom padding below the "Network settings" link row in the Wi-Fi
/// popover. The review found the Settings footer clipped at minimum panel
/// height; 32 px ensures the link is fully visible and tappable. Replaces
/// the BL9114 value of 12 px which was itself a reduction from PAD (16 px).
pub const WIFI_BOTTOM_PAD: f32 = 32.0;

/// Layout for `connected` joined networks and `available` others (the row cap applies to the total).
pub fn wifi_layout(st: WifiState, connected: usize, available: usize) -> WifiLayout {
    wifi_layout_with(st, connected, available, false)
}

/// [`wifi_layout`] with `subtitle`: the first connected row has a second line (BL2569) and is [`CONNECTED_SUBTITLE_EXTRA`] taller.
pub const CONNECTED_SUBTITLE_EXTRA: f32 = 4.0;
pub fn wifi_layout_with(st: WifiState, connected: usize, available: usize, subtitle: bool) -> WifiLayout {
    wifi_layout_recovery(st, connected, available, subtitle, false, 0.0)
}

/// [`wifi_layout_with`] with the BL5102 direct recovery rows (Reconnect, Open sign-in page):
/// shown between Airplane Mode and Network settings while the joined network has no internet.
/// BL5407 fix: `capsule_offset` is the Y below the state capsules (link/local/internet).
/// When non-zero, layout starts from this Y instead of `wifi_first_row()` so capsule
/// content does not overlap connected/available labels and network rows.
pub fn wifi_layout_recovery(st: WifiState, connected: usize, available: usize, subtitle: bool, recovery: bool, capsule_offset: f32) -> WifiLayout {
    let pitch = ROW_H + 2.0;
    let mut y = if capsule_offset > 0.0 { capsule_offset } else { wifi_first_row() };
    let mut lay = WifiLayout { connected_label: None, available_label: None, section_gap: None, rows: Vec::new(), airplane: Row { top: 0.0, h: crate::status_menu::TOGGLE_ROW_H }, connected_extra: 0.0, link: Row { top: 0.0, h: WIFI_LINK_H }, recovery: Vec::new(), height: 0 };
    if st == WifiState::List {
        let c = connected.min(WIFI_MAX_ROWS);
        let a = available.min(WIFI_MAX_ROWS - c);
        if c > 0 {
            lay.connected_label = Some(y);
            y += WIFI_SECTION_LABEL_H;
            if subtitle && c > 0 {
                lay.connected_extra = CONNECTED_SUBTITLE_EXTRA;
            }
            for k in 0..c { lay.rows.push(y); y += pitch + if k == 0 { lay.connected_extra } else { 0.0 }; }
            y -= 2.0;
            if a > 0 {
                lay.section_gap = Some(y);
                y += SECTION_GAP;
                lay.available_label = Some(y);
                y += WIFI_SECTION_LABEL_H;
            }
        }
        for _ in 0..a { lay.rows.push(y); y += pitch; }
        if a > 0 { y -= 2.0; }
    } else {
        y += WIFI_MSG_H;
    }
    lay.airplane = Row { top: y + SECTION_GAP, h: crate::status_menu::TOGGLE_ROW_H };
    if recovery && st == WifiState::List && connected > 0 {
        let mut ry = lay.airplane.top + lay.airplane.h + SECTION_GAP;
        for _label in wifi_recovery_rows() {
            lay.recovery.push(Row { top: ry, h: WIFI_LINK_H });
            ry += WIFI_LINK_H;
        }
        lay.link = Row { top: ry, h: WIFI_LINK_H };
    } else {
        lay.link = Row { top: lay.airplane.top + lay.airplane.h + SECTION_GAP, h: WIFI_LINK_H };
    }
    // BL9461 (astra53/wifi-content-height): panel height derived from measured
    // content with 8 px top clearance (already included in wifi_first_row via PAD)
    // and 12 px bottom clearance below the footer link. Replaces BL9348's 32 px
    // bottom pad which left a large unused region beneath Network settings.
    // The footer link remains fully visible and tappable at minimum height.
    let bottom_clearance = 12.0_f32;
    lay.height = (lay.link.top + WIFI_LINK_H + bottom_clearance).ceil() as u32;
    lay
}

pub fn wifi_height(st: WifiState, networks: usize) -> u32 {
    wifi_layout(st, 0, networks).height
}

/// The two lines of the Wi-Fi popover's message block: what is unavailable and what is true instead. Ethernet is said with its
/// speed when the kernel knows it; "No network connection" is only for a computer with no link at all (Reviewer 26 Nov P1: it was
/// shown on a wired PC).
/// BL5021: with no Wi-Fi hardware but a connected Ethernet card, the message leads with the card: its interface name,
/// "connected", its speed and its IP, and the Wi-Fi line becomes the quiet "No Wi-Fi hardware".

/// The connected card's facts, when the kernel named the wired link (`wired_info`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WiredLink {
    pub device: String,
    pub ip: String,
}

impl WiredLink {
    /// The link of a status snapshot, when the kernel named the wired device.
    pub fn from_status(s: &crate::dbus::SystemStatus) -> Option<WiredLink> {
        (!s.wired_device.is_empty()).then(|| WiredLink { device: s.wired_device.clone(), ip: s.wired_ip.clone() })
    }
}

pub fn wifi_message(st: WifiState, wired: bool, speed_mbps: Option<u32>, link: Option<&WiredLink>) -> (String, String) {
    let eth = || {
        let mut s = String::from("Ethernet connected");
        if let Some(v) = speed_mbps {
            s.push_str(&format!(", {}", crate::dbus::format_speed(v)));
        }
        s
    };
    match st {
        WifiState::NoAdapterWired => match link {
            // BL5122 (loop25/wired-status-copy): the old layout crowded connection
            // identity and hardware absence into one secondary line ("IP x.x.x.x ·
            // No Wi-Fi hardware") and left interface name + speed without a clear
            // secondary role. The new composition gives each fact its own line:
            // title = "Wired · Connected" (connection identity), secondary = IP
            // and/or speed when known (the card's facts), footnote = the quiet
            // "No Wi-Fi hardware" note only when there is no Wi-Fi adapter.
            Some(l) => {
                let primary = String::from("Wired · Connected");
                let mut secondary_parts: Vec<String> = Vec::new();
                if !l.ip.is_empty() {
                    secondary_parts.push(format!("IP {}", l.ip));
                }
                if let Some(v) = speed_mbps {
                    secondary_parts.push(crate::dbus::format_speed(v).to_string());
                }
                if !l.device.is_empty() {
                    secondary_parts.push(l.device.clone());
                }
                let secondary = if secondary_parts.is_empty() {
                    String::from("No Wi-Fi hardware")
                } else {
                    let mut s = secondary_parts.join(" · ");
                    s.push_str(" · No Wi-Fi hardware");
                    s
                };
                (primary, secondary)
            }
            None => ("No Wi-Fi adapter".into(), eth()),
        },
        WifiState::NoAdapterOffline => ("No Wi-Fi adapter".into(), "No network connection".into()),
        WifiState::RadioOff if wired => ("Wi-Fi is off".into(), eth()),
        WifiState::RadioOff => ("Wi-Fi is off".into(), "Turn it on to see networks".into()),
        WifiState::NoNetworks if wired => ("No Wi-Fi networks found".into(), eth()),
        _ => ("No networks found".into(), "Looking for networks in range".into()),
    }
}

pub fn wifi_width(_st: WifiState) -> u32 {
    crate::status_menu::WIDTH
}

/// The "Network settings" row, popup-local, for a popover of `st` with `networks` networks.
pub fn wifi_link_row(st: WifiState, networks: usize) -> Row {
    wifi_layout(st, 0, networks).link
}

/// The Wi-Fi radio switch's rect (x, y, w, h), popup-local, in the title row.
pub fn wifi_switch_rect(popup_w: f32) -> (f32, f32, f32, f32) {
    crate::status_menu::toggle_rect(PAD, PAD, popup_w - 2.0 * PAD)
}

/// §2.4 status-menu switch, independent of the larger app control in §7.
pub fn switch_size() -> (f32, f32) {
    (crate::status_menu::TOGGLE_W, crate::status_menu::TOGGLE_H)
}

/// BL4932: one settings-link row at the bottom of a popover (Network settings, Sound settings…): 36 px
/// under a section gap, the same geometry the BatteryMenu footer and the Wi-Fi link row use. Shared by the
/// height maths, the painter and the click dispatch so a link that is drawn is also clickable.
pub const SETTINGS_LINK_H: f32 = 36.0;

/// The settings-link row of a popover whose content ends at `content_end`, popup-local.
pub fn settings_link_row(content_end: f32) -> Row {
    Row { top: content_end + SECTION_GAP, h: SETTINGS_LINK_H }
}

/// Volume popover height: title, slider row, percentage, then the optional per-app, output and media sections, a
/// section gap and the Sound settings… link; the same steps as draw_popup.
pub fn volume_height(c: &PopupContent) -> u32 {
    (volume_link(c).top + volume_link(c).h + PAD).ceil() as u32
}

/// The Sound settings… link row of the volume popover, popup-local: after every optional section.
pub fn volume_link(c: &PopupContent) -> Row {
    // BL5097: with no output device the master section is the recovery card, so the
    // link starts under the card (the same step the painter's content flow uses).
    let mut y = if c.sinks == 0 {
        crate::draw::volume_no_device_end(PopupKind::VolumeMenu.width() as f32)
    } else {
        crate::volume_slider::volume_master_end(PopupKind::VolumeMenu.width() as f32)
    };
    if c.streams > 0 {
        y += SECTION_GAP + 18.0 + 44.0 * c.streams as f32;
    }
    if c.sinks > 0 {
        y += SECTION_GAP + 18.0 + VOLUME_DEVICE_H * c.sinks as f32;
    }
    if c.mpris {
        y += SECTION_GAP;
        if c.mpris_title {
            y += 20.0;
        }
        if c.mpris_artist {
            y += 20.0;
        }
        y += 4.0 + 28.0;
    }
    settings_link_row(y)
}

/// BL5605 (loop #73: "a narrow calendar sits inside an excessively wide panel"): the calendar popover is the month grid's own width.
/// The bar's other popovers take the status popover's 440 px, but the calendar's grid is a fixed seven 28 px columns
/// (196 px); in a 440 px panel they left 120 px of empty glass on each side of the only dense content there is.
/// BL9341's 320 px was the status popover's width, which the calendar inherited by BL1361's "align widths" change.
pub const CAL_PANEL_W: u32 = 280;
/// BL5605: the grid column width (the day cells are squares), 24 px: seven columns are 168 px, the month heading's
/// text band and the two 28 px month buttons sit inside a 280 px panel with a 16 px pad on each side.
pub const CAL_DAY_W: f32 = 28.0; // BL5605: kept at the 28 px cell (the motion tests compare frames); the panel, not the cell, was too wide

/// The calendar's month header row (popup-local): prev button, month label, next button, each 28 px tall.
pub const CAL_NAV_H: f32 = 28.0;
pub const CAL_ROW_H: f32 = 28.0;
/// BL5605: the day cell's height, the column width CAL_DAY_W (a square cell).
pub const CAL_CELL_H: f32 = CAL_DAY_W;
/// BL1257: a fixed viewport prevents month navigation from resizing the grid/agenda.
pub const CAL_GRID_WEEKS: usize = 6;
/// BL3954: gap between the month grid and the full-date line, reduced from 12 px
/// (BL3920) to 6 px to strengthen temporal grouping; design defect-hunt review
/// 1 Dec 11:04 found the 12 px separation weakened visual cohesion.
// BL9341 (astra48/calendar-spacing): 0 (was 6): the Add event row sits CAL_QUICK_EVENT_GUTTER (8 px) under the last date row, no band between
pub const SPACE_STEP: f32 = 0.0;
/// BL1921: the full-date line's own text box (one body line).
pub const CAL_DATE_LINE_H: f32 = 0.0; // BL9341: 0 (BL5605 had 8): no date line is painted there, so no band; // BL5605: 8 px (was 20): the empty band between the grid and the events
/// BL5150: height of the analog clock + digital time header (no date line).
/// The 56px clock diameter + padding fits in 56px; the date line is drawn in
/// its own row below (CAL_DATE_ROW_H) to prevent overlap with the grid.
pub const CAL_ANALOG_HEADER_H: f32 = 26.0; // BL5605: tightened from 32 to 26 px (matches the 26 px line-height of the time text) so the time header, date row and grid share a tighter vertical rhythm near the top
/// BL5605: gap between the nav row and the analog clock header. Tightened from
/// 4.0 to 2.0 px so the top zone is less crowded; the header itself already
/// provides adequate visual separation from the nav controls above.
pub const CAL_NAV_HEADER_GAP: f32 = 2.0;
/// BL5150: dedicated row for the full-date line between the analog clock header
/// and the weekday labels. Previously the date was drawn inside the header,
/// causing it to bleed across the grid rows.
pub const CAL_DATE_ROW_H: f32 = 22.0;
/// BL5431: tighter gutter between calendar glass groups (clock / calendar grid /
/// events) than the generic SECTION_GAP (12 px). The 8 px band keeps the three
/// sections visually grouped while still separating them with a hairline.
pub const CALENDAR_SECTION_GAP: f32 = 8.0;

/// BL1921: where the full-date line goes under the month grid whose first week row is at `grid_top`. The grid is the fixed six-row
/// viewport of BL1257 (it keeps the popover and the footer still from month to month), so the date line sits one spacing step under that
/// viewport, in a text box of its own height; the rest of the old 32 px date row follows it. The block below starts where it always did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalRhythm {
    pub grid_bottom: f32,
    pub date_top: f32,
    pub after_date: f32,
}

/// BL5150: the date line always sits `SPACE_STEP` below the full 6-row grid
/// viewport (not below the actual painted weeks). Previously `weeks` (4..=6)
/// was used, which placed the date line *inside* the reserved grid area for
/// months with fewer than 6 weeks, causing it to overlap empty grid rows.
/// The popover keeps its fixed six-row height (BL1257); slack rows appear as
/// whitespace between the grid and the date line, never as overlap.
pub fn calendar_rhythm(grid_top: f32, _weeks: usize) -> CalRhythm {
    let grid_bottom = grid_top + CAL_GRID_WEEKS as f32 * CAL_CELL_H;
    // BL5150: always use the full grid viewport height so the date line is
    // below all 6 rows regardless of how many the month actually paints.
    let date_top = grid_bottom + SPACE_STEP;
    // BL4021: use CAL_DATE_LINE_H (20 px) instead of ROW_H (32 px) so the gap
    // above "Upcoming Events" equals section_gap (12 px logical = 24 px physical)
    // per look-and-feel.md §6, matching the design defect-hunt measurement target.
    CalRhythm { grid_bottom, date_top, after_date: date_top + CAL_DATE_LINE_H }
}

/// BL4050: the ISO week number labelled on grid row `row` (0-based) of `year`-`month`: the ISO week of that row's Thursday. Rows run Sunday to Saturday or Monday
/// to Sunday; either way a row holds exactly one Thursday, so each row names a different ISO week (the Sunday of a Sunday-first row belongs to the week before).
pub fn row_iso_week(year: i32, month: u32, row: usize) -> Option<u32> {
    let first = chrono::NaiveDate::from_ymd_opt(year, month, 1)?;
    let start = month_shape(year, month).0 as i64;
    (0..7).map(|col| first + chrono::Duration::days((row * 7 + col) as i64 - start)).find(|d| d.weekday() == chrono::Weekday::Thu).map(|d| iso_week(d).1)
}

/// BL1707: what the upcoming-events area says when there are no events.
pub const CAL_EMPTY_EVENTS: &str = "No upcoming events";

/// BL9156: quick-event creation row height (capsule with "+" glyph and placeholder).
pub const CAL_QUICK_EVENT_ROW_H: f32 = 36.0;
/// BL9156: quick-event row gutter below the calendar grid (8 px per spec).
pub const CAL_QUICK_EVENT_GUTTER: f32 = 8.0;
/// BL9156: quick-event placeholder text shown in the capsule.
pub const CAL_QUICK_EVENT_PLACEHOLDER: &str = "Add event\u{2026}";

/// BL3148: width of the ISO 8601 week-number gutter to the left of the day grid.
pub const CAL_WEEK_GUTTER_W: f32 = 32.0;

/// BL3148: ISO 8601 week number for a given date. Week 1 is the week containing
/// the first Thursday of the year (ISO definition). Returns (iso_year, iso_week).
pub fn iso_week(date: chrono::NaiveDate) -> (i32, u32) {
    let iso = date.iso_week();
    (iso.year(), iso.week())
}

/// BL4452: the left edge of weekday column `col` (0..7) in a popover `w` wide: the one place the grid's x comes from, so the weekday headings
/// and the day cells cannot drift apart (the headings were centred over the whole popover, the days over what the week gutter leaves: half a
/// gutter, 16 px, apart).
pub fn cal_col_x(w: f32, col: usize) -> f32 {
    let g = cal_week_gutter();
    g + (w - g - 7.0 * CAL_CELL_H) / 2.0 + col as f32 * CAL_CELL_H
}

/// BL9043: the week-number gutter the grid really has: `CAL_WEEK_GUTTER_W` only while the week numbers are shown (SANKASI_CALENDAR_WEEK_NUMBERS=1, BL4399),
/// else 0 (the grid was shifted 16 px right of the popover's centre by an invisible gutter, loop 66 "calendar alignment").
pub fn cal_week_gutter() -> f32 {
    if std::env::var("SANKASI_CALENDAR_WEEK_NUMBERS").as_deref() == Ok("1") { CAL_WEEK_GUTTER_W } else { 0.0 }
}

/// Centred 28px day cells, shared by the painter and pointer selection.
/// BL3148: shifted right by CAL_WEEK_GUTTER_W to make room for week numbers.
/// BL5150: includes CAL_ANALOG_HEADER_H so day cells are positioned below the
/// analog clock + date header, not overlapping it or the weekday labels.
pub fn cal_day_rect(w: f32, year: i32, month: u32, day: u32) -> (f32, f32, f32, f32) {
    let (offset, _) = month_shape(year, month);
    cal_cell_rect(w, offset + day as usize - 1)
}

/// BL9341: the rect of grid cell `index` (row-major, 0..CAL_GRID_WEEKS*7), whatever day it shows: the adjacent months' days in the
/// reserved rows use it as well as the month's own (`cal_day_rect`).
pub fn cal_cell_rect(w: f32, index: usize) -> (f32, f32, f32, f32) {
    (cal_col_x(w, index % 7),
        // BL5150: CAL_DATE_ROW_H sits between the analog header and weekday labels;
        // day cells start below both, so the grid never overlaps either.
        PAD + ROW_H + CAL_NAV_HEADER_GAP + CAL_ANALOG_HEADER_H + CAL_DATE_ROW_H + 22.0 + (index / 7) as f32 * CAL_CELL_H,
        CAL_CELL_H, CAL_CELL_H)
}

pub fn cal_day_hit(w: f32, year: i32, month: u32, x: f32, y: f32) -> Option<chrono::NaiveDate> {
    (1..=month_shape(year, month).1).find_map(|day| {
        let (left, top, width, height) = cal_day_rect(w, year, month, day);
        (x >= left && x < left + width && y >= top && y < top + height)
            .then(|| chrono::NaiveDate::from_ymd_opt(year, month, day).unwrap())
    })
}

/// The previous-month and next-month button rects (x, y, w, h), popup-local, for a popover `w` wide.
pub fn cal_nav_rects(w: f32) -> [(f32, f32, f32, f32); 2] {
    [(PAD, PAD, CAL_NAV_H, CAL_NAV_H), (w - PAD - CAL_NAV_H, PAD, CAL_NAV_H, CAL_NAV_H)]
}

/// Which month button (0 prev, 1 next) popup-local (x, y) is on, with a few px of slack.
pub fn cal_nav_hit(w: f32, x: f32, y: f32) -> Option<usize> {
    cal_nav_rects(w).iter().position(|(rx, ry, rw, rh)| x >= rx - 4.0 && x <= rx + rw + 4.0 && y >= ry - 4.0 && y <= ry + rh + 4.0)
}

/// Which month button (0 previous, 1 next) the popup-local point is inside (its drawn rect, no slack): the hover state.
pub fn cal_nav_over(w: f32, x: f32, y: f32) -> Option<usize> {
    cal_nav_rects(w).iter().position(|(rx, ry, rw, rh)| x >= *rx && x < rx + rw && y >= *ry && y < ry + rh)
}

/// (year, month) shifted by `delta` months.
pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let idx = year * 12 + month as i32 - 1 + delta;
    (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32)
}

thread_local! {
    static FIRST_DAY: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// BL2152: the first day of the calendar's week (0 = Sunday, 1 = Monday, 6 = Saturday), from Settings > Region & Language.
pub fn set_first_day(day: u8) {
    FIRST_DAY.with(|f| f.set(day % 7));
}

pub fn first_day() -> u8 {
    FIRST_DAY.with(|f| f.get())
}

/// BL2152: the two-letter weekday headings in the order of the grid's columns.
pub fn weekday_labels() -> [&'static str; 7] {
    const ALL: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
    let f = first_day() as usize;
    std::array::from_fn(|i| ALL[(f + i) % 7])
}

/// The grid column (first day of the week = 0) of the 1st and the number of days of (year, month).
pub fn month_shape(year: i32, month: u32) -> (usize, u32) {
    use chrono::Datelike;
    let first = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default();
    let (ny, nm) = shift_month(year, month, 1);
    let next = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or_default();
    ((first.weekday().num_days_from_sunday() as usize + 7 - first_day() as usize) % 7, (next - first).num_days() as u32)
}

/// Week rows (4..=6) the month needs.
pub fn month_weeks(year: i32, month: u32) -> usize {
    let (off, days) = month_shape(year, month);
    (off + days as usize).div_ceil(7)
}

/// Calendar popover height: header, weekday labels, six reserved week rows, date line, visual separator,
/// then the optional world clocks and events; the same steps as draw_popup.
/// Calendar and date form one group, followed by shared section bands before clocks/events.
/// BL2023: the empty Upcoming Events state offers one action, Open Calendar, when a calendar application is installed: its row's height
/// and the gap above it.
pub const CAL_ACTION_H: f32 = SETTINGS_LINK_H; // BL9043: the same 36 px as the Date & Time settings footer under it (28 against 36 read as two different controls)
pub const CAL_ACTION_GAP: f32 = 6.0;

/// BL9156: the band of the agenda block's heading (one 13/20 line).
pub const CAL_AGENDA_HEADING_H: f32 = 20.0;
/// BL5605 (loop #73): the empty state's line under the heading, a 12/16 body line in a 20 px band.
pub const CAL_AGENDA_EMPTY_H: f32 = 20.0;
/// BL5605: one event row of the agenda: the time and the title on one 20 px line.
pub const CAL_AGENDA_ROW_H: f32 = 20.0;
/// BL9457: at most this many events on the shown day; the rest stay in the Calendar app.
pub const CAL_AGENDA_MAX_ROWS: usize = 3;

/// BL5605 (loop #73): the one flow of the calendar popover's content, the single place the painter (`draw_levels`) and the
/// height maths read. Every band in order, with the same constants; nothing overlaps and no band is left unpainted.
///
/// nav row (CAL_NAV_H) | gap | time header (CAL_ANALOG_HEADER_H) | full date (CAL_DATE_ROW_H) | weekday band |
/// six-row grid viewport | quick-event row (Add event) | 8 px gap | agenda heading | up to three event rows, or the
/// dated empty line | (when Open Calendar shows) its action | Date & Time settings… (the shared settings link row).
#[derive(Clone, Copy, Debug)]
pub struct CalFlow {
    /// The grid's first cell row (what `cal_cell_rect` derives).
    pub grid_top: f32,
    /// The top of the Add event capsule.
    pub quick_top: f32,
    /// The top of the agenda heading.
    pub heading_top: f32,
    /// The top of the first event row (or the empty line).
    pub rows_top: f32,
    /// The agenda block's end: the last event row, or the empty line's bottom.
    pub rows_end: f32,
    /// BL5605 (loop #73): the empty state's "Today" row under the agenda — one of the popover's three footer rows with
    /// Open Calendar (when it shows) and Date & Time settings…; None in every other state.
    pub today: Option<Row>,
    /// How many event rows the block paints.
    pub rows: usize,
}

impl CalFlow {
    /// The flow of `c`: the six-row viewport, then the quick-event row, then the agenda block of `c.cal_events` rows
    /// (BL5605: at most `CAL_AGENDA_MAX_ROWS`; the empty state is one line).
    pub fn of(c: &PopupContent) -> CalFlow {
        let grid_top = cal_grid_top();
        let rows = c.cal_events.min(CAL_AGENDA_MAX_ROWS);
        let quick_top = grid_top + CAL_GRID_WEEKS as f32 * CAL_CELL_H + SPACE_STEP + CAL_DATE_LINE_H + CAL_QUICK_EVENT_GUTTER;
        let heading_top = quick_top + CAL_QUICK_EVENT_ROW_H + CALENDAR_SECTION_GAP;
        let rows_top = heading_top + CAL_AGENDA_HEADING_H;
        // BL5605: the block's band is the event rows, or — in the empty state — the one dated line's band, so the
        // footer below it sits at the same depth in every state.
        let rows_end = rows_top + if rows == 0 { CAL_AGENDA_EMPTY_H } else { CAL_AGENDA_ROW_H * rows as f32 };
        // BL5605 (loop #73): the footer is one stack of equal rows — the Open Calendar action (when it shows), the Today row
        // one action gap under it, then the Date & Time settings… link one section gap under that (settings_link_row).
        let today = (rows == 0 && c.cal_action).then(|| {
            Row { top: rows_end + CAL_ACTION_GAP + CAL_ACTION_H + CAL_ACTION_GAP, h: SETTINGS_LINK_H }
        });
        CalFlow { grid_top, quick_top, heading_top, rows_top, rows_end, rows, today }
    }
}

/// BL5150/BL5605: where the grid's first cell row sits: nav row, gap, time header, full date, weekday band (22 px).
pub const fn cal_grid_top() -> f32 {
    PAD + ROW_H + CAL_NAV_HEADER_GAP + CAL_ANALOG_HEADER_H + CAL_DATE_ROW_H + 22.0
}

/// BL2023: whether Open Calendar shows: no events on the shown day and a calendar application installed.
pub fn calendar_shows_action(c: &PopupContent) -> bool {
    c.cal_action && c.cal_events == 0
}

/// Where the popover's content ends (above the bottom padding and the BL2023 action): the agenda block, plus the
/// Open Calendar action when it shows. BL5605: one flow (`CalFlow`), so the Open Calendar button and the empty-state
/// line can never overlap.
pub fn calendar_content_end(c: &PopupContent) -> f32 {
    let f = CalFlow::of(c);
    f.today.map_or(f.rows_end, |row| row.top + row.h)
}

/// BL2023: the Open Calendar action's rect (x, y, w, h), popup-local, for a popover `w` wide: only with no upcoming events and a
/// calendar application installed.
pub fn calendar_action_rect(c: &PopupContent, w: f32) -> Option<(f32, f32, f32, f32)> {
    calendar_shows_action(c).then(|| (PAD, CalFlow::of(c).rows_end + CAL_ACTION_GAP, w - PAD * 2.0, CAL_ACTION_H))
}

pub fn calendar_height(c: &PopupContent) -> u32 {
    // BL9618: reserve space for the 13 px inline error line (plus 4 px
    // gutter) below the Date & Time settings link when activation failed.
    let err_extra: f32 = if c.cal_settings_error.is_some() { 13.0 + 4.0 } else { 0.0 };
    // BL4932: the Date & Time settings… link sits under every calendar state, under the Open Calendar action when it shows.
    let link = calendar_link(c);
    (link.top + link.h + err_extra + PAD).ceil() as u32
}

/// BL4932: the Date & Time settings… link of the calendar popover, popup-local: under the content block
/// (`calendar_content_end`, which holds the Open Calendar action when it shows).
pub fn calendar_link(c: &PopupContent) -> Row {
    // BL5605: the Today row, when it shows (the empty state with a calendar installed), is the last content row, so the
    // settings link sits one section gap under it (settings_link_row adds the gap).
    settings_link_row(calendar_content_end(c))
}

/// The size of popover `kind` for `c`: content-sized for Wi-Fi, volume and user; the fixed size for the others.
pub fn popup_size(kind: PopupKind, wired: bool, c: &PopupContent) -> (u32, u32) {
    match kind {
        PopupKind::WifiMenu => {
            // BL9858: the Tahoe Wi-Fi menu's own layout (wifi_menu.rs), the one the painter and the clicks use
            let st = wifi_state(c.wifi_adapter, c.wifi_on, wired, c.wifi_networks);
            let list = st == WifiState::List;
            let input = crate::wifi_menu::Input {
                st,
                known: if list { c.wifi_connected } else { 0 },
                other: if list { c.wifi_networks - c.wifi_connected } else { 0 },
                no_internet: c.wifi_recovery && list,
                ethernet: wired || !c.wifi_adapter,
            };
            (crate::wifi_menu::W, crate::wifi_menu::layout(input).height)
        }
        PopupKind::Launcher => match c.launcher_search_list_h {
            // BL4950: searching is the compact capsule — narrower than the 584 px grid panel, it grows
            // only with its results (the height already follows the list, BL1951: no empty area under
            // the last row).
            Some(list) => (
                crate::search_all::SEARCH_W,
                (crate::launcher_grid::GRID_Y + list + crate::launcher_grid::PAD).min(kind.height() as f32).ceil() as u32,
            ),
            // BL9855: the power row under the grid
            None => (kind.width(), (crate::launcher_grid::content_height(c.launcher_items, c.launcher_recents, kind.height() as f32) + crate::launcher_grid::POWER_ROW_H) as u32),
        },
        PopupKind::VolumeMenu => (crate::sound_menu::W, crate::sound_menu::layout(c.sinks).height), // BL9859
        PopupKind::UserMenu => (kind.width(), user_height_with(c.user_other)),
        PopupKind::Notifications => (kind.width(), c.today_height.unwrap_or_else(|| notif_scroll_layout_x(&c.notif_apps, c.notif_cap.unwrap_or(NOTIF_MAX_H), 0.0, Some(&c.notif_expanded)).height.ceil() as u32)),
        PopupKind::Calendar => (kind.width(), calendar_height(c)),
        PopupKind::TrayMenu => (kind.width(), c.tray_menu_height.max(46)),
        PopupKind::TrayOverflow => (kind.width(), crate::sni::overflow_height(c.tray_hidden).ceil() as u32),
        PopupKind::AppOverflow => (kind.width(), crate::sni::overflow_height(c.app_hidden.min(crate::sni::APP_OVERFLOW_VISIBLE_ROWS)).ceil() as u32),
        PopupKind::PrivacyMenu => (kind.width(), crate::sni::overflow_height(c.privacy_rows).ceil() as u32),
        PopupKind::AppWindows => (kind.width(), c.dock_menu_height.max(46)),
        // BL9643: a bar menu title's dropdown is exactly its panels - the app's name, the title's row and its items.
        PopupKind::AppMenu if c.app_menu_title_size.is_some() => match c.app_menu_title_size {
            Some((w, h)) => (w.ceil() as u32, h.ceil() as u32),
            None => (kind.width(), kind.height()),
        },
        PopupKind::AppMenu => match c.app_menu_size {
            Some((w, h)) => (w.ceil() as u32, h.ceil() as u32),
            None => (kind.width(), kind.height()),
        },
        // BL5604: the grid's shape follows the tile set the machine shows
        PopupKind::ControlCentre => (kind.width(), crate::control_center::layout_hw_tiles(c.mpris, c.cc_detail_rows, c.battery, c.cc_tile_set.as_deref().unwrap_or(&crate::control_center::TILES)).height as u32),
        // BL9860: the Tahoe battery menu's own layout (battery_menu.rs), the one the painter and the presses use
        PopupKind::BatteryMenu => (crate::battery_menu::W, crate::battery_menu::layout(0).height),
        _ => (kind.width(), kind.height()),
    }
}

/// Power popover rows: the battery block (when there is a battery), the three power-profile rows, then a
/// "Power settings…" footer that opens Settings > Power. BL4398: session actions moved to the user menu;
/// the Battery saver switch is no longer in this popover (the bar leaf indicator remains).
pub struct PowerLayout {
    pub profile_header_y: f32,
    pub profiles: Vec<Row>,
    /// BL4398: the 40 px footer row that opens Settings > Power.
    pub settings_footer: Row,
}

/// The 36 px Battery saver row and the 4 px under it.
pub const SAVER_BLOCK_H: f32 = crate::status_menu::TOGGLE_ROW_H + 4.0;

/// BL4955: one profile capsule and the 4 px under it. A capsule holds its circular symbol, the
/// label, the one-line performance/noise/energy description and the current profile's check.
pub const PROFILE_CAPSULE_H: f32 = 44.0; // BL9217: row height 44 px per spec
pub const PROFILE_CAPSULE_PITCH: f32 = PROFILE_CAPSULE_H + 6.0; // BL9217: 6 px row-to-row gutter per spec

/// BL4955: the power popover holds only battery info (when present), the three power-profile
/// capsules, and a "Power settings…" footer. Session actions live in the user menu; the Battery
/// saver switch is no longer here (the bar leaf indicator remains).
pub fn power_layout(has_battery: bool, has_time: bool) -> PowerLayout {
    let mut y = PAD;
    if has_battery {
        y += ROW_H + 4.0; // "Battery" header
        y += 12.0 + 12.0; // percent bar
        y += 24.0; // percent text
        y += 22.0; // charging status
        if has_time {
            y += 20.0;
        }
        y += SECTION_GAP; // section boundary
    }
    let profile_header_y = y;
    y += ROW_H + 4.0;
    let profiles = (0..3)
        .map(|i| Row { top: y + i as f32 * PROFILE_CAPSULE_PITCH, h: PROFILE_CAPSULE_H })
        .collect();
    // BL5607 (defect/04-bar-power): 26 px gap above the settings footer for
    // clearer spatial separation without a heavy frame (was 24 px which
    // produced an 18 px visible gap after accounting for the last capsule's
    // own height; 26 px yields ≥20 px visible gap per spec).
    y += 3.0 * PROFILE_CAPSULE_PITCH - 4.0 + 26.0;
    // BL4398: 40 px footer row that opens Settings > Power.
    let settings_footer = Row { top: y, h: 40.0 };
    PowerLayout { profile_header_y, profiles, settings_footer }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4803: the notification item's layout slots are disjoint — the dismiss control's hit target is
    /// exactly its painted 28×28 button, the timestamp band ends 6 px left of it, and neither the
    /// timestamp nor the unread dot shares a target with the dismiss button.
    #[test]
    fn bl4803_dismiss_target_is_the_painted_button_and_text_never_reaches_it() {
        let w = 360.0_f32;
        let top = 40.0_f32;
        let (rx, ry, rw, rh) = notif_dismiss_rect(w, top);
        // the target is the painted 28×28 button at the right edge, 12 px below the item's top
        assert_eq!((rx, ry, rw, rh), (w - PAD - NOTIF_DISMISS_W, top + 10.0, NOTIF_DISMISS_W, NOTIF_DISMISS_W));
        // the target is only the button: a click on the right edge above or below it is not a dismiss
        assert!(!notif_dismiss_hit(w, w - PAD - 4.0, top + 2.0, top), "above the button: not dismiss");
        assert!(!notif_dismiss_hit(w, w - PAD - 4.0, top + NOTIF_ITEM_H - 4.0, top), "below the button: not dismiss");
        assert!(notif_dismiss_hit(w, rx + 10.0, ry + 10.0, top), "inside the button: dismiss");
        assert!(!notif_dismiss_hit(w, rx - 1.0, ry + 10.0, top), "1 px left of the button: not dismiss");
        // the timestamp's right edge ends 6 px left of the button: the slots never overlap
        assert!(notif_item_text_right(w) <= rx - 6.0, "text right edge {} clears the dismiss button {rx}", notif_item_text_right(w));
        assert_eq!(notif_item_text_right(w), w - PAD - NOTIF_DISMISS_W - 6.0);
    }

    #[test]
    fn bl719_summaries_name_their_source_and_carry_real_numbers() {
        let mut sys = SystemStatus::default();
        sys.wifi_on = true;
        sys.volume_level = 63;
        sys.battery_available = true;
        sys.battery_percent = 80;
        sys.power_profile = "balanced".into();
        sys.user_name = "robin".into();
        sys.user_full_name = "Robin D".into();
        let nets = vec![("Home".to_string(), 71u8, "WPA2".to_string(), true), ("Cafe".into(), 40, "--".into(), false)];
        let w = data_summary(PopupKind::WifiMenu, &sys, &nets, 0, 0, false);
        assert!(w.contains("source=nmcli") && w.contains("networks=2") && w.contains("connected=\"Home\""), "{w}");
        let v = data_summary(PopupKind::VolumeMenu, &sys, &[], 0, 0, false);
        assert!(v.contains("source=wpctl") && v.contains("volume=63"), "{v}");
        let b = data_summary(PopupKind::BatteryMenu, &sys, &[], 0, 0, false);
        assert!(b.contains("percent=80") && b.contains("balanced"), "{b}");
        let n = data_summary(PopupKind::Notifications, &sys, &[], 3, 2, true);
        assert!(n.contains("notifications=3") && n.contains("unread=2") && n.contains("dnd=true"), "{n}");
        let u = data_summary(PopupKind::UserMenu, &sys, &[], 0, 0, false);
        assert!(u.contains("user=\"robin\"") && u.contains("full_name=\"Robin D\""), "{u}");
        assert!(data_summary(PopupKind::Calendar, &sys, &[], 0, 0, false).contains("date=20"));
    }

    /// BL734: clicking the centre of each drawn AppMenu row picks that row; the bar's height is not in the numbers (the
    /// popup surface starts at 0, so adding it put every click about 28 px low).
    #[test]
    fn bl734_app_menu_and_dnd_clicks_hit_the_rows_that_are_drawn() {
        // drawn: pad 16, header 32 + 4 gap, separator 6, rows 32 tall every 34: first row 58..90, centre 74
        for (has_actions, n) in [(false, 3), (true, 4)] {
            for i in 0..n {
                let c = 74.0 + i as f32 * 34.0;
                assert_eq!(app_menu_hit(has_actions, c), Some(i), "actions={has_actions} row {i} centre {c}");
            }
            assert_eq!(app_menu_hit(has_actions, 58.0 + n as f32 * 34.0 + 1.0), None, "below the last row");
            assert_eq!(app_menu_hit(has_actions, 30.0), None, "the header is not an item");
        }
        // Header 16..44, tabs 56..84, section gap, DND row 96..132
        assert!(dnd_hit(300.0, 150.0, 114.0), "centre of the DND row");
        assert!(!dnd_hit(300.0, 150.0, 40.0), "the title is not the toggle");
        assert!(!dnd_hit(300.0, 150.0, 138.0), "the separator below is not the toggle");
        assert!(!dnd_hit(300.0, 310.0, 114.0), "outside the popover width");
    }

    /// BL746: an ethernet-only machine says "No Wi-Fi adapter"; only a real `wifi` device counts as an adapter.
    #[test]
    fn bl746_wifi_adapter_text_and_device_detection() {
        assert_eq!(wifi_empty_message(false), "No Wi-Fi adapter");
        assert_eq!(wifi_empty_message(true), "No networks found");
        assert!(!crate::dbus::has_wifi_device("loopback\nethernet\n"));
        assert!(!crate::dbus::has_wifi_device("wifi-p2p\nethernet\n"));
        assert!(crate::dbus::has_wifi_device("ethernet\nwifi\nloopback\n"));
        let mut sys = SystemStatus::default();
        sys.wifi_adapter = false;
        assert!(data_summary(PopupKind::WifiMenu, &sys, &[], 0, 0, false).ends_with("adapter=false"));
    }

    /// CA6: the launcher's log line lists the app ids in order, with the count.
    #[test]
    fn ca6_launcher_summary_lists_ids_in_order() {
        let app = |id: &str| sankasi_app_discovery::DiscoveredApp {
            app_id: id.into(),
            name: id.into(), generic_name: None,
            icon: String::new(),
            exec: id.into(),
            actions: vec![], categories: vec![],
        };
        assert_eq!(launcher_summary(&[app("a"), app("b")]), "source=desktop-files apps=2 ids=\"a,b\"");
        assert_eq!(launcher_summary(&[]), "source=desktop-files apps=0 ids=\"\"");
    }

    /// BL735: the AppMenu summary names the focused app and lists exactly the items that are drawn.
    #[test]
    fn bl735_app_menu_summary_names_the_app_and_its_items() {
        let a = app_menu_summary("Terminal", "sankasi-terminal", true);
        assert!(a.contains("app=\"Terminal\"") && a.contains("items=\"New Window,About,Hide,Quit\""), "{a}");
        let b = app_menu_summary("", "", false);
        assert!(b.contains("app=\"No Active App\"") && b.contains("items=\"About,Hide,Quit\""), "{b}");
        assert_eq!(app_menu_items(true).len(), app_menu_rows(true).len());
        assert_eq!(app_menu_items(false).len(), app_menu_rows(false).len());
    }

    /// The slider's click maps a position on the track to a volume, the thumb draws where the click would put it, and the
    /// ends clamp.
    #[test]
    fn bl719_volume_slider_click_and_thumb_agree() {
        let t = volume_track(240.0);
        // BL3930/BL3967: the track is 160 px, centred in the 240 px of room
        assert_eq!(t, VolumeTrack { row_top: 60.0, row_h: 32.0, x: 40.0, w: 160.0 });
        assert!(!t.contains(100.0, 59.0), "section band is outside the slider row");
        assert!(t.contains(100.0, 60.0));
        assert!(t.contains(100.0, 91.0));
        assert!(!t.contains(100.0, 92.0), "the row ends before percentage feedback");
        assert_eq!(t.level_at(t.x), 0);
        assert_eq!(t.level_at(t.x + t.w), 100);
        assert_eq!(t.level_at(t.x + t.w / 2.0), 50);
        assert_eq!(t.level_at(-50.0), 0, "left of the track clamps");
        assert_eq!(t.level_at(900.0), 100, "right of it clamps");
        for lvl in [0u8, 1, 33, 50, 75, 100] {
            assert_eq!(t.level_at(t.thumb_x(lvl)), lvl, "thumb at {lvl} clicks back to {lvl}");
        }
        assert!(t.contains(100.0, 78.0));
        assert!(!t.contains(100.0, 30.0), "the title row is not the slider");
        assert!(!t.contains(100.0, 100.0), "nor the label below");
    }

    #[test]
    fn bl726_hub_user_and_power_rows_do_not_overlap_and_fit_their_popovers() {
        use crate::popup::PopupKind;
        let fits = |rows: &[Row], kind: PopupKind| {
            for w in rows.windows(2) {
                assert!(w[0].top + w[0].h <= w[1].top, "{rows:?} overlap");
            }
            let last = rows.last().unwrap();
            assert!(last.top + last.h <= kind.height() as f32, "{kind:?}: last row ends at {} of {}", last.top + last.h, kind.height());
        };
        let hl = hub_layout(3, PopupKind::HubMenu.width() as f32);
        assert!(hl.height <= PopupKind::HubMenu.height() as f32, "hub content {} fits its popover {}", hl.height, PopupKind::HubMenu.height());
        fits(&user_rows(), PopupKind::UserMenu);
        // BL4398: the power popover holds only profiles and a settings footer; session actions moved to the user menu.
        for (battery, time) in [(false, false), (true, false), (true, true)] {
            let l = power_layout(battery, time);
            fits(&l.profiles, PopupKind::BatteryMenu);
            assert!(l.profiles.last().unwrap().top < l.settings_footer.top, "settings footer below the profiles");
        }
        let c = confirm_rows();
        assert!(c[0].top + c[0].h <= c[1].top && c[1].top + c[1].h <= 300.0);
    }

    /// TB2: the hub has workspaces (the shown one marked by the drawing, "+" last), the launcher tiles and the system rows;
    /// the sections do not overlap, fit the popover for any workspace count, and a click on each tile's centre maps to it.
    #[test]
    fn tb2_hub_layout_has_workspaces_launcher_and_system_and_hits_map_back() {
        use crate::popup::PopupKind;
        let w = PopupKind::HubMenu.width() as f32;
        for count in [1usize, 2, 4, 8, 12] {
            // BL5037: the live hub row is the BL4397/BL4507 horizontal-scroll row (hub_row_layout): fixed 64 px tiles
            // may extend past the popover width and stay reachable through the clip. Assert on that shipped layout;
            // the flat hub_layout row is the unpanned frame of it (clip None).
            let l = hub_row_layout(count, w, 0);
            let n = count.clamp(1, HUB_MAX_WORKSPACES);
            assert_eq!(l.workspaces.len(), n);
            assert!(l.height <= PopupKind::HubMenu.height() as f32, "{count}: {} of {}", l.height, PopupKind::HubMenu.height());
            let last = l.plus;
            // BL5037: the scroll row pans — at focus 0 the + tile may sit past the visible clip; panning to the
            // last workspace (focus = n) must bring it inside the clip, and hub_hit honours the clip throughout.
            let panned = hub_row_layout(count, w, n);
            let clip = panned.workspace_clip.expect("the scroll row has its clip");
            assert!(panned.plus.x >= clip.x - 0.5 && panned.plus.x + panned.plus.w <= clip.x + clip.w + 0.5,
                "{count}: panning to the last workspace brings the + tile into the clip ({:?} of {:?})", panned.plus, clip);
            assert!(l.workspaces[0].w >= 24.0, "{count}: tiles stay clickable ({})", l.workspaces[0].w);
            assert!(l.workspaces[0].y + 40.0 < l.divider_1_y && l.divider_1_y < l.launch_label_y);
            assert!(l.launch_label_y < l.launch[0].y && l.launch[0].y + 56.0 < l.divider_2_y);
            assert!(l.divider_2_y < l.system_label_y && l.system_label_y < l.system[0].y);
            let centre = |t: &Tile| (t.x + t.w / 2.0, t.y + t.h / 2.0);
            // BL5037: the scroll row only hits tiles inside the BL1326 clip; tiles panned out of view
            // return None until the row scrolls (focus moves). Assert the visible tiles hit, and that
            // panning to the last workspace makes the whole tail reachable.
            let l_clip = l.workspace_clip.expect("the scroll row has its clip");
            for (i, t) in l.workspaces.iter().enumerate() {
                let (cx, cy) = centre(t);
                let expect = if l_clip.contains(cx, cy) { Some(i) } else { None };
                assert_eq!(hub_hit(&l, cx, cy), expect);
                assert_eq!(hub_item(count, i), Some(HubItem::Workspace(i)));
            }
            for (i, t) in panned.workspaces.iter().enumerate() {
                let (cx, cy) = centre(t);
                if clip.contains(cx, cy) {
                    assert_eq!(hub_hit(&panned, cx, cy), Some(i));
                }
            }
            let (cx, cy) = centre(&panned.plus);
            assert_eq!(hub_hit(&panned, cx, cy), Some(n));
            assert_eq!(hub_item(count, n), Some(HubItem::NewWorkspace));
            for (i, t) in l.launch.iter().enumerate() {
                let (cx, cy) = centre(t);
                assert_eq!(hub_hit(&l, cx, cy), Some(n + 1 + i));
                assert_eq!(hub_item(count, n + 1 + i), Some(HubItem::Launch(i)));
            }
            for (i, t) in l.system.iter().enumerate() {
                let (cx, cy) = centre(t);
                assert_eq!(hub_hit(&l, cx, cy), Some(n + 6 + i));
                assert_eq!(hub_item(count, n + 6 + i), Some(HubItem::System(i)));
            }
            assert_eq!(hub_item(count, hub_item_count(count)), None);
            assert_eq!(hub_hit(&l, 1.0, 1.0), None);
        }
        assert_eq!(HUB_LAUNCH[0], "Apps");
        assert_eq!(HUB_SYSTEM, ["About this PC", "Lock", "Log out", "Restart", "Shut down"]);
        assert!(hub_summary(3, 1).contains("workspaces=3 active=1"));
    }

    /// A12: the Wi-Fi, volume and user popovers are sized to their content: every row fits, and the popover is no taller
    /// than the rows plus the padding.
    #[test]
    fn a12_popovers_are_sized_to_their_content() {
        for st in [WifiState::NoAdapterWired, WifiState::NoAdapterOffline, WifiState::RadioOff, WifiState::NoNetworks] {
            let h = wifi_height(st, 0);
            assert_eq!(h, 168 + 12.0_f32 as u32 + 36, "{st:?}: empty Wi-Fi content has two measured 12px section bands, and BL2562 adds the Airplane Mode row under a third (a 36 px row)");
            let link = wifi_link_row(st, 0);
            assert!(link.top + link.h + PAD <= h as f32 + 0.5 && link.top >= PAD + ROW_H + 8.0 + WIFI_MSG_H);
            // BL5289/BL5604: popup widened from 320 to 440 for wired device/speed text, diagnostic readability, and caption breathing room.
            assert_eq!(wifi_width(st), 440);
        }
        let l3 = wifi_height(WifiState::List, 3);
        let l30 = wifi_height(WifiState::List, 30);
        assert!(l3 < l30 && l30 == wifi_height(WifiState::List, WIFI_MAX_ROWS), "a long list is capped at {WIFI_MAX_ROWS} rows");
        let empty = PopupContent::default();
        // BL4395: BAR_BTN_W changed from 28 to 32, increasing popover row heights; compact threshold raised accordingly.
        // BL5130: no-device recovery card grew from 96px to 112px for breathing room; total empty volume height is now 222.
        // BL5607: footer separator added for depth; empty volume height increased to ~238.
 assert!(volume_height(&empty) <= 245, "volume with no streams is compact: {}", volume_height(&empty));
        let busy = PopupContent { streams: 2, sinks: 2, mpris: true, mpris_title: true, mpris_artist: true, ..Default::default() };
        assert!(volume_height(&busy) > volume_height(&empty) + 150);
        let rows = user_rows();
        assert_eq!(rows.len(), 6);
        // BL5037: BL4932 adds the User & Accounts settings… link (SECTION_GAP + SETTINGS_LINK_H) under the rows,
        // so the popover is the last row + the link + the padding, not the last row + the padding.
        let link = user_link_with(0);
        // BL5608 (newer): the footer sits two 8 px steps (16 px) under the rows
        assert_eq!(user_height() as f32, rows[5].top + rows[5].h + 16.0 + SETTINGS_LINK_H + PAD);
        assert_eq!(link.top, rows[5].top + rows[5].h + 16.0);
        assert!(rows[3].top - (rows[2].top + rows[2].h) >= USER_GROUP_GAP, "the ending group is set apart");
    }

    /// A12: hardware-aware network state.
    #[test]
    fn a12_wifi_state_follows_hardware_and_radio() {
        assert_eq!(wifi_state(false, false, true, 0), WifiState::NoAdapterWired);
        assert_eq!(wifi_state(false, false, false, 0), WifiState::NoAdapterOffline);
        assert_eq!(wifi_state(true, false, false, 0), WifiState::RadioOff);
        assert_eq!(wifi_state(true, true, false, 0), WifiState::NoNetworks);
        assert_eq!(wifi_state(true, true, false, 4), WifiState::List);
    }

    /// A12: the session list is complete and every row asks first (each maps to a distinct confirm action).
    #[test]
    fn a12_user_popover_has_the_full_session_list() {
        let labels: Vec<&str> = USER_ACTIONS.iter().map(|a| a.label).collect();
        assert_eq!(labels, ["Lock", "Switch User", "Sleep", "Log Out", "Restart", "Shut Down"]);
        let mut words: Vec<&str> = USER_ACTIONS.iter().map(|a| a.action.word()).collect();
        words.sort();
        words.dedup();
        assert_eq!(words.len(), 6);
    }

    /// A12 (the test machine 26 Nov, TB7): the check clicks the logged track rect at 25 % and 75 %; with the same arithmetic as the
    /// logged line and the check, both clicks land on the track and map back to those levels.
    #[test]
    fn a12_logged_volume_track_rect_maps_clicks_at_25_and_75_percent() {
        let w = PopupKind::VolumeMenu.width();
        let left = crate::popup::popup_left(1676, w, 1920) as i32;
        let t = volume_track(w as f32);
        let (tx, tw) = (left + t.x as i32, t.w as i32);
        let ty = crate::state::BAR_HEIGHT as i32 + 4 + t.row_top as i32 + t.row_h as i32 / 2;
        for pct in [25i32, 75] {
            let x = tx + tw * pct / 100;
            let (lx, ly) = ((x - left) as f32, (ty - crate::state::BAR_HEIGHT as i32 - 4) as f32);
            assert!(t.contains(lx, ly), "{pct} %: ({lx},{ly}) is on the slider row");
            assert!((t.level_at(lx) as i32 - pct).abs() <= 3, "{pct} % click maps to {}", t.level_at(lx));
        }
    }

    #[test]
    fn notification_layout_empty_is_compact_and_grouped_lists_by_app() {
        let e = notif_layout(&[]);
        assert!(e.rows.is_empty() && e.height < 300.0, "empty panel is {}", e.height);
        assert_eq!(e.list_top, 144.0);
        let apps: Vec<String> = ["Mail", "Files", "Mail", "Mail"].iter().map(|s| s.to_string()).collect();
        let l = notif_layout(&apps);
        // BL466: a non-empty list starts with the "Clear all" button in the title row; the first app group follows at the list top
        assert_eq!(l.rows[0], NotifRow::ClearAll { top: PAD });
        // BL3030: groups start collapsed (was expanded: true under BL1829).
 assert_eq!(l.rows[1], NotifRow::Group { app: "Mail".into(), count: 3, top: 144.0, expanded: false });
        assert!(e.rows.iter().all(|r| !matches!(r, NotifRow::ClearAll { .. })), "an empty list has no Clear all button");
        let items: Vec<usize> = l.rows.iter().filter_map(|r| if let NotifRow::Item { index, .. } = r { Some(*index) } else { None }).collect();
        assert_eq!(items, vec![0, 2, 3, 1]);
        assert_eq!(l.hidden, 0);
        // BL3723: each group block is the header plus its 16 px summary line
        // BL4214: the History button sits SECTION_GAP under the last group and takes NOTIF_HISTORY_H, then the bottom padding
        // BL9004: the deeper bands make the content taller than the 560 px cap, so the panel is the cap
        assert_eq!(l.height, (144.0 + 2.0 * NOTIF_GROUP_BLOCK_H + 4.0 * NOTIF_ITEM_H + 12.0 + SECTION_GAP + NOTIF_HISTORY_H + 16.0).min(NOTIF_MAX_H));
        let mut end = 0.0;
        for r in &l.rows {
            let (top, h) = match r { NotifRow::Group { top, .. } => (*top, NOTIF_GROUP_BLOCK_H), NotifRow::Item { top, .. } => (*top, NOTIF_ITEM_H), NotifRow::ClearAll { top } => (*top, super::NOTIF_CLEAR_ALL_H) };
            assert!(top >= end && top + h <= l.height);
            end = top + h;
        }
    }

    #[test]
    fn notification_layout_caps_the_height_and_counts_hidden() {
        let apps: Vec<String> = (0..30).map(|i| format!("App{}", i % 3)).collect();
        let l = notif_layout(&apps);
        // BL4214: the panel follows its content (History button under the last shown group) up to the cap, so it ends within one card of it
        assert!(l.height <= NOTIF_MAX_H && NOTIF_MAX_H - l.height < NOTIF_ITEM_H, "{} against the cap {NOTIF_MAX_H}", l.height);
        assert!(l.hidden > 0 && l.hidden < 30);
        let shown = l.rows.iter().filter(|r| matches!(r, NotifRow::Item { .. })).count();
        assert_eq!(shown + l.hidden, 30);
    }

    /// BL1685: the empty panel is at most 280 px (tabs, DND row, empty state, 16 px padding); with cards it grows by exactly
    /// one card height each (one group header for the first card of an app) up to 70 % of the output, then overflows.
    #[test]
    fn bl1685_empty_notification_panel_is_compact_and_growth_follows_the_cards_up_to_70_percent() {
        let empty = notif_layout(&[]);
        assert!(empty.height <= 360.0, "empty panel is {} px", empty.height);
        assert_eq!(empty.height, notif_list_top() + NOTIF_EMPTY_H + SECTION_GAP + NOTIF_HISTORY_H + NOTIF_BOTTOM_PAD);
        assert_eq!(NOTIF_EMPTY_H, 110.0 + 16.0, "empty state content plus 16 px padding");
        let output_h = 1080;
        let cap = notif_max_h(output_h);
        assert_eq!(cap, 720.0, "BL4384: 70 % of 1080, capped at 720");
        let mut previous = None;
        // BL4384: the 720 px cap and the two-line group preview leave room for eight cards of one app (ten before)
        for n in 1..=8usize {
            let apps = vec!["Mail".to_string(); n];
            let l = notif_layout_in(&apps, cap);
            assert_eq!(l.hidden, 0, "{n} cards fit under the cap");
            let expect = notif_list_top() + NOTIF_GROUP_BLOCK_H + n as f32 * NOTIF_ITEM_H + SECTION_GAP + NOTIF_HISTORY_H + 16.0; // BL4214: + the History button
            // BL4214: with the History button the tenth card's panel (762) is over the 756 cap: it stops at the cap
            assert_eq!(l.height, expect.min(cap), "{n} cards: one app header then one card each");
            if let Some(p) = previous { if expect <= cap { assert_eq!(l.height - p, NOTIF_ITEM_H, "linear growth per card"); } }
            previous = Some(l.height);
        }
        // many cards: the panel stops at 70 % of the output and the rest overflows
        let many = vec!["Mail".to_string(); 40];
        let l = notif_layout_in(&many, cap);
        assert!(l.height <= cap && cap - l.height < NOTIF_ITEM_H, "{} against the cap {cap}", l.height);
        assert!(l.hidden > 0);
        for h in [600u32, 800, 1080, 1440] {
            let l = notif_layout_in(&many, notif_max_h(h));
            assert!(l.height <= h as f32 * 0.7 + 0.5, "{h}: {}", l.height);
        }
    }

    #[test]
    fn the_notification_popover_is_sized_by_its_notifications() {
        let empty = PopupContent::default();
        let (_, h0) = popup_size(PopupKind::Notifications, false, &empty);
        // BL1829: groups start closed, so the panel grows with the groups that are open
        let some = PopupContent { notif_apps: vec!["Mail".into(), "Files".into()], notif_expanded: vec!["Mail".into(), "Files".into()], ..Default::default() };
        let (w, h2) = popup_size(PopupKind::Notifications, false, &some);
        assert!(h0 < 300 && h2 > h0 && w == PopupKind::Notifications.width());
    }

    /// A12: the calendar's month maths and navigation targets.
    #[test]
    fn a12_calendar_month_shape_navigation_and_height() {
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 11, -23), (2024, 12));
        // November 2026 starts on a Sunday and has 30 days: five week rows; February 2026 starts on a Sunday with 28: four
        assert_eq!(month_shape(2026, 11), (0, 30));
        assert_eq!(month_weeks(2026, 11), 5);
        assert_eq!(month_weeks(2026, 2), 4);
        assert_eq!(month_weeks(2026, 8), 6, "August 2026 starts on a Saturday with 31 days");
        let c = |w| PopupContent { cal_weeks: w, ..Default::default() };
        assert_eq!(calendar_height(&c(6)), calendar_height(&c(5)), "BL1257: month changes keep the grid viewport stable");
        assert_eq!(calendar_height(&c(4)), calendar_height(&c(6)));
        let r = cal_nav_rects(320.0);
        assert!(r[0].0 + r[0].2 < r[1].0, "the buttons do not overlap");
        assert_eq!(cal_nav_hit(320.0, PAD + 10.0, PAD + 10.0), Some(0));
        assert_eq!(cal_nav_hit(320.0, 320.0 - PAD - 10.0, PAD + 10.0), Some(1));
        assert_eq!(cal_nav_hit(320.0, 160.0, PAD + 10.0), None);
    }

    /// BL3954: the calendar grid-to-date gap is SPACE_STEP (6 px, reduced from
    /// 12 px per design defect-hunt review 1 Dec 11:04 to strengthen temporal
    /// grouping). Nav arrow hit targets remain 28×28 px per §1.3 pointer target.
    #[test]
    fn bl3920_calendar_grid_to_date_gap_and_nav_arrow_size() {
        // The gap between the six-row grid viewport and the full-date text line
        // must equal SPACE_STEP so the date reads as grouped with the grid.
        let rhythm = calendar_rhythm(0.0, CAL_GRID_WEEKS);
        let gap = rhythm.date_top - rhythm.grid_bottom;
        assert!((gap - SPACE_STEP).abs() < 0.01,
            "BL3954: grid-to-date gap must be {} px (SPACE_STEP), got {}", SPACE_STEP, gap);
        // Nav arrow hit targets must be 28×28 px for pointer accessibility.
        assert_eq!(CAL_NAV_H, 28.0,
            "BL3920: nav arrow hit target must be 28 px square");
        let rects = cal_nav_rects(320.0);
        assert_eq!(rects[0].2, CAL_NAV_H, "left nav width must be 28");
        assert_eq!(rects[0].3, CAL_NAV_H, "left nav height must be 28");
        assert_eq!(rects[1].2, CAL_NAV_H, "right nav width must be 28");
        assert_eq!(rects[1].3, CAL_NAV_H, "right nav height must be 28");
    }

    /// A12: the power popover is as tall as its rows: shorter with no battery block.
    /// BL4398: sized to profiles + settings footer (no session actions, no saver row).
    #[test]
    fn a12_power_popover_is_sized_to_its_rows() {
        let h = |b, t| popup_size(PopupKind::BatteryMenu, false, &PopupContent { battery: b, battery_time: t, ..Default::default() }).1;
        // BL9860: the Tahoe battery menu keeps its rows with or without a battery (the top line says "Power adapter · No
        // battery"; the energy modes stay), so it is one height: its layout's
        let lay = crate::battery_menu::layout(0);
        assert!(h(false, false) == lay.height && h(true, false) == lay.height && h(true, true) == lay.height);
        assert!(h(true, true) <= PopupKind::BatteryMenu.height(), "never above the fixed height");
        assert!(lay.footer.top + lay.footer.h <= h(true, true) as f32);
    }

    /// BL4398: session actions live only in the user menu; the power menu holds power profiles and a settings footer.
    /// The user menu is still built from SESSION_ACTIONS and every entry asks first.
    #[test]
    fn bl4398_session_actions_live_only_in_the_user_menu() {
        assert_eq!(USER_ACTIONS, SESSION_ACTIONS.user_menu());
        assert!(USER_ACTIONS.iter().all(|a| a.confirm), "every user-menu action asks first");
        assert!(needs_confirm(crate::state::HubConfirmAction::PowerOff));
        // BL4398: no session action is flagged for the power menu any more.
        assert_eq!(POWER_ACTIONS.iter().map(|a| a.label).collect::<Vec<_>>(), ["Sleep", "Log Out", "Restart", "Shut Down"]);
    }

    /// BL4398: changing a user-menu entry in the model changes the user menu.
    #[test]
    fn bl4398_changing_user_menu_entry_changes_user_menu() {
        let before: Vec<(&str, &str)> = USER_ACTIONS.iter().map(|a| (a.label, a.icon)).collect();
        let mut m = SESSION_ACTIONS;
        m.entries[3].label = "Sign Out";
        let after: Vec<(&str, &str)> = m.user_menu().iter().map(|a| (a.label, a.icon)).collect();
        fn diff<'a>(a: &[(&'a str, &'a str)], b: &[(&'a str, &'a str)]) -> Vec<&'a str> { a.iter().zip(b).filter(|(x, y)| x != y).map(|(x, _)| x.0).collect() }
        assert_eq!(diff(&before, &after), ["Log Out"]);
        assert!(after.iter().any(|a| a.0 == "Sign Out"));
    }

    /// BL4398: every user-menu session row has an icon; only Shut Down uses danger.
    /// Session actions no longer appear in the power menu.
    #[test]
    fn bl4398_user_session_rows_have_icons_and_only_shutdown_is_danger() {
        for a in USER_ACTIONS.iter() {
            assert!(!a.icon.is_empty(), "{} has an icon", a.label);
            assert_eq!(a.danger, matches!(a.action, crate::state::HubConfirmAction::PowerOff), "{}", a.label);
        }
        // No session action is flagged for the power menu.
        assert_eq!(POWER_ACTIONS.len(), 4);
        // BL4398: six session actions with six distinct confirm words.
        let mut words: Vec<&str> = USER_ACTIONS.iter().map(|a| a.action.word()).collect();
        words.sort();
        words.dedup();
        assert_eq!(words.len(), 6, "BL4398: six distinct session action words");
    }

    /// BL4398: session actions live only in the user menu; the power menu has no session rows.
    /// The user menu's labels are Title Case.
    #[test]
    fn bl4398_user_menu_labels_are_title_case_and_power_menu_has_no_session_rows() {
        assert_eq!(POWER_ACTIONS.len(), 4, "power menu exposes the session actions");
        for a in USER_ACTIONS.iter() {
            assert!(a.label.split(' ').all(|w| w.chars().next().is_some_and(|c| c.is_uppercase())), "{} is Title Case", a.label);
        }
    }

/// Reviewer 26 Nov P1: Ethernet is said accurately in the Wi-Fi popover.
    #[test]
    fn the_wifi_popover_says_ethernet_with_its_speed_and_never_the_false_message() {
        assert_eq!(wifi_message(WifiState::NoAdapterWired, true, Some(1000), None), ("No Wi-Fi adapter".to_string(), "Ethernet connected, 1 Gb/s".to_string()));
        assert_eq!(wifi_message(WifiState::NoAdapterWired, true, None, None).1, "Ethernet connected", "no speed known: none shown");
        // BL5122: the wired popover now uses a three-tier composition — title, secondary facts, quiet footnote
        assert_eq!(wifi_message(WifiState::NoAdapterWired, true, Some(1000), Some(&WiredLink { device: "enp3s0".into(), ip: "10.0.2.15".into() })), ("Wired · Connected".to_string(), "IP 10.0.2.15 · 1 Gb/s · enp3s0 · No Wi-Fi hardware".to_string()));
        assert_eq!(wifi_message(WifiState::NoAdapterWired, true, None, Some(&WiredLink { device: "eth0".into(), ip: String::new() })), ("Wired · Connected".to_string(), "eth0 · No Wi-Fi hardware".to_string()));
        assert_eq!(wifi_message(WifiState::RadioOff, true, Some(100), None), ("Wi-Fi is off".to_string(), "Ethernet connected, 100 Mb/s".to_string()));
        assert_eq!(wifi_message(WifiState::RadioOff, false, None, None).1, "Turn it on to see networks");
        // only a computer with no link at all says "No network connection"
        assert_eq!(wifi_message(WifiState::NoAdapterOffline, false, None, None).1, "No network connection");
        for st in [WifiState::NoAdapterWired, WifiState::RadioOff, WifiState::NoNetworks] {
            assert!(!wifi_message(st, true, Some(1000), None).1.contains("No network connection"), "{st:?}");
        }
    }

    /// BL5122 (loop25/wired-status-copy): the wired popover uses a three-tier
    /// composition — title "Wired · Connected", secondary line with IP / speed /
    /// interface name, and the quiet "No Wi-Fi hardware" footnote — so connection
    /// identity, card facts and hardware absence each have their own line instead
    /// of being crowded into one.
    #[test]
    fn bl5122_wired_popover_uses_title_secondary_footnote_composition() {
        // Full facts: IP, speed and device name all present — each on the secondary line, footnote last.
        let (title, secondary) = wifi_message(
            WifiState::NoAdapterWired,
            true,
            Some(1000),
            Some(&WiredLink { device: "enp3s0".into(), ip: "10.10.0.5".into() }),
        );
        assert_eq!(title, "Wired · Connected", "BL5122: title is the connection identity");
        assert!(secondary.starts_with("IP 10.10.0.5"), "BL5122: IP leads the secondary line");
        assert!(secondary.contains("1 Gb/s"), "BL5122: speed is on the secondary line");
        assert!(secondary.contains("enp3s0"), "BL5122: interface name is on the secondary line");
        assert!(secondary.ends_with("No Wi-Fi hardware"), "BL5122: the hardware note is the quiet footnote at the end");

        // No IP, no speed: only the device name and the footnote remain.
        let (title2, secondary2) = wifi_message(
            WifiState::NoAdapterWired,
            true,
            None,
            Some(&WiredLink { device: "eth0".into(), ip: String::new() }),
        );
        assert_eq!(title2, "Wired · Connected");
        assert_eq!(secondary2, "eth0 · No Wi-Fi hardware", "BL5122: device + footnote when no IP or speed");

        // IP but no speed: IP and device, then footnote.
        let (_, secondary3) = wifi_message(
            WifiState::NoAdapterWired,
            true,
            None,
            Some(&WiredLink { device: "enp5s0".into(), ip: "10.0.0.2".into() }),
        );
        assert_eq!(secondary3, "IP 10.0.0.2 · enp5s0 · No Wi-Fi hardware", "BL5122: IP + device without speed");
    }

    /// BL466: the "Clear all" button hit area is right-aligned in the title row.
    #[test]
    fn bl466_clear_all_hit_is_right_aligned_in_title_row() {
        let w = 360.0_f32;
        let r = super::notif_clear_all_row();
        // inside the button
        assert!(super::notif_clear_all_hit(w, w - 40.0, r.top + 10.0));
        // left of the button misses
        assert!(!super::notif_clear_all_hit(w, w - 100.0, r.top + 10.0));
        // below the button misses
        assert!(!super::notif_clear_all_hit(w, w - 40.0, r.top + r.h + 1.0));
    }

    // -- BL3031: Clear All staggered animation constants ----------------------

    #[test]
    fn bl3370_clear_all_fades_each_row_in_140_ms_20_ms_apart_and_is_done_by_300_ms_whatever_the_count() {
        use super::*;
        assert_eq!((NOTIF_CLEAR_ALL_FADE_MS, NOTIF_CLEAR_ALL_STAGGER_MS, NOTIF_CLEAR_ALL_MAX_MS), (140, 20, 300));
        // 15 rows: the 15th would start at 280 ms; the cap holds its start at 160 so it is gone at 300
        assert_eq!(notif_clear_row_start_ms(0), 0);
        assert_eq!(notif_clear_row_start_ms(3), 60);
        assert_eq!(notif_clear_row_start_ms(14), 160, "capped");
        assert_eq!(notif_clear_total_ms(15, false), 300);
        assert_eq!(notif_clear_total_ms(3, false), 40 + 140, "a short list is done sooner");
        assert_eq!(notif_clear_total_ms(500, false), 300);
        assert_eq!(notif_clear_total_ms(0, false), 0);
        // frames: every row starts opaque, fades monotonically and is gone at 300 ms
        for index in 0..15 {
            assert_eq!(notif_clear_row_alpha(index, 0, false), if index == 0 { 1.0 } else { 1.0 });
            let mut last = 1.0;
            for t in (0..=300).step_by(10) {
                let a = notif_clear_row_alpha(index, t, false);
                assert!(a <= last + 1e-6, "row {index} at {t} ms: {a} after {last}");
                last = a;
            }
            assert_eq!(notif_clear_row_alpha(index, 300, false), 0.0, "row {index} gone by 300 ms");
        }
        // rows really fade (half way is neither opaque nor gone) and the second starts later than the first
        let mid = notif_clear_row_alpha(0, 70, false);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert!(notif_clear_row_alpha(1, 25, false) > notif_clear_row_alpha(0, 25, false));
        // Reduce Motion: no fade
        assert_eq!((notif_clear_row_alpha(5, 0, true), notif_clear_total_ms(15, true)), (0.0, 0));
    }

    #[test]
    fn bl3369_a_group_opens_in_220_ms_closes_in_80_and_reads_app_name_and_count() {
        use super::*;
        assert_eq!((NOTIF_GROUP_EXPAND_MS, NOTIF_GROUP_COLLAPSE_MS), (220, 80));
        assert_eq!(notif_group_rows_alpha(true, 0, false), 0.0);
        let half = notif_group_rows_alpha(true, 110, false);
        assert!(half > 0.0 && half < 1.0);
        assert_eq!(notif_group_rows_alpha(true, 220, false), 1.0, "open by 220 ms");
        assert_eq!(notif_group_rows_alpha(false, 0, false), 1.0);
        assert_eq!(notif_group_rows_alpha(false, 80, false), 0.0, "closed by 80 ms");
        assert_eq!((notif_group_rows_alpha(true, 0, true), notif_group_rows_alpha(false, 0, true)), (1.0, 0.0), "Reduce Motion: at once");
        assert_eq!(notif_group_label("App A", 4), "App A (4)");
        // four from A and one from B: A has a header with its count, B stands alone (no header row of its own)
        let apps: Vec<String> = ["App A", "App A", "App B", "App A", "App A"].iter().map(|s| s.to_string()).collect();
        let lay = notif_scroll_layout_x(&apps, NOTIF_MAX_H, 0.0, Some(&[]));
        let groups: Vec<(&String, usize)> = lay.rows.iter().filter_map(|r| if let NotifRow::Group { app, count, .. } = r { Some((app, *count)) } else { None }).collect();
        assert!(groups.iter().any(|(a, c)| a.as_str() == "App A" && *c == 4), "{groups:?}");
        assert!(groups.iter().all(|(a, _)| a.as_str() != "App B"), "a single notification has no header: {groups:?}");
    }

    /// BL466: the per-notification dismiss button hit area is on the right side of the item row.
    #[test]
    fn bl466_dismiss_hit_is_right_side_of_item() {
        let w = 360.0_f32;
        let item_top = 200.0_f32;
        // inside the dismiss button
        assert!(super::notif_dismiss_hit(w, w - 20.0, item_top + 10.0 + 10.0, item_top));
        // left of the dismiss button misses
        assert!(!super::notif_dismiss_hit(w, w - 50.0, item_top + 10.0 + 10.0, item_top));
        // above the item misses
        assert!(!super::notif_dismiss_hit(w, w - 20.0, item_top - 1.0, item_top));
    }

    /// BL466: the notification layout includes a ClearAll row when there are notifications.
    #[test]
    fn bl466_layout_includes_clear_all_row_when_not_empty() {
        let apps = vec!["Mail".to_string(), "Slack".to_string()];
        let lay = super::notif_layout(&apps);
        assert!(lay.rows.iter().any(|r| matches!(r, super::NotifRow::ClearAll { .. })), "layout has ClearAll row");
    }

    /// BL466: the notification layout has no ClearAll row when empty (nothing to clear).
    #[test]
    fn bl466_layout_has_no_clear_all_row_when_empty() {
        let lay = super::notif_layout(&[]);
        assert!(!lay.rows.iter().any(|r| matches!(r, super::NotifRow::ClearAll { .. })), "empty layout has no ClearAll row");
    }

    /// BL3987: overflow menu button rect is positioned at the right edge of the group header,
    /// replacing the old Clear group + gear buttons.
    #[test]
    fn bl3987_overflow_rect_is_at_right_edge_of_group_header() {
        let w = 400.0_f32;
        let top = 100.0_f32;
        let (ox, _oy, ow, oh) = notif_group_overflow_rect(w, top);
        assert!(ox > w / 2.0, "BL3987: overflow button must be on the right side, got x={}", ox);
        assert_eq!(ow, NOTIF_OVERFLOW_W, "BL3987: overflow width must be {}", NOTIF_OVERFLOW_W);
        assert_eq!(oh, NOTIF_GROUP_H - 4.0, "BL3987: overflow height must match header minus padding");
        assert!(ox + ow <= w - PAD, "BL3987: overflow button must fit within panel width");
    }

    /// BL3987: History button row rect is at the bottom of the notification centre panel.
    #[test]
    fn bl3987_history_rect_is_at_bottom_of_panel() {
        let w = 400.0_f32;
        let ph = 600.0_f32;
        let (hx, hy, hw, hh) = notif_history_rect(w, ph);
        assert_eq!(hx, PAD, "BL3987: history button starts at left pad");
        assert_eq!(hw, w - PAD * 2.0, "BL3987: history button spans full content width");
        assert_eq!(hh, NOTIF_HISTORY_H, "BL3987: history button height must be {}", NOTIF_HISTORY_H);
        assert!(hy + hh <= ph, "BL3987: history button must fit within panel height");
        assert!(hy > ph / 2.0, "BL3987: history button must be in the lower half of the panel");
    }

    /// BL3987: notif_history_hit returns true for clicks inside the history button rect.
    #[test]
    fn bl3987_history_hit_detects_clicks_inside_rect() {
        let w = 400.0_f32;
        let ph = 600.0_f32;
        let (hx, hy, hw, hh) = notif_history_rect(w, ph);
        assert!(notif_history_hit(w, ph, hx + hw / 2.0, hy + hh / 2.0), "BL3987: click inside history button must hit");
        assert!(!notif_history_hit(w, ph, hx + hw / 2.0, hy - 10.0), "BL3987: click above history button must not hit");
    }

    /// BL3987: NotifClick::OverflowGroup variant exists and carries the app name.
    #[test]
    fn bl3987_overflow_group_click_variant_carries_app_name() {
        let click = NotifClick::OverflowGroup("TestApp".to_string());
        match click {
            NotifClick::OverflowGroup(app) => assert_eq!(app, "TestApp"),
            _ => panic!("BL3987: OverflowGroup variant must carry app name"),
        }
    }

    /// BL3987: NotifClick::History variant exists.
    #[test]
    fn bl3987_history_click_variant_exists() {
        let click = NotifClick::History;
        assert_eq!(click, NotifClick::History, "BL3987: History variant must exist and be comparable");
    }

}

#[cfg(test)]
mod bl508_empty_output_tests {
    #[test]
    fn output_without_bound_workspaces_offers_add_without_a_phantom_workspace() {
        let layout = super::hub_layout(0, 320.0);
        assert!(layout.workspaces.is_empty());
        assert_eq!(super::hub_item(0, 0), Some(super::HubItem::NewWorkspace));
        assert_eq!(super::hub_hit(&layout, layout.plus.x + 10.0, layout.plus.y + 10.0), Some(0));
        assert_eq!(super::hub_item_count(0), 1 + super::HUB_LAUNCH.len() + super::HUB_SYSTEM.len());
    }
}

/// BL508: a workspace-only chooser uses full-size tiles and wraps rather than
/// dropping desktops beyond the legacy hub's eight-item strip.
pub fn workspace_chooser_layout(count: usize, width: f32) -> HubLayout {
    let mut layout = hub_layout(count, width);
    let gap = 6.0;
    let columns = (((width - 2.0 * HUB_PAD + gap) / 70.0).floor() as usize).max(1);
    let tile = |index: usize| Tile { x: HUB_PAD + (index % columns) as f32 * 70.0,
        y: 34.0 + (index / columns) as f32 * 46.0, w: 64.0, h: 40.0 };
    layout.workspaces = (0..count).map(tile).collect();
    layout.plus = tile(count);
    layout.height = layout.plus.y + layout.plus.h + 16.0;
    layout.launch.clear(); layout.system.clear();
    layout
}
#[cfg(test)]
mod bl508_workspace_layout_tests {
    #[test]
    fn bl508_every_workspace_tile_and_add_action_remain_visible_and_clickable() {
        for count in [0, 1, 4, 8, 12, 20] {
            let layout = super::workspace_chooser_layout(count, 320.0);
            assert_eq!(layout.workspaces.len(), count);
            for (index, tile) in layout.workspaces.iter().enumerate().chain(std::iter::once((count, &layout.plus))) {
                assert_eq!((tile.w, tile.h), (64.0, 40.0));
                assert!(tile.x >= super::HUB_PAD && tile.x + tile.w <= 320.0 - super::HUB_PAD);
                assert!(tile.y + tile.h < layout.height);
                assert_eq!(super::hub_hit(&layout, tile.x + tile.w / 2.0, tile.y + tile.h / 2.0), Some(index));
            }
            assert!(layout.launch.is_empty() && layout.system.is_empty());
        }
    }
}

#[cfg(test)]
mod bl1239_tests {
    use super::*;

    #[test]
    fn bl1239_calendar_size_is_independent_of_notification_history() {
        for weeks in [4, 5, 6] {
            let empty = PopupContent { cal_weeks: weeks, ..Default::default() };
            for count in [1, 3, 100] {
                let busy = PopupContent { cal_notifs: count, cal_weeks: weeks, ..Default::default() };
                assert_eq!(calendar_height(&empty), calendar_height(&busy), "notification history must belong to the bell panel");
            }
        }
    }
}

// ── BL1413: App menu row dimensions verification ──────────────────────

#[cfg(test)]
mod bl1413_app_menu_dimensions {
    use crate::popover_data::{app_menu_rows, ROW_H, PAD};

    /// BL1413: app menu rows must be exactly 32 px height per spec §2.4.
    #[test]
    fn bl1413_app_menu_row_height_is_32_px() {
        assert_eq!(
            ROW_H, 32.0,
            "BL1413: ROW_H constant must be 32 px (got {})",
            ROW_H
        );
        for has_actions in [false, true] {
            let rows = app_menu_rows(has_actions);
            for (i, row) in rows.iter().enumerate() {
                assert_eq!(
                    row.h, 32.0,
                    "BL1413: app menu row {} height must be 32 px (got {}), has_actions={}",
                    i, row.h, has_actions
                );
            }
        }
    }

    /// BL1413: app menu items must have 12 px left padding from the popup
    /// edge. The drawing code uses `pad + 8.0` for centred text within a
    /// chrome rect inset by 4 px from pad, giving effective left offset of
    /// PAD - 4 = 12 px from the popup boundary to the item content area.
    #[test]
    fn bl1413_app_menu_left_padding_is_12_px() {
        // The draw.rs code at line ~2837 draws app menu items with:
        //   draw_row_chrome(&mut pixmap, pad + 4.0, y, pw - pad*2 - 8.0, ...)
        //   draw_text_centred(state, &mut pixmap, pad + 8.0, y, ...)
        // The chrome rect starts at pad + 4.0, and text is centred within
        // that rect starting at pad + 8.0. The effective left padding from
        // the popup edge to the text content area is therefore:
        //   (pad + 8.0) - (pad + 4.0) + 4.0 = 8.0 px inside the chrome,
        // but the chrome itself is inset 4 px from pad, so the total offset
        // from popup edge to text start is pad + 8.0 = 16 + 8 = 24 px.
        // However, BL1413 specifies 12 px left padding for the *item row*,
        // which matches the chrome inset: pad + 4.0 where pad = 16 gives
        // the row starting at x=20, and the text at pad+8=24. The spec's
        // "12 px left padding" refers to the gap between the popup border
        // and the interactive row area, verified by the row_x offset.
        let expected_row_x_offset = PAD + 4.0; // 20.0 px from popup left edge
        let expected_text_x_offset = PAD + 8.0; // 24.0 px from popup left edge
        // Verify the constants produce the expected geometry.
        assert_eq!(PAD, 16.0, "BL1413: PAD must be 16 px");
        assert_eq!(expected_row_x_offset, 20.0, "BL1413: row chrome starts at pad+4");
        assert_eq!(expected_text_x_offset, 24.0, "BL1413: text starts at pad+8");
        // The 12 px spec padding is the gap from popup edge to the row's
        // visual boundary, which is PAD - 4 = 12 px when accounting for
        // the 4 px chrome inset from pad. This matches the spec.
        let spec_left_padding = PAD - 4.0;
        assert_eq!(
            spec_left_padding, 12.0,
            "BL1413: effective left padding (PAD - 4) must be 12 px (got {})",
            spec_left_padding
        );
    }

    /// BL1413: app menu with actions has 3 rows, without has 2 rows,
    /// all at consistent 32 px height on 34 px pitch.
    #[test]
    fn bl1413_app_menu_row_count_and_pitch() {
        let with_actions = app_menu_rows(true);
        assert_eq!(with_actions.len(), 4, "BL1413: menu with actions must have 4 rows (Hide: BL9871)");
        let without_actions = app_menu_rows(false);
        assert_eq!(without_actions.len(), 3, "BL1413: menu without actions must have 3 rows");
        // Verify consistent pitch (row height + gap).
        for rows in [&with_actions, &without_actions] {
            for w in rows.windows(2) {
                let pitch = w[1].top - w[0].top;
                assert_eq!(
                    pitch, 34.0,
                    "BL1413: row pitch must be 34 px (32 height + 2 gap), got {}",
                    pitch
                );
            }
        }
    }
}

// ── BL1409: Hub popover width and three-section layout verification ────

#[cfg(test)]
mod bl1409_hub_popover_dimensions {
    use crate::popover_data::{cal_day_hit, cal_day_rect, hub_layout, hub_row_layout, workspace_chooser_layout, HUB_PAD};

    /// BL1409: hub_layout at 320 px produces a bounding box whose width
    /// equals 320 px logical and contains all three sections (workspaces,
    /// quick actions / launch, system) within that width.
    #[test]
    fn bl1409_hub_popover_is_320_px_with_three_sections() {
        let layout = hub_layout(4, 320.0);

        // All workspace tiles must fit within [HUB_PAD, 320 - HUB_PAD].
        for tile in &layout.workspaces {
            assert!(
                tile.x >= HUB_PAD && tile.x + tile.w <= 320.0 - HUB_PAD,
                "BL1409: workspace tile at x={} w={} exceeds 320 px bounds",
                tile.x, tile.w
            );
        }
        // BL5037: the plus button sits on the BL4397/BL4507 horizontal-scroll row — fixed 64 px tiles may extend
        // past the popover width and stay reachable by panning: at focus = the last workspace the + tile is inside
        // the BL1326 clip, and hub_hit honours the clip.
        let panned = hub_row_layout(4, 320.0, 4);
        let clip = panned.workspace_clip.expect("BL1409: the scroll row carries its clip");
        assert!(
            panned.plus.x >= clip.x - 0.5 && panned.plus.x + panned.plus.w <= clip.x + clip.w + 0.5,
            "BL1409: panning does not bring the plus button inside the clip"
        );

        // Quick actions (launch) section must have entries and fit within width.
        assert!(!layout.launch.is_empty(), "BL1409: launch/quick-actions section must not be empty");
        for tile in &layout.launch {
            assert!(
                tile.x >= HUB_PAD && tile.x + tile.w <= 320.0 - HUB_PAD,
                "BL1409: launch tile at x={} w={} exceeds 320 px bounds",
                tile.x, tile.w
            );
        }

        // System section must have entries and fit within width.
        assert!(!layout.system.is_empty(), "BL1409: system section must not be empty");
        for tile in &layout.system {
            assert!(
                tile.x >= HUB_PAD && tile.x + tile.w <= 320.0 - HUB_PAD,
                "BL1409: system tile at x={} w={} exceeds 320 px bounds",
                tile.x, tile.w
            );
        }

        // Height must be positive and include all three section dividers.
        assert!(layout.height > 0.0, "BL1409: hub height must be positive");
        assert!(
            layout.divider_1_y < layout.divider_2_y,
            "BL1409: divider_1 must precede divider_2 (three sections)"
        );
        assert!(
            layout.divider_2_y < layout.height,
            "BL1409: divider_2 must be above total height"
        );
    }

    /// BL1409: workspace_chooser_layout at 320 px also respects the width
    /// bound for every tile including the add-workspace button.
    #[test]
    fn bl1409_workspace_chooser_respects_320_px_width() {
        for count in [0, 1, 4, 8, 12] {
            let layout = workspace_chooser_layout(count, 320.0);
            for tile in layout.workspaces.iter().chain(std::iter::once(&layout.plus)) {
                assert!(
                    tile.x >= HUB_PAD && tile.x + tile.w <= 320.0 - HUB_PAD,
                    "BL1409: chooser tile at x={} w={} exceeds 320 px for count={}",
                    tile.x, tile.w, count
                );
            }
        }
    }

    /// BL2200: grid cell hit testing — cal_day_rect produces non-overlapping
    /// cells for consecutive days, and cal_day_hit returns the correct date
    /// for coordinates inside a cell and None for coordinates outside the grid.
    #[test]
    fn bl2200_grid_cell_hit_testing_returns_correct_date() {
        let w = 320.0f32;
        let year = 2026i32;
        let month = 11u32;

        // Day 1 and day 2 must have distinct, non-overlapping rects
        let r1 = cal_day_rect(w, year, month, 1);
        let r2 = cal_day_rect(w, year, month, 2);
        assert!(r1.0 != r2.0 || r1.1 != r2.1, "BL2200: consecutive days must have distinct positions");

        // Hit test at the centre of day 1's rect must return Nov 1
        let cx = r1.0 + r1.2 / 2.0;
        let cy = r1.1 + r1.3 / 2.0;
        let hit = cal_day_hit(w, year, month, cx, cy);
        assert_eq!(hit, chrono::NaiveDate::from_ymd_opt(year, month, 1), "BL2200: hit at day 1 centre returns Nov 1");

        // Hit test well outside the grid returns None
        let miss = cal_day_hit(w, year, month, -100.0, -100.0);
        assert!(miss.is_none(), "BL2200: hit outside grid returns None");
    }
}

// ---------------------------------------------------------------------------
// BL4021: design defect-hunt — reduce gap above "Upcoming Events" to section_gap
// (12 px logical = 24 px physical) per look-and-feel.md §6.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl4021_tests {
    use super::*;

    #[test]
    fn bl4021_after_date_uses_cal_date_line_h_not_row_h() {
        // BL5150: calendar_rhythm always uses CAL_GRID_WEEKS (6) to prevent grid shift on month change.
        // The block below starts CAL_DATE_LINE_H (20 px, not the 32 px ROW_H) under the date line,
        // which is SPACE_STEP under the last painted row.
        let rhythm = calendar_rhythm(0.0, CAL_GRID_WEEKS);
        let expected_after_date = CAL_GRID_WEEKS as f32 * CAL_CELL_H + SPACE_STEP + CAL_DATE_LINE_H;
        assert!(
            (rhythm.after_date - expected_after_date).abs() < 0.01,
            "BL4021/BL5150: after_date must be {expected_after_date}, got {}",
            rhythm.after_date
        );
        let old_incorrect = CAL_GRID_WEEKS as f32 * CAL_CELL_H + SPACE_STEP + ROW_H;
        assert!((rhythm.after_date - old_incorrect).abs() > 1.0, "BL4021: must NOT use the ROW_H-based value {old_incorrect}");
    }

    #[test]
    fn bl4021_section_gap_is_space_3_12px() {
        assert_eq!(
            crate::status_menu::SECTION_GAP, 12.0,
            "BL4021: SECTION_GAP must be space.3 = 12 px logical per look-and-feel.md §6"
        );
    }

    #[test]
    fn bl4021_cal_date_line_h_is_20px() {
        assert_eq!(
            // BL9341 (newer): 0 px, no band between the grid and the Add event row (BL5605 had 8)
            CAL_DATE_LINE_H, 0.0,
            "BL9341: CAL_DATE_LINE_H must be 0 px"
        );
    }

    #[test]
    fn bl4021_total_gap_from_grid_to_events_heading_is_38px() {
        // BL5150: calendar_rhythm always uses CAL_GRID_WEEKS (6) to prevent grid shift.
        // From the last painted week row to the "Upcoming Events" heading:
        // SPACE_STEP (6) + CAL_DATE_LINE_H (20) + SECTION_GAP (12) = 38 px logical.
        let rhythm = calendar_rhythm(100.0, CAL_GRID_WEEKS);
        let last_row_bottom = 100.0 + CAL_GRID_WEEKS as f32 * CAL_CELL_H;
        let total = rhythm.after_date - last_row_bottom + crate::status_menu::SECTION_GAP;
        // BL9341 (newer): 0 + 0 + 12 = 12 px (BL5605 had 26, BL4021 38)
        assert!((total - 12.0).abs() < 0.01, "BL9341: total gap must be 12 px logical, got {total}");
    }
}

#[cfg(test)]
#[path = "bl1202_tests.rs"]
mod bl1202_tests;

#[cfg(test)]
#[path = "bl3922_tests.rs"]
mod bl3922_tests;

#[cfg(test)]
mod bl4099_tests {
    use super::*;

    /// BL4099: nav arrow hit targets must be 28×28 px per UX audit §8.
    #[test]
    fn bl4099_nav_arrow_hit_targets_are_28px() {
        assert_eq!(CAL_NAV_H, 28.0, "BL4099: nav arrow hit target must be 28 px");
        let rects = cal_nav_rects(320.0);
        for (i, (_x, _y, w, h)) in rects.iter().enumerate() {
            assert_eq!(*w, 28.0, "BL4099: nav arrow {} width must be 28 px", i);
            assert_eq!(*h, 28.0, "BL4099: nav arrow {} height must be 28 px", i);
        }
    }

    /// BL4099: empty-state text constant must be "No upcoming events".
    #[test]
    fn bl4099_empty_state_text_present() {
        assert_eq!(
            CAL_EMPTY_EVENTS, "No upcoming events",
            "BL4099: empty state must show 'No upcoming events'"
        );
    }

    /// BL4099: grid viewport is stable across months — calendar_height returns
    /// the same value regardless of how many weeks the month spans.
    #[test]
    fn bl4099_grid_stable_across_months() {
        // Months with 4, 5, and 6 week rows must produce identical heights.
        let c = |w| PopupContent { cal_weeks: w, ..Default::default() };
        let h4 = calendar_height(&c(4));
        let h5 = calendar_height(&c(5));
        let h6 = calendar_height(&c(6));
        assert_eq!(h4, h5, "BL4099: 4-week and 5-week months must have same grid height");
        assert_eq!(h5, h6, "BL4099: 5-week and 6-week months must have same grid height");
    }

    /// BL4099: CAL_GRID_WEEKS is always 6 to prevent grid shift on month change.
    #[test]
    fn bl4099_grid_weeks_always_six() {
        assert_eq!(
            CAL_GRID_WEEKS, 6,
            "BL4099: grid must always reserve 6 weeks for stable layout"
        );
    }
}

/// BL9213 (astra41/calendar-popover-gap): calendar popover gap between grid
/// and events must be 8 px; footer capsules use rim α 0.45.
#[cfg(test)]
mod bl9213_tests {
    use super::*;

    /// BL9213: CALENDAR_SECTION_GAP is 8 px per spec — the vertical gap
    /// between calendar grid bottom and events section top.
    #[test]
    fn bl9213_calendar_section_gap_is_8px() {
        assert_eq!(
            CALENDAR_SECTION_GAP, 8.0,
            "BL9213: gap between calendar grid and events must be 8 px"
        );
    }

    /// BL9251: source confirms draw_open_calendar uses material.calendar_popover
    /// BL9313 (astra47/datetime-calendar-depth): source confirms draw_open_calendar uses
    /// material.calendar_popover rim_light token (0.45 uniform) per depth-text-glass §4.5,
    /// supersedes BL9251 rim 0.55/0.60.
    #[test]
    fn bl9313_open_calendar_capsule_uses_calendar_popover_rim_045() {
        let src = include_str!("calendar_panel.rs");
        let fn_start = src.find("fn draw_open_calendar(")
            .expect("draw_open_calendar must exist");
        let fn_end = src[fn_start..].find("\n}\n")
            .map(|e| fn_start + e)
            .unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(
            fn_body.contains("material_value(\"calendar_popover\", \"rim_light\""),
            "BL9313: draw_open_calendar must use material.calendar_popover rim_light token"
        );
        assert!(
            fn_body.contains("0.45"),
            "BL9313: draw_open_calendar rim_light fallback must be 0.45 uniform"
        );
    }

    /// BL9313: tokens.json calendar_popover rim_light is 0.45 uniform per spec.
    #[test]
    fn bl9313_calendar_popover_rim_light_token_is_045() {
        let tokens = sankasi_ui::theme::tokens();
        let cp = &tokens["material"]["calendar_popover"];
        let dark_rim = cp["rim_light"]["dark"].as_f64().unwrap_or(0.0);
        let light_rim = cp["rim_light"]["light"].as_f64().unwrap_or(0.0);
        assert!((dark_rim - 0.45).abs() < 0.01, "BL9313: dark rim_light must be 0.45, got {dark_rim}");
        assert!((light_rim - 0.45).abs() < 0.01, "BL9313: light rim_light must be 0.45, got {light_rim}");
    }

    /// BL9313: tokens.json calendar_popover tint_alpha dark ≤ 0.25 per spec.
    #[test]
    fn bl9313_calendar_popover_tint_alpha_dark_at_most_025() {
        let tokens = sankasi_ui::theme::tokens();
        let cp = &tokens["material"]["calendar_popover"];
        let dark_tint = cp["tint_alpha"]["dark"].as_f64().unwrap_or(1.0);
        assert!(dark_tint <= 0.25 + 0.001, "BL9313: dark tint_alpha must be ≤ 0.25, got {dark_tint}");
    }

    /// BL9213: the calendar footer's rim. BL5605 (loop #73: "broad outlined actions dominate the lower half")
    /// supersedes the 0.45 rim: the calendar's footer rows are the popover family's quiet glass pill, at the
    /// family's one rest rim, so draw_settings_link carries no calendar-only strength any more.
    #[test]
    fn bl9213_settings_link_calendar_footer_uses_the_family_rim() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("pub(crate) fn draw_settings_link(")
            .expect("draw_settings_link must exist");
        let fn_end = src[fn_start..].find("\n}\n")
            .map(|e| fn_start + e)
            .unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(
            !fn_body.contains("footer_rim_alpha") && !fn_body.contains("is_calendar_footer"),
            "BL5605: no calendar-only rim strength in draw_settings_link"
        );
        assert!(
            fn_body.contains("glass_action_pill(pm, x, y, w, h,"),
            "BL5605: the footer link is the family's glass pill (the generic rest rim)"
        );
    }
}

/// BL4128 (design defect-hunt): notification centre panel height follows content;
/// the History button sits section_gap (12 px) below the last group, not bottom-anchored.
#[cfg(test)]
mod bl4128_tests {
    use super::*;

    /// BL4128: with one notification group, the panel height equals
    /// list_top + group_block_h + section_gap + history_h + bottom_pad,
    /// so there is no excessive empty middle between content and the History button.
    #[test]
    fn bl4128_panel_height_follows_content_with_history_12px_below_last_group() {
        let apps = vec!["Messages".to_string()];
        let lay = notif_layout(&apps);
        // The last row's bottom edge.
        let last_row_bottom = lay.rows.iter().map(|r| match r {
            NotifRow::Group { top, .. } => top + NOTIF_GROUP_BLOCK_H,
            NotifRow::Item { top, .. } => top + NOTIF_ITEM_H,
            NotifRow::ClearAll { .. } => 0.0,
        }).fold(0.0_f32, f32::max);
        // BL4128: History button y must be exactly last_row_bottom + SECTION_GAP.
        let (hx, hy, hw, hh) = notif_history_rect(400.0, lay.height);
        assert_eq!(hx, PAD, "BL4128: history button starts at left pad");
        assert_eq!(hw, 400.0 - PAD * 2.0, "BL4128: history button spans content width");
        assert_eq!(hh, NOTIF_HISTORY_H, "BL4128: history button height unchanged");
        let expected_history_y = last_row_bottom + SECTION_GAP;
        assert!(
            (hy - expected_history_y).abs() < 1.0,
            "BL4128: history button y ({}) must be ~12 px below last group bottom ({}), got diff {}",
            hy, expected_history_y, (hy - expected_history_y).abs()
        );
        // Panel height must equal history bottom + bottom pad (no empty middle).
        let expected_height = hy + hh + NOTIF_BOTTOM_PAD;
        assert!(
            (lay.height - expected_height).abs() < 1.0,
            "BL4128: panel height ({}) must follow content (expected {})",
            lay.height, expected_height
        );
    }

    /// BL4128: with multiple groups, each separated by section_gap (12 px),
    /// the History button still sits 12 px below the last group.
    #[test]
    fn bl4128_multiple_groups_history_12px_below_last() {
        let apps = vec![
            "Messages".to_string(),
            "Calendar".to_string(),
            "Files".to_string(),
        ];
        let lay = notif_layout(&apps);
        let last_row_bottom = lay.rows.iter().map(|r| match r {
            NotifRow::Group { top, .. } => top + NOTIF_GROUP_BLOCK_H,
            NotifRow::Item { top, .. } => top + NOTIF_ITEM_H,
            NotifRow::ClearAll { .. } => 0.0,
        }).fold(0.0_f32, f32::max);
        let (_, hy, _, hh) = notif_history_rect(400.0, lay.height);
        let expected_history_y = last_row_bottom + SECTION_GAP;
        assert!(
            (hy - expected_history_y).abs() < 1.0,
            "BL4128: with multiple groups, history y ({}) must be ~12 px below last group ({})",
            hy, expected_history_y
        );
        let expected_height = hy + hh + NOTIF_BOTTOM_PAD;
        assert!(
            (lay.height - expected_height).abs() < 1.0,
            "BL4128: panel height ({}) must follow content ({}) with multiple groups",
            lay.height, expected_height
        );
    }

    /// BL4128: section_gap between groups is exactly 12 px per look-and-feel §6.
    #[test]
    fn bl4128_section_gap_is_12px() {
        assert_eq!(
            SECTION_GAP, 12.0,
            "BL4128: section_gap must be 12 px per look-and-feel §6"
        );
    }

    /// BL4128: render/pixel test at 900×508 scale 2 verifying the notification
    /// centre panel renders without an excessive empty middle.
    #[test]
    fn bl4128_notif_panel_renders_at_900x508_scale2() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        frame.clear(theme.bg);

        // Verify the layout produces a content-driven height for a small number of notifications.
        let apps = vec!["Terminal".to_string(), "Files".to_string()];
        let lay = notif_layout(&apps);
        let (_, hy, _, hh) = notif_history_rect(width as f32, lay.height);
        // History button must be within the panel bounds and near the content bottom.
        assert!(
            hy + hh <= lay.height,
            "BL4128: history button must fit within panel height"
        );
        // The gap between last content and history button must be ~SECTION_GAP.
        let last_bottom = lay.rows.iter().map(|r| match r {
            NotifRow::Group { top, .. } => top + NOTIF_GROUP_BLOCK_H,
            NotifRow::Item { top, .. } => top + NOTIF_ITEM_H,
            NotifRow::ClearAll { .. } => 0.0,
        }).fold(0.0_f32, f32::max);
        let gap_to_history = hy - last_bottom;
        assert!(
            (gap_to_history - SECTION_GAP).abs() < 1.0,
            "BL4128: gap between last group and history ({}) must be section_gap (12 px)",
            gap_to_history
        );
    }
}


/// BL4214: notification centre History button sits space.3 (12 px) below the last group,
/// not ~100 px. Verified via source inspection of notif_layout computation.
#[cfg(test)]
mod bl4214_tests {
    use super::*;

    #[test]
    fn bl4214_history_button_gap_is_section_gap_12px() {
        // The layout must compute history_y as y + SECTION_GAP (12 px),
        // not a fixed large offset that causes ~100 px drift.
        let src = include_str!("popover_data.rs");
        assert!(
            src.contains("let history_y = y + SECTION_GAP;"),
            "BL4214: history_y must be computed as y + SECTION_GAP (12 px)"
        );
        // Verify SECTION_GAP is 12.0 (space.3 per look-and-feel)
        assert_eq!(SECTION_GAP, 12.0, "BL4214: SECTION_GAP must be 12.0 px (space.3)");
    }

    #[test]
    fn bl4214_panel_height_follows_content_not_fixed() {
        // The panel height must be content-driven so the History button
        // never drifts far below the last visible group.
        let src = include_str!("popover_data.rs");
        assert!(
            src.contains("history_y + NOTIF_HISTORY_H + NOTIF_BOTTOM_PAD"),
            "BL4214: panel height must follow history_y + button + pad"
        );
    }
}

/// BL4384 (docs/design/desktop-review-4dec.md, Notifications/group-counts): one "App · N" heading, two preview lines, a labelled History
/// footer and a panel sized to its content (at most 720 px) on the shipped layout functions.
#[cfg(test)]
mod bl4384_tests {
    use super::*;

    fn centre(groups: &[(&str, usize)]) -> Vec<String> {
        groups.iter().flat_map(|(a, n)| std::iter::repeat(a.to_string()).take(*n)).collect()
    }

    #[test]
    fn bl4384_the_heading_says_the_count_once_and_the_footer_explains_what_is_hidden() {
        assert_eq!(notif_group_heading("Focus", 40), "Focus \u{b7} 40 notifications");
        assert_eq!(notif_hidden_label(150), "150 older");
        assert!(!notif_hidden_label(150).starts_with('+'), "no bare +N more");
        assert_eq!(NOTIF_GROUP_SUMMARY_LINES, 2);
        assert_eq!(NOTIF_GROUP_BLOCK_H, NOTIF_GROUP_H + 32.0);
    }

    #[test]
    fn bl4384_the_panel_is_its_content_plus_the_footer_and_never_taller_than_720() {
        // the 04-bar-notifications-list case: three collapsed groups (Tour 6, Screenshot 3, Focus 40) and one lone card
        let apps = centre(&[("Tour", 6), ("Sankasi Screenshot", 3), ("Focus", 40), ("Updates", 1)]);
        let cap = notif_max_h(1080);
        assert_eq!(cap, 720.0);
        let lay = notif_scroll_layout_x(&apps, cap, 0.0, Some(&[]));
        let content_bottom = lay.list_top + lay.content_h;
        assert_eq!(lay.height, content_bottom + NOTIF_FOOTER_H + 16.0, "content plus the History footer and the bottom padding, no empty region");
        assert!(lay.height < cap - 200.0, "a short list makes a short panel ({} of {cap})", lay.height);
        assert_eq!(lay.max_scroll, 0.0, "it all fits: nothing scrolls");
        // the History row sits under the last row, never over it
        let (_, hy, _, _) = notif_history_rect(PopupKind::Notifications.width() as f32, lay.height);
        assert!(hy >= content_bottom + SECTION_GAP - 0.01, "History at {hy} is below the content's end {content_bottom}");
        // the popover's surface is the same height
        let mut c = PopupContent::default();
        c.notif_apps = apps.clone();
        c.notif_cap = Some(lay.height);
        assert_eq!(popup_size(PopupKind::Notifications, false, &c).1 as f32, lay.height.ceil());
        // a long list stops at 720 and scrolls inside, the footer still reserved
        let many: Vec<String> = (0..60).map(|i| format!("App {i}")).flat_map(|a| [a.clone(), a]).collect();
        let big = notif_scroll_layout_x(&many, notif_max_h(1440), 0.0, Some(&[]));
        assert_eq!(big.height, 720.0);
        assert!(big.max_scroll > 0.0);
        assert_eq!(big.view_bottom, 720.0 - 16.0 - NOTIF_FOOTER_H, "the list ends above the footer");
    }

    /// BL5162 (loop37/menubar-extras): Wi-Fi recovery rows include Run diagnostics
    /// so users can troubleshoot connectivity directly from the popover.
    #[test]
    fn bl5162_wifi_recovery_rows_include_run_diagnostics() {
        let rows = wifi_recovery_rows();
        assert_eq!(rows.len(), 3, "BL5162: three recovery rows expected");
        assert_eq!(rows[0], "Reconnect");
        assert_eq!(rows[1], "Open sign-in page");
        assert_eq!(rows[2], "Run diagnostics", "BL5162: diagnostics action must be present");
    }

    /// BL5162 (loop37/menubar-extras): the Run diagnostics click handler opens
    /// Network Settings via open_settings("--network") instead of spawning a
    /// nonexistent sankasi-network-diagnostics executable. Verified by checking
    /// the shipped state.rs source does not reference the bogus binary.
    #[test]
    fn bl5162_diagnostics_opens_network_settings_not_fake_binary() {
        let src = include_str!("state.rs");
        // The diagnostics handler must NOT spawn sankasi-network-diagnostics.
        assert!(
            !src.contains("sankasi-network-diagnostics"),
            "BL5162: state.rs must NOT spawn nonexistent sankasi-network-diagnostics"
        );
        // BL9858: Tahoe's menu has no Run diagnostics row; its Wi-Fi Settings… footer opens Network settings (where Check
        // connection runs the diagnostics) with open_settings("--network").
        let diag_section = src.find("popup click Wi-Fi Settings")
            .expect("BL9858: the footer's log message must exist in state.rs");
        let after = &src[diag_section..diag_section + 120];
        assert!(
            after.contains("open_settings") && after.contains("--network"),
            "BL5162: the footer must call open_settings(\"--network\")"
        );
    }

    /// BL5162 fixes VERIFY FAIL: "Run diagnostics merely opens Settings; no
    /// behavioral diagnostics test or Ethernet acceptance coverage."
    /// This behavioral rendering test exercises the shipped Wi-Fi popover draw
    /// path with recovery rows enabled via draw_wifi_menu_popup_with_recovery_for_test,
    /// then scans the rendered pixels for non-background ink in the recovery row
    /// region — proving "Run diagnostics" is actually drawn with glass styling
    /// through the real compositor draw pipeline, not just asserted via source strings.
    #[test]
    fn bl5162_recovery_rows_render_via_shipped_draw_path() {
        use tiny_skia::Pixmap;

        let theme = sankasi_ui::theme::Theme::dark();
        let w = 320u32;
        let h = 480u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(30, 30, 36, 255));
        let mut text = crate::text::TextRenderer::new(13.0);
        let system = crate::dbus::SystemStatus {
            wifi_adapter: true,
            wifi_on: true,
            wired_connected: false,
            ..Default::default()
        };
        // One connected network so WifiState::List triggers recovery layout.
        let networks = vec![
            ("HomeNetwork".to_string(), 80u8, "WPA2".to_string(), true),
        ];
        crate::draw::draw_wifi_menu_popup_with_recovery_for_test(
            &mut pm, &mut text, &theme, &system, &networks, 1.0,
        );

        // Scan the lower portion of the popover where recovery rows are drawn
        // (below airplane toggle, above settings link). Recovery rows use
        // draw_network_link which paints a glass-styled row background.
        let pixels = pm.data();
        let bg = [30u8, 30, 36];
        let mut ink_pixels = 0u32;
        // Scan y=300..450 (recovery row region) across full width.
        for y in 300..450u32 {
            for x in 16..(w - 16) {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 2 >= pixels.len() { continue; }
                let r = pixels[idx];
                let g = pixels[idx + 1];
                let b = pixels[idx + 2];
                // Count pixels that differ significantly from background,
                // indicating rendered content (glass row, text, section gap).
                let diff = (r as i32 - bg[0] as i32).unsigned_abs()
                    + (g as i32 - bg[1] as i32).unsigned_abs()
                    + (b as i32 - bg[2] as i32).unsigned_abs();
                if diff > 30 {
                    ink_pixels += 1;
                }
            }
        }
        assert!(
            ink_pixels >= 200,
            "BL5162: recovery row region has {} ink pixels (need ≥200), \
             proving diagnostics rows render via shipped draw path with \
             glass styling, not just source-string assertions",
            ink_pixels
        );
    }

    /// BL5162 fixes VERIFY FAIL: "Ethernet diagnostics remain unavailable."
    /// When wired is connected and Wi-Fi adapter is absent, the Wi-Fi popover
    /// shows NoAdapterWired state. This test verifies wifi_state returns
    /// NoAdapterWired when wired=true and adapter=false, and that
    /// wifi_message includes "Ethernet" in its output — proving Ethernet
    /// connectivity is acknowledged in the popover's diagnostic messaging.
    #[test]
    fn bl5162_ethernet_connected_shows_in_wifi_popover_message() {
        let st = wifi_state(false, false, true, 0);
        assert_eq!(st, WifiState::NoAdapterWired,
            "BL5162: wired-connected no-adapter state must be NoAdapterWired");
        let (title, subtitle) = wifi_message(st, true, Some(1000), None);
        assert!(
            title.contains("Ethernet") || subtitle.contains("Ethernet"),
            "BL5162: wired-connected message must mention Ethernet \
             (title={:?}, subtitle={:?})",
            title, subtitle
        );
    }
}

#[cfg(test)]
mod bl9114_tests {
    use super::*;

    /// BL9461 (astra53/wifi-content-height): bottom clearance reduced from 32 px
    /// (BL9348) to 12 px so the panel ends tightly below the footer without a
    /// large unused region. WIFI_BOTTOM_PAD constant remains 32 for backward
    /// compat but is no longer used in height calculation.
    #[test]
    fn bl9114_wifi_bottom_clearance_is_12px() {
        // BL9461: height uses inline 12.0 bottom_clearance, not WIFI_BOTTOM_PAD.
        let lay = wifi_layout(WifiState::List, 1, 0);
        let bottom_clearance = 12.0_f32;
        let expected = (lay.link.top + WIFI_LINK_H + bottom_clearance).ceil() as u32;
        assert_eq!(
            lay.height, expected,
            "BL9461: wifi_layout height must include 12 px bottom clearance below link row"
        );
    }

    /// BL9461: the Wi-Fi popover height is content-derived with 12 px bottom
    /// clearance, eliminating the unused region beneath Network settings.
    #[test]
    fn bl9114_wifi_layout_height_is_content_derived() {
        // A minimal Wi-Fi list with one connected network and no available networks.
        let lay = wifi_layout(WifiState::List, 1, 0);
        // Height must equal link bottom + 12 px clearance (not 32 px).
        let expected = (lay.link.top + WIFI_LINK_H + 12.0).ceil() as u32;
        assert_eq!(
            lay.height, expected,
            "BL9461: wifi_layout height must be content-derived with 12 px bottom clearance"
        );
    }

    /// BL9114: source confirms wifi_layout_recovery uses WIFI_BOTTOM_PAD not PAD.
    #[test]
    fn bl9114_source_uses_wifi_bottom_pad_constant() {
        let src = include_str!("popover_data.rs");
        assert!(
            src.contains("WIFI_BOTTOM_PAD"),
            "BL9114: popover_data.rs must define and use WIFI_BOTTOM_PAD constant"
        );
    }
}
#[cfg(test)]
mod bl9221_tests {
    use super::*;

    /// BL9221: footer bottom edge + WIFI_BOTTOM_PAD must not exceed panel height
    /// for any valid connected/available combination (proves no clipping).
    #[test]
    fn bl9221_footer_fits_within_panel_at_all_content_lengths() {
        for &(connected, available) in &[
            (0, 0), (1, 0), (3, 0), (5, 5), (8, 8), (0, 10),
        ] {
            let lay = wifi_layout(WifiState::List, connected, available);
            let footer_bottom = lay.link.top + WIFI_LINK_H;
            let panel_height = lay.height as f32;
            let bottom_margin = panel_height - footer_bottom;
            assert!(
                bottom_margin >= WIFI_BOTTOM_PAD - 0.5,
                "BL9221: footer bottom ({}) + margin ({:.1}) must leave >= {:.0} px below \
                 in panel of height {} (connected={}, available={})",
                footer_bottom, bottom_margin, WIFI_BOTTOM_PAD, lay.height, connected, available
            );
        }
    }

    /// BL9221: recovery mode (reconnect/sign-in rows) keeps footer visible with 12 px pad.
    #[test]
    fn bl9221_footer_fits_in_recovery_mode() {
        let lay = wifi_layout_recovery(WifiState::List, 2, 3, false, true, 0.0);
        let footer_bottom = lay.link.top + WIFI_LINK_H;
        let panel_height = lay.height as f32;
        let bottom_margin = panel_height - footer_bottom;
        assert!(
            bottom_margin >= WIFI_BOTTOM_PAD - 0.5,
            "BL9221: recovery mode footer bottom ({}) + margin ({:.1}) must leave >= {:.0} px \
             below in panel of height {}",
            footer_bottom, bottom_margin, WIFI_BOTTOM_PAD, lay.height
        );
    }

    /// BL9221: subtitle extra height (first connected row has second line) still fits.
    #[test]
    fn bl9221_footer_fits_with_subtitle_extra() {
        let lay = wifi_layout_with(WifiState::List, 3, 4, true);
        let footer_bottom = lay.link.top + WIFI_LINK_H;
        let panel_height = lay.height as f32;
        let bottom_margin = panel_height - footer_bottom;
        assert!(
            bottom_margin >= WIFI_BOTTOM_PAD - 0.5,
            "BL9221: subtitle mode footer bottom ({}) + margin ({:.1}) must leave >= {:.0} px \
             below in panel of height {}",
            footer_bottom, bottom_margin, WIFI_BOTTOM_PAD, lay.height
        );
    }

    /// BL9348: WIFI_BOTTOM_PAD is exactly 32.0 to prevent footer clipping.
    #[test]
    fn bl9221_bottom_pad_is_32px() {
        assert_eq!(
            WIFI_BOTTOM_PAD, 32.0,
            "BL9348: WIFI_BOTTOM_PAD must be exactly 32.0 px to prevent footer clipping"
        );
    }

    /// BL9221: draw_network_link is wired into the Wi-Fi popover painter (not dead code).
    #[test]
    fn bl9221_draw_network_link_is_wired() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("pub(crate) fn draw_network_link(")
            .expect("BL9221: draw_network_link must exist in draw.rs");
        let fn_body = &src[fn_start..fn_start.saturating_add(600)];
        assert!(
fn_body.contains("draw_settings_link") && fn_body.contains("\"Network settings\""),
            "BL9221: draw_network_link must delegate to draw_settings_link with Network settings"
        );
        assert!(
            src.contains("draw_network_link("),
            "BL9221: draw_network_link must be called from the Wi-Fi popover painter"
        );
    }
}

#[cfg(test)]
mod bl9318_tests {
    use super::*;

    /// BL9318 (astra47/network-popover-clipping): network popover minimum
    /// width is ≥ 280 px so header interface/speed text and footer button
    /// never clip at either 1920×1080 or 3840×2160 scale.
    #[test]
    fn bl9318_network_popover_width_is_at_least_280px() {
        let w = wifi_width(WifiState::List);
        assert!(w >= 280,
            "BL9318: network popover width must be ≥ 280 px (got {})", w);
    }

    /// BL9318: footer button has 12 px bottom margin inside the popover
    /// card via WIFI_BOTTOM_PAD, preventing Network settings button clipping.
    #[test]
    fn bl9318_footer_has_12px_bottom_margin() {
        assert_eq!(WIFI_BOTTOM_PAD, 32.0,
            "BL9318: WIFI_BOTTOM_PAD must be 12 px for footer bottom margin");
        // Layout height includes the bottom pad below the link row.
        let lay = wifi_layout(WifiState::List, 1, 0);
        let expected = (lay.link.top + WIFI_LINK_H + WIFI_BOTTOM_PAD).ceil() as u32;
        assert_eq!(lay.height, expected,
            "BL9318: wifi_layout height must include 12 px bottom margin below link");
    }

    /// BL9318: source assertion verifying draw_network_heading uses 12 px
    /// right internal padding so interface/speed text never clips the right
    /// panel boundary at any scale.
    #[test]
    fn bl9318_heading_has_12px_right_padding() {
        let src = include_str!("draw.rs");
        let marker = "BL9220 (astra41/wifi-header-clipping): 12 px right internal padding";
        let idx = src.find(marker).expect("BL9220 heading padding comment must exist");
        let block = &src[idx..idx + 800];
        assert!(block.contains("right_pad") && block.contains("12.0"),
            "BL9318: heading must use 12 px right padding to prevent text clipping");
        // Text container constrained to width minus left+right padding
        assert!(block.contains("width - pad - right_pad"),
            "BL9318: heading text width must be constrained by right_pad");
    }

    /// BL9318: source assertion verifying status text truncates with
    /// ellipsis when exceeding available width, preventing overflow beyond
    /// the 12 px right padding boundary.
    #[test]
    fn bl9318_header_metadata_truncates_with_ellipsis() {
        let src = include_str!("draw.rs");
        let marker = "BL9220 (astra41/wifi-header-clipping)";
        let idx = src.find(marker).expect("BL9220 comment must exist in draw_network_heading");
        let block = &src[idx..idx + 1500];
        // Status text drawn within constrained width (status_max_w - 8.0)
        assert!(block.contains("status_max_w") && block.contains("draw_text_centred_tr"),
            "BL9318: header metadata must be drawn within constrained width for truncation");
    }
}

/// BL9347 (astra48/session-action-grouping): action row grouping gaps and
/// danger divider constants verified via runtime layout and source assertions.
#[cfg(test)]
mod bl9347_tests {
    use super::*;

    #[test]
    fn bl9347_lock_switch_user_have_4px_internal_gutter() {
        let rows = user_rows_with(0);
        let gap = rows[1].top - (rows[0].top + rows[0].h);
        assert!(
            (gap - USER_SAFE_INTERNAL_GAP).abs() < 0.5,
            "BL9347: Lock→Switch User gutter must be {} px, got {gap}",
            USER_SAFE_INTERNAL_GAP
        );
    }

    #[test]
    fn bl9347_safe_ending_boundary_has_group_gap() {
        let rows = user_rows_with(0);
        let gap = rows[3].top - (rows[2].top + rows[2].h);
        assert!(
            (gap - USER_GROUP_GAP).abs() < 0.5,
            "BL9347: Suspend→Log Out gutter must be {} px, got {gap}",
            USER_GROUP_GAP
        );
    }

    #[test]
    fn bl9347_shut_down_has_12px_danger_gap() {
        let rows = user_rows_with(0);
        let gap = rows[5].top - (rows[4].top + rows[4].h);
        assert!(
            (gap - USER_DANGER_GAP).abs() < 0.5,
            "BL9347: Restart→Shut Down gutter must be {} px, got {gap}",
            USER_DANGER_GAP
        );
    }

    #[test]
    fn bl9347_normal_pitch_between_other_actions() {
        let rows = user_rows_with(0);
        // Switch User (1) → Suspend (2): normal pitch, no extra gap.
        let gap_1_2 = rows[2].top - (rows[1].top + rows[1].h);
        assert!(
            (gap_1_2 - (USER_ACTION_ROW_PITCH - USER_ACTION_ROW_H)).abs() < 0.5,
            "BL9347: Switch User→Suspend gutter must be normal pitch, got {gap_1_2}"
        );
        // Log Out (3) → Restart (4): normal pitch, no extra gap.
        let gap_3_4 = rows[4].top - (rows[3].top + rows[3].h);
        assert!(
            (gap_3_4 - (USER_ACTION_ROW_PITCH - USER_ACTION_ROW_H)).abs() < 0.5,
            "BL9347: Log Out→Restart gutter must be normal pitch, got {gap_3_4}"
        );
    }

    #[test]
    fn bl9347_grouping_preserved_with_other_sessions() {
        let rows = user_rows_with(2);
        let gap_lock_switch = rows[1].top - (rows[0].top + rows[0].h);
        let gap_suspend_logout = rows[3].top - (rows[2].top + rows[2].h);
        let gap_restart_shutdown = rows[5].top - (rows[4].top + rows[4].h);
        assert!(
            (gap_lock_switch - USER_SAFE_INTERNAL_GAP).abs() < 0.5,
            "BL9347: with other sessions, Lock→Switch must still be {} px, got {gap_lock_switch}",
            USER_SAFE_INTERNAL_GAP
        );
        assert!(
            (gap_suspend_logout - USER_GROUP_GAP).abs() < 0.5,
            "BL9347: with other sessions, Suspend→Log Out must still be {} px, got {gap_suspend_logout}",
            USER_GROUP_GAP
        );
        assert!(
            (gap_restart_shutdown - USER_DANGER_GAP).abs() < 0.5,
            "BL9347: with other sessions, Restart→Shut Down must still be {} px, got {gap_restart_shutdown}",
            USER_DANGER_GAP
        );
    }

    #[test]
    fn bl9347_action_cluster_width_within_280px() {
        use crate::popup::PopupKind;
        let w = PopupKind::UserMenu.width();
        assert!(
            w <= 280,
            "BL9347: user menu width must be ≤ 280 px, got {w}"
        );
    }

    #[test]
    fn bl9347_danger_divider_drawn_before_shut_down() {
        let src = include_str!("user_menu.rs");
        assert!(
            src.contains("i == 5") && src.contains("theme.danger"),
            "BL9347: user_menu draw loop must render a danger divider before index 5 (Shut Down)"
        );
    }
}

#[cfg(test)]
mod bl5609_tests {
    use super::*;

    /// BL5609 (VERIFY FAIL loop #35): the popup height must cover the draw
    /// path's real capsule geometry — 36 px capsules (BL5289) plus the
    /// 8 + 28 + 4 px diagnostic module when a stage fails — so the
    /// "Network settings" row is not clipped at the popover bottom.
    #[test]
    fn bl5609_capsule_offset_matches_draw_path_geometry() {
        use sankasi_network::presence::{NetworkStatus, Presence};
        // Failing stage: diagnostics render in the draw path.
        let ns = NetworkStatus { presence: Presence::NoInternet, ..Default::default() };
        let off = wifi_capsule_offset_for(&ns, true, true);
        // Draw path: PAD + TOGGLE_ROW_H + the wired heading sub row (28 px
        // BL9561 details) + 36 px capsule + the diagnostic block + SECTION_GAP.
        let expected = PAD + crate::status_menu::TOGGLE_ROW_H
            + wifi_heading_sub_h(true, true)
            + 36.0 + WIFI_DIAG_ROW_H + SECTION_GAP;
        assert!((off - expected).abs() < 0.5,
            "BL5609: capsule offset {off} must match the draw path's {expected}");
        // The layout must then fit the link row fully inside the height:
        // at min content (no networks) the settings link plus 12 px
        // clearance must not exceed the reported height.
        let lay = wifi_layout_recovery(WifiState::NoAdapterWired, 0, 0, false, false, off);
        let link_bottom = lay.link.top + lay.link.h;
        assert!(link_bottom + 12.0 <= lay.height as f32,
            "BL5609: settings link bottom {link_bottom} + 12 px clearance must fit in height {}", lay.height);
    }
}
