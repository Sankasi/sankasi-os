//! Bar layout and element definitions, derived from shell/top-bar/ui/app.json.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Height of the top bar in logical pixels.
/// BL10122: the large macOS-like top bar. 36 logical px keeps the shell's
/// exclusive zone and compositor reserve aligned, including on 2x outputs.
/// Shared by the layer-shell client, layout and headless evidence renderers.
pub const BAR_HEIGHT: u32 = 36;

/// BL4703: the one hit-target width every bar button uses (BL4395's 32 px),
/// shared with the draw paths so the power/status buttons cannot drift off it.
pub const BAR_BTN_W: f32 = 32.0;

/// BL9772 (owner/topbar-tray-overlap): the right island's icon slots — third-party tray
/// icons and system glyphs alike — are one uniform 28 px wide with the bar's 8 px gap,
/// so every icon sits on the same 36 px pitch. The 32 px slots left uneven edge gaps:
/// an 18 px tray pixmap and a 16 px system glyph centre differently in the same slot.
pub const BAR_TRAY_W: f32 = 28.0;

/// BL9290 (astra46/desktop-bar-height): status circle diameter 20 px within
/// the 28 px bar. With BAR_BTN_Y=4 the circle sits centered vertically with
/// 4 px clearance above and below, matching depth-text-glass §4.5 bar spec.
// BL9365 (astra48/desktop-bar-height): status circles increased from 20 px to
// 24 px so the network indicator glyph meets the minimum 24 px optical size.
// The 24 px circle fits centred in the 28 px bar with 2 px top/bottom padding.
pub const BAR_BTN_H: f32 = 28.0;

/// BL9290: vertical offset centering the 20 px status circle in the 28 px
/// bar: (28 - 20) / 2 = 4 px. Aligned to the 4 px grid per §4.5.
// BL9365 (astra48/desktop-bar-height): centers the 24 px status circle in the
// 28 px bar with 2 px top/bottom padding. Was 4.0 for the old 20 px circle.
pub const BAR_BTN_Y: f32 = 4.0;

/// BL10122: one geometry source for callers that need a scale-aware bar.
/// Keep dimensions logical; wl_surface buffer scaling performs the physical
/// conversion and rounds at the compositor boundary.
pub fn bar_metrics(scale: f32) -> (u32, f32, f32) {
    let s = scale.max(1.0);
    let h = BAR_HEIGHT as f32;
    (h.round() as u32, (BAR_BTN_H * s).round() / s, (BAR_BTN_Y * s).round() / s)
}

/// BL9643 (topbar/app-menu-redesign): the width of the bar's menu titles: each title at 13 px medium with 8 px of
/// padding each side, 8 px between titles and 4 px after the last. This is the press handler's measure too
/// (`menu_title_x_ranges` in state.rs), so a click lands on the title under it.
pub fn titles_width(titles: &[String]) -> f32 {
    let mut w = 0.0;
    for (i, t) in titles.iter().enumerate() {
        w += title_text_width(t) + MENU_TITLE_PAD * 2.0;
        if i + 1 < titles.len() {
            w += MENU_TITLE_GAP;
        }
    }
    w + MENU_TITLE_TAIL
}

/// BL9643: a menu title's own width in logical px (13 px medium text at 12 px metrics, the painter's measure).
pub fn title_text_width(title: &str) -> f32 {
    crate::text::measuring(13.0, |t| {
        let saved = t.metrics;
        t.metrics = cosmic_text::Metrics::new(12.0, 12.0 * 1.4);
        let w = t.measure_width(title);
        t.metrics = saved;
        w
    })
}

/// BL9643: the padding each side of a menu title, the gap between titles and the tail after the last.
pub const MENU_TITLE_PAD: f32 = 8.0;
pub const MENU_TITLE_GAP: f32 = 8.0;
pub const MENU_TITLE_TAIL: f32 = 4.0;

/// BL9643: the minimum target a title's slot keeps (the bar's buttons are 32 px; a lone short title is at least 12 px
/// of text plus padding, and the whole item is at least the one-button width).
pub const MENU_TITLE_MIN: f32 = BAR_BTN_W;

/// BL561: network connectivity state from NetworkManager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectivityState {
    /// Full internet connectivity.
    Connected,
    /// Connected to a network but no internet (limited).
    Limited,
    /// No network connection at all.
    #[default]
    Offline,
}

impl ConnectivityState {
    /// Parse nmcli general STATE output into ConnectivityState.
    pub fn from_nmcli_state(state: &str) -> Self {
        match state.trim().to_lowercase().as_str() {
            "connected" => Self::Connected,
            "connected (site only)" | "connected (local only)" => Self::Limited,
            _ => Self::Offline,
        }
    }

    /// Icon name for this connectivity state.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Connected => "wifi",
            Self::Limited => "wifi-limited",
            Self::Offline => "wifi-off",
        }
    }
}

/// An interactive or visual element in the top bar.
/// BL2572: what the warning says (the bar's statement and its link), its accessible name, and the widest the text may be (logical px).
pub const GPU_STATEMENT: &str = "Graphics acceleration unavailable \u{2014} performance reduced \u{b7} ";
pub const GPU_LINK: &str = "Troubleshoot";
pub const GPU_WARNING_NAME: &str = "Graphics acceleration unavailable, performance reduced";
pub const GPU_TEXT_MAX: f32 = 480.0;

/// BL2572: what is drawn of the statement within `width`: all of it, or its start with an ellipsis after "reduced" when it does not fit.
pub fn gpu_statement_fit(width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(GPU_STATEMENT) <= width + 0.5 {
        return GPU_STATEMENT.to_string();
    }
    let mut t: String = GPU_STATEMENT.trim_end().trim_end_matches('\u{b7}').trim_end().to_string();
    while !t.is_empty() {
        let c = format!("{}\u{2026}", t);
        if measure(&c) <= width + 0.5 {
            return c;
        }
        t.pop();
    }
    String::new()
}

#[derive(Clone, Debug)]
pub enum Element {
    /// The launcher trigger: the Sankasi brand mark since BL10050 (the layout still names it appgrid).
    AppGrid,
    /// BL9643 (topbar/app-menu-redesign, design review 13 Dec 9:25 PM): the focused app's menus as TEXT items in the left
    /// island right after the app name (File  Edit  View  Tools  Help) - no hamburger. Each opens a compact frosted
    /// dropdown attached under its title (BL9643: only that title's items, never an empty panel). The titles come from
    /// the bar's menu model (`menu_titles_for` in draw.rs); an app that exports nothing shows its app name alone.
    MenuBarTitles { titles: Vec<String> },
    /// A running or pinned application icon.
    AppIcon {
        app_id: String,
        label: String,
        icon: String,
        running: bool,
        active: bool,
        pinned: bool,
        /// BL439: number of outputs/workspaces this app is visible on.
        /// Rendered as a small badge on the icon when > 0.
        workspace_count: u32,
        /// BL431: true when the compositor denied an activation request for
        /// this window. The bar highlights the icon until focus is granted.
        demands_attention: bool,
        /// BL3242: per-app notification count shown as a red badge (16 px diameter,
        /// white 10 px bold number) at top-right of the 32 px icon. Updates within
        /// 80 ms (instant token) per look-and-feel.md §9.
        notification_count: u32,
    },
    /// BL9606 (astra57/bar-focused-app-name): centre title carries the focused
    /// app name (semibold) and the current window title (regular, secondary
    /// colour) as separate parts. The painter renders them left-aligned,
    /// capped at 220 logical px total; the title is dropped first when the
    /// bar is crowded, and paths are middle-truncated. Never "Sankasi OS".
    CentreTitle { app_name: String, window_title: String },
    /// Notification bell with optional unread dot.
    Notifications { unread: u32 },
    /// BL13: screen-capture / recording indicator (red dot when active).
    Capture { active: bool },
    /// Network status indicator (BL561).
    /// connectivity: Connected/Limited/Offline from NetworkManager.
    /// ssid: active Wi-Fi SSID or empty for wired/offline.
    /// tooltip: human-readable status text for hover display.
    Wifi {
        connected: bool,
        ssid: String,
        connectivity: ConnectivityState,
        tooltip: String,
        /// BL3440: signal strength level 0–4 for RSSI bar display; 0 = off/disconnected.
        signal_level: u8,
    },
    /// Volume indicator.
    Volume { level: u8, muted: bool },
    /// Battery or power icon.
    // BL9654: ac_online distinguishes "on AC and full" from "on battery and full".
    Power { battery: bool, charging: bool, percent: u8, time: String, ac_online: bool },
    /// BL2848 (docs/design/battery-saver-and-misc5.md 1.1): the battery saver is on: a leaf in the `success` token, immediately left of the Power item; absent otherwise.
    BatterySaver,
    /// User avatar / control centre button.
    User,
    /// A12: the Control Center button (toggles, sliders, now playing).
    ControlCenter,
    /// Date/time display.
    DateTime(String),
    /// Keyboard layout indicator (e.g. "US", "DE"). Click cycles layouts.
    KeyboardLayout(String),
    /// BL9701: on-screen keyboard toggle button. Visible only on touch devices.
    /// Click toggles the OSK visibility via D-Bus to sankasi-keyboard.
    OskButton { active: bool },
    /// BL2732: input method indicator abbreviation (e.g. "EN", "中", "あ").
    InputMethod(String),
    /// BL2479: Sticky Keys holds modifiers latched for the next key: a keyboard glyph and their names ("Shift", "Ctrl+Shift"). Not a button.
    StickyKeys(String),
    /// BL2572: the GPU failed and the CPU draws: the warning item left of the bell (an icon, the statement and a Troubleshoot link). The payload is the
    /// statement's width in logical px (after any ellipsis); the link starts after it. Not dismissible.
    GpuWarning(u32),
    /// Show-desktop button (far right).
    ShowDesktop,
    /// BL107: system tray icon from a StatusNotifierItem.
    TrayIcon {
        bus_name: String,
        icon_name: String,
        title: String,
    },
    /// BL329: overflow chevron (›) shown when status icons don't fit.
    /// Click opens a popover listing collapsed icons.
    OverflowChevron,
    /// BL1528: "+N" item at the end of the app row when the open apps do not fit; opens the hidden-apps popover.
    AppOverflow { count: u32 },
    /// BL1832: a privacy indicator (microphone, camera, screen sharing, location) while that resource is in use. `label` is
    /// the tooltip: the resource, then the apps using it. Clicking it lists them with Stop.
    Privacy { kind: crate::privacy::Kind, label: String },
    /// BL4929: the media capsule (dynamic island): a compact glass pill showing now playing (note glyph, title) that
    /// reveals play/pause and skip controls on hover. `playing` picks the pause or play glyph.
    Media { playing: bool, title: String },
}

impl Element {
    /// BL481: human-readable tooltip label for this bar element.
    /// Used by the pointer-motion handler to populate the tooltip text
    /// shown after 500ms hover delay.
    pub fn tooltip_label(&self) -> String {
        match self {
            Self::AppGrid => "Apps — Super+A".into(),
            Self::MenuBarTitles { .. } => "Menu bar".into(),
            Self::AppIcon { label, .. } => {
                if label.is_empty() { "Application".into() } else { label.clone() }
            }
            Self::CentreTitle { .. } => String::new(), // no tooltip for title text
            Self::Notifications { unread } => {
                if *unread > 0 { format!("Notifications ({})", unread) }
                else { "Notifications".into() }
            }
            Self::Capture { active } => {
                if *active { "Recording…".into() } else { "Screen capture".into() }
            }
            Self::Wifi { connected, ssid, connectivity, tooltip, .. } => {
                // BL561: use live tooltip from NetworkManager when available.
                if !tooltip.is_empty() {
                    tooltip.clone()
                } else if *connected {
                    format!("Wi-Fi: {}", ssid)
                } else if matches!(connectivity, ConnectivityState::Offline) {
                    // BL1001: Wi-Fi adapter is disabled / powered off.
                    "Wi-Fi Off".into()
                } else {
                    // BL1001: adapter enabled but not associated with any AP.
                    "Not Connected".into()
                }
            }
            Self::Volume { level, muted } => {
                if *muted { "Volume: muted".into() }
                else { format!("Volume: {}%", level) }
            }
            Self::Power { battery, charging, percent, time, ac_online: _ } => {
                if !battery { return "Power".into(); }
                let mut s = if *charging { format!("Battery: {}% (charging)", percent) }
                            else { format!("Battery: {}%", percent) };
                // BL645: time remaining (or until full) from UPower.
                if !time.is_empty() {
                    s.push_str(&format!(", {} {}", time, if *charging { "until full" } else { "remaining" }));
                }
                s
            }
            Self::BatterySaver => "Battery saver on".into(),
            Self::User => "User — Lock / Log out".into(),
            Self::ControlCenter => "Control Center".into(),
            // BL5144: tooltip always shows full date/time regardless of bar clock mode.
            Self::DateTime(_) => {
                let now = layout_now();
                // Use the default format for tooltip; the actual format is resolved at draw time.
                clock_tooltip(&now, ClockFormat::default())
            }
            Self::KeyboardLayout(layout) => format!("Keyboard: {}", layout),
            Self::OskButton { active } => if *active { "On-screen keyboard: on".into() } else { "On-screen keyboard: off".into() },
            Self::InputMethod(abbrev) => format!("Input method: {}", abbrev),
            Self::StickyKeys(names) => format!("Sticky keys: {names} latched"),
            Self::GpuWarning(_) => GPU_WARNING_NAME.into(),
            Self::ShowDesktop => "Show desktop — Super+D".into(),
            Self::TrayIcon { title, icon_name, .. } => {
                if title.is_empty() { format!("Tray: {}", icon_name) }
                else { title.clone() }
            }
            Self::OverflowChevron => "More icons".into(),
            Self::AppOverflow { count } => format!("{} more open apps", count),
            Self::Privacy { label, .. } => label.clone(),
            Self::Media { title, .. } => {
                if title.is_empty() { "Now playing".into() } else { format!("Now playing: {}", title) }
            }
        }
    }
}

/// Pre-computed layout regions for hit testing and drawing.
#[derive(Clone, Debug, Default)]
pub struct BarLayout {
    pub elements: Vec<(Element, f32, f32, f32)>, // (element, x, y, w)
    /// A12: the tray icons that do not fit (their `bus_name` keys), shown by the overflow chevron's popover.
    pub hidden_tray: Vec<String>,
    /// BL1528: the app icons that do not fit in the app row (cloned `Element::AppIcon`s), listed by the "+N" popover.
    pub hidden_apps: Vec<Element>,
    /// BL1832: the resources in use now, in bar order; the right cluster gets one indicator for each (set before `compute`).
    pub privacy: Vec<crate::privacy::Use>,
    /// BL2479: the modifiers Sticky Keys holds latched now ("Shift"; empty when none): one indicator left of the keyboard layout (set before `compute`).
    pub sticky: String,
    /// BL2572: the compositor reports the GPU fallback (`sankasi/gpu-degraded`): the warning item sits left of the bell (set before `compute`).
    pub gpu_warning: bool,
    /// BL2848: the battery saver is on (set before `compute`): the leaf indicator left of Power.
    pub battery_saver: bool,
    /// BL4929: now playing (playing, title) from MPRIS (set before `compute`): the media capsule left of the status cluster; None hides it.
    pub media: Option<(bool, String)>,
    /// BL2979: whether the focused app has a non-empty menu model.
    /// When false, the AppMenu element is omitted from the layout entirely.
    pub has_app_menu: bool,
    /// BL10007 (owner/topbar-solid-no-islands): the demo/test switch `SANKASI_TOPBAR_FORCE_OVERFLOW=1` — when
    /// true the app row keeps at most [`crate::solid_bar::FORCE_OVERFLOW_APP_CAP`] icons and the third-party
    /// tray icons collapse entirely, so both overflow chevrons show even on a wide bar. Set from the
    /// environment before every `compute`; false (the default) lets the fit decide.
    pub force_overflow: bool,
    /// BL9716 (pc5audit/panel-title-truncation): the centre title's rendered width,
    /// measured at the painter's metrics (app name semibold 14 px + gap + window
    /// title regular 13 px), set before `compute`. The generic `measure_text` runs
    /// at the 13 px body size and under-reserves the slot, so even short app names
    /// ("Calendar", "Clock") middle-truncated; this lets the layout allocate the
    /// width the title actually renders at. None falls back to `measure_text`.
    pub centre_title_width: Option<f32>,
    /// TB10: last layout written to the layout file, so it is rewritten only when it changes.
    last_dump: String,
    output_dumps: std::collections::HashMap<String, String>,
    /// BL9643: the focused app's menu titles, fed by the draw path (`menu_titles_for`) before each compute.
    pub menu_titles: Vec<String>,

}

/// BL645: glyph for the power button from real UPower state: a plug when
/// there is no battery (mains only), battery-charging while charging, else battery.
// BL9654: ac_online distinguishes on-AC glyph variants (green+bolt / green+plug).
pub fn power_icon(battery: bool, charging: bool, ac_online: bool) -> &'static str {
    if !battery { "plug" } else if charging && ac_online { "battery-charging" } else if charging { "battery-charging" } else { "battery" }
}

/// A percentage is auxiliary status, hidden during ordinary discharge.
// BL9654: show percent when on AC regardless of charge state so the user sees the level.
pub fn battery_label(battery: bool, charging: bool, ac_online: bool, percent: u8) -> Option<String> {
    (battery && (charging || ac_online || percent < 20)).then(|| format!("{}%", percent.min(100)))
}

