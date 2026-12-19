//! Popup menus for the native top bar.
//!
//! Each popup is a separate layer-shell surface on the Overlay layer, positioned
//! below the triggering button. The bar tracks which popup is open (at most one)
//! and closes it on Escape, outside click, or re-click of the same button.
//!
//! Popup types match the original tb10 test expectations:
//! - HubMenu: launcher/hub popover (logo button)
//! - AppMenu: active app's menu popover (☰ button)
//! - WifiMenu: network list popover (Wi-Fi button)
//! - Notifications: notification centre panel (bell button)
//! - ControlCentre: power/user control centre (power or user button)
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::State;
use smithay_client_toolkit::shell::wlr_layer::{Layer, LayerSurface};
use wayland_client::protocol::{wl_keyboard, wl_surface, wl_output};
use wayland_client::Proxy;

/// A12: whether a content resize waits: while the pointer is over the popover or a button is held, the surface keeps its size.
pub fn resize_deferred(pointer_in_popup: bool, pointer_down: bool) -> bool {
    pointer_in_popup || pointer_down
}

#[cfg(test)]
mod a12_resize_tests {
    use super::resize_deferred;

    #[test]
    fn a_resize_waits_while_the_popover_is_being_used() {
        assert!(resize_deferred(true, false), "pointer over the popover");
        assert!(resize_deferred(false, true), "a button is held (a slider drag)");
        assert!(!resize_deferred(false, false), "idle: resize now");
    }
}

/// Which popup is currently open (at most one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupKind {
    HubMenu,
    AppMenu,
    Launcher,
    WifiMenu,
    VolumeMenu,
    Notifications,
    ControlCentre,
    /// TB9: clock/calendar popover anchored below the DateTime element.
    Calendar,
    /// BL259: battery percent, charging state, time remaining.
    BatteryMenu,
    /// BL297: keyboard layout switcher listing all configured layouts.
    KeyboardSwitcher,
    /// BL413: user popover with account name, avatar, Lock, Switch User, Log Out.
    UserMenu,
    /// A12: a tray item's dbusmenu.
    TrayMenu,
    /// A12: the tray icons that did not fit in the bar.
    TrayOverflow,
    /// BL1528: the app icons that did not fit in the bar's app row (opened by the "+N" item).
    AppOverflow,
    /// BL1832: the apps using the microphone, camera, screen or location, each with Stop (opened by a privacy indicator).
    PrivacyMenu,
    /// BL9940: the menu of an app icon in the bar (dock_menu.rs): its windows, New Window, Keep in Bar, Quit.
    AppWindows,
}

impl PopupKind {
    /// Width in logical pixels for this popup type (look-and-feel.md §2).
    pub fn width(self) -> u32 {
        match self {
            PopupKind::HubMenu => 320,       // §2.1: 320px
            PopupKind::AppMenu => 240,       // §2.3: min 200, max 320; 240 default
            PopupKind::Launcher => 584,      // §2.2: 7 x 72 + 6 x 8 + 2 x 16 = 584 px (the spec's 560 was an arithmetic slip)
            PopupKind::WifiMenu => crate::wifi_menu::W, // BL9858: Tahoe's 300–320 px menu
            // BL3967 (BL3930's intent, design): the popover is 200 px wide with the 160 px track centred in it (20 px each side); the
            // width was left at 232, which made the shipped popover take the wide layout and a 36 px margin
            PopupKind::VolumeMenu => crate::sound_menu::W, // BL9859: Tahoe's 300 px Sound menu
            // BL3935: notification centre uses its own wider panel (≥400 log px)
            // to fit group name + preview + count + disclosure + actions hierarchy.
            PopupKind::Notifications => crate::status_menu::NOTIF_PANEL_W,
            PopupKind::ControlCentre => 340, // A12: Control Center (control_center::WIDTH)
            PopupKind::Calendar => crate::popover_data::CAL_PANEL_W, // BL5605: the grid's own width, not the status popover's 440 px
            // BL5077: 400 px so the BL4955 capsules' one-line explanations never ellipsize (the longest, Balanced, measured 256.4 px against the 198 px band the 320 px width left)
            PopupKind::BatteryMenu => crate::battery_menu::W, // BL9860: Tahoe's 300–320 px menu
            PopupKind::KeyboardSwitcher => 200, // BL297: layout list
            // BL9285 (astra46/session-menu-compaction): compact width — content + 24 px
            // padding per side. The longest action label ("Switch User") plus its icon
            // and the avatar disc fit within 220 px; the previous 440 px left excessive
            // whitespace on either side of the menu content.
            PopupKind::UserMenu => 220,
            PopupKind::TrayMenu => 260,
            PopupKind::TrayOverflow => 240,
            PopupKind::AppOverflow => 240,
            PopupKind::PrivacyMenu => 260,
            PopupKind::AppWindows => 280,
        }
    }

    /// Height in logical pixels for this popup type (look-and-feel.md §2).
    pub fn height(self) -> u32 {
        match self {
            PopupKind::HubMenu => crate::popover_data::hub_layout(0, self.width() as f32).height.ceil() as u32,
            PopupKind::AppMenu => 300,
            PopupKind::Launcher => 480,      // §2.2: max-height 480px
            PopupKind::WifiMenu => 220,      // §2.4 + mockup: ~220px
            // BL560: base 240 + 36px per active audio stream (slider + label + gap).
            // Stream count is not known at enum-method time; use a generous default
            // that accommodates up to 4 streams without clipping. The actual content
            // is clipped by the compositor if fewer streams are active.
            PopupKind::VolumeMenu => 384,
            PopupKind::Notifications => 500,
            PopupKind::ControlCentre => 420, // A12: sized to content (popover_data::popup_size)
            // BL575: base 440 + up to 120px for world clocks (4 cities × 28px)
 // + up to 110px for calendar events (4 events × 28px). Generous default
 // accommodates full content; compositor clips if fewer items active.
 PopupKind::Calendar => 670,
            PopupKind::BatteryMenu => 560,   // BL414: battery info + power profile selector (3 profiles); BL2848: + the 40 px Battery saver row
            PopupKind::KeyboardSwitcher => 200, // BL297: header + layout rows
            PopupKind::UserMenu => crate::popover_data::user_height(), // A12: six session rows
            PopupKind::TrayMenu => 120,       // sized to the menu (popover_data::popup_size)
            PopupKind::TrayOverflow => 120,
            PopupKind::AppOverflow => 120, // sized to the hidden-app count (popover_data::popup_size)
            PopupKind::PrivacyMenu => 120, // sized to the app count (popover_data::popup_size)
            PopupKind::AppWindows => 120, // sized to the window count (popover_data::popup_size)
        }
    }

    /// Corner radius in logical pixels, from the radius role tokens: the launcher is `launcher` (xl, 20 px), every other popover
    /// `popover` (md, 10 px).
    pub fn radius(self) -> f32 {
        match self {
            PopupKind::Launcher => sankasi_toolkit::controls::spec::radius("launcher"),
            // BL9073 (astra30/datetime-panel-glass): calendar popover uses 16 px
            // corner radius per §4.5 for luminous glass enclosure matching the
            // reference's rounded shapes, not the generic 10 px popover radius.
            PopupKind::Calendar => sankasi_toolkit::controls::spec::radius("calendar"),
            // BL9858/BL9860/BL9859: Tahoe's status menus (Wi-Fi, battery, sound) have a 12–14 px outer radius: the lg step (14 px)
            PopupKind::WifiMenu | PopupKind::BatteryMenu | PopupKind::VolumeMenu => sankasi_ui::theme::tokens()["radius"]["lg"].as_f64().unwrap_or(14.0) as f32,
            _ => sankasi_toolkit::controls::spec::radius("popover"),
        }
    }

