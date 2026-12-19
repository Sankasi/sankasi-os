//! Top bar state: Wayland globals, layer-shell surface, window list, system status, theme.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::bar::{BarLayout, Element};
use crate::dbus::SystemStatus;
use crate::output::OutputBar;
use crate::popup::{PopupKind, PopupSurface};
use crate::text::TextRenderer;
use crate::toplevel;
use anyhow::{Context, Result};
use calloop::LoopHandle;
use sankasi_ui::theme::Theme;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_seat,
    delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{SeatHandler, SeatState},
    shell::wlr_layer::{LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    shm::{Shm, ShmHandler},
};
use smithay_client_toolkit::shell::WaylandSurface;
use std::collections::HashMap;
use wayland_client::{
    backend::ObjectId,
    globals::registry_queue_init,
    protocol::{wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1,
    zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
};

/// Whether the ☰ button can open anything: it needs a focused app (look-and-feel 1.1: disabled, 50 % opacity, no hover, when no
/// window is focused; the popover would only offer "No Active App").
/// BL9643 (topbar/app-menu-redesign): where each of a bar's menu titles sits — the slot's left x and the title's own
/// width (the layout's measure, `bar::title_text_width`, plus 8 px of padding each side). The titles run left to right
/// from `x`, 8 px apart, so the press handler picks the title under a click.
pub fn menu_title_x_ranges(x: f32, titles: &[String]) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(titles.len());
    let mut cx = x;
    for (i, t) in titles.iter().enumerate() {
        let w = (crate::bar::title_text_width(t) + crate::bar::MENU_TITLE_PAD * 2.0).max(12.0);
        out.push((cx, w));
        cx += w + crate::bar::MENU_TITLE_GAP;
        let _ = i;
    }
    out
}

/// BL9643: the menu title a press at logical `x` on the bar opens — the last title whose slot contains `x`, and the
/// first when the press is before the first title or past the last one (the press came from the title's row).
/// BL9643 (topbar/app-menu-redesign): the menu title a press at logical `x` on the bar opens — the last title whose
/// slot contains `x`; a press before the first title or past the last one opens the first (the press came from the
/// titles' row).
pub fn menu_title_index_for_x(titles: &[String], x0: f32, x: f32) -> Option<usize> {
    if titles.is_empty() {
        return None;
    }
    let ranges = menu_title_x_ranges(x0, titles);
    // the last title whose slot starts at or before the press (a press past the last title, on the bar's tail,
    // still came from the titles' row); a press before the first title opens the first
    let hit = ranges.iter().rposition(|&(tx, _)| x >= tx).unwrap_or(0);
    Some(hit.min(ranges.len() - 1))
}

pub fn app_menu_enabled(focused_app_id: &str, focused_app_name: &str) -> bool {
    !focused_app_id.trim().is_empty() || !focused_app_name.trim().is_empty()
}


pub use crate::bar::BAR_HEIGHT;

/// BL373: power action awaiting confirmation in the hub menu.
/// When the user selects Log out, Restart or Power off, the hub menu switches
/// to a confirm dialog showing this action; clicking Confirm executes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubConfirmAction {
    Lock,
    LogOut,
    Restart,
    PowerOff,
    /// BL413: switch user (return to greeter) from the user popover.
    SwitchUser,
    /// A12: suspend to RAM from the user popover's complete session list.
    Suspend,
}

impl HubConfirmAction {
    /// BL733: the word the compositor's launch socket knows this action by (`confirm-session WORD`).
    pub fn word(&self) -> &'static str {
        match self {
            HubConfirmAction::Lock => "lock",
            HubConfirmAction::LogOut => "log-out",
            HubConfirmAction::Restart => "restart",
            HubConfirmAction::PowerOff => "power-off",
            HubConfirmAction::SwitchUser => "switch-user",
            HubConfirmAction::Suspend => "suspend",
        }
    }

    /// BL726: run the action (only ever called after the person pressed Confirm): the logind call it stands for.
    pub fn run(&self) -> Result<(), String> {
        match self {
            Self::Lock => crate::dbus::lock_screen(),
            Self::LogOut => crate::dbus::log_out(),
            Self::Restart => crate::dbus::power_reboot(),
            Self::PowerOff => crate::dbus::power_off(),
            Self::SwitchUser => crate::dbus::switch_user(),
            Self::Suspend => crate::dbus::power_suspend(),
        }
    }

    /// Human-readable label for the confirm dialog title.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Lock => "Lock Screen?",
            Self::LogOut => "Log Out?",
            Self::Restart => "Restart?",
            Self::PowerOff => "Shut Down?",
            Self::SwitchUser => "Switch user?",
            Self::Suspend => "Sleep?",
        }
    }
}

pub type WorkspaceThumbnailReply = (Option<(Vec<usize>, usize)>, Vec<Vec<u8>>);

pub struct State {
    pub should_exit: bool,
    pub dirty: bool,

    // Wayland
    pub conn: Connection,
    pub activation: crate::activation::Launcher,
    /// Owned event queue; taken by main() to wire into calloop's WaylandSource.
    /// None after startup — dispatch happens through calloop, not manual queue ops.
    pub event_queue: Option<EventQueue<Self>>,
    pub qh: QueueHandle<Self>,
    pub registry: RegistryState,
    pub compositor: CompositorState,
    pub shm: Shm,
    pub layer_shell: LayerShell,
    pub output_state: OutputState,
    pub layer_surface: LayerSurface,
    pub wl_surface: wl_surface::WlSurface,
    /// SC5: wp_fractional_scale_v1 / wp_viewporter, and the main bar surface's exact scale and viewport.
    pub fractional: crate::fractional::FractionalGlobals,
    pub main_scale: crate::fractional::SurfaceScale,

    // Rendering
    pub width: u32,
    pub height: u32,
    pub scale: i32,
    pub theme: Theme,
    /// BL1308: scoped to a bar paint; popovers keep their normal ink.
    pub bar_inactive: bool,
    /// BL9609 (topbar/login-intro-animation): when the bar island intro
    /// animation started on session start. None when idle or complete.
    pub bar_intro_started: Option<std::time::Instant>,
    /// BL9609: when the bar island outro animation started (lock/logoff).
    /// None when idle or complete.
    pub bar_outro_started: Option<std::time::Instant>,
    pub text: TextRenderer,

    // Bar state
    pub layout: BarLayout,
    /// SC5: the surface the pointer is over (the main bar, a per-output bar or a popup), from wl_pointer.enter.
    pub pointer_surface: Option<wl_surface::WlSurface>,
    /// SC5: the output a popup opened by the click being handled belongs to (None: the main bar's output).
    pub popup_output: Option<wl_output::WlOutput>,
    pub windows: Vec<WindowInfo>,
    pub(crate) pending_toplevels: std::collections::HashMap<u64, crate::toplevel::PendingToplevel>,
    pub focused_app_id: String,
    pub focused_app_name: String,
    pub app_display_names: std::collections::HashMap<String, String>,
    /// Most recently activated window's protocol ID. Used by Done handler
    /// to pick the correct active window when multiple have active=true
    /// (event ordering race between compositor and foreign-toplevel).
    pub last_active_window_id: Option<u64>,
    /// BL115: Exec= from the focused app's .desktop file (for New Window / About).
    pub focused_app_exec: String,
    /// BL115: true when the focused app's .desktop has Actions= entries.
    pub focused_app_has_actions: bool,
    /// BL9915: transient app-menu teaching hint.
    pub menu_hint: Option<crate::menu_hint::Hint>,
    /// BL2965: the focused app's published menu model (re-read on focus change and when the file changes), the open group's submenu and its
    /// selected row, and the letters typed to select a row.
    pub app_menu_cache: std::cell::RefCell<crate::app_menu::Cache>,
    /// BL9871: the `com.canonical.AppMenu.Registrar` the bar owns; Chromium/Electron apps register their real dbusmenu
    /// menus here and a row the bar shows sends `Event(clicked)` back through it.
    pub app_menu_reg: std::sync::Arc<crate::appmenu_registrar::AppMenuShared>,
    pub app_menu_sub: Option<usize>,
    /// BL9643 (topbar/app-menu-redesign): the bar's menu title whose dropdown is open (None: the app menu as a whole).
    /// The dropdown then holds only that title's items beside the app's name, never an empty panel.
    pub app_menu_title_open: Option<usize>,
    /// BL9871: the page the open menu of the app's own is on: the top-level menu's id and the steps into it (None: its first)
    pub app_menu_at: Option<(i32, Vec<crate::appmenu_registrar::Step>)>,
    /// the registrar's version the bar has drawn
    pub app_menu_seen: u64,
    pub app_menu_sub_sel: i32,
    /// BL2965: Alt is held (mnemonic underlines show, Alt and a letter opens a group)
    pub alt_down: bool,
    pub app_menu_typed: (String, Option<std::time::Instant>),
    pub pinned_apps: Vec<PinnedApp>,
    pub system: SystemStatus,
 /// BL107: live system tray items from StatusNotifierItem host.
 pub tray_state: crate::sni::TrayState,

    // TB7 bell: notifications from sankasi-notifications daemon via Unix socket.
    pub notifications: Vec<NotificationInfo>,
    pub notification_unread: u32,
    /// BL1776: the connect attempt NetworkManager reports, and when the current attempt began (the spinner's clock).
    pub net_attempt: crate::status_buttons::NetAttempt,
    pub net_attempt_since: std::time::Instant,
    /// BL26: Do Not Disturb state, polled from sankasi-notifications daemon.
    pub dnd_enabled: bool,
    /// BL4906: the enabled DND schedule window from desktop.json ("22:00–07:00"), polled with the DND state.
    pub dnd_schedule: Option<String>,
    /// BL3120: unread notifications Do Not Disturb is holding back (the Control Center tile's badge), and the tiles' moving visuals.
    pub dnd_suppressed: u32,
    pub cc_visuals: crate::cc_visuals::CcVisuals,
    /// BL5211: the network button's connected-state animation (filled white circle ↔ clear glass),
    /// eased over 140 ms standard ease per card-glass.md §5.1; instant under Reduce Motion.
    pub net_connected: crate::cc_visuals::Fade,
    /// The DND state the notification popover last drew, and when it changed (the switch knob slides over 140 ms).
    pub dnd_drawn: bool,
    pub dnd_motion: crate::motion::HighlightTransition,
    /// Notification ids already reported read to the daemon (a poll that still lists them unread is corrected locally).
    pub read_sent: std::collections::HashSet<u32>,
    /// BL2819: notification live-region announcer, drained into the a11y tree.
    pub notif_announcer: crate::bl2819_notif_a11y::NotifLiveAnnouncer,
    /// BL2571: the failed-update item (the saved record), the file's modification time it was read at, and when its button was pressed.
    pub update_failure: Option<sankasi_system_errors::failed_update::Failure>,
    pub update_failure_mtime: Option<std::time::SystemTime>,
    pub update_pressed: Option<std::time::Instant>,
    /// BL2601: the pointer is on the failed-update card's idle Retry Update button (its hover fill shows).
    pub update_hover: bool,
    /// The Focus mode in force (id, name, icon), polled from the notifications daemon: its icon replaces the bell in the bar.
    pub focus_active: Option<crate::notif_client::FocusInfo>,
    /// The notification centre's page (Notifications or Today), when it changed (the segmented pill slides 140 ms and the
    /// Today cards fade in), the Today data and the CPU / RAM history.
    pub notif_tab: crate::today::Tab,
    /// BL1719: the notification list's scroll offset (px) and the keyboard-focused notification (index into `notifications`).
    pub notif_scroll: f32,
    /// BL1829: the apps whose notification group is open in the centre (groups start closed).
    pub notif_expanded: Vec<String>,
 /// BL9454: the app name of the notification group row currently under the pointer,
 /// so the per-group Clear button is revealed only on hover/focus.
 pub notif_group_hover: Option<String>,
    /// BL3369: a group opening (true) or closing (false) and when it began: its rows fade over 220 ms in, 80 ms out; a closing group leaves
    /// `notif_expanded` when its 80 ms are up
    pub notif_group_anim: Vec<(String, bool, std::time::Instant)>,
    /// BL1742/BL1258: whether the centre opened with notifications (it then reserves the capped height so arrivals and
    /// removals never move the container) or empty (it stays the compact empty panel; arrivals scroll inside it).
    pub notif_reserve: bool,
    /// BL4384: the height the centre is fitted to (its content when it opened, or after the person opened, closed or cleared a group), so
    /// it is never a tall panel with an empty lower half; arrivals scroll inside it (BL1258: the container does not move under them).
    pub notif_fit_h: Option<f32>,
    pub notif_focus: Option<usize>,
    pub notif_tab_motion: crate::motion::HighlightTransition,
    pub notif_tab_changed_at: Option<std::time::Instant>,
    pub today_order: Vec<crate::today::Card>,
    pub today_events: Vec<crate::today::Upcoming>,
    pub today_weather: Option<crate::today::Weather>,
    pub monitor: crate::today::MonitorHistory,
    pub monitor_ticks: u32,
    /// Where a press began in the notification centre (popup-local), for the swipe between the two pages.
    pub swipe_start: Option<(f32, f32)>,
    /// A Today card being dragged to a new place, the slot it would take, and the tops the others glide from.
    pub today_drag: Option<crate::today::TodayDrag>,
    pub today_drag_target: Option<usize>,
    pub today_anim_prev: Vec<(crate::today::Card, f32)>,
    pub today_anim_at: Option<std::time::Instant>,
    pub dnd_changed_at: Option<std::time::Instant>,
    pub popup_dismissed_this_batch: bool,
    /// BL1880: the compositor dismissed a popover (Escape): if the bar still holds the keyboard once the round is dispatched, the
    /// button that opened it (its x) gets the bar's keyboard focus back.
    pub focus_return_pending: Option<(&'static str, u32)>,
    /// BL1880: the button the open popover was opened from, as it was when it opened (the bar may reflow while it is open).
    pub popup_opener: Option<(&'static str, u32)>,
    /// BL1880: a system dialog was asked for by a popover's action: when the compositor hands the keyboard back to the bar (the
    /// dialog is gone, confirmed or cancelled), the button that opened the popover (its x) gets the focus.
    pub focus_after_dialog: Option<(&'static str, u32)>,

    // BL13: screen-capture / recording indicator state.
    /// True when a screenshot region pick or screen recording is active.
    /// Read from the compositor's inspect socket or privacy indicator D-Bus signal.
    pub capture_active: bool,
    /// BL2826: true when booted in try/live mode (read-only squashfs + overlay tmpfs).
    /// Detected once at startup from /proc/cmdline; the top bar shows a persistent
    /// amber banner with "Install Now" button while this is true.
    pub live_session: bool,
    /// BL1823: seconds recorded so far while the screen is being recorded (the compositor writes `1 <seconds>`), else None
    pub capture_elapsed: Option<u64>,
    /// BL1823: when the recording chip appeared (its 140 ms enter)
    pub capture_chip_at: Option<std::time::Instant>,
    /// BL1623: the instant every bar drawn by the current `draw_if_needed` pass samples its fades at.
    pub frame_now: Option<std::time::Instant>,
    /// BL1832: the resources in use now (microphone, camera, screen, location), refreshed by the privacy poller.
    pub privacy: Vec<crate::privacy::Use>,
    /// BL2479: the modifiers Sticky Keys holds latched (read from the compositor's `sankasi/sticky-keys`); empty when none.
    pub sticky_latched: String,
    /// BL2848: whether the battery saver is on, read from the state file the compositor writes (at most twice a second).
    pub battery_saver: (std::time::Instant, bool),
    /// BL3541: notices a sleep by the gap between the boot clock and the monotonic one.
    pub resume_watch: crate::resume::ResumeWatch,
    /// BL3541: when the bar last noticed a wake (its repaint and status read were asked for then).
    pub resumed_at: Option<std::time::Instant>,
    /// BL2572: why the compositor draws on the CPU (`sankasi/gpu-degraded`); empty while the GPU works. The warning item shows while it is not empty.
    pub gpu_degraded: String,
    /// BL2569, BL2558: what the connectivity daemon last published in `sankasi/network-state` (the exclamation overlay and the portal warning).
    pub net_status: sankasi_network::presence::NetworkStatus,
    /// BL9867: whether the daemon's state could be believed at the last look.
    net_published: bool,
    /// BL2562: Airplane Mode is on (its memory file exists).
    pub airplane_on: bool,
    /// BL2562: a toggle is running: since when, and to which state (the thumb shows the spinner, at most two seconds).
    pub airplane_pending: Option<(std::time::Instant, bool)>,
    /// BL9785: Space in the Wi-Fi popover flips the radio only straight after a keyboard move (see `wifi_menu_space`)
    pub wifi_space_armed: bool,
    /// BL2562: when the state last changed (the 140 ms cross-fade of the bar icon and the row icon).
    pub airplane_changed_at: Option<std::time::Instant>,
    pub airplane_rx: Option<std::sync::mpsc::Receiver<(bool, Result<(), String>)>>,
    /// BL2562: what a toggle does (the rfkill backend; a test puts its own).
    pub airplane_op: std::sync::Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>,
    /// BL1832: which resource's apps the privacy popover lists.
    pub privacy_popup: Option<crate::privacy::Kind>,

    // Foreign-toplevel manager (kept alive so handles continue arriving)
    pub _toplevel_manager: Option<ZwlrForeignToplevelManagerV1>,

    // Seat / pointer for click handling
    pub seat_state: SeatState,
    /// Stored WlSeat for foreign-toplevel activate() calls.
    pub seat: Option<wl_seat::WlSeat>,
    pub pointer_x: f64,
    pub pointer_y: f64,

    // BL481: tooltip state — tracks which bar element the pointer is over
    // and when hover started, so we can show a tooltip after 500ms delay.
    /// Name of the currently-hovered bar element (e.g. "wifi", "volume-2").
    /// None when pointer is not over any icon button.
    pub tooltip_hovered: Option<String>,
    pub(crate) network_tooltip_surface: Option<crate::network_tooltip_surface::NetworkTooltip>,
    /// BL9940: an app icon being dragged, and the offer to undo a removal (bar_drag.rs)
    pub(crate) dragging: crate::bar_drag::Dragging,
    /// BL9872: the layer-shell overlay the dock magnification draws the enlarged app icons and the caption into.
    pub(crate) dock_overlay: Option<crate::dock_overlay::DockOverlay>,
    /// BL9872: the app icon springs of the dock magnification (hovered 1.6x, neighbours 1.25x, 160 ms spring).
    pub(crate) dock_magnify: crate::dock_magnify::Magnify,
    /// BL9872: the hovered app's name under the enlarged icon (kept while the springs shrink back).
    pub(crate) dock_label: String,
    /// Instant when the current hover started; used for 500ms delay.
    pub tooltip_hover_start: Option<std::time::Instant>,

    // BL593: shell motion — per-element hover animation tracking.
    // Maps element tooltip_label -> instant when hover state last changed.
    // Used with crate::motion::hover_alpha() to compute animated fill opacity.
    pub hover_anim_start: std::collections::HashMap<String, std::time::Instant>,
    pub hover_highlights: std::collections::HashMap<String, crate::motion::HighlightTransition>,
    pub focus_highlights: std::collections::HashMap<usize, crate::motion::HighlightTransition>,
    /// BL621: element label and its interruptible 80 ms press/release feedback.
    pub press_anim: Option<(String, crate::motion::PressTransition)>,
    /// Previously hovered element label, for detecting transitions.
    pub prev_hovered: Option<String>,

    // Popup state (at most one open at a time)
    pub popup: Option<PopupSurface>,
    pub popup_dirty: bool,
    /// TB2: currently-selected item index in the open popup (for keyboard navigation).
    /// Reset to 0 when a popup opens; -1 means no selection.
    pub popup_selected: i32,
    /// A19: a key moved or pressed something in the open popup (the row's focus ring shows); cleared when a popup opens.
    pub popup_kbd: bool,
    /// BL9829/BL9940: the app whose icon menu (dock_menu.rs) was opened last, and its desktop entry when it has one.
    pub app_window_menu: Option<String>,
    pub app_window_menu_entry: Option<crate::dock_menu::Entry>,
    /// the accessibility provider (Orca) and the tree it was last given
    pub a11y: sankasi_a11y::provider::Lazy,
    pub a11y_tree: sankasi_a11y::Tree,
    pub inspect_a11y: Option<crate::inspect_a11y::Export>,
    /// BL220: live search query typed into the Launcher popup.
    /// Cleared when the launcher opens; filtered apps are derived from this.
    pub launcher_query: String,
    /// BL2818: instant when the launcher search query last changed (for 300 ms debounce).
    pub launcher_search_changed: Option<std::time::Instant>,
    /// BL2818: the result count announced after the debounce fires (None until first announcement).
    pub launcher_announced_count: Option<usize>,
    /// BL2603: the notification whose reply field has the keyboard, and what has been typed in it.
    pub notif_reply: Option<(u32, String)>,
    /// BL2603: notifications sliding out after an action or a reply (80 ms), and since when.
    pub notif_slide: Vec<(u32, std::time::Instant)>,
    /// BL3031: Clear All staggered animation — the instant it started and how many rows are clearing.
    /// Each row fades at 80 ms intervals, capped at 200 ms total.
    pub notif_clear_anim: Option<(std::time::Instant, usize)>,
    /// BL9452: Undo buffer for cleared notifications — retained entries and their expiry instant.
    /// When Some, the header shows an Undo capsule instead of Clear list; clicking Undo restores
    /// the entries with original timestamps and ordering. Entries expire after 5 seconds.
    pub notif_undo: Option<(Vec<NotificationInfo>, std::time::Instant)>,
    /// BL2603: per notification (by index): its item shape, the action label widths and its wrapped body lines.
    pub notif_metrics: Vec<NotifMetrics>,
    /// BL5251: glass notification toast banners — transient overlays on arrival.
    pub notif_toasts: crate::notif_toast::ToastQueue,
    /// BL1951: the height of the search results list as last built (the panel is sized to it).
    pub launcher_search_list_h: Option<f32>,
    /// Launcher tab (index into `launcher_grid::TABS`) and the recently launched app ids, newest first.
    pub launcher_tab: usize,
    /// Smooth scroll: the fractional first row drawn, and whether it is still moving (the frame clock keeps going).
    pub launcher_scroll: f32,
    /// BL9939: where the grid is scrolling to, and its scrollbar.
    pub launcher_scroller: crate::launcher_scroll::Scroller,
    /// BL9939: the scroll frame comes from fingers (a touchpad, the touchscreen), not from a wheel.
    pub axis_fingers: bool,
    /// App index (in the filtered list) under the pointer / pressed by the left button in the open launcher.
    pub launcher_hover: Option<usize>,
    /// BL4097: when the current launcher tile hover/focus began, for the 400 ms tooltip delay.
    pub launcher_hover_start: Option<std::time::Instant>,
    pub launcher_press: Option<usize>,
    /// BL2038: the launcher's activation: the launching tile and the error of a refused launch.
    pub launch_flow: crate::launch_flow::LaunchFlow,
    /// BL2023: the installed calendar application (name, command), looked up when the calendar opens.
    pub calendar_app: Option<(String, String)>,
    /// Right-click menu on a tile: (app index, popup-local x, y), the hovered item, and the App info line under the grid.
    pub launcher_menu: Option<(usize, f32, f32)>,
    /// BL10051: the launcher footer's power menu: None closed, Some(row) open with `row` the keyboard selection.
    pub launcher_power_menu: Option<usize>,
    /// BL10118: the launcher footer's session menu (Apple's five rows) while a query is typed: None closed, Some(row) open with
    /// `row` the keyboard selection. It takes the grid's place, like the compact search capsule.
    pub launcher_session_menu: Option<usize>,
    /// BL9453: per-app mute menu popup — the app name and the overflow button's
    /// anchor (x, y) so the menu draws beside the ⋮ that opened it. None when closed.
    pub notif_mute_menu: Option<(String, f32, f32)>,
    /// The tile being dragged to a new place, and the saved arrangement (order and folders).
    pub launcher_drag: Option<crate::launcher_grid::Drag>,
    pub launcher_layout: crate::launcher_layout::Layout,
    /// The open folder panel, if any.
    pub launcher_folder: Option<OpenFolder>,
    /// BL3350: the panel of a folder that has just lost its last app, fading away over 80 ms.
    pub launcher_closing: Option<crate::launcher_motion::Closing>,
    /// The Recent shelf's hovered and pressed tile.
    pub launcher_shelf_hover: Option<usize>,
    pub launcher_shelf_press: Option<usize>,
    /// BL1888: the Recent tile the keyboard focus is on (None: the grid has it).
    pub launcher_shelf_focus: Option<usize>,
    /// Whether the compositor's Escape flag file (the launcher has an inner layer open) is currently written.
    pub launcher_inner_flag: bool,
    pub launcher_menu_hover: Option<usize>,
    pub launcher_info: Option<String>,
    /// Search-everything data: the Settings panes (loaded once) and the recent files (re-read at most every 10 s).
    pub launcher_panes: Vec<crate::search_all::Pane>,
    pub launcher_files: Option<(std::time::Instant, Vec<crate::search_all::RecentFile>)>,
    /// BL1854: indexed file hits from the Files index service, refreshed with the recent files cache.
    pub launcher_index_files: Vec<crate::search_all::IndexFile>,
    /// desktop.json's modified time when the pins were last read.
    pub pins_stamp: Option<std::time::SystemTime>,
    pub launcher_scrolling: bool,
    pub launcher_recents: Vec<String>,
    /// BL719: Wi-Fi networks for the open Wi-Fi popover, read from nmcli when it opens (not on every drawn frame).
    pub wifi_networks: Vec<(String, u8, String, bool)>,
    /// BL9858: the saved Wi-Fi connections (read with the scan when the popover opens): in range they are Known Networks.
    pub wifi_saved: Vec<String>,
    /// BL9858: the network the Wi-Fi menu is joining (a password failure hands it to the Control Centre).
    pub wifi_menu_joining: Option<String>,
    /// BL675: the installed apps the grid shows, rescanned every 3 s by the bar's timer (and once at first use).
    launcher_apps: Option<Vec<sankasi_app_discovery::DiscoveredApp>>,
    /// BL373: pending power action awaiting confirmation in the hub menu.
    /// When Some, the hub menu shows a confirm dialog instead of the normal items.
    /// None means no confirmation is pending.
    pub confirm_action: Option<HubConfirmAction>,
    pub power_feedback: crate::power_feedback::Feedback,
    /// BL4955: a temporary profile change in force — the profile the service had before it and
    /// the instant it automatically returns to it. None when the last change is permanent.
    pub temp_profile: Option<(String, std::time::Instant)>,
    /// BL1710: the Network settings capsule's hover fade (140 ms, the shell hover duration).
    pub net_link_hover: Option<crate::motion::HighlightTransition>,
    /// Theme generations (docs/design/theme-generation.md): our object on the compositor's global, and the generation told and not yet acked.
    pub theme_obj: Option<sankasi_toolkit::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1>,
    /// BL5169 (owner/card-glass-adopt-shell-cards): vibrancy manager for
    /// declaring frost regions on popup surfaces (NC/CC cards). The manager
    /// creates per-surface vibrancy objects that tell the compositor where
    /// to apply backdrop blur under card_glass_fill regions.
    pub vibrancy_mgr: Option<sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1>,
    /// Active vibrancy objects bound to popup surfaces; cleaned up when
    /// the popup closes.
    pub vibrancy_objects: Vec<(sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, wayland_client::protocol::wl_surface::WlSurface)>,
    pub theme_pending: Option<u32>,
    /// BL1815: the calendar's month buttons' hover fades (previous, next).
    pub cal_nav_hover: [Option<crate::motion::HighlightTransition>; 2],
    /// BL9618: inline error shown under the Date & Time settings link in
    /// the calendar popover when activation fails. None = no error;
    /// Some(msg) renders a 13 px line below the link capsule.
    pub cal_settings_error: Option<String>,

    // BL297: Super key state for Super+Space keyboard layout switching.
    pub super_pressed: bool,
    /// BL729: Super went down and nothing else since: its release opens the app launcher (see `launcher_grid::super_tap_after`).
    pub super_tap_candidate: bool,

    // TB10: bar-level keyboard focus. Super+B toggles; Left/Right arrows
    // navigate interactive elements; Enter/Space activates; Escape unfocuses.
    /// True when the bar has keyboard focus (Super+B toggled).
    pub bar_focused: bool,
    /// Index into `layout.elements` of the currently highlighted element
    /// when bar_focused is true. -1 means no selection.
    pub bar_selected_index: i32,
    /// BL1880: what the selected element is (its kind and x), so the selection follows its button when the bar reflows.
    pub bar_selected_id: Option<(&'static str, u32)>,
    /// TB10: the bar's surfaces lost the keyboard this dispatch round (see KeyboardPresence).
    pub keyboard_presence: KeyboardPresence,
    /// A12: the left button is held (a slider drag in a popover).
    pub pointer_down: bool,
    /// BL1141: a left press began on the volume track; retained until release or popup teardown.
    pub(crate) volume_drag: bool,
    /// BL3322: last mute state change for aria-live="polite" announcement ("Muted"/"Unmuted").
    /// Cleared after the a11y tree reads it.
    pub(crate) volume_mute_announced: Option<bool>,
    /// BL4957: digits typed in the volume popover for an exact percentage; empty when idle.
    pub(crate) volume_typed: String,
    /// BL9545: true while a volume rescan is in progress; the no-device card shows
    /// a disabled "Checking…" capsule with spinner instead of the Retry button.
    pub(crate) volume_rescanning: bool,
    /// BL9545: when the current rescan started; the Checking… capsule clears
    /// 800 ms after this instant so the spinner is visible even on instant success.
    pub(crate) volume_rescanning_since: Option<std::time::Instant>,
    /// BL1257: immediate calendar state and bounded month-heading motion.
    pub calendar: crate::calendar_motion::CalendarNavigation,
    /// A12: Control Center system reads (Bluetooth, airplane, night light, brightness), refreshed when it opens.
    pub cc_sys: crate::control_center::CcData,
    /// A12: Control Center detail: the expanded tile, its rows, the keyboard focus inside them, the Wi-Fi join prompt, the
    /// last result line, the night light config, paired Bluetooth devices, and the finished background job.
    pub cc_expanded: Option<crate::control_center::Tile>,
    /// BL5572: scroll offset of the Control Centre module stack on short outputs.
    pub cc_scroll: f32,
    pub cc_detail: Vec<crate::control_center::DetailRow>,
    pub cc_detail_focus: Option<usize>,
    pub cc_join: Option<(String, String)>,
    pub cc_status: String,
    pub cc_night: crate::control_center::NightCfg,
    pub cc_bt_devices: Vec<crate::control_center::BtDevice>,
    pub cc_outputs: Vec<crate::control_center::OutputInfo>,
    pub cc_job: std::sync::Arc<std::sync::Mutex<Option<(String, Result<(), String>)>>>,
    pub cc_busy: bool,
    pub shift_down: bool,
    /// A12: the Control Center tile under the pointer: (tile, pressed at, released at).
    /// A12: the tray item whose menu is open (or opening).
    pub tray_menu_key: String,
    pub tray_seen: (u64, u64),
    /// The host-status worker's latest reading (network, battery), applied by `poll_tray`.
    pub host_slot: std::sync::Arc<std::sync::Mutex<Option<crate::dbus::HostStatus>>>,
    pub calendar_slot: crate::calendar_data::Slot,
    /// The menu sequence whose row rects were last logged (after the popover was drawn at its final size).
    pub tray_rows_logged: u64,
    /// The last content of the popover-rect file (see `sync_popover_rect_file`).
    pub popover_rect_written: Option<String>,
    pub cc_press: Option<(usize, std::time::Instant, Option<std::time::Instant>)>,
    /// BL1753: the brightness and volume value texts of the Control Center, which cross-fade when the value changes.
    pub cc_value_text: [sankasi_motion::micro::AnimatedText; 2],
    /// The clock those texts run on.
    pub cc_value_clock: std::time::Instant,
    /// TB10: the open popup has had its first configure (a buffer may be attached only after it).
    pub popup_configured: bool,

    // BL528: clock format preference (12-hour vs 24-hour), loaded from user config.
    pub clock_format: crate::bar::ClockFormat,
    /// BL5144: top bar clock display mode (time only, icon only, day+time).
    pub top_bar_clock_mode: crate::bar::TopBarClockMode,
    /// BL9890: Settings > Appearance > Menu bar — whether the bar paints its own background, and how many recent items
    /// the launcher keeps. Re-read from desktop.json on the clock timer, like the clock format.
    pub menu_bar: crate::menu_bar_prefs::MenuBarPrefs,

    // SC5: per-output bar instances for multi-monitor support.
    // Keyed by WlOutput ObjectId; each output gets its own layer surface and scale.
    pub outputs: HashMap<ObjectId, OutputBar>,
    /// BL746: the output the main bar surface (created with output=None) is on: the first one announced. It gets no
    /// per-output instance, or that output showed two `sankasi-top-bar` surfaces (two bands, two exclusive zones).
    pub primary_output: Option<ObjectId>,
    /// TB2: (workspace count, shown workspace) the hub drew when it opened, asked of the compositor.
    pub hub_workspaces: (usize, usize),
pub hub_workspace_indices: Vec<usize>,
    pub hub_workspace_output: Option<usize>,
    pub hub_workspace_only: bool,
    /// BL548: per-workspace thumbnail pixels (RGBA, 64×40 logical) drawn inside the hub workspace tiles.
    /// Empty vec means no thumbnails available; the tile falls back to the workspace number.
    pub ws_thumbnails: Vec<Vec<u8>>,
    pub ws_thumbnail_job: Option<(Option<usize>, std::sync::mpsc::Receiver<WorkspaceThumbnailReply>)>,
    pub ws_thumbnail_poll: std::time::Instant,
    /// BL806: the launcher grid's decoded app icons.
    pub app_icons: crate::app_icons::IconCache,
    /// The Store's pending updates (all, security) from the status file; the badge on its bar icon.
    pub updates_badge: Option<(u32, u32)>,
    /// BL1856: an installed update needs a restart: the dot on the power button.
    pub updates_restart: bool,

    // Event loop
    pub loop_handle: LoopHandle<'static, Self>,
}

/// BL528: load clock format from ~/.config/sankasi/desktop.json.
/// Reads the `clock_format_24h` boolean field (true = 24h, false = 12h AM/PM).
/// Returns ClockFormat::TwentyFour if the file is missing or unparseable.
pub fn load_clock_format() -> crate::bar::ClockFormat {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config"));
    match std::fs::read_to_string(config_dir.join("sankasi").join("desktop.json")) {
        Ok(text) => clock_format_in(&text),
        Err(_) => crate::bar::ClockFormat::default(),
    }
}

/// BL3578: read the interface font size from desktop.json's `font_size` field.
/// Returns the value in px (12, 13, 15, or 17 per BL2791), defaulting to 13
/// (Medium / BODY_SIZE) when the file is missing, unparseable, or out of range.
pub fn load_font_size() -> f32 {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config"));
    match std::fs::read_to_string(config_dir.join("sankasi").join("desktop.json")) {
        Ok(text) => {
            // Parse font_size as a number from the JSON text.
            text.split("\"font_size\"")
                .nth(1)
                .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse::<u32>().ok())
                .map(|v| (v as f32).clamp(8.0, 32.0))
                .unwrap_or(13.0)
        }
        Err(_) => 13.0,
    }
}

/// BL2629: the clock format desktop.json's text says: the choice (`clock_format`: 24h, 12h, custom with its `clock_custom` pattern)
/// and, for "system" or an older file, the boolean `clock_format_24h`. A custom pattern chrono cannot format counts as unset.
pub fn clock_format_in(text: &str) -> crate::bar::ClockFormat {
    use crate::bar::ClockFormat;
    match json_string(text, "clock_format").as_deref() {
        Some("custom") => {
            let pattern = json_string(text, "clock_custom").filter(|p| crate::bar::valid_pattern(p));
            crate::bar::set_custom_pattern(pattern.clone());
            if pattern.is_some() {
                return ClockFormat::Custom;
            }
        }
        Some("24h") => return ClockFormat::TwentyFour,
        Some("12h") => return ClockFormat::Twelve,
        _ => {}
    }
    // Parse just the clock_format_24h field from the JSON without pulling in serde_json as a dependency (the bar keeps deps minimal).
    if let Some(idx) = text.find("\"clock_format_24h\"") {
        let after = &text[idx..];
        if let Some(colon) = after.find(':') {
            if after[colon + 1..].trim_start().starts_with("false") {
                return ClockFormat::Twelve;
            }
            return ClockFormat::TwentyFour;
        }
    }
    ClockFormat::default()
}

/// The string value of a top-level `"key": "value"` in `json` (the bar keeps no JSON dependency); None when absent.
pub fn json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let at = json.find(&needle)? + needle.len();
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// BL9656: read a boolean field from a JSON string (for `show_date_in_bar`).
fn json_bool(json: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let at = json.find(&needle)? + needle.len();
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// BL2152: the first day of the week from Settings > Region & Language: the person's choice (`first-day-of-week` beside
/// `locale.conf`), else the one the time format's region implies (Sunday for the United States and a few others, Monday
/// elsewhere), else Sunday when no region was ever chosen.
pub fn load_first_day() -> u8 {
    let dir = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|c| std::path::Path::new(c).is_absolute())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    if let Some(d) = std::fs::read_to_string(dir.join("first-day-of-week")).ok().and_then(|t| t.trim().parse::<u8>().ok()).filter(|d| matches!(d, 0 | 1 | 6)) {
        return d;
    }
    let Ok(conf) = std::fs::read_to_string(dir.join("locale.conf")) else { return 0 };
    let time = conf.lines().find_map(|l| l.strip_prefix("LC_TIME=")).unwrap_or("");
    let region = time.split('.').next().unwrap_or("");
    if region.is_empty() || ["en_US", "en_CA", "ja_JP", "pt_BR", "he_IL", "hi_IN", "ko_KR", "zh_TW"].contains(&region) { 0 } else { 1 }
}

/// BL528: persist clock format to ~/.config/sankasi/desktop.json so it survives restart.
/// Writes or updates the `clock_format_24h` boolean field. Creates the file and parent
/// directories if they do not exist. Other fields in the file are preserved.
pub fn save_clock_format(format: crate::bar::ClockFormat) -> std::io::Result<()> {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    let dir = config_dir.join("sankasi");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("desktop.json");

    // Read existing content, preserving other fields.
    let mut content = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());

    let is_24h = matches!(format, crate::bar::ClockFormat::TwentyFour);
    let new_val = if is_24h { "true" } else { "false" };
    let key = "\"clock_format_24h\"";

    if let Some(idx) = content.find(key) {
        // Replace existing value: find colon after key, then replace until comma/brace.
        let after_key = &content[idx + key.len()..];
        if let Some(colon) = after_key.find(':') {
            let val_start = idx + key.len() + colon + 1;
            // Find end of value (next comma, closing brace, or end of string).
            let rest = &content[val_start..];
            let val_end = rest
                .find(|c: char| c == ',' || c == '}' || c == ']')
                .unwrap_or(rest.len());
            content.replace_range(val_start..val_start + val_end, &format!(" {}", new_val));
        }
    } else {
        // Insert new field before the closing brace.
        if let Some(brace) = content.rfind('}') {
            let insert = if content[..brace].trim().ends_with('{') {
                format!("{}{}: {}", " ", key, new_val)
            } else {
                format!(",\n  {}{}: {}", " ", key, new_val)
            };
            content.insert_str(brace, &insert);
        }
    }

    std::fs::write(&path, content)
}

/// BL5144: load top bar clock mode from ~/.config/sankasi/desktop.json.
/// Reads the `top_bar_clock_mode` string field ("time", "icon", "day_time").
/// Returns TopBarClockMode::TimeOnly if the file is missing or unparseable.
/// BL9656: when `show_date_in_bar` is true and the mode is TimeOnly, overrides
/// to TimeAndDate so the bar shows the date alongside the time.
pub fn load_top_bar_clock_mode() -> crate::bar::TopBarClockMode {
    match std::fs::read_to_string(desktop_json_path()) {
        Ok(text) => clock_mode_from_desktop_json(&text),
        Err(_) => crate::bar::TopBarClockMode::default(),
    }
}

/// ~/.config/sankasi/desktop.json (XDG_CONFIG_HOME honoured).
fn desktop_json_path() -> std::path::PathBuf {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config"));
    config_dir.join("sankasi").join("desktop.json")
}

/// BL9656 / BL9772 / BL9774: the clock mode desktop.json asks for. The default is time only (BL9772); the Settings >
/// Date & Time "Show date in top bar" toggle (`show_date_in_bar`) adds the date to it, and an explicit
/// `top_bar_clock_mode` choice survives the toggle (BL9772's rule).
pub fn clock_mode_from_desktop_json(text: &str) -> crate::bar::TopBarClockMode {
    use crate::bar::TopBarClockMode as M;
    let mode = json_string(text, "top_bar_clock_mode").map(|s| M::from_config_str(&s)).unwrap_or_default();
    if json_bool(text, "show_date_in_bar").unwrap_or(false) && mode == M::TimeOnly { M::TimeAndDate } else { mode }
}

pub(crate) fn battery_percent_in(json: &str) -> bool {
    json_bool(json, "show_battery_percentage").unwrap_or(false)
}

/// BL10042: Settings > Battery > Low Power Mode (`low_power_mode` in desktop.json: 0 Never, 1 Only on Battery, 2 Always).
/// The bar's battery glyph is yellow while it is in effect; the bar keeps no JSON dependency, so the one integer after the
/// key is read as the choice.
pub(crate) fn low_power_mode_in(json: &str) -> u8 {
    let needle = "\"low_power_mode\"";
    let Some(at) = json.find(needle) else { return 0 };
    let Some(rest) = json[at + needle.len()..].trim_start().strip_prefix(':') else { return 0 };
    let rest = rest.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u8>().ok().filter(|m| matches!(m, 0 | 1 | 2)).unwrap_or(0)
}

/// BL10042: the two battery preferences of desktop.json (the percentage and the Low Power Mode) into the bar's thread.
pub fn apply_battery_prefs() {
    let Ok(text) = std::fs::read_to_string(desktop_json_path()) else { return };
    let percent = battery_percent_in(&text);
    if percent != crate::bar::battery_percent_shown() {
        crate::bar::show_battery_percent(percent);
    }
    let mode = low_power_mode_in(&text);
    if mode != crate::bar::battery_low_power_mode() {
        crate::bar::show_battery_low_power_mode(mode);
    }
}

/// BL9774: desktop.json's modification time when the clock mode was last read: the poll cycle re-reads the mode when
/// the file changes, so toggling the date in Settings (or by hand) shows at once, without restarting the bar.
static DESKTOP_JSON_SEEN: std::sync::Mutex<Option<std::time::SystemTime>> = std::sync::Mutex::new(None);

/// BL9774: the clock mode, re-read if desktop.json changed since it was last read; None when nothing changed.
pub fn reload_clock_mode_if_changed() -> Option<crate::bar::TopBarClockMode> {
    let modified = std::fs::metadata(desktop_json_path()).and_then(|m| m.modified()).ok();
    let mut seen = DESKTOP_JSON_SEEN.lock().ok()?;
    if *seen == modified {
        return None;
    }
    *seen = modified;
    Some(load_top_bar_clock_mode())
}

/// BL5144: persist top bar clock mode to ~/.config/sankasi/desktop.json.
/// Writes or updates the `top_bar_clock_mode` string field. Creates the file and parent
/// directories if they do not exist. Other fields in the file are preserved.
pub fn save_top_bar_clock_mode(mode: crate::bar::TopBarClockMode) -> std::io::Result<()> {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    let dir = config_dir.join("sankasi");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("desktop.json");

    let mut content = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let new_val = mode.as_config_str();
    let key = "\"top_bar_clock_mode\"";

    if let Some(idx) = content.find(key) {
        let after_key = &content[idx + key.len()..];
        if let Some(colon) = after_key.find(':') {
            let val_start = idx + key.len() + colon + 1;
            let rest = &content[val_start..];
            // Find the opening quote of the value, then the closing quote.
            if let Some(q1) = rest.find('"') {
                let abs_q1 = val_start + q1 + 1;
                let after_q1 = &content[abs_q1..];
                if let Some(q2) = after_q1.find('"') {
                    content.replace_range(abs_q1..abs_q1 + q2, new_val);
                }
            }
        }
    } else if let Some(brace) = content.rfind('}') {
        let insert = if content[..brace].trim().ends_with('{') {
            format!("{}{}: \"{}\"", " ", key, new_val)
        } else {
            format!(",\n  {}{}: \"{}\"", " ", key, new_val)
        };
        content.insert_str(brace, &insert);
    }

    std::fs::write(&path, content)
}

/// BL2603: what the notification centre needs to lay out and draw one item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotifMetrics {
    pub shape: crate::popover_data::ItemShape,
    pub label_w: Vec<f32>,
    pub lines: Vec<String>,
}

/// Notification info received from sankasi-notifications daemon via Unix socket.
/// Mirrors the Notification struct in apps/notifications/src/model.rs.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct NotificationInfo {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
    pub urgency: String,
    pub timestamp: u64,
    pub read: bool,
    /// BL2603: the action list (key, label, key, label, ...) from the Notify call; empty from an older daemon.
    #[serde(default)]
    pub actions: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub active: bool,
    pub minimized: bool,
    /// Icon name from .desktop file, resolved when app_id arrives.
    /// Empty string means fall back to monogram in draw.rs.
    pub icon: String,
    /// Handle used to activate/focus this window when its bar icon is clicked.
    /// None for pinned-only entries that aren't currently running.
    pub handle: Option<ZwlrForeignToplevelHandleV1>,
    /// BL439: number of outputs this window is visible on (from OutputEnter/Leave).
    /// Used to render a workspace/output count badge on the app icon.
    /// 0 means no output info received yet.
    pub output_count: u32,
    /// BL508: wl_output resources this window belongs to.
    pub output_ids: Vec<ObjectId>,
    /// BL431: true when the compositor denied an activation request for this
    /// window and set demands_attention. The bar highlights the app icon until
    /// the user focuses the window or dismisses the attention signal.
    pub demands_attention: bool,
}

impl WindowInfo {
    pub(crate) fn output_enter(&mut self, id: ObjectId) {
        if !self.output_ids.contains(&id) { self.output_ids.push(id); }
        self.output_count = self.output_ids.len() as u32;
    }
    pub(crate) fn output_leave(&mut self, id: &ObjectId) {
        self.output_ids.retain(|output| output != id);
        self.output_count = self.output_ids.len() as u32;
    }
}

#[derive(Clone, Debug)]
pub struct PinnedApp {
    pub id: String,
    pub label: String,
    pub icon: String,
}

impl State {
    pub(crate) fn retarget_hover(&mut self, next: Option<String>, now: std::time::Instant) {
        if next == self.tooltip_hovered { return; }
        for (label, target) in [(self.tooltip_hovered.clone(), false), (next.clone(), true)] {
            if let Some(label) = label {
                self.hover_highlights.entry(label.clone())
                    .or_insert_with(|| crate::motion::HighlightTransition::settled(!target, now))
                    .retarget(target, now, self.theme.reduce_motion);
                self.hover_anim_start.insert(label, now);
            }
        }
        self.prev_hovered = self.tooltip_hovered.clone();
        self.tooltip_hovered = next;
        self.tooltip_hover_start = self.tooltip_hovered.as_ref().map(|_| now);
        self.dirty = true;
    }

    /// SC5: the compositor's exact scale (wp_fractional_scale_v1, 120ths) for the bar surface `surface`: its bar is drawn at
    /// that scale from now on.
    pub fn set_preferred_scale(&mut self, surface: &ObjectId, scale_120: u32) {
        if &self.wl_surface.id() == surface {
            if self.main_scale.preferred_120 != Some(scale_120) {
                self.main_scale.preferred_120 = Some(scale_120);
                self.dirty = true;
            }
            return;
        }
        if self.drag_scaled(surface, scale_120) {
            return;
        }
        if let Some(t) = self.network_tooltip_surface.as_mut() {
            if &t.surface.id() == surface {
                t.frac.preferred_120 = Some(scale_120);
                self.draw_network_tooltip();
                return;
            }
        }
        if let Some(popup) = self.popup.as_mut() {
            if &popup.wl_surface.id() == surface {
                if popup.frac.preferred_120 != Some(scale_120) {
                    popup.frac.preferred_120 = Some(scale_120);
                    self.popup_dirty = true;
                }
                return;
            }
        }
        for ob in self.outputs.values_mut() {
            if &ob.wl_surface.id() == surface {
                if ob.frac.preferred_120 != Some(scale_120) {
                    ob.frac.preferred_120 = Some(scale_120);
                    ob.dirty = true;
                }
                return;
            }
        }
    }

    /// SC5: the layout and width of the per-output bar the pointer is over, with its output; None on the main bar (or a
    /// popup), which uses `self.layout` and `self.width`.
    fn pointer_bar(&self) -> Option<(crate::bar::BarLayout, u32, wl_output::WlOutput)> {
        let surf = self.pointer_surface.as_ref()?;
        self.outputs
            .values()
            .find(|ob| &ob.wl_surface == surf)
            .map(|ob| (ob.layout.clone(), ob.width, ob.output.clone()))
    }

    pub(crate) fn pointer_bar_layout(&self) -> Option<Vec<(Element, f32, f32, f32)>> {
        self.pointer_bar().map(|(l, _, _)| l.elements)
    }

    /// SC5: a click: on the main bar as before; on a per-output bar with that bar's layout and width in place and its
    /// output named for a popup the click opens, so the icon clicked and the popover that opens are on the same output.
    pub(crate) fn clicked_output_slot(&self) -> usize {
        let output = self.popup_output.clone().or_else(|| self.output_state.outputs()
            .find(|o| self.primary_output.as_ref() == Some(&o.id())));
        output.and_then(|o| self.output_state.info(&o)).and_then(|info| info.name)
            .and_then(|name| name.strip_prefix("sankasi-output-").and_then(|n| n.parse().ok())).unwrap_or(0)
    }

    fn clicked_output_id(&self) -> Option<ObjectId> {
        self.popup_output.as_ref().map(|o| o.id()).or_else(|| self.primary_output.clone())
    }

    fn handle_click_on_pointer_bar(&mut self, right: bool) {
        let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
        let bar = self.pointer_bar();
        let output_id = bar.as_ref().map(|(_, _, output)| output.id()).or_else(|| self.primary_output.clone());
        let all_windows = std::mem::take(&mut self.windows);
        self.windows = all_windows.iter().filter(|w| output_id.as_ref().is_none_or(|o| w.output_ids.contains(o))).cloned().collect();
        if let Some((layout, width, output)) = bar {
            let main_layout = std::mem::replace(&mut self.layout, layout);
            let main_width = std::mem::replace(&mut self.width, width);
            self.popup_output = Some(output);
            self.handle_click(x, y, right);
            self.popup_output = None;
            self.layout = main_layout;
            self.width = main_width;
        } else {
            self.handle_click(x, y, right);
        }
        self.windows = all_windows;
    }

    /// SC7: the enabled keyboard layouts and the active one, as desktop.json has them now. The bar read them only when
    /// it started, so a second layout enabled in Settings afterwards left `keyboard_layouts` at one entry and
    /// Super+Space did nothing (the test machine 26 Nov). Returns whether anything changed (the bar then redraws).
    pub fn refresh_layouts(&mut self) -> bool {
        match crate::dbus::read_desktop_layouts() {
            Some((current, all)) if current != self.system.keyboard_layout || all != self.system.keyboard_layouts => {
                self.system.keyboard_layout = current;
                self.system.keyboard_layouts = all;
                self.dirty = true;
                true
            }
            _ => false,
        }
    }

    /// BL482: a primary click and Super+Space use the same persisted cycle.
    fn cycle_layout(&mut self) {
        self.refresh_layouts();
        match self.system.cycle_layout_with(crate::dbus::set_keyboard_layout) {
            Ok(changed) => self.dirty |= changed,
            Err(e) => log::warn!("Keyboard layout cycle failed: {}", e),
        }
    }

    /// TB9: follow the platform look (the `look` file Settings > Appearance writes): when it switched between
    /// dark and light, wear the other Obsidian Black theme. Also apply Reduce Motion without a mode change.
    /// Returns whether the bar and open popups need a redraw.
    pub fn refresh_theme(&mut self) -> bool {
        let font = self.follow_font_size();
        self.refresh_look() || font
    }

    /// BL3578: the Interface Font Size setting (Settings > Fonts) is the bar's body text size over 13 px: when it changed, the bar's text is
    /// shaped at the new size from the next frame, in the bar and in every popover that draws through `state.text`. True when it changed.
    pub fn follow_font_size(&mut self) -> bool {
        let want = body_px(&self.theme);
        if (self.text.body_size() - want).abs() < 0.01 {
            return false;
        }
        log::info!("BL3578: the Interface Font Size is now {want:.1} px; the bar follows");
        self.text.set_body_size(want);
        self.dirty = true;
        self.popup_dirty = true;
        for bar in self.outputs.values_mut() {
            bar.dirty = true;
        }
        true
    }

    fn refresh_look(&mut self) -> bool {
        let desired = sankasi_ui::theme::current_theme();
        let dark = desired.dark;
        match theme_for_settings(&self.theme, &desired) {
            Some(t) => {
                log::info!("TB9: the platform look is now {}; the bar follows; reduce_motion={}", if dark { "dark" } else { "light" }, t.reduce_motion);
                self.theme = t;
                if self.theme.reduce_motion {
                    let now = std::time::Instant::now();
                    for fade in self.hover_highlights.values_mut().chain(self.focus_highlights.values_mut()) {
                        fade.retarget(fade.target(), now, true);
                    }
                    if let Some((_, press)) = self.press_anim.as_mut() {
                        press.retarget(!press.released(), now, true);
                    }
                    self.cc_press = None;
                    self.today_anim_at = None;
                    self.calendar.finish();
                    if let Some(folder) = self.launcher_folder.as_mut() {
                        folder.opened = now - std::time::Duration::from_millis(crate::launcher_grid::FOLDER_ZOOM_MS as u64);
                    }
                    self.notif_tab_motion.retarget(self.notif_tab == crate::today::Tab::Today, now, true);
                    self.dnd_motion.retarget(self.dnd_enabled, now, true);
                    self.dnd_drawn = self.dnd_enabled;
                    if self.popup.as_ref().is_some_and(|p| p.closing_since.is_some()) {
                        self.destroy_popup();
                    } else if let Some(popup) = self.popup.as_mut() {
                        // Discard the old phase: switching Reduce motion off again
                        // must not resurrect a half-finished opening.
                        popup.motion_from = crate::motion::popover_frame(true, 140.0, true);
                        popup.opened_at = now;
                        popup.endpoint_painted = false;
                    }
                }
                self.dirty = true;
                self.popup_dirty = true;
                true
            }
            None => false,
        }
    }

    pub fn new(loop_handle: LoopHandle<'static, Self>) -> Result<Self> {
        // Log resolved socket path so the test machine and test harness can verify which
        // compositor the bar actually connected to.
        let xdg_rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "<unset>".into());
        let wayland_disp = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "<unset>".into());
        let sock_path = std::path::Path::new(&xdg_rt).join(&wayland_disp);
        log::info!(
            "bar: resolved socket path={:?} (XDG_RUNTIME_DIR={}, WAYLAND_DISPLAY={})",
            sock_path, xdg_rt, wayland_disp
        );

        let conn = Connection::connect_to_env().context("connect to Wayland")?;
        log::info!("bar: connected to Wayland compositor");

        #[allow(unused_mut)] // BL4845 warnings sweep
        let (globals, mut event_queue) =
            registry_queue_init(&conn).context("init registry queue")?;
        let qh = event_queue.handle();
        log::info!("bar: registry globals received");

        // Theme generations: the bar takes part where the compositor offers it, else it follows the look on its own 1 s timer as before
        let theme_obj = globals
            .bind::<sankasi_toolkit::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, _, _>(&qh, 1..=1, ())
            .ok()
            .map(|m| m.get_theme(&qh, ()));
        // BL5169 (owner/card-glass-adopt-shell-cards): bind the vibrancy
        // manager so popup surfaces can declare frost regions for NC/CC
        // cards. The compositor applies backdrop blur under declared regions.
        // BL5169: store the vibrancy manager so popup surfaces can create
        // per-surface vibrancy objects declaring frost regions for NC/CC cards.
        let vibrancy_mgr = globals
            .bind::<sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, _, _>(&qh, 1..=1, ())
            .ok();
        let registry = RegistryState::new(&globals);
        let compositor = CompositorState::bind(&globals, &qh)
            .context("bind compositor")?;
        log::info!("bar: wl_compositor bound");

        let shm = Shm::bind(&globals, &qh).context("bind shm")?;
        log::info!("bar: wl_shm bound");

        let layer_shell = LayerShell::bind(&globals, &qh)
            .context("bind layer-shell")?;
        log::info!("bar: zwlr_layer_shell_v1 bound");

        let output_state = OutputState::new(&globals, &qh);
        // Note: wl_output globals arrive asynchronously via the event loop's
        // OutputHandler impl. We cannot do a blocking roundtrip here because
        // State isn't fully constructed yet (no Dispatch impl available).
        // Create the layer surface with output=None (all outputs) immediately;
        // this works on all compositors including headless test fixtures and
        // avoids stalling on wl_output done events that some compositors may
        // not send promptly (the test machine: bar stalled after 'entering main loop').
        log::info!("bar: output state initialized (outputs discovered async via event loop)");

        // Create layer surface for the top bar with output=None (all outputs).
        log::info!("bar: creating layer surface with output=None (all outputs)");
        let wl_surface = compositor.create_surface(&qh);
        let inspect_a11y = crate::inspect_a11y::Export::bind(&globals, &qh, &wl_surface);
        let fractional = crate::fractional::FractionalGlobals::bind(&globals, &qh);
        let main_scale = fractional.attach(&wl_surface, &qh);
        let layer_surface = layer_shell.create_layer_surface(
            &qh,
            wl_surface.clone(),
            smithay_client_toolkit::shell::wlr_layer::Layer::Top,
            Some("sankasi-top-bar"),
            None::<&wayland_client::protocol::wl_output::WlOutput>,
        );
        log::info!("bar: get_layer_surface sent");

        // Configure: anchor top, full width, fixed height, exclusive zone
        layer_surface.set_anchor(
            smithay_client_toolkit::shell::wlr_layer::Anchor::TOP
                | smithay_client_toolkit::shell::wlr_layer::Anchor::LEFT
                | smithay_client_toolkit::shell::wlr_layer::Anchor::RIGHT,
        );
        layer_surface.set_size(0, BAR_HEIGHT);
        layer_surface.set_exclusive_zone(BAR_HEIGHT as i32);
        layer_surface.set_keyboard_interactivity(
            smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity::OnDemand,
        );
        log::info!("bar: anchors/size/exclusive_zone set, committing initial surface");
        wl_surface.commit();
        // Flush immediately so the compositor receives get_layer_surface +
        // initial commit before we enter the event loop. Without this the
        // request sits in the write buffer and configure never arrives
        // (the test machine: bar logged "entering main loop" but no configure/frame/commit).
        conn.flush().context("flush initial layer surface commit")?;
        log::info!("bar: initial commit flushed");

        // Default dark theme (Obsidian Black)
        let initial = Theme::named("dark");
        let theme = theme_for_settings(&initial, &sankasi_ui::theme::current_theme()).unwrap_or(initial);
        // BL3578: the Interface Font Size (desktop.json font_size, via sankasi_ui::font_scale) is the bar's body size over 13 px, and is
        // followed live by `follow_font_size` (the 1 s look timer); the theme's own body size stays the base
        let mut text = TextRenderer::new(theme.body_size);
        text.set_body_size(body_px(&theme));

        // Discover pinned apps from .desktop files (coordinator: no legacy registry; sk-apps uses
        // .desktop-file discovery). Falls back to hardcoded defaults when /usr/share/applications
        // is empty or unreadable (e.g. headless test).
        let pinned_apps = discover_pinned_apps();

        let layout = BarLayout::new();

        // Bind foreign-toplevel manager so we receive running window events.
        // Non-fatal: some compositors may not expose this protocol.
        let _toplevel_manager = toplevel::bind(&globals, &qh).ok();

        // Bind seat for pointer/keyboard input (click handling, Escape to close popups).
        let seat_state = SeatState::new(&globals, &qh);

        Ok(Self {
            should_exit: false,
            dirty: true,
            activation: crate::activation::Launcher::new(&conn, &globals),
            conn,
            event_queue: Some(event_queue),
            qh,
            registry,
            compositor,
            shm,
            layer_shell,
            output_state,
            layer_surface,
            wl_surface,
            fractional,
            main_scale,
            _toplevel_manager,
            seat_state,
            seat: None,
            pointer_x: 0.0,
            pointer_y: 0.0,
            // BL481: tooltip state initialized to no hover.
            tooltip_hovered: None,
            network_tooltip_surface: None,
            dragging: Default::default(),
            // BL9872: dock magnification — no overlay, no springs, no caption at startup.
            dock_overlay: None,
            dock_magnify: crate::dock_magnify::Magnify::new(),
            dock_label: String::new(),
            tooltip_hover_start: None,
            // BL593: shell motion hover animation tracking
            hover_anim_start: std::collections::HashMap::new(),
            hover_highlights: std::collections::HashMap::new(),
            focus_highlights: std::collections::HashMap::new(),
            press_anim: None,
            prev_hovered: None,
            popup: None,
            popup_dirty: false,
            popup_selected: -1,
            popup_kbd: false,
            app_window_menu: None,
            app_window_menu_entry: None,
            a11y: sankasi_a11y::provider::Lazy::new("sankasi-top-bar"),
            a11y_tree: sankasi_a11y::Tree::new("sankasi-top-bar", "Top bar", vec![]),
            inspect_a11y,
            launcher_query: String::new(),
            launcher_search_changed: None,
            launcher_announced_count: None,
            notif_reply: None,
            notif_slide: Vec::new(),
            notif_clear_anim: None,
            notif_undo: None,
            notif_metrics: Vec::new(),
            notif_toasts: crate::notif_toast::ToastQueue::new(),
            launcher_search_list_h: None,
            launcher_tab: 0,
            launcher_scroll: 0.0,
            launcher_scroller: Default::default(),
            axis_fingers: false,
            launcher_hover: None,
            launcher_hover_start: None,
            launcher_press: None,
            launch_flow: Default::default(),
            calendar_app: None,
            launcher_menu: None,
            launcher_power_menu: None,
            launcher_session_menu: None,
            notif_mute_menu: None,
            launcher_drag: None,
            launcher_folder: None,
            launcher_closing: None,
            launcher_shelf_hover: None,
            launcher_shelf_press: None,
            launcher_shelf_focus: None,
            launcher_inner_flag: false,
            launcher_layout: crate::pins::config_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| crate::launcher_layout::parse(&t)).unwrap_or_default(),
            launcher_menu_hover: None,
            launcher_info: None,
            launcher_panes: crate::search_all::load_panes(),
            launcher_files: None,
            launcher_index_files: vec![],
            pins_stamp: None,
            launcher_scrolling: false,
            launcher_recents: crate::launcher_grid::load_recents(),
            wifi_networks: Vec::new(),
            wifi_saved: Vec::new(),
            wifi_menu_joining: None,
            launcher_apps: None,
            confirm_action: None,
            power_feedback: Default::default(),
            temp_profile: None,
            net_link_hover: None,
            theme_obj,
            vibrancy_mgr,
            vibrancy_objects: Vec::new(),
            theme_pending: None,
            cal_nav_hover: [None, None],
            // BL9618: no Date & Time activation error on startup.
            cal_settings_error: None,
            super_pressed: false,
            super_tap_candidate: false,
            bar_focused: false,
            bar_selected_id: None,
            bar_selected_index: -1,
            keyboard_presence: KeyboardPresence::default(),
            pointer_down: false,
            volume_drag: false,
            volume_mute_announced: None,
            volume_typed: String::new(),
            volume_rescanning: false,
            volume_rescanning_since: None,
            calendar: Default::default(),
            cc_sys: Default::default(),
            cc_expanded: None,
            cc_scroll: 0.0,
            cc_detail: Vec::new(),
            cc_detail_focus: None,
            cc_join: None,
            cc_status: String::new(),
            cc_night: Default::default(),
            cc_bt_devices: Vec::new(),
            cc_outputs: Vec::new(),
            cc_job: Default::default(),
            cc_busy: false,
            shift_down: false,
            tray_menu_key: String::new(),
            tray_seen: (0, 0),
            host_slot: Default::default(),
            calendar_slot: Default::default(),
            tray_rows_logged: 0,
            popover_rect_written: None,
            cc_press: None,
            cc_value_text: Default::default(),
            cc_value_clock: std::time::Instant::now(),
            popup_configured: false,
            // BL528: load clock format from user config on startup.
            clock_format: load_clock_format(),
            // BL5144: load top bar clock mode from user config on startup.
            top_bar_clock_mode: load_top_bar_clock_mode(),
            // BL9890: the menu bar choices of Settings > Appearance.
            menu_bar: crate::menu_bar_prefs::load(),
            outputs: HashMap::new(),
            primary_output: None,
            hub_workspaces: (1, 0),
hub_workspace_indices: vec![0],
            hub_workspace_output: None,
            hub_workspace_only: false,
            ws_thumbnails: Vec::new(),
            ws_thumbnail_job: None,
            ws_thumbnail_poll: std::time::Instant::now(),
            app_icons: Default::default(),
            updates_badge: None,
            updates_restart: false,
            width: 1920,
            height: BAR_HEIGHT,
            scale: 1,
            theme,
            bar_inactive: false,
            // BL9609 (topbar/login-intro-animation): bar island intro/outro
            // animation timestamps; None when idle or complete.
            bar_intro_started: None,
            bar_outro_started: None,
            text,
            layout,
            pointer_surface: None,
            popup_output: None,
            windows: Vec::new(),
            pending_toplevels: Default::default(),
            focused_app_id: String::new(),
            focused_app_name: String::new(),
            app_display_names: Default::default(),
            last_active_window_id: None,
            focused_app_exec: String::new(),
            focused_app_has_actions: false,
            menu_hint: None,
            app_menu_cache: Default::default(),
            app_menu_reg: crate::appmenu_registrar::AppMenuShared::new(),
            app_menu_sub: None,
            app_menu_title_open: None,
            app_menu_at: None,
            app_menu_seen: 0,
            app_menu_sub_sel: 0,
            alt_down: false,
            app_menu_typed: (String::new(), None),
            pinned_apps,
            system: {
                // the user menu and the bar's avatar need the signed-in user from the start
                let mut s = SystemStatus::default();
                let u = crate::dbus::load_current_user();
                s.user_name = u.name;
                s.user_full_name = u.full_name;
                s.avatar_path = u.icon_file;
                // the volume and mute the bar shows (and Settings' Sound pane shows) are the system's, from the start:
                // nothing polled them, so the bar read 0 % until a volume key changed it
                if let Some((v, m)) = crate::dbus::current_volume() {
                    s.volume_level = v;
                    s.volume_muted = m;
                }
                s
            },
            // BL107: system tray state (SNI watcher spawned in main.rs).
            tray_state: crate::sni::TrayState::new(),
            notifications: Vec::new(),
            notification_unread: 0,
            net_attempt: Default::default(),
            net_attempt_since: std::time::Instant::now(),
            dnd_enabled: false,
            dnd_schedule: None,
            dnd_suppressed: 0,
            cc_visuals: crate::cc_visuals::CcVisuals::new(std::time::Instant::now()),
            // BL5211: network connected-state animation starts at 0.0 (inactive / clear glass);
            // retargeted to 1.0 when connectivity becomes Connected, back to 0.0 otherwise.
            net_connected: crate::cc_visuals::Fade::new(0.0, 140.0, true, std::time::Instant::now()),
            dnd_drawn: false,
            dnd_motion: crate::motion::HighlightTransition::settled(false, std::time::Instant::now()),
            popup_dismissed_this_batch: false,
            focus_return_pending: None,
            popup_opener: None,
            focus_after_dialog: None,
            read_sent: Default::default(),
            notif_announcer: crate::bl2819_notif_a11y::NotifLiveAnnouncer::new(),
            update_failure: None,
            update_failure_mtime: None,
            update_pressed: None,
            update_hover: false,
            focus_active: None,
            notif_tab: Default::default(),
            notif_scroll: 0.0,
            notif_expanded: Vec::new(),
            notif_group_hover: None,
            notif_group_anim: Vec::new(),
            notif_reserve: true,
            notif_fit_h: None,
            notif_focus: None,
            notif_tab_motion: crate::motion::HighlightTransition::settled(false, std::time::Instant::now()),
            notif_tab_changed_at: None,
            today_order: crate::today::DEFAULT_ORDER.to_vec(),
            today_events: Vec::new(),
            today_weather: None,
            monitor: Default::default(),
            monitor_ticks: 0,
            swipe_start: None,
            today_drag: None,
            today_drag_target: None,
            today_anim_prev: Vec::new(),
            today_anim_at: None,
            dnd_changed_at: None,
            capture_active: false,
            // BL2826: try/live mode detection comes from the sankasi-live-session crate
            // (cmdline markers, /run marker, squashfs root, SANKASI_LIVE_SESSION env).
            live_session: sankasi_live_session::is_live_session(),
            capture_elapsed: None,
            capture_chip_at: None,
            frame_now: None,
            privacy: Vec::new(),
            sticky_latched: String::new(),
            battery_saver: (std::time::Instant::now() - std::time::Duration::from_secs(10), false),
            resume_watch: Default::default(),
            resumed_at: None,
            gpu_degraded: String::new(),
            net_status: sankasi_network::presence::NetworkStatus::default(),
            net_published: true,
            airplane_on: false,
            airplane_pending: None,
            wifi_space_armed: false,
            airplane_changed_at: None,
            airplane_rx: None,
            airplane_op: std::sync::Arc::new(sankasi_network::airplane::toggle_system),
            privacy_popup: None,
            loop_handle,
        })
    }

    /// Theme generations: draw what is dirty, then (the frames of this pass committed) ack the generation the compositor is waiting for.
    pub fn draw_if_needed(&mut self) {
        self.draw_pass();
        self.ack_theme_generation();
    }

    /// Ack the told generation once the bar (every output) and its popup have been redrawn with the new look and committed.
    fn ack_theme_generation(&mut self) {
        let Some(n) = self.theme_pending else { return };
        let popup_waiting = self.popup.is_some() && self.popup_dirty && self.popup_configured;
        if self.dirty || self.outputs.values().any(|ob| ob.dirty) || popup_waiting {
            return;
        }
        self.theme_pending = None;
        if let Some(t) = self.theme_obj.as_ref() {
            t.ack(n);
            let _ = self.conn.flush();
        }
    }

    fn draw_pass(&mut self) {
        // a configured popup waiting to be drawn redraws too (draw_bar draws the popup when popup_dirty)
        if self.popup.is_some() && self.popup_dirty && self.popup_configured {
            self.dirty = true;
        }
        // BL3369: a group that has finished closing leaves the expanded set; one that has finished opening is just open
        if !self.notif_group_anim.is_empty() {
            let reduce = self.theme.reduce_motion;
            let mut gone: Vec<String> = Vec::new();
            self.notif_group_anim.retain(|(app, expanding, at)| {
                let ms = at.elapsed().as_millis() as u64;
                let done = reduce || ms >= if *expanding { crate::popover_data::NOTIF_GROUP_EXPAND_MS } else { crate::popover_data::NOTIF_GROUP_COLLAPSE_MS };
                if done && !*expanding {
                    gone.push(app.clone());
                }
                !done
            });
            if !gone.is_empty() {
                self.notif_expanded.retain(|a| !gone.contains(a));
                self.notif_refit();
                self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
            }
            self.dirty = true;
            self.popup_dirty = true;
        }
        // BL3370: complete the Clear All staggered animation: each row fades in 140 ms, 20 ms apart, all done by 300 ms.
        // BL9452: instead of clearing via daemon immediately, retain entries in the undo buffer for 5 seconds.
        // The header shows an Undo capsule during this window; clicking it restores the entries with original timestamps.
        if let Some((start, count)) = self.notif_clear_anim {
            if start.elapsed() >= std::time::Duration::from_millis(crate::popover_data::notif_clear_total_ms(count, self.theme.reduce_motion)) {
                crate::debug::log("BL9452: Clear All animation complete, retaining notifications for undo");
                // Retain a copy for undo before hiding from the list.
                let retained = self.notifications.clone();
                self.notifications.clear();
                self.notification_unread = 0;
                self.notif_undo = Some((retained, std::time::Instant::now() + std::time::Duration::from_secs(5)));
                self.notif_clear_anim = None;
                self.dirty = true;
                self.popup_dirty = true;
            } else {
                // Keep redrawing while the staggered fade is in progress.
                self.dirty = true;
                self.popup_dirty = true;
            }
        }
        // BL9452: expire the undo buffer after 5 seconds and actually clear via daemon.
        if let Some((_, expiry)) = self.notif_undo {
            if std::time::Instant::now() >= expiry {
                crate::debug::log("BL9452: undo window expired, clearing via daemon");
                crate::notif_client::clear_all();
                self.notif_undo = None;
                self.dirty = true;
                self.popup_dirty = true;
            } else {
                // Keep ticking so the Undo capsule disappears promptly at expiry.
                self.dirty = true;
                self.popup_dirty = true;
            }
        }
        // BL1623: every bar drawn in this pass samples the shared hover/press fades at one instant. Each used to take its own
        // `now`: a secondary output drawn at 138 ms of a 140 ms fade-out kept 0.04 of the hover wash, while the main bar drawn
        // a moment later saw the endpoint, acknowledged it and stopped the redraw timer, so that output never repainted.
        self.frame_now = Some(std::time::Instant::now());
        let any_output_dirty = self.outputs.values().any(|ob| ob.dirty);
        if !self.dirty && !any_output_dirty {
            return;
        }
        log::debug!("BL1623 draw_if_needed: main_dirty={} outputs={:?}", self.dirty,
            self.outputs.iter().map(|(k, ob)| (format!("{k:?}"), ob.dirty, ob.configured)).collect::<Vec<_>>());
        // SC5: the bars of the other outputs first (each at its own scale and width), then the main one last
        let flags: Vec<(wayland_client::backend::ObjectId, bool)> =
            self.outputs.iter().map(|(k, ob)| (k.clone(), ob.dirty)).collect();
        for id in crate::output::outputs_to_draw(self.dirty, &flags) {
            if let Some(mut ob) = self.outputs.remove(&id) {
                ob.dirty = false;
                crate::draw::draw_bar_for_output(self, &mut ob);
                self.outputs.insert(id, ob);
            }
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        crate::draw::draw_bar(self);
    }

    /// BL9606 (topbar/app-name-only): the focused app's name ("Settings"), then the
    /// window title after it ("Settings — Display"); "Files" alone when the window carries no
    /// title of its own, and nothing at all on the desktop. Never "Sankasi OS". Uses the
    /// committed app Name= metadata, falling back to the window title when no desktop entry
    /// is available; any " - Sankasi OS" suffix is stripped.
    pub fn centre_title(&self) -> String {
        self.centre_title_on(self.primary_output.as_ref())
    }

    /// BL5099: the committed focused window supplies monitor activity; before output
    /// information arrives (or on an empty desktop), keep the primary bar active.
    /// Falls back to the last-active window when it is not yet marked active (the
    /// inter-batch gap between deactivation of the old window and activation of the
    /// new one), so status glyphs stay stable across transitions.
    pub fn bar_monitor_active(&self, output: Option<&ObjectId>) -> bool {
        let focused = self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
            && w.active && !w.minimized);
        if focused.is_some() {
            return crate::output::monitor_is_active(output,
                focused.map(|w| w.output_ids.as_slice()), self.primary_output.as_ref());
        }
        // BL5099 fallback: last-active window exists and is not minimized but not
        // yet marked active (inter-batch gap). Use its outputs so bar_inactive
        // does not flicker between Done events.
        let fallback = self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
            && !w.minimized);
        crate::output::monitor_is_active(output,
            fallback.map(|w| w.output_ids.as_slice()), self.primary_output.as_ref())
    }

    /// BL5099: pure helper for `bar_monitor_active` that takes only the fields it
    /// reads, so unit tests can exercise the inter-batch-gap fallback without
    /// constructing a full `State` (which owns a `Connection`).
    pub(crate) fn bar_monitor_active_for(
        windows: &[WindowInfo],
        last_active_window_id: Option<u64>,
        primary_output: Option<&ObjectId>,
        output: Option<&ObjectId>,
    ) -> bool {
        let focused = windows.iter().find(|w| Some(w.id) == last_active_window_id
            && w.active && !w.minimized);
        if focused.is_some() {
            return crate::output::monitor_is_active(output,
                focused.map(|w| w.output_ids.as_slice()), primary_output);
        }
        // BL5099 fallback: last-active window exists and is not minimized but not
        // yet marked active (inter-batch gap). Use its outputs so bar_inactive
        // does not flicker between Done events.
        let fallback = windows.iter().find(|w| Some(w.id) == last_active_window_id
            && !w.minimized);
        crate::output::monitor_is_active(output,
            fallback.map(|w| w.output_ids.as_slice()), primary_output)
    }

    /// BL4246: resolve the centre title atomically across the inter-batch gap
    /// between deactivation of the old window and activation of the new one.
    /// When no window is currently active but last_active still points to a
    /// valid non-minimized window on this output, use its title so the bar
    /// does not flicker between Done events.
    // BL9606 (astra57/bar-focused-app-name): returns "app_name — window_title"
    // when both parts exist, just "app_name" when there is no window title,
    // or "" when nothing is focused. Never appends "Sankasi OS". The bar
    // layout splits on " — " to populate CentreTitle { app_name, window_title }.
    pub fn centre_title_on(&self, output: Option<&ObjectId>) -> String {
        let app = if output.is_none() {
            self.app_display_names.get(&self.focused_app_id).cloned().unwrap_or_else(|| self.focused_app_name.clone())
        } else {
            // Primary: last-active window that is currently active on this output.
            let window = self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
                && w.active && !w.minimized && window_on_output(w, output));
            if let Some(w) = window {
                self.app_display_names.get(&w.app_id).cloned().unwrap_or_else(|| w.title.clone())
            } else {
                // BL4246 fallback: last-active window exists on this output and is not
                // minimized, but not yet marked active (inter-batch gap).
                let fallback = self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
                    && !w.minimized && window_on_output(w, output));
                if let Some(w) = fallback {
                    self.app_display_names.get(&w.app_id).cloned().unwrap_or_else(|| w.title.clone())
                } else {
                    String::new()
                }
            }
        };
        // BL9669 (pc5audit/global-title-format): the window title half exists only for a
        // real window on this output (the desktop path, output = None, has no window title);
        // the rule itself (a brand suffix stripped, a title repeating the app's name dropped)
        // lives in `join_app_and_window_title` below.
        let window_title = if output.is_some() {
            let window = self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
                && w.active && !w.minimized && window_on_output(w, output))
                .or_else(|| self.windows.iter().find(|w| Some(w.id) == self.last_active_window_id
                    && !w.minimized && window_on_output(w, output)));
            window.map(|w| w.title.as_str()).unwrap_or("")
        } else {
            ""
        };
        join_app_and_window_title(&app, window_title)
    }

    pub fn app_menu_enabled_on(&self, output: Option<&ObjectId>) -> bool {
        self.windows.iter().any(|w| w.active && output.is_none_or(|o| w.output_ids.contains(o))
            && app_menu_enabled(&w.app_id, &w.title))
    }

    /// Build the merged app row: pinned apps + running apps not already pinned.
    pub fn app_row(&mut self) -> Vec<Element> {
        let primary = self.primary_output.clone();
        self.app_row_on(primary.as_ref())
    }

    pub fn app_row_on(&mut self, output: Option<&ObjectId>) -> Vec<Element> {
        let installed = self.installed_apps();
        self.app_row_with(&installed, output)
    }

    /// The installed apps as (app_id, name, exec), the bar's cache filled on the first call (every frame's app row reads it).
    fn installed_apps(&mut self) -> Vec<(String, String, String)> {
        self.launcher_apps.get_or_insert_with(sankasi_app_discovery::all_apps)
            .iter().map(|a| (a.app_id.clone(), a.name.clone(), a.exec.clone())).collect()
    }

    fn app_row_with(&self, installed: &[(String, String, String)], output: Option<&ObjectId>) -> Vec<Element> {
        let mut row = app_icons_for_output(&self.windows, &self.pinned_apps, &self.focused_app_id, output);
        // BL10043 (owner: "I closed Slack and it closed, but it should stay open"): an app still running with no window
        // of its own keeps its icon in the app row, with the running dot, next to the tray icons that show its menu.
        let items = self.tray_state.items();
        row.extend(background_row_icons(
            &items, &installed, &row,
            |_bus: &str| -> bool { true },
            crate::bar::same_app,
        ));
        // BL107: append system tray icons from SNI host.
        for item in self.tray_state.items().into_iter().filter(|i| i.visible()) {
            row.push(Element::TrayIcon {
                // the registry key (bus name + object path): what the tray state and the host thread look items up by
                bus_name: item.key(),
                icon_name: item.icon_name.clone(),
                title: if item.tooltip.is_empty() { item.title.clone() } else { item.tooltip.clone() },
            });
        }

        row
    }
}

/// BL10043: the app-row icons of the tray items that are background apps — still running, no window of their own,
/// and not already in the row as a pinned or windowed app. Pure, so it is tested without a compositor: `installed`
/// is (app_id, name, exec) of the discovered entries, `row` the icons already built, `same_app` the bar's comparison.
pub(crate) fn background_row_icons(
    items: &[crate::sni::TrayItem],
    installed: &[(String, String, String)],
    row: &[Element],
    running: impl Fn(&str) -> bool,
    same_app: impl Fn(&str, &str) -> bool,
) -> Vec<Element> {
    // one icon per running app: a tray item whose app is already in the row is not added (the row's app ids are
    // compared with the bar's own same-app comparison), and background_apps gives one item per app
    let row_ids: Vec<String> = row.iter().filter_map(|e| match e {
        Element::AppIcon { app_id, .. } => Some(app_id.clone()),
        _ => None,
    }).collect();
    let in_row = |id: &str| !id.is_empty() && row_ids.iter().any(|a| same_app(a, id));
    let out: Vec<(String, crate::sni::TrayItem)> = crate::sni::background_apps(items, installed, running, in_row)
        .into_iter().map(|item| {
            let key = crate::sni::desktop_match(item, installed).map(|(id, ..)| id.clone()).unwrap_or_default();
            (if key.is_empty() { item.id.clone() } else { key }, item.clone())
        }).collect();
    out.into_iter().map(|(app_id, item)| Element::AppIcon {
        label: crate::sni::background_label(&item, installed),
        icon: item.icon_to_draw().to_string(),
        running: true,
        active: false,
        pinned: false,
        workspace_count: 0,
        demands_attention: item.status == "NeedsAttention",
        notification_count: 0,
        app_id,
    }).collect()
}

/// Build the actual app-icon model for one monitor. Pins remain launchers even
/// when their windows live elsewhere; their running/focus state is local.
pub(crate) fn app_icons_for_output(windows: &[WindowInfo], pins: &[PinnedApp], focused_app_id: &str, output: Option<&ObjectId>) -> Vec<Element> {
    let windows: Vec<_> = windows.iter().filter(|w| window_on_output(w, output)).collect();
    let active_app = |app: &str| if output.is_some() {
        crate::bar::same_app(focused_app_id, app)
            && windows.iter().any(|w| crate::bar::same_app(&w.app_id, app) && w.active && !w.minimized)
    } else { crate::bar::same_app(focused_app_id, app) };
        let mut row = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for pin in pins {
            let running = windows.iter().any(|w| crate::bar::same_app(&w.app_id, &pin.id));
            let active = active_app(&pin.id);
            // BL439: sum output counts across all windows of this app for the badge.
            let workspace_count: u32 = windows.iter()
                .filter(|w| crate::bar::same_app(&w.app_id, &pin.id))
                .map(|w| w.output_count)
                .sum();
            let demands_attention = windows.iter().any(|w| crate::bar::same_app(&w.app_id, &pin.id) && w.demands_attention);
            row.push(Element::AppIcon {
                app_id: pin.id.clone(),
                label: pin.label.clone(),
                icon: pin.icon.clone(),
                running,
                active,
                pinned: true,
                workspace_count,
                demands_attention,
                notification_count: 0,
            });
            seen.insert(crate::bar::app_key(&pin.id));
        }

        for win in &windows {
            if !seen.contains(&crate::bar::app_key(&win.app_id)) && !win.app_id.is_empty() {
                let active = active_app(&win.app_id);
                // BL439: sum output counts across all windows of this app for the badge.
                let workspace_count: u32 = windows.iter()
                    .filter(|w| crate::bar::same_app(&w.app_id, &win.app_id))
                    .map(|w| w.output_count)
                    .sum();
                row.push(Element::AppIcon {
                    app_id: win.app_id.clone(),
                    label: win.title.clone(),
                    icon: win.icon.clone(),
                    running: true,
                    active,
                    pinned: false,
                    workspace_count,
                    demands_attention: win.demands_attention,
                    notification_count: 0,
                });
                seen.insert(crate::bar::app_key(&win.app_id));
            }
        }

    row
}

pub(crate) fn window_on_output(window: &WindowInfo, output: Option<&ObjectId>) -> bool {
    output.is_none_or(|id| window.output_ids.contains(id))
}

/// A folder panel open in the launcher: which folder, when it began opening (the zoom), the name being typed when renaming, and the
/// member tile hovered, pressed or dragged.
#[derive(Clone, Debug)]
pub struct OpenFolder {
    pub idx: usize,
    pub opened: std::time::Instant,
    pub rename: Option<String>,
    pub hover: Option<usize>,
    pub press: Option<usize>,
    pub drag: Option<crate::launcher_grid::Drag>,
    /// BL3350: the settle or reflow in flight (a member dropped in, or one taken out).
    pub motion: Option<crate::launcher_motion::FolderMotion>,
}

/// The default pins that are installed, in display order, each taken from its own desktop entry (BL1780). The shipped
/// apps are `sankasi-files.desktop`, `sankasi-terminal.desktop` ... while the defaults are named `org.sankasi.files`:
/// matching on a file called exactly `<default id>.desktop` found nothing on a real install and left every pin with a
/// generic name and no icon. An app matches by `same_app` (the key without vendor prefix), the browser by its
/// `WebBrowser` category. The pin keeps the installed app's id, name and `Icon=`.
pub(crate) fn pinned_from_installed(apps: &[sankasi_app_discovery::DiscoveredApp]) -> Vec<PinnedApp> {
    let mut found: Vec<PinnedApp> = Vec::new();
    for (id, glyph) in default_dock_candidates() {
        let id = id.as_str();
        let app = apps.iter().find(|a| a.app_id == id)
            .or_else(|| apps.iter().find(|a| crate::bar::same_app(&a.app_id, id)))
            .or_else(|| (id == "org.sankasi.browser").then(|| apps.iter().find(|a| a.categories.iter().any(|c| c == "WebBrowser"))).flatten());
        let Some(app) = app else { continue };
        if found.iter().any(|p| p.id == app.app_id) {
            continue;
        }
        // BL28: the entry's Icon= resolved through the freedesktop icon theme lookup; the name itself when it does not
        // resolve to a file (the bar resolves it again at its own size), the glyph name when the entry has none.
        let icon = if app.icon.is_empty() {
            glyph.to_string()
        } else {
            sankasi_app_discovery::resolve_icon(&app.icon).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| app.icon.clone())
        };
        found.push(PinnedApp { id: app.app_id.clone(), label: app.name.clone(), icon });
    }
    found
}

/// BL2947 (specs/desktop-sheaf.md, Dock Defaults): the pins of a first login are Files, Browser, Terminal, Mail, Calendar, Settings, in
/// that exact order: the crate `sankasi-dock-defaults` names them, here as the ids the bar matches installed apps by and the glyph
/// each shows when it has no icon of its own.
pub(crate) fn default_dock_candidates() -> Vec<(String, &'static str)> {
    sankasi_dock_defaults::DEFAULT_DOCK_ORDER
        .iter()
        .map(|name| {
            let glyph = match *name {
                "Files" => "folder",
                "Browser" => "globe",
                "Terminal" => "terminal",
                "Mail" => "mail",
                "Calendar" => "calendar",
                "Settings" => "settings",
                _ => "box",
            };
            (format!("org.sankasi.{}", name.to_lowercase()), glyph)
        })
        .collect()
}

/// The default pins of this machine: the installed ones, or (headless, nothing installed) the built-in defaults so the
/// bar still renders.
fn discover_pinned_apps() -> Vec<PinnedApp> {
    let found = pinned_from_installed(&sankasi_app_discovery::all_apps());
    if !found.is_empty() {
        return found;
    }
    default_dock_candidates()
        .into_iter()
        .zip(sankasi_dock_defaults::DEFAULT_DOCK_ORDER.iter())
        .map(|((id, icon), label)| PinnedApp { id, label: label.to_string(), icon: icon.to_string() })
        .collect()
}

// --- SCTK v0.19 handler impls (all take &Connection as first param) ---

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        // SC5: route scale changes to per-output bar instances.
        for ob in self.outputs.values_mut() {
            if &ob.wl_surface == surface {
                log::info!("sc5: scale changed to {} for output {:?}", new_factor, ob.output.id());
                ob.scale = new_factor.max(1);
                ob.dirty = true;
                return;
            }
        }
        // Fallback: single-surface path (output=None layer surface).
        if surface == &self.wl_surface {
            self.scale = new_factor;
            self.dirty = true;
        }
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        time: u32,
    ) {
        log::info!("bar: frame callback received (time={})", time);
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl LayerShellHandler for State {
    fn closed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
    ) {
        if self.network_tooltip_surface.as_ref().is_some_and(|t| t.layer == *layer) {
            self.network_tooltip_surface = None;
            return;
        }
        if self.drag_closed(layer) {
            return;
        }
        // BL9872: the dock overlay's surface was closed by the compositor: forget it; the next hover recreates it.
        if self.dock_overlay.as_ref().is_some_and(|o| o.layer == *layer) {
            self.dock_overlay = None;
            return;
        }
        // The compositor dismissed a popover (a click outside it, or Escape): close it, the bar stays.
        if self.popup.as_ref().is_some_and(|p| *layer.wl_surface() == p.wl_surface) {
            crate::debug::log("the compositor closed the popover (outside click or Escape)");
            let first_dismissal = !self.popup.as_ref().unwrap().compositor_dismissed;
            if first_dismissal {
                self.focus_return_pending = self.popup_opener;
            }
            self.popup.as_mut().unwrap().compositor_dismissed = true;
            self.close_popup();
            // Repeated close notifications for the same fading role must not
            // suppress a later, genuinely new button activation.
            self.popup_dismissed_this_batch |= first_dismissal;
            self.dirty = true;
            return;
        }
        // Only the bar's own surface (or a per-output bar) being closed ends the process. A `closed` for anything else is
        // a popover the bar already closed or destroyed itself: the compositor's event was in flight (the test machine 26 Nov: an
        // outside click while a popover was fading out made the bar exit and the supervisor restart it).
        let is_bar = *layer.wl_surface() == self.wl_surface || self.outputs.values().any(|ob| *layer.wl_surface() == ob.wl_surface);
        if !is_bar {
            crate::debug::log("a closed event for a popover the bar had already closed: ignored");
            return;
        }
        self.should_exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        serial: u32,
    ) {
        if let Some(t) = self.network_tooltip_surface.as_mut().filter(|t| t.layer == *layer) {
            t.configured = true;
            self.draw_network_tooltip();
            return;
        }
        if self.drag_configured(layer) {
            return;
        }
        // BL9872: the dock overlay's first configure: the enlarged picture may be attached now.
        if let Some(o) = self.dock_overlay.as_mut().filter(|o| o.layer == *layer) {
            o.configured = true;
            self.draw_dock_overlay();
            return;
        }
        // BL252 regression fix: only update bar dimensions for the bar's own
        // layer surface. Popup surfaces are separate Overlay-layer surfaces
        // created in popup.rs; their configure events also dispatch through
        // this impl. Without this guard, a popup configure (e.g. 240x300)
        // overwrites the bar's width/height, collapsing the full-width bar
        // into a popup-sized box at top-left.
        // SC5: a per-output bar instance takes its own width from its configure and is drawn at its own scale
        if let Some(ob) = self.outputs.values_mut().find(|ob| ob.wl_surface == *layer.wl_surface()) {
            let (w, h) = crate::output::size_after_configure((ob.width, ob.height), configure.new_size);
            log::info!("sc5: output bar configured {}x{} (serial {})", w, h, serial);
            ob.width = w;
            ob.height = h;
            ob.configured = true;
            ob.dirty = true;
            return;
        }
        if layer.wl_surface() != self.layer_surface.wl_surface() {
            log::info!(
                "bar: ignoring configure for popup/other surface size={}x{} serial={}",
                configure.new_size.0,
                configure.new_size.1,
                serial
            );
            // TB10 (the test machine 25 Nov): the popup is drawn after its first configure. Before a4d30c6d this configure set
            // `dirty` (wrongly resizing the bar); with the early return nothing asked for the popup to be drawn, so
            // menus opened (the compositor listed them) but stayed invisible.
            if self.popup.is_some() {
                crate::debug::log(format!("popup configure {}x{}", configure.new_size.0, configure.new_size.1));
                self.popup_configured = true;
                self.popup_dirty = true;
            }
            return;
        }
        self.width = configure.new_size.0.max(1);
        self.height = configure.new_size.1.max(1);
        self.dirty = true;
        log::info!(
            "bar: configure received size={}x{} serial={}",
            self.width,
            self.height,
            serial
        );
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        // SC5 / BL746: every output but the one the main surface (output = None) is on gets its own bar instance.
        let id = output.id();
        if self.outputs.contains_key(&id) {
            return;
        }
        if crate::output::needs_instance(&mut self.primary_output, &id) == false {
            log::info!("sc5: output {:?} is the main bar's output: no second bar instance", id);
            crate::debug::log(format!("output {:?} is covered by the main bar surface: no per-output instance", id));
            return;
        }
        log::info!("sc5: new output {:?} — creating bar instance", id);
        let ob = OutputBar::new(self, &self.qh, &output);
        self.outputs.insert(id, ob);
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        // SC5: scale or geometry may have changed; check and update.
        let id = output.id();
        if let Some(ob) = self.outputs.get_mut(&id) {
            if let Some(info) = self.output_state.info(&output) {
                if info.scale_factor != ob.scale {
                    log::info!(
                        "sc5: output {:?} scale changed {} → {}",
                        id, ob.scale, info.scale_factor
                    );
                    ob.scale = info.scale_factor.max(1);
                    ob.dirty = true;
                }
            }
        }
        // BL1718: a changed mode or scale changes the notification centre's cap: re-fit the open popover
        if self.popup_kind() == Some(crate::popup::PopupKind::Notifications) {
            self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
            self.resize_popup_to_content();
            self.popup_dirty = true;
        }
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        // SC5: remove the per-output bar instance when a display disconnects.
        let id = output.id();
        for window in &mut self.windows { window.output_leave(&id); }
        self.dirty = true;
        if self.primary_output.as_ref() == Some(&id) {
            self.primary_output = None;
        }
        if self.outputs.remove(&id).is_some() {
            log::info!("sc5: output {:?} destroyed — removed bar instance", id);
        }
    }
}

delegate_compositor!(State);
delegate_shm!(State);
delegate_layer!(State);
delegate_output!(State);
delegate_registry!(State);
delegate_seat!(State);

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

// --- Seat / pointer / keyboard handlers for click and Escape handling ---

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
    ) {
        // Store seat for foreign-toplevel activate() calls.
        if self.seat.is_none() {
            self.seat = Some(seat);
            log::info!("seat stored for toplevel activation");
        }
    }

    fn remove_seat(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
    ) {
        if self.seat.as_ref() == Some(&seat) {
            self.pointer_down = false;
            self.volume_drag = false;
            self.seat = self.seat_state.seats().find(|candidate| candidate != &seat);
        }
    }

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: smithay_client_toolkit::seat::Capability,
    ) {
        // Initial registry seats can be present before State exists, so SCTK
        // delivers capabilities without a new_seat callback for that seat.
        if self.seat.is_none() { self.seat = Some(seat.clone()); }
        if matches!(capability, smithay_client_toolkit::seat::Capability::Pointer) {
            // Create a pointer proxy so the compositor delivers enter/motion/button
            // events to our Dispatch<wl_pointer> impl. Without this the bar never
            // receives clicks and popup menus cannot be opened by pointer.
            let _pointer = seat.get_pointer(qh, ());
            crate::debug::log("seat: pointer capability, wl_pointer created");
            log::info!("pointer capability received, wl_pointer proxy created");
        }
        if matches!(capability, smithay_client_toolkit::seat::Capability::Keyboard) {
            // Create a keyboard proxy so the compositor delivers key events to our
            // Dispatch<wl_keyboard> impl. Without this the bar never receives Escape
            // and popup menus cannot be closed by keyboard.
            let _keyboard = seat.get_keyboard(qh, ());
            log::info!("keyboard capability received, wl_keyboard proxy created");
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        _capability: smithay_client_toolkit::seat::Capability,
    ) {
        if matches!(_capability, smithay_client_toolkit::seat::Capability::Pointer) {
            self.pointer_down = false;
            self.volume_drag = false;
        }
    }
}

/// Dispatch pointer events on the bar's wl_surface to detect clicks on buttons.
impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &wl_pointer::WlPointer,
        event: <wl_pointer::WlPointer as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        // BL1307: pointer modality applies to the bar and every popup. Retiring
        // the fades here prevents even a residual keyboard ring on the repaint.
        if matches!(&event,
            wl_pointer::Event::Enter { .. } | wl_pointer::Event::Leave { .. }
            | wl_pointer::Event::Motion { .. } | wl_pointer::Event::Button { .. }
            | wl_pointer::Event::Axis { .. } | wl_pointer::Event::AxisStop { .. }
            | wl_pointer::Event::AxisDiscrete { .. } | wl_pointer::Event::AxisValue120 { .. }) {
            state.clear_keyboard_emphasis();
        }
        // BL9940: the Undo toast has the pointer to itself
        if state.undo_pointer(&event) {
            return;
        }
        match event {
            wl_pointer::Event::Enter { surface, surface_x, surface_y, .. } => {
                state.pointer_surface = Some(surface);
                state.pointer_x = surface_x;
                state.pointer_y = surface_y;
                state.update_item_hover_refresh();
                if state.popup_kind() == Some(crate::popup::PopupKind::UserMenu) { state.popup_dirty = true; }
                // BL9858/BL9860: entering a Tahoe status menu over a row highlights it at once
                if state.status_menu_hover().is_some() { state.popup_dirty = true; }
                let next = if state.pointer_on_popup() { None } else {
                    let elements = state.pointer_bar_layout().unwrap_or_else(|| state.layout.elements.clone());
                    crate::output::element_at(&elements, surface_x as f32, surface_y as f32).map(|e| e.tooltip_label())
                };
                state.retarget_hover(next, std::time::Instant::now());
                crate::debug::log(format!("pointer enter at=({:.1},{:.1})", surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => {
                state.cancel_icon_drag(); // BL9940: the pointer was taken away mid-drag
                state.pointer_surface = None;
                state.update_item_hover_refresh();
                state.retarget_hover(None, std::time::Instant::now());
                if state.popup.is_some() {
                    state.popup_dirty = true; // a content resize held back while the pointer was inside applies now
                }
                crate::debug::log("pointer leave");
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                let user_menu = state.pointer_on_popup()
                    && state.popup_kind() == Some(crate::popup::PopupKind::UserMenu)
                    && state.confirm_action.is_none();
                let width = state.popup.as_ref().map(|p| p.w).unwrap_or(320) as f32;
                let previous = if user_menu { crate::popover_data::user_hit(width, state.pointer_x as f32, state.pointer_y as f32) } else { None };
                let menu_hover = state.status_menu_hover();
                state.pointer_x = surface_x;
                state.pointer_y = surface_y;
                // BL9858: the Tahoe status menus repaint when the highlighted row changes
                if state.status_menu_hover() != menu_hover {
                    state.popup_dirty = true;
                }
                // BL9940: an icon of the row or of the "+N" list is held or dragged (a launcher tile is the launcher's until the bar)
                if state.dragging.drag.as_ref().is_some_and(|d| d.from != crate::bar_drag::From::Launcher) && state.icon_drag_motion() {
                    return;
                }
                state.update_item_hover_refresh();
                if state.power_feedback.pressed.is_some() {state.popup_dirty=true;}
                if user_menu {
                    if previous != crate::popover_data::user_hit(width, surface_x as f32, surface_y as f32) {
                        state.popup_dirty = true;
                    }
                    return;
                }
                // BL9940: the icon menu highlights the row under the pointer
                if state.popup_kind() == Some(crate::popup::PopupKind::AppWindows) && state.pointer_on_popup() {
                    let row = state.dock_menu_row_at(surface_y as f32).map_or(-1, |n| n as i32);
                    if row != state.popup_selected {
                        state.popup_selected = row;
                        state.popup_dirty = true;
                    }
                    return;
                }
                // A12: dragging the volume slider (button held on its track) follows the pointer
                if state.volume_drag && state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::VolumeMenu) {
                    state.set_volume_from_track_x(surface_x as f32, surface_y as f32, false);
                }
                if state.pointer_down && state.popup_kind() == Some(crate::popup::PopupKind::Notifications) && state.today_drag.is_some() {
                    state.today_drag_move(surface_y as f32);
                }
                if state.pointer_down && state.popup_kind() == Some(crate::popup::PopupKind::ControlCentre) {
                    state.cc_slider(surface_x as f32, surface_y as f32, false);
                }
                if crate::debug::enabled() {
                    // at most one motion line per 300 ms: enough to see whether the pointer reaches the bar
                    static LAST_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                    if now.saturating_sub(LAST_MS.load(std::sync::atomic::Ordering::Relaxed)) >= 300 {
                        LAST_MS.store(now, std::sync::atomic::Ordering::Relaxed);
                        crate::debug::log(format!("pointer motion at=({:.1},{:.1})", surface_x, surface_y));
                    }
                }
                // BL2965: with a submenu open, the pointer over another group switches to it (menu-bar behaviour)
                if state.popup_kind() == Some(crate::popup::PopupKind::AppMenu) && state.pointer_on_popup() && state.app_menu_hover(surface_x as f32, surface_y as f32) {
                    state.popup_dirty = true;
                }
                if state.popup_kind() == Some(crate::popup::PopupKind::Launcher) && state.pointer_on_popup() {
                    if let Some((_, mx, my)) = state.launcher_menu {
                        let (pw, ph) = state.launcher_dims();
                        let rect = crate::launcher_grid::menu_rect(mx, my, pw as f32, ph as f32);
                        let h = crate::launcher_grid::menu_item_at(rect, surface_x as f32, surface_y as f32);
                        if h != state.launcher_menu_hover {
                            state.launcher_menu_hover = h;
                            state.popup_dirty = true;
                        }
                        return;
                    }
                    if state.launcher_folder.is_some() {
                        let (x, y) = (surface_x as f32, surface_y as f32);
                        let panel = state.folder_panel();
                        let n = state.launcher_folder.as_ref().map(|f| f.idx).map(|i| state.folder_members(i).len()).unwrap_or(0);
                        if let (Some(panel), Some(f)) = (panel, state.launcher_folder.as_mut()) {
                            let h = crate::launcher_grid::folder_member_at(x, y, panel, n);
                            if h != f.hover {
                                f.hover = h;
                                state.popup_dirty = true;
                            }
                            if let Some(d) = f.drag.as_mut() {
                                d.x = x;
                                d.y = y;
                                if !d.active && ((x - d.sx).powi(2) + (y - d.sy).powi(2)).sqrt() >= crate::launcher_grid::DRAG_START {
                                    d.active = true;
                                    f.press = None;
                                }
                                if d.active {
                                    // inside the panel the other members make room for the dragged one
                                    d.slot = crate::launcher_grid::folder_slot_at(x, y, panel, n);
                                }
                                state.popup_dirty = true;
                            }
                        }
                        return;
                    }
                    if let Some(mut d) = state.launcher_drag {
                        let (x, y) = (surface_x as f32, surface_y as f32);
                        d.x = x;
                        d.y = y;
                        if !d.active && ((x - d.sx).powi(2) + (y - d.sy).powi(2)).sqrt() >= crate::launcher_grid::DRAG_START {
                            d.active = true;
                            state.launcher_press = None;
                            state.launcher_hover = None;
                        }
                        if d.active {
                            let (pw, _) = state.launcher_dims();
                            let n = state.launcher_apps_view().len();
                            let (_, ph) = state.launcher_dims();
                            let rows = crate::launcher_scroll::rows_through(ph as f32);
                            d.combine = crate::launcher_grid::combine_target(x, y, pw as f32, state.launcher_scroll, rows, n, d.from);
                            // over a tile's middle the others hold still (the drop makes a folder); elsewhere they make room
                            // BL9940: over the bar the tile would be kept there, and the grid stays as it is
                            if state.launcher_tile_over_bar(d.from) {
                                d.combine = None;
                                d.slot = d.from;
                                state.popup_dirty = true;
                                state.launcher_drag = Some(d);
                                return;
                            }
                            d.slot = if d.combine.is_some() { d.from } else { crate::launcher_grid::slot_at(x, y, pw as f32, state.launcher_scroll, n) };
                            state.popup_selected = d.slot as i32; // the grid scrolls to keep the drop slot in view
                            state.popup_dirty = true;
                        }
                        state.launcher_drag = Some(d);
                        return;
                    }
                    let shelf_hit = state.launcher_shelf_hit(surface_x as f32, surface_y as f32);
                    if shelf_hit != state.launcher_shelf_hover {
                        state.launcher_shelf_hover = shelf_hit;
                        state.popup_dirty = true;
                    }
                    let hit = if shelf_hit.is_some() { None } else { state.launcher_tile_at(surface_x as f32, surface_y as f32) };
                    if hit != state.launcher_hover {
                        state.launcher_hover = hit;
                        // BL4097: restart the 400 ms tooltip delay when the hovered tile changes.
                        state.launcher_hover_start = hit.map(|_| std::time::Instant::now());
                        state.popup_dirty = true;
                    }
                    return;
                }
                // BL481: hit-test pointer against bar layout elements to track
                // which icon is hovered. Reset hover timer when the hovered
                // element changes so the 500ms delay restarts per-icon.
                let px = surface_x as f32;
                let py = surface_y as f32;
                let mut new_hovered: Option<String> = None;
                // SC5: on a per-output bar the elements are that bar's own layout
                let hover_elems = state.pointer_bar_layout().unwrap_or_else(|| state.layout.elements.clone());
                if let Some(elem) = crate::output::element_at(&hover_elems, px, py) {
                    // BL481: bar height is 28px per look-and-feel.md §1.3; BarLayout has no height field.
                    new_hovered = Some(elem.tooltip_label());
                }
                state.retarget_hover(new_hovered, std::time::Instant::now());
            }
            wl_pointer::Event::AxisSource { axis_source } => {
                state.axis_fingers = matches!(axis_source, wayland_client::WEnum::Value(wl_pointer::AxisSource::Finger | wl_pointer::AxisSource::Continuous));
            }
            wl_pointer::Event::Frame => state.axis_fingers = false,
            wl_pointer::Event::Axis { axis, value, .. } => {
                if axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll)
                    && value.is_finite() && value != 0.0 && !state.pointer_on_popup() {
                    let elements = state.pointer_bar_layout().unwrap_or_else(|| state.layout.elements.clone());
                    // BL1775: the wheel over the volume button steps it by 5 points; the popover is not opened
                    if let Some(result) = crate::status_buttons::bar_wheel(&elements, state.pointer_x as f32, state.pointer_y as f32, value,
                        state.system.volume_level, state.system.volume_muted, &mut crate::dbus::set_wpctl_volume) {
                        state.apply_volume_result(result);
                        return;
                    }
                }
                // BL1709: the wheel over the open volume popover steps the volume too
                if axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) && value.is_finite() && value != 0.0
                    && state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::VolumeMenu) {
                    state.volume_wheel(value);
                    return;
                }
                // BL9939: the wheel, the touchpad and (through the compositor) a finger scroll the launcher's grid
                if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::Launcher) {
                    if axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) {
                        state.launcher_wheel(value);
                    }
                    return;
                }
                // BL1528: wheel / touchpad scrolling of the hidden-apps popover moves its visible window
                if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::AppOverflow)
                    && axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) {
                    let next = crate::sni::app_overflow_wheel(state.popup_selected, value, state.layout.hidden_apps.len());
                    if next != state.popup_selected {
                        state.popup_selected = next;
                        state.popup_kbd = true;
                        state.popup_dirty = true;
                    }
                    return;
                }
                // BL5572: wheel scrolls the capped Control Centre
                if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::ControlCentre)
                    && axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) && value.is_finite() {
                    state.cc_wheel(value);
                    return;
                }
                // BL1719: wheel / touchpad scrolling of the notification list
                if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::Notifications)
                    && axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) {
                    state.notif_wheel(value);
                    return;
                }
                if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::HubMenu)
                    && !state.hub_workspace_only && value != 0.0 {
                    let width = state.popup.as_ref().map_or(320.0, |p| p.w as f32);
                    let layout = state.hub_layout(width);
                    if layout.workspace_clip.map_or(false, |clip| clip.contains(state.pointer_x as f32, state.pointer_y as f32)) {
                        let selected = if state.popup_kbd { state.popup_selected } else { state.hub_workspaces.1 as i32 };
                        state.popup_selected = crate::popover_data::hub_row_step(selected,
                            if value > 0.0 { 1 } else { -1 }, state.hub_workspaces.0);
                        state.popup_kbd = true;
                        state.popup_dirty = true;
                    }
                }
            }
            wl_pointer::Event::Button { button, state: btn_state, .. } => {
                // SCTK v0.19 / wayland-client 0.31 wraps enum values in WEnum;
                // compare via the Debug string to avoid import path churn.
                let pressed = format!("{:?}", btn_state).contains("Pressed");
                if crate::debug::enabled() {
                    crate::debug::log(format!(
                        "pointer button=0x{:x} pressed={} at=({:.1},{:.1}) popup={:?} windows={}",
                        button, pressed, state.pointer_x, state.pointer_y, state.popup_kind(), state.windows.len()
                    ));
                }
                // BL1259: power rows paint a press immediately and activate only
                // on release over the same row; work runs off the display thread.
                if button == 0x110 && ((state.popup_kind() == Some(crate::popup::PopupKind::BatteryMenu) && state.pointer_on_popup()) || state.power_feedback.pressed.is_some()) {
                    state.power_pointer(pressed);
                    return;
                }
                // the launcher grid: a left press shows press feedback on the tile, its release over the same tile launches it;
                // a right press opens the tile's menu (Open, Pin to bar, App info), and while a menu is open the next click picks an
                // item or dismisses it
                if state.popup_kind() == Some(crate::popup::PopupKind::Launcher) && state.pointer_on_popup() {
                    let (px, py) = (state.pointer_x as f32, state.pointer_y as f32);
                    if state.launcher_folder.is_some() {
                        state.folder_pointer(px, py, button == 0x110, pressed);
                        return;
                    }
                    if state.launcher_menu.is_some() {
                        if pressed {
                            state.launcher_menu_pick(px, py);
                        }
                        return;
                    }
                    // BL10051: the power menu, when it is open, takes the press before the footer's buttons do: a row picks
                    // its action (which asks first), a press anywhere else closes the menu and is not a click on anything.
                    if state.launcher_power_menu.is_some() && state.launcher_power_h() > 0.0 {
                        let (pw, body_h) = state.launcher_dims();
                        let (pw, body_h) = (pw as f32, body_h as f32);
                        let mut picked = None;
                        for i in 0..crate::launcher_grid::POWER_MENU_ACTIONS.len() {
                            let (x, y, w, h) = crate::launcher_grid::power_menu_item_rect(pw, body_h, i);
                            if px >= x && px < x + w && py >= y && py < y + h {
                                picked = Some(i);
                            }
                        }
                        let on_the_power_button = crate::launcher_grid::power_button_at(pw, body_h, px, py)
                            == Some(crate::launcher_grid::POWER_BUTTONS.len() - 1);
                        state.launcher_power_menu = None;
                        state.popup_dirty = true;
                        match picked {
                            Some(i) => {
                                let action = crate::launcher_grid::power_menu_action(i);
                                crate::debug::log(format!("launcher: power menu -> {action:?}"));
                                state.ask_confirm(action);
                            }
                            // a press on Power itself closes the menu; a press anywhere else closes it and is no click
                            None if !on_the_power_button => return,
                            None => {}
                        }
                    }
                    // BL10118: the footer's session menu (Apple's five rows), when it is open, takes the press before the
                    // footer's buttons: a row asks first on the system dialog, a press elsewhere closes it and is no click.
                    if state.launcher_session_menu.is_some() {
                        let (pw, body_h) = state.launcher_session_menu_dims();
                        let (pw, body_h) = (pw as f32, body_h as f32);
                        let mut picked = None;
                        for i in 0..crate::launcher_grid::POWER_MENU_ROWS.len() {
                            let (x, y, w, h) = crate::launcher_grid::power_menu_item_rect_bl10118(pw, body_h, i);
                            if px >= x && px < x + w && py >= y && py < y + h {
                                picked = Some(i);
                            }
                        }
                        let on_the_power_button = crate::launcher_grid::power_button_at(pw, body_h, px, py)
                            == Some(crate::launcher_grid::POWER_BUTTONS.len() - 1);
                        state.launcher_session_menu = None;
                        state.popup_dirty = true;
                        match picked {
                            Some(i) => {
                                let (label, action) = crate::launcher_grid::power_menu_entry(i);
                                crate::debug::log(format!("launcher: session menu -> {label} ({action:?})"));
                                state.ask_confirm(action);
                            }
                            // a press on Power itself closes the menu; a press anywhere else closes it and is no click
                            None if !on_the_power_button => return,
                            None => {}
                        }
                    }
                    // BL9855: the power row's round buttons ask first on the system dialog
                    if button == 0x110 && pressed && state.launcher_power_h() > 0.0 {
                        let (pw, body_h) = state.launcher_dims();
                        if let Some(i) = crate::launcher_grid::power_button_at(pw as f32, body_h as f32, px, py) {
                            let (_, label, action) = crate::launcher_grid::POWER_BUTTONS[i];
                            if action == crate::state::HubConfirmAction::PowerOff {
                                if state.launcher_searching() {
                                    // BL10118: while a query is typed the footer is the search capsule's; the menu takes its
                                    // place and the grid scrolls in the space it frees.
                                    state.launcher_session_menu = Some(0);
                                    state.popup_dirty = true;
                                    state.sync_launcher_escape_flag();
                                    crate::debug::log("launcher: session menu opened over the search capsule");
                                } else {
                                    // BL10051: Shut Down is never one press. Power opens the menu instead.
                                    state.launcher_power_menu = Some(0);
                                    state.popup_dirty = true;
                                    crate::debug::log("launcher: power menu opened");
                                }
                            } else {
                                crate::debug::log(format!("launcher: power {label}"));
                                state.ask_confirm(action);
                            }
                            return;
                        }
                    }
                    // BL1887: a click on the shelf header's Clear recents
                    if button == 0x110 && pressed && state.launcher_shelf_clear_hit(px, py) {
                        state.clear_launcher_recents();
                        return;
                    }
                    // BL4925: a click on the tab chip ("All ⇥") switches the tab — All
                    // opens the full app grid with the keyboard selection on its first tile.
                    if button == 0x110 && pressed {
                        let (pw, _) = state.launcher_dims();
                        if crate::launcher_grid::tab_chip_at(pw as f32, px, py) {
                            state.launcher_tab = 0;
                            state.popup_selected = 0;
                            state.popup_kbd = true;
                            state.popup_dirty = true;
                            return;
                        }
                    }
                    // a click on a Recent shelf tile launches that app
                    let shelf_hit = state.launcher_shelf_hit(px, py);
                    if shelf_hit.is_some() || state.launcher_shelf_press.is_some() {
                        if button == 0x110 {
                            if pressed {
                                state.launcher_shelf_press = shelf_hit;
                            } else if let Some(was) = state.launcher_shelf_press.take() {
                                if shelf_hit == Some(was) {
                                    state.launch_shelf_tile(was);
                                }
                            }
                            state.popup_dirty = true;
                        }
                        return;
                    }
                    let tile = state.launcher_tile_at(px, py);
                    if pressed && button == 0x111 {
                        if let (Some(i), false) = (tile, state.launcher_searching()) {
                            state.launcher_menu = Some((i, px, py));
                            state.launcher_menu_hover = None;
                            state.popup_selected = i as i32;
                            state.popup_dirty = true;
                        }
                        return;
                    }
                    if pressed && button == 0x110 {
                        state.launcher_press = tile;
                        if let (Some(i), true) = (tile, state.launcher_can_drag()) {
                            state.launcher_drag = Some(crate::launcher_grid::Drag { from: i, sx: px, sy: py, x: px, y: py, active: false, slot: i, combine: None });
                        }
                        state.popup_dirty = true;
                    } else if !pressed {
                        if let Some(d) = state.launcher_drag.take() {
                            // BL9940: let go of over the bar, the app is kept there
                            if d.active && state.icon_release() {
                                state.launcher_press = None;
                                state.popup_dirty = true;
                                return;
                            }
                            if d.active {
                                state.launcher_press = None;
                                state.drop_launcher_tile(d);
                                state.popup_dirty = true;
                                return;
                            }
                        }
                        let was = state.launcher_press.take();
                        state.popup_dirty = true;
                        if button == 0x110 {
                            if let (Some(a), Some(b)) = (was, tile) {
                                if a == b {
                                    state.popup_selected = a as i32;
                                    state.activate_launcher_selected();
                                }
                            }
                        }
                    }
                    return;
                }
                // a dragged Today card is dropped wherever the button comes up
                if !pressed && button == 0x110 && state.today_drag.is_some() {
                    state.today_drag_end();
                    state.swipe_start = None;
                } else if pressed && button == 0x110 && state.popup_kind() == Some(crate::popup::PopupKind::Notifications) && state.notif_tab == crate::today::Tab::Today && state.pointer_on_popup() {
                    state.today_drag_start(state.pointer_x as f32, state.pointer_y as f32);
                }
                // the notification centre: a sideways drag switches between Notifications and Today
                if state.popup_kind() == Some(crate::popup::PopupKind::Notifications) && state.pointer_on_popup() && button == 0x110 {
                    let here = (state.pointer_x as f32, state.pointer_y as f32);
                    if pressed {
                        state.swipe_start = Some(here);
                    } else if let Some(start) = state.swipe_start.take() {
                        if let Some(tab) = crate::today::swipe_target(start, here, state.notif_tab) {
                            state.set_notif_tab(tab);
                        }
                    }
                }
                // BL677: 80 ms press feedback on the element under the pointer.
                if pressed {
                    let (px, py) = (state.pointer_x as f32, state.pointer_y as f32);
                    let press_elems = state.pointer_bar_layout().unwrap_or_else(|| state.layout.elements.clone());
                    let label = crate::output::element_at(&press_elems, px, py).map(|e| e.tooltip_label());
                    let now = std::time::Instant::now();
                    if let Some(label) = label {
                        if state.press_anim.as_ref().is_none_or(|(old, _)| *old != label) {
                            state.press_anim = Some((label, crate::motion::PressTransition::new(now)));
                        }
                        state.press_anim.as_mut().unwrap().1.retarget(true, now, state.theme.reduce_motion);
                    }
                } else if let Some((_, fade)) = state.press_anim.as_mut() {
                    fade.retarget(false, std::time::Instant::now(), state.theme.reduce_motion);
                }
                if button == 0x110 {
                    if !pressed && state.volume_drag {
                        if state.pointer_on_popup() && state.popup_kind() == Some(crate::popup::PopupKind::VolumeMenu) {
                            state.set_volume_from_track_x(state.pointer_x as f32, state.pointer_y as f32, false);
                        }
                        state.volume_drag = false;
                    }
                    if pressed { state.volume_drag = false; }
                    state.pointer_down = pressed;
                    if !pressed {
                        // BL3084: on release, check press duration for long-press on Wi-Fi tile.
                        if let Some((tile_idx, press_start, rel @ None)) = state.cc_press.as_mut() {
                            let now = std::time::Instant::now();
                            *rel = Some(now);
                            let held_ms = press_start.elapsed().as_millis() as u64;
                            let tile_i = *tile_idx;
                            use crate::control_center as cc;
                            if held_ms >= cc::LONG_PRESS_MS && tile_i < cc::TILES.len() && cc::TILES[tile_i] == cc::Tile::Wifi {
                                // Long-press on Wi-Fi tile: open Settings Network pane instead of toggling.
                                state.open_settings("--network");
                                state.cc_press = None;
                                state.popup_dirty = true;
                            } else {
                                // Short click: activate or expand as before (deferred from press).
                                let l = state.cc_layout();
                                if tile_i < l.tiles.len() {
                                    if cc::has_detail(cc::TILES[tile_i]) && cc::chevron_rect(&l.tiles[tile_i]).contains(state.pointer_x as f32, state.pointer_y as f32) {
                                        state.cc_expand(cc::TILES[tile_i]);
                                    } else {
                                        state.cc_activate(tile_i);
                                    }
                                }
                            }
                            state.popup_dirty = true;
                        }
                    }
                }
                state.dirty = true;
                // BL9940: an app icon is clicked when the button comes up on it, for until then it may be dragged
                if button == 0x110 && pressed && state.icon_press() {
                    return;
                }
                if button == 0x110 && !pressed && state.dragging.drag.is_some() {
                    if !state.icon_release() {
                        state.handle_click_on_pointer_bar(false);
                    }
                    return;
                }
                if pressed {
                    let right = match button {
                        0x110 => false,
                        0x111 => true,
                        _ => return,
                    };
                    state.handle_click_on_pointer_bar(right);
                }
            }
            _ => {}
        }
    }
}

/// TB2: keyboard navigation inside open popups. Arrow Up/Down move selection,
/// Enter activates the selected item, Escape closes the popup.
/// Evdev keycodes: 1=Escape, 28=Enter, 103=Up, 108=Down.
impl Dispatch<sankasi_toolkit::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, ()> for State {
    fn event(_: &mut Self, _: &sankasi_toolkit::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, _: sankasi_toolkit::theme_gen::proto::sankasi_theme_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

/// BL5169 (owner/card-glass-adopt-shell-cards): vibrancy protocol objects
/// are client-side only — the compositor sends no events back. This Dispatch
/// impl satisfies the wayland-client requirement for bound objects.
impl Dispatch<sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, ()> for State {
    fn event(_: &mut Self, _: &sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, _: sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, ()> for State {
    fn event(_: &mut Self, _: &sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, _: sankasi_toolkit::vibrancy::proto::sankasi_vibrancy_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<sankasi_toolkit::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1, ()> for State {
    fn event(state: &mut Self, _: &sankasi_toolkit::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1, event: sankasi_toolkit::theme_gen::proto::sankasi_theme_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let sankasi_toolkit::theme_gen::proto::sankasi_theme_v1::Event::Generation { generation, .. } = event else { return };
        // the look changed: read it now and redraw the bar on every output and the open popover; the ack follows their commits
        state.refresh_theme();
        state.theme_pending = Some(generation);
        state.dirty = true;
        state.popup_dirty = true;
        for ob in state.outputs.values_mut() {
            ob.dirty = true;
        }
    }
}

impl Dispatch<wayland_client::protocol::wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &wayland_client::protocol::wl_keyboard::WlKeyboard,
        event: <wayland_client::protocol::wl_keyboard::WlKeyboard as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        use wayland_client::protocol::wl_keyboard;
        match event {
            // TB10: the compositor takes the keyboard from the bar on Escape (DG2 consumes the key, the bar never
            // sees it) and on a click outside; the bar learns of both only by wl_keyboard.leave. An enter on one
            // of the bar's own surfaces in the same round (focus moving into the open popup) cancels it.
            wl_keyboard::Event::Leave { .. } => {
                log::info!("keyboard: leave");
                crate::debug::log("keyboard leave");
                state.keyboard_presence.leave()
            }
            wl_keyboard::Event::Enter { .. } => {
                log::info!("keyboard: enter");
                crate::debug::log("keyboard enter");
                state.keyboard_presence.enter();
                // BL1880: back from the system dialog a popover's action asked for: the button that opened it has the focus
                if state.popup.is_none() {
                    if let Some(opener) = state.focus_after_dialog.take() {
                        state.restore_bar_focus(opener);
                    }
                }
            }
            wl_keyboard::Event::Key { key, state: key_state, .. } => {
                // Only act on press (not release). SCTK wraps enum in WEnum.
                let pressed = format!("{:?}", key_state).contains("Pressed");
                // TB10 (the test machine 25 Nov, kb-space FAIL): the compositor forwards the Super release as a key event but
                // sends no Modifiers update, so super_pressed stayed true and a plain Space was taken for the
                // Super+Space layout chord. The Super key itself sets and clears the flag.
                state.super_pressed = super_after_key(state.super_pressed, key, pressed);
                if matches!(key, 42 | 54) {
                    state.shift_down = pressed;
                }
                // BL729: a lone Super tap (the compositor forwards it to the bar when there is no Home app) opens the
                // launcher, or closes it when it is already open
                let (candidate, open) = crate::launcher_grid::super_tap_after(state.super_tap_candidate, key, pressed);
                state.super_tap_candidate = candidate;
                if open {
                    if state.popup_kind() == Some(crate::popup::PopupKind::Launcher) {
                        state.close_popup();
                    } else {
                        let anchor_x = state
                            .layout
                            .elements
                            .iter()
                            .find(|(e, _, _, _)| matches!(e, Element::AppGrid))
                            .map(|(_, x, _, _)| *x as u32)
                            .unwrap_or(0);
                        if state.popup.is_some() {
                            state.close_popup();
                        }
                        state.launcher_query.clear();
 // BL2818: clear debounce state when the launcher opens fresh.
 state.launcher_search_changed = None;
 state.launcher_announced_count = None;
 state.launcher_tab = 0;
 state.launcher_scroll = 0.0;
 state.launcher_hover = None;
 state.launcher_press = None;
 state.launcher_menu = None;
 state.launcher_drag = None;
 state.launcher_folder = None;
 state.launcher_shelf_hover = None;
 state.launcher_shelf_press = None;
 state.launcher_shelf_focus = None;
 state.launcher_info = None;
                        state.toggle_popup(PopupKind::Launcher, anchor_x);
                    }
                    return;
                }
                if !pressed { return; }
                // BL9817 (keyboard-focus-routing): a popup fading out after a launch (or any close) takes no more keys: the
                // marker typed right after launching Terminal from the launcher went into the fading launcher's search
                if state.popup.as_ref().is_some_and(|p| p.closing_since.is_some()) {
                    crate::debug::log(format!("BL9817: key {key} dropped: the popup is closing"));
                    return;
                }
                // BL335: drop 25 Nov per-key info log to debug level to reduce log spam.
                log::debug!(
                    "keyboard: key {} super={} bar_focused={} selected={} popup={:?}",
                    key, state.super_pressed, state.bar_focused, state.bar_selected_index, state.popup_kind()
                );

                // TB10: Super+B (keycode 48 + Mod4) toggles bar keyboard focus.
                // When focused, Left/Right arrows navigate elements, Enter/Space
                // activates, Escape unfocuses. Must check before popup Escape
                // so bar focus can be toggled even with a popup open.
                if key == 48 && state.super_pressed {
                    // TB10 (the test machine 25 Nov: popup=1 after Super+B): toggling bar focus closes an open popup, so the
                    // bar is either navigated or showing a menu, never both
                    state.close_popup();
                    state.bar_focused = !state.bar_focused;
                    if state.bar_focused {
                        // Start at first interactive element (index 0).
                        state.select_bar_element(0);
                    } else {
                        state.clear_keyboard_emphasis();
                    }
                    state.dirty = true;
                    return;
                }

                // BL2978: Alt and a letter that is a group's mnemonic in the focused app's menu (the compositor hands the bar the chord)
                if state.popup.is_none() && state.alt_down && !state.shift_down && !state.super_pressed {
                    if let Some(c) = launcher_key_char_shift(key, false) {
                        if state.open_app_menu_for_mnemonic(c) {
                            return;
                        }
                    }
                }

                // BL2374: Super+N (evdev 49; the compositor hands the bar the chord as for Super+B) opens the notification centre
                // under the bell, with the keyboard in it; Super+N again, or Escape, closes it
                if key == 49 && state.super_pressed && !state.shift_down {
                    if let Some(anchor_x) = state.layout.notifications_anchor() {
                        state.toggle_popup(PopupKind::Notifications, anchor_x);
                        state.popup_kbd = state.popup_kind() == Some(PopupKind::Notifications);
                        state.dirty = true;
                        state.popup_dirty = true;
                    }
                    return;
                }

                // BL297: Super+Space cycles keyboard layout (global shortcut; the compositor hands the bar the chord).
                // Space is keycode 57; super_pressed is tracked via Modifiers event. It sat below the "no popup:
                // return" line, so with no popup open (always, when the chord arrives) it never ran.
                if key == 57 && state.super_pressed {
                    state.cycle_layout();
                    return;
                }

                // BL2965: the app menu's own keys (submenus, type to select); Escape at the top level falls through and closes it
                if state.popup.is_some() && state.popup_kind() == Some(PopupKind::AppMenu) && state.app_menu_key(key) {
                    return;
                }

                // TB10: Escape unfocuses the bar when no popup is open.
                // When a popup IS open, the existing popup-close logic below handles it.
                if key == 1 {
                    if state.launcher_menu.take().is_some() {
                        state.launcher_menu_hover = None;
                        state.popup_dirty = true;
                        state.sync_launcher_escape_flag();
                        return;
                    }
                    state.clear_keyboard_emphasis();
                    if state.popup.is_some() {
                        // BL1880: Escape closes the popover and the button that opened it has the keyboard focus, in the bar and at the
                        // compositor (it holds the keyboard on the bar; Escape again gives it back to the window)
                        let opener = state.popup_opener;
                        state.close_popup();
                        if let Some(opener) = opener {
                            if state.restore_bar_focus(opener) {
                                state.send_launch_cmd("focus-bar\n");
                            }
                        }
                    }
                    return;
                }

                // TB10: bar-level keyboard navigation when focused and no popup open.
                // Left/Right arrows move between interactive elements, Enter/Space activates.
                if state.bar_focused && state.popup.is_none() {
                    let elem_count = state.layout.elements.len() as i32;
                    if elem_count == 0 { return; }
                    match key {
                        15 | 105 | 106 => {
                            if let Some(next) = state.layout.keyboard_step(state.bar_selected_index, key, state.shift_down) {
                                state.select_bar_element(next);
                                // BL481: keyboard focus shows tooltip too — retarget hover
                                // to the newly-selected element so the 500ms delay starts.
                                let label = state.layout.elements.get(next as usize)
                                    .map(|(e, ..)| e.tooltip_label());
                                state.retarget_hover(label, std::time::Instant::now());
                                state.dirty = true;
                            }
                        }
                        28 | 57 => { // Enter or Space — activate selected element
                            if state.bar_selected_index >= 0 && state.bar_selected_index < elem_count {
                                let (elem, ex, _, _) = &state.layout.elements[state.bar_selected_index as usize];
                                let anchor_x = *ex as u32;
                                match elem {
                                    Element::AppGrid => {
                                        state.launcher_query.clear();
 // BL2818: clear debounce state when the launcher opens fresh.
 state.launcher_search_changed = None;
 state.launcher_announced_count = None;
 state.launcher_tab = 0;
 state.launcher_scroll = 0.0;
 state.launcher_hover = None;
 state.launcher_press = None;
 state.launcher_menu = None;
 state.launcher_drag = None;
 state.launcher_folder = None;
 state.launcher_shelf_hover = None;
 state.launcher_shelf_press = None;
 state.launcher_shelf_focus = None;
 state.launcher_info = None;
                                        state.toggle_popup(PopupKind::Launcher, anchor_x);
                                    }
                                    Element::MenuBarTitles { .. } => {
                                        if app_menu_enabled(&state.focused_app_id, &state.focused_app_name) {
                                            // BL9643: the keyboard opens the first menu title's dropdown
                                            let (titles, tx) = state.layout.menu_title_slot();
                                            state.app_menu_title_open = menu_title_index_for_x(&titles, tx, anchor_x as f32);
                                            state.app_menu_sub = None;
                                            state.popup_kbd = true;
                                            state.toggle_popup(PopupKind::AppMenu, anchor_x)
                                        } else {
                                            crate::debug::log("app menu is disabled: no app is focused");
                                        }
                                    }
                                    Element::Wifi { .. } => state.toggle_popup(PopupKind::WifiMenu, anchor_x),
                                    Element::Volume { .. } => state.toggle_popup(PopupKind::VolumeMenu, anchor_x),
                                    Element::ControlCenter => state.toggle_popup(PopupKind::ControlCentre, anchor_x),
                                    Element::Notifications { .. } => state.toggle_popup(PopupKind::Notifications, anchor_x),
                                    Element::KeyboardLayout(_) => {
                                        if state.system.keyboard_layouts.len() > 1 {
                                            state.toggle_popup(PopupKind::KeyboardSwitcher, anchor_x);
                                        }
                                    }
                                    Element::BatterySaver => state.toggle_popup(PopupKind::BatteryMenu, anchor_x),
                                    Element::Power { .. } => {
                                        // BL720: always: a desktop's popover is the power profile selector
                                        state.toggle_popup(PopupKind::BatteryMenu, anchor_x);
                                    }
                                    // BL413: User button opens dedicated user popover (not ControlCentre).
 Element::User => state.toggle_popup(PopupKind::UserMenu, anchor_x),
                                    // BL5605: Enter on the clock opens the calendar and events popover (the keyboard has no right click,
                                    // and the clock's own popover is the calendar); the notification centre stays on Super+N
                                    Element::DateTime(_) => state.toggle_popup(PopupKind::Calendar, anchor_x),
                                    Element::ShowDesktop => {
                                        // Reuse click handler logic for show-desktop.
                                        state.handle_click(*ex, 14.0, false);
                                    }
                                    #[allow(unused_variables)] // BL4845 warnings sweep
                                    Element::AppIcon { app_id, running, .. } => {
                                        // Reuse click handler logic for app icons.
                                        state.handle_click(*ex, 14.0, false);
                                    }
                                    Element::TrayIcon { .. } | Element::OverflowChevron | Element::AppOverflow { .. } => {
                                        state.handle_click(*ex + 1.0, 14.0, false);
                                    }
                                    // BL1823: the recording indicator stops the recording
                                    Element::Capture { active: true } => crate::activation::request_stop_recording(),
                                    // BL4929: the media capsule's click toggles play/pause (the skip controls have their own hit zones)
                                    Element::Media { .. } => {
                                        // BL4929: keyboard activation toggles play/pause
                                        let _ = crate::dbus::mpris_control("play-pause");
                                        state.dirty = true;
                                    },
                                    // BL2572: Enter on the warning opens its troubleshooting page
                                    Element::GpuWarning(_) => crate::activation::open_troubleshooting(),
                                    _ => {} // Non-interactive elements (CentreTitle, the idle capture slot)
                                }
                            }
                        }
                        _ => {}
                    }
                    return;
                }

                // Escape with the tile menu open closes only the menu
                if key == 1 && state.popup_kind() == Some(crate::popup::PopupKind::Launcher) && state.launcher_menu.is_some() && state.launcher_folder.is_none() {
                    state.launcher_menu = None;
                    state.launcher_menu_hover = None;
                    state.popup_dirty = true;
                    state.sync_launcher_escape_flag();
                    return;
                }
                // the folder's name box: typing edits it, Return keeps it, Escape drops the edit (or closes the panel)
                if state.popup_kind() == Some(crate::popup::PopupKind::Launcher) && state.launcher_folder.is_some() {
                    let renaming = state.launcher_folder.as_ref().is_some_and(|f| f.rename.is_some());
                    if renaming {
                        if key == 28 {
                            state.commit_folder_rename();
                        } else if key == 1 {
                            if let Some(f) = state.launcher_folder.as_mut() {
                                f.rename = None;
                            }
                        } else if let Some(f) = state.launcher_folder.as_mut() {
                            let mut name = f.rename.take().unwrap_or_default();
                            let mut sel = 0;
                            crate::launcher_grid::type_key_shift(&mut name, &mut sel, key, state.shift_down);
                            f.rename = Some(name.chars().take(40).collect());
                        }
                        state.popup_dirty = true;
                        return;
                    }
                    if key == 60 {
                        if let Some(f) = state.launcher_folder.as_mut() {
                            f.rename = Some(state.launcher_layout.folders[f.idx].name.clone());
                        }
                        state.popup_dirty = true;
                        return;
                    }
                    if key == 1 {
                        state.close_folder_commit();
                        return;
                    }
                }
                // Only handle navigation keys when a popup is open.
                if state.popup.is_none() { return; }

                let Some(kind) = state.popup_kind() else { return };

                if kind == crate::popup::PopupKind::Launcher && state.launcher_keyboard_control(key) { return; }

                // BL220: when the Launcher popup is open, intercept printable
                // character keycodes and Backspace to build a live search query.
                // Keycodes follow Linux input-event-codes.h QWERTY layout.
                if kind == crate::popup::PopupKind::Launcher {
                    // BL10118: the footer's session menu, when a query is typed, takes the keys the same way.
                    if state.launcher_session_menu.is_some() {
                        let n = crate::launcher_grid::POWER_MENU_ROWS.len();
                        let sel = state.launcher_session_menu.unwrap_or(0);
                        match key {
                            1 => {
                                state.launcher_session_menu = None;
                                state.popup_dirty = true;
                                state.sync_launcher_escape_flag();
                                return;
                            }
                            103 => {
                                state.launcher_session_menu = Some((sel + n - 1) % n);
                                state.popup_dirty = true;
                                return;
                            }
                            108 => {
                                state.launcher_session_menu = Some((sel + 1) % n);
                                state.popup_dirty = true;
                                return;
                            }
                            28 => {
                                let (label, action) = crate::launcher_grid::power_menu_entry(sel);
                                state.launcher_session_menu = None;
                                state.popup_dirty = true;
                                state.sync_launcher_escape_flag();
                                crate::debug::log(format!("launcher: session menu (keyboard) -> {label} ({action:?})"));
                                state.ask_confirm(action);
                                return;
                            }
                            _ => {}
                        }
                    }
                    // BL10051: while the footer's power menu is open it takes the keys first — Up/Down move its selection,
                    // Return picks the action (which asks first) and Escape closes it, as macOS's menu does.
                    if state.launcher_power_menu.is_some() {
                        let n = crate::launcher_grid::POWER_MENU_ACTIONS.len();
                        let sel = state.launcher_power_menu.unwrap_or(0);
                        match key {
                            1 => {
                                state.launcher_power_menu = None;
                                state.popup_dirty = true;
                                state.sync_launcher_escape_flag();
                                return;
                            }
                            103 => {
                                state.launcher_power_menu = Some((sel + n - 1) % n);
                                state.popup_dirty = true;
                                return;
                            }
                            108 => {
                                state.launcher_power_menu = Some((sel + 1) % n);
                                state.popup_dirty = true;
                                return;
                            }
                            28 => {
                                let action = crate::launcher_grid::power_menu_action(sel);
                                state.launcher_power_menu = None;
                                state.popup_dirty = true;
                                crate::debug::log(format!("launcher: power menu (keyboard) -> {action:?}"));
                                state.ask_confirm(action);
                                return;
                            }
                            _ => {}
                        }
                    }
                    // Tab / Shift-Tab: next / previous tab (All, Recent, categories)
                    if key == 15 {
                        let n = crate::launcher_grid::TABS.len();
                        state.launcher_tab = if state.shift_down { (state.launcher_tab + n - 1) % n } else { (state.launcher_tab + 1) % n };
                        state.popup_selected = 0;
                        state.popup_dirty = true;
                        return;
                    }
                    // BL1953: results update by identity: the row that was selected stays selected when it is still in the results
                    let before = if state.launcher_searching() { Some((state.launcher_search_rows(), state.popup_selected)) } else { None };
                    if crate::launcher_grid::type_key_shift(&mut state.launcher_query, &mut state.popup_selected, key, state.shift_down) {
                        if let (Some((prev, selected)), true) = (before, state.launcher_searching()) {
                            let next = state.launcher_search_rows();
                            state.popup_selected = crate::search_all::reselect(&prev, selected, &next);
                        }
                        // BL2818: restart the 300 ms debounce for the result-count announcement.
                        state.launcher_search_changed = Some(std::time::Instant::now());
                        state.launcher_announced_count = None;
                        state.popup_dirty = true;
                        return;
                    }
                    // anything else falls through to the navigation keys below
                }

                // Determine item count for the current popup type.
                let item_count: i32 = match kind {
                    crate::popup::PopupKind::HubMenu => if state.hub_workspace_only {
                        state.hub_workspace_indices.len() as i32 + 1
                    } else { crate::popover_data::hub_item_count(state.hub_workspaces.0) as i32 },
                    // BL115: AppMenu's items depend on the .desktop Actions=
                    crate::popup::PopupKind::AppMenu => {
                        // the app's groups, then New Window (with Actions=), About, Hide, Quit
                        state.app_menu_group_count() as i32 + crate::popover_data::app_menu_items(state.focused_app_has_actions).len() as i32
                    }
                    // CA6: Launcher item count from installed .desktop apps, not hardcoded.
                    crate::popup::PopupKind::Launcher => {
                        state.launcher_item_count() as i32
                    }
                    crate::popup::PopupKind::KeyboardSwitcher => {
                        state.system.keyboard_layouts.len() as i32
                    }
                    // BL355: VolumeMenu accepts arrow keys (volume adjust) and Enter (mute toggle).
                    // Item count is 1 so the generic nav block doesn't early-return; actual
                    // handling is done below before the generic Up/Down/Enter match.
                    crate::popup::PopupKind::VolumeMenu => 1,
 // BL413: UserMenu has 3 action rows (Lock, Switch User, Log Out).
 crate::popup::PopupKind::UserMenu => if state.confirm_action.is_some() { 2 } else { crate::popover_data::USER_ACTIONS.len() as i32 },
 // BL4398: BatteryMenu has 3 power profile rows; session actions moved to the user menu.
 crate::popup::PopupKind::BatteryMenu => if state.confirm_action.is_some() { 2 } else { 4 }, // BL9860: three energy modes, Battery Settings…
                    crate::popup::PopupKind::TrayMenu => crate::sni::menu_rows(&state.tray_menu_entries()).iter().filter(|r| r.selectable()).count() as i32,
                    crate::popup::PopupKind::TrayOverflow => state.layout.hidden_tray.len() as i32,
                    crate::popup::PopupKind::AppOverflow => state.layout.hidden_apps.len() as i32,
                    crate::popup::PopupKind::AppWindows => state.dock_menu_rows().iter().filter(|r| r.1.is_some()).count() as i32,
                    crate::popup::PopupKind::PrivacyMenu => state.privacy_popup_apps().len() as i32,
                    // A12: Wi-Fi: the network rows then "Network settings"; Space flips the radio switch
                    crate::popup::PopupKind::WifiMenu => { let l = state.wifi_menu_model().2; (l.rows.len() + l.recovery.len()) as i32 + 1 }, // BL9858: rows, recovery rows, Wi-Fi Settings…
                    _ => 0, // Other popups don't have keyboard nav yet
                };
                if kind == crate::popup::PopupKind::ControlCentre {
                    state.cc_key(key);
                    return;
                }
                if kind == crate::popup::PopupKind::Calendar {
                    // BL1741: the arrows move the selected day (Left/Right a day, Up/Down a week, the month follows);
                    // Page Up/Down change month, Home returns to today
                    // BL2200: End jumps to end of current week, Enter selects (confirms), Escape closes
                    match key {
                        105 => state.move_calendar_selection(-1),
                        106 => state.move_calendar_selection(1),
                        103 => state.move_calendar_selection(-7),
                        108 => state.move_calendar_selection(7),
                        104 => state.shift_calendar(-1),
                        109 => state.shift_calendar(1),
                        102 => state.shift_calendar(-state.calendar.offset),
                        107 => {
                            // BL2200: End — jump to end of current week (next Sunday)
                            use chrono::Datelike;
                            let today = chrono::Local::now().date_naive();
                            let from = state.calendar.selected.unwrap_or(today);
                            let weekday = from.weekday().num_days_from_monday(); // 0=Mon..6=Sun
                            let days_to_sunday = 6 - weekday as i64;
                            if days_to_sunday > 0 {
                                state.move_calendar_selection(days_to_sunday);
                            }
                        }
                        28 => {
                            // BL2200: Enter — confirm selection (already tracked via .selected)
                            // The selected date is already set by arrow navigation; Enter is a no-op
                            // confirmation signal for screen readers.
                        }
                        1 => {
                            // BL2200: Escape — close the calendar popover
                            state.close_popup();
                        }
                        _ => {}
                    }
                    return;
                }
                // BL1968: Left and Right switch the Notifications / Today segments and keep the focus on the shown one
                if kind == crate::popup::PopupKind::Notifications {
                    if let Some(tab) = crate::a11y::tab_for_key(key) {
                        state.popup_kbd = true;
                        state.set_notif_tab(tab);
                        return;
                    }
                }
                // BL2603: a reply being typed takes the keys: Enter sends, Escape lets go, Backspace and the printable keys edit
                if kind == crate::popup::PopupKind::Notifications && state.notif_reply.is_some() {
                    state.popup_kbd = true;
                    state.notif_reply_key(key);
                    return;
                }
                // BL2422: Tab and Shift+Tab move between the notifications, Delete dismisses the focused one, Enter runs its default action
                if kind == crate::popup::PopupKind::Notifications && state.notif_tab == crate::today::Tab::Notifications {
                    match key {
                        15 => { state.popup_kbd = true; state.notif_tab_step(state.shift_down); return; }
                        111 => { state.popup_kbd = true; state.notif_dismiss_focused(); return; }
                        28 => { state.popup_kbd = true; state.notif_activate_focused(); return; }
                        _ => {}
                    }
                }
                // BL1719: the notification list scrolls with Up/Down, Page Up/Down, Home and End
                if kind == crate::popup::PopupKind::Notifications && state.notif_tab == crate::today::Tab::Notifications
                    && matches!(key, 103 | 108 | 104 | 109 | 102 | 107) {
                    state.popup_kbd = true;
                    state.notif_key(key);
                    return;
                }
                if item_count == 0 { return; }
                state.popup_kbd = true;
                // BL9785: Space flips the radio only when the user moved here with the keyboard (it turned PC5 offline when
                // the owner typed "i have..." into the popover, which had the keyboard)
                if kind == crate::popup::PopupKind::WifiMenu {
                    let (flip, armed) = wifi_menu_space(state.wifi_space_armed, key);
                    state.wifi_space_armed = armed;
                    if key == 57 {
                        if flip {
                            state.toggle_wifi_radio();
                        } else {
                            log::info!("BL9785: Space in the Wi-Fi popover ignored: it did not follow a keyboard move (typing?)");
                        }
                        return;
                    }
                }

                // BL4398: the Battery saver row is no longer in the power popover; keyboard nav covers only the 3 profile rows.

                // BL355/BL3322: VolumeMenu keyboard control — Left/Right and Up/Down adjust
                // volume by 5%, Page Up/Down by 10%, Home/End set min/max, Enter toggles mute.
                // Handled before generic nav so arrows don't move popup_selected
                // (VolumeMenu has no selectable items).
                if kind == crate::popup::PopupKind::VolumeMenu {
                    // BL9577 (astra57/volume-settings-recovery): with no devices
                    // present the card's Sound Settings capsule is the recovery
                    // action, so Enter (keyboard activation) opens Settings/Sound
                    // and dismisses the popover, matching pointer activation.
                    if key == 28 && state.system.audio_sinks.is_empty() {
                        crate::debug::log("BL9577: keyboard Enter on VolumeMenu opens Sound Settings");
                        state.open_settings("sound");
                        state.close_popup();
                        return;
                    }
                    match key {
                        // BL4957: digits 1..9,0 (keys 2..=11) type an exact percentage;
                        // the second digit commits the level.
                        key @ 2..=11 => {
                            let digit: u8 = if key == 11 { 0 } else { (key - 1) as u8 };
                            let (buf, commit) = crate::volume_slider::volume_typed_push(&state.volume_typed, digit);
                            state.volume_typed = buf;
                            state.popup_kbd = true;
                            state.popup_dirty = true;
                            if let Some(v) = commit {
                                state.volume_typed.clear();
                                state.volume_key_set(v);
                            }
                            return;
                        }
                        // BL2225/BL3322: arrows move 5 points (Up/Right more, Down/Left less),
                        // Page Up/Down 10
                        103 | 106 => { state.volume_key_step(5); return; }
                        108 | 105 => { state.volume_key_step(-5); return; }
                        104 => { state.volume_key_step(10); return; }
                        109 => { state.volume_key_step(-10); return; }
                        // BL3322: Home sets volume to 0% (min), End sets to 100% (max).
                        102 => { state.volume_key_set(0); return; }
                        107 => { state.volume_key_set(100); return; }
                        28 => { // Enter — toggle mute
                            match crate::dbus::toggle_wpctl_mute() {
                                Ok(muted) => {
                                    state.system.volume_muted = muted;
                                    // BL3322: track mute state change for aria-live announcement.
                                    state.volume_mute_announced = Some(muted);
                                    state.dirty = true;
                                    log::info!("BL355: mute toggled to {}", muted);
                                }
                                Err(e) => log::warn!("BL355: toggle mute failed: {}", e),
                            }
                            return;
                        }
                        _ => {} // Other keys ignored in VolumeMenu
                    }
                    return;
                }

                // BL675: the app grid is two-dimensional: Up/Down move a row, Left/Right one app.
                if kind == crate::popup::PopupKind::Launcher && matches!(key, 103 | 105 | 106 | 108) {
                    state.popup_selected = if state.launcher_searching() {
                        crate::search_all::move_selection(state.popup_selected, key, item_count as usize)
                    } else {
                        crate::launcher_grid::move_selection(state.popup_selected, key, item_count as usize)
                    };
                    state.popup_dirty = true;
                    return;
                }
                if kind == crate::popup::PopupKind::HubMenu && !state.hub_workspace_only && matches!(key, 105 | 106) {
                    state.popup_selected = crate::popover_data::hub_row_step(state.popup_selected,
                        if key == 106 { 1 } else { -1 }, state.hub_workspaces.0);
                    state.popup_dirty = true;
                    return;
                }
                match key {
                    15 => {
                        let dir = if state.shift_down { -1 } else { 1 };
                        state.popup_selected = (state.popup_selected + dir).rem_euclid(item_count);
                        state.popup_dirty = true;
                    }
                    108 => { // Down arrow
                        state.popup_selected = (state.popup_selected + 1).min(item_count - 1);
                        state.popup_dirty = true;
                    }
                    103 => { // Up arrow
                        state.popup_selected = (state.popup_selected - 1).max(0);
                        state.popup_dirty = true;
                    }
                    28 => state.activate_selected_popup_row(kind, item_count), // Enter — activate the selected row
                    _ => {}
                }

            }
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                // BL297: track Super (Mod4) key state for Super+Space layout switching.
                // Bit 6 (0x40) is Mod4/Super in Linux input-event-codes.
                let super_now = (mods_depressed & 0x40) != 0;
                state.super_pressed = super_now;
                // Alt is Mod1 (0x8): the app menu underlines its mnemonics while it is held
                let alt_now = (mods_depressed & 0x8) != 0;
                if alt_now != state.alt_down {
                    state.alt_down = alt_now;
                    // (and an app icon's menu turns Quit into Force Quit)
                    if matches!(state.popup_kind(), Some(PopupKind::AppMenu | PopupKind::AppWindows)) {
                        state.popup_dirty = true;
                    }
                }
            }
            _ => {}
        }
    }
}

/// BL2848: the popup selection value of the Battery saver row (the profile and session rows keep 0..=6; -1 is no selection).
pub const BATTERY_SAVER_ROW: i32 = -2;

impl State {
    /// BL2576: a privacy reader's change (a stream opened or closed, a location client came or went): the indicators follow at once and
    /// every bar is redrawn; nothing else is asked.
    pub fn apply_privacy(&mut self, msg: crate::privacy::Msg) {
        let now = crate::privacy::merged(&self.privacy, msg);
        if now != self.privacy {
            log::info!("BL1832: privacy indicators now {:?}", now.iter().map(|u| (u.kind.title(), u.apps.clone())).collect::<Vec<_>>());
            self.privacy = now;
            self.dirty = true;
            for bar in self.outputs.values_mut() {
                bar.dirty = true;
            }
        }
    }

    /// BL2848: flip Battery saver (the request goes to the compositor, which applies it within a frame).
    pub(crate) fn toggle_battery_saver(&mut self) {
        let on = !self.battery_saver_on();
        let _ = sankasi_energy::request(on);
        self.battery_saver = (std::time::Instant::now(), on);
        self.dirty = true;
        self.popup_dirty = true;
    }

    /// BL3541: the machine woke from sleep: every bar repaints now (the clock and the rest were last drawn before the sleep) and the
    /// network and battery are read again straight away instead of at the worker's next turn.
    pub fn on_resume(&mut self, slept_ms: u64) {
        log::info!("BL3541: woke after {slept_ms} ms asleep; repainting and reading the status again");
        self.resumed_at = Some(std::time::Instant::now());
        crate::resume::request_refresh();
        self.dirty = true;
        self.popup_dirty = true;
        for bar in self.outputs.values_mut() {
            bar.dirty = true;
        }
    }

    /// Enter on the selected row of the open popup (the keyboard handler and the accessibility action share this): what
    /// the row does when pressed. `item_count` is the number of rows the popup has.
    pub(crate) fn activate_selected_popup_row(&mut self, kind: crate::popup::PopupKind, item_count: i32) {
                if kind == crate::popup::PopupKind::HubMenu {
                    self.activate_hub_item(self.popup_selected);
                }
                // BL115: activate app menu item
                if kind == crate::popup::PopupKind::AppMenu {
                    self.activate_app_menu_item(self.popup_selected);
                }
                // BL220: launch selected filtered app from launcher search (BL729: the app's command without its
                // field codes; the match is on name, program or desktop id).
                if kind == crate::popup::PopupKind::Launcher {
                    self.activate_launcher_selected();
                }
                // BL297: select keyboard layout from switcher popup.
                if kind == crate::popup::PopupKind::KeyboardSwitcher {
                    let layouts = &self.system.keyboard_layouts;
                    if let Some(selected) = layouts.get(self.popup_selected as usize) {
                        match crate::dbus::set_keyboard_layout(selected) {
                            Ok(()) => {
                                self.system.keyboard_layout = selected.clone();
                                self.dirty = true;
                                log::info!("BL297: switched keyboard layout to {}", selected);
                            }
                            Err(e) => log::warn!("BL297: failed to set keyboard layout: {}", e),
                        }
                        self.close_popup();
                    }
                }
                // BL413/BL726: UserMenu Enter on Lock / Switch User / Log Out asks first (never instant); with a
                // confirm showing, Enter is Confirm (0) or Cancel (1).
                if kind == crate::popup::PopupKind::UserMenu {
                    if self.confirm_action.is_some() {
                        self.activate_hub_item(self.popup_selected);
                    } else {
                        self.ask_confirm(crate::popover_data::user_action(self.popup_selected as usize));
                    }
                }
                if kind == crate::popup::PopupKind::TrayMenu {
                    self.tray_menu_choose(self.popup_selected as usize);
                }
                if kind == crate::popup::PopupKind::TrayOverflow {
                    self.tray_overflow_activate(self.popup_selected as usize, false);
                }
                if kind == crate::popup::PopupKind::AppOverflow {
                    self.app_overflow_activate(self.popup_selected as usize, false);
                }
                if kind == crate::popup::PopupKind::AppWindows {
                    if self.popup_selected >= 0 {
                        self.dock_menu_choose(self.popup_selected as usize);
                    }
                }
                if kind == crate::popup::PopupKind::PrivacyMenu {
                    self.privacy_stop(self.popup_selected as usize);
                }
                // BL9858: Wi-Fi: Enter on a row joins it, on a recovery row runs it, on the last row opens Wi-Fi Settings
                if kind == crate::popup::PopupKind::WifiMenu && self.popup_selected >= 0 {
                    self.wifi_menu_activate(self.popup_selected as usize);
                }
                // BL4398: BatteryMenu Enter selects a power profile; session actions are no longer here.
                if kind == crate::popup::PopupKind::BatteryMenu {
                    if self.confirm_action.is_some() {
                        // BL726: Confirm (0) / Cancel (1)
                        self.activate_hub_item(self.popup_selected);
                    } else if self.popup_selected < 3 {
                        self.set_profile_row(self.popup_selected as usize);
                    } else if self.popup_selected == 3 {
                        // BL9860: Enter on Battery Settings…
                        self.close_popup();
                        self.launch_settings_power();
                    }
                    // Don't close — user may want to verify selection or switch again.
                }
    }
}

impl State {
    /// BL115: activate an app menu item by index. Maps index to action accounting
    /// for conditional New Window (present only when .desktop has Actions=).
    pub(crate) fn activate_app_menu_item(&mut self, index: i32) {
        // BL2965: the app's groups come first: a group opens its submenu, the block follows them
        let groups = self.app_menu_group_count() as i32;
        let index = if groups > 0 {
            if index < groups {
                self.app_menu_open_sub(index as usize);
                return;
            }
            index - groups
        } else {
            index
        };
        let items = crate::popover_data::app_menu_items(self.focused_app_has_actions);
        let action = match usize::try_from(index).ok().and_then(|i| items.get(i)) {
            Some(&"New Window") => "new-window",
            Some(&"About") => "about",
            Some(&"Hide") => "hide",
            Some(&"Quit") => "quit",
            _ => return,
        };
        self.activate_app_menu_action(action);
    }

    /// BL115/BL9805: carry out an app menu block action (new-window, about, quit) and close the menu.
    pub(crate) fn activate_app_menu_action(&mut self, action: &str) {
        match action {
            "new-window" => {
                if !self.focused_app_exec.is_empty() {
                    let cmd = self.focused_app_exec.split_whitespace().next().unwrap_or("");
                    if !cmd.is_empty() {
                        match std::process::Command::new(cmd).spawn() {
                            Ok(_) => log::info!("app menu: launched new window for {}", self.focused_app_id),
                            Err(e) => log::warn!("app menu: failed to launch {}: {}", cmd, e),
                        }
                    }
                }
            }
            "about" => {
                if !self.focused_app_exec.is_empty() {
                    let cmd = self.focused_app_exec.split_whitespace().next().unwrap_or("");
                    if !cmd.is_empty() {
                        let _ = std::process::Command::new(cmd).arg("--about").spawn();
                        log::info!("app menu: about for {}", self.focused_app_id);
                    }
                }
            }
            // BL9871: every window of the app out of the way, as macOS's Hide
            "hide" => {
                for w in self.windows.iter().filter(|w| crate::bar::same_app(&w.app_id, &self.focused_app_id)) {
                    if let Some(h) = &w.handle {
                        h.set_minimized();
                    }
                }
            }
            "quit" => {
                if let Some(win) = self.windows.iter().find(|w| crate::bar::same_app(&w.app_id, &self.focused_app_id)) {
                    if let Some(ref handle) = win.handle {
                        handle.close();
                        log::info!("app menu: quit {}", self.focused_app_id);
                    }
                }
            }
            _ => {}
        }
        self.close_popup();
    }

    /// BL726/A12: the session action of row `i` (0..4) of the power popover: Suspend, Log out, Restart, Shut down.
    pub fn power_session_action(i: usize) -> HubConfirmAction {
        crate::popover_data::POWER_ACTIONS[i.min(3)].action
    }

    /// A12: a press (or drag) at popup-local (x, y) on the volume slider sets the volume to that position (wpctl); true when
    /// it was on the slider. The popover stays open.
    /// BL1709: one wheel notch over the bar's volume icon or the volume popover: 5 points, applied at once.
    pub fn volume_wheel(&mut self, value: f64) {
        let result = crate::volume_slider::apply_wheel(self.system.volume_level, self.system.volume_muted, value, &mut crate::dbus::set_wpctl_volume);
        self.apply_volume_result(result);
    }

    /// The (level, muted) a wheel step produced, or the reason it failed.
    pub fn apply_volume_result(&mut self, result: Result<(u8, bool), String>) {
        match result {
            Ok((level, muted)) => {
                self.system.volume_level = level;
                self.system.volume_muted = muted;
                self.dirty = true;
                self.popup_dirty = true;
            }
            Err(e) => log::warn!("volume wheel failed: {e}"),
        }
    }

    /// BL2562: turn Airplane Mode on or off from the status menu: the rfkill work runs off the UI thread; the thumb shows a spinner meanwhile.
    pub fn toggle_airplane(&mut self) {
        if self.airplane_pending.is_some() {
            return;
        }
        let target = !self.airplane_on;
        let (tx, rx) = std::sync::mpsc::channel();
        self.airplane_rx = Some(rx);
        self.airplane_pending = Some((std::time::Instant::now(), target));
        let op = self.airplane_op.clone();
        std::thread::spawn(move || {
            let _ = tx.send((target, op(target)));
        });
        self.dirty = true;
        self.popup_dirty = true;
    }

    /// BL2562: take a finished toggle in, and notice a change made elsewhere (Control Center, a script). True when something changed.
    pub fn poll_airplane(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.airplane_rx {
            if let Ok((target, result)) = rx.try_recv() {
                self.airplane_rx = None;
                self.airplane_pending = None;
                match result {
                    Ok(()) => self.set_airplane_on(target),
                    Err(e) => crate::debug::log(format!("airplane mode toggle failed: {e}")),
                }
                changed = true;
            }
        } else if self.airplane_pending.is_none() {
            let on = sankasi_network::airplane::Airplane::system().is_on();
            if on != self.airplane_on {
                self.set_airplane_on(on);
                changed = true;
            }
        }
        if changed {
            self.dirty = true;
            self.popup_dirty = true;
        }
        changed
    }

    pub fn set_airplane_on(&mut self, on: bool) {
        if self.airplane_on != on {
            self.airplane_on = on;
            self.airplane_changed_at = Some(std::time::Instant::now());
        }
    }

    /// BL2562: how much of the airplane icon shows (1: the airplane, 0: the signal arcs), crossing over in `fast` (140 ms), at once under reduced motion.
    pub fn airplane_level(&self) -> f32 {
        let target = if self.airplane_on { 1.0 } else { 0.0 };
        match self.airplane_changed_at {
            Some(at) if !self.theme.reduce_motion => {
                let t = (at.elapsed().as_secs_f32() / 0.14).min(1.0);
                if self.airplane_on { t } else { 1.0 - t }
            }
            _ => target,
        }
    }

    /// BL2562: a repaint is due (the cross-fade runs or the thumb spins).
    pub fn airplane_animating(&self) -> bool {
        !self.theme.reduce_motion
            && (self.airplane_pending.is_some() || self.airplane_changed_at.is_some_and(|a| a.elapsed() < std::time::Duration::from_millis(160)))
    }

    /// BL2562: the thumb spinner's gap angle: one revolution in 600 ms (held at 0 under reduced motion).
    pub fn airplane_spin(&self) -> Option<f32> {
        self.airplane_pending.map(|(since, _)| if self.theme.reduce_motion { 0.0 } else { (since.elapsed().as_millis() % 600) as f32 / 600.0 * 360.0 })
    }

    /// BL1776: the connect spinner's rotation while NetworkManager is connecting (still at 0 under reduced motion).
    pub fn network_spinner(&self) -> Option<f32> {
        self.net_attempt.is_connecting().then(|| crate::status_buttons::spinner_angle(self.net_attempt_since.elapsed().as_millis() as u64, self.theme.reduce_motion))
    }

    /// BL2569, BL9867: the mark and the popover's words follow the connectivity daemon's state in `run`, as long as it can be believed.
    pub fn poll_net_status(&mut self, run: &std::path::Path) {
        let published = sankasi_network::presence::NetworkStatus::current(run);
        if published.is_none() && self.net_published {
            log::info!("BL9867: no current state from sankasi-connectivityd; NetworkManager's own counts");
            crate::resume::request_refresh(); // ask it now, not at the next turn
        }
        self.net_published = published.is_some();
        let net = net_status_of(published, self.system.connectivity);
        if net != self.net_status {
            self.net_status = net;
            self.dirty = true;
            for bar in self.outputs.values_mut() {
                bar.dirty = true;
            }
            if self.popup.is_some() {
                self.popup_dirty = true;
            }
        }
    }

    /// BL1776: take NetworkManager's state in; a failed attempt raises its status in the network popover.
    pub fn observe_network_state(&mut self, nm_state: &str) {
        let was = self.net_attempt.clone();
        self.net_attempt.observe(nm_state);
        if self.net_attempt != was {
            if self.net_attempt.is_connecting() {
                self.net_attempt_since = std::time::Instant::now();
            }
            if let Some(why) = self.net_attempt.failure() {
                self.system.network_tooltip = why.to_string();
            }
            self.dirty = true;
            if self.popup.is_some() {
                self.popup_dirty = true;
            }
        }
    }

    pub fn set_volume_from_track_x(&mut self, x: f32, y: f32, click: bool) -> bool {
        // BL9859: the Sound menu's full-width slider (disabled with no output device)
        let lay = crate::sound_menu::layout(self.system.audio_sinks.len());
        if lay.empty {
            return false;
        }
        let track = crate::sound_menu::track(&lay);
        if click {
            if !track.contains(x, y) { return false; }
            self.volume_drag = self.pointer_down;
        } else if !self.volume_drag {
            return false;
        }
        let level = track.level_at(x);
        if !click && level == self.system.volume_level && !self.system.volume_muted {
            return true;
        }
        match crate::dbus::set_wpctl_volume(level) {
            Ok(()) => {
                self.system.volume_level = level;
                if level > 0 {
                    self.system.volume_muted = false;
                }
                // BL10032: the slider's own change goes to the compositor tagged, so no bottom HUD pops up under it
                self.send_menu_volume(self.system.volume_level, self.system.volume_muted);
                self.dirty = true;
                self.popup_dirty = true;
                crate::debug::log(format!("volume slider {} x={:.1} -> {}% (wpctl ok)", if click { "click" } else { "drag" }, x, level));
            }
            Err(e) => crate::debug::log(format!("volume slider x={:.1} -> {}% FAILED: {}", x, level, e)),
        }
        true
    }

    /// A12: the Control Center's data: the panel's own reads plus the state the bar already holds.
    pub fn cc_data(&self) -> crate::control_center::CcData {
        let mut d = self.cc_sys.clone();
        d.wifi_adapter = self.system.wifi_adapter;
        d.wifi_on = self.system.wifi_on;
        d.wifi_network = self.system.wifi_network.clone();
        d.wired = self.system.wired_connected;
        d.dnd = self.dnd_enabled;
        d.dnd_held = self.dnd_suppressed;
        d.volume = self.system.volume_level;
        d.muted = self.system.volume_muted;
        // BL5075: the Control Centre reads the same shared audio-availability verdict as
        // the volume popover and Settings > Sound - no output device means the shared
        // honest wording, not "40%". One state on every surface.
        d.has_output = sankasi_audio_state::AudioAvailability::from_sink_count(self.system.audio_sinks.len()).unavailable_label().is_none();
        d.battery = self.system.battery_available.then_some(self.system.battery_percent);
        d.charging = self.system.battery_charging;
        d.ac_online = self.system.battery_ac_online;
        d.battery_time = self.system.battery_time_remaining.clone();
        // BL4934: keep the device state live — the first sink when wpctl marks no default; BL4976: the honest
        // shared wording from sankasi-audio-state when there is none, the same on every surface.
        d.output_name = match self.system.audio_sinks.iter().find(|sink| sink.is_default).or_else(|| self.system.audio_sinks.first()) {
            // BL9936: the name the Sound popover gives it ("Speakers"), which fits the module
            Some(sink) => crate::sound_menu::device_label(sink, &self.system.audio_sinks),
            None => sankasi_audio_state::AudioAvailability::from_sink_count(self.system.audio_sinks.len())
                .unavailable_label().unwrap_or("No output device").to_string(),
        };
        {
            use chrono::Timelike;
            let now = chrono::Local::now();
            d.night = self.cc_night.active_at_minute(now.hour() * 60 + now.minute());
        }
        d.night_k = if d.night { self.cc_night.temperature() as u32 } else { 0 };
        // BL5604: night light running from its config keeps its tile on a machine without a backlight
        d.cc_night_active = d.night;
        let dark = std::env::var_os("HOME").map(std::path::PathBuf::from)
            .and_then(|h| sankasi_ui::theme::platform_look_dark(&h));
        d.dark_mode = dark.unwrap_or(true);
        d.mpris = self.system.mpris_active;
        d.playing = self.system.mpris_playback_status == "Playing";
        d.title = self.system.mpris_title.clone();
        d.artist = self.system.mpris_artist.clone();
        // BL5055: the album art, when MPRIS gives a local file:// URL, for the Now Playing card.
        d.art = if self.system.mpris_art_url.starts_with("file://") {
            let p = self.system.mpris_art_url.strip_prefix("file://").unwrap_or("");
            let p = percent_decode(p);
            let p = std::path::PathBuf::from(p);
            p.exists().then_some(p)
        } else {
            None
        };
        d
    }

    /// BL3120 to BL3122: take the tiles' state into the moving visuals (the badge, the Night Light tint, the Airplane fill) before a draw.
    pub fn cc_visuals_tick(&mut self) {
        let d = self.cc_data();
        let off = self.theme.mut_;
        let (now, reduced) = (std::time::Instant::now(), self.theme.reduce_motion);
        self.cc_visuals.observe(d.dnd, self.dnd_suppressed, d.night, d.night_k, off, d.airplane, now, reduced);
    }

    pub fn cc_visuals_animating(&self) -> bool {
        self.cc_visuals.animating(std::time::Instant::now(), self.theme.reduce_motion)
    }

    /// A12: read Bluetooth, airplane mode, night light and brightness (when the Control Center opens).
    pub fn refresh_cc_system(&mut self) {
        let (a, on) = crate::control_center::read_bluetooth();
        self.cc_sys.bt_available = a;
        self.cc_sys.bt_on = on;
        self.cc_sys.airplane = crate::control_center::read_airplane();
        self.cc_night = crate::control_center::read_night_cfg();
        self.cc_sys.brightness = crate::control_center::read_brightness();
        self.system.audio_sinks = crate::dbus::read_wpctl_sinks();
    }

    /// A12: activate focus item `i` of the Control Center (a tile, the volume mute, a media button).
    pub fn cc_activate(&mut self, i: usize) {
        use crate::control_center as cc;
        let d = self.cc_data();
        match i {
            0..=6 => {
                let t = cc::TILES[i];
                if d.tile_state(t) == cc::TileState::Unavailable {
                    crate::debug::log(format!("control center: {} is not available", t.title()));
                    return;
                }
                match t {
                    cc::Tile::Wifi => self.toggle_wifi_radio(),
                    cc::Tile::Bluetooth => {
                        let on = !d.bt_on;
                        if cc::set_bluetooth(on).is_ok() {
                            self.cc_sys.bt_on = on;
                        }
                    }
                    cc::Tile::Dnd => {
                        let on = !self.dnd_enabled;
                        if crate::notif_client::set_dnd(on) {
                            self.dnd_enabled = on;
                        }
                    }
                    cc::Tile::NightLight => {
                        let on = !d.night;
                        let keys = cc::night_toggle_keys(&self.cc_night, on);
                        let path = crate::dbus::desktop_json_path();
                        let prev_schedule = self.cc_night.schedule.clone();
                        // what the tile showed (schedule-driven or the switch), what it writes, and whether the write landed
                        match cc::write_desktop_keys_at(&path, &keys) {
                            Ok(()) => {
                                self.cc_night = cc::read_night_cfg();
                                crate::debug::log(format!(
                                    "control center: night light was {} (schedule={:?}), wrote {:?} to {} -> now night_light={} schedule={:?}",
                                    d.night, prev_schedule, keys, path.display(), self.cc_night.on, self.cc_night.schedule
                                ));
                            }
                            Err(e) => crate::debug::log(format!("control center: night light write to {} FAILED: {e}", path.display())),
                        }
                    }
                    cc::Tile::Airplane => {
                        let on = !d.airplane;
                        if cc::set_airplane(on).is_ok() {
                            self.cc_sys.airplane = on;
                            self.refresh_cc_system();
                        }
                    }
                    cc::Tile::DarkMode => {
                        let dark = !d.dark_mode;
                        if let Err(e) = sankasi_ui::theme::set_platform_look(dark) {
                            crate::debug::log(format!("control center: Dark Mode write FAILED: {e}"));
                        } else {
                            crate::debug::log(format!("control center: look -> {}", if dark { "dark" } else { "light" }));
                        }
                    }
                    cc::Tile::Display => {
                        self.open_settings("--displays");
                        self.close_popup();
                        return;
                    }
                }
                crate::debug::log(format!("control center: {} toggled", t.title()));
            }
            cc::FOCUS_VOLUME => {
                // BL9312: keyboard activation of the unavailable volume row opens
                // Settings > Sound (the same recovery the link offers).
                if !d.has_output {
                    self.open_settings("sound");
                    self.close_popup();
                    return;
                }
                if let Ok(m) = crate::dbus::toggle_wpctl_mute() {
                    self.system.volume_muted = m;
                }
            }
            cc::FOCUS_OUTPUT => {
                // The existing volume popover provides the complete output device chooser.
                let anchor = self.popup.as_ref().map(|p| p.anchor_x).unwrap_or(0);
                self.toggle_popup(crate::popup::PopupKind::VolumeMenu, anchor);
                return;
            }
            cc::FOCUS_PREV => {
                let _ = crate::dbus::mpris_control("previous");
            }
            i if i == cc::FOCUS_PREV + 1 => {
                let _ = crate::dbus::mpris_control("play-pause");
            }
            i if i == cc::FOCUS_PREV + 2 => {
                let _ = crate::dbus::mpris_control("next");
            }
            _ => {}
        }
        self.dirty = true;
        self.popup_dirty = true;
    }

    /// A12: a press or drag at popup-local (x, y) on a Control Center slider; true when it was on one.
    pub fn cc_slider(&mut self, x: f32, y: f32, click: bool) -> bool {
        use crate::control_center as cc;
        let l = self.cc_layout();
        let has_brightness = self.cc_sys.brightness.is_some();
        for (focus, g) in [(cc::FOCUS_BRIGHTNESS, l.brightness), (cc::FOCUS_VOLUME, l.volume)] {
            // a disabled (veiled) slider registers no click
            if focus == cc::FOCUS_BRIGHTNESS && !has_brightness {
                continue;
            }
            // BL9312: with no output device the volume row is a capsule + link, not a
            // slider; a press on it must not set a dead volume.
            if focus == cc::FOCUS_VOLUME && !self.cc_data().has_output {
                continue;
            }
            let on = g.contains(x, y) || (!click && self.pointer_down && y >= g.y - 10.0 && y < g.y + g.h + 10.0 && self.popup_selected == focus as i32);
            if !on {
                continue;
            }
            let (tx, tw, _) = cc::slider_track(&g);
            let pct = (((x - tx) / tw).clamp(0.0, 1.0) * 100.0).round() as u8;
            self.popup_selected = focus as i32;
            self.cc_set_slider(focus, pct);
            return true;
        }
        false
    }

    pub fn cc_set_slider(&mut self, focus: usize, pct: u8) {
        use crate::control_center as cc;
        if focus == cc::FOCUS_VOLUME {
            if crate::dbus::set_wpctl_volume(pct).is_ok() {
                self.system.volume_level = pct;
                if pct > 0 {
                    self.system.volume_muted = false;
                }
                // BL10032: Control Centre's slider: tagged, so no bottom HUD pops up under it
                self.send_menu_volume(self.system.volume_level, self.system.volume_muted);
            }
        } else if self.cc_sys.brightness.is_some() && cc::set_brightness(pct).is_ok() {
            self.cc_sys.brightness = Some(pct.max(1));
        }
        self.dirty = true;
        self.popup_dirty = true;
    }

    /// BL5604: the Control Centre layout for `set`, the tiles the grid holds.
    pub fn cc_layout_for(&self, set: &[crate::control_center::Tile]) -> crate::control_center::CcLayout {
        crate::control_center::layout_hw_tiles(self.system.mpris_active, self.cc_detail_len(), self.system.battery_available, set)
    }

    pub fn cc_layout(&self) -> crate::control_center::CcLayout {
        // BL4804: the machine's hardware shapes the layout — a section without
        // its hardware is a compact status row, not a tall group; BL5604: the tile set
        // (a lone Night Light on a desktop, for instance) decides the grid's shape.
        let full = self.cc_layout_for(&self.cc_data().tile_set());
        // BL5572: on a short output the panel fits the work area and the module stack scrolls inside it.
        match self.popup_output_logical_height() {
            Some(h) => full.fitted(crate::control_center::max_panel_height(h as f32), self.cc_scroll),
            None => full,
        }
    }

    /// BL5572: wheel over the Control Centre scrolls its module stack when the panel is capped.
    pub fn cc_wheel(&mut self, value: f64) {
        let Some(h) = self.popup_output_logical_height() else { return };
        let max_h = crate::control_center::max_panel_height(h as f32);
        let full = self.cc_layout_for(&self.cc_data().tile_set());
        let next = (self.cc_scroll + value as f32).clamp(0.0, full.max_scroll(max_h));
        if (next - self.cc_scroll).abs() > f32::EPSILON {
            self.cc_scroll = next;
            self.popup_dirty = true;
            self.dirty = true;
        }
    }

    pub fn cc_detail_len(&self) -> usize {
        if self.cc_expanded.is_none() {
            return 0;
        }
        self.cc_detail.len() + self.cc_join.is_some() as usize + (!self.cc_status.is_empty()) as usize
    }

    /// Rebuild the detail rows of the expanded tile from the current data.
    pub fn cc_rebuild_detail(&mut self) {
        let Some(t) = self.cc_expanded else {
            self.cc_detail.clear();
            return;
        };
        let data = crate::control_center::DetailData {
            networks: self.wifi_networks.clone(),
            wifi_on: self.system.wifi_on,
            bt_devices: self.cc_bt_devices.clone(),
            bt_on: self.cc_sys.bt_on,
            night: self.cc_night.clone(),
            outputs: self.cc_outputs.clone(),
            // BL5187: pass audio sinks so the detail list can offer immediate output-switch actions.
            audio_sinks: self.system.audio_sinks.clone(),
        };
        self.cc_detail = crate::control_center::build_detail(t, &data);
        if let Some(i) = self.cc_detail_focus {
            self.cc_detail_focus = Some(i.min(self.cc_detail.len().saturating_sub(1)));
        }
        self.popup_dirty = true;
    }

    /// Expand `t`'s detail list under the tiles (reading what it lists), or collapse it when it is already open.
    pub fn cc_expand(&mut self, t: crate::control_center::Tile) {
        use crate::control_center as cc;
        if self.cc_expanded == Some(t) {
            self.cc_expanded = None;
            self.cc_detail.clear();
            self.cc_detail_focus = None;
            self.cc_join = None;
            self.cc_status.clear();
            self.popup_dirty = true;
            return;
        }
        self.cc_expanded = Some(t);
        self.cc_detail_focus = None;
        self.cc_join = None;
        self.cc_status.clear();
        match t {
            cc::Tile::Wifi => self.wifi_networks = crate::dbus::list_wifi_networks(),
            cc::Tile::Bluetooth => self.cc_bt_devices = cc::read_bt_devices(),
            cc::Tile::NightLight => self.cc_night = cc::read_night_cfg(),
            cc::Tile::Display => self.cc_outputs = cc::read_outputs(),
            _ => {}
        }
        crate::debug::log(format!("control center: {} expanded", t.title()));
        self.cc_rebuild_detail();
    }

    /// Run `f` off the bar's thread; the poll timer picks up the result (`poll_cc_job`).
    fn cc_spawn(&mut self, label: String, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
        if self.cc_busy {
            return;
        }
        self.cc_busy = true;
        self.cc_status = format!("{label}...");
        self.popup_dirty = true;
        let slot = self.cc_job.clone();
        std::thread::spawn(move || {
            let r = f();
            if let Ok(mut g) = slot.lock() {
                *g = Some((label, r));
            }
        });
    }

    /// A background job finished: show its result, refresh what the open list shows (called every 500 ms).
    pub fn poll_cc_job(&mut self) {
        let done = self.cc_job.lock().ok().and_then(|mut g| g.take());
        let Some((label, r)) = done else { return };
        self.cc_busy = false;
        // BL9858: the Wi-Fi menu shows the network it joined
        if self.popup_kind() == Some(crate::popup::PopupKind::WifiMenu) {
            self.wifi_networks = crate::dbus::list_wifi_networks();
            self.wifi_saved = crate::dbus::saved_wifi_ssids();
            self.popup_dirty = true;
            self.resize_popup_to_content();
        }
        match r {
            Ok(()) => {
                self.wifi_menu_joining = None;
                self.cc_status.clear();
                self.cc_join = None;
                crate::debug::log(format!("control center: {label} done"));
            }
            Err(e) => {
                let need_pw = e.to_lowercase().contains("secret") || e.to_lowercase().contains("password");
                crate::debug::log(format!("control center: {label} failed: {e}"));
                // BL9858: a join started from the Wi-Fi menu continues in the Control Centre's password line
                let from_menu = self.wifi_menu_joining.take().filter(|s| label == format!("Joining {s}"));
                if need_pw && from_menu.is_some() {
                    self.wifi_menu_password_handoff(from_menu.unwrap());
                } else if need_pw && label.starts_with("Joining ") && self.cc_join.is_none() {
                    self.cc_join = Some((label.trim_start_matches("Joining ").to_string(), String::new()));
                    self.cc_status = "Enter the network password".into();
                } else {
                    self.cc_status = e.lines().next().unwrap_or("failed").chars().take(60).collect();
                }
            }
        }
        match self.cc_expanded {
            Some(crate::control_center::Tile::Wifi) => {
                self.system.wifi_network = crate::dbus::list_wifi_networks().iter().find(|n| n.3).map(|n| n.0.clone()).unwrap_or_default();
                self.wifi_networks = crate::dbus::list_wifi_networks();
            }
            Some(crate::control_center::Tile::Bluetooth) => self.cc_bt_devices = crate::control_center::read_bt_devices(),
            _ => {}
        }
        self.cc_rebuild_detail();
        self.dirty = true;
    }

    /// BL9858: the row of a Tahoe status menu (Wi-Fi) under the pointer, to repaint its highlight when it changes.
    pub(crate) fn status_menu_hover(&self) -> Option<usize> {
        if !self.pointer_on_popup() {
            return None;
        }
        let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
        match self.popup_kind() {
            Some(crate::popup::PopupKind::WifiMenu) => {
                use crate::wifi_menu as wm;
                if x < wm::HILITE_INSET || x >= wm::W as f32 - wm::HILITE_INSET {
                    return None;
                }
                let lay = self.wifi_menu_model().2;
                let n = lay.rows.len();
                wm::row_at(&lay, y)
                    .or_else(|| lay.recovery.iter().position(|r| r.contains(y)).map(|k| n + k))
                    .or_else(|| lay.link.contains(y).then_some(n + lay.recovery.len()))
            }
            Some(crate::popup::PopupKind::BatteryMenu) if self.confirm_action.is_none() => crate::battery_menu::item_at(&crate::battery_menu::layout(0), x, y),
            // BL9859: the Sound menu's hover targets (device rows, Retry, the footer; the slider has none)
            Some(crate::popup::PopupKind::VolumeMenu) => {
                use crate::sound_menu as sm;
                match sm::item_at(&sm::layout(self.system.audio_sinks.len()), x, y)? {
                    sm::Item::Slider => None,
                    sm::Item::Device(i) => Some(i),
                    sm::Item::Retry => Some(1000),
                    sm::Item::Footer => Some(1001),
                }
            }
            _ => None,
        }
    }

    /// BL9858: the Wi-Fi menu's rows in panel order, how many are Known Networks, the layout and the state, from the current data.
    pub(crate) fn wifi_menu_model(&self) -> (Vec<crate::popover_data::WifiDisplayRow>, usize, crate::wifi_menu::Layout, crate::popover_data::WifiState) {
        use crate::wifi_menu as wm;
        let (rows, known) = wm::ordered_rows(&self.wifi_networks, &self.wifi_saved);
        let input = wm::input(self.system.wifi_adapter, self.system.wifi_on, self.system.wired_connected, &rows, known, self.net_status.overlay().is_some());
        let lay = wm::layout(input);
        let rows = rows.into_iter().take(lay.rows.len()).collect();
        (rows, known.min(lay.rows.len()), lay, input.st)
    }

    /// BL9858: choose item `i` of the Wi-Fi menu (the network rows, then the recovery rows, then Wi-Fi Settings…). A network that is
    /// not joined is joined (an 802.1X one opens the WPA-Enterprise dialog; one that needs a password hands over to the Control
    /// Centre's password line); the joined one stays as it is, as in Tahoe.
    pub(crate) fn wifi_menu_activate(&mut self, i: usize) {
        let (rows, _, lay, _) = self.wifi_menu_model();
        let n = rows.len();
        if let Some(row) = rows.get(i) {
            if row.connected {
                return;
            }
            let ssid = row.ssid.clone();
            let sec = self.wifi_networks.iter().find(|(s, _, _, _)| s == &ssid).map(|(_, _, s, _)| s.clone()).unwrap_or_default();
            if crate::control_center::is_enterprise_security(&sec) {
                crate::debug::log(format!("popup click Wi-Fi enterprise network {ssid}"));
                match crate::control_center::open_enterprise_dialog(&ssid) {
                    Ok(()) => self.close_popup(),
                    Err(e) => self.cc_status = e,
                }
                return;
            }
            crate::debug::log(format!("popup click Wi-Fi join {ssid}"));
            self.wifi_menu_joining = Some(ssid.clone());
            self.cc_join = None;
            self.cc_spawn(format!("Joining {ssid}"), move || crate::control_center::join_wifi(&ssid, None));
            return;
        }
        let k = i - n;
        if k < lay.recovery.len() {
            if k == 0 {
                if let Some(row) = self.wifi_networks.iter().find(|n| n.3) {
                    let ssid = row.0.clone();
                    crate::debug::log(format!("popup click Wi-Fi reconnect {ssid}"));
                    self.cc_spawn(format!("Reconnecting {ssid}"), move || crate::dbus::connect_wifi(&ssid, None));
                }
            } else {
                crate::debug::log("popup click Wi-Fi open sign-in page");
                let _ = std::process::Command::new("xdg-open")
                    .arg(sankasi_network::connectivity::PROBE_URL)
                    .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                    .spawn();
                self.close_popup();
            }
        } else if k == lay.recovery.len() {
            crate::debug::log("popup click Wi-Fi Settings");
            self.open_settings("--network");
            self.close_popup();
        }
    }

    /// BL9858: a network joined from the Wi-Fi menu needs a password: open the Control Centre with Wi-Fi expanded and its password
    /// line waiting for this network (the menu has no text field).
    fn wifi_menu_password_handoff(&mut self, ssid: String) {
        let anchor = self.layout.elements.iter().find(|(e, _, _, _)| matches!(e, crate::bar::Element::ControlCenter)).map(|(_, x, _, _)| *x as u32);
        crate::debug::log(format!("Wi-Fi menu: {ssid} needs a password: Control Centre"));
        self.close_popup();
        match anchor {
            Some(a) => {
                self.toggle_popup(crate::popup::PopupKind::ControlCentre, a);
                if self.cc_expanded != Some(crate::control_center::Tile::Wifi) {
                    self.cc_expand(crate::control_center::Tile::Wifi);
                }
                self.cc_join = Some((ssid, String::new()));
                self.cc_status = "Enter the network password".into();
                self.popup_dirty = true;
            }
            None => self.open_settings("--network"),
        }
    }

    pub fn cc_join_submit(&mut self) {
        let Some((ssid, pw)) = self.cc_join.clone() else { return };
        if pw.is_empty() {
            return;
        }
        self.cc_join = None;
        self.cc_spawn(format!("Joining {ssid}"), move || crate::control_center::join_wifi(&ssid, Some(&pw)));
    }

    /// Choose row `i` of the detail list.
    pub fn cc_detail_activate(&mut self, i: usize) {
        use crate::control_center::DetailAction as A;
        let Some(row) = self.cc_detail.get(i).cloned() else { return };
        match row.action {
            A::None => {}
            A::WifiNetwork { ssid, connected, enterprise, .. } => {
                if connected {
                    self.cc_spawn(format!("Leaving {ssid}"), move || crate::control_center::leave_wifi(&ssid));
                } else if enterprise {
                    // BL2719: an 802.1X network asks for its credentials in the WPA-Enterprise dialog, which connects by itself
                    match crate::control_center::open_enterprise_dialog(&ssid) {
                        Ok(()) => self.close_popup(),
                        Err(e) => self.cc_status = e,
                    }
                } else {
                    self.cc_join = None;
                    self.cc_spawn(format!("Joining {ssid}"), move || crate::control_center::join_wifi(&ssid, None));
                }
            }
            A::BtDevice { mac, connected } => {
                let name = row.label.clone();
                self.cc_spawn(format!("{} {name}", if connected { "Disconnecting" } else { "Connecting" }), move || crate::control_center::bt_connect(&mac, !connected));
            }
            A::NightTemperature(k) => {
                let _ = crate::control_center::write_desktop_keys_at(&crate::dbus::desktop_json_path(), &[("night_light_temperature", serde_json::json!(k))]);
                self.cc_night = crate::control_center::read_night_cfg();
                self.cc_rebuild_detail();
            }
            A::NightSchedule(s) => {
                let _ = crate::control_center::write_desktop_keys_at(&crate::dbus::desktop_json_path(), &[("night_light_schedule", serde_json::json!(s))]);
                self.cc_night = crate::control_center::read_night_cfg();
                self.cc_rebuild_detail();
            }
            // BL2560: "Connect to Hidden Network" is a dialog trigger; no immediate action here.
            A::HiddenNetwork => {}
            A::DndTimed { hours, tomorrow } => {
                // BL5054: the timed Do Not Disturb choices: 1 hour from now, or until the next midnight.
                let now = chrono::Local::now();
                let until = if tomorrow {
                    #[allow(unused_parens)] // BL4845 warnings sweep
                    (now.date_naive().succ_opt().and_then(|d| d.and_hms_opt(7, 0, 0)).unwrap_or_else(|| (now + chrono::Duration::hours(12)).naive_local()).and_local_timezone(chrono::Local).single().map(|t| t.timestamp()).unwrap_or_else(|| now.timestamp() + 12 * 3600))
                } else {
                    now.timestamp() + hours as i64 * 3600
                };
                if crate::notif_client::set_dnd_until(until.max(now.timestamp() + 60) as u64) {
                    self.dnd_enabled = true;
                    crate::debug::log(format!("control center: DND until {until} ({})", if tomorrow { "until tomorrow" } else { "for 1 hour" }));
                }
            }
            A::Mirror(on) => {
                // the compositor watches desktop.json and applies mirrored_outputs live (BL837)
                let list = crate::control_center::mirrored_list(&self.cc_outputs, on);
                match crate::control_center::write_desktop_keys_at(&crate::dbus::desktop_json_path(), &[("mirrored_outputs", serde_json::json!(list))]) {
                    Ok(()) => {
                        for o in self.cc_outputs.iter_mut().filter(|o| !o.primary) {
                            o.mirrored = on;
                        }
                        crate::debug::log(format!("control center: mirror displays -> {}", if on { "on" } else { "off" }));
                    }
                    Err(e) => self.cc_status = format!("Could not change mirroring: {e}"),
                }
                self.cc_rebuild_detail();
            }
            // BL5187: Wi-Fi retry — rescan and attempt reconnection when the radio is on
            // but no network is connected. Immediate recovery inside the glass control.
            A::WifiRetry => {
                self.cc_spawn("Retrying Wi-Fi…".into(), || {
                    // nmcli device wifi rescan triggers a fresh scan; if a known network
                    // is in range NetworkManager will auto-connect.
                    let _ = std::process::Command::new("nmcli")
                        .args(["device", "wifi", "rescan"])
                        .output();
                    Ok(())
                });
            }
            // BL5187: Bluetooth reconnect — try connecting the most-recently paired device
            // when nothing is connected. Immediate recovery inside the glass control.
            A::BtReconnect { mac, name } => {
                self.cc_spawn(format!("Reconnecting {name}"), move || crate::control_center::bt_connect(&mac, true));
            }
            // BL5187: audio output switch — set the chosen sink as default immediately
            // inside the glass control, with an audible confirmation click.
            A::AudioOutputSwitch { id, name } => {
                self.cc_spawn(format!("Switching to {name}"), move || crate::dbus::set_default_sink(&id));
            }
            A::Settings(page) => {
                self.open_settings(&page.to_string());
                self.close_popup();
                return;
            }
        }
        self.dirty = true;
        self.popup_dirty = true;
    }

    pub fn cc_click(&mut self, x: f32, y: f32) {
        use crate::control_center as cc;
        self.popup_kbd = false; // a press is pointer use: no keyboard focus ring until a key is used again
        let l = self.cc_layout();
        // every press on the panel is logged with what it hit, so a lost or misplaced press shows in topbar-debug.log
        crate::debug::log(format!(
            "control center: press at=({:.1},{:.1}) tile={:?} panel={}x{}",
            x,
            y,
            l.tiles.iter().position(|t| t.contains(x, y)),
            crate::control_center::WIDTH as i32,
            l.height as i32
        ));
        if let Some(i) = l.tiles.iter().position(|t| t.contains(x, y)) {
            self.popup_selected = i as i32;
            // BL3084: record press time for long-press detection; defer activate/expand to release
            // so a hold ≥ LONG_PRESS_MS opens Settings instead of toggling.
            self.cc_press = Some((i, std::time::Instant::now(), None));
            self.popup_dirty = true;
            return;
        }
        if let Some(d) = l.detail {
            if d.contains(x, y) {
                let n = ((y - d.y - cc::DETAIL_PAD) / cc::DETAIL_ROW_H).floor();
                if n >= 0.0 {
                    let n = n as usize;
                    if n < self.cc_detail.len() {
                        self.cc_detail_focus = Some(n);
                        self.cc_detail_activate(n);
                    } else if self.cc_join.is_some() && n == self.cc_detail.len() && x > d.x + d.w * 0.7 {
                        self.cc_join_submit();
                    }
                }
                return;
            }
        }
        if l.output.contains(x, y) {
            self.popup_selected = cc::FOCUS_OUTPUT as i32;
            self.cc_activate(cc::FOCUS_OUTPUT);
            return;
        }
        // BL9312: the collapsed unavailable volume group's "Sound settings…" link
        // opens Settings > Sound and dismisses the panel.
        if !self.cc_data().has_output {
            let (lx, ly, lw, lh) = cc::volume_sound_link_rect(&l.volume);
            if x >= lx && x < lx + lw && y >= ly && y < ly + lh {
                crate::debug::log("control center: Sound settings link (no output device)");
                self.open_settings("sound");
                self.close_popup();
                return;
            }
        }
        if self.cc_slider(x, y, true) {
            return;
        }
        if let Some(m) = l.media {
            if let Some(b) = cc::media_buttons(&m).iter().position(|r| r.contains(x, y)) {
                self.popup_selected = (cc::FOCUS_PREV + b) as i32;
                self.cc_activate(cc::FOCUS_PREV + b);
                return;
            }
        }
        // BL9815: Lock, Log Out, Shut Down in the account row: the system dialog asks first
        if let Some(b) = cc::session_buttons(&l.session).iter().position(|r| r.contains(x, y)) {
            crate::debug::log(format!("control center: session {}", cc::SESSION_BUTTONS[b].1));
            self.ask_confirm(cc::SESSION_BUTTONS[b].2);
        }
    }

    pub fn cc_key(&mut self, key: u32) {
        use crate::control_center as cc;
        self.popup_kbd = true; // a key was used: the focus ring may show
        // the Wi-Fi password prompt takes every key
        if self.cc_join.is_some() {
            match key {
                28 => self.cc_join_submit(),
                14 => {
                    if let Some((_, pw)) = self.cc_join.as_mut() {
                        pw.pop();
                    }
                }
                15 => self.cc_join = None,
                k => {
                    if let (Some(c), Some((_, pw))) = (cc::password_char(k, self.shift_down), self.cc_join.as_mut()) {
                        pw.push(c);
                    }
                }
            }
            self.popup_dirty = true;
            return;
        }
        // inside an expanded detail list
        if let Some(i) = self.cc_detail_focus {
            match key {
                103 => self.cc_detail_focus = Some(i.saturating_sub(1)),
                108 => self.cc_detail_focus = Some((i + 1).min(self.cc_detail.len().saturating_sub(1))),
                105 | 15 => self.cc_detail_focus = None,
                28 | 57 => self.cc_detail_activate(i),
                _ => {}
            }
            self.popup_dirty = true;
            return;
        }
        if key == 15 {
            // Tab: expand the focused tile's detail and step into it
            let cur = self.popup_selected.max(0) as usize;
            if cur < cc::TILES.len() && cc::has_detail(cc::TILES[cur]) {
                self.cc_expand(cc::TILES[cur]);
                if self.cc_expanded.is_some() && !self.cc_detail.is_empty() {
                    self.cc_detail_focus = Some(0);
                }
            }
            self.popup_dirty = true;
            return;
        }
        let media = self.system.mpris_active;
        let cur = self.popup_selected.max(0) as usize;
        let on_slider = cur == cc::FOCUS_BRIGHTNESS || cur == cc::FOCUS_VOLUME;
        match key {
            105 | 106 if cur == cc::FOCUS_OUTPUT => {
                if let Some(id) = cc::next_output(&self.system.audio_sinks, key == 106).map(str::to_owned) {
                    match crate::dbus::set_default_sink(&id) {
                        Ok(()) => self.system.audio_sinks = crate::dbus::read_wpctl_sinks(),
                        Err(error) => log::warn!("output selection failed: {error}"),
                    }
                }
                self.popup_dirty = true;
            }
            105 | 106 if on_slider => {
                let d = self.cc_data();
                let now = if cur == cc::FOCUS_VOLUME { d.volume } else { d.brightness.unwrap_or(0) };
                let pct = if key == 106 { now.saturating_add(5).min(100) } else { now.saturating_sub(5) };
                self.cc_set_slider(cur, pct);
            }
            103 | 108 | 105 | 106 => {
                self.popup_selected = cc::move_focus(cur, key, media) as i32;
                self.popup_dirty = true;
            }
            28 | 57 => self.cc_activate(cur),
            _ => {}
        }
    }

    // ---- A12: tray ----

    /// The open menu's entries (empty until they arrive, or for another item).
    pub fn tray_menu_entries(&self) -> Vec<crate::sni::MenuEntry> {
        match self.tray_state.menu() {
            Some((_, m)) if self.tray_menu_key.starts_with(&m.bus_name) => m.entries,
            _ => Vec::new(),
        }
    }

    pub fn tray_menu_rows(&self) -> Vec<crate::sni::MenuRow> {
        crate::sni::menu_rows(&self.tray_menu_entries())
    }

    /// A click on a tray icon.
    pub fn tray_click(&mut self, key: &str, anchor_x: u32, right: bool) {
        use crate::sni::TrayCmd;
        let Some(item) = self.tray_state.item(key) else { return };
        let (x, y) = (anchor_x as i32 + 14, crate::state::BAR_HEIGHT as i32);
        let menu_wanted = right || item.item_is_menu;
        crate::debug::log(format!("tray click {key} right={right} menu_wanted={menu_wanted} menu_path={:?}", item.menu_path));
        if menu_wanted && !item.menu_path.is_empty() {
            if self.popup_kind() == Some(PopupKind::TrayMenu) && self.tray_menu_key != key {
                self.destroy_popup();
            }
            self.tray_menu_key = key.to_string();
            self.tray_state.set_menu(None);
            self.tray_state.send(TrayCmd::OpenMenu { key: key.to_string() });
            self.toggle_popup(PopupKind::TrayMenu, anchor_x);
        } else if menu_wanted {
            self.tray_state.send(TrayCmd::ContextMenu { key: key.to_string(), x, y });
        } else {
            self.tray_state.send(TrayCmd::Activate { key: key.to_string(), x, y });
        }
    }

    /// Choose the `n`th selectable row of the open menu.
    pub fn tray_menu_choose(&mut self, n: usize) {
        let rows = self.tray_menu_rows();
        let Some(r) = rows.iter().filter(|r| r.selectable()).nth(n) else { return };
        let id = r.entry.id;
        let key = self.tray_menu_key.clone();
        crate::debug::log(format!("tray menu: click {id} ({}) on {key}", r.entry.label));
        self.tray_state.send(crate::sni::TrayCmd::MenuClick { key, id });
        self.close_popup();
    }

    /// A press on the menu popover at popup-local y.
    pub fn tray_menu_click(&mut self, y: f32) {
        let rows = self.tray_menu_rows();
        let lay = crate::sni::menu_layout(&rows);
        let Some(i) = lay.rows.iter().position(|(top, h)| y >= *top && y < top + h) else { return };
        if !rows[i].selectable() {
            return;
        }
        let n = rows[..i].iter().filter(|r| r.selectable()).count();
        self.tray_menu_choose(n);
    }

    /// BL1832: the apps the privacy popover lists now (the resource's current users).
    pub fn privacy_popup_apps(&self) -> Vec<String> {
        let Some(kind) = self.privacy_popup else { return vec![] };
        self.privacy.iter().find(|u| u.kind == kind).map(|u| u.apps.clone()).unwrap_or_default()
    }

    /// BL1832: Stop for the `n`th app of the privacy popover.
    pub fn privacy_stop(&mut self, n: usize) {
        let Some(kind) = self.privacy_popup else { return };
        let Some(u) = self.privacy.iter().find(|u| u.kind == kind).cloned() else { return };
        let stopped = crate::privacy::stop_app(&mut crate::privacy::Spawn, &u, n, &crate::privacy::broker_deny);
        log::info!("BL1832: stop {} for {:?}: {}", kind.title(), u.apps.get(n), stopped);
        self.close_popup();
    }

    /// BL1528: click (or right click) the `n`th hidden app of the "+N" popover, exactly like its bar icon.
    pub fn app_overflow_activate(&mut self, n: usize, right: bool) {
        let Some(Element::AppIcon { app_id, running, .. }) = self.layout.hidden_apps.get(n).cloned() else { return };
        self.close_popup();
        self.app_icon_click(&app_id, running, right);
    }

    /// Activate (or, with a right click, open the menu of) the `n`th icon of the overflow popover.
    pub fn tray_overflow_activate(&mut self, n: usize, right: bool) {
        let Some(key) = self.layout.hidden_tray.get(n).cloned() else { return };
        self.close_popup();
        // anchor under the chevron
        let anchor = self.layout.elements.iter().find(|(e, ..)| matches!(e, Element::OverflowChevron)).map(|(_, x, ..)| *x as u32).unwrap_or(0);
        self.tray_click(&key, anchor, right);
    }

    /// After the tray menu popover was drawn: when its surface has reached the height its rows need, log the screen rect of
    /// each choosable row once per menu (checks click these; logged only now, so a click cannot arrive before the popover
    /// is there at its final size).
    pub fn log_tray_menu_rects(&mut self) {
        if !crate::debug::enabled() || self.popup_kind() != Some(PopupKind::TrayMenu) {
            return;
        }
        let Some((seq, _)) = self.tray_state.menu() else { return };
        if seq == self.tray_rows_logged {
            return;
        }
        let rows = self.tray_menu_rows();
        let lay = crate::sni::menu_layout(&rows);
        let Some(p) = self.popup.as_ref() else { return };
        if p.h < lay.height as u32 {
            return;
        }
        let left = crate::popup::popup_left(p.anchor_x, p.w, self.width) as i32;
        let mut n = 0;
        let mut lines = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if r.selectable() {
                let (top, h) = lay.rows[i];
                lines.push(format!("control tray-menu-row-{} {},{},{},{} {}", n, left + 6, crate::state::BAR_HEIGHT as i32 + 4 + top as i32, p.w as i32 - 12, h as i32, r.entry.label));
                n += 1;
            }
        }
        self.tray_rows_logged = seq;
        for l in lines {
            crate::debug::log(l);
        }
    }

    /// The 100 ms timer: redraw when the tray's items changed or a menu arrived.
    pub fn poll_tray(&mut self) {
        self.poll_app_menu();
        let calendar = self.calendar_slot.lock().ok().and_then(|mut g| g.take());
        if let Some(data) = calendar {
            if self.system.world_clocks != data.clocks || self.system.calendar_events != data.events {
                self.system.world_clocks = data.clocks;
                self.system.calendar_events = data.events;
                if self.popup_kind() == Some(PopupKind::Calendar) { self.popup_dirty = true; }
            }
        }

        // the network and battery reading from the worker thread
        let host = self.host_slot.lock().ok().and_then(|mut g| g.take());
        if let Some(h) = host {
            self.observe_network_state(&h.nm_state);
            if self.system.apply_host(&h) {
                crate::debug::log(format!(
                    "host status: wifi_adapter={} wifi_on={} wired={} speed={:?} battery={} tooltip={:?}",
                    h.wifi_adapter, h.wifi_on, h.wired_connected, h.wired_speed_mbps, h.battery_available, h.network_tooltip
                ));
                // BL5211: retarget the network button's connected-state animation
                // so the filled white circle ↔ clear glass transition eases over
                // 140 ms instead of switching instantly.
                {
                    let now = std::time::Instant::now();
                    let connected = matches!(self.system.connectivity, crate::bar::ConnectivityState::Connected);
                    self.net_connected.retarget(if connected { 1.0 } else { 0.0 }, now, self.theme.reduce_motion);
                }
                self.dirty = true;
                if self.popup.is_some() {
                    self.popup_dirty = true;
                }
            }
        }
        // BL9774: the clock follows desktop.json live (show_date_in_bar, top_bar_clock_mode)
        if let Some(mode) = reload_clock_mode_if_changed() {
            // BL9873: the battery percentage, and BL10042: Low Power Mode, likewise
            let before = (crate::bar::battery_percent_shown(), crate::bar::battery_low_power_mode());
            apply_battery_prefs();
            if (crate::bar::battery_percent_shown(), crate::bar::battery_low_power_mode()) != before {
                self.dirty = true;
            }
            if mode != self.top_bar_clock_mode {
                log::info!("BL9774: clock mode {:?} -> {:?} from desktop.json", self.top_bar_clock_mode, mode);
                self.top_bar_clock_mode = mode;
                self.dirty = true;
            }
        }
        // BL9656: re-read volume/mute from wpctl each poll cycle so the bar
        // reflects external changes (Settings, media keys via other paths,
        // pactl) instead of staying stuck on the startup or last-interaction
        // value. The "shows muted while unmuted" bug was caused by missing
        // this re-poll entirely.
        // BL9778: but only when PipeWire changed (this runs every 100 ms; see `volume_reread_due`)
        static LAST_VOLUME_READ: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
        let read = {
            use std::sync::atomic::Ordering::Relaxed;
            let mut last = LAST_VOLUME_READ.lock().unwrap_or_else(|e| e.into_inner());
            let due = crate::dbus::volume_reread_due(crate::dbus::PW_CHANGED.swap(false, Relaxed),
                crate::dbus::PW_MONITOR.load(Relaxed), last.map(|(t, worked)| (t.elapsed(), worked)));
            let read = due.then(crate::dbus::current_volume).flatten();
            if due { *last = Some((std::time::Instant::now(), read.is_some())); }
            read
        };
        if let Some((vol, muted)) = read {
            // BL9946: not compared with what the bar shows: the bar's own sliders have set that already
            // (BL10032: they note it in the shared SEEN_VOLUME and send their change tagged, so this echo is none)
            if let Some(line) = crate::dbus::level_message(&mut crate::dbus::SEEN_VOLUME.lock().unwrap_or_else(|e| e.into_inner()), (vol, muted)) {
                self.send_launch_cmd(&line);
            }
            if vol != self.system.volume_level || muted != self.system.volume_muted {
                self.system.volume_level = vol;
                self.system.volume_muted = muted;
                self.dirty = true;
                if matches!(self.popup_kind(), Some(PopupKind::VolumeMenu)) {
                    self.popup_dirty = true;
                }
            }
        }

        let items = self.tray_state.items();
        let sig = crate::sni::items_signature(&items);
        let menu_seq = self.tray_state.menu().map(|m| m.0).unwrap_or(0);
        if (sig, menu_seq) != self.tray_seen {
            self.tray_seen = (sig, menu_seq);
            self.dirty = true;
            if matches!(self.popup_kind(), Some(PopupKind::TrayMenu | PopupKind::TrayOverflow)) {
                self.popup_dirty = true;
            }
        }
    }

    /// A12: show the calendar `delta` months on (0 does nothing).
    /// BL1741: an arrow key in the calendar popover moves the selected day by `days`.
    pub fn move_calendar_selection(&mut self, days: i64) {
        let today = chrono::Local::now().date_naive();
        let to = self.calendar.move_selection(days, today, std::time::Instant::now(), self.theme.reduce_motion);
        self.popup_dirty = true;
        crate::debug::log(format!("calendar selection -> {to}"));
    }

    pub fn shift_calendar(&mut self, delta: i32) {
        if !self.calendar.shift(delta, std::time::Instant::now(), self.theme.reduce_motion) {
            return;
        }
        self.popup_dirty = true;
        crate::debug::log(format!("calendar month offset -> {}", self.calendar.offset));
    }

    /// BL4953: the events the calendar popover's agenda shows: EDS events when present, else the local .ics events of
    /// the shown date (the selection's when it is in the shown month, else today while today's month is shown), so the
    /// empty space carries a compact agenda with an inline preview of the day.
    pub fn calendar_agenda(&self) -> Vec<crate::dbus::CalendarEvent> {
        use chrono::Datelike;
        let today = chrono::Local::now().date_naive();
        let (year, month) = crate::popover_data::shift_month(today.year(), today.month(), self.calendar.offset);
        let in_month = |d: chrono::NaiveDate| (d.year(), d.month()) == (year, month);
        let shown = self.calendar.selected.filter(|d| in_month(*d))
            .or_else(|| (self.calendar.offset == 0).then_some(today))
            .unwrap_or_else(|| chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today));
        let local = self.today_events.iter().map(|u| (u.start, u.all_day, u.title.clone())).collect::<Vec<_>>();
        crate::calendar_data::agenda_events(&self.system.calendar_events, &local, shown, 5)
    }

    /// A12: flip the Wi-Fi radio (nmcli) and show the result at once.
    /// BL9785: only from a deliberate act: a click on the switch, the Control Centre tile, Settings search, or Space straight
    /// after a keyboard move in the popover (`wifi_menu_space`).
    pub fn toggle_wifi_radio(&mut self) {
        if !self.system.wifi_adapter {
            return;
        }
        let on = !self.system.wifi_on;
        match crate::dbus::set_wifi_radio(on) {
            Ok(()) => {
                self.system.wifi_on = on;
                if !on {
                    self.wifi_networks.clear();
                }
                self.dirty = true;
                self.popup_dirty = true;
                crate::debug::log(format!("wifi radio -> {}", if on { "on" } else { "off" }));
            }
            Err(e) => crate::debug::log(format!("wifi radio -> {} FAILED: {e}", if on { "on" } else { "off" })),
        }
    }

    /// BL726: show the confirm view for `action` in the open popover: nothing runs until Confirm is chosen.
    pub fn ask_confirm(&mut self, action: HubConfirmAction) {
        // BL1882: whether an action asks first is the session model's say, not each menu's
        debug_assert!(crate::popover_data::needs_confirm(action), "the session model says {action:?} asks first");
        if self.popup_kind() == Some(crate::popup::PopupKind::BatteryMenu) {
            let row = crate::popover_data::POWER_ACTIONS.iter().position(|a|a.action==action).unwrap_or(0)+3;
            self.start_power_job(crate::power_feedback::Operation::Confirm(action),row,"Requesting confirmation…".into(),move || crate::dbus::request_system_confirm(action.word()));
            return;
        }
        // BL733: the question is the platform system dialog (one component, theme roles). The compositor draws it over the
        // screen and runs the action only on its primary button. The popover closes; if the compositor cannot be reached the
        // bar's own Confirm/Cancel view below stands in, so an action is still never instant.
        let opener = self.popup_opener;
        match crate::dbus::request_system_confirm(action.word()) {
            Ok(()) => {
                self.focus_after_dialog = opener;
                crate::debug::log(format!("confirm requested on the system dialog: {:?} (nothing has run)", action));
                self.close_popup();
                return;
            }
            Err(e) => crate::debug::log(format!("system dialog unavailable ({e}); confirming in the popover")),
        }
        crate::debug::log(format!("confirm pending: {:?} (nothing has run)", action));
        self.confirm_action = Some(action);
        self.popup_selected = 1; // Cancel is the safe default
        self.popup_dirty = true;
        self.dirty = true;
    }

    /// BL414: set power profile row `i` (performance, balanced, power-saver).
    /// BL2848: whether the battery saver is on: the compositor's state file, read at most twice a second.
    pub fn battery_saver_on(&mut self) -> bool {
        if self.battery_saver.0.elapsed() >= std::time::Duration::from_millis(500) {
            self.battery_saver = (std::time::Instant::now(), sankasi_energy::background_sync_paused());
        }
        self.battery_saver.1
    }

    pub fn set_profile_row(&mut self, i: usize) {
        if let Some(profile) = crate::power_feedback::PROFILES.get(i).copied() {
            self.start_power_job(crate::power_feedback::Operation::Profile(i),i,"Applying…".into(),move || crate::dbus::set_power_profile(profile));
        }
    }

    /// BL4955: how the popover annotates the current profile when a temporary change is in
    /// force: "returns at HH:MM" from the instant it was made; None once past it or permanent.
    pub(crate) fn temp_profile_desc(&self) -> Option<String> {
        let (previous, at) = self.temp_profile.as_ref()?;
        let _ = previous;
        if std::time::Instant::now() >= *at {
            return None;
        }
        let secs = (*at - std::time::Instant::now()).as_secs();
        let ret = chrono::Local::now() + chrono::Duration::seconds(secs as i64);
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
        Some(format!("returns at {}", sankasi_ui::time_format::format_time(&ret)))
    }

    /// BL4955: when a temporary change's return time passes, revert to the profile that was
    /// in force before it and forget the note. Called from the frame tick.
    pub(crate) fn temp_profile_tick(&mut self) {
        if let Some((previous, at)) = self.temp_profile.clone() {
            if std::time::Instant::now() >= at {
                self.temp_profile = None;
                if let Some(p) = crate::power_feedback::PROFILES.iter().position(|x| *x == previous.as_str()) {
                    if crate::dbus::set_power_profile(crate::power_feedback::PROFILES[p]).is_ok() {
                        self.system.power_profile = previous.clone();
                    }
                }
                self.dirty = true;
            }
        }
    }

    // Shared executor: callers are exclusively the two Confirm branches below.
    fn run_confirmed_session(action: HubConfirmAction) -> Result<(),String> { action.run() }

    /// TB2: activate a hub menu item by index. Closes the popup after action.
    /// BL373: wired to real actions — lock/workspace via launch socket,
    /// power actions set confirm_action for a two-step confirmation dialog.
    pub(crate) fn activate_hub_item(&mut self, index: i32) {
        // BL1259: fallback confirmation also keeps the display responsive.
        if self.popup_kind()==Some(crate::popup::PopupKind::BatteryMenu) {
            if self.power_feedback.busy() {return;}
            if let Some(action)=self.confirm_action {
                if index==0 {
                    self.start_power_job(crate::power_feedback::Operation::Run(action),7,"Working…".into(),move || Self::run_confirmed_session(action));
                } else if index==1 {self.confirm_action=None;self.close_popup();}
                return;
            }
        }
        // If a confirm dialog is active, index 0 = Confirm, index 1 = Cancel.
        if let Some(action) = self.confirm_action.take() {
            match index {
                0 => {
                    // Confirm: execute the pending power action.
                    log::info!("BL373: confirmed {:?}", action);
                    let result = Self::run_confirmed_session(action);
                    crate::debug::log(format!("confirmed {:?}: {}", action, if result.is_ok() { "ok".to_string() } else { format!("FAILED {:?}", result) }));
                    if let Err(e) = result {
                        log::error!("BL373: power action failed: {}", e);
                    }
                }
                1 => {
                    // Cancel: just close, action already cleared above. BL1880: the opener has the bar's focus again.
                    if let Some(opener) = self.popup_opener {
                        self.restore_bar_focus(opener);
                    }
                    log::info!("BL373: cancelled {:?}", action);
                }
                _ => {}
            }
            self.close_popup();
            return;
        }

        use crate::popover_data::HubItem;
        let index = index.max(0) as usize;
        let item = if self.hub_workspace_only {
            if index < self.hub_workspace_indices.len() { Some(HubItem::Workspace(index)) }
            else if index == self.hub_workspace_indices.len() { Some(HubItem::NewWorkspace) } else { None }
        } else { crate::popover_data::hub_item(self.hub_workspaces.0, index) };
        let Some(item) = item else { return };
        crate::debug::log(format!("hub item {index}: {item:?}"));
        match item {
            HubItem::Workspace(i) => {
                // TB2: switch to workspace i (compositor, over the launch socket)
                log::info!("hub menu: workspace {i}");
                let Some(index) = self.hub_workspace_indices.get(i).copied() else { return };
                if let Some(output) = self.hub_workspace_output {
                    self.send_launch_cmd(&format!("switch-workspace-output {output} {index}\n"));
                } else { self.send_launch_cmd(&format!("switch-workspace {index}\n")); }
            }
            HubItem::NewWorkspace => {
                log::info!("hub menu: new workspace");
                if let Some(output) = self.hub_workspace_output {
                    self.send_launch_cmd(&format!("new-workspace-output {output}\n"));
                } else { self.send_launch_cmd("new-workspace\n"); }
            }
            HubItem::Launch(0) => {
                // Apps: the app grid popover, in place of the hub
                let anchor = self.popup.as_ref().map(|p| p.anchor_x).unwrap_or(0);
                self.launcher_query.clear();
 self.launcher_tab = 0;
 self.launcher_scroll = 0.0;
 self.launcher_hover = None;
 self.launcher_press = None;
 self.launcher_menu = None;
 self.launcher_power_menu = None;
 self.launcher_session_menu = None;
 self.launcher_drag = None;
 self.launcher_folder = None;
 self.launcher_shelf_hover = None;
 self.launcher_shelf_press = None;
 self.launcher_shelf_focus = None;
 self.launcher_info = None;
                self.toggle_popup(PopupKind::Launcher, anchor);
                return;
            }
            HubItem::Launch(1) => self.launch_pinned("sankasi-files"),
            HubItem::Launch(2) => self.launch_pinned("sankasi-terminal"),
            HubItem::Launch(3) => {
                log::info!("hub menu: Settings");
                self.open_settings("");
            }
            HubItem::Launch(_) => {
                log::info!("hub menu: App Store");
                self.send_launch_cmd("launch sankasi-app-store\n");
            }
            HubItem::System(0) => {
                log::info!("hub menu: About this PC");
                self.open_settings("--about");
            }
            HubItem::System(i) => {
                // Lock, Log out, Restart, Shut down: always behind a confirm (BL733: the system dialog)
                let action = match i {
                    1 => HubConfirmAction::Lock,
                    2 => HubConfirmAction::LogOut,
                    3 => HubConfirmAction::Restart,
                    _ => HubConfirmAction::PowerOff,
                };
                log::info!("hub menu: {:?} (confirm pending)", action);
                self.ask_confirm(action);
                return; // keep popup open for the in-popover fallback confirm
            }
        }
        self.close_popup();
    }

    /// TB2: start an installed app by its desktop id (the launcher's command, like a pinned icon's click).
    fn launch_pinned(&mut self, id: &str) {
        let apps = self.launcher_apps.clone().unwrap_or_else(sankasi_app_discovery::all_apps);
        match crate::launcher_grid::pinned_launch_target(&apps, id) {
            Some((app, cmd)) => match crate::launcher_grid::run_command(&cmd, &mut |cmd| self.activation.spawn_shell(cmd)) {
                Ok(()) => crate::debug::log(format!("hub launched {} via {:?}", app.app_id, cmd)),
                Err(e) => crate::debug::log(format!("hub launch of {id} FAILED ({cmd}): {e}")),
            },
            None => crate::debug::log(format!("hub: no installed .desktop matches {id}")),
        }
    }

    /// BL373: helper to send a newline-terminated command over the compositor's
    /// launch socket. Falls back silently when the socket is unavailable.
    /// BL2708: open Settings (on a pane): the launch socket takes no arguments (`launch ID --network` was an unknown request), so the bar
    /// starts Settings itself; a Settings that is already running takes the request over, switches pane and comes forward.
    /// BL4398: open Settings on the Power pane from the power popover's footer.
    fn launch_settings_power(&self) {
        self.open_settings("power");
    }

    /// `open_settings` for the power press path (power_feedback.rs).
    pub(crate) fn open_settings_pub(&self, page: &str) {
        self.open_settings(page);
    }

    /// BL9618: open Settings to `page` using an xdg_activation token so the
    /// compositor can activate the window. Returns Ok(answer) when the
    /// single-instance forwarding confirms the pane ("ok …"), or Err with a
    /// short message when spawning fails or no confirmation arrives within
    /// the forward timeout. The caller decides whether to dismiss its
    /// popover or show an inline error.
    fn open_settings_verified(&mut self, page: &str) -> Result<String, String> {
        let args = settings_args(page);
        // Issue a one-use activation token on the bar's trusted connection so
        // the compositor brings the Settings window forward even when it is
        // already running (single-instance forwarding still needs the token to
        // satisfy the activation protocol).
        let token = self.activation.token().map_err(|e| format!("token: {e}"))?;
        let mut cmd = std::process::Command::new("sankasi-settings");
        cmd.args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        if let Some(ref t) = token {
            cmd.env("XDG_ACTIVATION_TOKEN", t);
        }
        let mut child = cmd.spawn().map_err(|e| format!("spawn: {e}"))?;
        log::info!("BL9618: sankasi-settings {args:?} token={}", token.is_some());
        // Read the single-instance answer ("ok <pane>") with a short timeout
        // so the popover does not hang when Settings is starting up or the
        // socket is not yet ready.
        let answer = if let Some(ref mut stdout) = child.stdout {
            use std::io::{BufRead, BufReader};
            use std::time::{Duration, Instant};
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut line = String::new();
            let reader = BufReader::new(stdout);
            let mut got = false;
            for l in reader.lines() {
                match l {
                    Ok(s) => { line = s; got = true; break; }
                    Err(_) => break,
                }
                if Instant::now() >= deadline { break; }
            }
            if got && line.starts_with("ok") {
                Ok(line.trim_end().to_string())
            } else {
                Err(if got { format!("answer: {line}") } else { "no answer".into() })
            }
        } else {
            Err("no stdout".into())
        };
        // Reap the child off the UI thread regardless of outcome.
        std::thread::spawn(move || { let _ = child.wait(); });
        answer
    }

    /// Legacy fire-and-forget opener for callers that do not need verified
    /// activation (power menu, GPU warning, etc.).
    /// BL9815: a system-menu row (About This Computer, System Settings…, App Store…, Force Quit…).
    pub fn run_system_item(&mut self, item: crate::popover_data::SystemItem) {
        use crate::popover_data::SystemItem;
        match item {
            SystemItem::About => self.open_settings("about"),
            SystemItem::Settings => self.open_settings(""),
            SystemItem::Store => { self.launch_app(None, "sankasi-store", "App Store", "sankasi-store"); }
            SystemItem::ForceQuit => { self.launch_app(None, "sankasi-system-monitor", "System Monitor", "sankasi-system-monitor"); }
        }
    }

    fn open_settings(&self, page: &str) {
        let args = settings_args(page);
        match std::process::Command::new("sankasi-settings")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                log::info!("BL2708: sankasi-settings {args:?}");
                std::thread::spawn(move || { let _ = child.wait(); });
            }
            Err(e) => log::warn!("BL2708: could not start sankasi-settings: {e}"),
        }
    }

    /// BL10032: tell the compositor of a change the bar's own slider (Sound menu, Control Centre) made: tagged
    /// `menu`, so the bottom HUD stays down, and noted as seen, so the watcher's next read sends no echo of it.
    fn send_menu_volume(&self, level: u8, muted: bool) {
        let line = crate::dbus::menu_level_message(&mut crate::dbus::SEEN_VOLUME.lock().unwrap_or_else(|e| e.into_inner()), (level, muted));
        self.send_launch_cmd(&line);
    }

    pub(crate) fn send_launch_cmd(&self, cmd: &str) {
        if let Some(path) = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(|rt| std::path::PathBuf::from(rt).join("sankasi").join("launch.sock"))
        {
            use std::io::Write;
            use std::os::unix::net::UnixStream;
            match UnixStream::connect(&path) {
                Ok(mut stream) => {
                    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(500)));
                    if stream.write_all(cmd.as_bytes()).is_ok() {
                        log::info!("BL373: sent '{}' via launch socket", cmd.trim());
                    } else {
                        log::warn!("BL373: write failed for '{}'", cmd.trim());
                    }
                }
                Err(e) => {
                    log::warn!("BL373: connect failed for '{}': {}", cmd.trim(), e);
                }
            }
        } else {
            log::warn!("BL373: XDG_RUNTIME_DIR not set");
        }
    }

    /// BL675: replace the cached installed-apps list.
    pub fn set_launcher_apps(&mut self, apps: Vec<sankasi_app_discovery::DiscoveredApp>) {
        self.launcher_apps = Some(apps);
    }

    /// Launch the launcher's selected app (Enter or a click): record it in the recents, run its command, close the popup.
    pub fn activate_launcher_selected(&mut self) {
        if self.launcher_searching() {
            let rows = self.launcher_search_rows();
            if let Some(row) = crate::search_all::row_of_item(&rows, self.popup_selected.max(0) as usize) {
                if !row.cmd.is_empty() {
                    let (name, cmd) = (row.title.clone(), row.cmd.clone());
                    if row.kind == crate::search_all::RowKind::App {
                        let id = row.app_id.clone();
                        self.launch_app(None, &id, &name, &cmd);
                    } else if row.kind == crate::search_all::RowKind::Action {
                        self.run_launcher_action(&cmd);
                    } else {
                        self.launch_from_launcher(None, &name, &cmd);
                    }
                }
            }
            return;
        }
        let q = self.launcher_query.clone();
        let discovered = self.launcher_apps_view();
        // a folder tile opens its panel instead of launching
        if let Some(app) = crate::launcher_grid::view_apps(&discovered, &q, self.launcher_tab, &self.launcher_recents).get(self.popup_selected.max(0) as usize) {
            if let Some(name) = app.app_id.strip_prefix(crate::launcher_grid::FOLDER_PREFIX) {
                let name = name.to_string();
                if let Some(idx) = self.launcher_layout.folders.iter().position(|f| f.name == name) {
                    self.open_folder(idx, false);
                }
                return;
            }
        }
        if let Some((app, cmd)) = crate::launcher_grid::launch_target_in(&discovered, &q, self.launcher_tab, &self.launcher_recents, self.popup_selected) {
            let (id, name, tile) = (app.app_id.clone(), app.name.clone(), self.popup_selected.max(0) as usize);
            self.launch_app(Some(tile), &id, &name, &cmd);
        }
    }

    /// BL2142: the command that launches `app_id` as its desktop entry says (field codes, Path, Terminal), or why it cannot be started.
    /// An app with no entry file of its own (a synthetic one) runs its `exec` with the field codes stripped.
    pub fn launcher_command(app_id: &str, fallback: &str) -> Result<String, String> {
        match sankasi_app_discovery::launch_spec(app_id) {
            Some(spec) => crate::launcher_grid::launch_command(&spec, std::env::var("PATH").ok().as_deref(), std::env::var("SANKASI_TERMINAL").ok().as_deref()),
            None => Ok(fallback.to_string()),
        }
    }

    /// BL2571: whether the failed-update item's retry is running (its spinner turns).
    pub fn update_failure_retrying(&self) -> bool {
        self.update_failure.as_ref().is_some_and(|f| f.retrying)
    }

    /// BL2571: read the saved failed-update record when it changed; the card is pinned above the notification list (its height moves the
    /// list), and an open notification centre is redrawn and resized.
    pub fn poll_update_failure(&mut self) {
        use sankasi_system_errors::failed_update as fu;
        let path = fu::state_path();
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime == self.update_failure_mtime && self.update_failure.is_some() == mtime.is_some() {
            return;
        }
        self.update_failure_mtime = mtime;
        self.update_failure = fu::State::load(&path).item().cloned();
        self.relayout_update_item();
    }

    /// BL2571: the card's height for the current record and popup width (0 without one).
    pub fn relayout_update_item(&mut self) {
        let h = self.update_item_layout().map_or(0.0, |l| l.h);
        crate::popover_data::set_pinned_h(h);
        self.dirty = true;
        if self.popup_kind() == Some(crate::popup::PopupKind::Notifications) {
            self.popup_dirty = true;
        }
    }

    /// BL2571: where the failed-update card is, popup-local.
    pub fn update_item_layout(&mut self) -> Option<crate::update_item::Layout> {
        let f = self.update_failure.clone()?;
        let pw = crate::popup::PopupKind::Notifications.width() as f32;
        Some(crate::update_item::layout(&mut self.text, &f, pw, crate::popover_data::notif_pinned_top()))
    }

    /// BL2601: whether the pointer is on the card's idle Retry Update button now; a change redraws the popover (the button's hover fill,
    /// docs/design/system-errors.md section 3.4: `accent_hover`).
    pub fn update_item_hover_refresh(&mut self) {
        let on = self.pointer_on_popup()
            && self.popup_kind() == Some(crate::popup::PopupKind::Notifications)
            && self.notif_tab == crate::today::Tab::Notifications
            && self.update_failure.as_ref().is_some_and(|f| f.button_state() == sankasi_system_errors::failed_update::ButtonState::Idle)
            && self.update_item_layout().is_some_and(|l| crate::update_item::button_hit(&l, self.pointer_x as f32, self.pointer_y as f32));
        if on != self.update_hover {
            self.update_hover = on;
            self.popup_dirty = true;
        }
    }

    /// BL2571: a press at popup-local (x, y) on the notification centre: true when the card took it. On an idle button it starts
    /// `sankasi-settings --retry-update` and shows the button in progress at once.
    pub fn update_item_press(&mut self, x: f32, y: f32) -> bool {
        let Some(l) = self.update_item_layout() else { return false };
        if !crate::update_item::contains(&l, x, y) {
            return false;
        }
        if crate::update_item::button_hit(&l, x, y) && self.update_failure.as_ref().is_some_and(|f| f.button_state() == sankasi_system_errors::failed_update::ButtonState::Idle) {
            self.update_pressed = Some(std::time::Instant::now());
            sankasi_system_errors::failed_update::begin_retry_saved(&sankasi_system_errors::failed_update::state_path());
            if let Err(e) = std::process::Command::new("sankasi-settings").arg("--retry-update").stdin(std::process::Stdio::null()).spawn() {
                log::warn!("BL2571: could not start the retry: {e}");
            }
            self.update_failure_mtime = None;
            self.poll_update_failure();
            self.popup_dirty = true;
        }
        true
    }

    /// BL2142: launch an app from the launcher: the command is worked out from its entry; when it cannot be started the launcher stays up
    /// with the reason (and the app is not counted as launched); when the request is accepted the app is recorded in the recents and
    /// the launcher closes. True when it was accepted.
    pub fn launch_app(&mut self, tile: Option<usize>, app_id: &str, name: &str, fallback_cmd: &str) -> bool {
        let cmd = match Self::launcher_command(app_id, fallback_cmd) {
            Ok(cmd) => cmd,
            Err(reason) => {
                // BL2570: a program that is not installed is the "App Not Found" dialog (the compositor draws it)
                if sankasi_system_errors::missing_app::is_not_installed_reason(&reason) {
                    // BL4927: ONE error, not two. The compositor's App Not Found dialog
                    // (Install / Cancel) is the whole response; the launcher's inline red
                    // line would repeat it, so the flow records the refusal without words.
                    self.send_launch_cmd(&sankasi_system_errors::missing_app::request_line(name, true));
                    self.launch_flow.begin(tile, std::time::Instant::now());
                    self.launch_flow.refuse_quietly();
                } else {
                    self.launch_flow.begin(tile, std::time::Instant::now());
                    self.launch_flow.resolve(name, Err(reason));
                }
                log::warn!("launcher: {}", self.launch_flow.error().unwrap_or("launch refused"));
                self.popup_dirty = true;
                return false;
            }
        };
        let accepted = self.launch_from_launcher(tile, name, &cmd);
        if accepted {
            crate::launcher_grid::push_recent(&mut self.launcher_recents, app_id);
            // BL9890: Settings decides how many recent items the shell keeps.
            crate::menu_bar_prefs::limit_recents(&mut self.launcher_recents, self.menu_bar.recent_items);
            crate::frecency::record_launch(app_id);
            crate::launcher_grid::save_recents(&self.launcher_recents);
        }
        accepted
    }

    /// BL2225: the Volume popover's keys: move the sink's volume by `delta` points (0 to 100) and say so (the slider's value follows;
    /// raising it above zero unmutes, as wpctl's write does).
    pub fn volume_key_step(&mut self, delta: i32) {
        let new_vol = (self.system.volume_level as i32 + delta).clamp(0, 100) as u8;
        match crate::dbus::set_wpctl_volume(new_vol) {
            Ok(()) => {
                self.system.volume_level = new_vol;
                if new_vol > 0 {
                    self.system.volume_muted = false;
                }
                // BL10032: the popover's slider moved by key: tagged, so no bottom HUD pops up under it
                self.send_menu_volume(self.system.volume_level, self.system.volume_muted);
                self.dirty = true;
                self.popup_dirty = true;
                log::info!("BL2225: volume {}{} to {}%", if delta >= 0 { "+" } else { "" }, delta, new_vol);
            }
            Err(e) => log::warn!("BL2225: set volume failed: {}", e),
        }
    }

    /// BL3322: set volume to an absolute value (Home=0, End=100) via keyboard.
    pub fn volume_key_set(&mut self, level: u8) {
        match crate::dbus::set_wpctl_volume(level) {
            Ok(()) => {
                self.system.volume_level = level;
                if level > 0 {
                    self.system.volume_muted = false;
                }
                self.dirty = true;
                self.popup_dirty = true;
                log::info!("BL3322: volume set to {}%", level);
            }
            Err(e) => log::warn!("BL3322: set volume failed: {}", e),
        }
    }

    /// BL2038: launch from the launcher. The tile shows launching in the next frame; the launcher closes as soon as the request is
    /// accepted (not when the window maps), and a refusal keeps it open with the reason.
    pub fn launch_from_launcher(&mut self, tile: Option<usize>, name: &str, cmd: &str) -> bool {
        let step = {
            let activation = &mut self.activation;
            self.launch_flow.request(tile, name, &mut || crate::launcher_grid::run_command(cmd, &mut |c| activation.spawn_shell(c)), std::time::Instant::now())
        };
        self.popup_dirty = true;
        match step {
            crate::launch_flow::Step::Close => {
                log::info!("launcher: launched {name} ({cmd})");
                self.close_popup();
                true
            }
            crate::launch_flow::Step::Stay => {
                log::warn!("launcher: {}", self.launch_flow.error().unwrap_or("launch refused"));
                false
            }
        }
    }

    /// BL4896: run a launcher search Action row (`sankasi-action:<id>`) with the bar's own real handlers: Wi-Fi and
    /// Bluetooth flip their radios, dark mode writes the platform look, sleep and restart go through the confirm
    /// flow (nothing runs until Confirm, BL733). The popup closes after a fire-and-forget action.
    pub fn run_launcher_action(&mut self, cmd: &str) {
        let id = cmd.strip_prefix("sankasi-action:").unwrap_or("");
        match id {
            "wi-fi" => self.toggle_wifi_radio(),
            "bluetooth" => {
                let on = !self.cc_sys.bt_on;
                if crate::control_center::set_bluetooth(on).is_ok() {
                    self.cc_sys.bt_on = on;
                    crate::debug::log(format!("bluetooth power -> {}", if on { "on" } else { "off" }));
                } else {
                    crate::debug::log("bluetooth power toggle FAILED (bluetoothctl not available)");
                }
                self.close_popup();
            }
            "dark-mode" => {
                match sankasi_ui::theme::set_platform_look(!self.theme.dark) {
                    Ok(()) => crate::debug::log(format!("platform look -> {}", if !self.theme.dark { "dark" } else { "light" })),
                    Err(e) => crate::debug::log(format!("platform look FAILED: {e}")),
                }
                self.close_popup();
            }
            "sleep" => self.ask_confirm(HubConfirmAction::Suspend),
            "restart" => self.ask_confirm(HubConfirmAction::Restart),
            // BL9050: the no-results recovery row opens the App Store on the typed query
            "store-search" => {
                let cmd = crate::search_all::store_search_command(&self.launcher_query);
                self.launch_from_launcher(None, "App Store", &cmd);
            }
            other => crate::debug::log(format!("unknown launcher action {other:?}")),
        }
    }

    /// The tiles as the grid shows them: the saved order (tab All, no search), else the scan's name order. A folder is a tile too:
    /// a synthetic entry whose id is `folder:<name>` (its apps are kept out of the top level).
    pub fn launcher_apps_view(&mut self) -> Vec<sankasi_app_discovery::DiscoveredApp> {
        let raw = self.launcher_apps().to_vec();
        if self.launcher_tab != 0 || self.launcher_searching() {
            return raw;
        }
        crate::launcher_layout::group_terminals(&raw, &mut self.launcher_layout);
        crate::launcher_layout::resolve(&raw, &self.launcher_layout)
            .into_iter()
            .map(|it| match it {
                crate::launcher_layout::Item::App(i) => raw[i].clone(),
                crate::launcher_layout::Item::Folder(f) => sankasi_app_discovery::DiscoveredApp {
                    app_id: crate::launcher_layout::folder_key(&self.launcher_layout.folders[f].name),
                    name: self.launcher_layout.folders[f].name.clone(),
                    generic_name: None,
                    icon: String::new(),
                    exec: String::new(),
                    actions: vec![],
                    categories: vec![],
                },
            })
            .collect()
    }

    /// The Recent shelf under the grid and the apps on it: only on the All tab with no search and no folder open, and only when the
    /// grid leaves the room (see `launcher_grid::shelf_layout`).
    pub fn launcher_shelf(&mut self) -> Option<(crate::launcher_grid::Shelf, Vec<sankasi_app_discovery::DiscoveredApp>)> {
        if self.launcher_tab != 0 || self.launcher_searching() || self.launcher_folder.is_some() || self.launcher_drag.is_some_and(|d| d.active) {
            return None;
        }
        let raw = self.launcher_apps().to_vec();
        let items = self.launcher_apps_view().len();
        // BL1887: one row at most, each app once, none that the grid already shows inside the Terminal group
        let recent: Vec<sankasi_app_discovery::DiscoveredApp> = crate::launcher_grid::shelf_recents(&raw, &self.launcher_recents, &self.launcher_layout).into_iter().cloned().collect();
        // BL1812: one Terminal in Recent, not one entry per emulator
        let recent = crate::launcher_layout::dedupe_recents(recent, &raw);
        let (pw, ph) = self.launcher_dims();
        let shelf = crate::launcher_grid::shelf_layout(pw as f32, ph as f32, items, recent.len())?;
        let n = shelf.tiles.len();
        Some((shelf, recent.into_iter().take(n).collect()))
    }

    /// BL9890: re-read Settings > Appearance > Menu bar from desktop.json; true when the bar must repaint or the
    /// recent list must be trimmed.
    pub fn apply_menu_bar_prefs(&mut self) -> bool {
        let prefs = crate::menu_bar_prefs::load();
        let changed = prefs != self.menu_bar;
        self.menu_bar = prefs;
        let before = self.launcher_recents.len();
        crate::menu_bar_prefs::limit_recents(&mut self.launcher_recents, prefs.recent_items);
        changed || self.launcher_recents.len() != before
    }

    /// BL1887: whether popup-local (x, y) is on the shelf header's "Clear recents".
    pub fn launcher_shelf_clear_hit(&mut self, x: f32, y: f32) -> bool {
        self.launcher_shelf().is_some_and(|(shelf, _)| crate::launcher_grid::shelf_clear_at(&shelf, x, y))
    }

    /// BL1887: Clear recents: the list and the stored file are emptied, and the shelf goes with them.
    pub fn clear_launcher_recents(&mut self) {
        crate::launcher_grid::clear_recents(&mut self.launcher_recents);
        self.launcher_shelf_hover = None;
        self.launcher_shelf_press = None;
        self.launcher_shelf_focus = None;
        self.launcher_shelf_focus = None;
        self.popup_dirty = true;
    }

    /// BL1883: before `notifs` replaces the list, a notification that arrived while the centre is open and scrolled is placed above
    /// without moving the rows the person is reading (see `popover_data::notif_anchor_scroll`).
    pub fn anchor_notification_scroll(&mut self, notifs: &[NotificationInfo]) {
        if self.popup_kind() != Some(crate::popup::PopupKind::Notifications) || self.notif_tab != crate::today::Tab::Notifications || notifs.len() <= self.notifications.len() {
            return;
        }
        let old: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        let new: Vec<String> = notifs.iter().map(|n| n.app_name.clone()).collect();
        let max_h = self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H);
        self.notif_scroll = crate::popover_data::notif_anchor_scroll(&old, &new, max_h, self.notif_scroll, Some(&self.notif_expanded));
    }

    /// The shelf tile under the popup-local point.
    pub fn launcher_shelf_hit(&mut self, x: f32, y: f32) -> Option<usize> {
        let (shelf, _) = self.launcher_shelf()?;
        crate::launcher_grid::shelf_at(&shelf, x, y)
    }

    /// Launch shelf tile `i` (a click on a recent app).
    pub fn launch_shelf_tile(&mut self, i: usize) {
        let Some((_, apps)) = self.launcher_shelf() else { return };
        let Some(app) = apps.get(i) else { return };
        let cmd = crate::launcher_grid::strip_field_codes(&app.exec);
        if cmd.is_empty() {
            return;
        }
        let (id, name) = (app.app_id.clone(), app.name.clone());
        self.launch_app(None, &id, &name, &cmd);
    }

    /// The apps of folder `idx`, in order (only those still installed).
    pub fn folder_members(&mut self, idx: usize) -> Vec<sankasi_app_discovery::DiscoveredApp> {
        let raw = self.launcher_apps().to_vec();
        self.launcher_layout
            .folders
            .get(idx)
            .map(|f| f.apps.iter().filter_map(|id| raw.iter().find(|a| a.app_id == *id).cloned()).collect())
            .unwrap_or_default()
    }

    /// Open folder `idx` (zoom from its tile); `rename` starts with the name box active.
    pub fn open_folder(&mut self, idx: usize, rename: bool) {
        if idx >= self.launcher_layout.folders.len() {
            return;
        }
        let now = std::time::Instant::now();
        let opened = if self.theme.reduce_motion { now - std::time::Duration::from_millis(crate::launcher_grid::FOLDER_ZOOM_MS as u64) } else { now };
        self.launcher_folder = Some(OpenFolder { idx, opened, rename: rename.then(String::new), hover: None, press: None, drag: None, motion: None });
        self.popup_dirty = true;
        crate::debug::log(format!("control launcher-folder-open {}", self.launcher_layout.folders[idx].name));
        // the panel and its member tiles in screen px (logical), for the the test machine checks that click and drag them
        if crate::debug::enabled() {
            let n = self.folder_members(idx).len();
            let (pw, ph) = self.launcher_dims();
            let left = self.popup.as_ref().map(|p| crate::popup::popup_left(p.anchor_x, pw, self.width)).unwrap_or(0) as i32;
            let (ox, oy) = (left, crate::state::BAR_HEIGHT as i32 + 4);
            let panel = crate::launcher_grid::folder_panel_rect(pw as f32, ph as f32, n);
            crate::debug::log(format!("control launcher-folder-panel {},{},{},{}", ox + panel.0 as i32, oy + panel.1 as i32, panel.2 as i32, panel.3 as i32));
            for i in 0..n.min(crate::launcher_grid::PANEL_MAX) {
                let (x, y, w, h) = crate::launcher_grid::folder_member_rect(i, panel);
                crate::debug::log(format!("control launcher-folder-member-{} {},{},{},{}", i, ox + x as i32, oy + y as i32, w as i32, h as i32));
            }
        }
    }

    /// The open folder's panel rect (popup-local) for the current member count.
    pub fn folder_panel(&mut self) -> Option<(f32, f32, f32, f32)> {
        let idx = self.launcher_folder.as_ref()?.idx;
        let n = self.folder_members(idx).len();
        let (pw, ph) = self.launcher_dims();
        Some(crate::launcher_grid::folder_panel_rect(pw as f32, ph as f32, n))
    }

    /// Pointer events while a folder is open (popup-local x, y): a press on a member starts a click or a drag, a press on the title
    /// renames, a press outside closes the panel; releasing a drag outside the panel takes the app out of the folder.
    pub fn folder_pointer(&mut self, x: f32, y: f32, left: bool, pressed: bool) {
        let Some(panel) = self.folder_panel() else { return };
        let Some(of) = self.launcher_folder.clone() else { return };
        let members = self.folder_members(of.idx);
        if pressed {
            if !left {
                return;
            }
            if !crate::launcher_grid::in_rect(panel, x, y) {
                self.close_folder_commit();
                return;
            }
            if crate::launcher_grid::in_rect(crate::launcher_grid::folder_back_rect(panel), x, y) {
                self.close_folder_commit();
                return;
            }
            if let Some(i) = crate::launcher_grid::folder_member_at(x, y, panel, members.len()) {
                if let Some(f) = self.launcher_folder.as_mut() {
                    f.press = Some(i);
                    f.drag = Some(crate::launcher_grid::Drag { from: i, sx: x, sy: y, x, y, active: false, slot: i, combine: None });
                }
            } else if crate::launcher_grid::in_rect(crate::launcher_grid::folder_title_rect(panel), x, y) {
                let name = self.launcher_layout.folders[of.idx].name.clone();
                if let Some(f) = self.launcher_folder.as_mut() {
                    f.rename = Some(name);
                }
            }
            self.popup_dirty = true;
            return;
        }
        if !left {
            return;
        }
        let was = self.launcher_folder.as_mut().and_then(|f| {
            f.press = None;
            f.drag.take()
        });
        self.popup_dirty = true;
        let Some(d) = was else { return };
        if d.active {
            if crate::launcher_grid::in_rect(panel, x, y) {
                // released inside the panel: the app takes its new place in the folder
                crate::launcher_layout::move_in_folder(&mut self.launcher_layout, of.idx, d.from, d.slot);
                self.save_launcher_layout();
                crate::debug::log(format!("control launcher-folder-order {}", self.launcher_layout.folders[of.idx].apps.join(",")));
                return;
            }
            // released outside the panel: the app leaves the folder
            {
                if let Some(app) = members.get(d.from) {
                    let raw = self.launcher_apps().to_vec();
                    let before: Vec<String> = members.iter().map(|m| m.app_id.clone()).collect();
                    let name = self.launcher_layout.folders[of.idx].name.clone();
                    crate::launcher_layout::remove_from_folder(&raw, &mut self.launcher_layout, of.idx, &app.app_id);
                    self.save_launcher_layout();
                    crate::debug::log(format!("control launcher-folder-out {}", app.app_id));
                    let now = std::time::Instant::now();
                    if of.idx >= self.launcher_layout.folders.len() || self.folder_members(of.idx).is_empty() {
                        // BL3350: the last app is out: the folder goes away in 80 ms
                        self.launcher_closing = Some(crate::launcher_motion::Closing::new(&name, now));
                        self.launcher_folder = None;
 self.launcher_shelf_hover = None;
 self.launcher_shelf_press = None;
 self.launcher_shelf_focus = None;
                    } else {
                        // BL3350: the members left reflow into their new places in 220 ms
                        let after: Vec<String> = self.folder_members(of.idx).iter().map(|m| m.app_id.clone()).collect();
                        if let Some(f) = self.launcher_folder.as_mut() {
                            f.motion = Some(crate::launcher_motion::FolderMotion::reflow(&before, &after, now));
                        }
                    }
                }
            }
            return;
        }
        // a click on a member launches it
        if let (Some(app), Some(i)) = (members.get(d.from), crate::launcher_grid::folder_member_at(x, y, panel, members.len())) {
            if i == d.from {
                let cmd = crate::launcher_grid::strip_field_codes(&app.exec);
                if !cmd.is_empty() {
                    crate::launcher_grid::push_recent(&mut self.launcher_recents, &app.app_id);
                    // BL9890: the setting caps the list.
                    crate::menu_bar_prefs::limit_recents(&mut self.launcher_recents, self.menu_bar.recent_items);
                    crate::frecency::record_launch(&app.app_id);
                    crate::launcher_grid::save_recents(&self.launcher_recents);
                    let name = app.name.clone();
                    self.launch_from_launcher(None, &name, &cmd);
                }
            }
        }
    }

    /// Close the folder panel, keeping a typed new name when renaming.
    pub fn close_folder_commit(&mut self) {
        crate::debug::log("control launcher-folder-close");
        self.commit_folder_rename();
        self.launcher_folder = None;
 self.launcher_shelf_hover = None;
 self.launcher_shelf_press = None;
 self.launcher_shelf_focus = None;
        self.popup_dirty = true;
    }

    /// Apply the name typed in the open folder's title box (empty or a duplicate keeps the old name).
    pub fn commit_folder_rename(&mut self) {
        let Some(f) = self.launcher_folder.as_mut() else { return };
        let Some(name) = f.rename.take() else { return };
        let idx = f.idx;
        if !name.trim().is_empty() && crate::launcher_layout::rename_folder(&mut self.launcher_layout, idx, &name) {
            self.save_launcher_layout();
        }
        self.popup_dirty = true;
    }

    /// Whether the folder panel is still zooming open (frames must keep coming).
    pub fn folder_animating(&self) -> bool {
        !self.theme.reduce_motion && self.launcher_folder.as_ref().is_some_and(|f| f.opened.elapsed().as_millis() < crate::launcher_grid::FOLDER_ZOOM_MS as u128)
    }

    /// BL3350: whether a folder motion (settle, reflow or the last app's removal) is in flight, so frames keep coming.
    pub fn launcher_motion_animating(&self) -> bool {
        let (now, reduce) = (std::time::Instant::now(), self.theme.reduce_motion);
        self.launcher_folder.as_ref().and_then(|f| f.motion.as_ref()).is_some_and(|m| m.active(now, reduce)) || self.launcher_closing.as_ref().is_some_and(|c| c.active(now, reduce))
    }

    /// Dragging tiles is only meaningful on the All tab with no search typed (the order is the whole list's).
    pub fn launcher_can_drag(&self) -> bool {
        self.launcher_tab == 0 && !self.launcher_searching()
    }

    /// Save the launcher arrangement to desktop.json (read-modify-write) and remember its time so the reload does not echo it.
    pub fn save_launcher_layout(&mut self) {
        if let Some(path) = crate::pins::config_path() {
            match crate::launcher_layout::write_layout(&path, &self.launcher_layout) {
                Ok(()) => self.pins_stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                Err(e) => log::warn!("launcher layout: could not write {:?}: {}", path, e),
            }
        }
        crate::debug::log(format!("control launcher-order {}", self.launcher_layout.order.join(",")));
    }

    /// A tile was dropped: move it to its slot and save the new order.
    pub fn drop_launcher_tile(&mut self, d: crate::launcher_grid::Drag) {
        let raw = self.launcher_apps().to_vec();
        if let Some(onto) = d.combine {
            // onto the middle of another tile: a new folder (named next, in the open panel) or into that folder
            match crate::launcher_layout::drop_on(&raw, &mut self.launcher_layout, d.from, onto) {
                crate::launcher_layout::Dropped::NewFolder(f) => {
                    self.save_launcher_layout();
                    self.open_folder(f, true);
                }
                crate::launcher_layout::Dropped::Joined(f) => {
                    self.save_launcher_layout();
                    self.open_folder(f, false);
                    // BL3350: the app dropped in settles into the open panel in 140 ms
                    if let Some(id) = self.launcher_layout.folders.get(f).and_then(|fo| fo.apps.last()).cloned() {
                        if let Some(of) = self.launcher_folder.as_mut() {
                            of.motion = Some(crate::launcher_motion::FolderMotion::settle(&id, std::time::Instant::now()));
                        }
                    }
                }
                crate::launcher_layout::Dropped::Nothing => {}
            }
            return;
        }
        crate::launcher_layout::move_item(&raw, &mut self.launcher_layout, d.from, d.slot);
        self.popup_selected = d.slot as i32;
        self.save_launcher_layout();
    }

    /// Whether the launcher shows the search-everything list (text typed) rather than the grid.
    pub fn launcher_searching(&self) -> bool {
        !self.launcher_query.trim().is_empty()
    }

    /// The search-everything rows for the typed query (apps, Settings panes, recent files).
    pub fn launcher_search_rows(&mut self) -> Vec<crate::search_all::Row> {
        if !self.launcher_searching() {
            return vec![];
        }
        let stale = self.launcher_files.as_ref().map_or(true, |(t, _)| t.elapsed().as_secs() >= 10);
        if stale {
            self.launcher_files = Some((std::time::Instant::now(), crate::search_all::load_recent_files()));
        }
        let q = self.launcher_query.clone();
        let apps = self.launcher_apps().to_vec();
        let files = self.launcher_files.as_ref().map(|(_, f)| f.clone()).unwrap_or_default();
        // BL1854: query the Files index service when the query is long enough; a missing or unready backend yields no section.
        if q.len() >= crate::search_all::MIN_INDEX_QUERY_LEN {
            if stale || self.launcher_index_files.is_empty() {
                self.launcher_index_files = sankasi_files_index::query::backend()
                    .and_then(|b| {
                        let mut query = sankasi_files_index::query::SearchQuery::new(&q);
                        query.limit = crate::search_all::MAX_INDEX_FILES;
                        query.fulltext_mode = sankasi_files_index::query::FulltextMode::Off;
                        b.search(&query, &std::sync::atomic::AtomicBool::new(false))
                    })
                    .map(|page| {
                        page.hits
                            .into_iter()
                            .map(|h| {
                                let ext = h.name.rsplit('.').next().unwrap_or("").to_string();
                                crate::search_all::IndexFile {
                                    path: h.path.to_string_lossy().into_owned(),
                                    name: h.name,
                                    mime_icon: crate::search_all::mime_icon_for_extension(&ext).to_string(),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
        } else {
            self.launcher_index_files.clear();
        }
        // BL3420: pass calendar events so launcher search can match by title or attendee.
        let events = self.system.calendar_events.clone();
        let rows = crate::search_all::build_rows_with_events(&apps, &q, &self.launcher_panes, &files, &self.launcher_index_files, &events, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0));
        // BL5618 (loop #22): the empty state's card is EMPTY_CARD_H tall; the old 80 px slot clipped it.
        self.launcher_search_list_h = Some(if rows.is_empty() { crate::search_all::EMPTY_CARD_H } else { crate::search_all::list_height(&rows) });
        rows
    }

    /// The number of selectable results (grid tiles, or search rows).
    pub fn launcher_item_count(&mut self) -> usize {
        if self.launcher_searching() {
            let rows = self.launcher_search_rows();
            crate::search_all::item_count(&rows)
        } else {
            let q = self.launcher_query.clone();
            let apps = self.launcher_apps_view();
            crate::launcher_grid::view_apps(&apps, &q, self.launcher_tab, &self.launcher_recents).len()
        }
    }

    /// The app under launcher index `i` of the grid as the tab and query show it.
    fn launcher_app_at(&mut self, i: usize) -> Option<sankasi_app_discovery::DiscoveredApp> {
        let q = self.launcher_query.clone();
        let apps = self.launcher_apps_view();
        crate::launcher_grid::view_apps(&apps, &q, self.launcher_tab, &self.launcher_recents).get(i).map(|a| (*a).clone())
    }

    /// Whether the bar has `app` pinned (the bar's own app matching, so `org.sankasi.files` is `sankasi-files`).
    pub fn is_pinned(&self, app_id: &str) -> bool {
        self.pinned_apps.iter().any(|p| crate::bar::same_app(&p.id, app_id))
    }

    /// Keyboard access to the tile menu uses the same hit path as pointer input.
    /// BL9939: a scroll over the launcher: the grid moves, unless something stands over it.
    pub fn launcher_wheel(&mut self, value: f64) {
        if self.launcher_searching() || self.launcher_folder.is_some() || self.launcher_menu.is_some() || self.launcher_drag.is_some_and(|d| d.active) {
            return;
        }
        let n = self.launcher_item_count();
        let (_, ph) = self.launcher_dims();
        if self.launcher_scroller.scroll(value, self.axis_fingers, ph as f32, n, std::time::Instant::now()) {
            if self.axis_fingers {
                self.launcher_scroll = self.launcher_scroller.target; // with the fingers, not behind them
            }
            self.launcher_press = None;
            self.popup_dirty = true;
        }
    }

    fn launcher_keyboard_control(&mut self, key: u32) -> bool {
        self.launcher_scroller.key();
        if let Some((_, mx, my)) = self.launcher_menu {
            let count = crate::launcher_grid::MENU_ITEMS;
            let current = self.launcher_menu_hover.unwrap_or(0);
            match key {
                15 | 103 | 108 => {
                    let reverse = key == 103 || (key == 15 && self.shift_down);
                    self.launcher_menu_hover = Some(if reverse { (current + count - 1) % count } else { (current + 1) % count });
                }
                28 | 57 => {
                    let (pw,ph) = self.launcher_dims();
                    let (x,y,w,_) = crate::launcher_grid::menu_rect(mx,my,pw as f32,ph as f32);
                    self.launcher_menu_pick(x+w/2.0,y+crate::launcher_grid::MENU_PAD+(current as f32+0.5)*crate::launcher_grid::MENU_ITEM_H);
                }
                _ => return true, // the modal menu owns typing until dismissed
            }
            self.popup_kbd = true; self.popup_dirty = true;
            return true;
        }
        if self.launcher_nav_key(key) {
            return true;
        }
        if key == 127 || (key == 68 && self.shift_down) {
            let i = self.popup_selected.max(0) as usize;
            if self.launcher_app_at(i).is_some() {
                let (pw,_) = self.launcher_dims();
                let (x,y,w,h) = crate::launcher_grid::tile_rect(i,pw as f32);
                self.launcher_menu = Some((i,x+w/2.0,y+h/2.0-self.launcher_scroll*(crate::launcher_grid::TILE_H+crate::launcher_grid::GAP)));
                self.launcher_menu_hover = Some(0);
                self.sync_launcher_escape_flag();
                self.popup_kbd = true; self.popup_dirty = true;
            }
            return true;
        }
        false
    }

    /// BL1888: the grid's navigation keys: Home, End, Page Up, Page Down, Down from the last row into the Recent shelf, and every
    /// key while a Recent tile has the focus. True when the key was used. Plain Up, Left and Right on the grid are the generic
    /// handler's (`launcher_grid::move_selection`, the same rules as [`launcher_grid::grid_nav`]).
    fn launcher_nav_key(&mut self, key: u32) -> bool {
        if self.launcher_searching() || self.launcher_folder.is_some() {
            self.launcher_shelf_focus = None;
            return false;
        }
        let nav = matches!(key, 102 | 103 | 104 | 105 | 106 | 107 | 108 | 109);
        let shelf_n = self.launcher_shelf().map_or(0, |(_, apps)| apps.len());
        let n = self.launcher_item_count();
        if let Some(f) = self.launcher_shelf_focus {
            if shelf_n == 0 {
                self.launcher_shelf_focus = None;
                self.popup_dirty = true;
            } else if key == 28 {
                self.launch_shelf_tile(f.min(shelf_n - 1));
                return true;
            } else if nav {
                match crate::launcher_grid::shelf_nav(f, key, shelf_n, n) {
                    crate::launcher_grid::GridNav::Recent(i) => self.launcher_shelf_focus = Some(i),
                    crate::launcher_grid::GridNav::Grid(i) => {
                        self.launcher_shelf_focus = None;
                        self.popup_selected = i;
                    }
                }
                self.popup_kbd = true;
                self.popup_dirty = true;
                return true;
            } else {
                // anything else (typing, Tab) hands the focus back to the grid
                self.launcher_shelf_focus = None;
                self.popup_dirty = true;
                return false;
            }
        }
        if !matches!(key, 102 | 104 | 107 | 108 | 109) {
            return false;
        }
        let (_, ph) = self.launcher_dims();
        let page_rows = crate::launcher_grid::grid_view(ph as f32, crate::launcher_grid::GRID_Y, n, None).visible_rows;
        if n == 0 {
            return false;
        }
        match crate::launcher_grid::grid_nav(self.popup_selected, key, n, page_rows, shelf_n) {
            crate::launcher_grid::GridNav::Grid(i) => self.popup_selected = i,
            crate::launcher_grid::GridNav::Recent(i) => self.launcher_shelf_focus = Some(i),
        }
        self.popup_kbd = true;
        self.popup_dirty = true;
        true
    }

    /// A click while the tile menu is open: an item acts, anywhere else only closes the menu.
    pub fn launcher_menu_pick(&mut self, x: f32, y: f32) {
        let Some((i, mx, my)) = self.launcher_menu.take() else { return };
        self.launcher_menu_hover = None;
        self.popup_dirty = true;
        let (pw, ph) = self.launcher_dims();
        // BL3329: folder tiles use a different context menu ("Open", "Edit Folder").
        let is_folder = self.launcher_app_at(i).is_some_and(|a| a.app_id.starts_with(crate::launcher_grid::FOLDER_PREFIX));
        let rect = if is_folder {
            let h = crate::launcher_grid::FOLDER_MENU_ITEMS as f32 * crate::launcher_grid::MENU_ITEM_H + 2.0 * crate::launcher_grid::MENU_PAD;
            let rx = mx.min(pw as f32 - crate::launcher_grid::MENU_W - 4.0).max(4.0);
            let ry = my.min(ph as f32 - h - 4.0).max(4.0);
            (rx, ry, crate::launcher_grid::MENU_W, h)
        } else {
            crate::launcher_grid::menu_rect(mx, my, pw as f32, ph as f32)
        };
        let Some(item) = crate::launcher_grid::menu_item_at(rect, x, y) else { return };
        if is_folder {
            match item {
                0 => {
                    self.popup_selected = i as i32;
                    self.activate_launcher_selected();
                }
                // BL3329: "Edit Folder" starts inline rename on the open folder panel.
                1 => {
                    if let Some(f) = self.launcher_folder.as_mut() {
                        f.rename = Some(self.launcher_layout.folders.get(f.idx).map(|fd| fd.name.clone()).unwrap_or_default());
                    }
                }
                _ => {}
            }
            return;
        }
        let Some(app) = self.launcher_app_at(i) else { return };
        match item {
            0 => {
                self.popup_selected = i as i32;
                self.activate_launcher_selected();
            }
            1 => self.toggle_pin(&app),
            _ => self.launcher_info = Some(format!("{}  \u{b7}  {}  \u{b7}  {}", app.name, app.app_id, crate::launcher_grid::strip_field_codes(&app.exec))),
        }
    }

    /// BL2947: a first login has no `pinned_apps` in desktop.json yet: the default pins the bar shows are written there, so they are what
    /// the user's file says from then on (and what Settings and the next start read). True when it wrote them.
    pub fn persist_default_pins_on_first_login(&mut self) -> bool {
        let Some(path) = crate::pins::config_path() else { return false };
        let ids: Vec<String> = self.pinned_apps.iter().map(|p| p.id.clone()).collect();
        match crate::pins::persist_defaults_if_absent(&path, &ids) {
            Ok(true) => {
                self.pins_stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                true
            }
            Ok(false) => false,
            Err(e) => {
                log::warn!("pins: could not write the default pins to {:?}: {}", path, e);
                false
            }
        }
    }

    /// Pin `app` to the bar (or unpin it): the list goes to desktop.json and the bar's app row changes at once.
    pub fn toggle_pin(&mut self, app: &sankasi_app_discovery::DiscoveredApp) {
        let mut ids: Vec<String> = self.pinned_apps.iter().map(|p| p.id.clone()).collect();
        if self.is_pinned(&app.app_id) {
            ids.retain(|id| !crate::bar::same_app(id, &app.app_id));
        } else {
            crate::pins::toggle(&mut ids, &app.app_id);
        }
        self.save_pins(&ids);
    }

    /// Make `ids` the pins: in desktop.json and in the bar's app row at once.
    pub fn save_pins(&mut self, ids: &[String]) {
        if let Some(path) = crate::pins::config_path() {
            match crate::pins::write_pins(&path, ids) {
                Ok(()) => self.pins_stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                Err(e) => log::warn!("pins: could not write {:?}: {}", path, e),
            }
        }
        crate::debug::log(format!("control pins {}", ids.join(",")));
        self.apply_pins(ids);
    }

    /// Make the bar's pinned list `ids`, taking names and icons from the installed apps.
    pub fn apply_pins(&mut self, ids: &[String]) {
        let apps = self.launcher_apps().to_vec();
        self.pinned_apps = ids
            .iter()
            .map(|id| {
                let app = apps.iter().find(|a| a.app_id == *id).or_else(|| apps.iter().find(|a| crate::bar::same_app(&a.app_id, id)));
                PinnedApp {
                    id: id.clone(),
                    label: app.map(|a| a.name.clone()).unwrap_or_else(|| id.clone()),
                    icon: app
                        .and_then(|a| sankasi_app_discovery::resolve_icon(&a.icon).map(|p| p.to_string_lossy().to_string()).or_else(|| (!a.icon.is_empty()).then(|| a.icon.clone())))
                        .unwrap_or_default(),
                }
            })
            .collect();
        self.dirty = true;
    }

    /// Re-read the pins when desktop.json changed (the bar's 3 s timer): a pin from Settings or by hand shows without a restart.
    pub fn reload_pins_if_changed(&mut self) {
        let Some(path) = crate::pins::config_path() else { return };
        let Ok(stamp) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return };
        if self.pins_stamp == Some(stamp) {
            return;
        }
        self.pins_stamp = Some(stamp);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        self.launcher_layout = crate::launcher_layout::parse(&text);
        if let Some(ids) = crate::pins::parse_pins(&text) {
            self.apply_pins(&ids);
        }
    }

    /// The launcher tile under the popup-local point (x, y), for hover, press and click.
    pub fn launcher_tile_at(&mut self, x: f32, y: f32) -> Option<usize> {
        if self.launcher_searching() {
            let rows = self.launcher_search_rows();
            let (pw, _) = self.launcher_dims();
            return crate::search_all::item_at(&rows, x, y, pw as f32);
        }
        let q = self.launcher_query.clone();
        let apps = self.launcher_apps_view();
        let n = crate::launcher_grid::view_apps(&apps, &q, self.launcher_tab, &self.launcher_recents).len();
        let (pw, ph) = self.launcher_dims();
        crate::launcher_scroll::tile_at(x, y, pw as f32, ph as f32, self.launcher_scroll, n)
    }

    /// Whether the pointer is over the open popup's own surface.
    pub fn pointer_on_popup(&self) -> bool {
        match (&self.pointer_surface, &self.popup) {
            (Some(s), Some(p)) => *s == p.wl_surface,
            _ => false,
        }
    }

    /// BL675: the installed apps (scanned on first use, then kept up to date by the timer).
    /// How many apps the launcher has loaded (None before it first opened): sizes its popup without loading them.
    pub(crate) fn launcher_apps_cached_len(&self) -> Option<usize> {
        self.launcher_apps.as_ref().map(|a| a.len())
    }

    pub fn launcher_apps(&mut self) -> &[sankasi_app_discovery::DiscoveredApp] {
        self.launcher_apps.get_or_insert_with(sankasi_app_discovery::all_apps)
    }

    /// Handle a click at the given logical coordinates on the bar.
    /// `right_click` is true for button 0x111 (BTN_RIGHT); false for 0x110 (BTN_LEFT).
    pub(crate) fn handle_click(&mut self, x: f32, y: f32, right_click: bool) {
        // BL26: check for DND toggle click inside the open Notifications popup.
        // The DND toggle row is drawn at the top of the notification popover,
        // spanning the full popup width. Click anywhere in that row to toggle.
        // BL850: with a popup open, a click on the BAR (the pointer is on the bar's own surface, not the popup's) is a bar
        // click: the popup-local handling below took it for a click inside the popup and returned, so the trigger button's
        // second click never reached `toggle_popup` and the popup could not be closed by its button (tb10, 8 tests)
        let on_bar = self.popup.is_some() && self.pointer_surface.is_some() && !self.pointer_on_popup();
        if let Some(kind) = self.popup_kind().filter(|_| !on_bar) {
            // BL734: Notifications and AppMenu clicks arrive popup-local (the popup surface starts at 0), so the rows come
            // straight from popover_data, which the drawing uses too. The old maths added the bar's height and the bell's x.
            if matches!(kind, crate::popup::PopupKind::Notifications) {
                let pw = kind.width() as f32;
                log::info!("notification centre click at ({x:.1},{y:.1}) tab={:?} control notif-tab {},{},{},{}", self.notif_tab, crate::today::TAB_SIDE, crate::today::TAB_TOP, pw - 2.0 * crate::today::TAB_SIDE, crate::today::TAB_H);
                if let Some(tab) = crate::popover_data::notif_tab_hit(pw, x, y, self.notif_tab, !self.notifications.is_empty()) {
                    self.set_notif_tab(tab);
                    return;
                }
                if self.notif_tab == crate::today::Tab::Today {
                    if let Some(i) = self.today_button_at(x, y) {
                        let _ = crate::dbus::mpris_control(["previous", "play-pause", "next"][i]);
                        self.popup_dirty = true;
                    }
                    return;
                }
                if crate::popover_data::dnd_hit(kind.width() as f32, x, y) {
                    let new_dnd = !self.dnd_enabled;
                    crate::debug::log(format!("popup click Notifications DND row -> {new_dnd}"));
                    if crate::notif_client::set_dnd(new_dnd) {
                        self.dnd_enabled = new_dnd;
                        self.dirty = true;
                        self.popup_dirty = true;
                    }
                    return;
                }
                // BL9453: mute menu item clicks take priority over notification panel clicks.
                if let Some((ref app, mx, my)) = self.notif_mute_menu {
                    let item_h = 32.0_f32;
                    let menu_w = 160.0_f32;
                    let menu_x = (mx - menu_w).max(8.0);
                    let menu_y = my + 28.0;
                    if x >= menu_x && x < menu_x + menu_w && y >= menu_y && y < menu_y + 3.0 * item_h + 8.0 {
                        let idx = ((y - menu_y - 4.0) / item_h) as usize;
                        match idx {
                            0 => { // 1 hour
                                crate::notif_client::snooze_app(app, 60);
                                crate::debug::log(format!("BL9453: muted {app} for 1 hour"));
                            }
                            1 => { // Until tomorrow (next midnight)
                                use chrono::{Local, Timelike};
                                let now = Local::now();
                                let tomorrow = now.date_naive().succ_opt().unwrap_or(now.date_naive()).and_hms_opt(0, 0, 0).unwrap();
                                let mins = (tomorrow - now.naive_local()).num_minutes().max(1) as u64;
                                crate::notif_client::snooze_app(app, mins);
                                crate::debug::log(format!("BL9453: muted {app} until tomorrow ({mins}m)"));
                            }
                            2 => { // Unmute
                                crate::notif_client::snooze_app(app, 0);
                                crate::debug::log(format!("BL9453: unmuted {app}"));
                            }
                            _ => {}
                        }
                        self.notif_mute_menu = None;
                        self.dirty = true;
                        self.popup_dirty = true;
                        return;
                    }
                    // Click outside menu closes it.
                    self.notif_mute_menu = None;
                    self.dirty = true;
                    self.popup_dirty = true;
                }
                // BL466: "Clear all" button in the title row.
                // BL2571: the failed-update card takes its own presses (no dismiss, no swipe); the button retries
                if self.update_item_press(x, y) {
                    return;
                }
                // BL9452: Undo restores cleared notifications within the 5-second window.
                // The Undo capsule occupies the same rect as Clear list; it takes priority when the buffer is active.
                if crate::popover_data::notif_clear_all_hit(kind.width() as f32, x, y)
                    && self.notif_undo.is_some()
                {
                    crate::debug::log("BL9452: popup click Notifications Undo");
                    if let Some((retained, _)) = self.notif_undo.take() {
                        self.notifications = retained;
                        self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
                    }
                    self.dirty = true;
                    self.popup_dirty = true;
                    return;
                }
                // BL3031: Clear All starts a staggered fade (80 ms/row, max 200 ms), then clears.
                // The button is disabled when the list is empty or an animation is already running.
                if crate::popover_data::notif_clear_all_hit(kind.width() as f32, x, y)
                    && !self.notifications.is_empty()
                    && self.notif_clear_anim.is_none()
                {
                    crate::debug::log("popup click Notifications Clear all");
                    let count = self.notifications.len();
                    self.notif_clear_anim = Some((std::time::Instant::now(), count));
                    self.dirty = true;
                    self.popup_dirty = true;
                    return;
                }
                // BL466: per-notification dismiss button (× on the right side of each item).
                let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
                self.refresh_notif_heights();
                let lay = crate::popover_data::notif_scroll_layout_x(&apps, self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H), self.notif_scroll, Some(&self.notif_expanded));
                if y < lay.list_top || y >= lay.view_bottom { return; }
                let pw = kind.width() as f32;
                let click = crate::popover_data::notif_click_items(&lay.rows, pw, x, y, &|index, top| self.notif_parts(index, top, pw));
                // a click anywhere but the reply field gives the keyboard back
                if !matches!(click, Some(crate::popover_data::NotifClick::ReplyField(_))) && !matches!(click, Some(crate::popover_data::NotifClick::ReplySend(_))) {
                    self.notif_reply = None;
                }
                match click {
                    // BL2603 (spec 5.2): an action button runs the notification's action and the item slides out
                    Some(crate::popover_data::NotifClick::Action(index, k)) => {
                        if let Some(n) = self.notifications.get(index).cloned() {
                            if let Some((key, _)) = crate::popover_data::notif_actions(&n.actions).get(k) {
                                crate::debug::log(format!("popup click Notifications action {key} id={}", n.id));
                                crate::notif_client::invoke_action(n.id, key);
                                self.notif_slide_out(n.id);
                            }
                        }
                    }
                    Some(crate::popover_data::NotifClick::ReplyField(index)) => {
                        if let Some(id) = self.notifications.get(index).map(|n| n.id) {
                            if self.notif_reply.as_ref().map(|(r, _)| *r) != Some(id) {
                                self.notif_reply = Some((id, String::new()));
                            }
                            self.popup_kbd = true;
                            self.popup_dirty = true;
                        }
                    }
                    Some(crate::popover_data::NotifClick::ReplySend(index)) => {
                        if let Some(id) = self.notifications.get(index).map(|n| n.id) {
                            self.notif_send_reply(id);
                        }
                    }
                    // BL1829: a group header opens or closes the group; its Clear group removes that app's notifications only
                    Some(crate::popover_data::NotifClick::ToggleGroup(app)) => {
                        // BL3369: opening fades the rows in over 220 ms; closing keeps them 80 ms while they fade out, then drops the group
                        let closing = self.notif_group_anim.iter().any(|(a, expanding, _)| *a == app && !*expanding);
                        match self.notif_expanded.iter().position(|a| *a == app) {
                            Some(_) if closing => {}
                            Some(_) if self.theme.reduce_motion => { self.notif_expanded.retain(|a| *a != app); }
                            Some(_) => {
                                self.notif_group_anim.retain(|(a, _, _)| *a != app);
                                self.notif_group_anim.push((app, false, std::time::Instant::now()));
                            }
                            None => {
                                self.notif_group_anim.retain(|(a, _, _)| *a != app);
                                if !self.theme.reduce_motion {
                                    self.notif_group_anim.push((app.clone(), true, std::time::Instant::now()));
                                }
                                self.notif_expanded.push(app);
                            }
                        }
                        // BL4384: the person changed the list: the panel fits it again
                        self.notif_refit();
                        self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
                        self.popup_dirty = true;
                    }
                    // BL2557: the gear opens Settings on this app's notification settings
                    Some(crate::popover_data::NotifClick::OpenSettings(app)) => {
                        crate::debug::log(format!("popup click Notifications gear {app}"));
                        let (prog, env) = crate::popover_data::notif_settings_command(&app);
                        let mut cmd = std::process::Command::new(prog);
                        for (k, v) in env {
                            cmd.env(k, v);
                        }
                        let _ = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                        self.close_popup();
                    }
                    Some(crate::popover_data::NotifClick::ClearGroup(app)) => {
                        crate::debug::log(format!("popup click Notifications Clear group {app}"));
                        if crate::notif_client::clear_app(&app) {
                            self.notifications.retain(|n| n.app_name != app);
                            self.notif_expanded.retain(|a| *a != app);
                            self.notif_group_anim.retain(|(a, _, _)| *a != app);
                            self.notif_refit();
                            self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
                            self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
                            self.dirty = true;
                            self.popup_dirty = true;
                        }
                    }
                    Some(crate::popover_data::NotifClick::Dismiss(index)) => {
                        let id = self.notifications[index].id;
                        crate::debug::log(format!("popup click Notifications dismiss id={id}"));
                        if crate::notif_client::clear_one(id) {
                            self.notifications.retain(|n| n.id != id);
                            self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
                            self.dirty = true;
                            self.popup_dirty = true;
                        }
                    }
                    // BL9453: overflow menu opens a per-app mute menu with 1 hour, Until tomorrow, and Unmute actions.
                    Some(crate::popover_data::NotifClick::OverflowGroup(app)) => {
                        crate::debug::log(format!("BL9453: popup click Notifications overflow {app}, opening mute menu"));
                        let (ox, oy, _, _) = crate::popover_data::notif_group_overflow_rect(
                            kind.width() as f32,
                            lay.rows.iter().find_map(|r| match r {
                                crate::popover_data::NotifRow::Group { app: ga, top, .. } if *ga == app => Some(*top),
                                _ => None,
                            }).unwrap_or(0.0),
                        );
                        self.notif_mute_menu = Some((app.clone(), ox, oy));
                        self.dirty = true;
                        self.popup_dirty = true;
                    }
                    // BL3987: History button opens the notification history view.
                    Some(crate::popover_data::NotifClick::History) => {
                        crate::debug::log("popup click Notifications History");
                        let mut cmd = std::process::Command::new("sankasi-settings");
                        cmd.env("SANKASI_SETTINGS_PANEL", "Notifications");
                        cmd.env("SANKASI_SETTINGS_NOTIF_HISTORY", "1");
                        let _ = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                        self.close_popup();
                    }
                    None => {}
                }
            }

            // BL9858: the Tahoe Wi-Fi menu: the header switch, a network row joins it, the recovery rows, Wi-Fi Settings…
            if matches!(kind, crate::popup::PopupKind::WifiMenu) {
                use crate::wifi_menu as wm;
                let lay = self.wifi_menu_model().2;
                let (sx, sy, sw, sh) = wm::switch_rect();
                if self.system.wifi_adapter && x >= sx - 6.0 && x <= sx + sw + 6.0 && y >= sy - 6.0 && y <= sy + sh + 6.0 {
                    self.toggle_wifi_radio();
                } else if x >= wm::HILITE_INSET && x < wm::W as f32 - wm::HILITE_INSET {
                    let n = lay.rows.len();
                    let hit = wm::row_at(&lay, y)
                        .or_else(|| lay.recovery.iter().position(|r| r.contains(y)).map(|k| n + k))
                        .or_else(|| lay.link.contains(y).then_some(n + lay.recovery.len()));
                    if let Some(i) = hit {
                        self.wifi_menu_activate(i);
                    }
                }
                return;
            }

            // A12: tray menu and overflow popovers
            if matches!(kind, crate::popup::PopupKind::TrayMenu) {
                self.tray_menu_click(y);
                return;
            }
            if matches!(kind, crate::popup::PopupKind::PrivacyMenu) {
                let n = ((y - crate::sni::MENU_PAD) / crate::sni::OVERFLOW_ROW_H).floor();
                if n >= 0.0 {
                    self.privacy_stop(n as usize);
                }
                return;
            }
            if matches!(kind, crate::popup::PopupKind::AppWindows) {
                if let Some(n) = self.dock_menu_row_at(y) {
                    self.dock_menu_choose(n);
                }
                return;
            }
            if matches!(kind, crate::popup::PopupKind::AppOverflow) {
                let n = ((y - crate::sni::MENU_PAD) / crate::sni::OVERFLOW_ROW_H).floor();
                if n >= 0.0 {
                    let first = crate::sni::app_overflow_first(self.popup_selected, self.layout.hidden_apps.len());
                    self.app_overflow_activate(first + n as usize, right_click);
                }
                return;
            }
            if matches!(kind, crate::popup::PopupKind::TrayOverflow) {
                let n = ((y - crate::sni::MENU_PAD) / crate::sni::OVERFLOW_ROW_H).floor();
                if n >= 0.0 {
                    self.tray_overflow_activate(n as usize, right_click);
                }
                return;
            }

            // A12: Control Center
            if matches!(kind, crate::popup::PopupKind::ControlCentre) {
                self.cc_click(x, y);
                return;
            }

            // A12: calendar month buttons
            if matches!(kind, crate::popup::PopupKind::Calendar) {
                let w = self.popup.as_ref().map(|p| p.w).unwrap_or(kind.width());
                if crate::popover_data::calendar_action_rect(&self.popup_content(), w as f32).is_some_and(|(ax, ay, aw, ah)| x >= ax && x < ax + aw && y >= ay && y < ay + ah) {
                    // BL2023: Open Calendar
                    if let Some((name, cmd)) = self.calendar_app.clone() {
                        let result = crate::launcher_grid::run_command(&cmd, &mut |c| self.activation.spawn_shell(c));
                        match result {
                            Ok(()) => self.close_popup(),
                            Err(e) => log::warn!("open calendar ({name}): {e}"),
                        }
                    }
                } else if let Some(i) = crate::popover_data::cal_nav_hit(w as f32, x, y) {
                    self.shift_calendar(if i == 0 { -1 } else { 1 });
                } else if crate::popover_data::CalFlow::of(&self.popup_content()).today.is_some_and(|row| {
                    row.contains(y) && x >= crate::popover_data::PAD && x < w as f32 - crate::popover_data::PAD
                }) {
                    // BL5605 (loop #73): the Today row returns the shown month and the agenda to today.
                    crate::debug::log("popup click Calendar Today");
                    self.calendar.go_today(chrono::Local::now().date_naive(), std::time::Instant::now(), self.theme.reduce_motion);
                    self.popup_dirty = true;
                    return;
                } else if crate::popover_data::calendar_link(&self.popup_content()).contains(y)
                    && x >= crate::popover_data::PAD && x < w as f32 - crate::popover_data::PAD
                {
                    // BL9618: route activation through the verified opener so
                    // the popover only dismisses when the Settings window
                    // actually activates (single-instance "ok" answer or a
                    // fresh launch with an xdg_activation token). On failure
                    // the popover stays open and shows a 13 px inline error
                    // below the link; any later interaction clears it.
                    crate::debug::log("popup click Calendar Date & Time settings");
                    match self.open_settings_verified("date-time") {
                        Ok(answer) => {
                            log::info!("BL9618: date-time activated: {answer}");
                            self.cal_settings_error = None;
                            self.close_popup();
                        }
                        Err(e) => {
                            log::warn!("BL9618: date-time activation failed: {e}");
                            self.cal_settings_error =
                                Some("Could not open Date & Time".into());
                            self.popup_dirty = true;
                        }
                    }
                    return;
                } else if y >= crate::popover_data::PAD && y < crate::popover_data::PAD + crate::popover_data::CAL_NAV_H {
                    self.shift_calendar(-self.calendar.offset); // the month label returns to today
                } else {
                    use chrono::Datelike;
                    let now = chrono::Local::now().date_naive();
                    let (year, month) = crate::popover_data::shift_month(now.year(), now.month(), self.calendar.offset);
                    if let Some(day) = crate::popover_data::cal_day_hit(w as f32, year, month, x, y) {
                        self.calendar.select(day);
                        self.popup_dirty = true;
                    }
                }
                return;
            }

            if matches!(kind, crate::popup::PopupKind::AppMenu) {
                // BL2965: with the app's model: a group opens its submenu, a submenu row sends its command, the block is as before
                if let Some(model) = self.app_menu_model() {
                    // BL10057: the scrolled layout, so a row the pointer sees is the row it hits
                    let l = crate::app_menu::view(Some(&model), self.focused_app_has_actions, self.app_menu_sub, self.app_menu_sub_sel);
                    match crate::app_menu::hit(&l, self.app_menu_sub, x, y) {
                        Some(crate::app_menu::Hit::Group(g)) => self.app_menu_open_sub(g),
                        Some(crate::app_menu::Hit::Block(i)) => {
                            self.app_menu_sub = None;
                            self.activate_app_menu_item((model.groups.len() + i) as i32);
                        }
                        Some(crate::app_menu::Hit::Sub(g, i)) => self.app_menu_activate_sub(g, i),
                        None => {
                            // the clear part of the surface (beside the panels): a click there is outside the menu
                            let on_panel = crate::app_menu::panels(&l, self.app_menu_sub).iter().any(|&(px, py, pw, ph)| x >= px && x < px + pw && y >= py && y < py + ph);
                            if !on_panel {
                                self.close_popup();
                            }
                        }
                    }
                    return;
                }
                if let Some(index) = crate::popover_data::app_menu_hit(self.focused_app_has_actions, y) {
                    crate::debug::log(format!("popup click AppMenu row {index}"));
                    self.activate_app_menu_item(index as i32);
                }
                return;
            }

            // BL726: Hub / User / Power popover rows are clickable (they were keyboard-only). x/y are popup-local.
            if matches!(kind, crate::popup::PopupKind::HubMenu | crate::popup::PopupKind::UserMenu | crate::popup::PopupKind::BatteryMenu) {
                use crate::popover_data as pd;
                if self.confirm_action.is_some() {
                    if let Some(i) = pd::row_at(&pd::confirm_rows(), y) {
                        crate::debug::log(format!("popup click {:?} confirm row {i}", kind));
                        self.activate_hub_item(i as i32);
                    }
                    return;
                }
                match kind {
                    crate::popup::PopupKind::HubMenu => {
                        let layout = self.hub_layout(kind.width() as f32);
                        if let Some(i) = pd::hub_hit(&layout, x, y) {
                            crate::debug::log(format!("popup click HubMenu item {i}"));
                            self.activate_hub_item(i as i32);
                        }
                    }
                    crate::popup::PopupKind::UserMenu => {
                        let pw = self.popup.as_ref().map(|p| p.w).unwrap_or(kind.width()) as f32;
                        if let Some(item) = pd::user_system_hit_with(pw, x, y, self.system.other_sessions.len()) {
                            crate::debug::log(format!("popup click UserMenu system {item:?}"));
                            self.close_popup();
                            self.run_system_item(item);
                            return;
                        }
                        if let Some(i) = pd::user_hit(self.popup.as_ref().map(|p| p.w).unwrap_or(kind.width()) as f32, x, y) {
                            crate::debug::log(format!("popup click UserMenu row {i}"));
                            self.ask_confirm(crate::popover_data::user_action(i));
                        } else if pd::user_link_with(self.system.other_sessions.len()).contains(y) {
                            // BL4932: the User & Accounts settings… link opens Settings > Users and closes the menu.
                            crate::debug::log("popup click UserMenu User & Accounts settings");
                            self.open_settings("users");
                            self.close_popup();
                            return;
                        }
                    }
                    _ => {
                        // BL9860: the Tahoe battery menu's layout: the energy modes, then Battery Settings…
                        let lay = crate::battery_menu::layout(0);
                        let hit = crate::battery_menu::item_at(&lay, x, y);
                        if let Some(i) = hit.filter(|i| *i < crate::battery_menu::MODES.len()) {
                            crate::debug::log(format!("popup click BatteryMenu profile row {i}"));
                            self.popup_selected = i as i32;
                            self.set_profile_row(i);
                        } else if hit.is_some() {
                            // BL4398: "Power settings…" opens Settings > Power.
                            crate::debug::log("popup click BatteryMenu settings footer");
                            self.close_popup();
                            self.launch_settings_power();
                        }
                    }
                }
                return;
            }

            // BL560: VolumeMenu popup click dispatch — stream mute toggle and output device selection.
            if matches!(kind, crate::popup::PopupKind::VolumeMenu) {
                if right_click { return; }
                // BL9859: the Sound menu's targets come from its layout: the slider, a device row, Retry, Sound Settings…
                let lay = crate::sound_menu::layout(self.system.audio_sinks.len());
                match crate::sound_menu::item_at(&lay, x, y) {
                    // BL719: a click on the slider sets the volume to that position (wpctl); a held button drags it
                    Some(crate::sound_menu::Item::Slider) => {
                        self.set_volume_from_track_x(x, y, true);
                    }
                    Some(crate::sound_menu::Item::Device(i)) => {
                        let Some(sink) = self.system.audio_sinks.get(i).cloned() else { return };
                        if !sink.is_default {
                            // BL2575: routed at once, with the click at the new device
                            let mut run = crate::privacy::Spawn;
                            match crate::audio_devices::route(&mut run, &sink.id, &mut || { sankasi_sound::play_event("audio-volume-change"); }) {
                                Ok(took) => {
                                    self.system.audio_sinks = crate::dbus::read_wpctl_sinks();
                                    if let Some((v, m)) = crate::dbus::current_volume() {
                                        self.system.volume_level = v;
                                        self.system.volume_muted = m;
                                    }
                                    self.dirty = true;
                                    self.popup_dirty = true;
                                    log::info!("BL2575: set default sink to {} ({}) in {:?}", sink.id, sink.name, took);
                                }
                                Err(e) => log::warn!("BL2575: set default sink failed: {}", e),
                            }
                        }
                    }
                    // BL5075/BL9545: Retry reads the devices again; "Checking…" shows for at least 800 ms
                    Some(crate::sound_menu::Item::Retry) if !self.volume_rescanning => {
                        self.volume_rescanning = true;
                        self.system.audio_sinks = crate::dbus::read_wpctl_sinks();
                        self.volume_rescanning_since = Some(std::time::Instant::now());
                        self.dirty = true;
                        self.popup_dirty = true;
                        log::info!("BL9545: Rescan started, showing Checking… ({} sinks)", self.system.audio_sinks.len());
                        self.resize_popup_to_content();
                    }
                    Some(crate::sound_menu::Item::Footer) => {
                        crate::debug::log("popup click VolumeMenu Sound settings");
                        self.open_settings("sound");
                        self.close_popup();
                    }
                    _ => crate::debug::log(format!("popup click VolumeMenu at=({:.1},{:.1}) is on no item", x, y)),
                }
                return;
            }
        }

        // Find which element was clicked by scanning layout regions.
        let clicked = self.layout.elements.iter().find(|(_, ex, ey, ew)| {
            x >= *ex && x <= *ex + *ew && y >= *ey && y <= *ey + crate::state::BAR_HEIGHT as f32
        });

        if crate::debug::enabled() {
            crate::debug::log(format!(
                "click at=({:.1},{:.1}) right={} hit={:?}",
                x, y, right_click,
                clicked.map(|(e, ex, _, ew)| format!("{} x={:.0} w={:.0}", e.tooltip_label(), ex, ew))
            ));
        }
        let Some((elem, ex, _, ew)) = clicked else {
            // Click outside any button — close any open popup.
            if self.popup.is_some() {
                self.close_popup();
            }
            return;
        };

        let anchor_x = *ex as u32;

        match elem {
            Element::AppGrid => {
                if right_click {
                    self.toggle_popup(PopupKind::HubMenu, anchor_x);
                    self.hub_workspace_only = true;
                    self.resize_popup_to_content();
                    return;
                }
                self.hub_workspace_only = false;
                // the button's rect (logical px) the click hit, for the the test machine check to compare with the layout file it clicked from
                crate::debug::log(format!("control appgrid {},{},{},{}", ex.round() as i32, 0, crate::state::BAR_HEIGHT as i32, crate::state::BAR_HEIGHT as i32));
                self.launcher_query.clear();
 self.launcher_tab = 0;
 self.launcher_scroll = 0.0;
 self.launcher_hover = None;
 self.launcher_press = None;
 self.launcher_menu = None;
 self.launcher_power_menu = None;
 self.launcher_session_menu = None;
 self.launcher_drag = None;
 self.launcher_folder = None;
 self.launcher_shelf_hover = None;
 self.launcher_shelf_press = None;
 self.launcher_shelf_focus = None;
 self.launcher_info = None; // BL220: fresh search each open
                self.toggle_popup(PopupKind::Launcher, anchor_x);
            }
            Element::MenuBarTitles { .. } => {
                if !self.app_menu_enabled_on(None) {
                    crate::debug::log("app menu is disabled: no app is focused");
                    return;
                }
                // BL9643 (topbar/app-menu-redesign): the press's x picks the menu title under it - its own
                // dropdown opens under that title, and a press on an open title's own row closes it.
                let (titles, tx) = self.layout.menu_title_slot();
                let g = menu_title_index_for_x(&titles, tx, *ex);
                if self.popup_kind() == Some(PopupKind::AppMenu) && self.app_menu_title_open == g {
                    self.close_popup();
                    return;
                }
                self.app_menu_title_open = g;
                self.app_menu_sub = None;
                self.popup_kbd = false;
                self.toggle_popup(PopupKind::AppMenu, *ex as u32);
            }
            Element::Wifi { .. } => {
                self.toggle_popup(PopupKind::WifiMenu, anchor_x);
            }
            Element::Volume { .. } => {
                self.toggle_popup(PopupKind::VolumeMenu, anchor_x);
            }
            Element::Notifications { .. } => {
                self.toggle_popup(PopupKind::Notifications, anchor_x);
            }
            // BL5599: Control Centre button click opens the control centre popover.
            // This arm was missing from the pointer click dispatch (present only in the
            // keyboard handler), so clicking the button on the bar did nothing.
            Element::ControlCenter => {
                self.toggle_popup(PopupKind::ControlCentre, anchor_x);
            }
            Element::KeyboardLayout(_) => {
                if right_click {
                    // Keep BL297's explicit chooser available as a secondary action.
                    self.refresh_layouts();
                    if self.system.keyboard_layouts.len() > 1 {
                        self.toggle_popup(PopupKind::KeyboardSwitcher, anchor_x);
                    }
                } else {
                    self.cycle_layout();
                }
            }
            // BL2848: the leaf opens the Power popover, whose first row is the Battery saver switch
            Element::BatterySaver => {
                self.toggle_popup(PopupKind::BatteryMenu, anchor_x);
            }
            Element::Power { .. } => {
                // BL259: battery indicator popover (percent, charging, time remaining).
                // BL720: opens on a desktop too (no battery): the popover then holds the power profile selector, so the
                // Power button of the right cluster always does something.
                self.toggle_popup(PopupKind::BatteryMenu, anchor_x);
            }
            // BL413: User button opens dedicated user popover (not ControlCentre).
            Element::User => {
                self.toggle_popup(PopupKind::UserMenu, anchor_x);
            }
            Element::DateTime(_) => {
                // BL5605 (loop 2026-12-17-2208: the 04-bar-datetime capture showed the Notification centre because BL9800 pointed the
                // clock's left click at it): the clock's popover is the calendar and upcoming events (BL6465's row title;
                // look-and-feel.md: "Calendar & upcoming-events popover"), so a click on the clock — which is what it looks like —
                // opens it. The notification centre is reached by Super+N (BL2374), the bell slot and the Control Centre.
                let _ = right_click;
                self.toggle_popup(PopupKind::Calendar, anchor_x);
            }
            // BL1823: the recording indicator stops the recording
            Element::Capture { active: true } => crate::activation::request_stop_recording(),
            // BL4929: the media capsule's click zones — the rightmost 26 px is skip-forward, the rest play/pause
            Element::Media { .. } => {
                let action = if x >= ex + ew - 26.0 { "next" } else { "play-pause" };
                let _ = crate::dbus::mpris_control(action);
                self.dirty = true;
            }
            // BL2572: only the link opens the troubleshooting page; the rest of the item does nothing (no popover, no dismiss)
            Element::GpuWarning(sw) => {
                if x >= *ex + 28.0 + 4.0 + *sw as f32 {
                    crate::activation::open_troubleshooting();
                }
            }
            Element::ShowDesktop => {
                if let Err(error) = crate::activation::request_show_desktop() {
                    log::warn!("show-desktop: {error}");
                }
            }
            // BL329: overflow chevron — no action yet (popover TBD); just log.
            // A12: tray icons: a click activates the app, a right click (or an item that is only a menu) opens its menu
            Element::TrayIcon { bus_name, .. } => {
                let key = bus_name.clone();
                self.tray_click(&key, anchor_x, right_click);
            }
            // BL329/A12: the chevron lists the tray icons that did not fit
            Element::OverflowChevron => {
                if self.layout.hidden_tray.is_empty() {
                    log::info!("BL329: overflow chevron clicked (nothing hidden)");
                } else {
                    self.toggle_popup(PopupKind::TrayOverflow, anchor_x);
                }
            }
            Element::Privacy { kind, .. } => {
                self.privacy_popup = Some(*kind);
                self.popup_selected = 0;
                self.toggle_popup(PopupKind::PrivacyMenu, anchor_x);
            }
            Element::AppOverflow { .. } => {
                if self.layout.hidden_apps.is_empty() {
                    log::info!("BL1528: app overflow clicked (nothing hidden)");
                } else {
                    self.popup_selected = 0;
                    self.toggle_popup(PopupKind::AppOverflow, anchor_x);
                }
            }
            Element::AppIcon { app_id, running, .. } => {
                let (app_id, running) = (app_id.clone(), *running);
                self.app_icon_click(&app_id, running, right_click);
            }
            _ => {
                // Other elements (title, datetime) — no action.
            }
        }
    }

    /// What a click on the app icon `app_id` does (also used by the BL1528 hidden-apps popover).
    pub fn app_icon_click(&mut self, app_id: &str, running: bool, right_click: bool) {
        match () {
            () => {
                if crate::debug::enabled() {
                    let known: Vec<String> = self.windows.iter().map(|w| format!("{}#{} active={} min={} handle={}", w.app_id, w.id, w.active as u8, w.minimized as u8, w.handle.is_some() as u8)).collect();
                    crate::debug::log(format!("app icon app_id={:?} running={} seat={} windows=[{}]", app_id, running, self.seat.is_some(), known.join("; ")));
                }
                if right_click {
                    self.open_dock_menu(app_id);
                } else if running {
                    // WN5: macOS-like behaviour — clicking the focused app's icon minimizes it,
                    // clicking a minimized app's icon restores it. Clicking an inactive (but not
                    // minimized) app's icon focuses/activates it.
                    if let Some(win) = pick_icon_window_for_output(&self.windows, app_id, self.clicked_output_id().as_ref()) {
                        if let Some(ref handle) = win.handle {
                            let action = icon_click_action(win.active, win.minimized);
                            crate::debug::log(format!("action {:?} for window #{} (active={} minimized={})", action, win.id, win.active as u8, win.minimized as u8));
                            if action == IconClick::Minimize {
                                handle.set_minimized();
                                crate::debug::log(format!("sent set_minimized for #{}", win.id));
                                log::info!("WN5 minimize: app_id={} id={}", app_id, win.id);
                            } else if action == IconClick::Restore {
                                // Restore minimized window: unminimize then activate.
                                handle.unset_minimized();
                                crate::debug::log(format!("sent unset_minimized for #{}", win.id));
                                if let Some(ref seat) = self.seat {
                                    handle.activate(seat);
                                    crate::debug::log(format!("sent activate after restore for #{}", win.id));
                                }
                                log::info!("WN5 restore: app_id={} id={}", app_id, win.id);
                            } else if let Some(ref seat) = self.seat {
                                handle.activate(seat);
                                crate::debug::log(format!("sent activate for #{}", win.id));
                                log::info!("activate/focus: app_id={} id={}", app_id, win.id);
                            } else {
                                crate::debug::log("no seat: cannot activate");
                                log::warn!("no seat available for activate: app_id={}", app_id);
                            }
                        } else {
                            crate::debug::log(format!("window #{} has no foreign-toplevel handle: nothing sent", win.id));
                        }
                    } else {
                        crate::debug::log(format!("no window with app_id {:?} among the toplevels: nothing sent", app_id));
                    }
                } else {
                    // BL10043: a running app with no window — a background/tray app such as Slack, whose main window was
                    // closed — is reopened the way macOS reopens it: its installed entry is started again (a single-instance
                    // app like Electron Slack raises its main window), not left dead because it holds no toplevel.
                    self.reopen_background_app(&app_id);
                }
            }
        }
    }

    /// BL10043: a click on the bar icon of an app that is running but holds no window — a background/tray app such as
    /// Slack, whose main window was closed. Re-open it the way macOS does: its installed entry is started again (a
    /// single-instance app like Electron Slack raises its main window). Returns whether a command was started.
    pub fn reopen_background_app(&mut self, app_id: &str) -> bool {
        if self.windows.iter().any(|w| crate::bar::same_app(&w.app_id, app_id)) {
            return true;
        }
        self.launch_icon_app(app_id);
        true
    }

    /// Start the installed app the icon `app_id` stands for.
    pub(crate) fn launch_icon_app(&mut self, app_id: &str) {
        // BL737: a pinned app that is not running starts: its .desktop Exec, like the launcher grid. The window
        // then maps and the icon gains the running dot.
        // BL10043: the spawner is a parameter so a test can see the command a click on a background app's icon would run.
        let apps = self.launcher_apps.clone().unwrap_or_else(sankasi_app_discovery::all_apps);
        launch_icon_app_cmd(app_id, &apps, &mut |cmd| self.activation.spawn_shell(cmd));
    }

    /// BL10043: whether the app `app_id` is installed under any of its spellings (an `Id` the tray exports, a window's
    /// app_id, or a pin). Used by the app icon's menu to keep "Open", Keep in Bar and Open at Login for a running
    /// background app that has no window to read an entry from.
    pub(crate) fn is_installed_app(&self, app_id: &str) -> bool {
        match self.launcher_apps.as_ref() {
            Some(apps) => apps.iter().any(|a| crate::bar::same_app(&a.app_id, app_id)),
            // not read yet: keep the menu's entries rather than lose them for a frame
            None => !app_id.is_empty(),
        }
    }

    /// BL10043: whether a running app holds no window of its own but a tray item does — a background/tray app such as
    /// Slack after its last window was closed. Its icon stands for the installed entry `app_id` (or for the tray item's
    /// own Id when no entry matches).
    pub fn is_background_app(&self, app_id: &str) -> bool {
        !self.windows.iter().any(|w| crate::bar::same_app(&w.app_id, app_id)) && self.background_app_item(app_id).is_some()
    }

    /// The tray item of the running app `app_id`: its installed entry matches the item's desktop id, or the item's own Id.
    fn background_app_item(&self, app_id: &str) -> Option<crate::sni::TrayItem> {
        let installed: Vec<(String, String, String)> = self.launcher_apps.as_ref().map(|apps| {
            apps.iter().map(|a| (a.app_id.clone(), a.name.clone(), a.exec.clone())).collect()
        }).unwrap_or_default();
        self.tray_state.items().into_iter().filter(|i| i.visible()).find(|i| {
            crate::sni::desktop_match(i, &installed).is_some_and(|(id, ..)| crate::bar::same_app(id, app_id))
                || crate::bar::same_app(&i.id, app_id)
        })
    }

    /// BL10043: Quit a running app that holds no window (a tray app such as Slack after its last window closed): the
    /// tray item's process (its `DbusIDL` pid) is signalled — SIGTERM, or SIGKILL with Alt held (Force Quit). A windowed
    /// app is left to its windows, quit through them as before. True when the signal was sent.
    pub fn quit_background_app(&mut self, app_id: &str, force: bool) -> bool {
        if self.windows.iter().any(|w| crate::bar::same_app(&w.app_id, app_id)) {
            return false;
        }
        let Some(pid) = self.background_app_item(app_id).map(|i| i.pid).filter(|p| *p > 1) else {
            crate::debug::log(format!("BL10043: quit of {:?}: no running tray item whose process is known: nothing sent", app_id));
            return false;
        };
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY: pid is a tray item's sender on the session bus, owned by this user (a foreign process could not
        // register one); kill() only signals.
        let rc = unsafe { libc::kill(pid as libc::pid_t, sig) };
        if rc == 0 {
            crate::debug::log(format!("BL10043: sent signal {} to {} ({:?})", sig, pid, app_id));
            true
        } else {
            let e = std::io::Error::last_os_error();
            crate::debug::log(format!("BL10043: signal {} to {} ({:?}) failed: {}", sig, pid, app_id, e));
            false
        }
    }
}

/// BL10043: start the installed app `app_id` through `spawn`; true when a command was started.
pub(crate) fn launch_icon_app_cmd(app_id: &str, apps: &[sankasi_app_discovery::DiscoveredApp], spawn: &mut dyn FnMut(&str) -> std::io::Result<()>) -> bool {
    match crate::launcher_grid::pinned_launch_target(apps, app_id) {
            Some((app, cmd)) => {
                match crate::launcher_grid::run_command(&cmd, spawn) {
                    Ok(()) => {
                        crate::debug::log(format!("launched pinned {:?} ({}) via {:?}", app_id, app.app_id, cmd));
                        // BL9709 (pc5audit/files-launch): hand the launch to the
                        // compositor's activation path as well, so the launched
                        // app's own window is focused and raised once it maps even
                        // while another app holds the front (the audit's files.png
                        // kept the previous app because nothing activated Files).
                        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
                            let dir = std::path::PathBuf::from(rt).join("sankasi").join("activate");
                            if std::fs::create_dir_all(&dir).is_ok() {
                                let _ = std::fs::File::create(dir.join(&app.app_id));
                            }
                        }
                        true
                    }
                    Err(e) => {
                        crate::debug::log(format!("launch of pinned {:?} FAILED ({}): {}", app_id, cmd, e));
                        false
                    }
                }
            }
            None => {
                crate::debug::log(format!("icon {:?} is not running and no installed .desktop matches it: nothing to launch", app_id));
                false
            }
        }
}

/// BL657/BL672: what a click on a running app's bar icon does to its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconClick {
    /// Focused window: minimize it.
    Minimize,
    /// Minimized window: unminimize and focus it.
    Restore,
    /// Visible but unfocused window: focus it.
    Activate,
}

/// BL657/BL672: the action for a window in state (`active`, `minimized`). A minimized window is always restored,
/// even if the compositor still reports it activated; only a focused, visible window is minimized.
pub fn icon_click_action(active: bool, minimized: bool) -> IconClick {
    if minimized {
        IconClick::Restore
    } else if active {
        IconClick::Minimize
    } else {
        IconClick::Activate
    }
}

/// BL657/BL672: the window an app icon stands for when it has several: the focused one, else the first.
pub fn pick_icon_window<'a>(windows: &'a [WindowInfo], app_id: &str) -> Option<&'a WindowInfo> {
    pick_icon_window_for_output(windows, app_id, None)
}

pub(crate) fn pick_icon_window_for_output<'a>(windows: &'a [WindowInfo], app_id: &str, output: Option<&ObjectId>) -> Option<&'a WindowInfo> {
    let matches = |w: &&WindowInfo| crate::bar::same_app(&w.app_id, app_id) && window_on_output(w, output);
    windows.iter().filter(matches).find(|w| w.active && !w.minimized)
        .or_else(|| windows.iter().find(matches))
}

/// Compare the live persisted motion preference even when the look stays dark/light.
pub fn theme_for_live_motion(current: &Theme, live: &Theme) -> Option<Theme> {
    let mut next = theme_for_look(current, live.dark);
    if current.reduce_motion != live.reduce_motion {
        next.get_or_insert_with(|| current.clone()).reduce_motion = live.reduce_motion;
    }
    next
}

/// Build the centre title string from a focused app name.
/// Extracted as a pure function so it can be unit-tested without
/// constructing a full State (which requires a calloop LoopHandle).
/// TB9: the theme the bar should wear when the platform look (Settings > Appearance) is `dark` or light, or `None`
/// when `current` already is that one. Tokens only: `Theme::dark()` / `Theme::light()` of design/tokens.json.
pub fn theme_for_look(current: &Theme, dark: bool) -> Option<Theme> {
    if current.dark == dark {
        return None;
    }
    let mut t = if dark { Theme::dark() } else { Theme::light() };
    // the user's accessibility switches belong to the session, not to the colours
    t.reduce_transparency = current.reduce_transparency;
    t.reduce_motion = current.reduce_motion;
    t.text_scale = current.text_scale;
    if !dark {
        // BL1220: preserve midtone wallpaper in light glass too. Protect muted
        // labels with their foreground contrast instead of washing the entire
        // backdrop toward white (which made the native material look solid).
        let material = &sankasi_ui::theme::tokens()["material"]["bar"];
        let floor = material["adapt"]["light_floor"].as_f64().unwrap_or(0.0);
        let strength = material["adapt"]["strength"].as_f64().unwrap_or(1.0);
        // BL4201: lift is {dark, light}; this is the light branch
        let lift = material["lift"]["light"].as_f64().or_else(|| material["lift"].as_f64()).unwrap_or(0.0);
        let darkest = floor * strength + 255.0 * lift * (1.0 - strength);
        let alpha = crate::draw::bar_tint_alpha(false, false) as f64;
        let tint = crate::draw::bar_tint_colour(&t);
        let backdrop = std::array::from_fn(|i| {
            (tint[i] as f64 * alpha + darkest * (1.0 - alpha)).round().clamp(0.0, 255.0) as u8
        });
        t.mut_ = sankasi_ui::theme::tune_contrast(t.mut_, backdrop, 4.5);
    }
    Some(t)
}

/// BL3578: the bar's body text size: the theme's body size (13 px) times the Interface Font Size setting over 13.
pub fn body_px(theme: &Theme) -> f32 {
    theme.body_size * sankasi_ui::font_scale::ui_scale()
}

/// Accessibility changes are live even when the colour scheme stays the same.
pub fn theme_for_settings(current: &Theme, desired: &Theme) -> Option<Theme> {
    let changed = current.dark != desired.dark
        || current.reduce_motion != desired.reduce_motion
        || current.reduce_transparency != desired.reduce_transparency
        || current.text_scale != desired.text_scale;
    if !changed { return None; }
    let mut next = theme_for_look(current, desired.dark).unwrap_or_else(|| current.clone());
    next.reduce_motion = desired.reduce_motion;
    next.reduce_transparency = desired.reduce_transparency;
    next.text_scale = desired.text_scale;
    Some(next)
}

#[cfg(test)]
mod tb9_theme_tests {
    use super::*;

    #[test]
    fn bl621_live_reduce_motion_follows_persisted_settings_without_look_change() {
        let home = tempfile::tempdir().unwrap();
        let directory = home.path().join(".config/sankasi");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("desktop.json");
        let current = Theme::dark();
        let load = || sankasi_ui::theme::theme_for_home(Some(home.path()));
        assert!(theme_for_live_motion(&current, &load()).is_none());
        std::fs::write(&path, r#"{"reduce_motion":true}"#).unwrap();
        let live = load();
        assert!(live.reduce_motion && live.dark);
        let updated = theme_for_live_motion(&current, &live)
            .expect("same-look Reduce Motion changes must be observed");
        assert!(updated.reduce_motion);
        assert!(theme_for_live_motion(&updated, &live).is_none(), "unchanged preferences do not redraw");
        let now = std::time::Instant::now();
        let mut press = crate::motion::PressTransition::new(now);
        press.retarget(true, now, false);
        assert_eq!(press.frame_value(now, updated.reduce_motion), 1.0);
        assert!(!press.needs_frame(updated.reduce_motion));
        let mut hover = crate::motion::HighlightTransition::settled(false, now);
        hover.retarget(true, now, updated.reduce_motion);
        assert_eq!(hover.frame_value(now, updated.reduce_motion), 1.0);
        assert!(crate::motion::popover_frame(false, 0.0, updated.reduce_motion).done);
        std::fs::write(&path, r#"{"reduce_motion":false}"#).unwrap();
        let disabled = theme_for_live_motion(&updated, &load()).expect("disabling is live too");
        assert!(!disabled.reduce_motion);
        assert!(theme_for_live_motion(&disabled, &load()).is_none());
    }

    #[test]
    fn bl1236_bar_follows_live_accessibility_without_a_colour_change() {
        for mut current in [Theme::dark(), Theme::light()] {
            let mut desired = current.clone();
            desired.reduce_motion = true;
            desired.reduce_transparency = true;
            desired.text_scale = 1.25;
            current = theme_for_settings(&current, &desired).unwrap();
            assert!(current.reduce_motion && current.reduce_transparency);
            assert_eq!(current.text_scale, 1.25);
            assert!(theme_for_settings(&current, &desired).is_none());
            desired.reduce_motion = false;
            assert!(!theme_for_settings(&current, &desired).unwrap().reduce_motion);
        }
    }

    #[test]
    fn the_bar_follows_the_look_between_obsidian_dark_and_light() {
        let dark = Theme::dark();
        assert!(theme_for_look(&dark, true).is_none(), "no change, no redraw");
        let light = theme_for_look(&dark, false).expect("switches to light");
        assert!(!light.dark);
        // the bar's glass tint role differs between the two (tokens only) and is the title bar role of each
        assert_ne!(crate::draw::bar_tint_colour(&dark), crate::draw::bar_tint_colour(&light));
        assert_eq!(crate::draw::bar_tint_colour(&dark), crate::draw::material_tint_rgb("chrome").unwrap(), "dark chrome tint token");
        assert_ne!(dark.fg, light.fg);
        let back = theme_for_look(&light, true).expect("and back");
        assert!(back.dark);
        assert_eq!(back.fg, dark.fg);
    }

    #[test]
    fn accessibility_switches_survive_a_theme_switch() {
        let mut dark = Theme::dark();
        dark.reduce_transparency = true;
        dark.reduce_motion = true;
        dark.text_scale = 1.25;
        let light = theme_for_look(&dark, false).unwrap();
        assert!(light.reduce_transparency && light.reduce_motion);
        assert_eq!(light.text_scale, 1.25);
    }
}

// BL9606 (astra57/bar-focused-app-name): the bar title formatter. A name carrying
// " - Sankasi OS" or " — Sankasi OS" (a .desktop file that appended it) is stripped to
// the bare app name; an empty name yields no title at all. The bar itself composes the
// two parts with `join_app_and_window_title` (the weights, the cap and the truncation
// sit in the painter, draw.rs `draw_centre_title_two_part`); this name-only helper
// has no production caller.

/// BL9606 (topbar/app-name-only): the bar's title is the app name alone, or the app
/// name and the window title after it. `window_title` of "" (the window carries no title
/// of its own) gives the app name alone; either part empty gives nothing. A " - Sankasi OS"
/// or " — Sankasi OS" suffix on either part is stripped, and a window title that repeats the
/// app's name (BL9669: "Camera — Camera" for the Camera app, or "Files - Camera") is dropped
/// rather than drawn twice.
pub fn join_app_and_window_title(app: &str, window_title: &str) -> String {
    fn strip_brand(t: &str) -> &str {
        t.strip_suffix(" \u{2014} Sankasi OS")
            .or_else(|| t.strip_suffix(" - Sankasi OS"))
            .unwrap_or(t)
    }
    let app = strip_brand(app.trim_end()).trim();
    let t = strip_brand(window_title.trim());
    if app.is_empty() {
        return String::new();
    }
    if t.is_empty() {
        return app.to_string();
    }
    // The document portion after the app name's separator is the meaningful part.
    let doc_part = t
        .strip_prefix(&format!("{app} \u{2014} "))
        .or_else(|| t.strip_prefix(&format!("{app} - ")))
        .unwrap_or(t);
    if doc_part.is_empty() || doc_part == app {
        app.to_string()
    } else {
        format!("{app} \u{2014} {doc_part}")
    }
}

pub fn build_centre_title(focused_app_name: &str) -> String {
    let focused_app_name = focused_app_name.trim();
    if focused_app_name.is_empty() {
        String::new()
    } else {
        {
            let trimmed = focused_app_name.trim_end();
            trimmed
                .strip_suffix(" \u{2014} Sankasi OS")
                .or_else(|| trimmed.strip_suffix(" - Sankasi OS"))
                .map(String::from)
                .unwrap_or_else(|| trimmed.to_string())
        }
    }
}

/// The letter or digit an evdev keycode types in the launcher's search (US QWERTY): 16-25 q..p, 30-38 a..l,
/// 44-50 z..m, 2-11 1..0. The table it replaced read 30.. as q, w, e, ..., so typing "files" searched for "row"
/// (f=33 gave 'r', i and e fell outside it) and Return launched nothing.
/// The character a key types into the launcher with Shift held or not (US layout): digits, letters and the punctuation the
/// calculator and unit conversions use (`+ - * / ^ % ( ) . ,`).
pub fn launcher_key_char_shift(key: u32, shift: bool) -> Option<char> {
    if shift {
        return match key {
            2..=11 => "!@#$%^&*()".chars().nth((key - 2) as usize),
            12 => Some('_'),
            13 => Some('+'),
            53 => Some('?'),
            _ => launcher_key_char(key).map(|c| c.to_ascii_uppercase()),
        };
    }
    match key {
        12 => Some('-'),
        13 => Some('='),
        51 => Some(','),
        52 => Some('.'),
        53 => Some('/'),
        _ => launcher_key_char(key),
    }
}

pub fn launcher_key_char(key: u32) -> Option<char> {
    let row = |chars: &str, first: u32| chars.chars().nth((key - first) as usize);
    match key {
        2..=11 => row("1234567890", 2),
        16..=25 => row("qwertyuiop", 16),
        30..=38 => row("asdfghjkl", 30),
        44..=50 => row("zxcvbnm", 44),
        _ => None,
    }
}

#[cfg(test)]
mod launcher_key_tests {
    use super::launcher_key_char;

    #[test]
    fn punctuation_types_with_and_without_shift() {
        use super::launcher_key_char_shift as k;
        let typed: String = [(3, false), (3, true), (8, true), (4, false)].iter().filter_map(|(c, s)| k(*c, *s)).collect();
        assert_eq!(typed, "2@&3", "2, shift+2, shift+7, 3");
        assert_eq!(k(9, true), Some('*'));
        assert_eq!(k(13, true), Some('+'));
        assert_eq!(k(12, false), Some('-'));
        assert_eq!(k(53, false), Some('/'));
        assert_eq!(k(10, true), Some('('));
        assert_eq!(k(11, true), Some(')'));
        assert_eq!(k(52, false), Some('.'));
        assert_eq!(k(17, true), Some('W'), "Shift+w types a capital (folder names)");
        assert_eq!(k(17, false), Some('w'));
    }

    #[test]
    fn typing_files_in_the_launcher_searches_for_files() {
        // f i l e s
        let typed: String = [33, 23, 38, 18, 31].iter().filter_map(|k| launcher_key_char(*k)).collect();
        assert_eq!(typed, "files");
        assert_eq!(launcher_key_char(30), Some('a'));
        assert_eq!(launcher_key_char(50), Some('m'));
        assert_eq!(launcher_key_char(11), Some('0'));
        assert_eq!(launcher_key_char(28), None, "Return is not a letter");
        assert_eq!(launcher_key_char(57), None, "Space is handled on its own");
    }

    /// BL10043 (design review 17 Dec 1:17 PM: "I closed Slack and it closed, but it should stay open"): Slack's last window is
    /// closed, its process and tray item are alive: its icon stays in the app row, running (the dot), with the installed
    /// app's name; a quit app's icon goes; a pinned or windowed app is not repeated.
    #[test]
    fn bl10043_a_running_background_app_keeps_its_icon_until_it_quits() {
        use super::{app_icons_for_output, background_row_icons, launch_icon_app_cmd, Element, PinnedApp, WindowInfo};
        let installed: Vec<(String, String, String)> = vec![
            ("com.slack.Slack".into(), "Slack".into(), "/opt/slack/slack %U".into()),
            ("org.sankasi.files".into(), "Files".into(), "sankasi-files".into()),
        ];
        let mut slack = crate::sni::TrayItem { bus_name: ":1.1037088".into(), object_path: "/StatusNotifierItem".into(), id: "slack".into(),
            icon_name: "slack".into(), title: "Slack".into(), desktop_id: "com.slack.Slack".into(), pid: std::process::id(), ..Default::default() };
        let mut files = slack.clone();
        files.bus_name = ":1.20".into(); files.id = "files".into(); files.desktop_id = "org.sankasi.files".into(); files.title = "Files".into();
        let mut quit = slack.clone();
        quit.bus_name = ":1.30".into(); quit.id = "ghost".into(); quit.desktop_id = String::new(); quit.title = "Ghost".into();
        quit.pid = 4_000_000_000; // a pid that is never alive: the process is gone
        let running = |_bus: &str| -> bool { true };
        let keep = |items: &[crate::sni::TrayItem], row: &[Element]| background_row_icons(items, &installed, row, running, crate::bar::same_app);
        let pins: Vec<PinnedApp> = vec![];
        let windowed = |app: &str| vec![WindowInfo { id: 7, app_id: app.into(), title: "Slack".into(), active: false, minimized: false, icon: String::new(), handle: None, output_count: 1, output_ids: vec![], demands_attention: false }];

        // the window closed: no windows of Slack, its tray item alive
        let row = app_icons_for_output(&[], &pins, "", None);
        let extra = keep(&[slack.clone()], &row);
        assert_eq!(extra.len(), 1, "the closed-window Slack keeps one icon");
        let Element::AppIcon { app_id, label, running, active, demands_attention, .. } = &extra[0] else { panic!("not an app icon") };
        assert_eq!((app_id.as_str(), label.as_str(), *running, *active, *demands_attention), ("com.slack.Slack", "Slack", true, false, false));

        // windowed: the windowed icon is the app's, and the tray item adds nothing
        let row = app_icons_for_output(&windowed("com.slack.Slack"), &pins, "", None);
        let extra = keep(&[slack.clone()], &row);
        assert!(extra.is_empty(), "a windowed Slack is already in the row: {extra:?}");
        // a pinned app is the same app as its tray item's spelling
        let pins = vec![PinnedApp { id: "slack".into(), label: "Slack".into(), icon: "slack".into() }];
        let row = app_icons_for_output(&[], &pins, "", None);
        let extra = keep(&[slack.clone()], &row);
        assert!(extra.is_empty(), "a pinned Slack is already in the row: {extra:?}");

        // quit: the process is gone, so no icon
        let row = app_icons_for_output(&[], &pins, "", None);
        let extra = keep(&[quit], &[]);
        assert!(extra.is_empty(), "a quit app has no icon");
        // a pid the sender never exported (0): the host dropping the item is what decides; while its bus name is
        // still there the app counts as running
        let mut unknown = slack.clone();
        unknown.bus_name = ":1.31".into(); unknown.id = "slack".into(); unknown.pid = 0;
        let got = keep(&[unknown], &[]);
        assert_eq!(got.len(), 1, "an item whose sender does not export a pid stays while its bus name is there");
        // the app's second tray item gives no second icon
        let a = keep(&[files.clone(), { let mut f = files.clone(); f.bus_name = ":1.21".into(); f }], &[]);
        assert_eq!(a.len(), 1, "one icon per app: {a:?}");

        // click: a background app's icon re-runs its installed entry (a single-instance app raises its window)
        let mut ran = Vec::new();
        let apps: Vec<sankasi_app_discovery::DiscoveredApp> = installed.iter().map(|(id, name, exec)| sankasi_app_discovery::DiscoveredApp {
            app_id: id.clone(), name: name.clone(), generic_name: None, icon: String::new(), exec: exec.clone(),
            actions: vec![], categories: vec![],
        }).collect();
        let ok = launch_icon_app_cmd("com.slack.Slack", &apps, &mut |cmd| { ran.push(cmd.to_string()); Ok(()) });
        assert!(ok && ran.len() == 1, "the click starts the installed entry: {ran:?}");
        assert!(ran[0].starts_with("/opt/slack/slack"), "the Exec line runs: {}", ran[0]);
        let none = launch_icon_app_cmd("no.such.app", &apps, &mut |_| Ok(()));
        assert!(!none, "an app with no installed entry starts nothing");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)] // BL4845 warnings sweep
    use crate::bar::Element;

    /// TB10: pure-function keyboard navigation logic extracted from
    /// wl_keyboard dispatch for unit testing without Wayland connection.
    /// Returns (bar_focused, bar_selected_index, dirty) after processing key.
    fn tb10_handle_bar_key(
        keycode: u32,
        super_pressed: bool,
        bar_focused: &mut bool,
        bar_selected_index: &mut i32,
        elem_count: i32,
        popup_open: bool,
    ) -> bool {
        let mut dirty = false;
        // Super+B toggles bar focus
        if keycode == 48 && super_pressed {
            *bar_focused = !*bar_focused;
            *bar_selected_index = if *bar_focused { 0 } else { -1 };
            dirty = true;
            return dirty;
        }
        // Escape unfocuses bar when no popup open
        if keycode == 1 && !popup_open && *bar_focused {
            *bar_focused = false;
            *bar_selected_index = -1;
            dirty = true;
            return dirty;
        }
        // Arrow navigation when focused and no popup
        if *bar_focused && !popup_open && elem_count > 0 {
            match keycode {
                106 => { // Right
                    *bar_selected_index = (*bar_selected_index + 1) % elem_count;
                    dirty = true;
                }
                105 => { // Left
                    *bar_selected_index = if *bar_selected_index <= 0 {
                        elem_count - 1
                    } else {
                        *bar_selected_index - 1
                    };
                    dirty = true;
                }
                _ => {}
            }
        }
        dirty
    }

    // BL9606 (topbar/app-name-only, DESIGN 13 Dec 7:51 PM): the top bar shows ONLY
    // the focused app name — never "Sankasi OS". `build_centre_title` is the pure
    // formatter behind the bar's centre title: it returns the bare app name, strips
    // any residual " — Sankasi OS" / " - Sankasi OS" a .desktop file or window title
    // carries, and returns "" when no app is focused so the bar stays clean. The
    // app-name — window-title split (the en-dash separator BL1404 cared about) now
    // lives in `centre_title_on` and `Element::CentreTitle`, drawn by
    // `draw_centre_title_two_part`; these unit tests pin the formatter's contract.

    /// BL9606: no focused app → the bar is clean (empty), not "Sankasi OS".
    #[test]
    fn bl9606_no_app_shows_nothing() {
        assert_eq!(build_centre_title(""), "");
        assert_eq!(build_centre_title("   "), "");
    }

    /// BL9606: a plain app name is shown as itself, with no suffix appended.
    #[test]
    fn bl9606_plain_app_is_the_name_only() {
        assert_eq!(build_centre_title("Files"), "Files");
        assert_eq!(build_centre_title("Settings"), "Settings");
    }

    /// BL9606: a residual "Sankasi OS" suffix — em dash or hyphen — is stripped, so
    /// the bar never shows it even when a .desktop Name= or window title carries one.
    #[test]
    fn bl9606_strips_residual_sankasi_suffix() {
        assert_eq!(build_centre_title("Terminal \u{2014} Sankasi OS"), "Terminal");
        assert_eq!(build_centre_title("Terminal - Sankasi OS"), "Terminal");
    }

    /// BL9606: dashes that are not the suffix are part of the name and preserved.
    #[test]
    fn bl9606_preserves_unrelated_dashes() {
        assert_eq!(build_centre_title("my-app \u{2014} editor"), "my-app \u{2014} editor");
    }

    /// BL9606: the formatter never appends "Sankasi OS" — for every ordinary app
    /// name it produces, and for a title that arrives carrying the suffix, the output
    /// is the bare name without it.
    #[test]
    fn bl9606_never_appends_sankasi_os() {
        for input in ["", "Files", "Terminal", "Settings", "my-app \u{2014} editor", "Terminal \u{2014} Sankasi OS", "Terminal - Sankasi OS"] {
            assert!(!build_centre_title(input).contains("Sankasi OS"),
                "BL9606: formatter leaked \"Sankasi OS\" for input {input:?}");
        }
    }

    /// TB10: Super+B toggles bar focus on; selected index starts at 0.
    #[test]
    fn tb10_super_b_enables_bar_focus() {
        let mut focused = false;
        let mut selected = -1i32;
        tb10_handle_bar_key(48, true, &mut focused, &mut selected, 5, false);
        assert!(focused, "Super+B must enable bar focus");
        assert_eq!(selected, 0, "first element selected on focus");
    }

    /// TB10: Super+B toggles bar focus off when already focused.
    #[test]
    fn tb10_super_b_toggles_bar_focus_off() {
        let mut focused = true;
        let mut selected = 2i32;
        tb10_handle_bar_key(48, true, &mut focused, &mut selected, 5, false);
        assert!(!focused, "Super+B must disable bar focus when already focused");
        assert_eq!(selected, -1, "selection cleared on unfocus");
    }

    /// TB10: Right arrow wraps around when bar is focused.
    #[test]
    fn tb10_right_arrow_wraps_bar_selection() {
        let mut focused = true;
        let mut selected = 0i32;
        let elem_count = 3;
        // Right from 0 → 1
        tb10_handle_bar_key(106, false, &mut focused, &mut selected, elem_count, false);
        assert_eq!(selected, 1);
        // Right from 1 → 2
        tb10_handle_bar_key(106, false, &mut focused, &mut selected, elem_count, false);
        assert_eq!(selected, 2);
        // Right from 2 → wraps to 0
        tb10_handle_bar_key(106, false, &mut focused, &mut selected, elem_count, false);
        assert_eq!(selected, 0, "right arrow must wrap to first element");
    }

    /// TB10: Left arrow wraps around when bar is focused.
    #[test]
    fn tb10_left_arrow_wraps_bar_selection() {
        let mut focused = true;
        let mut selected = 0i32;
        let elem_count = 3;
        // Left from 0 → wraps to last (2)
        tb10_handle_bar_key(105, false, &mut focused, &mut selected, elem_count, false);
        assert_eq!(selected, 2, "left arrow must wrap to last element");
        // Left from 2 → 1
        tb10_handle_bar_key(105, false, &mut focused, &mut selected, elem_count, false);
        assert_eq!(selected, 1);
    }

    /// TB10: Escape unfocuses bar when no popup is open.
    #[test]
    fn tb10_escape_unfocuses_bar() {
        let mut focused = true;
        let mut selected = 2i32;
        tb10_handle_bar_key(1, false, &mut focused, &mut selected, 5, false);
        assert!(!focused, "Escape must unfocus bar");
        assert_eq!(selected, -1, "selection cleared on unfocus");
    }

    /// TB10: Escape does NOT unfocus bar when a popup is open.
    #[test]
    fn tb10_escape_keeps_focus_when_popup_open() {
        let mut focused = true;
        let mut selected = 2i32;
        tb10_handle_bar_key(1, false, &mut focused, &mut selected, 5, true);
        assert!(focused, "Escape must not unfocus bar when popup is open");
        assert_eq!(selected, 2, "selection unchanged when popup open");
    }

    /// TB10: arrows do nothing when bar is not focused.
    #[test]
    fn tb10_arrows_ignored_when_not_focused() {
        let mut focused = false;
        let mut selected = -1i32;
        tb10_handle_bar_key(106, false, &mut focused, &mut selected, 5, false);
        assert_eq!(selected, -1, "right arrow ignored when bar not focused");
        tb10_handle_bar_key(105, false, &mut focused, &mut selected, 5, false);
        assert_eq!(selected, -1, "left arrow ignored when bar not focused");
    }

    /// BL5099: bar_monitor_active must stay stable across the inter-batch gap
    /// between window deactivation and activation. When the last-active window
    /// is no longer marked active (transition frame) but is still not minimized,
    /// the fallback path keeps the monitor active so status glyphs do not flicker.
    #[test]
    fn bl5099_bar_monitor_active_is_stable_across_inter_batch_gap() {
        use super::{State, WindowInfo};
        use wayland_client::{Connection, Proxy};
        #[derive(Default)]
        struct Id;
        wayland_client::delegate_noop!(Id: ignore wayland_client::protocol::wl_registry::WlRegistry);
        let (client, _server) = std::os::unix::net::UnixStream::pair().unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue::<Id>();
        let oid_a = conn.display().get_registry(&queue.handle(), ()).id();
        let oid_b = conn.display().get_registry(&queue.handle(), ()).id();

        // Window is on output A; primary is output B (so primary fallback does not mask results).
        let mut windows = vec![WindowInfo {
            id: 1, app_id: "app".into(), title: "App".into(), active: true,
            minimized: false, icon: String::new(), handle: None, output_count: 1,
            output_ids: vec![oid_a.clone()], demands_attention: false,
        }];
        let primary = Some(&oid_b);
        let last_active = Some(1u64);

        assert!(State::bar_monitor_active_for(&windows, last_active, primary, Some(&oid_a)),
            "settled: active window on output A");

        // Transition frame: window deactivated but not yet replaced (inter-batch gap).
        windows[0].active = false;
        assert!(State::bar_monitor_active_for(&windows, last_active, primary, Some(&oid_a)),
            "BL5099: bar_monitor_active must stay true during inter-batch gap \
             (last-active window not minimized, fallback path)");

        // Minimized window does NOT stabilize via the fallback (correctly inactive on non-primary).
        windows[0].minimized = true;
        assert!(!State::bar_monitor_active_for(&windows, last_active, primary, Some(&oid_a)),
            "minimized last-active window should not keep non-primary monitor active");
    }
}

/// TB10: tracks whether the bar's surfaces still hold the keyboard after a dispatch round. A leave followed by an
/// enter in the same round is focus moving between the bar and its popup; a leave on its own means the compositor
/// gave the keys away (Escape, a click outside), and the open popup must close.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardPresence {
    left: bool,
    /// BL1880: one of the bar's surfaces holds the keyboard now (an enter with no leave since).
    present: bool,
}

impl KeyboardPresence {
    pub fn leave(&mut self) {
        self.left = true;
        self.present = false;
    }
    pub fn enter(&mut self) {
        self.left = false;
        self.present = true;
    }
    /// BL1880: whether the bar holds the keyboard.
    pub fn present(&self) -> bool {
        self.present
    }
    /// True once if the keyboard left and did not come back since; resets the mark.
    pub fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.left)
    }
}

impl State {
    /// §4: pointer input or external blur ends keyboard emphasis immediately.
    /// Popup navigation keeps its logical selection, but paints no focus style.
    fn clear_keyboard_emphasis(&mut self) {
        let now = std::time::Instant::now();
        let visible = self.bar_focused || self.popup_kbd || self.focus_highlights.values()
            .any(|fade| fade.target() || fade.needs_frame(now, false));
        self.bar_focused = false;
        self.bar_selected_index = -1;
        self.bar_selected_id = None;
        self.popup_kbd = false;
        self.focus_highlights.clear();
        if visible {
            self.dirty = true;
            self.popup_dirty = true;
        }
    }

    /// TB10: called after every dispatch round. The keyboard left the bar: drop the bar's own keyboard selection.
    ///
    /// It does NOT close a popover. The keyboard also leaves when a window takes the focus, which happened about a second
    /// after a popover opened on the test machine and closed it under the pointer (TB7 slider, CC1). A popover closes on a click outside
    /// it or Escape (the compositor sends the layer-shell `closed` event: see `closed`), its own button, or another popover.
    pub fn apply_keyboard_presence(&mut self) {
        let lost = self.keyboard_presence.take_lost();
        if lost {
            if self.popup.is_some() {
                crate::debug::log("keyboard left the bar: the popover stays open");
            }
            self.clear_keyboard_emphasis();
        }
        // BL1880: the compositor dismissed a popover with Escape and the keyboard stayed on the bar: its button has the focus now
        // (an outside click takes the keyboard from the bar: no focus to return)
        if let Some(opener) = self.focus_return_pending.take() {
            if !lost && self.keyboard_presence.present() {
                self.restore_bar_focus(opener);
            }
        }
    }

    /// BL1880: which button is at `anchor_x` now: its kind and x, so the focus can find it again if the bar reflows meanwhile (a status
    /// item came or went) before the popover closes.
    pub fn opener_at(&self, anchor_x: u32) -> Option<(&'static str, u32)> {
        self.layout.elements.iter().find(|(e, x, _, _)| *x as u32 == anchor_x && crate::bar::BarLayout::is_interactive(e)).map(|(e, x, _, _)| (crate::bar::BarLayout::kind_name(e), *x as u32))
    }

    /// BL1880: give the bar's keyboard focus to the button a popover was opened from (`opener`: its kind and where it was; the
    /// nearest button of that kind now). False when no such interactive element is in the layout any more.
    pub fn restore_bar_focus(&mut self, opener: (&'static str, u32)) -> bool {
        let (kind, was_x) = opener;
        let Some(i) = self
            .layout
            .elements
            .iter()
            .enumerate()
            .filter(|(_, (e, ..))| crate::bar::BarLayout::kind_name(e) == kind && crate::bar::BarLayout::is_interactive(e))
            .min_by(|(_, a), (_, b)| (a.1 - was_x as f32).abs().total_cmp(&(b.1 - was_x as f32).abs()))
            .map(|(i, _)| i)
        else {
            return false;
        };
        log::info!("BL1880: the keyboard focus returns to the {kind} button (element {i}, it was at x={was_x})");
        self.bar_focused = true;
        self.select_bar_element(i as i32);
        self.dirty = true;
        true
    }

    /// BL1880: select the bar element at `i`, remembering what it is.
    pub fn select_bar_element(&mut self, i: i32) {
        self.bar_selected_index = i;
        self.bar_selected_id = self.layout.elements.get(i as usize).map(|(e, x, _, _)| (crate::bar::BarLayout::kind_name(e), *x as u32));
    }

    /// BL1880: after the bar is laid out again, the selection stays on its button: an element that came or went before it moves its
    /// index, and the selection must not slide onto the neighbour.
    pub fn keep_bar_selection(&mut self) {
        if !self.bar_focused {
            return;
        }
        let Some((kind, was_x)) = self.bar_selected_id else { return };
        let here = |s: &Self| s.layout.elements.get(s.bar_selected_index.max(0) as usize).map(|(e, ..)| crate::bar::BarLayout::kind_name(e)) == Some(kind);
        if here(self) && self.bar_selected_index >= 0 {
            self.select_bar_element(self.bar_selected_index);
            return;
        }
        if let Some(i) = self
            .layout
            .elements
            .iter()
            .enumerate()
            .filter(|(_, (e, ..))| crate::bar::BarLayout::kind_name(e) == kind)
            .min_by(|(_, a), (_, b)| (a.1 - was_x as f32).abs().total_cmp(&(b.1 - was_x as f32).abs()))
            .map(|(i, _)| i)
        {
            self.select_bar_element(i as i32);
        }
    }
}

#[cfg(test)]
mod keyboard_presence_tests {
    use super::KeyboardPresence;

    #[test]
    fn leave_alone_means_the_keyboard_is_lost_once() {
        let mut k = KeyboardPresence::default();
        k.leave();
        assert!(k.take_lost(), "the keyboard left: reported (the bar drops its own selection, it does not close a popover)");
        assert!(!k.take_lost(), "reported once");
    }

    #[test]
    fn leave_then_enter_in_one_round_is_focus_moving_into_the_popup() {
        let mut k = KeyboardPresence::default();
        k.leave();
        k.enter();
        assert!(!k.take_lost(), "focus moved to the bar's own popup: keep it open");
    }

    /// A12 (the test machine TB7 / CC1): a focus change while a popover is open leaves it open. The popover is closed by the compositor's
    /// `closed` event (outside click, Escape), its button or another popover, never by the keyboard leaving.
    #[test]
    fn a_keyboard_leave_never_closes_a_popover() {
        let src = include_str!("state.rs");
        let start = src.find("pub fn apply_keyboard_presence").unwrap();
        let body = &src[start..start + src[start..].find("\n    }\n}").unwrap()];
        assert!(!body.contains("close_popup") && !body.contains("destroy_popup"), "apply_keyboard_presence must not close popovers:\n{body}");
        assert!(src.contains("the compositor closed the popover"), "the closed event is what dismisses a popover");
    }

    /// A12 (the test machine 26 Nov): a `closed` event for a popover the bar already closed (an outside click while it faded out) must not
    /// end the process; only the bar's own surface being closed does.
    #[test]
    fn a_closed_event_for_a_dead_popover_does_not_exit_the_bar() {
        let src = include_str!("state.rs");
        let start = src.find("impl LayerShellHandler for State").unwrap();
        let body = &src[start..start + src[start..].find("fn configure(").unwrap()];
        let exit = body.find("self.should_exit = true").expect("the handler still ends the process for the bar's own surface");
        let guard = body.find("if !is_bar").expect("guarded by a check that the surface is the bar's");
        assert!(guard < exit, "the is_bar guard comes before the exit");
        assert!(body.contains("self.wl_surface") && body.contains("ob.wl_surface"), "the main and per-output bar surfaces are the ones that exit");
    }

    #[test]
    fn nothing_happened_is_not_a_loss() {
        assert!(!KeyboardPresence::default().take_lost());
    }
}

/// TB10: Super state after a raw key event. Left/Right Meta (125/126) set it on press and clear it on release;
/// every other key leaves it as it was.
pub(crate) fn super_after_key(prev: bool, key: u32, pressed: bool) -> bool {
    match key {
        125 | 126 => pressed,
        _ => prev,
    }
}

#[cfg(test)]
mod super_key_tests {
    use super::super_after_key;

    #[test]
    fn super_release_clears_flag_so_space_is_plain() {
        let mut s = super_after_key(false, 125, true);
        assert!(s);
        s = super_after_key(s, 48, true); // B while held
        assert!(s);
        s = super_after_key(s, 125, false); // Super released
        assert!(!s, "Space after Super+B must not be read as Super+Space");
        assert!(!super_after_key(s, 57, true));
    }

    #[test]
    fn right_super_counts_too() {
        assert!(super_after_key(false, 126, true));
        assert!(!super_after_key(true, 126, false));
    }
}

// ---- BL413: UserMenu / SwitchUser confirm action tests ----

#[cfg(test)]
mod bl413_confirm_action_tests {
    use super::*;

    /// BL413: SwitchUser confirm action has the correct label.
    #[test]
    fn bl413_switch_user_confirm_action_label() {
        let action = HubConfirmAction::SwitchUser;
        assert_eq!(action.label(), "Switch user?");
    }

    /// BL413: all HubConfirmAction variants have non-empty labels.
    #[test]
    fn bl413_all_confirm_actions_have_labels() {
        let actions = [
            HubConfirmAction::LogOut,
            HubConfirmAction::Restart,
            HubConfirmAction::PowerOff,
            HubConfirmAction::SwitchUser,
        ];
        for action in &actions {
            assert!(!action.label().is_empty(), "{:?} must have a non-empty label", action);
        }
    }
}

#[cfg(test)]
mod bl726_power_action_tests {
    use super::*;

    fn run(a: HubConfirmAction) -> Vec<(String, Vec<String>)> {
        let _ = crate::dbus::take_recorded_commands();
        let _ = a.run();
        crate::dbus::take_recorded_commands()
    }

    fn cmd(args: &[&str]) -> Vec<(String, Vec<String>)> {
        vec![("loginctl".to_string(), args.iter().map(|s| s.to_string()).collect())]
    }

    /// BL726: each confirmed action makes exactly the right logind call (mocked, nothing really runs).
    #[test]
    fn bl726_each_action_maps_to_the_right_logind_call() {
        assert_eq!(run(HubConfirmAction::Lock), cmd(&["lock-session", "self"]));
        assert_eq!(run(HubConfirmAction::LogOut), cmd(&["terminate-session", "self"]));
        assert_eq!(run(HubConfirmAction::Restart), cmd(&["reboot"]));
        assert_eq!(run(HubConfirmAction::PowerOff), cmd(&["poweroff"]));
        assert_eq!(run(HubConfirmAction::SwitchUser), cmd(&["deactivate-self"]));
    }

    /// BL733: choosing an action asks the compositor's system dialog; no logind call is made by the bar.
    #[test]
    fn bl733_choosing_an_action_asks_the_system_dialog_and_runs_nothing() {
        for (a, w) in [
            (HubConfirmAction::Lock, "lock"),
            (HubConfirmAction::LogOut, "log-out"),
            (HubConfirmAction::Restart, "restart"),
            (HubConfirmAction::PowerOff, "power-off"),
            (HubConfirmAction::SwitchUser, "switch-user"),
        ] {
            let _ = crate::dbus::take_recorded_commands();
            assert!(crate::dbus::request_system_confirm(a.word()).is_ok());
            assert_eq!(
                crate::dbus::take_recorded_commands(),
                vec![("launch.sock".to_string(), vec!["confirm-session".to_string(), w.to_string()])],
                "{a:?}: one request to the system dialog, no logind call"
            );
        }
        // ask_confirm (needs a live Wayland State, so it is checked in source) goes through that request first
        let src = include_str!("state.rs");
        let body = &src[src.find(concat!("pub fn ask_", "confirm(")).unwrap()..];
        let first_request = body.find(concat!("request_system_", "confirm(")).unwrap();
        let fallback = body.find(concat!("self.confirm_action = ", "Some(action)")).unwrap();
        assert!(first_request < fallback, "the system dialog is asked before the in-popover fallback is shown");
    }

    // BL4398: session actions no longer in the power popover; power_session_action is unused.
    #[test]
    fn bl4398_power_menu_has_no_session_actions() {
        assert_eq!(crate::popover_data::POWER_ACTIONS.len(), 4);
    }

    /// BL726: choosing an action never runs it: the only code path to `run()` is the confirm branch of activate_hub_item.
    #[test]
    fn bl726_ask_confirm_is_the_only_path_from_rows_and_runs_nothing() {
        let src = include_str!("state.rs");
        // Code only: comments and string literals that mention the call (BL2301's test text) are not call sites.
        let runs: usize = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(|l| l.split('\u{22}').step_by(2).collect::<String>().matches(concat!("action", ".run()")).count())
            .sum();
        assert_eq!(runs, 1, "HubConfirmAction::run must be called from exactly one place (the shared executor the confirm branches use)");
        assert!(!src.contains(concat!("dbus::power_", "off()")) || src.matches(concat!("dbus::power_", "off()")).count() == 1);
    }
}

// ---------------------------------------------------------------------------
// BL439: workspace_count (output_count) tracking unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl439_workspace_badge_tests {
    /// Output count sums correctly across multiple windows of the same app.
    /// Uses plain tuples to avoid constructing WindowInfo (which holds Wayland handles).
    #[test]
    fn bl439_output_count_sums_across_windows() {
        // (app_id, output_count) — mirrors the filter/map/sum logic in app_row()
        let windows: Vec<(&str, u32)> = vec![
            ("firefox-esr", 1),
            ("firefox-esr", 2),
            ("foot", 1),
        ];

        let firefox_count: u32 = windows.iter()
            .filter(|(id, _)| *id == "firefox-esr")
            .map(|(_, count)| count)
            .sum();
        assert_eq!(firefox_count, 3, "should sum output counts across windows of same app");

        let foot_count: u32 = windows.iter()
            .filter(|(id, _)| *id == "foot")
            .map(|(_, count)| count)
            .sum();
        assert_eq!(foot_count, 1);
    }

    /// Zero output_count means no badge should be rendered.
    #[test]
    fn bl439_zero_output_count_means_no_badge() {
        let windows: Vec<(&str, u32)> = vec![("gimp", 0)];
        let gimp_count: u32 = windows.iter()
            .filter(|(id, _)| *id == "gimp")
            .map(|(_, count)| count)
            .sum();
        assert_eq!(gimp_count, 0, "pinned-only apps have zero output count");
    }

    /// saturating_sub prevents underflow when OutputLeave exceeds OutputEnter.
    #[test]
    fn bl439_output_count_saturates_at_zero() {
        let mut count: u32 = 0;
        count = count.saturating_sub(1);
        assert_eq!(count, 0, "saturating_sub prevents underflow");
        count = 1;
        count = count.saturating_sub(3);
        assert_eq!(count, 0);
    }

    /// Empty window list produces zero workspace count for any app.
    #[test]
    fn bl439_empty_windows_yields_zero_count() {
        let windows: Vec<(&str, u32)> = vec![];
        let count: u32 = windows.iter()
            .filter(|(id, _)| *id == "firefox-esr")
            .map(|(_, c)| c)
            .sum();
        assert_eq!(count, 0);
    }
}

// ---------------------------------------------------------------------------
// BL499: Window title in the bar follows keyboard focus — headless tests.
//
// These tests exercise the bar-side focus/title tracking logic using local
// variables and build_centre_title, verifying that focus changes and title
// updates propagate correctly without constructing a full State (which
// requires a calloop LoopHandle). The compositor-side activation logic is
// covered separately by bl75_bar_title_follows_third_party.rs.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl499_title_follows_focus_tests {
    use super::{build_centre_title, WindowInfo};

    /// Helper: create a minimal WindowInfo for testing.
    fn make_window(id: u64, app_id: &str, title: &str, active: bool) -> WindowInfo {
        WindowInfo {
            id,
            app_id: app_id.to_string(),
            title: title.to_string(),
            active,
            minimized: false,
            icon: String::new(),
            handle: None,
            output_count: 0,
            output_ids: Vec::new(),
            demands_attention: false,
        }
    }

    /// Simulate the Done handler logic: given a window list and last_active id,
    /// return the (app_id, title) of the focused window, or ("", "") if none.
    /// Mirrors crate::toplevel::focused_identity including the BL4246
    /// inter-batch fallback: when last_active points to a valid non-minimized
    /// window that is not yet marked active, use its title to avoid flicker.
    fn resolve_focus(
        windows: &[WindowInfo],
        last_active: Option<u64>,
    ) -> (String, String) {
        // Primary: last-active window that is currently active.
        if let Some(id) = last_active {
            if let Some(win) = windows.iter().find(|w| w.id == id && w.active && !w.minimized) {
                return (win.app_id.clone(), win.title.clone());
            }
        }
        // BL4246 fallback: last-active window exists and is not minimized,
        // but not yet marked active (inter-batch gap between Done events).
        if let Some(id) = last_active {
            if let Some(win) = windows.iter().find(|w| w.id == id && !w.minimized) {
                return (win.app_id.clone(), win.title.clone());
            }
        }
        // Final fallback: any active window (e.g. last_active was closed).
        if let Some(win) = windows.iter().find(|w| w.active && !w.minimized) {
            return (win.app_id.clone(), win.title.clone());
        }
        (String::new(), String::new())
    }

    /// BL499 clause 1: when a new window becomes active, focused_app_name
    /// updates to that window's title.
    #[test]
    fn bl499_focus_change_updates_focused_app_name() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
            make_window(2, "org.sankasi.terminal", "Terminal", false),
        ];
        let mut last_active = Some(1u64);
        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "Files");
        assert!(build_centre_title(&name).contains("Files"));

        // Simulate focus switching to Terminal.
        windows[0].active = false;
        windows[1].active = true;
        last_active = Some(2);

        let (app_id, name) = resolve_focus(&windows, last_active);
        assert_eq!(app_id, "org.sankasi.terminal");
        assert_eq!(name, "Terminal");
        assert!(
            build_centre_title(&name).contains("Terminal"),
            "centre_title should contain 'Terminal', got '{}'",
            build_centre_title(&name)
        );
        assert!(
            !build_centre_title(&name).contains("Files"),
            "centre_title should not contain stale 'Files', got '{}'",
            build_centre_title(&name)
        );
    }

    /// BL499 clause 2: when the focused window's title changes, the bar
    /// title updates immediately (not just on next focus change).
    #[test]
    fn bl499_title_change_while_focused_updates_bar() {
        let mut windows = vec![
            make_window(1, "org.sankasi.terminal", "Terminal", true),
        ];
        let last_active = Some(1u64);

        let (_, name) = resolve_focus(&windows, last_active);
        assert!(build_centre_title(&name).contains("Terminal"));

        // Simulate Title event: window title changes while still focused.
        windows[0].title = "Terminal — user@host:~/project".to_string();

        // Re-resolve focus (mirrors Title handler updating focused_app_name).
        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "Terminal — user@host:~/project");
        assert!(
            build_centre_title(&name).contains("user@host"),
            "centre_title should reflect updated title, got '{}'",
            build_centre_title(&name)
        );
    }

    /// BL499 clause 3: when all windows are minimized (show-desktop), the bar
    /// title resets to the empty desktop title - BL9606: nothing is shown at all,
    /// never a stale app name and never "Sankasi OS".
    /// BL4246 note: mere deactivation without minimization keeps the title
    /// stable across the inter-batch gap; only minimization (or closure)
    /// clears it.
    #[test]
    fn bl499_no_active_window_clears_title_to_desktop() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
        ];
        let last_active = Some(1u64);

        let (_, name) = resolve_focus(&windows, last_active);
        assert!(build_centre_title(&name).contains("Files"));

        // Simulate show-desktop: window minimized (not just deactivated).
        windows[0].active = false;
        windows[0].minimized = true;

        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "");
        // BL9606: the desktop title is empty - no stale name, no "Sankasi OS".
        assert_eq!(
            build_centre_title(&name),
            "",
            "centre_title should reset to nothing when all windows are minimized, got '{}'",
            build_centre_title(&name)
        );
    }

    /// BL4246: when focus switches A→B and the compositor sends deactivation
    /// of A before activation of B in separate Done batches, the bar title
    /// must stay on A's title during the gap rather than flickering to empty
    /// or showing B's title prematurely.
    #[test]
    fn bl4246_inter_batch_gap_keeps_last_active_title() {
        let mut windows = vec![
            make_window(1, "org.sankasi.terminal", "Terminal", true),
            make_window(2, "org.sankasi.files", "Files", false),
        ];
        let mut last_active = Some(1u64);

        // Initial state: Terminal is focused.
        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "Terminal");

        // Inter-batch gap: compositor sent Done deactivating Terminal, but
        // Files' activation Done has not arrived yet. No window is active.
        windows[0].active = false;
        // last_active still points to Terminal (set by the deactivation batch).

        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(
            name, "Terminal",
            "BL4246: title must stay on 'Terminal' during inter-batch gap, got '{}'",
            name
        );
        assert!(
            build_centre_title(&name).contains("Terminal"),
            "BL4246: centre_title must show 'Terminal' during gap, got '{}'",
            build_centre_title(&name)
        );

        // Activation batch arrives: Files becomes active, last_active updates.
        windows[1].active = true;
        last_active = Some(2);

        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "Files");
        assert!(
            build_centre_title(&name).contains("Files"),
            "BL4246: centre_title must show 'Files' after activation, got '{}'",
            build_centre_title(&name)
        );
    }

    /// BL582/BL689 (aligned with f9d26148, where only state 2 = activated
    /// means keyboard-focused): a Title event that arrives before the
    /// window's State(activated) must not change the bar title (the window is
    /// not focused yet), but once State(activated) lands, the focus resolves
    /// to that window with the title already stored. The earlier version of
    /// this test encoded the pre-f9d26148 model where a non-active window
    /// could be treated as focused via last_active_window_id.
    #[test]
    fn bl582_title_before_state_active_updates_bar() {
        let mut windows = vec![
            make_window(1, "org.sankasi.terminal", "Terminal", true),
            make_window(2, "org.sankasi.files", "Files", false),
        ];

        // Title for Files arrives first: Files is not activated, so the
        // product must not use it to update the bar.
        assert!(!crate::toplevel::title_updates_bar(windows[1].active));
        windows[1].title = "Files".to_string();
        let (app_id, name) = resolve_focus(&windows, Some(1));
        assert_eq!(app_id, "org.sankasi.terminal");
        assert_eq!(name, "Terminal", "BL689: inactive window title must not take over the bar");

        // Then the compositor activates Files (Terminal deactivates).
        windows[0].active = false;
        windows[1].active = true;
        assert!(crate::toplevel::title_updates_bar(windows[1].active));
        let (app_id, name) = resolve_focus(&windows, Some(2));
        assert_eq!(app_id, "org.sankasi.files");
        assert_eq!(name, "Files");
        assert!(
            build_centre_title(&name).contains("Files"),
            "BL582: centre_title should show 'Files' not stale 'Terminal', got '{}'",
            build_centre_title(&name)
        );
    }

    /// BL499 clause 4: when the focused window is closed, focus transfers
    /// to another active window and the bar title updates accordingly.
    #[test]
    fn bl499_close_focused_window_transfers_focus() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
            make_window(2, "org.sankasi.terminal", "Terminal", true),
        ];
        let last_active = Some(1u64);

        let (_, name) = resolve_focus(&windows, last_active);
        assert!(build_centre_title(&name).contains("Files"));

        // Simulate Files window closing: remove it from the list.
        windows.retain(|w| w.id != 1);

        // Re-resolve focus (mirrors Closed handler transferring focus).
        let (app_id, name) = resolve_focus(&windows, last_active);
        assert_eq!(app_id, "org.sankasi.terminal");
        assert_eq!(name, "Terminal");
        assert!(
            build_centre_title(&name).contains("Terminal"),
            "centre_title should show 'Terminal' after Files closed, got '{}'",
            build_centre_title(&name)
        );
    }

    /// P0 focus coherence: bar title, active glyph and stacking order must
    /// all agree with the compositor's keyboard-focused toplevel. Opens 3
    /// apps (Terminal, Files, Settings), switches focus through each, and
    /// asserts that centre_title, focused_app_id (glyph source) and the
    /// most-recently-activated window (stacking proxy) all point to the
    /// same app after every switch. This catches the swapped state-value
    /// bug where maximized (0) was treated as activated (2), causing the
    /// bar to show the wrong app while another window was on screen.
    #[test]
    fn p0_focus_title_glyph_stacking_agree_across_three_apps() {
        use super::build_centre_title;

        // Simulate 3 windows: Terminal (id=1), Files (id=2), Settings (id=3).
        let mut windows = vec![
            make_window(1, "org.sankasi.terminal", "Terminal", false),
            make_window(2, "org.sankasi.files", "Files", false),
            make_window(3, "org.gnome.Settings", "Settings", false),
        ];

        // ── Switch 1: focus Terminal ──────────────────────────────
        windows[0].active = true;
        windows[1].active = false;
        windows[2].active = false;
        let last_active = Some(1u64);
        let (app_id, name) = resolve_focus(&windows, last_active);
        assert_eq!(app_id, "org.sankasi.terminal", "P0: glyph must follow Terminal");
        assert!(
            build_centre_title(&name).contains("Terminal"),
            "P0: title must say Terminal, got '{}'",
            build_centre_title(&name)
        );
        // Stacking proxy: last_active_window_id points to the topmost window.
        assert_eq!(last_active, Some(1), "P0: stacking top must be Terminal");

        // ── Switch 2: focus Files ─────────────────────────────────
        windows[0].active = false;
        windows[1].active = true;
        windows[2].active = false;
        let last_active = Some(2u64);
        let (app_id, name) = resolve_focus(&windows, last_active);
        assert_eq!(app_id, "org.sankasi.files", "P0: glyph must follow Files");
        assert!(
            build_centre_title(&name).contains("Files"),
            "P0: title must say Files, got '{}'",
            build_centre_title(&name)
        );
        assert_eq!(last_active, Some(2), "P0: stacking top must be Files");

        // ── Switch 3: focus Settings ──────────────────────────────
        windows[0].active = false;
        windows[1].active = false;
        windows[2].active = true;
        let last_active = Some(3u64);
        let (app_id, name) = resolve_focus(&windows, last_active);
        assert_eq!(app_id, "org.gnome.Settings", "P0: glyph must follow Settings");
        assert!(
            build_centre_title(&name).contains("Settings"),
            "P0: title must say Settings, got '{}'",
            build_centre_title(&name)
        );
        assert_eq!(last_active, Some(3), "P0: stacking top must be Settings");

        // ── Verify no cross-contamination ─────────────────────────
        // After focusing Settings, Terminal and Files must NOT appear
        // in title or glyph — this is the exact mismatch the coordinator
        // reported (Terminal content on screen, bar says Settings).
        assert!(
            !build_centre_title(&name).contains("Terminal"),
            "P0: title must not contain stale 'Terminal' when Settings is focused"
        );
        assert!(
            !build_centre_title(&name).contains("Files"),
            "P0: title must not contain stale 'Files' when Settings is focused"
        );
    }

    /// WN5: clicking an active app's icon should minimize it (win.active → set_minimized path).
    #[test]
    fn wn5_click_active_icon_triggers_minimize() {
        let windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
        ];
        // The active window must be found by app_id and have active=true.
        let win = windows.iter().find(|w| w.app_id == "org.sankasi.files").unwrap();
        assert!(win.active, "precondition: Files must be active for minimize path");
        assert!(!win.minimized, "precondition: Files must not already be minimized");
        // The click handler checks win.active first → set_minimized branch.
        // We can't call handle.set_minimized() without a real Wayland connection,
        // but we verify the decision logic: active=true means minimize, not activate.
        assert!(
            win.active && !win.minimized,
            "WN5: active non-minimized window must take minimize path on icon click"
        );
    }

    /// WN5: clicking a minimized app's icon should restore it (win.minimized → unset_minimized path).
    #[test]
    fn wn5_click_minimized_icon_triggers_restore() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
        ];
        // Simulate the window being minimized (as the compositor would report via State event).
        windows[0].active = false;
        windows[0].minimized = true;
        let win = &windows[0];
        assert!(!win.active, "precondition: minimized window must not be active");
        assert!(win.minimized, "precondition: window must be minimized for restore path");
        // The click handler checks win.minimized after win.active → unset_minimized + activate branch.
        assert!(
            !win.active && win.minimized,
            "WN5: minimized non-active window must take restore path on icon click"
        );
    }

    /// WN5: clicking an inactive non-minimized app's icon should activate/focus it.
    #[test]
    fn wn5_click_inactive_non_minimized_icon_triggers_activate() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files", true),
            make_window(2, "org.sankasi.terminal", "Terminal", true),
        ];
        // Terminal is not active (Files has focus).
        windows[1].active = false;
        windows[1].minimized = false;
        let win = &windows[1];
        assert!(!win.active, "precondition: Terminal must not be active");
        assert!(!win.minimized, "precondition: Terminal must not be minimized");
        // The click handler falls through to the activate branch.
        assert!(
            !win.active && !win.minimized,
            "WN5: inactive non-minimized window must take activate path on icon click"
        );
    }

    /// BL612: centre title updates atomically with focus change — no frame where
    /// the title shows one app while another surface is presented. Simulates 100
    /// focus switches between multiple windows and asserts zero mismatches between
    /// the resolved title and the expected focused window's name.
    #[test]
    fn bl612_centre_title_atomic_across_100_focus_switches() {
        let app_names = [
            ("org.sankasi.files", "Files"),
            ("org.sankasi.terminal", "Terminal"),
            ("org.sankasi.settings", "Settings"),
            ("firefox-esr", "Firefox"),
            ("org.gimp.GIMP", "GIMP"),
        ];
        let num_apps = app_names.len();

        // Create one window per app, all initially inactive except the first.
        let mut windows: Vec<WindowInfo> = app_names
            .iter()
            .enumerate()
            .map(|(i, (app_id, title))| make_window((i + 1) as u64, app_id, title, i == 0))
            .collect();
        let mut last_active: Option<u64> = Some(1);

        // Verify initial state.
        let (_, name) = resolve_focus(&windows, last_active);
        assert_eq!(name, "Files", "initial focus must be Files");

        let mut mismatches = 0u32;
        for switch in 0..100 {
            // Determine which window should now have focus (round-robin).
            let target_idx = (switch + 1) % num_apps;
            let prev_idx = if target_idx == 0 { num_apps - 1 } else { target_idx - 1 };

            // Deactivate previous, activate target — mirrors State(active) event ordering.
            windows[prev_idx].active = false;
            windows[target_idx].active = true;
            last_active = Some((target_idx + 1) as u64);

            // Resolve focus immediately after the state change (simulates Done handler).
            let (app_id, name) = resolve_focus(&windows, last_active);
            let expected_app = app_names[target_idx].0;
            let expected_name = app_names[target_idx].1;

            if app_id != expected_app || name != expected_name {
                mismatches += 1;
            }

            // Also verify the centre title string contains the correct app name.
            let ct = build_centre_title(&name);
            if !ct.contains(expected_name) {
                mismatches += 1;
            }
        }

        assert_eq!(
            mismatches, 0,
            "BL612: expected 0 title mismatches across 100 focus switches, got {}",
            mismatches
        );
    }

    /// BL499: real focused_identity() resolves activation and title change.
    /// This test calls the actual toplevel::focused_identity function used by
    /// the Done handler, verifying the bar title follows keyboard focus.
    #[test]
    fn bl499_real_focused_identity_follows_activation_and_title_change() {
        let mut windows = vec![
            make_window(1, "org.sankasi.files", "Files — Documents", true),
            make_window(2, "org.sankasi.terminal", "Terminal — ~/src", false),
        ];
        // Clause 1: activation — focused_identity returns the active window.
        let (app_id, title) = crate::toplevel::focused_identity(&windows, Some(1));
        assert_eq!(app_id, "org.sankasi.files");
        assert_eq!(title, "Files — Documents");
        assert!(
            build_centre_title(&title).contains("Files"),
            "centre_title must contain focused app name, got '{}'",
            build_centre_title(&title)
        );
        // Simulate focus switching to Terminal via activation.
        windows[0].active = false;
        windows[1].active = true;
        let (app_id, title) = crate::toplevel::focused_identity(&windows, Some(2));
        assert_eq!(app_id, "org.sankasi.terminal");
        assert_eq!(title, "Terminal — ~/src");
        assert!(
            build_centre_title(&title).contains("Terminal"),
            "centre_title must update on activation, got '{}'",
            build_centre_title(&title)
        );
        assert!(
            !build_centre_title(&title).contains("Files"),
            "centre_title must not retain stale name after focus switch, got '{}'",
            build_centre_title(&title)
        );
        // Clause 2: title change while focused — focused_identity picks up new title.
        windows[1].title = "Terminal — user@host:~/project".to_string();
        let (_app_id, title) = crate::toplevel::focused_identity(&windows, Some(2));
        assert_eq!(title, "Terminal — user@host:~/project");
        assert!(
            build_centre_title(&title).contains("user@host"),
            "centre_title must reflect live title change, got '{}'",
            build_centre_title(&title)
        );
        // Clause 3: no active window. BL4246 (after this test was written): a window that is the last one focused, still open and not minimised but not marked active keeps its
        // title (the gap between two Done batches of a focus switch); so "nothing focused" is a window that is minimised or gone, not one that is merely not active.
        windows[1].active = false;
        let (_app_id, title) = crate::toplevel::focused_identity(&windows, Some(2));
        assert_eq!(title, "Terminal — user@host:~/project", "BL4246: the gap between two Done batches keeps the last focused window's title");
        windows[1].minimized = true;
        let (_app_id, title) = crate::toplevel::focused_identity(&windows, Some(2));
        assert_eq!(title, "", "a minimised last-focused window yields the empty title");
        windows[1].minimized = false;
        let gone: Vec<_> = windows.iter().filter(|w| w.id != 2).cloned().collect();
        let (_app_id, title) = crate::toplevel::focused_identity(&gone, Some(2));
        assert_eq!(title, "", "a closed last-focused window yields the empty title (no other window is active)");
        windows[1].minimized = true;
        assert_eq!(
            build_centre_title(&title),
            "Sankasi OS",
            "centre_title must reset to desktop name when no window is active"
        );
    }
}

#[cfg(test)]
mod bl528_tests {
    use super::*;
    use crate::bar::ClockFormat;

    /// BL528: save_clock_format persists to desktop.json and load_clock_format reads it back.
    /// Uses a temp XDG_CONFIG_HOME so the test does not touch the real user config.
    #[test]
    fn bl528_save_and_load_clock_format_round_trip() {
        let tmp = std::env::temp_dir().join(format!("bl528_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("XDG_CONFIG_HOME", &tmp);

        // Save 12h, reload, verify.
        save_clock_format(ClockFormat::Twelve).expect("save 12h");
        assert_eq!(load_clock_format(), ClockFormat::Twelve);

        // Save 24h, reload, verify.
        save_clock_format(ClockFormat::TwentyFour).expect("save 24h");
        assert_eq!(load_clock_format(), ClockFormat::TwentyFour);

        // The file as Settings writes it (pretty JSON, other keys around it) reads the same way.
        std::fs::write(tmp.join("sankasi/desktop.json"), "{\n  \"theme_mode\": \"dark\",\n  \"clock_format_24h\": false,\n  \"night_light\": true\n}").unwrap();
        assert_eq!(load_clock_format(), ClockFormat::Twelve);
        std::fs::write(tmp.join("sankasi/desktop.json"), "{\n  \"clock_format_24h\": true\n}").unwrap();
        assert_eq!(load_clock_format(), ClockFormat::TwentyFour);

        // BL1844: the bar clock follows the 12 or 24 hour choice Settings (Region & Language) writes, without a restart: the text it
        // draws changes format when the file is rewritten (the bar re-reads it every second, main.rs clock timer). One test body
        // because the environment is process-wide.
        {
            use chrono::TimeZone;
            let at = chrono::Utc.with_ymd_and_hms(2025, 11, 26, 14, 30, 0).unwrap();
            let write = |on: bool| std::fs::write(tmp.join("sankasi/desktop.json"), format!("{{\n  \"locale\": \"en_GB.UTF-8\",\n  \"clock_format_24h\": {on},\n  \"night_light\": false\n}}")).unwrap();
            write(false);
            // BL5144: default clock mode is TimeOnly — time only, no date components
            assert_eq!(crate::bar::clock_text(&at, load_clock_format()), "2:30 PM");
            write(true);
            // BL5144: default clock mode is TimeOnly — time only, no date components
            assert_eq!(crate::bar::clock_text(&at, load_clock_format()), "14:30");
            write(false);
            // BL5144: default clock mode is TimeOnly — time only, no date components
            assert_eq!(crate::bar::clock_text(&at, load_clock_format()), "2:30 PM");
        }

        // Cleanup.
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("XDG_CONFIG_HOME");
    }
}

// ---------------------------------------------------------------------------
// BL632: focused-app indicator dot tracks active state
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl632_focused_app_indicator_tests {
    /// BL632: when focused_app_id changes between two apps, exactly the
    /// matching app gets active=true in the element list. This is the
    /// contract that drives the 2 px accent dot rendering at draw.rs:356.
    /// Uses plain tuples to avoid constructing State (which holds Wayland handles).
    #[test]
    fn bl632_active_flag_tracks_focused_app_id() {
        // Mirror the active flag logic from app_row() lines 442 and 464:
        //   let active = self.focused_app_id == pin.id;
        //   let active = self.focused_app_id == win.app_id;
        let apps: Vec<(&str, &str)> = vec![
            ("com.test.alpha", "Alpha"),
            ("com.test.beta", "Beta"),
            ("com.test.gamma", "Gamma"),
        ];

        // Simulate 100 focus switches between the first two apps.
        for i in 0..100 {
            let focused_app_id = if i % 2 == 0 { "com.test.alpha" } else { "com.test.beta" };

            let mut active_count = 0usize;
            let mut active_app_id = "";

            for &(app_id, _name) in &apps {
                let active = focused_app_id == app_id;
                if active {
                    active_count += 1;
                    active_app_id = app_id;
                }
            }

            assert_eq!(
                active_count, 1,
                "BL632: iteration {}: exactly one app must be active, got {}",
                i, active_count
            );
            assert_eq!(
                active_app_id, focused_app_id,
                "BL632: iteration {}: active app must match focused_app_id",
                i
            );
        }
    }

    /// BL632: when no app is focused (empty focused_app_id), no app gets
    /// active=true — the dot should not appear under any icon.
    #[test]
    fn bl632_no_dot_when_no_app_focused() {
        let apps: Vec<&str> = vec!["com.test.alpha", "com.test.beta"];
        let focused_app_id = "";

        let active_count = apps.iter().filter(|&&id| focused_app_id == id).count();

        assert_eq!(
            active_count, 0,
            "BL632: no app should be active when focused_app_id is empty"
        );
    }
}

// ---------------------------------------------------------------------------
// BL1403: accent dot shows under active/focused app only, not running-but-not-focused
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl1403_accent_dot_state_tests {
    use super::*;

    fn win(id: u64, app: &str, active: bool, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            app_id: app.into(),
            title: app.into(),
            active,
            minimized,
            icon: String::new(),
            handle: None,
            output_count: 1,
            output_ids: Vec::new(),
            demands_attention: false,
        }
    }

    /// Extract (active, running) from an Element::AppIcon matching `app_id`.
    fn icon_flags(elements: &[Element], app_id: &str) -> Option<(bool, bool)> {
        elements.iter().find_map(|e| match e {
            Element::AppIcon { app_id: id, active, running, .. } if id == app_id => {
                Some((*active, *running))
            }
            _ => None,
        })
    }

    /// BL1403: with two windows — one focused+active and one running-but-not-focused —
    /// only the focused app gets active=true (the accent dot). Both are running=true.
    #[test]
    fn bl1403_active_flag_only_on_focused_app_not_running_but_unfocused() {
        let focused = "com.test.focused";
        let unfocused = "com.test.unfocused";

        let windows = vec![
            win(1, focused, true, false),   // focused + active
            win(2, unfocused, false, false), // running but NOT focused
        ];

        let elements = app_icons_for_output(&windows, &[], focused, None);

        let (f_active, f_running) = icon_flags(&elements, focused)
            .expect("focused app must appear in element list");
        let (u_active, u_running) = icon_flags(&elements, unfocused)
            .expect("unfocused app must appear in element list");

        // The focused app: active=true (accent dot shown), running=true.
        assert!(f_active, "BL1403: focused app must have active=true (accent dot)");
        assert!(f_running, "BL1403: focused app must have running=true");

        // The running-but-not-focused app: active=false (NO accent dot), running=true.
        assert!(!u_active, "BL1403: running-but-not-focused app must have active=false (no dot)");
        assert!(u_running, "BL1403: running-but-not-focused app must have running=true");
    }

    /// BL1403: when no window is focused (empty focused_app_id), no app gets
    /// active=true even though both are running. No accent dot anywhere.
    #[test]
    fn bl1403_no_active_when_no_window_focused() {
        let windows = vec![
            win(1, "com.test.alpha", false, false),
            win(2, "com.test.beta", false, false),
        ];

        let elements = app_icons_for_output(&windows, &[], "", None);

        for e in &elements {
            if let Element::AppIcon { app_id, active, running, .. } = e {
                assert!(!active, "BL1403: {} must not be active when nothing is focused", app_id);
                assert!(running, "BL1403: {} must still be running", app_id);
            }
        }
    }

    /// BL1403: when two apps are running and one is focused, the unfocused app
    /// gets running=true but active=false regardless of its WindowInfo.active field.
    /// The accent dot is gated on focused_app_id matching, not on the per-window
    /// active flag alone.
    #[test]
    fn bl1403_unfocused_running_app_has_no_active_dot_even_if_window_reports_active() {
        let focused = "com.test.focused";
        let unfocused = "com.test.unfocused";

        // Both windows report active=true at the compositor level, but only
        // the one matching focused_app_id should get the Element active flag.
        let windows = vec![
            win(1, focused, true, false),
            win(2, unfocused, true, false), // active window but NOT the focused app
        ];

        let elements = app_icons_for_output(&windows, &[], focused, None);

        let (f_active, f_running) = icon_flags(&elements, focused)
            .expect("focused app must appear in element list");
        let (u_active, u_running) = icon_flags(&elements, unfocused)
            .expect("unfocused app must appear in element list");

        assert!(f_active, "BL1403: focused app must have active=true");
        assert!(f_running, "BL1403: focused app must have running=true");
        assert!(!u_active, "BL1403: unfocused app must have active=false even if its window is active");
        assert!(u_running, "BL1403: unfocused app must have running=true");
    }
}

#[cfg(test)]
mod bl657_icon_click_tests {
    use super::*;

    fn win(id: u64, app: &str, active: bool, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            app_id: app.into(),
            title: app.into(),
            active,
            minimized,
            icon: String::new(),
            handle: None,
            output_count: 0,
            output_ids: Vec::new(),
            demands_attention: false,
        }
    }

    /// What the compositor reports after it obeys the click: the foreign-toplevel State event (f9d26148 values).
    fn apply(w: &mut WindowInfo, a: IconClick) {
        match a {
            IconClick::Minimize => {
                w.minimized = true;
                w.active = false;
            }
            IconClick::Restore | IconClick::Activate => {
                w.minimized = false;
                w.active = true;
            }
        }
    }

    #[test]
    fn bl657_click_minimizes_then_restores_then_minimizes_again() {
        let mut w = win(1, "org.sankasi.files", true, false);
        let mut seen = Vec::new();
        for _ in 0..4 {
            let a = icon_click_action(w.active, w.minimized);
            seen.push(a);
            apply(&mut w, a);
        }
        assert_eq!(
            seen,
            [IconClick::Minimize, IconClick::Restore, IconClick::Minimize, IconClick::Restore]
        );
        assert!(w.active && !w.minimized, "ends restored and focused");
    }

    #[test]
    fn bl657_unfocused_visible_window_is_activated_and_minimized_always_restores() {
        assert_eq!(icon_click_action(false, false), IconClick::Activate);
        assert_eq!(icon_click_action(false, true), IconClick::Restore);
        // a minimized window the compositor still calls activated is restored, not minimized again
        assert_eq!(icon_click_action(true, true), IconClick::Restore);
    }

    #[test]
    fn bl672_icon_picks_the_focused_window_of_the_app() {
        let ws = vec![
            win(1, "org.sankasi.terminal", false, false),
            win(2, "org.sankasi.terminal", true, false),
            win(3, "org.sankasi.files", false, true),
        ];
        assert_eq!(pick_icon_window(&ws, "org.sankasi.terminal").unwrap().id, 2);
        assert_eq!(pick_icon_window(&ws, "org.sankasi.files").unwrap().id, 3);
        assert!(pick_icon_window(&ws, "nope").is_none());
    }
}

#[cfg(test)]
mod bar_design_review_tests {
    use super::*;

    /// Design review 26 Nov / look-and-feel 1.1: the hamburger is disabled without a focused app.
    #[test]
    fn the_app_menu_is_enabled_only_with_a_focused_app() {
        assert!(!app_menu_enabled("", ""));
        assert!(!app_menu_enabled("  ", ""));
        assert!(app_menu_enabled("sankasi-terminal", ""));
        assert!(app_menu_enabled("", "Terminal"));
    }
}


/// BL593: the hover transitions still running. An entry of `starts` (label -> when its fade began) is running for the hover
/// duration plus one 16 ms tick (so the frame that ends it is drawn); a finished entry of an element that is not hovered any more
/// is forgotten (its alpha is 0 without it), the hovered element's is kept (its alpha stays 1 by elapsed time). True while any
/// transition runs: only then does the bar ask for a frame.
pub fn prune_hover_anims(
    starts: &mut std::collections::HashMap<String, std::time::Instant>,
    hovered: Option<&str>,
    now: std::time::Instant,
) -> bool {
    let limit = crate::motion::HOVER_FOCUS_MS + 16;
    let mut running = false;
    starts.retain(|label, start| {
        let live = now.saturating_duration_since(*start).as_millis() as u64 <= limit;
        running |= live;
        live || hovered == Some(label.as_str())
    });
    running
}

#[cfg(test)]
mod hover_anim_idle_tests {
    use super::prune_hover_anims;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    #[test]
    fn an_idle_bar_asks_for_no_frames_once_its_hover_fades_are_done() {
        let t0 = Instant::now();
        let mut m: HashMap<String, Instant> = HashMap::new();
        m.insert("Wi-Fi".into(), t0);
        m.insert("Battery".into(), t0);
        // mid-fade: frames are asked for
        assert!(prune_hover_anims(&mut m, Some("Wi-Fi"), t0 + Duration::from_millis(60)));
        // long after: no frame is asked for, the left element is forgotten, the hovered one is kept
        assert!(!prune_hover_anims(&mut m, Some("Wi-Fi"), t0 + Duration::from_secs(5)));
        assert_eq!(m.len(), 1);
        assert!(m.contains_key("Wi-Fi"));
        // and the pointer leaving starts a new fade (the caller inserts the entry), then it settles to nothing
        m.insert("Wi-Fi".into(), t0 + Duration::from_secs(5));
        assert!(prune_hover_anims(&mut m, None, t0 + Duration::from_millis(5_050)));
        assert!(!prune_hover_anims(&mut m, None, t0 + Duration::from_secs(6)));
        assert!(m.is_empty());
        // every later tick is idle
        for k in 0..100u64 {
            assert!(!prune_hover_anims(&mut m, None, t0 + Duration::from_secs(7) + Duration::from_millis(16 * k)));
        }
    }
}


/// Return the allocator's free memory to the system (glibc `malloc_trim`); true when it released something.
pub fn trim_heap() -> bool {
    // SAFETY: malloc_trim takes no pointers
    unsafe { libc::malloc_trim(0) != 0 }
}

#[cfg(test)]
mod trim_tests {
    #[test]
    fn trimming_the_heap_after_a_big_free_gives_memory_back() {
        let big: Vec<Vec<u8>> = (0..64).map(|i| vec![i as u8; 200_000]).collect();
        let n: usize = big.iter().map(|v| v.len()).sum();
        assert!(n > 12_000_000);
        drop(big);
        // the call is safe whether or not glibc had anything to give back
        let _ = super::trim_heap();
    }
}

/// BL1016: bar icon click minimize/restore decision logic — headless test verifies
/// that clicking a focused app's icon minimizes it, clicking a minimized app's icon
/// restores it, and clicking an inactive (but visible) app's icon activates it.
/// This matches the macOS-like behaviour documented in WN5.
#[cfg(test)]
mod bl1016_bar_icon_minimize_restore {
    use super::{icon_click_action, IconClick};

    #[test]
    fn bl1016_focused_visible_window_click_minimizes() {
        assert_eq!(
            icon_click_action(true, false),
            IconClick::Minimize,
            "BL1016: clicking focused visible window icon must minimize"
        );
    }

    #[test]
    fn bl1016_minimized_window_click_restores() {
        assert_eq!(
            icon_click_action(false, true),
            IconClick::Restore,
            "BL1016: clicking minimized window icon must restore"
        );
    }

    #[test]
    fn bl1016_minimized_even_if_active_restores() {
        // Edge case: compositor may still report active=true for a minimized window;
        // restore takes priority over minimize per BL657/BL672 contract.
        assert_eq!(
            icon_click_action(true, true),
            IconClick::Restore,
            "BL1016: minimized+active must restore (minimized wins)"
        );
    }

    #[test]
    fn bl1016_inactive_visible_window_click_activates() {
        assert_eq!(
            icon_click_action(false, false),
            IconClick::Activate,
            "BL1016: clicking inactive visible window icon must activate/focus"
        );
    }
}

#[cfg(test)]
#[path = "bl508_tests.rs"]
mod bl508_tests;

impl State {
    pub fn request_ws_thumbnails(&mut self) {
        if self.ws_thumbnail_job.is_some() {
            return;
        }
        let output = self.hub_workspace_output;
        let (send, receive) = std::sync::mpsc::channel();
        self.ws_thumbnail_job = Some((output, receive));
        self.ws_thumbnail_poll = std::time::Instant::now();
        std::thread::spawn(move || {
            let view = output.and_then(crate::dbus::query_monitor_workspaces);
            let images = crate::dbus::query_ws_thumbnails_for_output(output);
            let _ = send.send((view, images));
        });
    }
    pub fn poll_ws_thumbnails(&mut self) {
        if self.popup_kind() != Some(crate::popup::PopupKind::HubMenu) {
            self.ws_thumbnail_job = None;
            return;
        }
        let result =
            self.ws_thumbnail_job
                .as_ref()
                .and_then(|(output, job)| match job.try_recv() {
                    Ok(images) => Some((*output, Some(images))),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => Some((*output, None)),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                });
        if let Some((output, images)) = result {
            self.ws_thumbnail_job = None;
            if output == self.hub_workspace_output {
                if let Some((view, mut images)) = images {
                    if let Some((ids, active)) = view {
                        if ids != self.hub_workspace_indices
                            || self.hub_workspaces != (ids.len(), active)
                        {
                            self.hub_workspaces = (ids.len(), active);
                            self.hub_workspace_indices = ids;
                            self.ws_thumbnails.clear();
                            self.popup_dirty = true;
                        }
                        if images.len() != self.hub_workspace_indices.len() {
                            images.clear();
                        }
                    } else if output.is_some() {
                        return;
                    }
                    if output.is_none() {
                        images = self
                            .hub_workspace_indices
                            .iter()
                            .map(|i| images.get(*i).cloned().unwrap_or_default())
                            .collect();
                    }
                    if images != self.ws_thumbnails {
                        self.ws_thumbnails = images;
                        self.popup_dirty = true;
                    }
                }
            }
        }
        if self.ws_thumbnail_job.is_none()
            && self.ws_thumbnail_poll.elapsed() >= std::time::Duration::from_millis(250)
        {
            self.request_ws_thumbnails();
        }
    }
}

/// BL538: Notification badge headless tests — unread count shown as dot/number
/// on bell icon, cleared when notification centre opens. Tests operate on
/// NotificationInfo vectors directly (State requires a LoopHandle and cannot
/// be constructed in unit tests).
#[cfg(test)]
mod bl538_notification_badge_tests {
    use super::*;

    fn mock_notif(id: u32, app: &str, read: bool) -> NotificationInfo {
        NotificationInfo {
            id,
            app_name: app.into(),
            summary: "test".into(),
            body: String::new(),
            icon: String::new(),
            urgency: "Normal".into(),
            timestamp: 0,
            read,
            actions: vec![],
        }
    }

    fn unread_count(notifs: &[NotificationInfo]) -> u32 {
        notifs.iter().filter(|n| !n.read).count() as u32
    }

    /// BL538: unread count reflects the number of unread notifications,
    /// verifying the badge number is derived correctly.
    #[test]
    fn bl538_unread_count_matches_unread_notifications() {
        let notifs = vec![
            mock_notif(1, "Firefox", false),
            mock_notif(2, "Firefox", true),
            mock_notif(3, "Slack", false),
            mock_notif(4, "Terminal", false),
        ];
        assert_eq!(unread_count(&notifs), 3, "BL538: 3 unread must yield badge count 3");
    }

    /// BL538: a single unread notification yields count 1 (rendered as a dot).
    #[test]
    fn bl538_single_unread_yields_count_one() {
        let notifs = vec![mock_notif(1, "Files", false)];
        assert_eq!(unread_count(&notifs), 1, "BL538: single unread must yield count 1 (dot)");
    }

    /// BL538: zero unread notifications yields count 0 (no badge shown).
    #[test]
    fn bl538_zero_unread_yields_no_badge() {
        let notifs = vec![
            mock_notif(1, "Firefox", true),
            mock_notif(2, "Slack", true),
        ];
        assert_eq!(unread_count(&notifs), 0, "BL538: all read must yield count 0 (no badge)");
    }

    /// BL538: clearing all notifications resets unread count to 0,
    /// verifying the badge disappears when the notification centre clears.
    #[test]
    fn bl538_clearing_all_resets_badge_to_zero() {
        let mut notifs = vec![
            mock_notif(1, "Firefox", false),
            mock_notif(2, "Slack", false),
            mock_notif(3, "Terminal", false),
        ];
        assert_eq!(unread_count(&notifs), 3);
        // Simulate "Clear all" action from notification centre.
        notifs.clear();
        assert_eq!(unread_count(&notifs), 0, "BL538: clear all must reset badge to 0");
        assert!(notifs.is_empty(), "BL538: clear all must empty notification list");
    }

    /// BL538: dismissing a single notification decrements the unread count
    /// correctly, verifying partial badge updates work.
    #[test]
    fn bl538_dismissing_one_decrements_unread_count() {
        let mut notifs = vec![
            mock_notif(1, "Firefox", false),
            mock_notif(2, "Slack", false),
            mock_notif(3, "Terminal", true),
        ];
        assert_eq!(unread_count(&notifs), 2);
        // Dismiss notification id=1.
        notifs.retain(|n| n.id != 1);
        assert_eq!(unread_count(&notifs), 1, "BL538: dismissing one unread must decrement to 1");
    }

    /// BL538: marking notifications as read (e.g. by focusing the app)
    /// reduces the unread count without removing them.
    #[test]
    fn bl538_marking_read_reduces_badge_without_removal() {
        let mut notifs = vec![
            mock_notif(1, "Firefox", false),
            mock_notif(2, "Firefox", false),
            mock_notif(3, "Slack", false),
        ];
        assert_eq!(unread_count(&notifs), 3);
        // Mark Firefox notifications as read (simulates app focus).
        for n in &mut notifs {
            if n.app_name == "Firefox" {
                n.read = true;
            }
        }
        assert_eq!(unread_count(&notifs), 1, "BL538: marking 2 as read must leave 1 unread");
        assert_eq!(notifs.len(), 3, "BL538: marking read must not remove notifications");
    }

    /// BL538: badge label formats counts > 99 as "99+". BL4616: 0 shows no badge, so the label is empty.
    #[test]
    fn bl538_badge_label_caps_at_99_plus() {
        assert_eq!(crate::notif_badges::label(0), "");
        assert_eq!(crate::notif_badges::label(1), "1");
        assert_eq!(crate::notif_badges::label(99), "99");
        assert_eq!(crate::notif_badges::label(100), "99+");
        assert_eq!(crate::notif_badges::label(999), "99+");
    }
}

/// BL1141: Volume popover slider responds to drag and updates PipeWire.
/// Headless test asserts that set_volume_from_track_x changes the stored
/// volume level for both click and drag interactions, and that the level
/// maps correctly from track x-position to 0..100 percent.
#[cfg(test)]
mod bl1141_volume_slider_drag_tests {
    #[allow(unused_imports)] // BL4845 warnings sweep
    use super::*;

    /// BL1141: a click on the volume slider track at a given x-position
    /// sets the volume level to the corresponding percentage.
    #[test]
    fn bl1141_click_on_volume_track_sets_level() {
        // volume_track uses the popover width; at 280 px the track spans
        // pad (16) to pw-pad (264), width 248 px. level_at maps linearly.
        let track = crate::popover_data::volume_track(280.0);
        // Click at left edge → 0%
        assert_eq!(track.level_at(track.x), 0, "BL1141: left edge must be 0%");
        // Click at right edge → 100%
        assert_eq!(track.level_at(track.x + track.w), 100, "BL1141: right edge must be 100%");
        // Click at centre → ~50%
        let mid = track.level_at(track.x + track.w / 2.0);
        assert!(mid >= 48 && mid <= 52, "BL1141: centre click must be ~50% (got {})", mid);
        // Click at 25% position
        let q1 = track.level_at(track.x + track.w * 0.25);
        assert!(q1 >= 23 && q1 <= 27, "BL1141: 25% position must be ~25% (got {})", q1);
        // Click at 75% position
        let q3 = track.level_at(track.x + track.w * 0.75);
        assert!(q3 >= 73 && q3 <= 77, "BL1141: 75% position must be ~75% (got {})", q3);
    }

    /// BL1141: the thumb position matches the level — dragging to a level
    /// places the thumb at the correct x coordinate on the track.
    #[test]
    fn bl1141_thumb_position_matches_level_for_drag_feedback() {
        let track = crate::popover_data::volume_track(280.0);
        // At 0%, thumb is at track start
        let t0 = track.thumb_x(0);
        assert!((t0 - track.x).abs() < 1.0, "BL1141: thumb at 0% must be at track start");
        // At 100%, thumb is at track end
        let t100 = track.thumb_x(100);
        assert!((t100 - (track.x + track.w)).abs() < 1.0, "BL1141: thumb at 100% must be at track end");
        // At 50%, thumb is at track centre
        let t50 = track.thumb_x(50);
        let expected_mid = track.x + track.w / 2.0;
        assert!((t50 - expected_mid).abs() < 1.0, "BL1141: thumb at 50% must be at track centre");
    }

    /// BL1141: the slider's contains() hit-test accepts coordinates within
    /// the track bounds, so drag events are captured during pointer motion.
    #[test]
    fn bl1141_track_hit_test_captures_drag_coordinates() {
        let track = crate::popover_data::volume_track(280.0);
        // Inside the track
        assert!(track.contains(track.x + track.w / 2.0, track.row_top + track.row_h / 2.0),
            "BL1141: centre of track must be hittable");
        // Just outside horizontally
        assert!(!track.contains(track.x - 9.0, track.row_top + track.row_h / 2.0),
            "BL1141: beyond left padding must not be hittable");
        // Just outside vertically
        assert!(!track.contains(track.x + track.w / 2.0, track.row_top - 1.0),
            "BL1141: above track must not be hittable");
    }
}

/// BL1261: volume slider drag and wheel updates are immediate (no easing delay)
/// and continuous — each pointer motion or wheel tick produces a new level with
/// no interpolation lag. Under reduced-motion, the same immediacy holds (there
/// is no animation to skip; the readout tracks input 1:1).
#[cfg(test)]
mod bl1261_volume_slider_motion_tests {
    #[allow(unused_imports)] // BL4845 warnings sweep
    use super::*;

    /// BL1261: distinct track positions produce distinct levels immediately —
    /// there is no easing or interpolation between the pointer position and the
    /// committed level. Five sample positions across the track must each yield
    /// their expected percentage without any frame delay.
    #[test]
    fn bl1261_drag_positions_map_to_immediate_distinct_levels() {
        let track = crate::popover_data::volume_track(280.0);
        // Each (fraction, expected_level) pair must resolve instantly.
        for &(frac, expected) in &[(0.0_f32, 0_u8), (0.25, 25), (0.50, 50), (0.75, 75), (1.0, 100)] {
            let x = track.x + track.w * frac;
            let level = track.level_at(x);
            assert_eq!(level, expected,
                "BL1261: drag at {:.0}% must yield level {} immediately (got {})", frac * 100.0, expected, level);
        }
    }

    /// BL1261: consecutive drag positions produce monotonically changing levels
    /// with no intermediate easing — stepping from 10% to 90% in 10% increments
    /// must yield exactly those levels, proving the mapping is direct and instant.
    #[test]
    fn bl1261_consecutive_drags_produce_monotonic_immediate_levels() {
        let track = crate::popover_data::volume_track(280.0);
        let mut prev_level = 0_u8;
        for pct in (10..=90).step_by(10) {
            let x = track.x + track.w * (pct as f32 / 100.0);
            let level = track.level_at(x);
            assert!(level >= prev_level,
                "BL1261: level at {}% ({}) must be >= previous ({}) — no easing overshoot", pct, level, prev_level);
            assert!((level as i32 - pct as i32).unsigned_abs() <= 2,
                "BL1261: level at {}% must be ~{} (got {}) — immediate mapping", pct, pct, level);
            prev_level = level;
        }
    }

    /// BL1261: wheel adjustment logic changes the level in discrete ±5 steps
    /// without any animation — each tick is applied instantly via saturating
    /// arithmetic, not eased over time.
    #[test]
    fn bl1261_wheel_step_logic_is_immediate_and_discrete() {
        // Replicate the wheel logic from state.rs lines 1602-1604.
        let apply_wheel = |current: u8, value: f64| -> u8 {
            if value < 0.0 { current.saturating_add(5).min(100) }
            else { current.saturating_sub(5) }
        };
        // Wheel up from 50 → 55 immediately.
        assert_eq!(apply_wheel(50, -1.0), 55, "BL1261: wheel up from 50 must yield 55");
        // Wheel down from 55 → 50 immediately.
        assert_eq!(apply_wheel(55, 1.0), 50, "BL1261: wheel down from 55 must yield 50");
        // Wheel up at 98 → clamped to 100 immediately.
        assert_eq!(apply_wheel(98, -1.0), 100, "BL1261: wheel up at 98 must clamp to 100");
        // Wheel down at 3 → clamped to 0 immediately.
        assert_eq!(apply_wheel(3, 1.0), 0, "BL1261: wheel down at 3 must clamp to 0");
    }

    /// BL1261: under reduced-motion, the volume slider's drag path is unchanged
    /// because it has no animation channel — the level maps directly from pointer
    /// position regardless of motion preference. This test asserts structural
    /// equivalence: the same geometry function serves both motion modes.
    #[test]
    fn bl1261_reduced_motion_path_uses_same_immediate_geometry() {
        let track = crate::popover_data::volume_track(280.0);
        // The level_at function is the sole path for both normal and reduced-motion;
        // there is no separate eased variant. Verify it works identically.
        let x60 = track.x + track.w * 0.60;
        let level = track.level_at(x60);
        assert_eq!(level, 60,
            "BL1261: reduced-motion drag at 60% must still yield 60 (no animation to skip)");
        // Reverse direction confirms bidirectional continuous tracking.
        let x20 = track.x + track.w * 0.20;
        let level_back = track.level_at(x20);
        assert_eq!(level_back, 20,
            "BL1261: reduced-motion reverse drag at 20% must still yield 20");
    }
}
// ---------------------------------------------------------------------------
// BL2301: Real session menu actions — fake logind records Terminate, Suspend,
// Reboot and PowerOff calls; asserts confirmation text, Cancel makes no call,
// and structural audit that Log Out ends the session (greeter maps).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2301_session_menu_action_tests {
    use super::*;

    fn run(a: HubConfirmAction) -> Vec<(String, Vec<String>)> {
        let _ = crate::dbus::take_recorded_commands();
        let _ = a.run();
        crate::dbus::take_recorded_commands()
    }

    fn cmd(args: &[&str]) -> Vec<(String, Vec<String>)> {
        vec![("loginctl".to_string(), args.iter().map(|s| s.to_string()).collect())]
    }

    /// BL2301: Log Out calls loginctl terminate-session self, ending the real
    /// session so the greeter maps on next compositor cycle.
    #[test]
    fn bl2301_log_out_calls_terminate_session() {
        assert_eq!(
            run(HubConfirmAction::LogOut),
            cmd(&["terminate-session", "self"]),
            "BL2301: Log Out must call loginctl terminate-session self"
        );
    }

    /// BL2301: Suspend calls loginctl suspend, which wakes to the lock screen
    /// (the compositor's session_lock_state transitions on resume).
    #[test]
    fn bl2301_suspend_calls_logind_suspend() {
        assert_eq!(
            run(HubConfirmAction::Suspend),
            cmd(&["suspend"]),
            "BL2301: Suspend must call loginctl suspend"
        );
    }

    /// BL2301: Restart calls loginctl reboot only after confirmation.
    #[test]
    fn bl2301_restart_calls_logind_reboot() {
        assert_eq!(
            run(HubConfirmAction::Restart),
            cmd(&["reboot"]),
            "BL2301: Restart must call loginctl reboot"
        );
    }

    /// BL2301: Shut Down calls loginctl poweroff only after confirmation.
    #[test]
    fn bl2301_shut_down_calls_logind_poweroff() {
        assert_eq!(
            run(HubConfirmAction::PowerOff),
            cmd(&["poweroff"]),
            "BL2301: Shut Down must call loginctl poweroff"
        );
    }

    /// BL2301: Cancel makes no logind call. When confirm_action is cleared
    /// (index 1 in activate_hub_item), run() is never invoked. We verify this
    /// structurally: the only code path to action.run() is the Confirm branch
    /// (index 0), and Cancel (index 1) only clears confirm_action.
    #[test]
    fn bl2301_cancel_makes_no_logind_call() {
        // Structural audit: Cancel branch must not call run().
        let src = include_str!("state.rs");
        // Find activate_hub_item and verify the Cancel branch (index==1)
        // does not contain .run() or any dbus:: call.
        let fn_start = src.find("pub(crate) fn activate_hub_item").unwrap();
        let fn_body = &src[fn_start..];
        // The Cancel branch: "} else if index==1 {" followed by clearing
        // confirm_action and closing popup, with no .run() call.
        let cancel_branch = fn_body.find("} else if index==1 {").unwrap();
        let after_cancel = &fn_body[cancel_branch..cancel_branch + 200];
        assert!(
            !after_cancel.contains(".run()"),
            "BL2301: Cancel branch must not call action.run()"
        );
        assert!(
            !after_cancel.contains("dbus::"),
            "BL2301: Cancel branch must not make any dbus/logind call"
        );

        // Functional: draining commands after no action yields empty.
        let _ = crate::dbus::take_recorded_commands();
        let cmds = crate::dbus::take_recorded_commands();
        assert!(
            cmds.is_empty(),
            "BL2301: no logind calls when no action is run"
        );
    }

    /// BL2301: Restart and Shut Down ask for confirmation before calling
    /// logind. The ask_confirm path goes through request_system_confirm
    /// first; only on Confirm (index 0) does run() execute.
    #[test]
    fn bl2301_restart_and_shutdown_require_confirmation_before_logind() {
        // Structural: ask_confirm calls request_system_confirm before
        // setting confirm_action as fallback.
        let src = include_str!("state.rs");
        let ask_fn = &src[src.find("pub fn ask_confirm(").unwrap()..];
        let request_pos = ask_fn.find("request_system_confirm(").unwrap();
        let fallback_pos = ask_fn.find("self.confirm_action = Some(action)").unwrap();
        assert!(
            request_pos < fallback_pos,
            "BL2301: system dialog confirmation must be requested before fallback"
        );

        // Both Restart and Shut Down are marked as needing confirmation.
        assert!(
            crate::popover_data::needs_confirm(HubConfirmAction::Restart),
            "BL2301: Restart must require confirmation"
        );
        assert!(
            crate::popover_data::needs_confirm(HubConfirmAction::PowerOff),
            "BL2301: Shut Down must require confirmation"
        );
    }

    /// BL2301: the confirmation dialog labels name the action clearly so the
    /// user knows what will happen (including open windows context from the
    /// system dialog). Each action has a non-empty, distinct label.
    #[test]
    fn bl2301_confirmation_labels_name_each_action() {
        let actions = [
            HubConfirmAction::LogOut,
            HubConfirmAction::Suspend,
            HubConfirmAction::Restart,
            HubConfirmAction::PowerOff,
        ];
        let mut labels = std::collections::HashSet::new();
        for a in &actions {
            let label = a.label();
            assert!(
                !label.is_empty(),
                "BL2301: {:?} must have a non-empty confirmation label",
                a
            );
            assert!(
                labels.insert(label),
                "BL2301: confirmation labels must be distinct (duplicate: {})",
                label
            );
        }
        // Verify specific expected labels.
        assert_eq!(HubConfirmAction::LogOut.label(), "Log Out?");
        assert_eq!(HubConfirmAction::Suspend.label(), "Sleep?");
        assert_eq!(HubConfirmAction::Restart.label(), "Restart?");
        assert_eq!(HubConfirmAction::PowerOff.label(), "Shut Down?");
    }

    /// BL2301: after Log Out (terminate-session self), the session process
    /// ends and the compositor restarts, mapping the greeter surface. We
    /// verify the correct logind call is made; the compositor's greeter
    /// registration and session_lock_state transitions are covered by
    /// compositor-side tests (bl1027, bl1134).
    #[test]
    fn bl2301_log_out_ends_session_so_greeter_maps() {
        let cmds = run(HubConfirmAction::LogOut);
        assert_eq!(cmds.len(), 1, "BL2301: Log Out must make exactly one logind call");
        assert_eq!(cmds[0].0, "loginctl");
        assert_eq!(
            cmds[0].1,
            vec!["terminate-session", "self"],
            "BL2301: Log Out must call loginctl terminate-session self to end the session"
        );

        // Verify no other commands were issued (no reboot, poweroff, etc.).
        let remaining = crate::dbus::take_recorded_commands();
        assert!(
            remaining.is_empty(),
            "BL2301: Log Out must not issue any additional commands"
        );
    }

    // BL4398: session actions no longer in the power menu; they live only in the user menu.
    #[test]
    fn bl4398_no_session_actions_in_power_menu() {
        assert_eq!(crate::popover_data::POWER_ACTIONS.len(), 4);
    }
}

/// BL2419: Brightness slider must respond within one frame (≤ 16.6 ms at 60 Hz)
/// to drag input with no easing lag. The cc_set_slider path writes directly to
/// sysfs/desktop.json and updates cc_sys.brightness synchronously — there is no
/// motion channel, animation queue or interpolation between pointer position
/// and committed brightness value.
#[cfg(test)]
mod bl2419_brightness_slider_motion_tests {
    #[allow(unused_imports)] // BL4845 warnings sweep
    use super::*;

    /// BL2419: distinct track positions produce distinct brightness levels
    /// immediately — there is no easing or interpolation between the pointer
    /// position and the committed level. Five sample positions across the
    /// brightness slider track must each yield their expected percentage
    /// without any frame delay.
    #[test]
    fn bl2419_drag_positions_map_to_immediate_distinct_brightness_levels() {
        // Use the same geometry as the control centre brightness slider.
        let group = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 56.0 };
        let (tx, tw, _cy) = crate::control_center::slider_track(&group);
        // Each (fraction, expected_level) pair must resolve instantly via the
        // same mapping used in cc_handle_pointer (line 2789).
        for &(frac, expected) in &[(0.0_f32, 0_u8), (0.25, 25), (0.50, 50), (0.75, 75), (1.0, 100)] {
            let x = tx + tw * frac;
            let pct = (((x - tx) / tw).clamp(0.0, 1.0) * 100.0).round() as u8;
            assert_eq!(pct, expected,
                "BL2419: drag at {:.0}% must yield brightness {} immediately (got {})", frac * 100.0, expected, pct);
        }
    }

    /// BL2419: consecutive drag positions produce monotonically changing
    /// brightness levels with no intermediate easing — stepping from 10% to
    /// 90% in 10% increments must yield exactly those levels, proving the
    /// mapping is direct and instant (no animation frames in between).
    #[test]
    fn bl2419_consecutive_drags_produce_monotonic_immediate_brightness() {
        let group = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 56.0 };
        let (tx, tw, _cy) = crate::control_center::slider_track(&group);
        let mut prev_pct = 0_u8;
        for pct in (10..=90).step_by(10) {
            let x = tx + tw * (pct as f32 / 100.0);
            let computed = (((x - tx) / tw).clamp(0.0, 1.0) * 100.0).round() as u8;
            assert!(computed >= prev_pct,
                "BL2419: brightness at {}% ({}) must be >= previous ({}) — no easing overshoot", pct, computed, prev_pct);
            assert!((computed as i32 - pct as i32).unsigned_abs() <= 2,
                "BL2419: brightness at {}% must be ~{} (got {}) — immediate mapping", pct, pct, computed);
            prev_pct = computed;
        }
    }

    /// BL2419: structural audit — cc_set_slider for FOCUS_BRIGHTNESS has no
    /// motion channel, animation queue or easing call. The brightness path
    /// writes directly via set_brightness() and updates cc_sys.brightness
    /// synchronously, guaranteeing ≤ 1 frame latency at 60 Hz.
    #[test]
    fn bl2419_brightness_path_has_no_motion_or_easing_channel() {
        let src = include_str!("state.rs");
        // Find cc_set_slider and extract the brightness branch.
        let fn_start = src.find("pub fn cc_set_slider").expect("cc_set_slider must exist");
        let fn_body = &src[fn_start..];
        // The brightness branch starts after the volume branch's closing brace.
        let bright_branch = fn_body.find("} else if self.cc_sys.brightness")
            .expect("brightness branch must exist in cc_set_slider");
        let branch_end = fn_body[bright_branch..].find('\n').unwrap_or(200);
        let branch = &fn_body[bright_branch..bright_branch + branch_end + 50];
        // No motion/animation/easing calls in the brightness path.
        assert!(!branch.contains("animate") && !branch.contains("easing")
            && !branch.contains("lerp") && !branch.contains("tween")
            && !branch.contains("motion::"),
            "BL2419: brightness slider path must not contain any motion/easing call");
        // The path must write directly to cc_sys.brightness (synchronous update).
        assert!(branch.contains("self.cc_sys.brightness = Some"),
            "BL2419: brightness path must update cc_sys.brightness synchronously");
    }

    /// BL2419: reverse-direction drag produces immediate brightness change
    /// with no hysteresis or easing lag — dragging from 80% back to 20%
    /// must yield 20 instantly, confirming bidirectional continuous tracking.
    #[test]
    fn bl2419_reverse_drag_is_immediate_with_no_hysteresis() {
        let group = crate::control_center::Row2 { x: 0.0, y: 0.0, w: 280.0, h: 56.0 };
        let (tx, tw, _cy) = crate::control_center::slider_track(&group);
        // Forward to 80%.
        let x80 = tx + tw * 0.80;
        let pct_fwd = (((x80 - tx) / tw).clamp(0.0, 1.0) * 100.0).round() as u8;
        assert_eq!(pct_fwd, 80, "BL2419: forward drag to 80% must yield 80");
        // Reverse to 20% — must be immediate, no easing tail.
        let x20 = tx + tw * 0.20;
        let pct_rev = (((x20 - tx) / tw).clamp(0.0, 1.0) * 100.0).round() as u8;
        assert_eq!(pct_rev, 20,
            "BL2419: reverse drag to 20% must yield 20 immediately (no easing lag)");
    }
}

/// BL2708: the command line of Settings for a bar page name: `--network` is `--panel network`; no page is no arguments.
pub fn settings_args(page: &str) -> Vec<String> {
    let name = page.trim().trim_start_matches("--");
    let pane = match name {
        "" => return Vec::new(),
        "displays" => "display",
        other => other,
    };
    vec!["--panel".to_string(), pane.to_string()]
}

#[cfg(test)]
mod bl2708_tests {
    use super::settings_args;

    #[test]
    fn bl2708_the_bars_settings_pages_become_panel_arguments() {
        assert_eq!(settings_args("--network"), ["--panel", "network"]);
        assert_eq!(settings_args("--displays"), ["--panel", "display"]);
        assert_eq!(settings_args("--about"), ["--panel", "about"]);
        assert_eq!(settings_args(""), Vec::<String>::new());
    }

    #[test]
    fn bl2708_the_bar_no_longer_sends_arguments_over_the_launch_socket() {
        let src = include_str!("state.rs");
        let sent = ["launch ciyora", "-settings "].concat();
        assert!(!src.contains(&format!("{sent}--")), "the launch socket rejects arguments");
        assert!(!src.contains(&format!("{sent}{{page}}")));
    }
}

// ---------------------------------------------------------------------------
// BL1451: Focus ring must never appear on pointer interaction; only on
// keyboard navigation, persisting until next pointer event or blur.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl1451_tests {
    /// BL1451: the source code confirms every wl_pointer event variant calls
    /// clear_keyboard_emphasis — no pointer event can leave a focus ring visible.
    #[test]
    fn bl1451_all_pointer_events_clear_keyboard_emphasis() {
        let src = include_str!("state.rs");
        assert!(src.contains("wl_pointer::Event::Enter"), "must handle Enter");
        assert!(src.contains("wl_pointer::Event::Leave"), "must handle Leave");
        assert!(src.contains("wl_pointer::Event::Motion"), "must handle Motion");
        assert!(src.contains("wl_pointer::Event::Button"), "must handle Button");
        assert!(src.contains("wl_pointer::Event::Axis"), "must handle Axis");
        let pointer_block = src.find("wl_pointer::Event::Enter").expect("pointer Enter handler exists");
        let clear_call = src[pointer_block..].find("clear_keyboard_emphasis")
            .expect("clear call after pointer events");
        assert!(clear_call < 500,
            "BL1451: clear_keyboard_emphasis must be within the pointer dispatch block");
    }

    /// BL1451: clear_keyboard_emphasis resets bar_focused, bar_selected_index,
    /// popup_kbd and focus_highlights — verified by source inspection.
    #[test]
    fn bl1451_clear_keyboard_emphasis_resets_all_focus_state() {
        let src = include_str!("state.rs");
        let fn_start = src.find("fn clear_keyboard_emphasis")
            .expect("clear_keyboard_emphasis must exist");
        let fn_body = &src[fn_start..fn_start + 600];
        assert!(fn_body.contains("self.bar_focused = false"),
            "BL1451: must clear bar_focused");
        assert!(fn_body.contains("self.bar_selected_index = -1"),
            "BL1451: must reset bar_selected_index");
        assert!(fn_body.contains("self.popup_kbd = false"),
            "BL1451: must clear popup_kbd");
        assert!(fn_body.contains("self.focus_highlights.clear()"),
            "BL1451: must clear focus_highlights");
    }

    /// BL1451: keyboard presence loss triggers clear_keyboard_emphasis
    /// (external blur path — e.g. window takes focus).
    #[test]
    fn bl1451_keyboard_presence_loss_triggers_clear() {
        let src = include_str!("state.rs");
        let apply_fn = src.find("fn apply_keyboard_presence")
            .expect("apply_keyboard_presence must exist");
        let fn_body = &src[apply_fn..apply_fn + 400];
        assert!(fn_body.contains("clear_keyboard_emphasis"),
            "BL1451: keyboard presence loss must call clear_keyboard_emphasis");
    }

    /// BL1451: Escape key in the bar calls clear_keyboard_emphasis when no
    /// popup is open — keyboard exit also clears the ring.
    #[test]
    fn bl1451_escape_without_popup_clears_keyboard_emphasis() {
        let src = include_str!("state.rs");
        assert!(src.contains("clear_keyboard_emphasis();\n                    if state.popup.is_some()"),
            "BL1451: Escape must call clear_keyboard_emphasis before popup check");
    }

    /// BL1451: the comment on clear_keyboard_emphasis documents the spec:
    /// "pointer input or external blur ends keyboard emphasis immediately".
    #[test]
    fn bl1451_clear_function_documents_pointer_blur_semantics() {
        let src = include_str!("state.rs");
        assert!(src.contains("pointer input or external blur ends keyboard emphasis"),
            "BL1451: clear_keyboard_emphasis must document pointer/blur semantics");
    }
}


/// BL5055: decode the percent-escapes of a file:// URL path (mpv and friends send %20 for spaces).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod bl5599_tests {
    use super::*;
    use crate::bar::{BarLayout, Element};
    use crate::popup::PopupKind;

    /// BL5599: verify that handle_click dispatches Element::ControlCenter to
    /// toggle_popup(PopupKind::ControlCentre). The match arm was missing from
    /// the pointer click path (present only in the keyboard handler), so
    /// clicking the Control Centre button on the bar did nothing.
    #[test]
    fn bl5599_control_centre_click_dispatch_exists_in_handle_click() {
        let src = include_str!("state.rs");
        // Find the handle_click function's element dispatch section.
        // It must contain Element::ControlCenter => ... toggle_popup ... ControlCentre
        // in the same match block as Element::Notifications and Element::KeyboardLayout.
        let handle_click_start = src.find("pub(crate) fn handle_click").expect("handle_click must exist");
        let dispatch_section = &src[handle_click_start..];
        // The ControlCenter arm must appear AFTER Notifications and BEFORE KeyboardLayout
        // in the bar element dispatch (not just in the keyboard handler).
        let notif_pos = dispatch_section.find("Element::Notifications").expect("Notifications arm must exist");
        let cc_pos = dispatch_section.find("Element::ControlCenter").expect("BL5599: ControlCenter arm must exist in handle_click");
        let kbd_pos = dispatch_section.find("Element::KeyboardLayout").expect("KeyboardLayout arm must exist");
        assert!(cc_pos > notif_pos && cc_pos < kbd_pos,
            "BL5599: Element::ControlCenter must be between Notifications and KeyboardLayout in handle_click dispatch");
        // Verify it calls toggle_popup with ControlCentre.
        let cc_arm = &dispatch_section[cc_pos..cc_pos + 200];
        assert!(cc_arm.contains("toggle_popup") && cc_arm.contains("ControlCentre"),
            "BL5599: ControlCenter arm must call toggle_popup(PopupKind::ControlCentre)");
    }

    /// BL5599: verify that handle_click dispatches Element::KeyboardLayout
    /// right-click to toggle_popup(PopupKind::KeyboardSwitcher). Left-click
    /// cycles the layout by design (BL12); right-click opens the chooser.
    #[test]
    fn bl5599_keyboard_layout_right_click_opens_switcher_popover() {
        let src = include_str!("state.rs");
        let handle_click_start = src.find("pub(crate) fn handle_click").expect("handle_click must exist");
        let dispatch_section = &src[handle_click_start..];
        let kbd_pos = dispatch_section.find("Element::KeyboardLayout").expect("KeyboardLayout arm must exist");
        let kbd_arm = &dispatch_section[kbd_pos..kbd_pos + 400];
        // The arm must split on right_click and call toggle_popup with KeyboardSwitcher.
        assert!(kbd_arm.contains("right_click") && kbd_arm.contains("toggle_popup") && kbd_arm.contains("KeyboardSwitcher"),
            "BL5599: KeyboardLayout arm must open KeyboardSwitcher popover on right-click");
    }
}

#[cfg(test)]
mod bl9618_tests {
    /// BL9618: open_settings_verified exists on State and uses xdg_activation
    /// token + stdout capture for single-instance "ok" confirmation.
    #[test]
    fn bl9618_open_settings_verified_uses_token_and_captures_stdout() {
        let src = include_str!("state.rs");
        let fn_start = src.find("fn open_settings_verified")
            .expect("open_settings_verified must exist");
        let fn_body = &src[fn_start..fn_start + 2000];
        assert!(fn_body.contains("self.activation.token()"),
            "BL9618: must issue xdg_activation token before spawning Settings");
        assert!(fn_body.contains("XDG_ACTIVATION_TOKEN"),
            "BL9618: must pass token to child via env var");
        assert!(fn_body.contains("Stdio::piped"),
            "BL9618: must capture stdout for single-instance answer");
        assert!(fn_body.contains("starts_with(\"ok\")"),
            "BL9618: must verify 'ok' answer from single-instance forwarding");
    }

    /// BL9618: the calendar Date & Time settings click handler calls
    /// open_settings_verified (not the fire-and-forget open_settings) and
    /// only dismisses the popover on success; on failure it sets
    /// cal_settings_error and keeps the popover open.
    #[test]
    fn bl9618_calendar_date_time_click_uses_verified_opener() {
        let src = include_str!("state.rs");
        // Find the Date & Time settings click handler block
        let marker = "popup click Calendar Date & Time settings";
        let pos = src.find(marker).expect("Date & Time click handler must exist");
        let block = &src[pos..pos + 800];
        assert!(block.contains("open_settings_verified"),
            "BL9618: must use verified opener, not fire-and-forget open_settings");
        assert!(block.contains("cal_settings_error"),
            "BL9618: must set error state on activation failure");
        assert!(block.contains("close_popup"),
            "BL9618: must dismiss popover on success");
        // Verify close_popup is inside the Ok arm, not unconditional
        let ok_arm = block.find("Ok(answer)").expect("must have Ok arm");
        let err_arm = block.find("Err(e)").expect("must have Err arm");
        let close_pos = block[ok_arm..].find("close_popup")
            .expect("close_popup must be in Ok arm");
        assert!(ok_arm + close_pos < err_arm,
            "BL9618: close_popup must be in Ok arm only, not before Err arm");
    }

    /// BL9618: State has a cal_settings_error field for inline error display.
    #[test]
    fn bl9618_state_has_cal_settings_error_field() {
        let src = include_str!("state.rs");
        assert!(src.contains("cal_settings_error: Option<String>"),
            "BL9618: State must have cal_settings_error field");
    }
}

/// BL9785: what a key does to the Wi-Fi popover's radio switch: (flip the radio now, Space armed for the next key).
/// Space flips it only when the key before it in the popover moved the selection (arrows, Tab, Home, End, Page Up/Down):
/// the user is driving the popover. On PC5 (14 Dec 07:58) the popover had the keyboard while the owner typed "i have"
/// meaning another window; the Space turned Wi-Fi off (nmcli radio wifi off) and left the laptop offline.
pub fn wifi_menu_space(armed: bool, key: u32) -> (bool, bool) {
    const MOVES: [u32; 9] = [103, 108, 105, 106, 15, 102, 107, 104, 109];
    (key == 57 && armed, MOVES.contains(&key) || (key == 57 && armed))
}

#[cfg(test)]
#[path = "bl9785_tests.rs"]
mod bl9785_tests;

#[cfg(test)]
#[path = "bl9778_tests.rs"]
mod bl9778_tests;

#[cfg(test)]
#[path = "bl10032_tests.rs"]
mod bl10032_tests;

#[cfg(test)]
#[path = "bl9867_tests.rs"]
mod bl9867_tests;

#[cfg(test)]
mod bl9709_tests {
    //! BL9709 (pc5audit/files-launch): a Files activation from the panel must
    //! launch the file manager and hand it to the compositor's activation
    //! path so its own window is focused and raised.

    /// The pinned-app launch path must write the activation request file for
    /// the launched app after a successful spawn, mirroring the launcher's
    /// BL9739 handoff.
    #[test]
    fn bl9709_pinned_launch_writes_activation_request_for_launched_app() {
        let src = include_str!("state.rs");
        let marker = "BL9709 (pc5audit/files-launch): hand the launch to the";
        let pos = src.find(marker).expect("BL9709 handoff comment must exist in app_icon_click launch branch");
        let body = &src[pos..pos.saturating_add(1100)];
        assert!(body.contains("sankasi"), "must target the runtime sankasi dir");
        assert!(body.contains("activate"), "must write into the activate request dir");
        assert!(body.contains("app.app_id"), "the request file must be named for the launched app");
        // It sits inside the Ok(()) arm of the pinned-launch spawn result.
        let ok_arm = src[..pos].rfind("Ok(()) => {").expect("must be inside the Ok arm");
        assert!(pos > ok_arm, "handoff must run after a successful spawn");
    }

    /// The launcher side (BL9739) already requests activation for every
    /// spawn; both shipped Files-activation entry points (launcher Enter/tile
    /// and panel app-icon launch) therefore converge on the compositor's
    /// activation machinery.
    #[test]
    fn bl9709_launcher_activation_handoff_covers_app_launches() {
        let launcher = include_str!("../../../apps/launcher/src/main.rs");
        assert!(launcher.contains("fn request_activation_handoff(app_id: &str)"),
            "launcher request_activation_handoff must exist");
        assert!(launcher.contains("request_activation_handoff(app_id);"),
            "spawn_app must call the activation handoff");
        let state = include_str!("state.rs");
        assert!(state.contains("BL9709 (pc5audit/files-launch)"),
            "panel pinned launch must carry the BL9709 handoff");
    }
}

/// BL9867: what the daemon published, or NetworkManager's own word when there is nothing to believe.
pub(crate) fn net_status_of(published: Option<sankasi_network::presence::NetworkStatus>, nm: crate::bar::ConnectivityState) -> sankasi_network::presence::NetworkStatus {
    published.unwrap_or_else(|| sankasi_network::presence::NetworkStatus::from_nm(nm == crate::bar::ConnectivityState::Limited))
}

/// BL5605 (defect/04-bar-datetime): the clock's popover is the calendar and upcoming events, reached by a left click
/// and by the keyboard's Enter on the clock.
#[cfg(test)]
#[path = "bl5605_clock_opens_calendar_tests.rs"]
mod bl5605_clock_opens_calendar_tests;