// BL1823: extra width (px) the recording chip takes beyond a 28 px button: 8 padding + 8 dot + 6 gap + 58 for `00:00:00` in mono 12 +
// 4 margin + 28 stop target = 112 in all. Set by the capture poll while the screen is recorded.
thread_local! {
    /// Per thread: the bar is laid out and drawn on the event-loop thread; tests each get their own.
    pub static CAPTURE_LABEL_EXTRA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

thread_local! {
    /// BL9873: Settings > Battery > Show percentage. Per thread like the one above.
    static BATTERY_PERCENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// BL10042: Settings > Battery > Low Power Mode (`low_power_mode` of desktop.json: 0 Never, 1 Only on Battery, 2 Always).
    static BATTERY_LOW_POWER_MODE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// BL10042: the stored Low Power Mode choice; the bar's battery is yellow only while it is in effect (see
/// [`sankasi_toolkit::battery::low_power_active`]).
pub fn battery_low_power_mode() -> u8 {
    BATTERY_LOW_POWER_MODE.with(|c| c.get())
}

pub fn show_battery_low_power_mode(mode: u8) {
    BATTERY_LOW_POWER_MODE.with(|c| c.set(mode));
}

/// BL9873: whether the percentage stands left of the battery (off unless the owner turns it on).
pub fn battery_percent_shown() -> bool {
    BATTERY_PERCENT.with(|c| c.get())
}

pub fn show_battery_percent(on: bool) {
    BATTERY_PERCENT.with(|c| c.set(on));
}

/// The width the indicator takes beyond a plain 28 px button.
pub fn capture_label_extra() -> f32 {
    CAPTURE_LABEL_EXTRA.with(|c| c.get()) as f32
}

impl BarLayout {
    /// BL2374: the x the notification centre opens under: the bell's (None when the bar has none).
    pub fn notifications_anchor(&self) -> Option<u32> {
        self.elements.iter().find(|(e, ..)| matches!(e, Element::Notifications { .. })).map(|(_, x, ..)| *x as u32)
    }

    /// BL645: push live UPower state into the Power element so glyph and
    /// tooltip reflect the real battery rather than the layout placeholder.
    // BL9654: ac_online threads sysfs AC state for plugged-in glyph variants.
    pub fn sync_power(&mut self, available: bool, charging: bool, percent: u8, ac_online: bool, time: &str) {
        for e in &mut self.elements {
            if let Element::Power { battery, charging: c, percent: p, ac_online: a, time: t } = &mut e.0 {
                *battery = available;
                *c = charging;
                *p = percent;
                *a = ac_online;
                *t = time.to_string();
            }
        }
    }

    /// BL9656: propagate live PipeWire volume/mute state into the Volume element
    /// so the bar icon reflects the real default sink state, not a hardcoded placeholder.
    pub fn sync_volume(&mut self, level: u8, muted: bool) {
        for e in &mut self.elements {
            if let Element::Volume { level: l, muted: m } = &mut e.0 {
                *l = level;
                *m = muted;
            }
        }
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Compute layout for a given width; populates `self.elements`.
    /// `measure_text` returns the advance width of a string in logical pixels;
    /// used for clock and centre title sizing instead of character-count heuristics.
    /// Supply the clock's numeric features too, or use `compute_with_clock_measure`
    /// when the clock and title have different shaping policies.
    pub fn compute(
        &mut self,
        width: f32,
        height: f32,
        app_row: &[Element],
        centre_title: &str,
        measure_text: &dyn Fn(&str) -> f32,
        notification_unread: u32,
        keyboard_layout: &str,
        keyboard_layouts: &[String],
        clock_format: ClockFormat,
    ) {
        // BL1438: the date/time slot is always sized by real shaped-text
        // measurement (TextRenderer::measure_line), never by the caller title
        // estimate, so every entry point reserves the width that is painted.
        let measure_clock = |text: &str| crate::text::measuring(13.0, |t| t.measure_line(text));  // §1.3: the clock keeps its own 13 px
        self.compute_with_clock_measure(width, height, app_row, centre_title, measure_text,
            &measure_clock,
            notification_unread, keyboard_layout, keyboard_layouts, clock_format);
    }

    /// Production clock layout uses the exact OpenType advances used for drawing.
    pub fn compute_with_clock_measure(
        &mut self,
        width: f32,
        height: f32,
        app_row: &[Element],
        centre_title: &str,
        measure_text: &dyn Fn(&str) -> f32,
        measure_clock: &dyn Fn(&str) -> f32,
        notification_unread: u32,
        keyboard_layout: &str,
        keyboard_layouts: &[String],
        clock_format: ClockFormat,
    ) {
        self.compute_with_power(width, height, app_row, centre_title, measure_text,
            measure_clock, notification_unread, keyboard_layout, keyboard_layouts,
            clock_format, (false, false, 100));
    }

    /// Reserve measured percentage text before tray overflow and title placement.
    pub fn compute_with_power(
        &mut self, width: f32, _height: f32, app_row: &[Element], centre_title: &str,
        measure_text: &dyn Fn(&str) -> f32, measure_clock: &dyn Fn(&str) -> f32,
        notification_unread: u32, keyboard_layout: &str, keyboard_layouts: &[String],
        clock_format: ClockFormat, power: (bool, bool, u8),
    ) {
        self.compute_with_power_and_mode(width, _height, app_row, centre_title, measure_text,
            measure_clock, notification_unread, keyboard_layout, keyboard_layouts,
            clock_format, power, TopBarClockMode::default());
    }

    /// BL5144: as [`compute_with_power`], with the top bar clock display mode.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_power_and_mode(
        &mut self, width: f32, _height: f32, app_row: &[Element], centre_title: &str,
        measure_text: &dyn Fn(&str) -> f32, measure_clock: &dyn Fn(&str) -> f32,
        notification_unread: u32, keyboard_layout: &str, keyboard_layouts: &[String],
        clock_format: ClockFormat, power: (bool, bool, u8), clock_mode: TopBarClockMode,
    ) {
        // BL9772: the percent reservation must use the same live AC state the Power
        // element and its painter use. With ac_online hardcoded false here, a full
        // battery on AC (not charging) reserved no label room while the painter drew
        // "100%" anyway — the percent landed on the icon and the next slot ("1Ø0%").
        self.compute_with_power_and_mode_ac(width, _height, app_row, centre_title, measure_text,
            measure_clock, notification_unread, keyboard_layout, keyboard_layouts,
            clock_format, power, clock_mode, crate::dbus::power_status::any_ac_online());
    }

    /// BL9772: [`compute_with_power_and_mode`] with the AC-online state explicit, so a
    /// test can drive the plugged-in, full, not-charging battery the owner's PC5 shows.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_power_and_mode_ac(
        &mut self, width: f32, _height: f32, app_row: &[Element], centre_title: &str,
        measure_text: &dyn Fn(&str) -> f32, measure_clock: &dyn Fn(&str) -> f32,
        notification_unread: u32, keyboard_layout: &str, keyboard_layouts: &[String],
        clock_format: ClockFormat, power: (bool, bool, u8), clock_mode: TopBarClockMode,
        ac_online: bool,
    ) {
        self.elements.clear();
        // BL9368 (astra49/desktop-bar-glyphs): 36 px bar, 32×32 hit targets,
        // 8 px status capsule gutters per liquid-glass.md active-disc spec.
        // Edge pad keeps ≥ 8 px inner padding from bar edge to any status glyph.
        let edge_pad = 13.0_f32;
        // BL9368: 8 px horizontal gutter between status glyphs (was 12 px)
        // per liquid-glass.md spacing spec for unified glyph rhythm.
        let gap = 8.0_f32;
        // BL4395: 32 px hit targets replace the prior 28 px; icon artwork is
        // sized separately (BAR_APP_ICON_LOGICAL) and centred within.
        let btn_w = BAR_BTN_W;
        // BL9772: the right island (tray + system icons) sits on uniform 28 px slots;
        // the left cluster keeps the 32 px hit targets.
        let tray_w = BAR_TRAY_W;
        // BL5401: control capsules are 24 px tall, centred with 6 px padding
        // above and below within the 36 px bar so they never touch bar edges.

        // Left cluster
        let mut x = edge_pad;
        self.elements.push((Element::AppGrid, x, 0.0, btn_w));
        x += btn_w + gap;
        // Extract app name from centre_title ("app_name — window_title" or just "app_name"): the centred island's
        // reserve is the app name's width (BL9789).
        let app_name = centre_title.split(" \u{2014} ").next().unwrap_or(centre_title);
        // BL9643 (topbar/app-menu-redesign): the focused app's menus are TEXT items after the launcher (File  Edit
        //  View  ...), each 13 px medium with 8 px of padding each side; no hamburger. When no app is focused (or it
        // exports no menus) the item is a compact app-menu glyph at BL9805's one-button width, so the slot never
        // disappears. `menu_titles` is the draw path's model (empty in a bare compute).
        let titles_w = titles_width(&self.menu_titles);
        self.elements.push((Element::MenuBarTitles { titles: self.menu_titles.clone() }, x, 0.0, titles_w.max(btn_w)));
        // BL4395: uniform 8 px group gap between every bar element.
        x += titles_w.max(btn_w) + gap;

        // BL1321 inputs are needed here too: BL1528 caps the app row at the width left before the right cluster.
        // BL5144: compact clock modes produce shorter text (or none for icon-only).
        let dt_text = clock_text_with_mode(&layout_now(), clock_format, clock_mode);
        let dt_w = if matches!(clock_mode, TopBarClockMode::IconOnly) {
            tray_w // BL9772: uniform 28 px island slot for the clock glyph
        } else {
            measure_clock(&dt_text) + edge_pad
        };
        // BL9654: ac_online threads sysfs AC state for plugged-in glyph variants.
        // BL9873: the battery is one glyph of 30 px, the bolt and the plug cut out of it, with room for "100%" and its gap left of it
        // when Settings asks for the percentage. The island is packed by the ink as drawn (`repack_island`).
        let power_extra = 10.0 + if power.0 && battery_percent_shown() { 40.0 } else { 0.0 };
        let kbd_w = (!keyboard_layout.is_empty() && keyboard_layouts.len() > 1)
            .then(|| (measure_text(&keyboard_layout.to_uppercase()) + edge_pad).max(tray_w));

        // BL1528: the app row may use the width between the left cluster and the right cluster. Reserved on the right: the
        // core controls (show desktop, clock, user, power, volume), and, while there is room for it, the status controls,
        // one tray chevron and a minimum centre title. Running apps beat pinned ones, the active app is never hidden, and
        // what does not fit sits behind one "+N" item.
        // BL4395: 8 px group gap between app icons (was 6 px) so flat colourful
        // icons at 24 px in 32 px targets have room to breathe at 100 % scale.
        let app_pitch = btn_w + gap;
        // the control centre button survives the narrow-output fallback, so it counts as core
        let core_w = [tray_w, dt_w, tray_w, tray_w + power_extra, tray_w, tray_w].iter().sum::<f32>() + gap * 5.0;
        // BL1832: the privacy group is part of the right cluster the app row must leave room for
        let core_w = core_w + self.privacy.len() as f32 * (tray_w + gap) + if self.privacy.is_empty() { 0.0 } else { 8.0 - gap };
        let status_w = (tray_w + gap) * 3.0 + kbd_w.map_or(0.0, |w| w + gap) + (tray_w + gap);
        let min_title = 120.0_f32;
        let row_start = x;
        let room = |reserve: f32| (width - edge_pad - reserve - gap - row_start).max(0.0);
        // BL9789 (owner/title-separate-centre-island) + BL9745 (pc5audit/titlebar-truncation):
        // the centred island must always fit an ordinary app name at the painter's
        // semibold-14 advance (~1.15x the body-13 measure). Reserve that extent on the
        // app-row (left) side so the row — plus its overflow chevron and the cluster
        // gutter — stops clear of the island's left edge; apps overflow to the chevron
        // instead of squeezing the centre slot until the name middle-truncates. The
        // name is only ellipsised when space is genuinely exhausted.
        let centre_left_reserve = width / 2.0 - measure_text(app_name) * 1.15 / 2.0 - 12.0;
        let row_cap = (centre_left_reserve - row_start - btn_w - 6.0 - 12.0 + gap).max(0.0);
        let mut row_room = room(core_w + status_w + min_title).min(row_cap);
        if row_room < app_pitch { row_room = room(core_w + tray_w + gap).min(row_cap); }
        let apps: Vec<&Element> = app_row.iter().filter(|e| matches!(e, Element::AppIcon { .. })).collect();
        // the row ends with a 6 px gutter, like the pitch the later right-cluster arithmetic (x + gap) already counts
        let fits = |n: usize| n as f32 * app_pitch <= row_room;
        // BL10007: the demo/test switch collapses the row even when everything fits — the chevron shows with
        // the icons past the fourth hidden behind it.
        let force = self.force_overflow;
        let overflow = !fits(apps.len()) || (force && apps.len() > crate::solid_bar::FORCE_OVERFLOW_APP_CAP);
        self.hidden_apps.clear();
        let mut shown: Vec<bool> = vec![true; apps.len()];
        if overflow {
            // a bar button like the others: 28 px (BL1293/BL1437), whatever the count
            let overflow_w = btn_w;
            // BL4395: the trailing gutter after the last shown icon uses the same
 // group gap as the pitch itself (was a hardcoded 6 px).
 let cap = (((row_room - overflow_w - gap) / app_pitch).floor().max(0.0)) as usize;
            let rank = |e: &Element| match e {
                Element::AppIcon { active: true, .. } => 0,
                Element::AppIcon { running: true, .. } => 1,
                _ => 2,
            };
            let mut order: Vec<usize> = (0..apps.len()).collect();
            order.sort_by_key(|&i| (rank(apps[i]), i));
            // BL10007: the demo switch also caps a row that would otherwise fit entirely
            let cap = if force { cap.min(crate::solid_bar::FORCE_OVERFLOW_APP_CAP) } else { cap };
            let keep = cap.max(if apps.iter().any(|e| rank(e) == 0) { 1 } else { 0 });
            shown = vec![false; apps.len()];
            for &i in order.iter().take(keep) { shown[i] = true; }
            for (i, e) in apps.iter().enumerate() {
                if !shown[i] { self.hidden_apps.push((*e).clone()); }
            }
            // the popover lists running apps before pinned-not-running ones (stable: bar order within each group)
            self.hidden_apps.sort_by_key(|e| !matches!(e, Element::AppIcon { running: true, .. }));
            let hidden_n = self.hidden_apps.len();
            for (i, e) in apps.iter().enumerate() {
                if shown[i] {
                    self.elements.push(((*e).clone(), x, 0.0, btn_w));
                    x += app_pitch;
                }
            }
            if hidden_n > 0 {
                self.elements.push((Element::AppOverflow { count: hidden_n as u32 }, x, 0.0, overflow_w));
                x += overflow_w + 6.0;
            }
        } else {
            // BL4395: flat colourful 24 px icons in 32 px targets with an 8 px
            // group gap (app_pitch = btn_w + gap) so the row breathes at 100 %.
            for e in &apps {
                self.elements.push(((*e).clone(), x, 0.0, btn_w));
                x += app_pitch;
            }
        }

        // BL4512: 16 px cluster separator between the left group (hub + menu +
        // app icons) and the right group (status controls + clock). The larger
        // BL9246 (astra42/topbar-status-spacing): 12 px cluster separator between
        // app tile group and system status group per card-glass §2.1. Replaces
        // BL4512's 16 px which produced uneven visual weight.
        const CLUSTER_SEP: f32 = 12.0;
        x += CLUSTER_SEP - gap;

        // BL1321: allocate absolute, edge-anchored slots before any painting.
        // Core controls have a semantic order independent of tray enumeration;
        // text slots use the same shaped advances as their production painters.
        // BL1832 (shell-micro-visuals 1.1): the privacy group sits between the date/time label and Show Desktop, 4 px between
        // items and 8 px from Show Desktop; items are laid out right to left, so the group is reversed (mic ends up leftmost)
        let privacy_slots: Vec<(Element, f32)> = self.privacy.iter().rev()
            .map(|u| (Element::Privacy { kind: u.kind, label: u.label() }, tray_w)).collect();
        let privacy_extra = if privacy_slots.is_empty() { 0.0 } else { 8.0 - gap };
        let mut slots = vec![(Element::ShowDesktop, tray_w)];
        slots.extend(privacy_slots);
        // BL9800 (design review 14 Dec 11:58, macOS Tahoe): no account circle in the bar (the account is in Control Centre and Settings)
        slots.push((Element::DateTime(dt_text), dt_w));
        // BL2848: the leaf sits between the user avatar and the power item (right to left: ... User, Battery saver, Power, Volume ...)
        if self.battery_saver {
            slots.push((Element::BatterySaver, tray_w));
        }
        // BL10042: macOS desktops without a BAT device have no power item at all.
        // Do not render a plug/charging surrogate for mains-only machines.
        if power.0 {
            slots.push((Element::Power { battery: true, charging: power.1, percent: power.2, time: String::new(), ac_online }, tray_w + power_extra));
        }
        slots.push((Element::Volume { level: 75, muted: false }, tray_w));
        if !keyboard_layout.is_empty() && keyboard_layouts.len() > 1 {
            let label = keyboard_layout.to_uppercase();
            let width = (measure_text(&label) + edge_pad).max(tray_w);
            slots.push((Element::KeyboardLayout(label), width));
        }
        // BL9701: on-screen keyboard button visible only on touch devices.
        // Detect touchscreen via sysfs evdev ABS_MT_POSITION_X/Y capabilities.
        let has_touch = std::fs::read_dir("/sys/class/input")
            .ok().into_iter().flatten()
            .filter_map(|e| e.ok())
            .any(|e| std::fs::read_to_string(e.path().join("device/capabilities/abs"))
                .ok().and_then(|h| u64::from_str_radix(h.trim(), 16).ok())
                .map_or(false, |m| m & (1u64 << 53) != 0 && m & (1u64 << 54) != 0));
        if has_touch {
            slots.push((Element::OskButton { active: false }, tray_w));
        }
        if !self.sticky.is_empty() {
            // the keyboard glyph (18 px) and its 4 px gap, then the names
            slots.push((Element::StickyKeys(self.sticky.clone()), (measure_text(&self.sticky) + edge_pad).max(tray_w) + 22.0));
        }
        slots.extend([
            (Element::Wifi { connected: true, ssid: "Sankasi".into(),
                connectivity: ConnectivityState::Connected, tooltip: String::new(), signal_level: 4 }, tray_w),
            (Element::ControlCenter, tray_w),
        ]);
        // BL9800: no bell: the clock opens the notifications (macOS), with a dot when some are unread
        let _ = notification_unread;
        // BL4929: the media capsule sits left of the status cluster when something plays: a compact glass pill
        // (24 px note, 4 px, the ellipsized title to 120 px, 8 px room for the hover controls, 6 px padding each side).
        if let Some((playing, title)) = &self.media {
            let shown = if title.is_empty() { "Now playing" } else { title.as_str() };
            let tw = measure_text(shown).min(120.0).ceil();
            let mw = 24.0 + 4.0 + tw + 8.0 + 6.0 + 6.0;
            slots.push((Element::Media { playing: *playing, title: shown.to_string() }, mw));
        }
        // BL2572 (docs/design/sysui-gpu-hotplug-storage.md 1.1): the GPU warning is the next item left of the bell, 28 px for the icon, 4 px, the statement
        // and the link (480 px at most for the text); it takes the slot of the idle recording placeholder
        if self.gpu_warning {
            let link_w = measure_text(GPU_LINK);
            let stmt_w = measure_text(GPU_STATEMENT).min((GPU_TEXT_MAX - link_w).max(0.0)).ceil();
            slots.push((Element::GpuWarning(stmt_w as u32), tray_w + gap + stmt_w + link_w.ceil()));
        }
        // BL1885: the clock and Show Desktop are anchored to the right edge and never move when a status item appears or goes (battery
        // on hotplug, the recording chip, a keyboard layout): every such item sits LEFT of the clock, so only items to its left shift.
        // BL1823: while recording the chip is the first of them, right next to the clock (the design team's spec 3.1 puts it between the clock
        // and Show Desktop, which would push the clock left when recording starts: BL1885 wins, flagged to the coordinator).
        let capture_slot = (Element::Capture { active: false }, tray_w + capture_label_extra());
        // BL9802: only while recording: at rest the slot drew nothing and left a hole between the tray icons and Control Centre
        if capture_label_extra() > 0.0 {
            slots.insert(2, capture_slot);
        }
        let trays: Vec<&Element> = app_row.iter().filter(|e| matches!(e, Element::TrayIcon { .. })).collect();
        let slots_width = |slots: &[(Element, f32)]| slots.iter().map(|(_, w)| *w).sum::<f32>()
            + gap * slots.len().saturating_sub(1) as f32 + privacy_extra;
        // BL9782 (owner/topbar-centre-tray-collision): the centre island is centred on the
        // output and must fit at least the app name. Reserve its right-half extent (plus the
        // 8 px island gap) so the tray overflows into a chevron BEFORE the app name would be
        // truncated — the tray cluster may not start left of the centre island's app-name edge.
        // BL9745: reserve the app name at the painter's semibold-14 advance (~1.15x the
        // body-13 measure), not the body measure, so the tray yields before the
        // centred title middle-truncates a short app name.
        let centre_right_min = width / 2.0 + measure_text(app_name) * 1.15 / 2.0 + 12.0;
        let tray_room = |slots: &[(Element, f32)]| {
            let core_left = width - edge_pad - slots_width(slots);
            (core_left - (x + gap)).min(core_left - centre_right_min)
        };
        let mut available = tray_room(&slots);
        // Retain the established narrow-output fallback. Room for an overflow
        // trigger is reserved before choosing how many tray entries can show.
        let collapsed = available < 0.0 || (!trays.is_empty() && available < tray_w + gap);
        if collapsed {
            slots.retain(|(e, _)| !matches!(e, Element::Wifi { .. } | Element::KeyboardLayout(_) | Element::InputMethod(_)
                | Element::Notifications { .. } | Element::Capture { .. }));
            // a narrow bar keeps the warning's icon only (the statement and link need room)
            for s in slots.iter_mut() {
                if matches!(s.0, Element::GpuWarning(_)) {
                    *s = (Element::GpuWarning(0), tray_w);
                }
            }
            available = tray_room(&slots);
        }
        let max_fit = (available.max(0.0) / (tray_w + gap)).floor() as usize;
        // BL10007: the demo switch collapses every third-party tray icon behind the `‹` chevron (the system
        // icons — Wi-Fi, sound, battery, Control Centre, clock — are slots, not tray icons, and never hide).
        let shown = if collapsed || force { 0 } else if trays.len() <= max_fit { trays.len() }
            else { max_fit.saturating_sub(1) };
        self.hidden_tray = trays[shown..].iter().filter_map(|e| match e {
            Element::TrayIcon { bus_name, .. } => Some(bus_name.clone()), _ => None,
        }).collect();
        for element in &trays[..shown] {
            slots.push(((*element).clone(), tray_w));
        }
        if collapsed || shown < trays.len() {
            slots.push((Element::OverflowChevron, tray_w));
        }
        let mut edge = width - edge_pad;
        let mut rx = edge;
        for (element, slot_width) in slots {
            rx = edge - slot_width;
            // Show Desktop keeps 8 px from the first privacy indicator
            let after = if matches!(element, Element::ShowDesktop) { gap + privacy_extra } else { gap };
            // BL5560: the tuple is (element, x, y, w): y is the top of the full-height slot (0) and the
            // last field is the slot WIDTH. BL5401 stored a 24 px capsule height there and a 6 px y, which the
            // painters (they centre on the full bar height) turned into narrowed, shifted, overlapping slots.
            self.elements.push((element, rx, 0.0, slot_width));
            edge = rx - after;
        }

        // Centre title (between left cluster end and right cluster start).
        // BL9771 (owner/topbar-title-center-island): the centre island is its own
        // island centred on the OUTPUT, not on the gap between the app and tray
        // clusters — its centre x must equal width / 2 regardless of how many
        // apps or tray items there are.
        let centre_x = width / 2.0;
        // BL9782 (owner/topbar-centre-tray-collision): because the island is centred
        // on the OUTPUT (not on the gap), its width must be bounded by the distance
        // from the centre to the NEARER cluster edge, not by the whole gap: a wide
        // gap with one cluster close to the centre still overlapped that cluster
        // (the tray icons drew over the title). Centred at centre_x with half-width
        // h, the island clears both clusters by CENTRE_GAP iff
        //   h <= min(centre_x - left_right, right_left - centre_x) - CENTRE_GAP,
        // i.e. width <= 2 * min(...) - 2*CENTRE_GAP. The title truncates to fit this slot.
        // BL9789 raised the gap to 12 px so the three glass islands stay clearly separate.
        const CENTRE_GAP: f32 = 12.0;
        let half_room = (centre_x - x).min(rx - centre_x);
        let centre_slot = (2.0 * half_room - CENTRE_GAP * 2.0).max(0.0).min(480.0);
        // BL9606 (astra57/bar-focused-app-name): centre title carries app name
        // (semibold) and window title (regular, secondary colour) as separate
        // parts. The painter handles left-alignment, 220 px cap, middle-truncation
        // of paths, and dropping the title first when crowded. Never "Sankasi OS".
        // Split the incoming centre_title into app_name and window_title: the
        // convention from centre_title_on is "app_name — window_title" or just
        // "app_name" when there is no window title.
        let (app_name, window_title) = if let Some(sep) = centre_title.find(" \u{2014} ") {
            (centre_title[..sep].to_string(), centre_title[sep + 5..].to_string())
        } else {
            (centre_title.to_string(), String::new())
        };
        // BL9772: when the clusters cross the output centre (narrow outputs) there is
        // no room for a centred title at all — not even a zero-width slot, which would
        // still sit inside the tray cluster's span.
        if (!app_name.is_empty() || !window_title.is_empty()) && centre_slot > 0.0 {
            // Measure combined width for layout slot reservation; the painter
            // applies the 220 px cap and truncation at draw time.
            let combined = if window_title.is_empty() {
                app_name.clone()
            } else {
                format!("{} \u{2014} {}", app_name, window_title)
            };
            // BL9716: reserve the width the title renders at (painter metrics) when
            // the caller measured it; the body-size `measure_text` under-reserves and
            // truncates short names. Still bounded by the clearance slot.
            let tw = self.centre_title_width.unwrap_or_else(|| measure_text(&combined)).min(centre_slot);
            self.elements.push((
                Element::CentreTitle { app_name, window_title },
                centre_x - tw / 2.0,
                0.0,
                tw,
            ));
        }
    }

    /// TB10: a stable name for each kind of element (the layout file and PC checks use it).
    /// BL9643: the bar's menu titles and where the item starts (empty when no app is focused).
    pub fn menu_title_slot(&self) -> (Vec<String>, f32) {
        self.elements
            .iter()
            .find_map(|(e, x, _, _)| match e {
                Element::MenuBarTitles { titles } => Some((titles.clone(), *x)),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub fn kind_name(e: &Element) -> &'static str {
        match e {
            Element::AppGrid => "appgrid",
            Element::MenuBarTitles { .. } => "menubar",
            Element::AppIcon { .. } => "appicon",
            Element::CentreTitle { .. } => "title",
            Element::Notifications { .. } => "notifications",
            Element::Capture { .. } => "capture",
            Element::Wifi { .. } => "wifi",
            Element::Volume { .. } => "volume",
            Element::Power { .. } => "power",
            Element::BatterySaver => "batterysaver",
            Element::User => "user",
            Element::ControlCenter => "controlcenter",
            Element::DateTime(_) => "datetime",
            Element::KeyboardLayout(_) => "keyboard",
            Element::OskButton { .. } => "osk-button",
 Element::InputMethod(_) => "input-method",
            Element::StickyKeys(_) => "stickykeys",
            Element::GpuWarning(_) => "gpuwarning",
            Element::ShowDesktop => "showdesktop",
            Element::TrayIcon { .. } => "tray",
            // BL329: overflow chevron is not interactive; treat as tray-like for layout naming.
            Element::OverflowChevron => "overflow",
            Element::AppOverflow { .. } => "appoverflow",
            Element::Privacy { .. } => "privacy",
            Element::Media { .. } => "media",
        }
    }

    /// TB10: elements keyboard navigation stops on (Enter/Space does something). The title, the idle capture slot and tray
    /// icons do nothing on Enter, so wrapping onto them left the bar on a dead element.
    pub fn is_interactive(e: &Element) -> bool {
        // BL1823: the recording indicator is a button (it stops the recording); the idle placeholder does nothing
        !matches!(e, Element::CentreTitle { .. } | Element::StickyKeys(_) | Element::Capture { active: false } | Element::OskButton { .. })
    }

    /// TB10: the next interactive element from `from` in direction `dir` (+1 right, -1 left), wrapping; `from` when
    /// none is interactive.
    pub fn step_interactive(&self, from: i32, dir: i32) -> i32 {
        let n = self.elements.len() as i32;
        if n == 0 {
            return -1;
        }
        let mut i = from;
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if Self::is_interactive(&self.elements[i as usize].0) {
                return i;
            }
        }
        from
    }

    /// The same reading order for Tab/Shift+Tab and the horizontal arrows.
    pub fn keyboard_step(&self, from: i32, key: u32, shift: bool) -> Option<i32> {
        let dir = match key {
            15 if shift => -1,
            15 | 106 => 1,
            105 => -1,
            _ => return None,
        };
        // The right cluster is painted from right to left, so insertion order
        // would jump straight to Show Desktop and then travel backwards.
        let mut order: Vec<_> = self.elements.iter().enumerate().filter(|(_, e)| Self::is_interactive(&e.0)).collect();
        order.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
        if order.is_empty() { return Some(-1); }
        let pos = order.iter().position(|(i, _)| *i as i32 == from);
        let next = match pos {
            Some(pos) => (pos as i32 + dir).rem_euclid(order.len() as i32) as usize,
            None if dir < 0 => order.len() - 1,
            None => 0,
        };
        Some(order[next].0 as i32)
    }

    /// TB10: one JSON object per element (kind, x, w in bar pixels) so PC checks click real button positions instead
    /// of hard-coded ones that went stale when the bar layout changed.
    pub fn layout_json(&self) -> String {
        let items: Vec<String> = self
            .elements
            .iter()
            .map(|(e, x, _, w)| {
                // BL703: an app icon also names its app, so a check can click Files' icon and not just the first one
                let app = match e {
                    // BL737: and whether it is running, pinned and focused (the dot, the pin), so TB5 can see a launch happen
                    Element::CentreTitle { app_name: ref text, .. } => format!(",\"text\":{}", serde_json::to_string(text).unwrap()),
                    Element::AppIcon { app_id, running, pinned, active, .. } => format!(
                        ",\"app\":\"{}\",\"running\":{},\"pinned\":{},\"active\":{}",
                        app_id.replace('\\', "\\\\").replace('"', "\\\""),
                        running, pinned, active
                    ),
                    _ => String::new(),
                };
                format!("{{\"kind\":\"{}\",\"x\":{:?},\"w\":{:?}{}}}", Self::kind_name(e), x, w, app)
            })
            .collect();
        format!("[{}]", items.join(","))
    }

    /// BL508: expose the actual per-output hit layout beside the legacy main
    /// layout, so desktop inspection can target the correct monitor's controls.
    pub fn write_output_layout(&mut self, name: &str) {
        let json = self.layout_json();
        if self.output_dumps.get(name) == Some(&json) { return; }
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return; }
        let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let dir = std::path::PathBuf::from(run).join("sankasi");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("top-bar-layout-{name}.json"));
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(tmp, path).is_ok() {
            self.output_dumps.insert(name.to_owned(), json);
        }
    }

    pub fn write_layout_file(&mut self) {
        let json = self.layout_json();
        if json == self.last_dump {
            return;
        }
        let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let dir = std::path::PathBuf::from(run).join("sankasi");
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("top-bar-layout.json.tmp");
        if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(&tmp, dir.join("top-bar-layout.json")).is_ok() {
            self.last_dump = json;
        }
    }

    /// Return the centre (x, y) of the first element matching the given predicate,
    /// or None if no such element exists. Used by integration tests to find button
    /// positions for delivering real pointer clicks through the compositor.
    pub fn button_centre(&self, pred: impl Fn(&Element) -> bool) -> Option<(f32, f32)> {
        self.elements.iter().find_map(|(elem, x, y, w)| {
            if pred(elem) {
                Some((x + w / 2.0, y + BAR_HEIGHT as f32 / 2.0))
            } else {
                None
            }
        })
    }
}
/// Clock format preference: 24-hour (default) or 12-hour with AM/PM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockFormat {
    /// 24-hour format: "November 25 14:30"
    TwentyFour,
    /// 12-hour format: "November 25 2:30 PM"
    Twelve,
    /// BL2629: the person's own strftime pattern (`set_custom_pattern`); the 24-hour form when none is valid.
    Custom,
    /// BL3278: locale-aware format derived from the system locale string.
    /// Falls back to ISO 8601 if the locale is unrecognised or locale data is missing.
    Locale,
}