    /// Label for logging and the layer-shell namespace.
    pub fn name(self) -> &'static str {
        match self {
            PopupKind::HubMenu => "sankasi-hub-menu",
            PopupKind::AppMenu => "sankasi-app-menu",
            PopupKind::Launcher => "sankasi-launcher",
            PopupKind::WifiMenu => "sankasi-wifi-menu",
            PopupKind::VolumeMenu => "sankasi-volume-menu",
            PopupKind::Notifications => "sankasi-notifications",
            PopupKind::ControlCentre => "sankasi-control-centre",
            PopupKind::Calendar => "sankasi-calendar",
            PopupKind::BatteryMenu => "sankasi-battery-menu",
            PopupKind::KeyboardSwitcher => "sankasi-keyboard-switcher",
            // BL413: user popover with account, Lock, Switch User, Log Out.
            PopupKind::UserMenu => "sankasi-user-menu",
            PopupKind::TrayMenu => "sankasi-tray-menu",
            PopupKind::TrayOverflow => "sankasi-tray-overflow",
            PopupKind::AppOverflow => "sankasi-app-overflow",
            PopupKind::PrivacyMenu => "sankasi-privacy-menu",
            PopupKind::AppWindows => "sankasi-app-windows",
        }
    }
}

/// State for the currently-open popup surface.
pub struct PopupSurface {
    pub kind: PopupKind,
    pub layer_surface: LayerSurface,
    pub wl_surface: wl_surface::WlSurface,
    /// Exact scale and viewport for this popup's own output.
    pub frac: crate::fractional::SurfaceScale,
    /// Keyboard proxy for this popup surface so it receives key events
    /// (Escape to close) when it has OnDemand keyboard focus.
    /// None when the seat was not bound yet (popup opened right after startup); the popup
    /// still opens and closes by pointer, only Escape is unavailable for that popup.
    pub keyboard: Option<wl_keyboard::WlKeyboard>,
    /// X position of the popup relative to the bar's left edge (logical px).
    pub anchor_x: u32,
    /// Retain the originating output after the temporary pointer-bar context ends.
    pub output: Option<wl_output::WlOutput>,
    /// A12: the surface's current size in logical px: content-sized for Wi-Fi, volume and user (`popover_data::popup_size`).
    pub w: u32,
    pub h: u32,
    /// BL711: when it started opening (140 ms fade + 4 px slide, look-and-feel section 2).
    pub opened_at: std::time::Instant,
    /// The displayed frame at the latest direction change.
    pub motion_from: crate::motion::PopoverFrame,
    pub endpoint_painted: bool,
    /// Start the entrance clock only when a presentable first frame exists.
    pub opening_started: bool,
    /// A compositor-closed layer role cannot be used for another entrance.
    pub compositor_dismissed: bool,
    /// BL711: when it started closing (80 ms reverse); it is destroyed when that has run.
    pub closing_since: Option<std::time::Instant>,
}

impl Drop for PopupSurface {
    fn drop(&mut self) {
        self.frac.destroy();
    }
}