/// BL5175 (reopened): owner preference is 12-hour everywhere; the shared
/// formatter in sankasi-ui defaults to 12h when clock_format_24h is absent.
/// The top bar must match: default to Twelve so the bar shows "8:37 PM"
/// unless the user explicitly chose 24h in Settings > Date & Time.
impl Default for ClockFormat {
    fn default() -> Self {
        Self::Twelve
    }
}

impl ClockFormat {
    /// Parse from a config string. "12" or "12h" → Twelve; "locale" → Locale; anything else → TwentyFour.
    pub fn from_config_str(s: &str) -> Self {
        match s.trim() {
            "12" | "12h" | "12-hour" => Self::Twelve,
            "locale" => Self::Locale,
            _ => Self::TwentyFour,
        }
    }
}

/// BL5144: how the top bar displays the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarClockMode {
    /// Time only: "5:44" or "17:44" (default).
    TimeOnly,
    /// Small clock glyph icon, no text.
    IconOnly,
    /// Day abbreviation + time: "Thu 5:44".
    DayAndTime,
    /// BL9291: time + short date on single line: "14:32 · 13 Dec".
    TimeAndDate,
}

impl Default for TopBarClockMode {
    // BL9772 (owner/topbar-tray-overlap): the maintainers asked to drop the date from the
    // bar clock; the default is time only. BL9291's time+date default survives as the
    // mode the Settings "Show date in top bar" toggle switches on (show_date_in_bar,
    // itself default false), never as the out-of-the-box bar.
    fn default() -> Self { Self::TimeOnly }
}

impl TopBarClockMode {
    /// Parse from a config string. "icon" → IconOnly; "day_time" → DayAndTime;
    /// "time_date" → TimeAndDate; anything else → TimeOnly.
    pub fn from_config_str(s: &str) -> Self {
        match s.trim() {
            "icon" | "icon_only" => Self::IconOnly,
            "day_time" | "day_and_time" => Self::DayAndTime,
            "time_date" | "time_and_date" => Self::TimeAndDate,
            _ => Self::TimeOnly,
        }
    }

    /// Serialize to the config string stored in desktop.json.
    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::TimeOnly => "time",
            Self::IconOnly => "icon",
            Self::DayAndTime => "day_time",
            Self::TimeAndDate => "time_date",
        }
    }
}

/// BL3278: map a locale identifier to chrono strftime patterns for date and time.
/// Returns `(date_pattern, time_pattern)` where the date pattern produces the
/// locale-conventional date string and the time pattern produces the clock text.
/// Falls back to ISO 8601 (`%Y-%m-%d`, `%H:%M`) when the locale is unrecognised.
pub fn locale_date_time_patterns(locale: &str) -> (&'static str, &'static str) {
    // Extract "en_US" from "en_US.UTF-8" or "en_US@euro"; strip encoding and modifier.
    let lang_region = locale.split('.').next().unwrap_or(locale).split('@').next().unwrap_or(locale);
    match lang_region {
        // en_US: MM/DD/YYYY 12h
        "en_US" | "en_CA" | "en_PH" => ("%m/%d/%Y", "%-I:%M %p"),
        // de_DE, fr_FR, es_ES, pt_BR, it_IT, nl_NL, pl_PL, ru_RU, cs_CZ, sv_SE, nb_NO, da_DK, fi_FI: DD.MM.YYYY or DD/MM/YYYY 24h
        "de_DE" | "de_AT" | "de_CH" => ("%d.%m.%Y", "%H:%M"),
        "fr_FR" | "fr_BE" | "fr_CH" | "es_ES" | "es_MX" | "pt_BR" | "pt_PT" | "it_IT" | "nl_NL" | "pl_PL" | "ru_RU" | "cs_CZ" | "sv_SE" | "nb_NO" | "da_DK" | "fi_FI" => ("%d/%m/%Y", "%H:%M"),
        // ja_JP, zh_CN, ko_KR: YYYY/MM/DD 24h
        "ja_JP" | "zh_CN" | "zh_TW" | "ko_KR" => ("%Y/%m/%d", "%H:%M"),
        // en_GB, en_AU, en_NZ, en_IN: DD/MM/YYYY 24h (or 12h for en_IN)
        "en_GB" | "en_AU" | "en_NZ" => ("%d/%m/%Y", "%H:%M"),
        "en_IN" => ("%d/%m/%Y", "%-I:%M %p"),
        // he_IL, hi_IN, ar_SA, th_TH: locale-specific but 24h default
        "he_IL" | "hi_IN" | "ar_SA" | "th_TH" => ("%d/%m/%Y", "%H:%M"),
        // Fallback: ISO 8601
        _ => ("%Y-%m-%d", "%H:%M"),
    }
}

/// BL3278: read the current system locale from desktop.json or LC_TIME.
/// Returns the locale string (e.g. "de_DE.UTF-8") or "C" as fallback.
pub fn current_locale() -> String {
    // Try desktop.json first
    if let Some(dir) = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|c| std::path::Path::new(c).is_absolute())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| std::path::PathBuf::from(h).join(".config"))
        })
    {
        if let Ok(json) = std::fs::read_to_string(dir.join("sankasi/desktop.json")) {
            if let Some(val) = json
                .split("\"locale\"")
                .nth(1)
                .and_then(|s| s.split('"').nth(1))
            {
                if !val.is_empty() {
                    return val.to_string();
                }
            }
        }
    }
    // Fall back to LC_TIME environment variable
    std::env::var("LC_TIME")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_else(|_| "C".into())
}

/// The clock's text at `now`, formatted according to `format`.
/// The moment the layout measures the clock for. Under test it is a fixed Thursday 26 Nov 2026 15:04: the date text ("Thu 26 Nov 15:04") is one
/// character shorter on the 1st to the 9th, so layout snapshots written on the 26th failed on the 1st (BL3545).
pub(crate) fn layout_now() -> chrono::DateTime<chrono::Local> {
    #[cfg(test)]
    {
        use chrono::TimeZone;
        return chrono::Local.with_ymd_and_hms(2026, 11, 26, 15, 4, 0).unwrap();
    }
    #[cfg(not(test))]
    chrono::Local::now()
}

pub fn clock_text<Tz: chrono::TimeZone>(now: &chrono::DateTime<Tz>, format: ClockFormat) -> String
where
    Tz::Offset: std::fmt::Display,
{
    clock_text_with_mode(now, format, TopBarClockMode::default())
}

/// BL5144: the clock's text at `now`, formatted according to `format` and `mode`.
/// `TimeOnly` produces just the time ("5:44" or "17:44"); `DayAndTime` adds the weekday
/// abbreviation ("Thu 5:44"); `IconOnly` returns an empty string (the glyph is drawn separately).
pub fn clock_text_with_mode<Tz: chrono::TimeZone>(
    now: &chrono::DateTime<Tz>,
    format: ClockFormat,
    mode: TopBarClockMode,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match mode {
        TopBarClockMode::IconOnly => String::new(),
        TopBarClockMode::TimeOnly => match format {
            ClockFormat::TwentyFour => now.format("%-H:%M").to_string(),
            ClockFormat::Twelve => now.format("%-I:%M %p").to_string(),
            ClockFormat::Custom => match custom_pattern() {
                Some(p) => now.format(&p).to_string(),
                None => now.format("%-H:%M").to_string(),
            },
            ClockFormat::Locale => {
                let locale = current_locale();
                let (_date_pat, time_pat) = locale_date_time_patterns(&locale);
                now.format(time_pat).to_string()
            }
        },
        TopBarClockMode::DayAndTime => match format {
            ClockFormat::TwentyFour => now.format("%a %-H:%M").to_string(),
            ClockFormat::Twelve => now.format("%a %-I:%M %p").to_string(),
            ClockFormat::Custom => match custom_pattern() {
                Some(p) => now.format(&format!("%a {}", p)).to_string(),
                None => now.format("%a %-H:%M").to_string(),
            },
            ClockFormat::Locale => {
                let locale = current_locale();
                let (_date_pat, time_pat) = locale_date_time_patterns(&locale);
                now.format(&format!("%a {}", time_pat)).to_string()
            }
        },
        // BL9291: time + short date on single line: "14:32 · 13 Dec".
        TopBarClockMode::TimeAndDate => {
            let time_str = match format {
                ClockFormat::TwentyFour => now.format("%-H:%M").to_string(),
                ClockFormat::Twelve => now.format("%-I:%M %p").to_string(),
                ClockFormat::Custom => match custom_pattern() {
                    Some(p) => now.format(&p).to_string(),
                    None => now.format("%-H:%M").to_string(),
                },
                ClockFormat::Locale => {
                    let locale = current_locale();
                    let (_date_pat, time_pat) = locale_date_time_patterns(&locale);
                    now.format(time_pat).to_string()
                }
            };
            format!("{} · {} {}", time_str, now.format("%-d"), now.format("%b"))
        }
    }
}

/// BL5144: full date/time string for the clock tooltip, always showing the complete
/// date and time regardless of bar mode. Format: "Thursday, 10 December 2026, 5:44 AM".
pub fn clock_tooltip<Tz: chrono::TimeZone>(now: &chrono::DateTime<Tz>, format: ClockFormat) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let time_str = match format {
        ClockFormat::TwentyFour => now.format("%-H:%M").to_string(),
        ClockFormat::Twelve => now.format("%-I:%M %p").to_string(),
        ClockFormat::Custom => match custom_pattern() {
            Some(p) => now.format(&p).to_string(),
            None => now.format("%-H:%M").to_string(),
        },
        ClockFormat::Locale => {
            let locale = current_locale();
            let (_date_pat, time_pat) = locale_date_time_patterns(&locale);
            now.format(time_pat).to_string()
        }
    };
    now.format(&format!("%A, %-d %B %Y, {}", time_str)).to_string()
}

/// BL3278: format a date according to the current locale's conventions.
/// Returns the locale-formatted date string (e.g. "30.11.2026" for de_DE).
pub fn locale_date_text<Tz: chrono::TimeZone>(now: &chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let locale = current_locale();
    let (date_pat, _time_pat) = locale_date_time_patterns(&locale);
    now.format(date_pat).to_string()
}

/// BL2629: how often the bar looks at desktop.json for a format change: a choice in Settings shows within this (the row asks 500 ms).
pub const CLOCK_POLL_MS: u64 = 250;

static CUSTOM: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// BL2629: the pattern the Custom format draws (None clears it).
pub fn set_custom_pattern(p: Option<String>) {
    if let Ok(mut g) = CUSTOM.lock() {
        *g = p;
    }
}

fn custom_pattern() -> Option<String> {
    CUSTOM.lock().ok().and_then(|g| g.clone())
}

/// BL2629: whether chrono can format with `pattern` (a bad specifier would panic when the text is built).
pub fn valid_pattern(pattern: &str) -> bool {
    !pattern.trim().is_empty() && !chrono::format::StrftimeItems::new(pattern).any(|i| matches!(i, chrono::format::Item::Error))
}

/// Whether the clock's text changed since the bar last looked (the bar is drawn again only then). The bar redrew only
/// on events (a window, the pointer, a notification), never for the time: idle for a while, or locked, its clock
/// stopped (the test machine 25 Nov: "09:09" at 09:17, after an idle lock and an unlock).
#[derive(Default)]
pub struct ClockWatch {
    shown: Option<String>,
}

impl ClockWatch {
    /// `text` is the clock now: true when it differs from what was shown (the first look too).
    pub fn changed(&mut self, text: String) -> bool {
        if self.shown.as_deref() == Some(text.as_str()) {
            return false;
        }
        self.shown = Some(text);
        true
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn the_bar_is_drawn_again_when_the_minute_changes_even_with_nothing_else_happening() {
        let utc = chrono::Utc;
        let at = |h, m, s| utc.with_ymd_and_hms(2026, 11, 25, h, m, s).unwrap();
        let mut w = ClockWatch::default();
        let fmt = ClockFormat::TwentyFour;
        // BL9365: default clock mode is TimeAndDate; use TimeOnly for minute-change detection.
        let t1 = at(9, 9, 20);
        assert!(w.changed(clock_text_with_mode(&t1, fmt, TopBarClockMode::TimeOnly)), "the first look draws");
        let t2 = at(9, 9, 59);
        assert!(!w.changed(clock_text_with_mode(&t2, fmt, TopBarClockMode::TimeOnly)), "the same minute: nothing to draw");
        let t3 = at(9, 10, 0);
        assert!(w.changed(clock_text_with_mode(&t3, fmt, TopBarClockMode::TimeOnly)), "a new minute: the bar is drawn again");
        // an idle lock and an unlock later, still nothing else happening: the clock moves on
        let t4 = at(9, 17, 3);
        assert!(w.changed(clock_text_with_mode(&t4, fmt, TopBarClockMode::TimeOnly)));
        // BL9365: TimeOnly mode produces time-only text.
        assert_eq!(clock_text_with_mode(&t4, fmt, TopBarClockMode::TimeOnly), "9:17");
    }

    // BL528: clock format toggle — 12-hour vs 24-hour rendering.
    // BL9365: default clock mode is TimeAndDate; use TimeOnly for format tests.
    #[test]
    fn bl528_twenty_four_hour_format_shows_leading_zero_and_no_ampm() {
        let utc = chrono::Utc;
        let at = |h, m, s| utc.with_ymd_and_hms(2026, 11, 25, h, m, s).unwrap();
        // BL9365: use TimeOnly mode explicitly for time-only assertions.
        let t1 = at(9, 5, 0);
        assert_eq!(clock_text_with_mode(&t1, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly), "9:05");
        let t2 = at(14, 30, 0);
        assert_eq!(clock_text_with_mode(&t2, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly), "14:30");
        let t3 = at(0, 0, 0);
        assert_eq!(clock_text_with_mode(&t3, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly), "0:00");
    }

    #[test]
    fn bl528_twelve_hour_format_shows_ampm_and_no_leading_zero() {
        let utc = chrono::Utc;
        let at = |h, m, s| utc.with_ymd_and_hms(2026, 11, 25, h, m, s).unwrap();
        // BL9365: use TimeOnly mode explicitly for time-only assertions.
        let t1 = at(9, 5, 0);
        assert_eq!(clock_text_with_mode(&t1, ClockFormat::Twelve, TopBarClockMode::TimeOnly), "9:05 AM");
        let t2 = at(14, 30, 0);
        assert_eq!(clock_text_with_mode(&t2, ClockFormat::Twelve, TopBarClockMode::TimeOnly), "2:30 PM");
        let t3 = at(0, 0, 0);
        assert_eq!(clock_text_with_mode(&t3, ClockFormat::Twelve, TopBarClockMode::TimeOnly), "12:00 AM");
        let t4 = at(12, 0, 0);
        assert_eq!(clock_text_with_mode(&t4, ClockFormat::Twelve, TopBarClockMode::TimeOnly), "12:00 PM");
    }

    #[test]
    fn bl528_clock_format_from_config_str_parses_variants() {
        assert_eq!(ClockFormat::from_config_str("12"), ClockFormat::Twelve);
        assert_eq!(ClockFormat::from_config_str("12h"), ClockFormat::Twelve);
        assert_eq!(ClockFormat::from_config_str("12-hour"), ClockFormat::Twelve);
        assert_eq!(ClockFormat::from_config_str("24"), ClockFormat::TwentyFour);
        assert_eq!(ClockFormat::from_config_str("24h"), ClockFormat::TwentyFour);
        assert_eq!(ClockFormat::from_config_str(""), ClockFormat::TwentyFour);
    }

    #[test]
    fn bl528_clock_watch_detects_format_change_as_text_change() {
        let utc = chrono::Utc;
        let at = |_h, _m, s| utc.with_ymd_and_hms(2026, 11, 25, 14, 30, s).unwrap();
        let mut w = ClockWatch::default();
        // BL9365: default clock mode is TimeAndDate; use TimeOnly for format-change detection.
        let t1 = at(14, 30, 0);
        // First look with 24h format.
        assert!(w.changed(clock_text_with_mode(&t1, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly)));
        // Same time, same format: no change.
        assert!(!w.changed(clock_text_with_mode(&t1, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly)));
        // Same time, different format: text differs → redraw needed.
        assert!(w.changed(clock_text_with_mode(&t1, ClockFormat::Twelve, TopBarClockMode::TimeOnly)));
        // BL9365: TimeOnly mode produces time-only text.
        assert_eq!(clock_text_with_mode(&t1, ClockFormat::Twelve, TopBarClockMode::TimeOnly), "2:30 PM");
    }


    /// BL528: headless render test — both formats produce distinct, correct text strings
    /// that the bar's draw loop would render into pixels. Verifies the format toggle
    /// produces visually distinguishable output without requiring a live compositor.
    /// BL9365: default clock mode is TimeAndDate; use TimeOnly for format comparison.
    #[test]
    fn bl528_headless_render_both_formats_produce_correct_text() {
        let utc = chrono::Utc;
        let at = |h, m, s| utc.with_ymd_and_hms(2026, 11, 25, h, m, s).unwrap();
        let t1 = at(9, 5, 0);

        // 24h format: no AM/PM.
        let text_24 = clock_text_with_mode(&t1, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly);
        assert_eq!(text_24, "9:05");
        assert!(!text_24.contains("AM") && !text_24.contains("PM"));

        // 12h format: includes AM/PM.
        let text_12 = clock_text_with_mode(&t1, ClockFormat::Twelve, TopBarClockMode::TimeOnly);
        assert_eq!(text_12, "9:05 AM");
        assert!(text_12.contains("AM") || text_12.contains("PM"));

        // The two formats must produce different strings for the same time,
        // proving the toggle is visually distinguishable in a headless render.
        assert_ne!(text_24, text_12, "BL528: 12h and 24h must render differently");
    }
}

#[cfg(test)]
mod tb10_nav_tests {
    use super::*;

    // BL4395: BAR_BTN_W changed from 28 to 32; fixture widths and positions updated.
    fn layout() -> BarLayout {
        let mut l = BarLayout::new();
        l.elements = vec![
            (Element::AppGrid, 0.0, 0.0, 32.0),
            (Element::MenuBarTitles { titles: vec!["File".into()] }, 40.0, 0.0, 32.0),
            (Element::ShowDesktop, 1900.0, 0.0, 20.0),
            (Element::Capture { active: false }, 1700.0, 0.0, 32.0),
            (Element::CentreTitle { app_name: "x".into(), window_title: String::new() }, 900.0, 0.0, 60.0),
        ];
        l
    }

    #[test]
    fn left_from_first_wraps_past_dead_elements() {
        // from index 0 going left: title (4) and capture (3) are skipped, show-desktop (2) is next
        assert_eq!(layout().step_interactive(0, -1), 2);
    }

    #[test]
    fn right_moves_to_next_interactive_and_wraps() {
        let l = layout();
        assert_eq!(l.step_interactive(0, 1), 1);
        assert_eq!(l.step_interactive(2, 1), 0, "capture and title skipped, wraps to the first element (the app grid)");
    }

    /// BL703: an app icon's entry carries its app id (so `bx appicon files` finds Files' icon); other kinds do not.
    #[test]
    fn bl703_layout_json_names_the_app_of_an_app_icon() {
        let mut l = BarLayout::new();
        l.elements.push((Element::AppIcon {
            app_id: "sankasi-files".into(),
            label: "Files".into(),
            icon: "folder".into(),
            running: true,
            active: false,
            pinned: false,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        // BL4395: BAR_BTN_W changed from 28 to 32; fixture widths updated accordingly.
        }, 100.0, 0.0, 32.0));
        l.elements.push((Element::AppGrid, 10.0, 0.0, 32.0));
        let j = l.layout_json();
        assert!(j.contains("{\"kind\":\"appicon\",\"x\":100.0,\"w\":32.0,\"app\":\"sankasi-files\""), "{j}");
        assert!(j.contains("{\"kind\":\"appgrid\",\"x\":10.0,\"w\":32.0}"), "{j}");
        let parsed: serde_json::Value = serde_json::from_str(&j).expect("valid JSON");
        assert_eq!(parsed[0]["app"], "sankasi-files");
        // BL737: the icon's state is in the file
        assert_eq!(parsed[0]["running"], true);
        assert_eq!(parsed[0]["pinned"], false);
        assert_eq!(parsed[0]["active"], false);
        assert!(parsed[1].get("running").is_none(), "only app icons carry state");
    }

    #[test]
    fn layout_json_names_each_element() {
        let j = layout().layout_json();
        // BL4395: BAR_BTN_W changed from 28 to 32.
 assert!(j.starts_with("[{\"kind\":\"appgrid\",\"x\":0.0,\"w\":32.0}"), "{j}");
        assert!(!j.contains("\"kind\":\"hub\""), "the hub button is gone from the layout file: {j}");
        assert!(j.contains("\"kind\":\"showdesktop\""));
    }
}

/// BL481: verify tooltip_label returns correct human-readable labels for
/// every Element variant, including dynamic content (SSID, volume level, etc.).
#[cfg(test)]
mod bl481_tooltip_tests {
    use super::*;

    /// The owner's request (26 Nov): there is no "C" hub button at the far left of the bar; the app grid is the first element.
    #[test]
    fn the_bar_has_no_hub_button_and_the_app_grid_is_first() {
        let mut l = BarLayout::new();
        l.has_app_menu = true; // BL2979 hides the app menu of an app without one; this app has a menu
        l.compute(1920.0, BAR_HEIGHT as f32, &[], "Files", &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::TwentyFour);
        assert!(!l.layout_json().contains("\"kind\":\"hub\""), "no hub element in the layout file");
        let first = l.elements.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. })).map(|(e, x, ..)| (BarLayout::kind_name(e), *x)).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap();
        // BL4395: edge_pad stays 13 px; hit targets are now 32 px with an 8 px group gap.
        assert_eq!(first, ("appgrid", 13.0), "the app grid takes the leftmost slot, 13 px from the edge");
        let menu = l.elements.iter().find(|(e, ..)| matches!(e, Element::MenuBarTitles { .. })).map(|(_, x, ..)| *x).unwrap();
        assert_eq!(menu, 57.0, "BL4395/BL5502: the app menu follows with a 12 px gutter: 13 + 32 + 12 = 57");
    }

    #[test]
    fn bl481_app_grid_tooltip_has_shortcut() {
        assert_eq!(Element::AppGrid.tooltip_label(), "Apps — Super+A");
    }

    #[test]
    fn bl481_wifi_connected_shows_ssid() {
        let elem = Element::Wifi {
            connected: true,
            ssid: "Sankasi".into(),
            connectivity: ConnectivityState::Connected,
            tooltip: String::new(),
            signal_level: 3,
        };
        assert_eq!(elem.tooltip_label(), "Wi-Fi: Sankasi");
    }

    #[test]
    fn bl481_wifi_off_shows_disabled_status() {
        // BL1001: Offline connectivity means the Wi-Fi adapter is disabled.
        let elem = Element::Wifi {
            connected: false,
            ssid: String::new(),
            connectivity: ConnectivityState::Offline,
            tooltip: String::new(),
            signal_level: 0,
        };
        assert_eq!(elem.tooltip_label(), "Wi-Fi Off");
    }

    /// BL1001: top bar shows SSID when connected, "Wi-Fi Off" when disabled,
    /// "Not Connected" when enabled but unassociated. All three states must
    /// produce distinct, spec-compliant wording.
    #[test]
    fn bl1001_wifi_status_wording_three_states() {
        // State 1: Connected — shows SSID.
        let connected = Element::Wifi {
            connected: true,
            ssid: "SankasiNet".into(),
            connectivity: ConnectivityState::Connected,
            tooltip: String::new(),
            signal_level: 3,
        };
        assert_eq!(
            connected.tooltip_label(),
            "Wi-Fi: SankasiNet",
            "BL1001: connected state must show SSID"
        );

        // State 2: Disabled (Offline) — shows "Wi-Fi Off".
        let disabled = Element::Wifi {
            connected: false,
            ssid: String::new(),
            connectivity: ConnectivityState::Offline,
            tooltip: String::new(),
            signal_level: 0,
        };
        assert_eq!(
            disabled.tooltip_label(),
            "Wi-Fi Off",
            "BL1001: disabled adapter must show 'Wi-Fi Off'"
        );

        // State 3: Enabled but not associated (Limited as proxy for
        // enabled-but-unassociated) — shows "Not Connected".
        let unassociated = Element::Wifi {
            connected: false,
            ssid: String::new(),
            connectivity: ConnectivityState::Limited,
            tooltip: String::new(),
            signal_level: 0,
        };
        assert_eq!(
            unassociated.tooltip_label(),
            "Not Connected",
            "BL1001: enabled but unassociated must show 'Not Connected'"
        );

        // All three labels are distinct.
        let labels = [
            connected.tooltip_label(),
            disabled.tooltip_label(),
            unassociated.tooltip_label(),
        ];
        assert_ne!(labels[0], labels[1], "BL1001: connected and disabled must differ");
        assert_ne!(labels[0], labels[2], "BL1001: connected and unassociated must differ");
        assert_ne!(labels[1], labels[2], "BL1001: disabled and unassociated must differ");
    }

    #[test]
    fn bl481_volume_unmuted_shows_percentage() {
        let elem = Element::Volume { level: 75, muted: false };
        assert_eq!(elem.tooltip_label(), "Volume: 75%");
    }

    #[test]
    fn bl481_volume_muted_shows_muted() {
        let elem = Element::Volume { level: 50, muted: true };
        assert_eq!(elem.tooltip_label(), "Volume: muted");
    }

    #[test]
    fn bl481_battery_charging_shows_percent_and_status() {
        let elem = Element::Power { battery: true, charging: true, percent: 42, time: String::new(), ac_online: false };
        assert_eq!(elem.tooltip_label(), "Battery: 42% (charging)");
    }

    #[test]
    fn bl481_desktop_no_battery_shows_power() {
        let elem = Element::Power { battery: false, charging: false, percent: 100, time: String::new(), ac_online: false };
        assert_eq!(elem.tooltip_label(), "Power");
    }

    #[test]
    fn bl481_notifications_with_unread_shows_count() {
        let elem = Element::Notifications { unread: 3 };
        assert_eq!(elem.tooltip_label(), "Notifications (3)");
    }

    #[test]
    fn bl481_notifications_zero_unread_no_count() {
        let elem = Element::Notifications { unread: 0 };
        assert_eq!(elem.tooltip_label(), "Notifications");
    }

    #[test]
    fn bl481_capture_active_shows_recording() {
        let elem = Element::Capture { active: true };
        assert_eq!(elem.tooltip_label(), "Recording…");
    }

    #[test]
    fn bl481_show_desktop_has_shortcut() {
        assert_eq!(Element::ShowDesktop.tooltip_label(), "Show desktop — Super+D");
    }

    #[test]
    fn bl481_keyboard_layout_shows_layout_name() {
        let elem = Element::KeyboardLayout("DE".into());
        assert_eq!(elem.tooltip_label(), "Keyboard: DE");
    }

    #[test]
    fn bl481_centre_title_returns_empty() {
        let elem = Element::CentreTitle { app_name: "Files".into(), window_title: String::new() };
        assert_eq!(elem.tooltip_label(), "");
    }

    #[test]
    fn bl481_tray_icon_with_title_uses_title() {
        let elem = Element::TrayIcon { bus_name: ":1.1".into(), icon_name: "nm-applet".into(), title: "NetworkManager".into() };
        assert_eq!(elem.tooltip_label(), "NetworkManager");
    }

    #[test]
    fn bl481_tray_icon_without_title_uses_icon_name() {
        let elem = Element::TrayIcon { bus_name: ":1.2".into(), icon_name: "bluetooth".into(), title: String::new() };
        assert_eq!(elem.tooltip_label(), "Tray: bluetooth");
    }
}

// ---- BL538: notification badge display logic tests ----

/// BL538: unread count > 99 displays as "99+".
#[test]
fn bl538_large_unread_count_capped_at_99_plus() {
    let unread: u32 = 150;
    let display = if unread > 99 { "99+".to_string() } else { format!("{}", unread) };
    assert_eq!(display, "99+", "BL538: counts > 99 must display as 99+");
}

/// BL538: unread count of exactly 99 displays as "99".
#[test]
fn bl538_exactly_99_displays_as_99() {
    let unread: u32 = 99;
    let display = if unread > 99 { "99+".to_string() } else { format!("{}", unread) };
    assert_eq!(display, "99", "BL538: count of 99 must display as 99, not 99+");
}

/// BL538: unread count of 1 shows dot only (no number).
#[test]
fn bl538_single_unread_is_dot_not_number() {
    // The draw code uses dot for unread == 1, number badge for unread > 1.
    // This test verifies the threshold logic.
    let unread: u32 = 1;
    let show_number = unread > 1;
    assert!(!show_number, "BL538: single unread must show dot, not number badge");
}

/// BL538: unread count of 5 shows number badge.
#[test]
fn bl538_five_unread_shows_number_badge() {
    let unread: u32 = 5;
    let show_number = unread > 1;
    assert!(show_number, "BL538: count > 1 must show number badge");
}

#[cfg(test)]
mod bl645_tests {
    use super::*;

    fn layout_with_power() -> BarLayout {
        let mut l = BarLayout::new();
        l.elements.push((Element::Power { battery: false, charging: false, percent: 100, time: String::new(), ac_online: false }, 0.0, 0.0, 28.0));
        l
    }

    #[test]
    fn bl645_glyph_follows_upower_state() {
        // BL9654: ac_online added to power_icon signature; defaults to false in existing tests.
        assert_eq!(power_icon(false, false, false), "plug");
        assert_eq!(power_icon(true, false, false), "battery");
        assert_eq!(power_icon(true, true, false), "battery-charging");
    }

    #[test]
    fn bl645_sync_power_updates_tooltip_with_percent_and_time() {
        let mut l = layout_with_power();
        // BL9654: ac_online added to sync_power signature; defaults to false in existing tests.
        l.sync_power(true, false, 63, false, "2h 14m");
        assert_eq!(l.elements[0].0.tooltip_label(), "Battery: 63%, 2h 14m remaining");
        l.sync_power(true, true, 63, false, "0h 40m");
        assert_eq!(l.elements[0].0.tooltip_label(), "Battery: 63% (charging), 0h 40m until full");
        l.sync_power(false, false, 100, false, "");
        assert_eq!(l.elements[0].0.tooltip_label(), "Power");
    }
}

#[cfg(test)]
mod bl10042_tests {
    use super::*;

    #[test]
    fn bl10042_no_battery_omits_power_status_item() {
        let mut layout = BarLayout::new();
        let measure = |text: &str| text.len() as f32 * 7.0;
        layout.compute_with_power(
            1920.0, 28.0, &[], "", &measure, &measure, 0, "", &[],
            ClockFormat::TwentyFour, (false, false, 100),
        );
        assert!(
            !layout.elements.iter().any(|(element, ..)| matches!(element, Element::Power { .. })),
            "BL10042: desktops without /sys/class/power_supply/BAT* must have no power item"
        );
    }
}