impl State {
    /// Toggle the given popup: open if closed, close if already open.
    /// Closes any other open popup first (only one at a time per look-and-feel.md §1.4).
    pub fn toggle_popup(&mut self, kind: PopupKind, anchor_x: u32) {
        let mut motion_from = crate::motion::popover_frame(true, 0.0, self.theme.reduce_motion);
        if let Some(ref popup) = self.popup {
            if popup.kind == kind && popup.closing_since.is_none() {
                self.close_popup();
                return;
            }
            if popup.kind == kind && popup.closing_since.is_some() {
                // BL850: the dismissal and its button click in ONE Wayland batch
                // must stay a close. A later activation can reverse immediately.
                if self.popup_dismissed_this_batch {
                    self.popup_dismissed_this_batch = false;
                    return;
                }
                if !popup.compositor_dismissed {
                    let displayed = self.popup_frame(self.popup_configured).unwrap_or(motion_from);
                    let popup = self.popup.as_mut().unwrap();
                    popup.motion_from = displayed;
                    popup.closing_since = None;
                    popup.opened_at = std::time::Instant::now();
                    popup.opening_started = true;
                    popup.endpoint_painted = false;
                    if kind == PopupKind::Notifications {
                        self.read_notification_centre_on_open();
                    }
                    if kind == PopupKind::Launcher {
                        (self.launcher_scroll, self.launcher_scroller) = (0.0, Default::default());
                    }
                    self.popup_dirty = true;
                    log::info!("reopening popup from its current frame");
                    self.sync_popover_rect_file();
                    return;
                }
                // An externally closed role is no longer on screen: a fresh
                // layer starts hidden rather than committing to the dead role.
                motion_from = crate::motion::popover_frame(true, 0.0, self.theme.reduce_motion);
            }
        }

        // Remove any existing popup (even one mid fade-out) before opening a new one: two never overlap.
        self.destroy_popup();
        // BL1880: which button this popover comes from, for handing the keyboard focus back to it when it closes
        self.popup_opener = self.opener_at(anchor_x);
        if kind == PopupKind::Launcher {
            self.launch_flow.reset();
            // BL9939: every opening starts at the first app
            (self.launcher_scroll, self.launcher_scroller) = (0.0, Default::default());
        }
        if kind == PopupKind::Calendar {
            self.calendar_app = crate::calendar_data::calendar_app(self.launcher_apps());
            // BL4953: the compact agenda comes from the local .ics files when EDS has nothing; refresh on open.
            self.today_events = crate::today::upcoming(&crate::today::read_calendar_files(&crate::today::calendar_dir()), chrono::Local::now().naive_local(), 31, 64);
        }

        // BL538: clear unread notification count when the notification centre opens.
        if kind == PopupKind::Notifications {
            // looking at the centre reads everything: tell the daemon, or the next poll counts them unread again
            self.read_notification_centre_on_open();
            // the switch is drawn at rest on opening: no slide for a state that was already there
            self.dnd_drawn = self.dnd_enabled;
            self.dnd_changed_at = None;
            self.notif_tab = crate::today::Tab::Notifications;
            self.notif_tab_changed_at = None;
            self.notif_scroll = 0.0;
            self.notif_focus = None;
            self.notif_reserve = !self.notifications.is_empty();
            self.notif_fit_h = None;
            self.notif_refit();
            let now = std::time::Instant::now();
            self.notif_tab_motion = crate::motion::HighlightTransition::settled(false, now);
            self.dnd_motion = crate::motion::HighlightTransition::settled(self.dnd_enabled, now);
            self.swipe_start = None;
            self.dirty = true;
        }

        // Create a new layer surface on the Overlay layer, anchored below the button.
        let wl_surface = self.compositor.create_surface(&self.qh);
        let frac = self.fractional.attach(&wl_surface, &self.qh);
        let layer_surface = self.layer_shell.create_layer_surface(
            &self.qh,
            wl_surface.clone(),
            Layer::Overlay,
            Some(kind.name()),
            // SC5: a popup opened from a per-output bar is on that bar's output
            self.popup_output.as_ref(),
        );

        if kind == PopupKind::WifiMenu {
            // the networks come from NetworkManager once per opening, not on every frame of the open motion
            self.wifi_networks = crate::dbus::list_wifi_networks();
            self.wifi_saved = crate::dbus::saved_wifi_ssids();
        }
        let (w, h) = self.popup_dims(kind);

        // Anchor to top-left so we can position via margin.
        layer_surface.set_anchor(
            smithay_client_toolkit::shell::wlr_layer::Anchor::TOP
                | smithay_client_toolkit::shell::wlr_layer::Anchor::LEFT,
        );
        layer_surface.set_size(w, h);
        // BL5217 (astra27): anchor to trigger with 8 px offset below the bar
        // (was 4 px; the review found the popover visually glued to the bar).
        // keep the popup on screen: a right-cluster button (Wi-Fi at x=1676 on 1920 px) put a 400 px menu past the
        // right edge (the test machine 25 Nov); 8 px from the edge, as on the left
        // BL9525-cc-fix: Control Centre needs ≥12 px left margin so circle
        // tiles at PAD=12 are never clipped; other popups keep 8 px minimum.
        let min_left = if kind == PopupKind::ControlCentre { crate::control_center::PAD.ceil() as u32 } else { 8 };
        let left = popup_left_with_min(anchor_x, w, self.popup_bar_width(), min_left);
        layer_surface.set_margin(crate::state::BAR_HEIGHT as i32 + 8, 0, 0, left as i32);
        layer_surface.set_keyboard_interactivity(
            smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity::OnDemand,
        );
        wl_surface.commit();

        // No keyboard proxy per popup (TB10, the test machine 25 Nov): a wl_keyboard is per seat, not per surface. The one
        // created at startup (state.rs new_capability) already gets enter/key/leave for every surface of this
        // client, popups included. Creating one per popup (never released) delivered each key N times: after 7
        // popups Super+B toggled 8 times (back off) and Right moved 8 elements.
        let keyboard = None;

        self.popup = Some(PopupSurface {
            kind,
            layer_surface,
            wl_surface,
            frac,
            keyboard,
            anchor_x,
            output: self.popup_output.clone(),
            w,
            h,
            opened_at: std::time::Instant::now(),
            motion_from,
            endpoint_painted: false,
            opening_started: false,
            compositor_dismissed: false,
            closing_since: None,
        });
        self.calendar.reset_view();
        if kind == PopupKind::ControlCentre {
            self.cc_expanded = None;
            self.cc_scroll = 0.0;
            self.cc_detail.clear();
            self.cc_detail_focus = None;
            self.cc_join = None;
            self.cc_status.clear();
            self.refresh_cc_system();
        }
        // TB2: reset keyboard selection to first item when a popup opens.
        self.popup_selected = 0;
        self.popup_kbd = false;
        // BL4957: a fresh popover starts with an empty percentage-entry buffer.
        self.volume_typed.clear();
        self.popup_dirty = true;
        self.popup_configured = false;
        if kind == PopupKind::HubMenu {
            // TB2: the workspaces the hub shows come from the compositor each time it opens
let output = self.clicked_output_slot();
            if let Some((ids, active)) = crate::dbus::query_monitor_workspaces(output) {
                self.hub_workspaces = (ids.len(), active);
                self.hub_workspace_indices = ids;
                self.hub_workspace_output = Some(output);
            } else {
            let output = self.popup_output.clone().or_else(|| self.output_state.outputs()
                .find(|o| self.primary_output.as_ref() == Some(&o.id())));
            let name = output.as_ref().and_then(|o| self.output_state.info(o)).and_then(|i| i.name);
            let (indices, active) = crate::dbus::query_output_workspaces(name.as_deref());
            self.hub_workspaces = (indices.len(), active);
            self.hub_workspace_indices = indices;
                self.hub_workspace_output = None;
            }
            // BL548: workspace thumbnails for the hub tiles; empty vec falls back to numbered tiles.
            self.ws_thumbnails.clear();
            self.request_ws_thumbnails();
        }
        if kind == PopupKind::BatteryMenu {
            // Settings may have changed the power mode since the bar last looked: the check mark must say what is set now
            self.system.power_profile = crate::dbus::read_power_profile();
        }
        if kind == PopupKind::VolumeMenu {
            // Settings (or a key) may have changed the volume since the bar last looked
            if let Some((v, m)) = crate::dbus::current_volume() {
                self.system.volume_level = v;
                self.system.volume_muted = m;
            }
            // BL9859: the devices as they are now (the list sizes the menu; the hotplug poll follows changes while open)
            self.system.audio_sinks = crate::dbus::read_wpctl_sinks();
        }
        if crate::debug::enabled() {
            let mut summary = crate::popover_data::data_summary(
                kind,
                &self.system,
                &self.wifi_networks,
                self.notifications.len(),
                self.notification_unread,
                self.dnd_enabled,
            );
            if kind == PopupKind::HubMenu {
                summary = crate::popover_data::hub_summary(self.hub_workspaces.0, self.hub_workspaces.1);
            }
            if kind == PopupKind::Launcher {
                summary = crate::popover_data::launcher_summary(self.launcher_apps());
            }
            if kind == PopupKind::AppMenu {
                self.app_menu_reg.focus(&self.focused_app_id);
                summary = crate::popover_data::app_menu_summary(&self.focused_app_name, &self.focused_app_id, self.focused_app_has_actions);
            }
            if kind == PopupKind::ControlCentre {
                let d = self.cc_data();
                summary = format!(
                    "source=control-center tiles={} wifi={:?} bluetooth={:?} dnd={:?} night={:?} airplane={:?} brightness={} volume={} player={}",
                    crate::control_center::TILES.len(),
                    d.tile_state(crate::control_center::Tile::Wifi),
                    d.tile_state(crate::control_center::Tile::Bluetooth),
                    d.tile_state(crate::control_center::Tile::Dnd),
                    d.tile_state(crate::control_center::Tile::NightLight),
                    d.tile_state(crate::control_center::Tile::Airplane),
                    d.brightness.map(|b| b.to_string()).unwrap_or_else(|| "none".into()),
                    d.volume,
                    d.mpris
                );
            }
            crate::debug::log(format!("popup open kind={} x={} data: {}", kind.name(), anchor_x, summary));
            if kind == PopupKind::ControlCentre {
                // screen-px rects (logical) of every control, from the same layout the drawing and the click use
                let l = self.cc_layout();
                let (ox, oy) = (left as i32, crate::state::BAR_HEIGHT as i32 + 8);
                for (i, t) in l.tiles.iter().enumerate() {
                    crate::debug::log(format!("control cc-tile-{} {},{},{},{}", i, ox + t.x as i32, oy + t.y as i32, t.w as i32, t.h as i32));
                    let c = crate::control_center::chevron_rect(t);
                    crate::debug::log(format!("control cc-chevron-{} {},{},{},{}", i, ox + c.x as i32, oy + c.y as i32, c.w as i32, c.h as i32));
                }
                for (name, g) in [("brightness", l.brightness), ("volume", l.volume)] {
                    let (tx, tw, cy) = crate::control_center::slider_track(&g);
                    crate::debug::log(format!("control cc-slider-{} {},{},{},{}", name, ox + tx as i32, oy + cy as i32 - 8, tw as i32, 16));
                }
            }
            if kind == PopupKind::Launcher {
                // the first tiles' rects in screen px (logical), from the geometry the drawing and hit tests share, for the
                // the test machine checks that click and drag tiles
                let (ox, oy) = (left as i32, crate::state::BAR_HEIGHT as i32 + 8);
                for i in 0..14 {
                    let (tx, ty, tw, th) = crate::launcher_grid::tile_rect(i, w as f32);
                    crate::debug::log(format!("control launcher-tile-{} {},{},{},{}", i, ox + tx as i32, oy + ty as i32, tw as i32, th as i32));
                }
            }
            if kind == PopupKind::VolumeMenu {
                // the slider track in screen px (logical), from the same geometry the drawing and the click use: a the test machine check
                // clicks this rect instead of constants that can drift (TB7, the test machine 26 Nov: a click at a guessed x left wpctl at 25 %)
                let t = crate::sound_menu::track(&crate::sound_menu::layout(self.system.audio_sinks.len()));
                let _ = w;
                crate::debug::log(format!(
                    "control volume-track {},{},{},{}",
                    left as i32 + t.x as i32,
                    crate::state::BAR_HEIGHT as i32 + 8 + t.row_top as i32,
                    t.w as i32,
                    t.row_h as i32
                ));
            }
        }
        log::info!("opened popup {:?} at x={}", kind, anchor_x);
    }