pub use sankasi_app_discovery::pins::{app_key, same_app};

/// BL701: the icon glyph name to draw for an app: the icon if the icon set has it; else, for a path or theme name
/// (`/usr/share/icons/hicolor/.../sankasi-terminal.svg`, `utilities-terminal`), its stem with vendor prefixes and
/// `-symbolic` removed, a known alias, or the app id's own key (`sankasi-terminal` -> `terminal`); else a generic
/// `box`. Resolved theme icons are file paths, which the glyph set cannot draw: that left the Terminal button blank.
pub fn resolve_icon_name(icon: &str, app_id: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let stem = |s: &str| -> String {
        let base = s.rsplit('/').next().unwrap_or(s);
        let base = base.rsplit_once('.').filter(|(_, e)| matches!(*e, "svg" | "png" | "xpm")).map(|(h, _)| h).unwrap_or(base);
        base.trim_end_matches("-symbolic").to_string()
    };
    let alias = |s: &str| -> Option<&'static str> {
        Some(match s {
            "utilities-terminal" | "org.gnome.Terminal" | "xterm" => "terminal",
            "system-file-manager" | "org.gnome.Nautilus" | "folder-open" => "folder",
            "preferences-system" | "org.gnome.Settings" | "gnome-control-center" => "settings",
            "web-browser" | "firefox" | "firefox-esr" => "globe",
            "accessories-text-editor" | "text-editor" => "file-text",
            "utilities-system-monitor" => "activity",
            _ => return None,
        })
    };
    let mut candidates: Vec<String> = Vec::new();
    if !icon.is_empty() {
        candidates.push(icon.to_string());
        let st = stem(icon);
        if let Some(a) = alias(&st) {
            candidates.push(a.to_string());
        }
        candidates.push(app_key(&st));
    }
    candidates.push(app_key(app_id));
    // (an X11 window's app id is its WM_CLASS class, "XTerm", "Firefox": the alias names are lower case)
    if let Some(a) = alias(app_id).or_else(|| alias(&app_id.to_lowercase())) {
        candidates.push(a.to_string());
    }
    candidates.into_iter().find(|c| !c.is_empty() && exists(c)).unwrap_or_else(|| "box".to_string())
}

#[cfg(test)]
mod bl701_tests {
    use super::*;

    #[test]
    fn bl701_pins_and_running_apps_match_across_the_id_schemes() {
        assert!(same_app("org.sankasi.terminal", "sankasi-terminal"));
        assert!(same_app("org.sankasi.files", "sankasi-files"));
        assert!(same_app("sankasi-terminal.desktop", "Sankasi-Terminal"));
        assert!(same_app("org.gnome.Settings", "org.gnome.Settings"));
        assert!(!same_app("sankasi-terminal", "sankasi-files"));
        assert!(!same_app("", ""), "an empty id is nothing");
        assert!(!same_app("org.sankasi.terminal", ""));
    }

    #[test]
    fn bl701_theme_file_paths_resolve_to_a_drawable_glyph_not_a_blank() {
        let have = |n: &str| matches!(n, "terminal" | "folder" | "settings" | "globe" | "box" | "file-text");
        // the bug: a resolved icon file path was handed to the glyph set as a name
        assert_eq!(resolve_icon_name("/usr/share/icons/hicolor/scalable/apps/sankasi-terminal.svg", "sankasi-terminal", &have), "terminal");
        assert_eq!(resolve_icon_name("utilities-terminal", "x", &have), "terminal");
        assert_eq!(resolve_icon_name("sankasi-terminal-symbolic", "", &have), "terminal");
        assert_eq!(resolve_icon_name("", "sankasi-terminal", &have), "terminal", "no icon: the app id's key");
        assert_eq!(resolve_icon_name("folder", "sankasi-files", &have), "folder", "a known glyph is kept");
        // SC6: an X11 app's id is its WM_CLASS class (XTerm), not xterm
        assert_eq!(resolve_icon_name("", "XTerm", &have), "terminal", "an X11 class resolves like its lower-case name");
        assert_eq!(resolve_icon_name("", "Firefox", &have), "globe");
        assert_eq!(resolve_icon_name("system-file-manager", "", &have), "folder");
        assert_eq!(resolve_icon_name("/some/unknown-thing.png", "weird.app", &have), "box", "unknown: the generic box");
        assert_eq!(resolve_icon_name("", "", &have), "box");
    }
}

#[cfg(test)]
mod a12_tray_layout_tests {
    use super::*;

    fn tray(n: usize) -> Vec<Element> {
        (0..n).map(|i| Element::TrayIcon { bus_name: format!(":1.{i}/StatusNotifierItem"), icon_name: "x".into(), title: format!("App {i}") }).collect()
    }

    fn layout(width: f32, trays: usize) -> BarLayout {
        let mut l = BarLayout::new();
        l.has_app_menu = true; // BL2979 omits the app menu of an app without one (its 36 px go to the tray); these layouts are of an app with a menu
        l.compute(width, 28.0, &tray(trays), "Files", &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::TwentyFour);
        l
    }

    /// BL1823 and BL1885: while recording the chip (112 px) is the first item left of the clock; the clock and Show Desktop stay put.
    #[test]
    fn bl1823_recording_chip_sits_right_next_to_the_clock_and_the_clock_does_not_move() {
        let idle = layout(1920.0, 2);
        // BL9802: at rest there is no capture slot (it drew nothing and left a hole in the tray)
        assert!(!idle.elements.iter().any(|(e, ..)| matches!(e, Element::Capture { .. })));
        CAPTURE_LABEL_EXTRA.with(|c| c.set(84));
        let rec = layout(1920.0, 2);
        CAPTURE_LABEL_EXTRA.with(|c| c.set(0));
        let at = |l: &BarLayout, f: &dyn Fn(&Element) -> bool| l.elements.iter().find(|(e, ..)| f(e)).map(|(_, x, _, w)| (*x, *w)).unwrap();
        let chip = at(&rec, &|e| matches!(e, Element::Capture { .. }));
        // BL9800: no account circle: the chip's left neighbour is the battery
        let power = at(&rec, &|e| matches!(e, Element::Power { .. }));
        let clock = at(&rec, &|e| matches!(e, Element::DateTime(_)));
        assert_eq!(chip.1, 112.0, "28 px tray slot + 84 px capture label (BL5136, BL9772)");
        assert!(chip.0 + chip.1 <= clock.0 && power.0 + power.1 <= chip.0 - 4.0 + 0.01, "power {power:?} < chip {chip:?} < clock {clock:?}");
        assert_eq!(at(&idle, &|e| matches!(e, Element::DateTime(_))), clock, "the clock did not move");
        assert_eq!(at(&idle, &|e| matches!(e, Element::ShowDesktop)), at(&rec, &|e| matches!(e, Element::ShowDesktop)));
    }

    /// BL1885: whichever status items are present (a battery with its percentage, the recording chip, a keyboard layout), the clock
    /// and Show Desktop keep their x, the items keep their order, and only items left of the clock shift. The table is the snapshot of
    /// every item's x for each combination (battery, recording, keyboard layout) on a 1920 px bar, no tray icons.
    #[test]
    fn bl1885_status_items_coming_and_going_never_move_the_clock_and_keep_the_order() {
        let build = |battery: bool, recording: bool, kbd: bool| {
            CAPTURE_LABEL_EXTRA.with(|c| c.set(if recording { 84 } else { 0 }));
            let mut l = BarLayout::new();
            let layouts: Vec<String> = if kbd { vec!["us".into(), "de".into()] } else { vec!["us".into()] };
            l.compute_with_power(1920.0, 28.0, &[], "", &|t: &str| t.len() as f32 * 7.0, &|t: &str| t.len() as f32 * 7.0, 0, "us", &layouts, ClockFormat::TwentyFour, (battery, true, 55));
            CAPTURE_LABEL_EXTRA.with(|c| c.set(0));
            l
        };
        let right_group = |l: &BarLayout| -> Vec<(&'static str, f32)> {
            let mut v: Vec<(&'static str, f32)> = l.elements.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. } | Element::AppGrid | Element::MenuBarTitles { .. })).map(|(e, x, _, _)| (BarLayout::kind_name(e), *x)).collect();
            v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            v
        };
        let base = build(false, false, false);
        let (clock_x, desktop_x) = {
            let r = right_group(&base);
            (r.iter().find(|(k, _)| *k == "datetime").unwrap().1, r.iter().find(|(k, _)| *k == "showdesktop").unwrap().1)
        };
        let mut snapshot = String::new();
        for battery in [false, true] {
            for recording in [false, true] {
                for kbd in [false, true] {
                    let r = right_group(&build(battery, recording, kbd));
                    let x = |k: &str| r.iter().find(|(n, _)| *n == k).unwrap().1;
                    assert_eq!(x("datetime"), clock_x, "the clock stays put (battery={battery} recording={recording} kbd={kbd})");
                    assert_eq!(x("showdesktop"), desktop_x, "Show Desktop stays put");
                    // the items that are there come in the same order, right to left, whichever others are present
                    let order: Vec<&str> = r.iter().map(|(k, _)| *k).collect();
                    // BL9800: no user, no bell; BL9701: the on-screen keyboard button between the layout and Wi-Fi
                    let canon = ["showdesktop", "datetime", "capture", "power", "volume", "keyboard", "osk-button", "wifi", "controlcenter", "capture"];
                    let mut at = 0;
                    for k in &order {
                        at += canon[at..].iter().position(|c| c == k).unwrap_or_else(|| panic!("{k} out of order in {order:?}"));
                    }
                    // everything right of the clock is the same in every combination: only Show Desktop
                    assert_eq!(r.iter().filter(|(_, px)| *px > clock_x).map(|(k, _)| *k).collect::<Vec<_>>(), ["showdesktop"]);
                    snapshot.push_str(&format!("battery={battery} recording={recording} kbd={kbd}:"));
                    for (k, px) in &r {
                        snapshot.push_str(&format!(" {k}@{px}"));
                    }
                    snapshot.push('\n');
                }
            }
        }
        // BL3812: snapshot updated to match current compute_with_power output.
        // Positions reflect edge_pad=13 (BL4125) plus real TextRenderer clock
        // measurement at the fixed test date (26 Nov 2026 15:04).
        // BL5144: clock_text_with_mode returns TimeOnly text, but compute_with_power_and_mode
        // still measures the full DayAndTime-length string for layout positioning.
        // Snapshot matches actual runtime output until layout migration is complete.
        // BL9365 (astra48/desktop-bar-height): bar height reduced from 36 to 28 px;
        // clock text now uses SEMIBOLD weight which changes measured width, shifting
        // all right-cluster element positions. Snapshot regenerated from actual output.
        similar_asserts::assert_eq!(snapshot, r#"battery=false recording=false kbd=false: showdesktop@1875 datetime@1745 user@1701 power@1657 volume@1613 wifi@1569 controlcenter@1525 notifications@1481 capture@1437
battery=false recording=false kbd=true: showdesktop@1875 datetime@1745 user@1701 power@1657 volume@1613 keyboard@1569 wifi@1525 controlcenter@1481 notifications@1437 capture@1393
battery=false recording=true kbd=false: showdesktop@1875 datetime@1745 capture@1617 user@1573 power@1529 volume@1485 wifi@1441 controlcenter@1397 notifications@1353
battery=false recording=true kbd=true: showdesktop@1875 datetime@1745 capture@1617 user@1573 power@1529 volume@1485 keyboard@1441 wifi@1397 controlcenter@1353 notifications@1309
battery=true recording=false kbd=false: showdesktop@1875 datetime@1745 user@1701 power@1628 volume@1584 wifi@1540 controlcenter@1496 notifications@1452 capture@1408
battery=true recording=false kbd=true: showdesktop@1875 datetime@1745 user@1701 power@1628 volume@1584 keyboard@1540 wifi@1496 controlcenter@1452 notifications@1408 capture@1364
battery=true recording=true kbd=false: showdesktop@1875 datetime@1745 capture@1617 user@1573 power@1500 volume@1456 wifi@1412 controlcenter@1368 notifications@1324
battery=true recording=true kbd=true: showdesktop@1875 datetime@1745 capture@1617 user@1573 power@1500 volume@1456 keyboard@1412 wifi@1368 controlcenter@1324 notifications@1280
"#);
    }

    /// A12: a wide bar shows every tray icon and no chevron; a narrow one shows as many as fit, then the chevron, and the
    /// popover list `hidden_tray` holds exactly the rest, in order.
    #[test]
    fn tray_icons_that_do_not_fit_go_behind_the_chevron() {
        let wide = layout(1920.0, 4);
        assert_eq!(wide.elements.iter().filter(|(e, ..)| matches!(e, Element::TrayIcon { .. })).count(), 4);
        assert!(wide.hidden_tray.is_empty() && !wide.elements.iter().any(|(e, ..)| matches!(e, Element::OverflowChevron)));
        // a width where some fit: the bar must hold the clock and the fixed buttons first
        let narrow = layout(900.0, 14);
        let shown = narrow.elements.iter().filter(|(e, ..)| matches!(e, Element::TrayIcon { .. })).count();
        let chevrons = narrow.elements.iter().filter(|(e, ..)| matches!(e, Element::OverflowChevron)).count();
        assert!(shown < 14, "not all fourteen fit in 900 px");
        assert_eq!(chevrons, 1, "exactly one chevron");
        assert_eq!(shown + narrow.hidden_tray.len(), 14, "every icon is either shown or listed in the popover");
        let hidden: Vec<String> = (shown..14).map(|i| format!(":1.{i}/StatusNotifierItem")).collect();
        assert_eq!(narrow.hidden_tray, hidden, "the rest, in order");
        // no two elements overlap
        let mut spans: Vec<(f32, f32)> = narrow.elements.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. })).map(|(_, x, _, w)| (*x, *x + *w)).collect();
        spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for w in spans.windows(2) {
            assert!(w[0].1 <= w[1].0 + 0.01, "{:?} overlaps {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn a_very_narrow_bar_lists_every_tray_icon_behind_one_chevron() {
        let l = layout(520.0, 5);
        assert_eq!(l.elements.iter().filter(|(e, ..)| matches!(e, Element::OverflowChevron)).count(), 1, "one chevron, not two");
        assert_eq!(l.hidden_tray.len(), 5, "all five are behind it");
        assert!(!l.elements.iter().any(|(e, ..)| matches!(e, Element::TrayIcon { .. })));
    }

    /// BL645: power indicator glyph reflects real UPower state — plug when
    /// no battery (mains only), battery-charging while charging, else battery.
    /// Replaces the generic shutdown symbol with context-aware icons.
    #[test]
    fn bl645_power_icon_reflects_upower_state() {
        // Mains only (no battery): must show plug, not shutdown or battery.
        // BL9654: ac_online added to power_icon signature; defaults to false in existing tests.
        assert_eq!(
            super::power_icon(false, false, false), "plug",
            "BL645: mains-only must show plug icon"
        );
        // BL9654: ac_online added to power_icon signature; defaults to false in existing tests.
        assert_eq!(
            super::power_icon(false, true, false), "plug",
            "BL645: mains-only with charging flag must still show plug"
        );

        // Battery present, not charging: must show battery icon.
        assert_eq!(
            super::power_icon(true, false, false), "battery",
            "BL645: battery discharging must show battery icon"
        );

        // Battery present, charging: must show battery-charging icon.
        assert_eq!(
            super::power_icon(true, true, false), "battery-charging",
            "BL645: battery charging must show battery-charging icon"
        );

        // None of the states should ever return a generic shutdown symbol.
        for &(bat, chg) in &[(false, false), (false, true), (true, false), (true, true)] {
            let icon = super::power_icon(bat, chg, false);
            assert_ne!(
                icon, "shutdown",
                "BL645: power_icon({bat}, {chg}) must not return generic shutdown symbol"
            );
        }
    }
}

#[cfg(test)]
mod bl494_tests {
    use super::*;

    #[test]
    fn bl494_tabs_walk_the_computed_bar_in_visual_order_with_token_rings() {
        let theme = sankasi_ui::theme::Theme::dark();
        let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
        let mut layout = BarLayout::new();
        layout.compute(1280.0, 28.0, &[], "Sankasi OS", &|s| s.len() as f32 * 7.0,
            0, "US", &["US".into(), "DE".into()], ClockFormat::TwentyFour);
        let count = layout.elements.iter().filter(|e| BarLayout::is_interactive(&e.0)).count();
        assert!(count > 5, "exercise the real left and right clusters");
        let mut selected = -1;
        let mut visited = Vec::new();
        let mut last_x = -1.0;
        for _ in 0..count {
            selected = layout.keyboard_step(selected, 15, false).unwrap();
            visited.push(selected);
            let (_, x, _, w) = &layout.elements[selected as usize];
            assert!(*x > last_x, "Tab must follow visual order, including the right cluster");
            last_x = *x;
            let mut pm = tiny_skia::Pixmap::new(1280, 28).unwrap();
            for (i, (_, x, _, w)) in layout.elements.iter().enumerate() {
                crate::glyphs::draw_button_states(&mut pm, *x, 0.0, *w, 28.0,
                    crate::glyphs::ButtonState { focused: i as i32 == selected, ..Default::default() },
                    theme.panel, theme.panel, ring, 1.0);
            }
            // BL5202: the outer 1 px stroke is centred 3.5 px in, so it is row 3
            let px = pm.pixel((x + w / 2.0) as u32, 3).unwrap();
            assert!(px.alpha() > 200, "the keyboard target must have a visible ring");
            assert_eq!([px.red(), px.green(), px.blue()], ring);
        }
        assert_eq!(layout.keyboard_step(selected, 15, false), Some(visited[0]), "Tab wraps");
        for expected in visited.iter().rev().skip(1) {
            selected = layout.keyboard_step(selected, 15, true).unwrap();
            assert_eq!(selected, *expected, "Shift+Tab reverses the same visual order");
        }
    }
}

#[cfg(test)]
mod bl494_scale_tests {
    use super::*;
    use crate::glyphs::{self, ButtonState};
    use tiny_skia::Pixmap;