    /// A12: what sizes a popover, read from the current data.
    pub fn popup_content(&self) -> crate::popover_data::PopupContent {
        crate::popover_data::PopupContent {
            // the launcher is as tall as its content (full height while searching, in a folder or on another tab)
            launcher_items: (self.launcher_tab == 0 && !self.launcher_searching() && self.launcher_folder.is_none())
                .then(|| self.launcher_apps_cached_len())
                .flatten(),
            launcher_recents: self.launcher_recents.len().min(crate::launcher_grid::COLS),
            launcher_search_list_h: if self.launcher_searching() { self.launcher_search_list_h } else { None },
            wifi_adapter: self.system.wifi_adapter,
            wifi_on: self.system.wifi_on,
            // BL9858: the Wi-Fi menu's grouped rows (one per SSID), how many are Known Networks, and the no-internet state
            wifi_networks: crate::wifi_menu::ordered_rows(&self.wifi_networks, &self.wifi_saved).0.len(),
            wifi_connected: crate::wifi_menu::ordered_rows(&self.wifi_networks, &self.wifi_saved).1,
            wifi_subtitle: self.net_status.popover_subtitle().is_some(),
            wifi_recovery: self.net_status.overlay().is_some() && self.wifi_networks.iter().any(|n| n.3),
            streams: self.system.audio_streams.len(),
            sinks: self.system.audio_sinks.len(),
            mpris: self.system.mpris_active,
            mpris_title: !self.system.mpris_title.is_empty(),
            mpris_artist: !self.system.mpris_artist.is_empty(),
            notif_apps: self.notifications.iter().map(|n| n.app_name.clone()).collect(),
            notif_expanded: self.notif_expanded.clone(),
            notif_cap: self.notif_cap(),
            today_height: (self.notif_tab == crate::today::Tab::Today).then(|| crate::today::today_layout(&self.today_order, &self.today_data()).height.ceil() as u32),
            cal_weeks: crate::popover_data::CAL_GRID_WEEKS,
            cal_notifs: self.notifications.len().min(3),
            cal_clocks: self.system.world_clocks.len(),
            cal_events: self.calendar_agenda().len(),
            cal_action: self.calendar_app.is_some(),
            cc_detail_rows: self.cc_detail_len(),
            // BL5604: the same tile set the grid is laid out from
            cc_tile_set: Some(self.cc_data().tile_set()),
            tray_menu_rows: self.tray_menu_rows().len(),
            tray_menu_height: crate::sni::menu_layout(&self.tray_menu_rows()).height as u32,
            tray_hidden: self.layout.hidden_tray.len(),
            app_hidden: self.layout.hidden_apps.len(),
            privacy_rows: self.privacy_popup_apps().len(),
            dock_menu_height: crate::sni::menu_layout(&self.dock_menu_rows().into_iter().map(|r| r.0).collect::<Vec<_>>()).height as u32,
            app_menu_size: self.app_menu_size(),
            // BL9643: one bar menu title's dropdown
            app_menu_title_size: self.app_menu_title_size(),
            app_menu_title_open: self.app_menu_title_open,
            battery: self.system.battery_available,
            battery_time: !self.system.battery_time_remaining.is_empty() && self.system.battery_time_remaining != "unknown",
            // BL4956: the other signed-in accounts listed in the user menu size and draw its popover.
            user_other: self.system.other_sessions.len(),
            // BL9618: no error on fresh popup construction; set only when
            // Date & Time activation fails via open_settings_verified.
            cal_settings_error: None,
        }
    }

    /// A12: the size of popover `kind` now: sized to its content.
    pub(crate) fn hub_layout(&self, width: f32) -> crate::popover_data::HubLayout {
        if self.hub_workspace_only { crate::popover_data::workspace_chooser_layout(self.hub_workspace_indices.len(), width) }
        else {
            let n = self.hub_workspaces.0.min(crate::popover_data::HUB_MAX_WORKSPACES);
            let focus = if self.popup_kbd && self.popup_selected >= 0 && self.popup_selected as usize <= n {
                self.popup_selected as usize
            } else { self.hub_workspaces.1.min(n.saturating_sub(1)) };
            crate::popover_data::hub_row_layout(self.hub_workspaces.0, width, focus)
        }
    }

    /// BL1718: the logical height of the output the popover opens on: the compositor's xdg-output size, else its current mode
    /// over its scale.
    pub fn popup_output_logical_height(&self) -> Option<u32> {
        let output = self.popup_output.clone().or_else(|| self.popup.as_ref().and_then(|p| p.output.clone()))
            .or_else(|| self.output_state.outputs().find(|o| self.primary_output.as_ref() == Some(&o.id())))
            .or_else(|| self.output_state.outputs().next())?;
        let info = self.output_state.info(&output)?;
        if let Some((_, h)) = info.logical_size { if h > 0 { return Some(h as u32); } }
        let mode = info.modes.iter().find(|m| m.current).or_else(|| info.modes.first())?;
        let scale = info.scale_factor.max(1) as u32;
        Some((mode.dimensions.1.max(1) as u32 / scale).max(1))
    }

    /// BL1718: the notification centre's height cap (70 % of the focused output) when the output is known.
    pub fn notif_cap(&self) -> Option<f32> {
        if !self.notif_reserve {
            // opened empty: the container stays the compact empty panel (BL1742) whatever arrives (BL1258)
            return Some(crate::popover_data::notif_list_top() + crate::popover_data::NOTIF_EMPTY_H);
        }
        // BL4384: the output's cap, lowered to the height the list was fitted to
        let cap = self.popup_output_logical_height().map_or(crate::popover_data::NOTIF_MAX_H, crate::popover_data::notif_max_h);
        Some(self.notif_fit_h.map_or(cap, |f| f.min(cap)))
    }