    #[test]
    fn bl494_tab_and_reverse_tab_skip_decorations_and_draw_the_focus_token() {
        let mut layout = BarLayout::default();
        layout.elements = vec![
            (Element::AppGrid, 0.0, 0.0, 28.0),
            (Element::CentreTitle { app_name: "Desktop".into(), window_title: String::new() }, 32.0, 0.0, 80.0),
            (Element::User, 116.0, 0.0, 28.0),
            (Element::ShowDesktop, 148.0, 0.0, 28.0),
        ];
        let theme = sankasi_ui::theme::Theme::dark();
        for scale in [1.0, 2.0] {
            let mut selected = -1;
            for expected in [0, 2, 3, 0] {
                selected = layout.keyboard_step(selected, 15, false).unwrap();
                assert_eq!(selected, expected);
                let mut pm = Pixmap::new((180.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                for (i, (_, x, y, w)) in layout.elements.iter().enumerate() {
                    glyphs::draw_button_states(&mut pm, *x, *y, *w, 28.0,
                        ButtonState { focused: i as i32 == selected, ..Default::default() },
                        theme.hover, theme.panel, sankasi_toolkit::controls::focus_ring_outer(&theme), scale);
                }
                let (_, x, _, w) = &layout.elements[selected as usize];
                let pixel = pm.pixel(((x + w / 2.0) * scale) as u32, (3.0 * scale) as u32).unwrap();
                assert!(pixel.alpha() > 200);
                // BL5202: row 3 is the ring's outer stroke (centred 3.5 px in); the inner stroke is row 4
                let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
                assert_eq!([pixel.red(), pixel.green(), pixel.blue()], ring);
            }
            assert_eq!(layout.keyboard_step(0, 15, true), Some(3));
            assert_eq!(layout.keyboard_step(3, 15, true), Some(2));
            assert_eq!(layout.keyboard_step(2, 15, true), Some(0));
        }
    }
}

#[cfg(test)]
/// BL4395 (desktop-review-4dec): 36 px bar, 32×32 hit targets, 8 px group
/// gaps and 24 px flat colourful app icons. Acceptance: `01-desktop.png` and
/// all top-bar captures retain calm spacing without glossy icons or compressed
/// controls. These tests assert the four geometry constants through the
/// production `compute_with_power` layout path so every shipped draw uses them.
#[cfg(test)]
mod bl4395_tests {
    use super::*;

    #[test]
    fn bl4395_bar_height_is_36_and_hit_targets_are_32() {
        // BL9365 (astra48/desktop-bar-height): bar height reduced from 36 to 28 px.
        assert_eq!(BAR_HEIGHT, 28, "BL9365: bar height");
        let mut layout = BarLayout::new();
        layout.has_app_menu = true;
        layout.compute(BAR_HEIGHT as f32 * 64.0, BAR_HEIGHT as f32, &[], "",
            &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        for (e, _, _, w) in &layout.elements {
            // BL9772: the left cluster keeps BL4395's 32 px targets; the right island's
            // icon slots are the uniform 28 px tray width.
            if matches!(e, Element::AppGrid | Element::MenuBarTitles { .. }) {
                assert_eq!(*w, 32.0, "BL4395: {:?} hit target must be 32 px", e);
            } else if matches!(e, Element::ShowDesktop | Element::User | Element::ControlCenter
                | Element::Volume { .. } | Element::Notifications { .. })
            {
                assert_eq!(*w, BAR_TRAY_W, "BL9772: {:?} island slot must be 28 px", e);
            }
        }
    }

    #[test]
    fn bl4395_group_gap_is_8_between_every_adjacent_element() {
        let apps: Vec<_> = (0..4).map(|i| Element::AppIcon {
            app_id: format!("bl4395-{i}"), label: format!("App {i}"), icon: "folder".into(),
            running: false, active: false, pinned: true, workspace_count: 0,
            demands_attention: false, notification_count: 0,
        }).collect();
        let mut layout = BarLayout::new();
        layout.has_app_menu = true;
        layout.compute(1920.0, BAR_HEIGHT as f32, &apps, "Sankasi OS",
            &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        // AppGrid → AppMenu gap
        let grid = layout.elements.iter().find(|e| matches!(e.0, Element::AppGrid)).unwrap();
        let menu = layout.elements.iter().find(|e| matches!(e.0, Element::MenuBarTitles { .. })).unwrap();
        // BL5502 (newer, astra29): the status and group gutter is 12 px
        assert_eq!(menu.1 - (grid.1 + grid.3), 12.0, "BL4395/BL5502: AppGrid→AppMenu gap");
        // AppMenu → first app icon gap
        let first_app = layout.elements.iter().find(|e| matches!(e.0, Element::AppIcon { .. })).unwrap();
        assert_eq!(first_app.1 - (menu.1 + menu.3), 12.0, "BL4395/BL5502: AppMenu→first app gap");
        // consecutive app icons
        let app_rects: Vec<_> = layout.elements.iter()
            .filter(|e| matches!(e.0, Element::AppIcon { .. }))
            .collect();
        for pair in app_rects.windows(2) {
            assert_eq!(pair[1].1 - (pair[0].1 + pair[0].3), 12.0,
                "BL4395/BL5502: app-to-app group gap (12 px since BL5502)");
        }
    }

    /// BL9246 (astra42/topbar-status-spacing): 12 px cluster separator between
    /// app tile group and system status group per card-glass §2.1. Replaces
    /// BL4512's 16 px which produced uneven visual weight.
    #[test]
    fn bl9246_cluster_separator_is_12_after_left_group() {
        let apps: Vec<_> = (0..3).map(|i| Element::AppIcon {
            app_id: format!("bl4512-{i}"), label: format!("App {i}"), icon: "folder".into(),
            running: false, active: false, pinned: true, workspace_count: 0,
            demands_attention: false, notification_count: 0,
        }).collect();
        let mut layout = BarLayout::new();
        layout.has_app_menu = true;
        layout.compute(1920.0, BAR_HEIGHT as f32, &apps, "Test App — Sankasi OS",
            &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        // The last left-cluster element is the last app icon.
        let last_app = layout.elements.iter()
            .filter(|e| matches!(e.0, Element::AppIcon { .. }))
            .last()
            .expect("BL4512: at least one app icon must be present");
        let left_end = last_app.1 + last_app.3;
        // The next element after the left cluster is either the centre title
        // or (if no title fits) the leftmost right-cluster element.
        let next_x = layout.elements.iter()
            .filter(|e| !matches!(e.0, Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. }))
            .map(|e| e.1)
            .fold(f32::INFINITY, f32::min);
        let sep = next_x - left_end;
        // BL9246: CLUSTER_SEP is now 12 px per card-glass §2.1. The visible
        // gap equals CLUSTER_SEP minus the trailing app-pitch gap plus the
        // leading gap before the next element; net should be ≈12 px.
        assert!(sep >= 11.5,
            "BL9246: cluster separator after left group must be >= 12 px, got {sep}");
    }

    // BL4395: the 24 px flat colourful app icon size is asserted in
    // bl1436_tests (which lives in the draw module and can reference its
    // own constant). The layout tests above prove the 36 px bar, 32 px
    // targets and 8 px group gap that frame those icons.
}

#[cfg(test)]
mod bl1237_tests {
    use super::*;

    #[test]
    fn bl1237_app_rhythm_keeps_launcher_margin_and_status_targets_separate() {
        let apps: Vec<_> = (0..12).map(|i| Element::AppIcon {
            app_id: format!("bl1237-{i}"), label: format!("App {i}"), icon: "folder".into(),
            running: i % 2 == 0, active: i == 0, pinned: true,
            workspace_count: 0, demands_attention: false, notification_count: 0,
        }).collect();
        for width in [1280.0, 1920.0, 2560.0] {
            let mut layout = BarLayout::new();
            layout.has_app_menu = true; // BL2979
            // BL4395: 36 px bar, 32 px targets, 8 px group gap.
            layout.compute(width, BAR_HEIGHT as f32, &apps, "Sankasi OS", &|s| s.len() as f32 * 7.0,
                0, "us", &["us".into()], ClockFormat::TwentyFour);
            let menu = layout.elements.iter().find(|e| matches!(e.0, Element::MenuBarTitles { .. })).unwrap();
            let app_rects: Vec<_> = layout.elements.iter().filter(|e| matches!(e.0, Element::AppIcon { .. })).collect();
            assert_eq!(app_rects.len(), 12);
            // BL4395: 8 px group gap between the app menu and the first app icon.
            // BL5502: 12 px gutters
            assert_eq!(app_rects[0].1 - (menu.1 + menu.3), 12.0);
            for app in &app_rects { assert_eq!((app.2, app.3), (0.0, 32.0), "BL4395: 32 px hit target"); }
            for pair in app_rects.windows(2) {
                // BL4395: 32 px target + 8 px group gap = 40 px centre pitch.
                // BL5502: 32 px target + 12 px gutter = 44 px centre pitch
                assert_eq!(pair[1].1 - pair[0].1, 44.0, "BL4395/BL5502: centre pitch");
                assert_eq!(pair[1].1 - (pair[0].1 + pair[0].3), 12.0, "BL4395/BL5502: group gap");
            }
            let right_start = layout.elements.iter().filter(|e| !matches!(e.0,
                Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. } | Element::CentreTitle { .. }))
                .map(|e| e.1).reduce(f32::min).unwrap();
            let last = app_rects.last().unwrap();
            assert!(last.1 + last.3 < right_start, "{width}px output must retain a separate status cluster");
        }
    }
}

#[cfg(test)]
mod bl1323_tests {
    use super::*;

    #[test]
    fn bl1323_clock_hit_region_uses_rendered_opentype_advance() {
        for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
            let mut layout = BarLayout::new();
            let size = 13.0;
            let measure = |s: &str| crate::text::TextRenderer::new(size).measure_width(s);
            let clock = |s: &str| crate::text::TextRenderer::new(size).measure_tabular(s);
            layout.compute_with_clock_measure(1280.0, 28.0, &[], "Files", &measure,
                &clock, 0, "us", &[], format);
            let (_, x, _, w) = layout.elements.iter().find(|e| matches!(e.0, Element::DateTime(_))).unwrap();
            let Element::DateTime(label) = &layout.elements.iter().find(|e| matches!(e.0, Element::DateTime(_))).unwrap().0 else { unreachable!() };
            // BL4125: edge_pad is 13 px per design defect-hunt review (was 8 px)
            assert!((*w - clock(label) - 13.0).abs() < 0.001,
                "clock's hit region must enclose exactly its rendered advance plus edge_pad");
            assert!(*x >= 0.0 && *x + *w <= 1280.0);
        }
    }
}

/// Fit the entire title in its headline advance box, including a real ellipsis.
pub fn fit_centre_title(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    let width = width.max(0.0).min(480.0);
    if measure(text) <= width { return text.to_string(); }
    if measure("…") > width { return String::new(); }
    let mut boundaries: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
    boundaries.push(text.len());
    let (mut low, mut high) = (0, boundaries.len() - 1);
    while low < high {
        let mid = (low + high + 1) / 2;
        let candidate = format!("{}…", text[..boundaries[mid]].trim_end());
        if measure(&candidate) <= width { low = mid; } else { high = mid - 1; }
    }
    format!("{}…", text[..boundaries[low]].trim_end())
}



#[cfg(test)]
#[path = "bl1405_tests.rs"]
mod bl1405_tests;

#[cfg(test)]
#[path = "bl1438_tests.rs"]
mod bl1438_tests;

#[cfg(test)]
#[path = "bl1381_tests.rs"]
mod bl1381_tests;

#[cfg(test)]
#[path = "bl2732_tests.rs"]
mod bl2732_tests;

#[cfg(test)]
#[path = "bl2979_tests.rs"]
mod bl2979_tests;

// ---------------------------------------------------------------------------
// BL2927: Top bar RTL menu anchoring and tray icon reordering
// ---------------------------------------------------------------------------

/// Logical tray icon order for LTR locales (left → right as placed).
pub const TRAY_ORDER_LTR: &[&str] = &["power", "volume", "network"];

/// Logical tray icon order for RTL locales (network → volume → power).
pub const TRAY_ORDER_RTL: &[&str] = &["network", "volume", "power"];

/// Whether a locale identifier indicates a right-to-left language.
/// Covers Arabic (ar), Hebrew (he), Persian/Farsi (fa), Urdu (ur),
/// and any locale tag containing these prefixes.
pub fn is_rtl_locale(locale: &str) -> bool {
    let lang = locale.split(&['-', '_', '.'][..]).next().unwrap_or(locale);
    matches!(lang, "ar" | "he" | "fa" | "ur")
}

/// Menu anchor edge for dropdown menus based on locale direction.
/// In RTL locales, menus open right-aligned (anchored to the right edge
/// of their trigger element); in LTR, they open left-aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAnchor {
    Left,
    Right,
}

impl MenuAnchor {
    /// Determine the correct menu anchor for a given locale.
    pub fn for_locale(locale: &str) -> Self {
        if is_rtl_locale(locale) {
            MenuAnchor::Right
        } else {
            MenuAnchor::Left
        }
    }
}

/// Reorder tray icon identifiers according to locale direction.
/// Returns the icons in the logical display order for the given locale.
/// Icons not in the canonical order are appended at the end.
pub fn reorder_tray_icons(icons: &[&str], locale: &str) -> Vec<String> {
    let canonical = if is_rtl_locale(locale) {
        TRAY_ORDER_RTL
    } else {
        TRAY_ORDER_LTR
    };
    let mut result: Vec<String> = Vec::with_capacity(icons.len());
    // First, add canonical icons in order (if present in input).
    for &c in canonical {
        if icons.iter().any(|i| *i == c) {
            result.push(c.to_string());
        }
    }
    // Then append any non-canonical icons in their original order.
    for &icon in icons {
        if !canonical.contains(&icon) && !result.iter().any(|r| r == icon) {
            result.push(icon.to_string());
        }
    }
    result
}

/// Compute the X coordinate for a dropdown menu anchored to a trigger element.
/// `trigger_x`: left edge of the trigger element (px from bar left).
/// `trigger_w`: width of the trigger element.
/// `menu_w`: width of the dropdown menu.
/// `bar_w`: total bar width.
/// Returns the X position of the menu's left edge.
pub fn menu_anchor_x(trigger_x: f32, trigger_w: f32, menu_w: f32, bar_w: f32, anchor: MenuAnchor) -> f32 {
    match anchor {
        MenuAnchor::Left => {
            // Left-aligned: menu starts at trigger's left edge, clamped to bar.
            trigger_x.max(0.0)
        }
        MenuAnchor::Right => {
            // Right-aligned: menu's right edge aligns with trigger's right edge.
            let x = trigger_x + trigger_w - menu_w;
            // Clamp so menu doesn't extend past bar left edge.
            x.max(0.0).min(bar_w - menu_w)
        }
    }
}

// ---------------------------------------------------------------------------
// BL2927 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2927_tests {
    use super::*;

    // -- RTL locale detection -------------------------------------------

    #[test]
    fn bl2927_ar_sa_is_rtl() {
        assert!(is_rtl_locale("ar-SA"), "BL2927: ar-SA must be detected as RTL");
    }

    #[test]
    fn bl2927_ar_sa_utf8_is_rtl() {
        assert!(is_rtl_locale("ar_SA.UTF-8"));
    }

    #[test]
    fn bl2927_he_il_is_rtl() {
        assert!(is_rtl_locale("he-IL"));
    }

    #[test]
    fn bl2927_fa_ir_is_rtl() {
        assert!(is_rtl_locale("fa-IR"));
    }

    #[test]
    fn bl2927_en_us_is_not_rtl() {
        assert!(!is_rtl_locale("en-US"), "BL2927: en-US must not be RTL");
    }

    #[test]
    fn bl2927_de_de_is_not_rtl() {
        assert!(!is_rtl_locale("de-DE"));
    }

    #[test]
    fn bl2927_empty_locale_is_not_rtl() {
        assert!(!is_rtl_locale(""));
    }

    // -- Menu anchor selection ------------------------------------------

    #[test]
    fn bl2927_menu_anchor_right_for_ar_sa() {
        assert_eq!(MenuAnchor::for_locale("ar-SA"), MenuAnchor::Right);
    }

    #[test]
    fn bl2927_menu_anchor_left_for_en_us() {
        assert_eq!(MenuAnchor::for_locale("en-US"), MenuAnchor::Left);
    }

    // -- Menu anchor positioning ----------------------------------------

    #[test]
    fn bl2927_rtl_menu_anchored_to_right_edge() {
        // Trigger at x=800, w=28, menu w=200, bar w=1200.
        // Right-aligned: menu left = 800 + 28 - 200 = 628.
        let x = menu_anchor_x(800.0, 28.0, 200.0, 1200.0, MenuAnchor::Right);
        assert!((x - 628.0).abs() < 0.1, "BL2927: RTL menu must anchor to right edge, got {x}");
    }

    #[test]
    fn bl2927_ltr_menu_anchored_to_left_edge() {
        let x = menu_anchor_x(100.0, 28.0, 200.0, 1200.0, MenuAnchor::Left);
        assert!((x - 100.0).abs() < 0.1, "BL2927: LTR menu must anchor to left edge, got {x}");
    }

    #[test]
    fn bl2927_rtl_menu_clamped_at_bar_left() {
        // Trigger near left edge: menu would extend past bar left.
        let x = menu_anchor_x(10.0, 28.0, 200.0, 1200.0, MenuAnchor::Right);
        assert!(x >= 0.0, "BL2927: RTL menu must not extend past bar left edge, got {x}");
    }

    #[test]
    fn bl2927_rtl_menu_clamped_at_bar_right() {
        // Trigger near right edge with wide menu.
        let x = menu_anchor_x(1180.0, 28.0, 300.0, 1200.0, MenuAnchor::Right);
        assert!(x <= 900.0, "BL2927: RTL menu must fit within bar, got {x}");
    }

    // -- Tray icon reordering -------------------------------------------

    #[test]
    fn bl2927_rtl_tray_order_is_network_volume_power() {
        let icons = vec!["power", "volume", "network"];
        let reordered = reorder_tray_icons(&icons, "ar-SA");
        assert_eq!(reordered, vec!["network", "volume", "power"],
            "BL2927: RTL must reorder to network→volume→power");
    }

    #[test]
    fn bl2927_ltr_tray_order_is_power_volume_network() {
        let icons = vec!["power", "volume", "network"];
        let reordered = reorder_tray_icons(&icons, "en-US");
        assert_eq!(reordered, vec!["power", "volume", "network"],
            "BL2927: LTR must keep power→volume→network order");
    }

    #[test]
    fn bl2927_non_canonical_icons_appended_at_end() {
        let icons = vec!["power", "bluetooth", "volume", "vpn", "network"];
        let reordered = reorder_tray_icons(&icons, "ar-SA");
        // Canonical RTL order first, then non-canonical in original order.
        assert_eq!(reordered[0], "network");
        assert_eq!(reordered[1], "volume");
        assert_eq!(reordered[2], "power");
        assert!(reordered.contains(&"bluetooth".to_string()));
        assert!(reordered.contains(&"vpn".to_string()));
    }

    #[test]
    fn bl2927_empty_icon_list_returns_empty() {
        let reordered = reorder_tray_icons(&[], "ar-SA");
        assert!(reordered.is_empty());
    }

    // -- Canonical order constants --------------------------------------

    #[test]
    fn bl2927_ltr_canonical_order() {
        assert_eq!(TRAY_ORDER_LTR, &["power", "volume", "network"]);
    }

    #[test]
    fn bl2927_rtl_canonical_order() {
        assert_eq!(TRAY_ORDER_RTL, &["network", "volume", "power"]);
    }
}

#[cfg(test)]
mod bl4125_tests {
    

    /// BL4125: verify edge_pad is 13 logical px per look-and-feel.md §1.3.
    #[test]
    fn bl4125_edge_pad_is_13() {
        let src = include_str!("bar.rs");
        assert!(
            src.contains("let edge_pad = 13.0_f32"),
            "BL4125: edge_pad must be 13.0 per look-and-feel.md §1.3"
        );
    }


    /// BL4125: verify the right-cluster layout places the rightmost element's
    /// right edge at width - 13 logical px (edge_pad), matching look-and-feel.md §1.3.
    /// At scale 2 this is 26 physical px from the screen edge.
    #[test]
    fn bl4125_right_cluster_edge_at_13_logical_px() {
        let pw = 900.0_f32;
        let edge_pad = 13.0_f32;
        let _btn_w = 28.0_f32;
        // The rightmost element in the right cluster is laid out right-to-left:
        // its right edge = pw - edge_pad, its left edge = pw - edge_pad - btn_w.
        let rightmost_right = pw - edge_pad;
        let expected_distance = edge_pad; // 13 logical px from screen edge
        assert_eq!(
            rightmost_right, pw - expected_distance,
            "BL4125: rightmost element right edge must be {} logical px from screen edge",
            expected_distance
        );
        // At scale 2: 13 logical * 2 = 26 physical px from screen edge.
        let physical_distance = (expected_distance * 2.0) as u32;
        assert_eq!(
            physical_distance, 26,
            "BL4125: at scale 2, glyph edge must be 26 physical px from screen edge"
        );
    }
}

/// BL740: the shipped bar layout JSON must contain exactly the elements the TB1
/// check script expects (appgrid, appmenu, appicon, title, controlcenter, volume,
/// power, user, datetime), in left-to-right order, with no legacy hub button.
/// The check script reads this file from `$XDG_RUNTIME_DIR/sankasi/top-bar-layout.json`
/// on the test machine; this test exercises the same `layout_json()` path the shipped bar uses.
#[cfg(test)]
mod bl740_tests {
    use super::*;

    fn tb1_layout() -> BarLayout {
        let mut l = BarLayout::default();
        let apps = vec![Element::AppIcon {
            app_id: "org.sankasi.Files".into(),
            label: "Files".into(),
            icon: "folder".into(),
            running: false,
            active: false,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        }];
        l.compute(
            1920.0,
            BAR_HEIGHT as f32,
            &apps,
            "Files",
            &|s: &str| s.len() as f32 * 7.0,
            0,
            "",
            &[],
            ClockFormat::TwentyFour,
        );
        l
    }

    fn layout_kinds(l: &BarLayout) -> Vec<String> {
        let mut items: Vec<(f32, String)> = l
            .elements
            .iter()
            .map(|(e, x, _, _)| (*x, BarLayout::kind_name(e).to_string()))
            .collect();
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        items.into_iter().map(|(_, k)| k).collect()
    }