    /// BL4384: fit the centre to its list now (at opening and after the person opens, closes or clears a group): its content height, up to
    /// the output's cap. Notifications that arrive later scroll inside it; they do not move the container (BL1258).
    pub fn notif_refit(&mut self) {
        if !self.notif_reserve {
            return;
        }
        self.notif_fit_h = None;
        let cap = self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H);
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        self.notif_fit_h = Some(crate::popover_data::notif_scroll_layout_x(&apps, cap, 0.0, Some(&self.notif_expanded)).height.ceil());
    }

    /// BL1719: the notification list's layout at the current scroll, cap and notifications.
    pub fn notif_layout_now(&self) -> crate::popover_data::NotifLayout {
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        crate::popover_data::notif_scroll_layout_x(&apps, self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H), self.notif_scroll, Some(&self.notif_expanded))
    }

    pub fn notif_scroll_clamped(&self, scroll: f32) -> f32 {
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        let lay = crate::popover_data::notif_scroll_layout_x(&apps, self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H), scroll, Some(&self.notif_expanded));
        lay.scroll
    }

    /// BL2603: measure every notification's item (wrapped body, action labels, reply field) and give the layout those heights.
    pub fn refresh_notif_heights(&mut self) {
        use crate::popover_data as pd;
        let pw = self.popup_dims(PopupKind::Notifications).0 as f32;
        let max_w = (pw - pd::PAD - 12.0 - pd::NOTIF_TEXT_X).max(40.0);
        let mut metrics = Vec::with_capacity(self.notifications.len());
        let notifs = self.notifications.clone();
        for n in &notifs {
            let lines = if n.body.is_empty() { Vec::new() } else { pd::wrap_body(&n.body, max_w, &mut |s| crate::today_draw::width(&mut self.text, s, 12.0, cosmic_text::Weight::NORMAL)) };
            let acts = pd::notif_actions(&n.actions);
            let label_w: Vec<f32> = acts.iter().map(|(_, l)| crate::today_draw::width(&mut self.text, l, 12.0, cosmic_text::Weight::MEDIUM)).collect();
            let shape = pd::ItemShape { body_lines: lines.len().max(1), actions: acts.len(), reply: pd::notif_has_reply(&n.actions) };
            metrics.push(crate::state::NotifMetrics { shape, label_w, lines });
        }
        pd::set_item_heights(metrics.iter().map(|m| pd::notif_item_h(m.shape)).collect());
        self.notif_metrics = metrics;
    }

    /// BL2603: where the parts of the item at `index` (top `top`) are, from the measured metrics.
    pub fn notif_parts(&self, index: usize, top: f32, pw: f32) -> crate::popover_data::ItemParts {
        match self.notif_metrics.get(index) {
            Some(m) => crate::popover_data::notif_item_parts(pw, top, m.shape, &m.label_w),
            None => Default::default(),
        }
    }

    /// BL2603 (spec 5.3): close notification `id` in the daemon and slide its item out to the right in 80 ms; the list drops it then.
    pub fn notif_slide_out(&mut self, id: u32) {
        crate::notif_client::clear_one(id);
        if self.notif_reply.as_ref().is_some_and(|(r, _)| *r == id) {
            self.notif_reply = None;
        }
        if self.theme.reduce_motion {
            self.notif_drop(id);
        } else {
            self.notif_slide.push((id, std::time::Instant::now()));
        }
        self.popup_dirty = true;
    }

    fn notif_drop(&mut self, id: u32) {
        self.notifications.retain(|n| n.id != id);
        self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
        self.refresh_notif_heights();
        self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
        self.dirty = true;
    }

    /// BL2603: drop the notifications whose 80 ms slide-out has run; true while any still slides (the popup keeps redrawing).
    pub fn notif_finish_slides(&mut self) -> bool {
        let done: Vec<u32> = self.notif_slide.iter().filter(|(_, t)| t.elapsed().as_millis() >= crate::popover_data::NOTIF_SLIDE_MS).map(|(i, _)| *i).collect();
        self.notif_slide.retain(|(_, t)| t.elapsed().as_millis() < crate::popover_data::NOTIF_SLIDE_MS);
        for id in done {
            self.notif_drop(id);
        }
        if !self.notif_slide.is_empty() {
            self.popup_dirty = true;
        }
        !self.notif_slide.is_empty()
    }

    /// BL2603: send what is typed in the reply field of notification `id` (nothing typed: nothing sent).
    pub fn notif_send_reply(&mut self, id: u32) {
        let Some(text) = self.notif_reply.as_ref().filter(|(r, _)| *r == id).map(|(_, t)| t.trim().to_string()).filter(|t| !t.is_empty()) else { return };
        crate::debug::log(format!("popup Notifications reply id={id}"));
        crate::notif_client::reply(id, &text);
        self.notif_reply = None;
        self.notif_slide_out(id);
    }

    /// BL2603: a key for the reply field: Enter sends, Escape lets go of it, the rest edits (as the launcher's search box does).
    pub fn notif_reply_key(&mut self, key: u32) {
        let Some((id, mut text)) = self.notif_reply.take() else { return };
        match key {
            28 | 96 => {
                self.notif_reply = Some((id, text));
                self.notif_send_reply(id);
            }
            1 => {}
            _ => {
                let mut sel = -1;
                crate::launcher_grid::type_key_shift(&mut text, &mut sel, key, self.shift_down);
                self.notif_reply = Some((id, text));
            }
        }
        self.popup_dirty = true;
    }

    /// BL1719: a wheel / touchpad step (`value` > 0 scrolls down, in surface px); focus and selection stay where they are.
    pub fn notif_wheel(&mut self, value: f64) {
        if !value.is_finite() || value == 0.0 || self.notif_tab != crate::today::Tab::Notifications { return; }
        let next = self.notif_scroll_clamped(self.notif_scroll + value as f32);
        crate::debug::log(format!("notif wheel {value}: scroll {} -> {next}", self.notif_scroll));
        if (next - self.notif_scroll).abs() > f32::EPSILON {
            self.notif_scroll = next;
            self.popup_dirty = true;
        }
    }

    /// BL1719: Up/Down move the focused notification, Page Up/Down and Home/End scroll; the focused row stays in view.
    pub fn notif_key(&mut self, key: u32) {
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        let cap = self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H);
        let (scroll, focus) = crate::popover_data::notif_key_scroll_x(key, &apps, cap, self.notif_scroll, self.notif_focus, Some(&self.notif_expanded));
        self.notif_scroll = scroll;
        self.notif_focus = focus;
        self.popup_dirty = true;
    }

    /// BL2422: Tab (Shift+Tab) moves the focus to the next (previous) notification, wrapping at the ends.
    pub fn notif_tab_step(&mut self, backwards: bool) {
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        let key = crate::popover_data::notif_tab_key(&apps, Some(&self.notif_expanded), self.notif_focus, backwards);
        self.notif_key(key);
    }

    /// BL2422: Delete dismisses the focused notification (as its cross does); the focus goes to the one that takes its place.
    pub fn notif_dismiss_focused(&mut self) -> bool {
        let Some(index) = self.notif_focus else { return false };
        let Some(id) = self.notifications.get(index).map(|n| n.id) else { return false };
        let apps: Vec<String> = self.notifications.iter().map(|n| n.app_name.clone()).collect();
        let next = crate::popover_data::notif_focus_after_removal(&apps, Some(&self.notif_expanded), index);
        if !crate::notif_client::clear_one(id) {
            return false;
        }
        self.notifications.retain(|n| n.id != id);
        self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
        self.notif_focus = next;
        self.notif_scroll = self.notif_scroll_clamped(self.notif_scroll);
        self.dirty = true;
        self.popup_dirty = true;
        true
    }

    /// BL2422: Enter runs the focused notification's default action (the sending app comes forward), marks it read and closes the centre.
    pub fn notif_activate_focused(&mut self) -> bool {
        let Some(id) = self.notif_focus.and_then(|i| self.notifications.get(i)).map(|n| n.id) else { return false };
        let ok = crate::notif_client::invoke_default(id);
        crate::notif_client::mark_read(id);
        if let Some(n) = self.notifications.iter_mut().find(|n| n.id == id) {
            n.read = true;
        }
        self.notification_unread = self.notifications.iter().filter(|n| !n.read).count() as u32;
        self.close_popup();
        self.dirty = true;
        ok
    }

    pub fn popup_bar_width(&self) -> u32 {
        let output = self.popup_output.as_ref().or_else(|| self.popup.as_ref().and_then(|p| p.output.as_ref()));
        output.and_then(|output| self.outputs.values().find(|bar| bar.output == *output))
            .map_or(self.width, |bar| bar.width)
    }

    /// BL9855: the launcher's grid part (its surface less the power row at the bottom), which every launcher hit test and the
    /// grid painter use.
    pub fn launcher_dims(&self) -> (u32, u32) {
        let (w, h) = self.popup_dims(PopupKind::Launcher);
        (w, h.saturating_sub(self.launcher_power_h() as u32))
    }

    /// BL9855: the power row's height: none while searching (the compact capsule).
    pub fn launcher_power_h(&self) -> f32 {
        if self.launcher_searching() { 0.0 } else { crate::launcher_grid::POWER_ROW_H }
    }

    /// BL10118: the height BL10118's session menu takes while a query is typed: the card's height in place of the footer row
    /// (the grid scrolls in that space), so the menu fits the popup as it does when no query is typed.
    pub fn launcher_session_menu_h(&self) -> f32 {
        crate::launcher_grid::power_menu_h()
    }

    /// BL10118: the (width, grid-part height) the session menu is laid out in: the popup's own width and the footer row's
    /// height as `body_h`, the same figures the unsearched menu uses.
    pub fn launcher_session_menu_dims(&self) -> (u32, u32) {
        let (w, h) = self.popup_dims(PopupKind::Launcher);
        (w, (h - self.launcher_power_h() as u32).max(self.launcher_session_menu_h() as u32 + 1))
    }

    pub fn popup_dims(&self, kind: PopupKind) -> (u32, u32) {
        let max_width = self.popup_bar_width().saturating_sub(16).max(1);
        if kind == PopupKind::HubMenu {
            let width = kind.width().min(max_width);
            return (width, self.hub_layout(width as f32).height.ceil() as u32);
        }
        let (w,h) = crate::popover_data::popup_size(kind, self.system.wired_connected, &self.popup_content());
        // BL1258: reserve the bounded history viewport before the first arrival.
        // Incoming/removed notifications update rows without moving the container;
        // Today may still request more room for its cards.
        // BL1718: the reserve is the cap of the output the centre opens on; BL1742: an empty centre is just its content.
        let h = if kind == PopupKind::Notifications && self.notif_tab == crate::today::Tab::Notifications {
            h.max(self.notif_cap().unwrap_or(crate::popover_data::NOTIF_MAX_H) as u32)
        } else { h };
        // BL5572: the Control Centre never grows past the work area; its module stack scrolls.
        // BL9822: the volume panel is likewise constrained to the work area so its
        // recovery actions (Retry, Sound Settings) are never clipped on a small screen.
        let h = if matches!(kind, PopupKind::ControlCentre | PopupKind::VolumeMenu) {
            self.popup_output_logical_height().map_or(h, |o| h.min(crate::control_center::max_panel_height(o as f32) as u32))
        } else { h };
        (w.min(max_width),h)
    }

    /// A12: when the open popover's content changed size (a network appeared, a stream started), resize its surface.
    ///
    /// the test machine 26 Nov (TB7): the resize used to be its own `commit()` with no new buffer, and the compositor lost the layer
    /// under the pointer for that moment: a press on the volume slider 300 ms after another found no surface. Now the
    /// change is only `set_size` (and the new margin) on the pending state: the draw that follows attaches a buffer of the
    /// new size and makes the one and only commit, so the surface never goes unmapped or buffer-less. And it is held back
    /// while the pointer is over the popover or a button is down (the person is using it); the next redraw after the
    /// pointer leaves applies it.
    pub fn resize_popup_to_content(&mut self) {
        let Some(kind) = self.popup.as_ref().map(|p| p.kind) else { return };
        if kind == PopupKind::Launcher && self.launcher_searching() {
            let _ = self.launcher_search_rows(); // refreshes the height the results need
        }
        let (w, h) = self.popup_dims(kind);
        let in_popup = match (&self.pointer_surface, &self.popup) {
            (Some(ps), Some(p)) => *ps == p.wl_surface,
            _ => false,
        };
        let bar_w = self.popup_bar_width();
        let defer = resize_deferred(in_popup, self.pointer_down);
        let Some(p) = self.popup.as_mut() else { return };
        if (p.w, p.h) == (w, h) || defer {
            return;
        }
        p.w = w;
        p.h = h;
        p.layer_surface.set_size(w, h);
        // BL9525-cc-fix: Control Centre needs ≥12 px left margin so circle
        // tiles at PAD=12 are never clipped on resize.
        let min_left = if p.kind == PopupKind::ControlCentre { crate::control_center::PAD.ceil() as u32 } else { 8 };
        let left = popup_left_with_min(p.anchor_x, w, bar_w, min_left);
        p.layer_surface.set_margin(crate::state::BAR_HEIGHT as i32 + 8, 0, 0, left as i32);
        // no commit here: draw_popup attaches the buffer of this size and commits once
    }

    /// Close the currently-open popup, if any: it fades out over 80 ms (none under Reduce Motion, or when it was never
    /// drawn) and is destroyed when that has run (`tick_popup`).
    /// Keep the compositor's Escape flag in step with the launcher: while a folder panel, a folder name box or a tile menu is
    /// open the file `$XDG_RUNTIME_DIR/sankasi/launcher-inner-escape` exists, and the compositor hands Escape to the bar (which
    /// closes only that layer) instead of closing the whole popover. Written or removed only when the state changes.
    pub fn sync_launcher_escape_flag(&mut self) {
        let want = self.popup_kind() == Some(PopupKind::Launcher)
            && self.popup.as_ref().is_some_and(|p| p.closing_since.is_none())
            && (self.launcher_folder.is_some() || self.launcher_menu.is_some() || self.launcher_power_menu.is_some()
            || self.launcher_session_menu.is_some());
        if want == self.launcher_inner_flag {
            return;
        }
        self.launcher_inner_flag = want;
        let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let path = std::path::PathBuf::from(run).join("sankasi/launcher-inner-escape");
        if want {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&path, b"1");
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }

    /// The rectangle of the open bar popover as JSON (logical screen px), for other shell clients that must stay clear of it.
    pub fn popover_rect_json(ns: &str, x: i32, y: i32, w: u32, h: u32) -> String {
        format!("{{\"namespace\":\"{ns}\",\"x\":{x},\"y\":{y},\"w\":{w},\"h\":{h}}}")
    }

    /// Keep `$XDG_RUNTIME_DIR/sankasi/bar-popover-rect` in step with the open popover (written when it opens or changes size,
    /// removed when it closes): the notification toasts read it to stay clear of a right-cluster popover instead of showing
    /// through its glass (the test machine 26 Nov, TB7 evidence). Written only when the content changes.
    pub fn sync_popover_rect_file(&mut self) {
        let want = self.popup.as_ref().filter(|p| p.closing_since.is_none()).map(|p| {
            // BL9525-cc-fix: Control Centre needs ≥12 px left margin so the
            // popover rect file matches the actual on-screen position.
            let min_left = if p.kind == PopupKind::ControlCentre { crate::control_center::PAD.ceil() as u32 } else { 8 };
            let left = popup_left_with_min(p.anchor_x, p.w, self.popup_bar_width(), min_left) as i32;
            Self::popover_rect_json(p.kind.name(), left, crate::state::BAR_HEIGHT as i32 + 8, p.w, p.h)
        });
        if want == self.popover_rect_written {
            return;
        }
        self.popover_rect_written = want.clone();
        let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let path = std::path::PathBuf::from(run).join("sankasi/bar-popover-rect");
        match want {
            Some(json) => {
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, json).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    pub fn close_popup(&mut self) {
        self.app_menu_sub = None;
        self.app_menu_at = None;
        self.wifi_space_armed = false;
        self.power_feedback.dismiss();
        self.volume_drag = false;
        if let Some(p) = self.popup.as_ref().filter(|p| p.closing_since.is_none()) {
            crate::debug::log(format!("popup close kind={}", p.kind.name()));
        }
        let reduce = self.theme.reduce_motion;
        let configured = self.popup_configured;
        let displayed = self.popup_frame(configured);
        // BL10015: a press whose release never reached the bar must not outlive the popover it opened.
        if let Some((_, press)) = self.press_anim.as_mut() {
            press.retarget(false, std::time::Instant::now(), self.theme.reduce_motion);
        }
        if let Some(popup) = self.popup.as_mut() {
            if popup.closing_since.is_some() {
                return;
            }
            if configured && crate::motion::popover_duration_ms(false, reduce) > 0.0 {
                popup.motion_from = displayed.unwrap_or_else(|| crate::motion::popover_frame(true, 140.0, false));
                popup.closing_since = Some(std::time::Instant::now());
                // BL9817: give the keyboard up now, not when the fade ends, so the compositor hands it to the app just
                // launched or activated (keys typed during the fade went into the launcher's search)
                popup.layer_surface.set_keyboard_interactivity(smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity::None);
                smithay_client_toolkit::shell::WaylandSurface::commit(&popup.layer_surface);
                self.popup_dirty = true;
                log::info!("closing popup (fade out)");
                self.sync_popover_rect_file();
                return;
            }
        }
        self.destroy_popup();
    }

    /// Destroy the popup surface now, with no motion.
    pub fn destroy_popup(&mut self) {
        self.calendar.finish();
        self.power_feedback.dismiss();
        self.volume_drag = false;
        self.volume_typed.clear();
        let had = self.popup.is_some();
        if let Some(_popup) = self.popup.take() {
            // LayerSurface and WlSurface are dropped here, which sends the
            // destroy request to the compositor via the wayland-client Drop impl.
            self.popup_dirty = true;
            log::info!("closed popup");
        }
        if had {
            self.sync_launcher_escape_flag();
            self.sync_popover_rect_file();
        }
    }

    /// Every entrance, including reversing an exit, reads the centre. Keep the
    /// immediate badge update and daemon acknowledgement on the same path.
    fn read_notification_centre_on_open(&mut self) {
        // BL2819: the tray announces its unread summary as it opens, before
        // the open marks everything read.
        let unread = crate::notif_badges::unread_ids(&self.notifications, None).len();
        self.notif_announcer.announce_tray_open(&crate::bl2819_notif_a11y::TrayA11y::new(unread, true));
        let ids = crate::notif_badges::unread_ids(&self.notifications, None);
        self.mark_notifications_read(ids);
        self.notification_unread = 0;
        self.dirty = true;
    }

    /// These notifications were read: mark them so locally at once and on the daemon (off the UI thread), once each.
    pub fn mark_notifications_read(&mut self, ids: Vec<u32>) {
        let fresh: Vec<u32> = ids.into_iter().filter(|id| self.read_sent.insert(*id)).collect();
        if fresh.is_empty() {
            return;
        }
        self.notification_unread = crate::notif_badges::mark_read(&mut self.notifications, &fresh);
        self.dirty = true;
        std::thread::spawn(move || {
            for id in fresh {
                crate::notif_client::mark_read(id);
            }
        });
    }

    /// The icon of the app that sent notification `n`, at `px` physical px: the matching installed app's own icon, else the icon
    /// the notification named, else the theme's generic application icon.
    pub fn notif_icon(&mut self, n: &crate::state::NotificationInfo, px: u32) -> Option<tiny_skia::Pixmap> {
        let found = self
            .launcher_apps()
            .iter()
            .find(|a| crate::notif_badges::app_matches(&n.app_name, &a.app_id))
            .map(|a| (a.icon.clone(), a.app_id.clone()));
        let (icon, id) = found.unwrap_or_else(|| (n.icon.clone(), n.app_name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")));
        self.app_icons.get_or_generic(&icon, &id, px).cloned()
    }

    /// Everything the Today cards show, from what the bar already holds plus the local calendar and weather files.
    pub fn today_data(&self) -> crate::today::TodayData {
        let mut d = crate::today::TodayData::empty(chrono::Local::now().naive_local());
        d.events = self.today_events.clone();
        if self.system.battery_available {
            // BL9654: ac_online threads sysfs AC state for plugged-in glyph variants.
 d.battery = Some((self.system.battery_percent, self.system.battery_charging, self.system.battery_ac_online, self.system.battery_time_remaining.clone()));
        }
        d.power_profile = self.system.power_profile.clone();
        d.cpu = self.monitor.cpu.clone();
        d.ram = self.monitor.ram.clone();
        d.clocks = self.system.world_clocks.iter().map(|c| (c.city.clone(), c.time.clone())).collect();
        if self.system.mpris_active {
            d.playing = Some(crate::today::Playing {
                title: self.system.mpris_title.clone(),
                artist: self.system.mpris_artist.clone(),
                playing: self.system.mpris_playback_status == "Playing",
            });
        }
        d.weather = self.today_weather.clone();
        d
    }

    /// Re-read what Today shows from disk: the .ics files, the weather file and the saved card order.
    pub fn refresh_today(&mut self) {
        let now = chrono::Local::now().naive_local();
        self.today_events = crate::today::upcoming(&crate::today::read_calendar_files(&crate::today::calendar_dir()), now, 7, 5);
        self.today_weather = std::fs::read_to_string(crate::today::weather_path()).ok().and_then(|t| crate::today::parse_weather(&t));
        self.today_order = crate::today::order_from_desktop_json(&std::fs::read_to_string(crate::dbus::desktop_json_path()).unwrap_or_default());
    }

    /// Switch the notification centre's page: the pill slides and the page's content fades in.
    pub fn set_notif_tab(&mut self, tab: crate::today::Tab) {
        if self.notif_tab == tab {
            return;
        }
        let now = std::time::Instant::now();
        self.notif_tab_motion.retarget(tab == crate::today::Tab::Today, now, self.theme.reduce_motion);
        self.notif_tab = tab;
        self.notif_tab_changed_at = Some(now);
        if tab == crate::today::Tab::Today {
            self.refresh_today();
        }
        self.popup_dirty = true;
        self.resize_popup_to_content();
        let size = self.popup.as_ref().map(|p| (p.w, p.h));
        log::info!("notification centre tab -> {tab:?}, popup size now {size:?}");
    }

    /// 0..1 progress of the tab change (1 at rest).
    pub fn notif_tab_progress(&self) -> f32 {
        let pos = self.notif_tab_pos();
        if self.notif_tab == crate::today::Tab::Today { pos } else { 1.0 - pos }
    }

    pub fn notif_tab_animating(&self) -> bool {
        self.notif_tab_motion.needs_frame(std::time::Instant::now(), self.theme.reduce_motion)
    }

    /// The selection pill keeps its displayed position when a second tab change arrives.
    pub fn notif_tab_pos(&self) -> f32 {
        self.notif_tab_motion.value(std::time::Instant::now(), self.theme.reduce_motion) as f32
    }

    /// A press at popup-local (x, y) on the Today page: on a card (not its buttons) it may become a drag.
    pub fn today_drag_start(&mut self, x: f32, y: f32) {
        if crate::today::tab_hit(PopupKind::Notifications.width() as f32, x, y).is_some() || self.today_button_at(x, y).is_some() {
            return;
        }
        let d = self.today_data();
        let l = crate::today::today_layout(&self.today_order, &d);
        if let Some(b) = crate::today::card_at(&l, y) {
            self.today_drag = Some(crate::today::TodayDrag { card: b.card, grab_dy: y - b.top, start_y: y, y, active: false });
            self.today_drag_target = None;
        }
    }

    /// The Today cards as they are drawn now: the plain layout, or while dragging the layout with the gap open, gliding.
    pub fn today_shown_layout(&self, data: &crate::today::TodayData) -> crate::today::TodayLayout {
        let plain = crate::today::today_layout(&self.today_order, data);
        let (Some(drag), Some(to)) = (self.today_drag.filter(|d| d.active), self.today_drag_target) else { return plain };
        let (gap, _) = crate::today::drag_layout(&self.today_order, data, drag.card, to);
        crate::today::animate_tops(&self.today_anim_prev, &gap, self.today_glide_progress())
    }

    /// 0..1 progress of the glide the other cards make when the gap moves.
    pub fn today_glide_progress(&self) -> f32 {
        match self.today_anim_at {
            Some(t) if !self.theme.reduce_motion => crate::motion::standard_ease((t.elapsed().as_secs_f64() * 1000.0 / crate::motion::DND_SLIDE_MS).min(1.0)) as f32,
            _ => 1.0,
        }
    }

    /// The pointer moved to popup-local `y` with a card held: start the drag after the slop, move the gap when the slot changes.
    pub fn today_drag_move(&mut self, y: f32) {
        let Some(mut drag) = self.today_drag else { return };
        drag.y = y;
        let data = self.today_data();
        let plain = crate::today::today_layout(&self.today_order, &data);
        if !drag.active && (y - drag.start_y).abs() > crate::today::DRAG_SLOP {
            drag.active = true;
            self.today_anim_prev = self.today_shown_layout(&data).cards.iter().map(|b| (b.card, b.top)).collect();
        }
        if drag.active {
            let h = plain.cards.iter().find(|b| b.card == drag.card).map_or(0.0, |b| b.h);
            let to = crate::today::drop_index(&plain, drag.card, y - drag.grab_dy + h / 2.0);
            if self.today_drag_target != Some(to) {
                // glide the others from where they are drawn now
                self.today_drag = Some(drag);
                self.today_anim_prev = self.today_shown_layout(&data).cards.iter().map(|b| (b.card, b.top)).collect();
                self.today_drag_target = Some(to);
                self.today_anim_at = Some(std::time::Instant::now());
            }
        }
        self.today_drag = Some(drag);
        self.popup_dirty = true;
    }

    /// The button came up: drop the card in the slot, and save the new order in desktop.json when it changed.
    pub fn today_drag_end(&mut self) {
        let Some(drag) = self.today_drag.take() else { return };
        let target = self.today_drag_target.take();
        self.today_anim_at = None;
        if drag.active {
            if let Some(to) = target {
                let data = self.today_data();
                let new = crate::today::apply_drop(&self.today_order, &data, drag.card, to);
                if new != self.today_order {
                    let (k, v) = crate::today::order_key(&new);
                    match crate::control_center::write_desktop_keys_at(&crate::dbus::desktop_json_path(), &[(k, v)]) {
                        Ok(()) => crate::debug::log(format!("today: card order saved: {}", new.iter().map(|c| c.id()).collect::<Vec<_>>().join(","))),
                        Err(e) => crate::debug::log(format!("today: card order not saved: {e}")),
                    }
                    self.today_order = new;
                }
            }
        }
        self.popup_dirty = true;
        self.resize_popup_to_content();
    }

    /// Which now-playing button (0 previous, 1 play/pause, 2 next) is at popup-local (x, y) on the Today page.
    pub fn today_button_at(&self, x: f32, y: f32) -> Option<usize> {
        let d = self.today_data();
        let l = crate::today::today_layout(&self.today_order, &d);
        let b = l.cards.iter().find(|c| c.card == crate::today::Card::NowPlaying)?;
        crate::today::playing_buttons(crate::popup::PopupKind::Notifications.width() as f32, *b)
            .iter()
            .position(|(bx, by, bw, bh)| x >= *bx && x < bx + bw && y >= *by && y < by + bh)
    }

    /// Whether the Do Not Disturb switch knob is still sliding (140 ms, standard ease; none under Reduce motion).
    pub fn dnd_animating(&self) -> bool {
        self.dnd_motion.needs_frame(std::time::Instant::now(), self.theme.reduce_motion)
    }

    pub fn dnd_knob(&self) -> f32 {
        self.dnd_motion.value(std::time::Instant::now(), self.theme.reduce_motion) as f32
    }

    /// BL711: a popup motion (opening or closing) is in flight and frames must keep coming.
    pub fn popup_animating(&self) -> bool {
        let reduce = self.theme.reduce_motion;
        if (self.launcher_scrolling || self.launcher_scroller.bar_showing(std::time::Instant::now()) || self.folder_animating() || self.launcher_motion_animating() || self.launcher_drag.is_some_and(|d| d.active)) && self.popup_kind() == Some(PopupKind::Launcher) {
            return true;
        }
        if self.popup_kind() == Some(PopupKind::Notifications) && (self.dnd_animating() || self.notif_tab_animating() || self.today_drag.is_some_and(|d| d.active)) {
            return true;
        }
        if !reduce && self.cc_press.is_some() && self.popup_kind() == Some(PopupKind::ControlCentre) {
            return true;
        }
        if self.popup_kind() == Some(PopupKind::ControlCentre) {
            let now = self.cc_value_clock.elapsed().as_secs_f64() * 1000.0;
            if self.cc_value_text.iter().any(|t| t.animating(now, reduce)) {
                return true;
            }
        }
        self.popup.as_ref().is_some_and(|p| match p.closing_since {
            Some(_) => true,
            None => !reduce && !p.endpoint_painted,
        })
    }

    /// BL711: the frame clock for popup motion (the 16 ms timer): keeps redrawing while one runs and destroys a popup
    /// whose fade-out has finished.
    pub fn tick_popup(&mut self) {
        if self.popup_kind() == Some(PopupKind::Calendar) && self.calendar.needs_frame() {
            self.popup_dirty = true;
        }
        let reduce = self.theme.reduce_motion;
        if let Some((_, _, rel)) = self.cc_press {
            if reduce || crate::motion::press_done(rel.map(|t| t.elapsed().as_secs_f64() * 1000.0)) {
                self.cc_press = None;
                self.popup_dirty = true;
            }
        }
        let finished = self.popup.as_ref().and_then(|p| p.closing_since).is_some_and(|t| {
            // BL3029: notification centre uses slow token (360 ms); control centre also uses slow token.
            (t.elapsed().as_secs_f64() * 1000.0) >= crate::motion::popover_duration_kind(self.popup.as_ref().is_some_and(|p| matches!(p.kind, PopupKind::ControlCentre | PopupKind::Notifications)), false, reduce)
        });
        if finished {
            self.destroy_popup();
        } else if self.popup_animating() {
            self.popup_dirty = true;
        }
    }

    /// BL711: how the open popup looks now (opacity and vertical offset), None with no popup.
    /// BL5319 (defect/43-motion-popover-open): `configured` gates the animation
    /// start so the 140 ms open motion does not elapse before the popup surface
    /// receives its first Wayland configure and is ready to draw. Without this
    /// gate, `tick_popup()` calls `popup_frame()` every 16 ms immediately after
    /// `toggle_popup()`, resetting `opened_at` on the first call — by the time
    /// the configure arrives (>140 ms later on busy compositors), `endpoint_painted`
    /// is already true, `popup_animating()` returns false, and no redraw ever
    /// shows the popover (the defect: "Launcher remains visible; intended popover absent").
    pub fn popup_frame(&mut self, configured: bool) -> Option<crate::motion::PopoverFrame> {
        let reduce = self.theme.reduce_motion;
        self.popup.as_mut().map(|p| {
            if p.closing_since.is_none() && !p.opening_started && configured {
                // Configure round-trips and initial backend/content work must not
                // consume the animation before the user sees its first buffer.
                p.opened_at = std::time::Instant::now();
                p.opening_started = true;
            }
            // BL9818: the open motion must run on the popover kind's own clock —
            // the notification centre opens on the slow 360 ms token (BL3029),
            // everything else on the shell's 140 ms. On the generic plan the
            // panel's endpoint bookkeeping settled on the wrong duration and an
            // open could be reported settled before the settled frame painted.
            let slow_open = matches!(p.kind, PopupKind::ControlCentre | PopupKind::Notifications);
            let frame = match p.closing_since {
                Some(t) => crate::motion::popover_frame_from(p.motion_from, false, t.elapsed().as_secs_f64() * 1000.0, reduce),
                None => crate::motion::popover_frame_from_kind(slow_open, p.motion_from, true, p.opened_at.elapsed().as_secs_f64() * 1000.0, reduce),
            };
            if frame.done { p.endpoint_painted = true; }
            frame
        })
    }

    /// Whether a popup is currently open.
    pub fn popup_is_open(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.closing_since.is_none())
    }

    /// The kind of the currently-open popup, if any.
    pub fn popup_kind(&self) -> Option<PopupKind> {
        // a popup fading out is already closed as far as clicks and keys go
        self.popup.as_ref().filter(|p| p.closing_since.is_none()).map(|p| p.kind)
    }
}
/// Left edge of a popup `w` wide anchored at `anchor_x` on a bar `bar_w` wide: at the anchor, but moved left so the popup
/// ends at least 8 px before the right edge (and never left of 8 px).
/// BL9525-cc-fix: Control Centre uses 12 px internal padding (PAD), so its
/// left edge must be ≥12 px from the screen edge to prevent circle tiles
/// from being clipped. Other popups keep the original 8 px minimum.
pub fn popup_left(anchor_x: u32, w: u32, bar_w: u32) -> u32 {
    popup_left_with_min(anchor_x, w, bar_w, 8)
}

/// Variant with a configurable minimum left margin. Used by Control Centre
/// which needs ≥12 px to avoid clipping circle tiles at PAD offset.
pub fn popup_left_with_min(anchor_x: u32, w: u32, bar_w: u32, min_left: u32) -> u32 {
    let max_left = bar_w.saturating_sub(w + 8);
    anchor_x.min(max_left).max(min_left.min(max_left))
}

#[cfg(test)]
mod popup_left_tests {
    use super::popup_left;

    #[test]
    fn right_cluster_popup_stays_on_screen() {
        // Wi-Fi at 1676 on a 1920 px bar, 400 px menu: ends at 1912, not 2076
        assert_eq!(popup_left(1676, 400, 1920), 1512);
    }

    #[test]
    fn left_popup_keeps_its_anchor() {
        assert_eq!(popup_left(8, 240, 1920), 8);
        assert_eq!(popup_left(72, 240, 1920), 72);
    }
}

#[cfg(test)]
mod bl228_calendar_popover_tests {
    use super::PopupKind;

    /// BL228: Calendar popup height increased to accommodate date line and notifications summary.
    #[test]
    fn bl228_calendar_popup_height_includes_date_and_notifications() {
        // TB9 was 340; BL228 adds date line (~30px) + notifications header + up to 3 items (~80px)
        let h = PopupKind::Calendar.height();
        assert!(
            h >= 420,
            "BL228: Calendar popup height {} should be >= 420 to fit date + notifications summary",
            h
        );
    }

    /// BL228: Calendar popup width. BL5289/BL5604 widened it from 320 to 440 for wired device/speed text; BL5605
    /// (loop #73: "a narrow calendar sits inside an excessively wide panel") narrows it to the month grid's own width,
    /// `pd::CAL_PANEL_W`, the one constant the painter, the hit testing and the height maths read.
    #[test]
    fn bl228_calendar_popup_width_unchanged() {
        assert_eq!(
            PopupKind::Calendar.width(),
            crate::popover_data::CAL_PANEL_W,
            "BL228/BL5289/BL5604/BL5605: Calendar popup width is the grid's own width ({}px)",
            crate::popover_data::CAL_PANEL_W
        );
    }

    /// BL3935: notification centre panel width must be >=400 log px per design
    /// defect-hunt review to fit group name + preview + count + disclosure + actions.
    #[test]
    fn bl3935_notification_centre_width_is_at_least_400() {
        let w = PopupKind::Notifications.width();
        assert!(w >= 400, "BL3935: Notifications width {} must be >= 400", w);
        // Other popups keep the shared WIDTH (320) — only Notifications is wider.
        assert_eq!(PopupKind::WifiMenu.width(), crate::wifi_menu::W);
        assert_eq!(PopupKind::Calendar.width(), crate::popover_data::CAL_PANEL_W); // BL5605
    }

}

#[cfg(test)]
mod a12_popover_rect_tests {
    use crate::state::State;

    #[test]
    fn the_popover_rect_file_is_json_other_clients_can_read() {
        let j = State::popover_rect_json("sankasi-user-menu", 1637, 32, 280, 311);
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!((v["namespace"].as_str(), v["x"].as_i64(), v["y"].as_i64(), v["w"].as_u64(), v["h"].as_u64()), (Some("sankasi-user-menu"), Some(1637), Some(32), Some(280), Some(311)));
    }
}

#[cfg(test)]
#[path = "bl1453_tests.rs"]
mod bl1453_tests;