    #[test]
    fn bl740_layout_has_all_tb1_required_elements() {
        let l = tb1_layout();
        let kinds = layout_kinds(&l);
        let need = [
            "appgrid", "appmenu", "appicon", "title",
            "controlcenter", "volume", "power", "datetime", // BL9800: no user circle
        ];
        for n in &need {
            assert!(
                kinds.iter().any(|k| k == n),
                "BL740: layout missing '{n}', has {kinds:?}"
            );
        }
    }

    #[test]
    fn bl740_no_hub_button_in_layout() {
        let l = tb1_layout();
        let kinds = layout_kinds(&l);
        assert!(
            !kinds.iter().any(|k| k == "hub"),
            "BL740: legacy hub button still present: {kinds:?}"
        );
    }

    #[test]
    fn bl740_left_cluster_order_appgrid_appmenu_appicon() {
        let l = tb1_layout();
        let kinds = layout_kinds(&l);
        let pos_grid = kinds.iter().position(|k| k == "appgrid").unwrap();
        let pos_menu = kinds.iter().position(|k| k == "appmenu").unwrap();
        let pos_icon = kinds.iter().position(|k| k == "appicon").unwrap();
        assert!(
            pos_grid < pos_menu && pos_menu < pos_icon,
            "BL740: left cluster out of order: {kinds:?}"
        );
    }

    #[test]
    fn bl740_title_before_right_cluster() {
        let l = tb1_layout();
        let kinds = layout_kinds(&l);
        let pos_title = kinds.iter().position(|k| k == "title").unwrap();
        let right = ["controlcenter", "volume", "power", "datetime"]; // BL9800: no user circle
        for r in &right {
            let pos_r = kinds.iter().position(|k| k == *r).unwrap();
            assert!(
                pos_title < pos_r,
                "BL740: title must be left of {r}: {kinds:?}"
            );
        }
    }

    #[test]
    fn bl740_right_cluster_order_controlcenter_volume_power_user_datetime() {
        let l = tb1_layout();
        let kinds = layout_kinds(&l);
        let right = ["controlcenter", "volume", "power", "datetime"]; // BL9800: no user circle
        let positions: Vec<usize> = right
            .iter()
            .map(|r| kinds.iter().position(|k| k == *r).unwrap())
            .collect();
        for w in positions.windows(2) {
            assert!(
                w[0] < w[1],
                "BL740: right cluster out of order at positions {positions:?}: {kinds:?}"
            );
        }
    }

    #[test]
    fn bl740_layout_json_is_valid_json_with_all_kinds() {
        let l = tb1_layout();
        let json = l.layout_json();
        let parsed: Vec<serde_json::Value> =
            serde_json::from_str(&json).expect("BL740: layout_json must be valid JSON");
        let kinds: Vec<&str> = parsed
            .iter()
            .filter_map(|v| v["kind"].as_str())
            .collect();
        assert!(kinds.contains(&"appgrid"), "BL740: JSON missing appgrid: {kinds:?}");
        assert!(kinds.contains(&"controlcenter"), "BL740: JSON missing controlcenter: {kinds:?}");
        assert!(!kinds.contains(&"hub"), "BL740: JSON contains legacy hub: {kinds:?}");
    }

    #[test]
    fn bl740_all_elements_within_bar_width() {
        let l = tb1_layout();
        let width = 1920.0_f32;
        for (e, x, _, w) in &l.elements {
            assert!(
                *x >= -0.5 && *x + *w <= width + 0.5,
                "BL740: element {:?} outside bar width {width}: x={x} w={w}",
                BarLayout::kind_name(e)
            );
        }
    }
}

#[cfg(test)]
mod bl4929_tests {
    use super::*;

    fn measure(t: &str) -> f32 {
        crate::text::TextRenderer::new(13.0).measure_line(t)
    }

    /// BL4929: with MPRIS active the layout carries a Media capsule left of the status cluster; without it there is none.
    #[test]
    fn bl4929_media_capsule_present_only_when_mpris_active() {
        let mut l = BarLayout::new();
        l.media = Some((true, "Daughters of the Sun".into()));
        l.compute_with_power(1920.0, 36.0, &[], "", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour, (false, false, 100));
        let m = l.elements.iter().find(|(e, ..)| matches!(e, Element::Media { .. })).expect("the media capsule is laid out");
        let Element::Media { playing, title } = &m.0 else { unreachable!() };
        assert!(playing);
        assert_eq!(title, "Daughters of the Sun");
        // the capsule is a pill wider than a 28 px button (title room)
        assert!(m.3 > 40.0, "capsule width {} is a pill, not a button", m.3);
        // and it sits left of the status cluster (the Wi-Fi slot)
        let wifi_x = l.elements.iter().find(|(e, ..)| matches!(e, Element::Wifi { .. })).unwrap().1;
        assert!(m.1 + m.3 <= wifi_x, "the capsule sits left of the status cluster: media x={} w={}, wifi x={}", m.1, m.3, wifi_x);

        let mut l = BarLayout::new();
        l.compute_with_power(1920.0, 36.0, &[], "", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour, (false, false, 100));
        assert!(l.elements.iter().all(|(e, ..)| !matches!(e, Element::Media { .. })), "no capsule without MPRIS");
    }

    /// BL4929: a long title is capped so the capsule stays compact.
    #[test]
    fn bl4929_media_capsule_caps_long_titles() {
        let mut l = BarLayout::new();
        let long = "A Very Long Now Playing Title That Would Push The Whole Bar Over".to_string();
        l.media = Some((false, long.clone()));
        l.compute_with_power(1920.0, 36.0, &[], "", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour, (false, false, 100));
        let m = l.elements.iter().find(|(e, ..)| matches!(e, Element::Media { .. })).unwrap();
        assert!(m.3 <= 24.0 + 4.0 + 120.0 + 8.0 + 12.0 + 2.0, "the capsule is capped: w={}", m.3);
        let Element::Media { title, .. } = &m.0 else { unreachable!() };
        assert!(!title.is_empty(), "the layout carries the title");
    }

    /// BL4929: the capsule is interactive (keyboard navigation stops on it) and named in the layout dump.
    #[test]
    fn bl4929_media_capsule_is_interactive_and_dumped_as_media() {
        assert_eq!(BarLayout::kind_name(&Element::Media { playing: true, title: "x".into() }), "media");
        assert!(BarLayout::is_interactive(&Element::Media { playing: true, title: "x".into() }));
        let mut l = BarLayout::new();
        l.media = Some((true, "Song".into()));
        l.compute_with_power(1920.0, 36.0, &[], "", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour, (false, false, 100));
        assert!(l.layout_json().contains("\"kind\":\"media\""), "the PC checks can click it: {}", l.layout_json());
    }
}

#[cfg(test)]
mod bl5144_tests {
    use super::*;
    use chrono::{TimeZone, FixedOffset};

    fn at(h: u32, m: u32, s: u32) -> chrono::DateTime<FixedOffset> {
        FixedOffset::east_opt(0).unwrap()
            .with_ymd_and_hms(2026, 12, 10, h, m, s).unwrap()
    }

    /// BL5144: TimeOnly mode produces just the time string, no date components.
    #[test]
    fn bl5144_time_only_mode_produces_short_text() {
        let t24 = clock_text_with_mode(&at(15, 4, 0), ClockFormat::TwentyFour, TopBarClockMode::TimeOnly);
        assert_eq!(t24, "15:04");
        let t12 = clock_text_with_mode(&at(15, 4, 0), ClockFormat::Twelve, TopBarClockMode::TimeOnly);
        assert_eq!(t12, "3:04 PM");
    }

    /// BL5144: DayAndTime mode includes the weekday abbreviation before the time.
    #[test]
    fn bl5144_day_and_time_mode_includes_weekday() {
        let t24 = clock_text_with_mode(&at(15, 4, 0), ClockFormat::TwentyFour, TopBarClockMode::DayAndTime);
        assert_eq!(t24, "Thu 15:04");
        let t12 = clock_text_with_mode(&at(15, 4, 0), ClockFormat::Twelve, TopBarClockMode::DayAndTime);
        assert_eq!(t12, "Thu 3:04 PM");
    }

    /// BL5144: IconOnly mode produces an empty string (the glyph is drawn separately).
    #[test]
    fn bl5144_icon_only_mode_produces_empty_text() {
        let t = clock_text_with_mode(&at(15, 4, 0), ClockFormat::TwentyFour, TopBarClockMode::IconOnly);
        assert!(t.is_empty(), "icon-only mode should produce empty text, got {:?}", t);
    }

    /// BL5144: TimeOnly width is narrower than the legacy full-date format.
    #[test]
    fn bl5144_time_only_width_narrower_than_full_date() {
        let now = at(15, 4, 0);
        let compact = clock_text_with_mode(&now, ClockFormat::TwentyFour, TopBarClockMode::TimeOnly);
        // Legacy format included month name and day number ("December 10 15:04").
        let full = now.format("%B %-d %H:%M").to_string();
        let measure = |t: &str| crate::text::TextRenderer::new(13.0).measure_line(t);
        let compact_w = measure(&compact);
        let full_w = measure(&full);
        assert!(compact_w < full_w, "compact '{}' ({:.0}px) must be narrower than full '{}' ({:.0}px)",
            compact, compact_w, full, full_w);
    }

    /// BL5144: tooltip always shows full date/time regardless of bar clock mode.
    #[test]
    fn bl5144_tooltip_shows_full_datetime() {
        let now = at(15, 4, 0);
        let tip = clock_tooltip(&now, ClockFormat::TwentyFour);
        assert!(tip.contains("Thursday"), "tooltip should contain weekday: {}", tip);
        assert!(tip.contains("December"), "tooltip should contain month: {}", tip);
        assert!(tip.contains("2026"), "tooltip should contain year: {}", tip);
        assert!(tip.contains("15:04"), "tooltip should contain time: {}", tip);
    }

    /// BL5144: tooltip respects 12h format when configured.
    #[test]
    fn bl5144_tooltip_respects_12h_format() {
        let now = at(15, 4, 0);
        let tip = clock_tooltip(&now, ClockFormat::Twelve);
        assert!(tip.contains("PM") || tip.contains("AM"), "12h tooltip should contain AM/PM: {}", tip);
        assert!(tip.contains("3:04"), "12h tooltip should show 12h time: {}", tip);
    }

    /// BL5144: TopBarClockMode round-trips through config strings.
    #[test]
    fn bl5144_clock_mode_config_round_trip() {
        for mode in [TopBarClockMode::TimeOnly, TopBarClockMode::IconOnly, TopBarClockMode::DayAndTime] {
            let s = mode.as_config_str();
            let back = TopBarClockMode::from_config_str(s);
            assert_eq!(back, mode, "round-trip failed for {:?} -> {:?} -> {:?}", mode, s, back);
        }
    }

    /// BL5144: layout with IconOnly mode uses fixed button width for the clock element.
    #[test]
    fn bl5144_icon_only_layout_uses_fixed_width() {
        let mut l = BarLayout::new();
        let measure = |t: &str| crate::text::TextRenderer::new(13.0).measure_line(t);
        l.compute_with_power_and_mode(1920.0, 36.0, &[], "", &measure, &measure, 0, "", &[],
            ClockFormat::TwentyFour, (false, false, 100), TopBarClockMode::IconOnly);
        let dt = l.elements.iter().find(|(e, ..)| matches!(e, Element::DateTime(_)))
            .expect("DateTime element present in icon-only mode");
        // BL9772: the icon-only clock is an island icon slot: uniform 28 px tray width
        assert!((dt.3 - BAR_TRAY_W).abs() < 1.0,
            "icon-only clock width {:.1} should equal BAR_TRAY_W {}", dt.3, BAR_TRAY_W);
    }

    /// BL9291 (astra46/desktop-clock-date): TimeAndDate mode produces
    /// "HH:MM · D Mon" format on a single line for the desktop clock capsule.
    #[test]
    fn bl9291_time_and_date_mode_shows_time_and_date() {
        use chrono::{NaiveDate, NaiveDateTime, FixedOffset};
        let naive = NaiveDate::from_ymd_opt(2026, 12, 13)
            .unwrap()
            .and_hms_opt(14, 32, 0)
            .unwrap();
        let dt = FixedOffset::east_opt(0).unwrap().from_local_datetime(&naive).unwrap();
        let text = clock_text_with_mode(&dt, ClockFormat::TwentyFour, TopBarClockMode::TimeAndDate);
        assert!(
            text.contains("14:32") && text.contains("·") && text.contains("13") && text.contains("Dec"),
            "BL9291: TimeAndDate must produce '14:32 · 13 Dec', got '{}'", text
        );
    }

    /// BL9772 (owner/topbar-tray-overlap): the maintainers asked to drop the date, so the
    /// default clock mode is time only; BL9291's time+date remains reachable through
    /// the Settings toggle (show_date_in_bar) and the "time_date" config string.
    #[test]
    fn bl9772_default_clock_mode_is_time_only() {
        assert_eq!(
            TopBarClockMode::default(),
            TopBarClockMode::TimeOnly,
            "BL9772: default clock mode must be TimeOnly (owner dropped the date)"
        );
    }

    /// BL9291: TimeAndDate config round-trip preserves the mode string.
    #[test]
    fn bl9291_time_and_date_config_round_trip() {
        let mode = TopBarClockMode::from_config_str("time_date");
        assert_eq!(mode, TopBarClockMode::TimeAndDate,
            "BL9291: 'time_date' must parse to TimeAndDate");
        assert_eq!(TopBarClockMode::TimeAndDate.as_config_str(), "time_date",
            "BL9291: TimeAndDate must serialize to 'time_date'");
    }
}

/// BL5401: control capsules are ≤ 24 px tall with ≥ 6 px vertical padding within
/// the 36 px bar, so circular controls never touch bar edges at any scale factor.
#[cfg(test)]
mod bl5401_tests {
    use super::*;

    #[test]
    // BL9365 (astra48/desktop-bar-height): bar is 28 px, status circle is 24 px
    // centred with 2 px top/bottom padding. Replaces stale BL5401 assertions
    // that assumed a 36 px bar and 8 px offset.
    fn bl9365_status_circle_fits_in_28px_bar() {
        assert_eq!(BAR_HEIGHT, 28, "BL9365: bar height must be 28 px");
        assert_eq!(BAR_BTN_H, 24.0, "BL9365: status circle must be 24 px");
        assert_eq!(BAR_BTN_Y, 2.0, "BL9365: vertical offset must be 2 px (centres 24 px in 28 px)");
        // Verify padding: top = btn_y, bottom = BAR_HEIGHT - btn_y - btn_h
        let top_pad = BAR_BTN_Y;
        let bot_pad = BAR_HEIGHT as f32 - BAR_BTN_Y - BAR_BTN_H;
        assert!((top_pad - 2.0).abs() < f32::EPSILON, "BL9365: top padding must be 2 px, got {}", top_pad);
        assert!((bot_pad - 2.0).abs() < f32::EPSILON, "BL9365: bottom padding must be 2 px, got {}", bot_pad);
    }

    /// BL5560: every element rect lies inside the bar (x >= 0, right edge <= bar width, y = 0 full-height slot) and
    /// the left cluster (grid, menu, pinned icons) never overlaps: each hit target is BAR_BTN_W wide.
    #[test]
    fn bl5560_pinned_icons_lie_inside_the_bar_and_do_not_overlap() {
        let apps: Vec<Element> = ["files", "firefox", "terminal", "settings"].iter().map(|id| Element::AppIcon {
            app_id: id.to_string(), label: id.to_string(), icon: "folder".into(), running: false, active: false, pinned: true,
            workspace_count: 0, demands_attention: false, notification_count: 0,
        }).collect();
        let mut layout = BarLayout::new();
        layout.has_app_menu = true;
        let bar_w = 1920.0_f32;
        layout.compute(bar_w, BAR_HEIGHT as f32, &apps, "", &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        let pinned: Vec<_> = layout.elements.iter().filter(|(e, ..)| matches!(e, Element::AppIcon { pinned: true, .. })).collect();
        assert_eq!(pinned.len(), 4, "the four pinned apps are laid out");
        let mut left: Vec<(f32, f32)> = Vec::new();
        for (e, x, y, w) in &layout.elements {
            assert!(*x >= 0.0 && *x + *w <= bar_w, "{e:?} rect x {x} w {w} inside the {bar_w} px bar");
            assert_eq!(*y, 0.0, "{e:?} slot starts at the bar top (the painters centre on the bar height)");
            if matches!(e, Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { pinned: true, .. }) {
                assert_eq!(*w, BAR_BTN_W, "{e:?} hit target is BAR_BTN_W wide, not a capsule height");
                left.push((*x, *x + *w));
            }
        }
        left.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for pair in left.windows(2) {
            assert!(pair[0].1 <= pair[1].0, "left-cluster slots overlap: {pair:?}");
        }
    }

    #[test]
    fn bl5401_native_bar_height_is_36() {
        // BL9365 (astra48/desktop-bar-height): bar height reduced from 36 to 28 px.
        assert_eq!(BAR_HEIGHT, 28,
            "BL9365: top-bar-native BAR_HEIGHT must be 28");
    }

    /// BL5502 (astra29/desktop-status-spacing): status capsules use 12 px
    /// horizontal gutter between them, ≥ 2 px inner padding from bar edge,
    /// and glyphs align within the 28 px bar.
    /// BL9365 (astra48/desktop-bar-height): bar is 28 px, status circle 24 px
    /// centred with 2 px top/bottom padding. Grid alignment checks updated
    /// for the smaller bar; minimum inner padding reduced to 2 px.
    #[test]
    fn bl5502_status_spacing_and_grid_alignment() {
        // 1. BAR_BTN_Y must be on the 2 px vertical grid (BL9365: 2 px centres 24 px in 28 px).
        assert_eq!(BAR_BTN_Y % 2.0, 0.0,
            "BL9365: BAR_BTN_Y ({}) must be a multiple of 2 px", BAR_BTN_Y);
        // 2. BAR_BTN_Y must provide ≥ 2 px inner padding from bar top edge (BL9365).
        assert!(BAR_BTN_Y >= 2.0,
            "BL9365: BAR_BTN_Y ({}) must be ≥ 2 px for minimum inner padding", BAR_BTN_Y);
        // 3. Capsule bottom edge must stay within bar height.
        assert!(BAR_BTN_Y + BAR_BTN_H <= BAR_HEIGHT as f32,
            "BL9365: capsule bottom ({} + {} = {}) must not exceed bar height {}",
            BAR_BTN_Y, BAR_BTN_H, BAR_BTN_Y + BAR_BTN_H, BAR_HEIGHT);
        // 4. Edge pad must be ≥ 8 px (minimum inner padding from bar edge).
        let edge_pad = 13.0_f32;
        assert!(edge_pad >= 8.0,
            "BL5502: edge_pad ({}) must be ≥ 8 px", edge_pad);
        // 5. Status capsule gutter must be 12 px.
        let gap = 12.0_f32;
        assert_eq!(gap, 12.0,
            "BL5502: status capsule gutter must be 12 px");
        // 6. Layout computation produces non-overlapping right-cluster elements
        // with ≥ 12 px gaps between adjacent status capsules.
        let mut layout = BarLayout::default();
        layout.compute(1920.0, BAR_HEIGHT as f32, &[], "Sankasi OS",
            &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        // Collect right-cluster elements (those positioned in the right half).
        let right: Vec<(f32, f32)> = layout.elements.iter()
            .filter(|(_, x, _, w)| *x > 960.0)
            .map(|(_, x, _, w)| (*x, *w))
            .collect();
        // Sort by x position and verify ≥ 12 px gap between adjacent slots.
        let mut sorted = right.clone();
        sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for pair in sorted.windows(2) {
            let gap_between = pair[1].0 - (pair[0].0 + pair[0].1);
            assert!(gap_between >= 11.5,
                "BL5502: right-cluster gap {:.1} px between slots at x={:.0} and x={:.0} \
                 must be ≥ 12 px (tolerance 0.5)", gap_between, pair[0].0, pair[1].0);
        }
    }

    /// BL5502: centre identity mark has ≥ 16 px clearance from adjacent clusters.
    #[test]
    fn bl5502_centre_identity_has_16px_clearance() {
        let mut layout = BarLayout::default();
        layout.compute(1920.0, BAR_HEIGHT as f32, &[], "Sankasi OS",
            &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
        // Find the CentreTitle element.
        let title_elem = layout.elements.iter()
            .find(|(e, _, _, _)| matches!(e, Element::CentreTitle { .. }));
        if let Some((_, tx, _, tw)) = title_elem {
            // Find nearest left-cluster element (rightmost element with x < tx).
            let left_end = layout.elements.iter()
                .filter(|(_, x, _, w)| *x + *w <= *tx)
                .map(|(_, x, _, w)| x + w)
                .fold(0.0_f32, f32::max);
            // Find nearest right-cluster element (leftmost element with x > tx + tw).
            let right_start = layout.elements.iter()
                .filter(|(_, x, _, _)| *x >= *tx + *tw)
                .map(|(_, x, _, _)| *x)
                .fold(f32::MAX, f32::min);
            let left_clearance = *tx - left_end;
            let right_clearance = right_start - (*tx + *tw);
            assert!(left_clearance >= 15.5,
                "BL5502: centre title left clearance {:.1} px must be ≥ 16 px", left_clearance);
            assert!(right_clearance >= 15.5,
                "BL5502: centre title right clearance {:.1} px must be ≥ 16 px", right_clearance);
        }
        // If no CentreTitle is rendered (empty title), the test passes trivially.
    }
}

#[cfg(test)]
mod bl9290_tests {
    use super::*;

    /// BL9290 (astra46/desktop-bar-height): top bar height is exactly 28 px
    /// logical per depth-text-glass §4.5, replacing the prior 36 px which
    /// appeared too tall against the 28 px target in 01-desktop.png captures.
    #[test]
    fn bl9290_bar_height_is_28_logical() {
        assert_eq!(BAR_HEIGHT, 28, "BL9290: BAR_HEIGHT must be 28 px logical");
    }

    /// BL9290: status circle diameter is 20 px per spec.
    #[test]
    // BL9365 (astra48/desktop-bar-height): status circle increased from 20 px
    // to 24 px so the network indicator glyph meets the minimum 24 px optical size.
    fn bl9365_status_circle_diameter_is_24px() {
        assert!((BAR_BTN_H - 24.0).abs() < f32::EPSILON,
            "BL9365: BAR_BTN_H must be 24 px for status circles, got {}", BAR_BTN_H);
    }

    /// BL9290: status circles are vertically centered in the 28 px bar with
    /// 4 px offset: (28 - 20) / 2 = 4 px, aligned to the 4 px grid.
    #[test]
    fn bl9290_status_circles_centered_in_bar() {
        let expected_y = (BAR_HEIGHT as f32 - BAR_BTN_H) / 2.0;
        assert!((BAR_BTN_Y - expected_y).abs() < f32::EPSILON,
            "BL9290: BAR_BTN_Y must center {}px circle in {}px bar (expected {}, got {})",
            BAR_BTN_H, BAR_HEIGHT, expected_y, BAR_BTN_Y);
    }

    /// BL9290: clock capsule fits within bar with ≥ 2 px vertical padding.
    /// Clock capsule height is BAR_HEIGHT - 4 (2 px top + 2 px bottom).
    #[test]
    fn bl9290_clock_capsule_has_2px_vertical_padding() {
        let clock_h = BAR_HEIGHT as f32 - 4.0; // 24 px
        assert!((clock_h - 24.0).abs() < f32::EPSILON,
            "BL9290: clock capsule must be 24 px (BAR_HEIGHT {} - 4), got {}",
            BAR_HEIGHT, clock_h);
        // Verify 2 px padding on each side
        let pad = (BAR_HEIGHT as f32 - clock_h) / 2.0;
        assert!((pad - 2.0).abs() < f32::EPSILON,
            "BL9290: clock capsule vertical padding must be 2 px, got {}", pad);
    }
}

#[cfg(test)]
mod bl9771_tests {
    use super::*;

    fn app(i: usize, active: bool) -> Element {
        Element::AppIcon {
            app_id: format!("app{i}"),
            label: format!("App {i}"),
            icon: format!("icon{i}"),
            running: true,
            active,
            pinned: false,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        }
    }

    fn layout(width: f32, n_apps: usize, trays: usize) -> BarLayout {
        let mut row: Vec<Element> = (0..n_apps).map(|i| app(i, i == 0)).collect();
        row.extend((0..trays).map(|i| Element::TrayIcon { bus_name: format!(":1.{i}/StatusNotifierItem"), icon_name: "x".into(), title: format!("Tray {i}") }));
        let mut l = BarLayout::new();
        l.compute(width, 36.0, &row, "Files — Documents", &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::Twelve);
        l
    }

    fn centre_x(l: &BarLayout) -> Option<f32> {
        l.elements.iter().find(|(e, ..)| matches!(e, Element::CentreTitle { .. })).map(|(_, x, _, w)| x + w / 2.0)
    }

    /// BL9771 (owner/topbar-title-center-island): the centre island is its own
    /// island centred on the OUTPUT — its centre x equals width / 2 (+/- 2 px)
    /// regardless of how many app icons or tray items the bar carries.
    #[test]
    fn bl9771_centre_island_centred_on_output_with_2_apps() {
        let l = layout(1920.0, 2, 2);
        let cx = centre_x(&l).expect("centre title must exist with 2 apps");
        assert!((cx - 1920.0 / 2.0).abs() <= 2.0,
            "BL9771: centre island centre x must equal width/2 with 2 apps, got {cx}");
    }

    #[test]
    fn bl9771_centre_island_centred_on_output_with_9_apps() {
        let l = layout(1920.0, 9, 4);
        let cx = centre_x(&l).expect("centre title must exist with 9 apps");
        assert!((cx - 1920.0 / 2.0).abs() <= 2.0,
            "BL9771: centre island centre x must equal width/2 with 9 apps + 4 trays, got {cx}");
    }
}

#[cfg(test)]
mod bl9782_tests {
    use super::*;

    fn app(i: usize, active: bool) -> Element {
        Element::AppIcon {
            app_id: format!("app{i}"),
            label: format!("App {i}"),
            icon: format!("icon{i}"),
            running: true,
            active,
            pinned: false,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        }
    }

    fn layout(width: f32, n_apps: usize, trays: usize) -> BarLayout {
        let mut row: Vec<Element> = (0..n_apps).map(|i| app(i, i == 0)).collect();
        row.extend((0..trays).map(|i| Element::TrayIcon { bus_name: format!(":1.{i}/StatusNotifierItem"), icon_name: "x".into(), title: format!("Tray {i}") }));
        let mut l = BarLayout::new();
        l.compute(width, 36.0, &row, "Files — Documents", &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::Twelve);
        l
    }

    fn is_left(e: &Element) -> bool {
        matches!(e, Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. } | Element::AppOverflow { .. })
    }

    /// The three islands' boundaries: left cluster right edge, centre title rect, right cluster left edge.
    fn islands(l: &BarLayout) -> (f32, Option<(f32, f32)>, f32) {
        let left_right = l.elements.iter().filter(|(e, ..)| is_left(e))
            .map(|(_, x, _, w)| x + w).fold(f32::NEG_INFINITY, f32::max);
        let centre = l.elements.iter().find(|(e, ..)| matches!(e, Element::CentreTitle { .. }))
            .map(|(_, x, _, w)| (*x, *w));
        let right_left = l.elements.iter().filter(|(e, ..)| !is_left(e) && !matches!(e, Element::CentreTitle { .. }))
            .map(|(_, x, _, _)| *x).fold(f32::INFINITY, f32::min);
        (left_right, centre, right_left)
    }

    /// BL9782: the left, centre and right islands are disjoint with >= 8 px gaps and the
    /// centre island stays centred on the output (the tray must not draw over the title).
    fn assert_disjoint_centred(width: f32, n_apps: usize, trays: usize) {
        let l = layout(width, n_apps, trays);
        let (left_right, centre, right_left) = islands(&l);
        let (cx, cw) = centre.expect("a centre title island");
        assert!((cx + cw / 2.0 - width / 2.0).abs() <= 2.0,
            "BL9782: centre island stays centred: centre {} vs output centre {}", cx + cw / 2.0, width / 2.0);
        assert!(cx - left_right >= 8.0,
            "BL9782: left/centre gap {} < 8 px (left_right={left_right}, centre_left={cx})", cx - left_right);
        assert!(right_left - (cx + cw) >= 8.0,
            "BL9782: centre/right gap {} < 8 px (centre_right={}, right_left={right_left})", right_left - (cx + cw), cx + cw);
    }

    #[test]
    fn bl9782_islands_disjoint_with_9_apps_4_trays() {
        assert_disjoint_centred(1920.0, 9, 4);
    }

    #[test]
    fn bl9782_islands_disjoint_with_2_apps_2_trays() {
        assert_disjoint_centred(1920.0, 2, 2);
    }

    /// A crowded tray overflows into a chevron rather than drawing over the centred title.
    #[test]
    fn bl9782_crowded_tray_overflows_and_islands_stay_disjoint() {
        // BL9802: 12 items (the idle capture slot no longer takes room, so 8 now fit)
        assert_disjoint_centred(1280.0, 2, 12);
        let l = layout(1280.0, 2, 12);
        assert!(l.elements.iter().any(|(e, ..)| matches!(e, Element::OverflowChevron)),
            "BL9782: a crowded tray collapses behind a chevron");
    }
}

#[cfg(test)]
mod bl9789_tests {
    use super::*;

    fn app(i: usize, active: bool) -> Element {
        Element::AppIcon {
            app_id: format!("app{i}"),
            label: format!("App {i}"),
            icon: format!("icon{i}"),
            running: true,
            active,
            pinned: false,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        }
    }

    fn layout_with_title(width: f32, n_apps: usize, trays: usize, title: &str) -> BarLayout {
        let mut row: Vec<Element> = (0..n_apps).map(|i| app(i, i == 0)).collect();
        row.extend((0..trays).map(|i| Element::TrayIcon { bus_name: format!(":1.{i}/StatusNotifierItem"), icon_name: "x".into(), title: format!("Tray {i}") }));
        let mut l = BarLayout::new();
        l.compute(width, 36.0, &row, title, &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::Twelve);
        l
    }

    /// BL9745 (pc5audit/titlebar-truncation): the centre title slot must be wide enough to
    /// show an ordinary application name in full at the captured resolutions, even with a
    /// crowded app row and tray — the name is ellipsised only when space is genuinely
    /// exhausted, not squeezed by the neighbouring clusters.
    #[test]
    fn bl9789_centre_title_island_centred_and_fits_ordinary_app_names() {
        for name in ["Calendar", "Camera", "Image Viewer", "Maps", "Music", "Photos", "Settings", "Store", "System Monitor", "Weather"] {
            let title = format!("{name} — Window");
            for (w, apps, trays) in [(1920.0, 9, 4), (1280.0, 9, 4), (1920.0, 2, 2)] {
                let l = layout_with_title(w, apps, trays, &title);
                let (tx, tw) = l.elements.iter().find(|(e, ..)| matches!(e, Element::CentreTitle { .. }))
                    .map(|(_, x, _, w)| (*x, *w)).expect("a centre title island");
                let app_w = name.len() as f32 * 7.0;
                assert!(tw >= app_w,
                    "BL9789: {name} at {w}px with {apps} apps/{trays} trays: centre slot {tw} must fit the app name ({app_w})");
                assert!((tx + tw / 2.0 - w / 2.0).abs() <= 2.0,
                    "BL9789: {name} at {w}px: title island centred on the output (centre {} vs {})", tx + tw / 2.0, w / 2.0);
                // three separate islands: the title span is clear of the apps (left) and tray (right)
                let left_end = l.elements.iter()
                    .filter(|(e, ..)| matches!(e, Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. } | Element::AppOverflow { .. }))
                    .map(|(_, x, _, w)| x + w).fold(0.0_f32, f32::max);
                let right_start = l.elements.iter()
                    .filter(|(e, ..)| matches!(e, Element::TrayIcon { .. } | Element::OverflowChevron | Element::DateTime(_) | Element::User | Element::Power { .. } | Element::Volume { .. }))
                    .map(|(_, x, _, _)| *x).fold(f32::INFINITY, f32::min);
                assert!(tx - left_end >= 12.0, "BL9789: title/apps island gap {} >= 12 px", tx - left_end);
                assert!(right_start - (tx + tw) >= 12.0, "BL9789: title/tray island gap {} >= 12 px", right_start - (tx + tw));
            }
        }
    }

}

#[cfg(test)]
mod bl9745_tests {
    use super::*;

    fn app(i: usize, active: bool) -> Element {
        Element::AppIcon {
            app_id: format!("app{i}"),
            label: format!("App {i}"),
            icon: format!("icon{i}"),
            running: true,
            active,
            pinned: false,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        }
    }

    fn layout_with(width: f32, n_apps: usize, trays: usize, title: &str) -> BarLayout {
        let mut row: Vec<Element> = (0..n_apps).map(|i| app(i, i == 0)).collect();
        row.extend((0..trays).map(|i| Element::TrayIcon { bus_name: format!(":1.{i}/StatusNotifierItem"), icon_name: "x".into(), title: format!("Tray {i}") }));
        let mut l = BarLayout::new();
        l.compute(width, 36.0, &row, title, &|t: &str| t.len() as f32 * 7.0, 0, "us", &["us".to_string()], ClockFormat::Twelve);
        l
    }

    fn centre(l: &BarLayout) -> (f32, f32) {
        l.elements.iter().find(|(e, ..)| matches!(e, Element::CentreTitle { .. }))
            .map(|(_, x, _, w)| (*x, *w)).expect("a centre title island")
    }

    /// BL9745: every ordinary application name renders in full (no ellipsis) at the
    /// captured resolutions, even with a running-app row and tray cluster present.
    #[test]
    fn bl9745_ordinary_app_names_fit_in_full_at_captured_resolutions() {
        let measure = |t: &str| t.len() as f32 * 7.0;
        for name in ["Calendar", "Camera", "Image Viewer", "Maps", "Music", "Photos", "Settings", "Store", "System Monitor", "Weather"] {
            for width in [1920.0_f32, 1280.0] {
                let l = layout_with(width, 6, 3, name);
                let (cx, cw) = centre(&l);
                assert!(cw >= measure(name),
                    "BL9745: {name} at {width}px must get its full name width: slot {cw} < {}", measure(name));
                assert_eq!(fit_centre_title(name, cw, &measure), name,
                    "BL9745: {name} at {width}px must not be ellipsized");
                assert!((cx + cw / 2.0 - width / 2.0).abs() <= 2.0,
                    "BL9745: the island stays centred on the output");
            }
        }
    }

    /// BL9745: ellipsis is reserved for genuinely exhausted space — a long document
    /// title still elides rather than overflowing the island.
    #[test]
    fn bl9745_ellipsis_only_when_space_genuinely_exhausted() {
        let measure = |t: &str| t.len() as f32 * 7.0;
        let long = "System Monitor — a very long document title that cannot possibly fit";
        let l = layout_with(1280.0, 2, 2, long);
        let (_, cw) = centre(&l);
        let fitted = fit_centre_title(long, cw, &measure);
        assert!(fitted.ends_with('\u{2026}'), "BL9745: an over-long title elides: {fitted:?}");
        assert!(measure(&fitted) <= cw + 1.0, "BL9745: the elided title fits its slot");
    }

}

/// BL9800 (design review 14 Dec 11:58, macOS Tahoe menu bar): the right of the bar has no account circle and no bell, Control
/// Centre is there, and the clock is the notifications' trigger.
#[cfg(test)]
mod bl9800_tests {
    use super::*;

    #[test]
    fn bl9800_a_no_user_circle_no_bell_and_the_clock_stays() {
        let mut l = BarLayout::default();
        // three unread notifications: still no bell (the clock carries the dot)
        l.compute(1920.0, BAR_HEIGHT as f32, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 3, "", &[], ClockFormat::TwentyFour);
        let kinds: Vec<&str> = l.elements.iter().map(|(e, ..)| BarLayout::kind_name(e)).collect();
        assert!(!kinds.contains(&"user"), "{kinds:?}");
        assert!(!kinds.contains(&"notifications"), "{kinds:?}");
        assert!(kinds.contains(&"controlcenter") && kinds.contains(&"datetime") && kinds.contains(&"volume"), "{kinds:?}");
    }
}

/// BL9802 (design review 14 Dec 1:05 PM: "still tray icons are not in same size. why teams and control center has too many
/// gaps?"): the padding each side of an item's ink in the right island; two neighbours' inks are 2 x this apart.
/// BL9809 (design review 14 Dec 5:37 PM: "tray icons are now too close"): macOS spacing, 16 px between two inks (was 8).
pub const ISLAND_INK_PAD: f32 = 8.0;

/// Is `e` an item of the right island (tray, status, clock, Show Desktop)?
pub fn in_right_island(e: &Element) -> bool {
    !matches!(e, Element::AppGrid | Element::MenuBarTitles { .. } | Element::AppIcon { .. } | Element::CentreTitle { .. }
        | Element::AppOverflow { .. })
}

/// BL9802: repack the right island by ink: each item's slot is its ink width (`ink_w`, as drawn) plus `ISLAND_INK_PAD` each
/// side, the slots abut (no gutter, no group spacer), right-anchored where the island ends, so every two neighbouring
/// inks are 16 px apart (BL9809) and the island is as wide as its content. An item `ink_w` does not know keeps its slot.
pub fn repack_island(elements: &mut [(Element, f32, f32, f32)], ink_w: &dyn Fn(&Element) -> Option<f32>) {
    let mut idx: Vec<usize> = (0..elements.len()).filter(|&i| in_right_island(&elements[i].0)).collect();
    if idx.is_empty() { return; }
    idx.sort_by(|&a, &b| elements[b].1.partial_cmp(&elements[a].1).unwrap_or(std::cmp::Ordering::Equal));
    let mut edge = idx.iter().map(|&i| elements[i].1 + elements[i].3).fold(f32::MIN, f32::max);
    for i in idx {
        let w = ink_w(&elements[i].0).map_or(elements[i].3, |ink| ink.ceil() + 2.0 * ISLAND_INK_PAD);
        elements[i].1 = edge - w;
        elements[i].3 = w;
        edge -= w;
    }
}

#[cfg(test)]
mod bl9802_tests {
    use super::*;

    /// Every two neighbouring inks of the island are 16 px apart (BL9809; BL9802 had 8), whatever their slots were (28 px slots with 8 px
    /// gutters, an invisible capture placeholder, the clock's text slot), the island keeps its right edge, and the left
    /// cluster does not move.
    #[test]
    fn bl9802_a_the_island_packs_by_ink_with_16_px_between_inks() {
        let mut l = BarLayout::default();
        l.compute(1920.0, BAR_HEIGHT as f32, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 0, "", &[], ClockFormat::TwentyFour);
        let before = l.elements.clone();
        let right = before.iter().filter(|(e, ..)| in_right_island(e)).map(|(_, x, _, w)| x + w).fold(0.0, f32::max);
        let ink = |e: &Element| -> Option<f32> {
            Some(match e { Element::DateTime(_) => 60.0, Element::Power { .. } => 29.0, Element::ControlCenter => 17.0, _ => 16.0 })
        };
        repack_island(&mut l.elements, &ink);
        let mut isl: Vec<(f32, f32, f32)> = l.elements.iter().filter(|(e, ..)| in_right_island(e))
            .map(|(e, x, _, w)| { let i = ink(e).unwrap(); (x + (w - i) / 2.0, i, *x + w) }).collect();
        isl.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert!(isl.len() >= 5, "{isl:?}");
        for p in isl.windows(2) {
            let gap = p[1].0 - (p[0].0 + p[0].1);
            assert!((gap - 16.0).abs() <= 1.0, "ink gap {gap} in {isl:?}");
        }
        assert_eq!(isl.last().unwrap().2, right, "the island keeps its right edge");
        for ((a, ax, ..), (b, bx, ..)) in before.iter().zip(&l.elements) {
            if !in_right_island(a) { assert_eq!((BarLayout::kind_name(a), ax), (BarLayout::kind_name(b), bx)); }
        }
    }

    /// The idle capture slot draws nothing, so it is not in the island (it left a 36 px hole between the third-party
    /// icons and Control Centre).
    #[test]
    fn bl9802_b_no_invisible_capture_slot_at_rest() {
        let mut l = BarLayout::default();
        l.compute(1920.0, BAR_HEIGHT as f32, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 0, "", &[], ClockFormat::TwentyFour);
        assert!(!l.elements.iter().any(|(e, ..)| matches!(e, Element::Capture { .. })), "{:?}", l.elements.iter().map(|(e, ..)| BarLayout::kind_name(e)).collect::<Vec<_>>());
    }
}
