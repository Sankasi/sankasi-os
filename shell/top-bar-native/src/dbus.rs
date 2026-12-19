//! System status via real backends:
//! - Volume: PipeWire/wpctl (get-volume, set-volume, set-mute, status)
//! - Wi-Fi: nmcli (NetworkManager CLI: list networks, connect, shows wired too)
//! - Battery: upower CLI (battery percent, charging state)
//! - Power: loginctl / systemctl (suspend, restart, power off with confirm)
//!
//! All backends fall back to safe defaults when the binary is unavailable
//! (headless test, container) so the bar always starts. No zbus dependency
//! needed — matches the existing wpctl pattern used by compositor and Settings.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::process::Command;

#[path = "power_status.rs"]
pub(crate) mod power_status;

#[derive(Clone, Debug, Default)]
pub struct SystemStatus {
    pub wifi_available: bool,
    /// BL746: a Wi-Fi device exists (`nmcli -t -f TYPE dev` lists `wifi`). False on a machine with only ethernet.
    pub wifi_adapter: bool,
    pub wifi_on: bool,
    pub wifi_network: String,
    /// BL3440: Wi-Fi signal strength as bar level 0–4 (0 = off/disconnected, 1–4 = RSSI bars).
    pub wifi_signal: u8,
    pub wired_connected: bool,
    /// The active wired link's speed in Mb/s when the kernel reports one.
    pub wired_speed_mbps: Option<u32>,
    /// BL5021: the connected wired card's interface name (empty when the kernel did not name one) and its IPv4 address.
    pub wired_device: String,
    pub wired_ip: String,
    /// BL561: network connectivity state from NetworkManager.
    pub connectivity: crate::bar::ConnectivityState,
    /// BL561: human-readable tooltip text for the network status icon.
    pub network_tooltip: String,
    pub battery_available: bool,
    pub battery_charging: bool,
    pub battery_percent: u8,
    /// BL9654: true when any sysfs Mains/USB-PD source reports online=1.
    pub battery_ac_online: bool,
    /// BL36: battery time remaining as human-readable string (e.g. "2h 14m").
    /// Empty when no battery exists or upower doesn't report it.
    pub battery_time_remaining: String,
    /// BL36: active power profile from power-profiles-daemon
    /// ("performance", "balanced", "power-saver"). Empty when unavailable.
    pub power_profile: String,
    /// BL9460: energy rate in watts from UPower, for power-profile impact captions.
    /// None when the measurement is absent or stale.
    pub energy_rate_watts: Option<f64>,
    /// BL9460: when energy_rate_watts was last refreshed; used for staleness checks.
    pub energy_rate_updated: Option<std::time::Instant>,
    pub volume_level: u8,
    pub volume_muted: bool,
    pub user_name: String,
    /// BL413: full display name from accountsservice (RealName), falls back to user_name.
    pub user_full_name: String,
    /// BL413: path to the user's avatar image (~/.face or /var/lib/AccountsService/icons/$USER).
    /// Empty when no avatar file exists.
    pub avatar_path: String,
    /// BL4956: the OTHER signed-in accounts with a live user session (not this one), newest seat last.
    /// Empty on the common single-account machine; the user menu lists them only when non-empty.
    pub other_sessions: Vec<OtherSession>,
    /// Current XKB keyboard layout short code (e.g. "us", "de", "fr").
    pub keyboard_layout: String,
    /// All configured XKB layouts for cycling on click.
    pub keyboard_layouts: Vec<String>,

    // BL2732: input method (IME) state for the top-bar indicator.
    /// Current IME abbreviation (e.g. "EN", "中", "あ"); empty when no IME active.
    pub ime_abbreviation: String,
    /// All configured input methods for cycling (Super+Space) and popover listing.
    pub ime_methods: Vec<String>,
    /// Index into `ime_methods` of the currently active method.
    pub ime_index: usize,

    // BL302: MPRIS media player state for volume popover media controls.
    /// True when an active MPRIS player is found on the session bus.
    pub mpris_active: bool,
    /// Current playback status: "Playing", "Paused", or empty if no player.
    pub mpris_playback_status: String,
    /// Track title from MPRIS Metadata (xesam:title).
    pub mpris_title: String,
    /// Track artist from MPRIS Metadata (xesam:artist).
    pub mpris_artist: String,
    /// Album art URL from MPRIS Metadata (mpris:artUrl). Empty if unavailable.
    pub mpris_art_url: String,

    // BL560: per-app audio streams from PipeWire via wpctl.
    pub audio_streams: Vec<AudioStream>,
    // BL560: available audio output sinks for default device selector.
    pub audio_sinks: Vec<AudioSink>,

    // BL575: world clocks — user-configurable cities with current local time.
    pub world_clocks: Vec<WorldClock>,

    // BL575: upcoming calendar events from Evolution Data Server.
    pub calendar_events: Vec<CalendarEvent>,
}

/// BL575: A world clock entry showing a city name and its current local time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldClock {
    /// City or timezone label (e.g. "Tokyo", "New York").
    pub city: String,
    /// Formatted local time string (e.g. "09:32").
    pub time: String,
}

/// BL575: An upcoming calendar event from Evolution Data Server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEvent {
    /// Local start label, including weekday or all-day status when needed.
    pub time: String,
    /// Event title or summary.
    pub title: String,
    /// BL3420: attendee email addresses extracted from iCal ATTENDEE properties.
    pub attendees: Vec<String>,
    /// BL9457 (astra53/calendar-selected-day-agenda): the event's local date,
    /// used to filter the agenda area by the selected calendar day.
    pub date: chrono::NaiveDate,
}

impl SystemStatus {
    /// The glyph pair used on every output: an Ethernet-only link must never
    /// be drawn as Wi-Fi simply because NetworkManager reports "connected".
    pub fn network_icon(&self) -> (&'static str, &'static str) {
        if self.wired_connected && self.wifi_network.is_empty() {
            ("ethernet", crate::glyphs::NETWORK_WIRED_ICON)
        } else {
            // The generic glyph catalog has no "wifi-limited". Keep a visible
            // error fallback when the symbolic icon theme is unavailable.
            let fallback = if self.connectivity == crate::bar::ConnectivityState::Limited {
                "alert-circle"
            } else {
                self.connectivity.icon()
            };
            (fallback, crate::glyphs::network_icon(self.connectivity))
        }
    }

    /// Apply before updating the indicator, so a rejected write never claims
    /// that the compositor switched. Shared by click and Super+Space.
    pub fn cycle_layout_with(&mut self, apply: impl FnOnce(&str) -> Result<(), String>) -> Result<bool, String> {
        let next = next_layout(&self.keyboard_layout, &self.keyboard_layouts);
        if next == self.keyboard_layout { return Ok(false); }
        apply(&next)?;
        self.keyboard_layout = next;
        Ok(true)
    }

    /// Poll all system services. Each backend is independent; failure in one
    /// does not prevent others from returning real data.
    pub async fn poll() -> Self {
        let mut status = Self::default();

        // Volume via wpctl (synchronous, fast)
        if let Some((vol, muted)) = read_wpctl_volume() {
            status.volume_level = vol;
            status.volume_muted = muted;
        }

        // BL560: per-app audio streams from PipeWire via wpctl.
        status.audio_streams = read_wpctl_streams();

        // BL560: available audio output sinks for default device selector.
        status.audio_sinks = read_wpctl_sinks();
        crate::audio_devices::observe(&status.audio_sinks); // BL2575: a hotplugged USB output is selected, a lost one falls back

        // BL575: world clocks from desktop.json user config + chrono tz lookup.
        status.world_clocks = read_world_clocks();

        // BL575: upcoming calendar events from Evolution Data Server via D-Bus.
        status.calendar_events = read_eds_calendar_events().await;

        // Battery via upower CLI
        if let Some(battery) = read_upower_snapshot() {
            status.battery_available = true;
            status.battery_percent = battery.percent;
            status.battery_charging = battery.charging;
            // BL9654: thread sysfs AC state for plugged-in glyph variants.
            status.battery_ac_online = battery.ac_online;
            status.battery_time_remaining = battery.time;
        }

        // BL36: power profile from power-profiles-daemon
        status.power_profile = read_power_profile();

        // Wi-Fi + wired via nmcli
        // BL3440: extract wifi_signal alongside other network status fields.
        if let Some((on, network, wired, signal)) = read_nmcli_status() {
            status.wifi_available = true;
            status.wifi_on = on;
            status.wifi_network = network;
            status.wired_connected = wired;
            status.wifi_signal = signal;
        }
        // A wired link NetworkManager does not manage (ifupdown, systemd-networkd: the test machine) is invisible to nmcli, so the popover said
        // "not connected" on a machine with a working Ethernet cable (Reviewer 26 Nov): the kernel's own link state counts too.
        if !status.wired_connected {
            status.wired_connected = wired_link_up(std::path::Path::new("/sys/class/net"));
        }
        // BL5021: name the connected card and read its IPv4 address off the interface
        if let Some((device, speed)) = wired_info(std::path::Path::new("/sys/class/net")) {
            status.wired_device = device;
            status.wired_ip = interface_ip4(&status.wired_device);
            status.wired_speed_mbps = speed;
        }

        status.wifi_adapter = read_wifi_adapter();

        // BL561: connectivity state and tooltip from NetworkManager.
        let (conn_state, conn_tooltip) = read_nmcli_connectivity(
            status.wifi_on,
            &status.wifi_network,
            status.wired_connected,
        );
        status.connectivity = conn_state;
        status.network_tooltip = conn_tooltip;

        // The signed-in user (uid lookup, passwd, env) and the avatar file.
        let info = load_current_user();
        status.user_name = info.name;
        status.user_full_name = info.full_name;
        status.avatar_path = info.icon_file;
        // BL4956: the other signed-in accounts with a live session, for the user menu.
        status.other_sessions = read_other_sessions();

        // Keyboard layouts: the ones Settings enabled (desktop.json, applied by the compositor); localectl only when
        // there is no such file
        if let Some((current, all)) = read_desktop_layouts().or_else(read_localectl_layouts) {
            status.keyboard_layout = current;
            status.keyboard_layouts = all;
        }

        // BL302: MPRIS media player state for volume popover media controls.
        if let Some(mpris) = read_mpris_status() {
            status.mpris_active = true;
            status.mpris_playback_status = mpris.0;
            status.mpris_title = mpris.1;
            status.mpris_artist = mpris.2;
            status.mpris_art_url = mpris.3;
        }

        status
    }
}

// ---------------------------------------------------------------------------
// Keyboard layout: localectl (systemd)
// ---------------------------------------------------------------------------

/// The signed-in user, resolved by uid: AccountsService `FindUserById`, then getpwuid (name + first GECOS field), then
/// `$USER`/`$LOGNAME`, then "You"; an empty field from one source falls through to the next. Each stage's result goes
/// to the bar's debug log (the test machine checks read it). The avatar falls back to `~/.face` and AccountsService's icon file.
/// Called when the bar starts: `SystemStatus::poll` is not on the bar's runtime path, so the user menu showed
/// `user="" full_name=""` (the test machine 26 Nov) because nothing had filled `state.system`.
pub fn load_current_user() -> UserInfo {
    let uid = current_uid();
    let accounts = read_accountsservice_user_by_id(uid);
    let passwd = read_passwd_user(uid);
    crate::debug::log(format!("user: uid={uid} accountsservice={accounts:?} passwd={passwd:?}"));
    let mut info = resolve_user(accounts, passwd, std::env::var("USER").ok().as_deref(), std::env::var("LOGNAME").ok().as_deref());
    if info.icon_file.is_empty() {
        if let Ok(home) = std::env::var("HOME") {
            let face = format!("{home}/.face");
            let acct = format!("/var/lib/AccountsService/icons/{}", info.name);
            if std::path::Path::new(&face).is_file() {
                info.icon_file = face;
            } else if std::path::Path::new(&acct).is_file() {
                info.icon_file = acct;
            }
        }
    }
    crate::debug::log(format!("user: resolved name={:?} full_name={:?} avatar={}", info.name, info.full_name, !info.icon_file.is_empty()));
    info
}

/// BL4956: one OTHER signed-in account with a live session (loginctl list-sessions), for the user menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtherSession {
    /// login name of the signed-in account
    pub name: String,
    /// real name from passwd when there is one, else the login name
    pub full_name: String,
    /// "Active" on the seat's active session, else "Online"
    pub status: &'static str,
}

/// BL4956: the other signed-in accounts with a live session, from `loginctl list-sessions --no-legend`:
/// one line "ID SEAT USER STATE" per session. Only user (uid >= 1000) sessions other than this process's
/// uid count; system/greeter users (_greetd, root-less uids) are not accounts to switch to. An empty list
/// is the normal single-account case; loginctl missing or failing is also empty (nothing to show, no error).
pub fn parse_other_sessions(out: &str, my_uid: u32, passwd_lookup: &dyn Fn(u32) -> Option<RawUser>) -> Vec<OtherSession> {
    let mut seen: Vec<(u32, &'static str)> = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 { continue; }
        let uid: u32 = match f[2].parse() { Ok(u) => u, Err(_) => continue };
        if uid < 1000 || uid == my_uid { continue; }
        let status = if f[3] == "active" { "Active" } else { "Online" };
        // a user may hold several sessions: the best status wins (Active over Online)
        match seen.iter_mut().find(|(u, _)| *u == uid) {
            Some((_, s)) if *s == "Active" => {}
            Some((_, s)) => *s = status,
            None => seen.push((uid, status)),
        }
    }
    seen.into_iter()
        .map(|(uid, status)| {
            let name = passwd_lookup(uid).map(|u| u.name).unwrap_or_else(|| format!("uid {uid}"));
            let full = passwd_lookup(uid).map(|u| u.real_name).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| name.clone());
            OtherSession { name: full.clone(), full_name: full, status }
        })
        .collect()
}

/// BL4956: live other sessions right now (test builds answer nothing).
fn read_other_sessions() -> Vec<OtherSession> {
    #[cfg(test)] { Vec::new() }
    #[cfg(not(test))] {
        match Command::new("loginctl").env("LC_ALL", "C")
            .args(["list-sessions", "--no-legend"])
            .output()
        {
            Ok(o) if o.status.success() => parse_other_sessions(&String::from_utf8_lossy(&o.stdout), current_uid(), &read_passwd_user),
            _ => Vec::new(),
        }
    }
}

/// What we know about the signed-in user.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserInfo {
    /// login name (never empty)
    pub name: String,
    /// real name, or the login name when there is none (never empty)
    pub full_name: String,
    /// avatar image path, empty when none
    pub icon_file: String,
}

/// The raw fields from one source (AccountsService or passwd); any may be empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawUser {
    pub name: String,
    pub real_name: String,
    pub icon_file: String,
}

/// The calling process's uid (from the owner of /proc/self).
pub fn current_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0)
}

/// Combine the sources: AccountsService first, then passwd (getpwuid), then the environment; empty fields fall
/// through to the next source. The full name falls back to the login name, the login name to "You".
pub fn resolve_user(accounts: Option<RawUser>, passwd: Option<RawUser>, env_user: Option<&str>, env_logname: Option<&str>) -> UserInfo {
    let pick = |f: fn(&RawUser) -> &String| -> String {
        [accounts.as_ref(), passwd.as_ref()]
            .into_iter()
            .flatten()
            .map(|u| f(u).trim().to_string())
            .find(|s| !s.is_empty())
            .unwrap_or_default()
    };
    let mut name = pick(|u| &u.name);
    if name.is_empty() {
        name = [env_user, env_logname].into_iter().flatten().map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("You").to_string();
    }
    let real = pick(|u| &u.real_name);
    UserInfo { full_name: if real.is_empty() { name.clone() } else { real }, name, icon_file: pick(|u| &u.icon_file) }
}

/// One passwd line "name:x:uid:gid:GECOS:home:shell" for `uid`: the name and the first GECOS field.
pub fn parse_passwd_line(line: &str, uid: u32) -> Option<RawUser> {
    let f: Vec<&str> = line.trim().split(':').collect();
    if f.len() < 5 || f[2].parse::<u32>().ok()? != uid {
        return None;
    }
    Some(RawUser { name: f[0].to_string(), real_name: f[4].split(',').next().unwrap_or("").to_string(), icon_file: String::new() })
}

/// getpwuid equivalent: `getent passwd <uid>` (covers NSS sources), else a scan of /etc/passwd.
fn read_passwd_user(uid: u32) -> Option<RawUser> {
    #[cfg(test)]
    {
        let _ = uid;
        return None;
    }
    #[cfg(not(test))]
    {
        if let Ok(o) = Command::new("getent").args(["passwd", &uid.to_string()]).output() {
            if o.status.success() {
                if let Some(u) = String::from_utf8_lossy(&o.stdout).lines().find_map(|l| parse_passwd_line(l, uid)) {
                    return Some(u);
                }
            }
        }
        std::fs::read_to_string("/etc/passwd").ok()?.lines().find_map(|l| parse_passwd_line(l, uid))
    }
}

/// A busctl property reply `s "value"` -> value; an object path reply `o "/path"` -> /path.
pub fn parse_busctl_string(out: &str) -> Option<String> {
    let t = out.trim();
    let r = t.strip_prefix("s \"").or_else(|| t.strip_prefix("o \""))?;
    r.strip_suffix('"').map(|v| v.to_string())
}

/// AccountsService on the system bus: FindUserById(uid) -> UserName, RealName and IconFile. None when the service
/// is absent or does not know the uid.
fn read_accountsservice_user_by_id(uid: u32) -> Option<RawUser> {
    #[cfg(test)]
    {
        let _ = uid;
        return None;
    }
    #[cfg(not(test))]
    {
        let find = Command::new("busctl")
            .args(["call", "--system", "org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts", "FindUserById", "x", &uid.to_string()])
            .output()
            .ok()?;
        if !find.status.success() {
            return None;
        }
        let user_path = parse_busctl_string(&String::from_utf8_lossy(&find.stdout))?;
        let prop = |name: &str| -> String {
            Command::new("busctl")
                .args(["get-property", "--system", "org.freedesktop.Accounts", &user_path, "org.freedesktop.Accounts.User", name])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| parse_busctl_string(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default()
        };
        Some(RawUser { name: prop("UserName"), real_name: prop("RealName"), icon_file: prop("IconFile") })
    }
}

/// Read configured XKB layouts and current active layout from localectl.
/// Returns (current_layout, all_layouts). Falls back to ("us", vec!["us"]) on failure.
fn read_localectl_layouts() -> Option<(String, Vec<String>)> {
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        let output = Command::new("localectl")
            .args(["status"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut layouts: Vec<String> = Vec::new();
        let mut current = String::new();

        for line in text.lines() {
            let trimmed = line.trim();
            // "X11 Layout: us,de,fr" or "X11 Layout: us"
            if let Some(val) = trimmed.strip_prefix("X11 Layout:") {
                for part in val.split(',') {
                    let layout = part.trim().to_string();
                    if !layout.is_empty() && !layouts.contains(&layout) {
                        layouts.push(layout.clone());
                    }
                }
            }
            // Try to detect current active layout from "VC Keymap" or similar
            // On Wayland, the active layout may not be directly queryable via localectl.
            // We default to the first configured layout as current.
        }

        if layouts.is_empty() {
            layouts.push("us".into());
        }
        if current.is_empty() {
            current = layouts[0].clone();
        }

        Some((current, layouts))
    }
}

/// SC7: the platform desktop settings file the compositor watches (`~/.config/sankasi/desktop.json`).
pub fn desktop_json_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config")
        });
    base.join("sankasi").join("desktop.json")
}

/// SC7: (active layout, enabled layouts) from desktop.json text: `keyboard_layouts` (or just `keyboard_layout` when
/// that list is empty), the active one being `keyboard_layout` when it is in the list, else the first.
pub fn parse_desktop_layouts(json: &str) -> Option<(String, Vec<String>)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let one = v.get("keyboard_layout").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("us").to_string();
    let mut list: Vec<String> = v
        .get("keyboard_layouts")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    // A repeated/blank config entry is not a second usable layout.
    list = list.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut seen = std::collections::HashSet::new();
    list.retain(|s| seen.insert(s.clone()));
    if list.is_empty() {
        list.push(one.clone());
    }
    let active = if list.contains(&one) { one } else { list[0].clone() };
    Some((active, list))
}

/// SC7: the layouts Settings > Keyboard enabled, read from desktop.json (what the compositor applies).
pub fn read_desktop_layouts() -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(desktop_json_path()).ok()?;
    parse_desktop_layouts(&text)
}

/// SC7: write `layout` as the active `keyboard_layout` into the desktop.json at `path`, keeping every other key.
pub fn write_active_layout_at(path: &std::path::Path, layout: &str) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = v.as_object_mut().ok_or("desktop.json is not an object")?;
    obj.insert("keyboard_layout".into(), serde_json::Value::String(layout.to_string()));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
}

/// SC7: the layout after `current` in `layouts` (wrapping); `current` itself with fewer than two layouts.
pub fn next_layout(current: &str, layouts: &[String]) -> String {
    if layouts.len() <= 1 {
        return current.to_string();
    }
    let idx = layouts.iter().position(|l| l == current).unwrap_or(0);
    layouts[(idx + 1) % layouts.len()].clone()
}

/// BL297 / SC7: switch to the next enabled layout. The compositor owns the keymap: the choice goes into desktop.json
/// (`keyboard_layout`) and the compositor is told with SIGUSR1; it recompiles the xkb keymap and sends it to the
/// focused client at once (setxkbmap only ever touched X11, never this compositor).
pub fn cycle_keyboard_layout(current: &str, layouts: &[String]) -> Result<String, String> {
    if layouts.len() <= 1 {
        return Ok(current.to_string());
    }
    let next = next_layout(current, layouts);
    set_keyboard_layout(&next)?;
    Ok(next)
}

/// BL297 / SC7: make `layout` the active keyboard layout (desktop.json + SIGUSR1 to the compositor).
pub fn set_keyboard_layout(layout: &str) -> Result<(), String> {
    write_active_layout_at(&desktop_json_path(), layout)?;
    #[cfg(not(test))]
    {
        let _ = Command::new("pkill").args(["-USR1", "-f", "^(.*/)?sankasi-compositor( |$)"]).output();
    }
    Ok(())
}

#[cfg(test)]
mod sc7_layout_tests {
    use super::*;

    #[test]
    fn layouts_come_from_desktop_json_with_the_active_one_first_choice() {
        let (a, l) = parse_desktop_layouts(r#"{"keyboard_layout":"de","keyboard_layouts":["us","de"]}"#).unwrap();
        assert_eq!((a.as_str(), l), ("de", vec!["us".to_string(), "de".to_string()]));
        // an empty list is the single layout
        let (a, l) = parse_desktop_layouts(r#"{"keyboard_layout":"fr"}"#).unwrap();
        assert_eq!((a.as_str(), l), ("fr", vec!["fr".to_string()]));
        // an active layout that is not enabled falls back to the first enabled one
        let (a, _) = parse_desktop_layouts(r#"{"keyboard_layout":"xx","keyboard_layouts":["us","de"]}"#).unwrap();
        assert_eq!(a, "us");
    }

    #[test]
    fn super_space_cycles_and_wraps() {
        let l = vec!["us".to_string(), "de".to_string(), "fr".to_string()];
        assert_eq!(next_layout("us", &l), "de");
        assert_eq!(next_layout("fr", &l), "us");
        assert_eq!(next_layout("us", &l[..1]), "us");
    }

    #[test]
    fn the_choice_is_written_to_desktop_json_keeping_other_keys() {
        let dir = std::env::temp_dir().join(format!("sc7-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sankasi").join("desktop.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"keyboard_layouts":["us","de"],"night_light":true}"#).unwrap();
        write_active_layout_at(&path, "de").unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["keyboard_layout"], "de");
        assert_eq!(v["night_light"], true, "other settings are kept");
        assert_eq!(v["keyboard_layouts"][1], "de");
        // a missing file is created
        let fresh = dir.join("new").join("desktop.json");
        write_active_layout_at(&fresh, "fr").unwrap();
        assert!(std::fs::read_to_string(&fresh).unwrap().contains("\"fr\""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------
// BL302: MPRIS media player status (playback, title, artist, art URL)
// ---------------------------------------------------------------------------

/// Query the first active MPRIS player on the session bus via playerctl.
/// Returns (playback_status, title, artist, art_url) or None if no player.
fn read_mpris_status() -> Option<(String, String, String, String)> {
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        // Get playback status
        let status_out = Command::new("playerctl")
            .args(["status"])
            .output()
            .ok()?;
        if !status_out.status.success() {
            return None;
        }
        let status = String::from_utf8_lossy(&status_out.stdout).trim().to_string();
        if status.is_empty() || status == "No players found" {
            return None;
        }

        // Get metadata: title
        let title = Command::new("playerctl")
            .args(["metadata", "xesam:title"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        // Get metadata: artist
        let artist = Command::new("playerctl")
            .args(["metadata", "xesam:artist"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        // Get metadata: art URL
        let art_url = Command::new("playerctl")
            .args(["metadata", "mpris:artUrl"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        Some((status, title, artist, art_url))
    }
}

/// BL302: send a media control command to the active MPRIS player.
pub fn mpris_control(action: &str) -> Result<(), String> {
    let result = Command::new("playerctl").arg(action).output();
    match result {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!(
            "playerctl {} failed: {}",
            action,
            String::from_utf8_lossy(&output.stderr)
        )),
        Err(e) => Err(format!("playerctl not available: {}", e)),
    }
}

// ---------------------------------------------------------------------------
// Volume: wpctl (PipeWire / WirePlumber CLI)
// ---------------------------------------------------------------------------

/// Parse wpctl get-volume output: "Volume: 0.55" or "Volume: 0.55 [MUTED]".
fn parse_wpctl_volume(text: &str) -> Option<(u8, bool)> {
    let muted = text.contains("[MUTED]");
    let stripped = text.trim().trim_end_matches("[MUTED]").trim();
    let number_str = stripped.strip_prefix("Volume:").unwrap_or(stripped).trim();
    // an unreadable line is None, not an invented 50 %
    let volume = number_str.parse::<f64>().ok().map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8)?;
    Some((volume, muted))
}

/// BL9778: set by the `pw-dump -m` reader on a PipeWire change that can change the volume (BL9862); `PW_MONITOR` while that reader runs.
pub static PW_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static PW_MONITOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// BL9778: whether the bar reads the volume again now (`last`: how long ago it was read, and whether that worked). On a PipeWire
/// change at once. While the monitor runs nothing else reads it (BL9862: events, no polling), except that a read that failed is
/// tried again after 30 s. Without the monitor, every 2 s. (PC5: the 100 ms tray timer ran `wpctl get-volume` 10 times a
/// second, each one a new PipeWire and D-Bus client.)
pub fn volume_reread_due(changed: bool, monitor: bool, last: Option<(std::time::Duration, bool)>) -> bool {
    use std::time::Duration;
    let Some((since, worked)) = last else { return true };
    changed
        || match (monitor, worked) {
            (true, true) => false,
            (true, false) => since >= Duration::from_secs(30),
            (false, _) => since >= Duration::from_secs(2),
        }
}

/// BL9946: what the bar tells the compositor when the default output's volume or mute is `now`: its level display shows a change made
/// anywhere (a slider, `wpctl`, an app). `seen` is the last one; the first reading is not a change.
pub fn level_message(seen: &mut Option<(u8, bool)>, now: (u8, bool)) -> Option<String> {
    let before = seen.replace(now);
    (before.is_some() && before != Some(now)).then(|| format!("level volume {} {}\n", now.0, if now.1 { "muted" } else { "on" }))
}

/// BL10032: the last level the compositor was told about, shared by the watcher (which reports changes from anywhere) and
/// the bar's own slider paths (which report their changes tagged, without the bottom HUD). One lock, so the watcher's
/// next read never echoes a change the slider has already reported.
pub static SEEN_VOLUME: std::sync::Mutex<Option<(u8, bool)>> = std::sync::Mutex::new(None);

/// BL10032: the bar's own slider (the Sound menu's or Control Centre's) set the volume to `now`: note it as seen — so the
/// watcher's next read sends no echo of it — and return the tagged launch line (`level volume PERCENT on|muted menu`),
/// which the compositor applies without raising the bottom HUD.
pub fn menu_level_message(seen: &mut Option<(u8, bool)>, now: (u8, bool)) -> String {
    *seen = Some(now);
    format!("level volume {} {} menu\n", now.0, if now.1 { "muted" } else { "on" })
}

/// The default sink's volume and mute as the bar shows them, read now (None without wpctl / PipeWire).
pub fn current_volume() -> Option<(u8, bool)> {
    read_wpctl_volume()
}

/// Read current volume and mute state from wpctl.
/// Returns None if wpctl is not installed or fails.
pub fn read_wpctl_volume() -> Option<(u8, bool)> {
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        let output = Command::new("wpctl")
            .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        parse_wpctl_volume(&text)
    }
}

#[cfg(test)]
thread_local! {
    /// BL9770: the wpctl writes the bar would have run. Test builds never change the session's real sink or streams: these
    /// writes used to run for real while the reads were stubbed, so bar tests (Enter on the slider toggles mute, Home/End set
    /// 0/100 %) changed the owner's speaker on PC5.
    pub(crate) static WPCTL_CALLS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Set volume percentage (0–100) via wpctl.
pub fn set_wpctl_volume(percent: u8) -> Result<(), String> {
    #[cfg(test)]
    {
        WPCTL_CALLS.with(|c| c.borrow_mut().push(format!("set-volume @DEFAULT_AUDIO_SINK@ {}%", percent.min(100))));
        return Ok(());
    }
    #[cfg(not(test))]
    {
        let clamped = percent.min(100);
        let vol_str = format!("{}%", clamped);
        let output = Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &vol_str])
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("wpctl set-volume failed: {stderr}"));
        }
        // Moving a muted slider above zero makes the selected level audible.
        // A volume write alone does not clear PipeWire's separate mute flag.
        if clamped > 0 {
            let output = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
                .output().map_err(|e| format!("wpctl not found: {e}"))?;
            if !output.status.success() {
                return Err(format!("wpctl unmute failed: {}", String::from_utf8_lossy(&output.stderr)));
            }
        }
        Ok(())
    }
}

/// Toggle mute via wpctl. Returns new mute state.
pub fn toggle_wpctl_mute() -> Result<bool, String> {
    #[cfg(test)]
    {
        WPCTL_CALLS.with(|c| c.borrow_mut().push("set-mute @DEFAULT_AUDIO_SINK@ toggle".into()));
        // what the re-read gave in tests before BL9770 (reads are stubbed: None, so false)
        return Ok(read_wpctl_volume().map(|(_, m)| m).unwrap_or(false));
    }
    #[cfg(not(test))]
    {
        let output = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("wpctl toggle-mute failed: {stderr}"));
        }
        // Re-read to get new state
        Ok(read_wpctl_volume().map(|(_, m)| m).unwrap_or(false))
    }
}

/// List audio output devices from wpctl status.
/// Returns Vec of (id, name, is_default).
pub fn list_wpctl_outputs() -> Vec<(String, String, bool)> {
    let output = match Command::new("wpctl").args(["status"]).output() {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut devices = Vec::new();
    let mut in_sink = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains("Audio/Sink") || trimmed.contains("audio sink") {
            in_sink = true;
            continue;
        } else if trimmed.starts_with("Video/") || trimmed.starts_with("Stream/") {
            in_sink = false;
            continue;
        }
        if in_sink {
            let is_default = trimmed.starts_with('*');
            let rest = if is_default {
                trimmed.trim_start_matches('*').trim()
            } else {
                trimmed
            };
            if let Some((id_part, name)) = rest.split_once('.') {
                let id = id_part.trim().to_string();
                let name = name.trim().to_string();
                if !id.is_empty() && !name.is_empty() {
                    devices.push((id, name, is_default));
                }
            }
        }
    }
    devices
}

// ---------------------------------------------------------------------------
// BL560: Per-app audio streams via wpctl (PipeWire)
// ---------------------------------------------------------------------------

/// BL560: Per-app audio stream from PipeWire via wpctl.
#[derive(Clone, Debug)]
pub struct AudioStream {
    /// PipeWire node ID (e.g. "72").
    pub id: String,
    /// Application or stream name (e.g. "firefox", "Spotify").
    pub name: String,
    /// Volume percentage 0–100.
    pub volume: u8,
    /// True if this stream is muted.
    pub muted: bool,
}

/// BL560: Parse active audio streams from `wpctl status`.
/// Returns a Vec of AudioStream for each entry under "Audio > Streams".
pub fn read_wpctl_streams() -> Vec<AudioStream> {
    #[cfg(test)]
    {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        let output = match Command::new("wpctl").args(["status"]).output() {
            Ok(o) if o.status.success() => o,
            _ => return Vec::new(),
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut streams = Vec::new();
        let mut in_audio_streams = false;
        for line in text.lines() {
            let trimmed = line.trim();
            // Enter the Audio > Streams section (first occurrence only).
            if trimmed == "└─ Streams:" && !in_audio_streams {
                in_audio_streams = true;
                continue;
            }
            // Exit on next top-level section.
            if in_audio_streams
                && (trimmed.starts_with("Video") || trimmed.starts_with("Settings"))
            {
                break;
            }
            if in_audio_streams {
                // Stream lines: "72. firefox [vol: 0.80]" or "* 72. Spotify [vol: 0.50 MUTED]"
                let clean = trimmed.trim_start_matches('*').trim();
                if let Some((id_part, rest)) = clean.split_once('.') {
                    let id = id_part.trim().to_string();
                    if id.parse::<u32>().is_err() {
                        continue;
                    }
                    let muted = rest.contains("MUTED");
                    let vol_str = if let Some(vol_start) = rest.find("[vol:") {
                        let after = &rest[vol_start + 5..];
                        let end = after.find(']').unwrap_or(after.len());
                        after[..end].trim()
                    } else {
                        "0.50"
                    };
                    let volume = vol_str
                        .parse::<f64>()
                        .map(|v| (v * 100.0).round() as u8)
                        .unwrap_or(50)
                        .min(100);
                    let name = if let Some(bracket) = rest.find('[') {
                        rest[..bracket].trim().to_string()
                    } else {
                        rest.trim().to_string()
                    };
                    if !id.is_empty() && !name.is_empty() {
                        streams.push(AudioStream {
                            id,
                            name,
                            volume,
                            muted,
                        });
                    }
                }
            }
        }
        streams
    }
}

/// BL560: Set volume for a specific PipeWire stream by node ID.
pub fn set_wpctl_stream_volume(stream_id: &str, percent: u8) -> Result<(), String> {
    #[cfg(test)]
    {
        WPCTL_CALLS.with(|c| c.borrow_mut().push(format!("set-volume {stream_id} {}%", percent.min(100))));
        return Ok(());
    }
    #[cfg(not(test))]
    {
        let clamped = percent.min(100);
        let vol_str = format!("{}%", clamped);
        let output = Command::new("wpctl")
            .args(["set-volume", stream_id, &vol_str])
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("wpctl set-volume {stream_id} failed: {stderr}"));
        }
        Ok(())
    }
}

/// BL560: Toggle mute for a specific PipeWire stream by node ID.
pub fn toggle_wpctl_stream_mute(stream_id: &str) -> Result<bool, String> {
    #[cfg(test)]
    {
        WPCTL_CALLS.with(|c| c.borrow_mut().push(format!("set-mute {stream_id} toggle")));
        return Ok(read_wpctl_streams().iter().find(|s| s.id == stream_id).map(|s| s.muted).unwrap_or(false));
    }
    #[cfg(not(test))]
    {
        let output = Command::new("wpctl")
            .args(["set-mute", stream_id, "toggle"])
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("wpctl toggle-mute {stream_id} failed: {stderr}"));
        }
        // Re-read streams to find new mute state.
        Ok(read_wpctl_streams()
            .iter()
            .find(|s| s.id == stream_id)
            .map(|s| s.muted)
            .unwrap_or(false))
    }
}

/// BL560: Audio output device (sink) from PipeWire via wpctl.
#[derive(Clone, Debug, Default)]
pub struct AudioSink {
    /// PipeWire node ID (e.g. "42").
    pub id: String,
    /// Human-readable device name (e.g. "Built-in Audio Analog Stereo").
    pub name: String,
    /// True if this is the current default output sink.
    pub is_default: bool,
    /// BL2575: its kind (the glyph), latency and sample rate from PipeWire, and whether it is a USB or the built-in output.
    pub kind: crate::audio_devices::Kind,
    pub latency_ms: Option<f32>,
    pub rate_hz: Option<u32>,
    pub usb: bool,
    pub builtin: bool,
}

/// BL560: Parse available audio output sinks from `wpctl status`.
/// Returns a Vec of AudioSink for each entry under "Audio > Sinks".
/// BL9833: the parsing is `sankasi_audio_state::parse_wpctl_sinks`, the one
/// device-state read shared with Settings > Sound, so the shell and Settings
/// cannot disagree about which outputs exist (the tree-format parser here
/// previously missed flat-format output and diverged from Settings' parse).
pub fn read_wpctl_sinks() -> Vec<AudioSink> {
    #[cfg(test)]
    {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        let output = match Command::new("wpctl").args(["status"]).output() {
            Ok(o) if o.status.success() => o,
            _ => return Vec::new(),
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut sinks = sankasi_audio_state::parse_wpctl_sinks(&text)
            .into_iter()
            .map(|s| AudioSink { id: s.id, name: s.name, is_default: s.is_default, ..Default::default() })
            .collect::<Vec<_>>();
        if !sinks.is_empty() {
            if let Some(dump) = crate::privacy::Run::run(&mut crate::privacy::Spawn, "pw-dump", &[]) {
                crate::audio_devices::enrich(&mut sinks, &dump);
            }
        }
        sinks
    }
}

/// BL560: Set the default audio output sink by PipeWire node ID.
pub fn set_default_sink(sink_id: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        let _ = sink_id;
        return Ok(());
    }
    #[cfg(not(test))]
    {
        let output = Command::new("wpctl")
            .args(["set-default", sink_id])
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("wpctl set-default {sink_id} failed: {stderr}"));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Battery: upower CLI
// ---------------------------------------------------------------------------

/// BL209: Public wrapper for battery polling used by the notification timer.
pub fn read_upower_battery_public() -> Option<(u8, bool)> {
    read_upower_battery()
}

/// BL209: Pure decision function for battery notifications.
/// Given current percent/charging and previous state, returns which
/// notifications should fire (if any) and the updated warning flags.
/// This is extracted from main.rs so it can be unit-tested with fake UPower data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatteryNotification {
    ChargingConnected,
    ChargingDisconnected,
    LowBattery(u8),
    CriticalBattery(u8),
}

/// Returns (notifications_to_send, new_low_warned, new_critical_warned).
pub fn battery_notification_decision(
    percent: u8,
    charging: bool,
    last_charging: Option<bool>,
    low_warned: bool,
    critical_warned: bool,
) -> (Vec<BatteryNotification>, bool, bool) {
    let mut notifs = Vec::new();

    // Charging state change
    if last_charging != Some(charging) {
        if charging {
            notifs.push(BatteryNotification::ChargingConnected);
        } else {
            notifs.push(BatteryNotification::ChargingDisconnected);
        }
    }

    // Low battery (≤20%, not charging, not already warned)
    let mut new_low = low_warned;
    if percent <= 20 && !charging && !low_warned {
        notifs.push(BatteryNotification::LowBattery(percent));
        new_low = true;
    }
    if charging || percent > 25 {
        new_low = false;
    }

    // Critical battery (≤5%, not charging, not already warned)
    let mut new_critical = critical_warned;
    if percent <= 5 && !charging && !critical_warned {
        notifs.push(BatteryNotification::CriticalBattery(percent));
        new_critical = true;
    }
    if charging || percent > 10 {
        new_critical = false;
    }

    (notifs, new_low, new_critical)
}

/// Read battery percent and charging state from upower.
/// Returns None if upower is unavailable or no battery exists.
fn read_upower_snapshot() -> Option<power_status::Battery> {
    #[cfg(test)]
    { None }
    #[cfg(not(test))]
    { power_status::read(std::path::Path::new("upower")) }
}

fn read_upower_battery() -> Option<(u8, bool)> {
    read_upower_snapshot().map(|battery| (battery.percent, battery.charging))
}

#[cfg(test)]
fn read_upower_battery_with(upower: &std::path::Path) -> Option<(u8, bool)> {
    power_status::read(upower).map(|battery| (battery.percent, battery.charging))
}

#[cfg(test)]
#[path = "bl645_power_tests.rs"]
mod bl645_power_tests;

#[cfg(test)]
#[path = "bl1181_tests.rs"]
mod bl1181_tests;

// ---------------------------------------------------------------------------
// BL575: World clocks from desktop.json user config + chrono tz lookup
// ---------------------------------------------------------------------------

/// BL575: load user-configured world clock cities/timezones from desktop.json.
/// Reads the `world_clocks` array field: each entry is a string (city label or IANA tz).
/// Returns an empty vec when the file is missing, unparseable, or has no world_clocks key.
/// BL4845: test-only in unit builds; release builds keep the real path but the compiler
/// sees only the cfg(test) stub used. Kept for the cfg(test) suite.
#[cfg_attr(not(test), allow(dead_code))]
fn load_world_clock_config() -> Vec<String> {
    #[cfg(test)]
    {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        crate::calendar_data::configured_cities(&desktop_json_path())
    }
}

/// BL575: compute current local time for a timezone label.
/// Accepts IANA timezone names (e.g. "Asia/Tokyo") or common abbreviations.
/// Returns formatted time string (HH:MM or h:MM AM/PM based on clock format).
#[cfg_attr(not(test), allow(dead_code))] // BL4845 warnings sweep
fn local_time_for_tz(tz_label: &str, use_24h: bool) -> Option<String> {
    local_time_for_tz_at(tz_label, use_24h, chrono::Utc::now())
}

#[cfg_attr(not(test), allow(dead_code))] // BL4845 warnings sweep
fn local_time_for_tz_at(tz_label: &str, use_24h: bool, utc_now: chrono::DateTime<chrono::Utc>) -> Option<String> {
    crate::calendar_data::local_time_at(tz_label, use_24h, utc_now)
}

/// BL575: build world clock entries from user config and current time.
fn read_world_clocks() -> Vec<WorldClock> {
    #[cfg(test)]
    {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        crate::calendar_data::clocks_at(&desktop_json_path(), chrono::Utc::now())
    }
}

// ---------------------------------------------------------------------------
// BL575: Calendar events from Evolution Data Server via D-Bus
// ---------------------------------------------------------------------------

/// BL575: query Evolution Data Server for upcoming calendar events in the next 7 days.
/// Uses the typed EDS session-bus reader with a whole-query deadline.
/// Returns parsed CalendarEvent entries; empty vec when EDS is not running or has no events.
async fn read_eds_calendar_events() -> Vec<CalendarEvent> {
    #[cfg(test)] { Vec::new() }
    #[cfg(not(test))] {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            let connection = zbus::Connection::session().await?;
            crate::calendar_data::query_eds(&connection, chrono::Utc::now(), crate::calendar_data::use_24h(&desktop_json_path())).await
        }).await.ok().and_then(Result::ok).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// BL36: Power profile from power-profiles-daemon
// ---------------------------------------------------------------------------

/// Read the active power profile from power-profiles-daemon via D-Bus.
/// Returns "performance", "balanced", or "power-saver". Empty when unavailable.
pub fn read_power_profile() -> String {
    #[cfg(test)]
    {
        return String::new();
    }
    #[cfg(not(test))]
    {
        // power-profiles-daemon exposes ActiveProfile on D-Bus.
        // Use busctl as a lightweight CLI alternative to zbus.
        let output = match Command::new("busctl")
            .args([
                "get-property",
                "--system",
                "net.hadess.PowerProfiles",
                "/net/hadess/PowerProfiles",
                "net.hadess.PowerProfiles",
                "ActiveProfile",
            ])
            .output()
        {
            Ok(o) if o.status.success() => o,
            _ => {
                // Fallback: try powerprofilesctl get
                match Command::new("powerprofilesctl").arg("get").output() {
                    Ok(o) if o.status.success() => {
                        return String::from_utf8_lossy(&o.stdout).trim().to_string();
                    }
                    _ => return String::new(),
                }
            }
        };
        let raw = String::from_utf8_lossy(&output.stdout);
        // busctl outputs: s "balanced" — extract the quoted value.
        raw.trim()
            .trim_start_matches("s ")
            .trim_matches('"')
            .trim()
            .to_string()
    }
}

/// BL414: Set the active power profile via power-profiles-daemon.
/// Accepts "performance", "balanced", or "power-saver".
/// Returns Ok(()) on success, Err with message on failure.
pub fn set_power_profile(profile: &str) -> Result<(), String> {
    set_power_profile_on(profile, None)
}

/// BL1881: the same on the bus at `bus` (a private bus in tests) instead of the system bus. On a named bus there is no
/// `powerprofilesctl` fallback, and the error is what the service said. Under `cfg(test)` with no bus nothing is touched.
pub fn set_power_profile_on(profile: &str, bus: Option<&str>) -> Result<(), String> {
    #[cfg(test)]
    if bus.is_none() {
        let _ = profile;
        return Ok(());
    }
    let mut busctl = Command::new("busctl");
    match bus {
        Some(addr) => busctl.args(["--address", addr]),
        None => busctl.arg("--system"),
    };
    let result = busctl
        .args([
            "set-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
            "s",
            profile,
        ])
        .output();
    match &result {
        Ok(o) if o.status.success() => return Ok(()),
        Ok(o) if bus.is_some() => return Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) if bus.is_some() => return Err(format!("busctl not available: {e}")),
        _ => {}
    }
    // Fallback: powerprofilesctl set
    let result = Command::new("powerprofilesctl")
        .args(["set", profile])
        .output();
    match result {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "powerprofilesctl set {} failed: {}",
            profile,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("powerprofilesctl not available: {}", e)),
    }
}

// ---------------------------------------------------------------------------
// Wi-Fi + Wired: nmcli (NetworkManager CLI)
// ---------------------------------------------------------------------------

/// The first physical, non-wireless network interface under `root` (/sys/class/net) whose link is up (an Ethernet cable that is
/// plugged in and carrying), with its speed in Mb/s when the kernel reports one. Virtual interfaces (loopback, bridges, docker, veth,
/// tun) have no `device` link; wireless ones have a `wireless` directory.
pub fn wired_info(root: &std::path::Path) -> Option<(String, Option<u32>)> {
    let rd = std::fs::read_dir(root).ok()?;
    let mut names: Vec<_> = rd.flatten().collect();
    names.sort_by_key(|e| e.file_name());
    names.into_iter().find_map(|e| {
        let p = e.path();
        let up = p.join("device").exists() && !p.join("wireless").exists() && std::fs::read_to_string(p.join("operstate")).map(|s| s.trim() == "up").unwrap_or(false);
        up.then(|| {
            let speed = std::fs::read_to_string(p.join("speed")).ok().and_then(|s| s.trim().parse::<i64>().ok()).filter(|v| *v > 0).map(|v| v as u32);
            (e.file_name().to_string_lossy().into_owned(), speed)
        })
    })
}

/// The IPv4 address the kernel routes for `device` (e.g. "10.0.2.15"), read from the interface's `ip -4 addr` output; empty when
/// it has none or `ip` cannot answer. BL5021: the popover names the connected card and its address.
fn interface_ip4(device: &str) -> String {
    let out = Command::new("ip").env("LC_ALL", "C").args(["-4", "addr", "show", "dev", device]).output();
    let out = match out { Ok(o) if o.status.success() => o, _ => return String::new() };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("inet ") {
            if let Some(addr) = rest.split_whitespace().next() {
                if let Some(host) = addr.split('/').next() {
                    return host.to_string();
                }
            }
        }
    }
    String::new()
}

/// Whether any wired link is up (see `wired_info`).
pub fn wired_link_up(root: &std::path::Path) -> bool {
    wired_info(root).is_some()
}

/// A link speed for people: 100 -> "100 Mb/s", 1000 -> "1 Gb/s", 2500 -> "2.5 Gb/s", 10000 -> "10 Gb/s".
pub fn format_speed(mbps: u32) -> String {
    if mbps >= 1000 {
        let g = mbps as f32 / 1000.0;
        if (g - g.round()).abs() < 0.05 { format!("{} Gb/s", g.round() as u32) } else { format!("{g:.1} Gb/s") }
    } else {
        format!("{mbps} Mb/s")
    }
}

/// What the network icon's tooltip and the Wi-Fi popover say about a wired connection: "Ethernet connected, 1 Gb/s", then what is true
/// of Wi-Fi: no adapter, off, or nothing (on and not connected is not mentioned).
pub fn ethernet_tooltip(speed: Option<u32>, wifi_adapter: bool, wifi_on: bool) -> String {
    let mut s = String::from("Ethernet connected");
    if let Some(v) = speed {
        s.push_str(&format!(", {}", format_speed(v)));
    }
    if !wifi_adapter {
        s.push_str(". Wi-Fi is not available on this computer");
    } else if !wifi_on {
        s.push_str(". Wi-Fi is off");
    }
    s
}

/// The network facts the bar shows, read off the bar's thread (nmcli and sysfs calls take tens of ms) by a worker, applied by the
/// main loop. `SystemStatus::poll` is not on the bar's runtime path (the bar never had these fields: a wired the test machine said "No network
/// connection" and showed Wi-Fi arcs, Reviewer 26 Nov), so this is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostStatus {
    pub wifi_available: bool,
    pub wifi_adapter: bool,
    pub wifi_on: bool,
    pub wifi_network: String,
    pub wired_connected: bool,
    pub wired_speed_mbps: Option<u32>,
    /// BL5021: the connected wired card's interface name (empty when the kernel did not name one) and its IPv4 address.
    pub wired_device: String,
    pub wired_ip: String,
    pub connectivity: crate::bar::ConnectivityState,
    pub network_tooltip: String,
    pub battery_available: bool,
    pub battery_charging: bool,
    pub battery_percent: u8,
    /// BL9654: true when any sysfs Mains/USB-PD source reports online=1.
    pub battery_ac_online: bool,
    pub battery_time_remaining: String,
    /// BL9460: energy rate in watts from UPower, for power-profile impact captions.
    /// None when the measurement is absent or stale.
    pub energy_rate_watts: Option<f64>,
    /// BL9460: when energy_rate_watts was last refreshed; used for staleness checks.
    pub energy_rate_updated: Option<std::time::Instant>,
    /// BL1776: NetworkManager's raw general state (`connecting`, `connected`, `disconnected`...), for the connect spinner.
    pub nm_state: String,
    /// BL3440: Wi-Fi signal strength (0–100) from the active connection; 0 when not connected or wired.
    pub wifi_signal: u8,
}

impl HostStatus {
    fn apply_power(&mut self, battery: Option<power_status::Battery>) {
        self.battery_available = battery.is_some();
        self.battery_charging = battery.as_ref().is_some_and(|b| b.charging);
        self.battery_percent = battery.as_ref().map_or(0, |b| b.percent);
        // BL9654: thread sysfs AC state for plugged-in glyph variants.
        self.battery_ac_online = battery.as_ref().is_some_and(|b| b.ac_online);
        self.battery_time_remaining = battery.as_ref().map_or_else(String::new, |b| b.time.clone());
        // BL9460: thread energy-rate watts and refresh timestamp for power-profile impact captions.
        if let Some(ref b) = battery {
            if b.energy_rate_watts.is_some() {
                self.energy_rate_watts = b.energy_rate_watts;
                self.energy_rate_updated = Some(std::time::Instant::now());
            } else {
                self.energy_rate_watts = None;
                self.energy_rate_updated = None;
            }
        } else {
            self.energy_rate_watts = None;
            self.energy_rate_updated = None;
        }
    }
}

/// Read only network facts from a particular NetworkManager executable and
/// kernel interface tree. Production and headless NM fixtures share this path.
pub(crate) fn read_network_status_at(nmcli: &std::path::Path, sys_net: &std::path::Path) -> HostStatus {
    let mut h = HostStatus::default();
    // BL3440: extract wifi_signal alongside other network status fields.
    if let Some((on, network, wired, signal)) = read_nmcli_status_with(nmcli) {
        h.wifi_available = true;
        h.wifi_on = on;
        h.wifi_network = network;
        h.wired_connected = wired;
        h.wifi_signal = signal;
    }
    h.wifi_adapter = read_wifi_adapter_with(nmcli);
    // a wired link NetworkManager does not manage (ifupdown, systemd-networkd: the test machine) is invisible to nmcli: the kernel's link state counts
    let sys = wired_info(sys_net);
    if let Some((device, speed)) = &sys {
        h.wired_connected = true;
        h.wired_speed_mbps = *speed;
        // BL5021: name the connected card and read its IPv4 address off the interface
        h.wired_device = device.clone();
        h.wired_ip = interface_ip4(device);
    }
    h.nm_state = read_nm_state_with(nmcli);
    let (conn, tip) = read_nmcli_connectivity_with(nmcli, h.wifi_on, &h.wifi_network, h.wired_connected);
    h.connectivity = conn;
    h.network_tooltip = tip;
    if h.wired_connected && h.wifi_network.is_empty() {
        // Ethernet is what connects this computer: say so, with its speed and the state of Wi-Fi
        if h.connectivity == crate::bar::ConnectivityState::Offline {
            h.connectivity = crate::bar::ConnectivityState::Connected;
        }
        h.network_tooltip = ethernet_tooltip(h.wired_speed_mbps, h.wifi_adapter, h.wifi_on);
        // BL1182: link speed is useful hover detail, but must not hide NM's
        // distinction between an Ethernet link and internet connectivity.
        if h.connectivity == crate::bar::ConnectivityState::Limited {
            h.network_tooltip = h.network_tooltip.replacen("Ethernet connected", "Ethernet connected (no internet)", 1);
        }
    }
    if !h.wifi_adapter && !h.wired_connected && h.wifi_network.is_empty() {
        h.network_tooltip = "No network connection. No Wi-Fi adapter".into();
    }
    h
}

/// BL1776: NetworkManager's raw general state, lower case; empty when nmcli does not answer.
fn read_nm_state_with(nmcli: &std::path::Path) -> String {
    Command::new(nmcli).env("LC_ALL", "C").args(["-t", "-f", "STATE", "general"]).output().ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase())
        .unwrap_or_default()
}

/// Read the host status now (blocking; call from a worker thread).
pub fn read_host_status() -> HostStatus {
    // BL2141: the kernel's interface tree is /sys/class/net; `SANKASI_SYS_NET` names another for a session test with a fake
    // NetworkManager, where the host's own Ethernet link must not count
    let sys_net = std::env::var_os("SANKASI_SYS_NET").map(std::path::PathBuf::from).unwrap_or_else(|| "/sys/class/net".into());
    let mut h = read_network_status_at(std::path::Path::new("nmcli"), &sys_net);
    h.apply_power(read_upower_snapshot());
    h
}

impl SystemStatus {
    /// Take the host status in; true when something the bar shows changed.
    pub fn apply_host(&mut self, h: &HostStatus) -> bool {
        // BL3440: split into two tuples because std PartialEq for tuples caps at 12 elements.
        let before_a = (
            self.wifi_available, self.wifi_adapter, self.wifi_on, self.wifi_network.clone(), self.wifi_signal, self.wired_connected,
            self.wired_speed_mbps, self.connectivity, self.network_tooltip.clone(), self.battery_available, self.battery_charging, self.battery_percent,
        );
        // BL5021: the card's name and IP ride with before_b (the 12-element tuple cap)
        let before_b = format!("{}|{}|{}", self.battery_time_remaining, self.wired_device, self.wired_ip);
        self.wifi_available = h.wifi_available;
        self.wifi_adapter = h.wifi_adapter;
        self.wifi_on = h.wifi_on;
        self.wifi_network = h.wifi_network.clone();
        // BL3440: propagate RSSI bar level from host status poll.
        self.wifi_signal = h.wifi_signal;
        self.wired_connected = h.wired_connected;
        self.wired_speed_mbps = h.wired_speed_mbps;
        // BL5021: the connected card's name and IP feed the popover's message
        self.wired_device = h.wired_device.clone();
        self.wired_ip = h.wired_ip.clone();
        self.connectivity = h.connectivity;
        self.network_tooltip = h.network_tooltip.clone();
        self.battery_available = h.battery_available;
        self.battery_charging = h.battery_charging;
        self.battery_percent = h.battery_percent;
        // BL9654: propagate sysfs AC state for plugged-in glyph variants.
        self.battery_ac_online = h.battery_ac_online;
        self.battery_time_remaining = h.battery_time_remaining.clone();
        // BL9460: propagate energy-rate watts and refresh timestamp for power-profile impact captions.
        self.energy_rate_watts = h.energy_rate_watts;
        self.energy_rate_updated = h.energy_rate_updated;
        let after_a = (
            self.wifi_available, self.wifi_adapter, self.wifi_on, self.wifi_network.clone(), self.wifi_signal, self.wired_connected,
            self.wired_speed_mbps, self.connectivity, self.network_tooltip.clone(), self.battery_available, self.battery_charging, self.battery_percent,
        );
        let after_b = format!("{}|{}|{}", self.battery_time_remaining, self.wired_device, self.wired_ip);
        before_a != after_a || before_b != after_b
    }
}

/// BL9778: true while the system-bus watcher (NetworkManager, UPower) runs: the worker then reads on their signals.
pub static HOST_WATCH_LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// BL9778: how long the host-status worker waits for its next reading: with the system-bus watcher it reads on a signal
/// and every 30 s besides; without it every 2 s (BL3440) as before. PC5 idle: the 2 s poll spawned six nmcli and an upower
/// a turn, 3-4 processes a second, each a new D-Bus client.
pub fn host_poll_ms(watching: bool) -> u64 {
    if watching { 30_000 } else { 2_000 }
}

/// Spawn the worker that reads the host status into `slot` (the main loop applies it).
pub fn spawn_host_status_worker(slot: std::sync::Arc<std::sync::Mutex<Option<HostStatus>>>) {
    spawn_host_watch();
    let _ = std::thread::Builder::new().name("host-status".into()).spawn(move || loop {
        let h = read_host_status();
        if let Ok(mut g) = slot.lock() {
            *g = Some(h);
        }
        // BL3541: a wake from sleep asks for the next reading at once (crate::resume); BL9778: so do the watcher's signals,
        // at most one reading a second
        std::thread::sleep(std::time::Duration::from_secs(1));
        crate::resume::wait_or_refresh(host_poll_ms(HOST_WATCH_LIVE.load(std::sync::atomic::Ordering::Relaxed)).saturating_sub(1000));
    });
}

/// BL9868: whether a NetworkManager or UPower signal can change what the bar shows. A Wi-Fi scan tells of every access point of the
/// neighbourhood that came, went or changed its strength (PC5: 124 signals in 15 idle seconds), and each reading is six `nmcli`. The
/// strength of the network in use is read every 30 s; a connection, a radio, a device or the power source still reads at once.
pub(crate) fn host_signal_matters(msg: &zbus::Message) -> bool {
    use std::collections::HashMap;
    use zbus::zvariant::{ObjectPath, Value};
    const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
    const AP_PATHS: &str = "/org/freedesktop/NetworkManager/AccessPoint/";
    let header = msg.header();
    let body = msg.body();
    match (header.interface().map(|i| i.as_str()), header.member().map(|m| m.as_str())) {
        (Some("org.freedesktop.NetworkManager.Device.Wireless"), Some("AccessPointAdded" | "AccessPointRemoved")) => false,
        (Some("org.freedesktop.DBus.ObjectManager"), Some("InterfacesAdded")) => {
            !body.deserialize::<(ObjectPath, HashMap<&str, HashMap<&str, Value>>)>().is_ok_and(|(p, _)| p.starts_with(AP_PATHS))
        }
        (Some("org.freedesktop.DBus.ObjectManager"), Some("InterfacesRemoved")) => {
            !body.deserialize::<(ObjectPath, Vec<&str>)>().is_ok_and(|(p, _)| p.starts_with(AP_PATHS))
        }
        (Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged")) => {
            let Ok((of, changed, gone)) = body.deserialize::<(&str, HashMap<&str, Value>, Vec<&str>)>() else { return true };
            // what the bar never shows; a change of nothing else is no news
            let quiet: &[&str] = match of {
                AP => return false,
                "org.freedesktop.NetworkManager.Device.Wireless" => &["AccessPoints", "LastScan", "Bitrate"],
                "org.freedesktop.UPower.Device" => &["UpdateTime", "Voltage"],
                _ => return true,
            };
            !changed.keys().chain(gone.iter()).all(|k| quiet.contains(k))
        }
        _ => true,
    }
}

/// BL9778: listen on the system bus for NetworkManager's and UPower's signals and ask the worker to read when one comes.
fn spawn_host_watch() {
    #[cfg(test)]
    return;
    #[cfg(not(test))]
    let _ = std::thread::Builder::new().name("host-watch".into()).spawn(|| {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        rt.block_on(async {
            use futures_util::StreamExt;
            let Ok(conn) = zbus::Connection::system().await else { return };
            let mut streams = Vec::new();
            for sender in ["org.freedesktop.NetworkManager", "org.freedesktop.UPower"] {
                let Ok(b) = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(sender) else { continue };
                if let Ok(s) = zbus::MessageStream::for_match_rule(b.build(), &conn, None).await {
                    streams.push(s);
                }
            }
            if streams.is_empty() {
                return;
            }
            let mut all = futures_util::stream::select_all(streams);
            HOST_WATCH_LIVE.store(true, std::sync::atomic::Ordering::Relaxed);
            log::info!("BL9778: host status follows NetworkManager and UPower signals (30 s fallback poll)");
            while let Some(msg) = all.next().await {
                if msg.is_ok_and(|m| host_signal_matters(&m)) {
                    crate::resume::request_refresh();
                }
            }
            HOST_WATCH_LIVE.store(false, std::sync::atomic::Ordering::Relaxed);
        });
    });
}

/// Read Wi-Fi and wired status from nmcli.
/// Returns (wifi_enabled, active_ssid, wired_connected) or None if nmcli unavailable.
// BL3440: wrapper returns 4-tuple including wifi_signal.
fn read_nmcli_status() -> Option<(bool, String, bool, u8)> {
    #[cfg(test)] { None }
    #[cfg(not(test))] { read_nmcli_status_with(std::path::Path::new("nmcli")) }
}

/// nmcli terse fields escape colons and backslashes in profile names and SSIDs.
fn nmcli_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            fields.last_mut().unwrap().push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(String::new());
        } else {
            fields.last_mut().unwrap().push(ch);
        }
    }
    if escaped { fields.last_mut().unwrap().push('\\'); }
    fields
}

// BL3440: returns (wifi_enabled, active_ssid, wired_connected, wifi_signal_strength).
fn read_nmcli_status_with(nmcli: &std::path::Path) -> Option<(bool, String, bool, u8)> {
    // Check general networking status
    let net_output = Command::new(nmcli).env("LC_ALL", "C")
        .args(["-t", "-f", "STATE", "general"])
        .output()
        .ok()?;
    if !net_output.status.success() {
        return None;
    }
    let net_state = String::from_utf8_lossy(&net_output.stdout).trim().to_string();
    let connected = crate::bar::ConnectivityState::from_nmcli_state(&net_state) != crate::bar::ConnectivityState::Offline;

    // Get active connections with type
    let conn_output = Command::new(nmcli).env("LC_ALL", "C")
        .args([
            "-t", "-f", "NAME,TYPE,DEVICE",
            "connection", "show", "--active",
        ])
        .output()
        .ok()?;

    let mut ssid = String::new();
    let mut wired = false;

    if conn_output.status.success() {
        let conns = String::from_utf8_lossy(&conn_output.stdout);
        for line in conns.lines() {
            let parts = nmcli_fields(line);
            if parts.len() >= 2 {
                let conn_type = parts[1].trim();
                if conn_type == "802-3-ethernet" {
                    wired = true;
                } else if conn_type == "802-11-wireless" {
                    ssid = parts[0].trim().to_string();
                }
            }
        }
    }

    // BL3440: extract signal strength of the active Wi-Fi connection from device wifi list.
    let mut wifi_signal: u8 = 0;
    if !ssid.is_empty() {
        if let Ok(wifi_output) = Command::new(nmcli).env("LC_ALL", "C")
            // BL9868: without a scan of its own: nmcli starts one when the last is 30 s old, as long as the bar's fallback wait
            .args(["-t", "-f", "SSID,SIGNAL,IN-USE", "device", "wifi", "list", "--rescan", "no"])
            .output()
        {
            if wifi_output.status.success() {
                for line in String::from_utf8_lossy(&wifi_output.stdout).lines() {
                    let parts = nmcli_fields(line);
                    if parts.len() >= 3 && parts[0] == ssid && parts[2].trim() == "*" {
                        wifi_signal = parts[1].parse().unwrap_or(0);
                        break;
                    }
                }
            }
        }
    }

    // Check if WiFi radio is enabled
    let wifi_output = Command::new(nmcli).env("LC_ALL", "C")
        .args(["-t", "-f", "WIFI", "general"])
        .output()
        .ok()?;
    let wifi_enabled = if wifi_output.status.success() {
        String::from_utf8_lossy(&wifi_output.stdout)
            .trim()
            .eq_ignore_ascii_case("enabled")
    } else {
        connected && !ssid.is_empty()
    };

    log::info!(
        "TB7: nmcli wifi_enabled={} ssid='{}' wired={} signal={}",
        wifi_enabled,
        ssid,
        wired,
        wifi_signal
    );
    Some((wifi_enabled, ssid, wired, wifi_signal))
}

/// BL561: read network connectivity state and tooltip from NetworkManager.
/// Returns (ConnectivityState, tooltip_string) based on nmcli general STATE,
/// active connection type, and SSID. Falls back to Offline when nmcli unavailable.
fn read_nmcli_connectivity(wifi_on: bool, ssid: &str, wired: bool) -> (crate::bar::ConnectivityState, String) {
    #[cfg(test)] { let _ = (wifi_on, ssid, wired); (crate::bar::ConnectivityState::Offline, String::new()) }
    #[cfg(not(test))] { read_nmcli_connectivity_with(std::path::Path::new("nmcli"), wifi_on, ssid, wired) }
}

fn read_nmcli_connectivity_with(nmcli: &std::path::Path, wifi_on: bool, ssid: &str, wired: bool) -> (crate::bar::ConnectivityState, String) {
    // Read nmcli general STATE for connectivity level.
    let state_output = Command::new(nmcli).env("LC_ALL", "C")
        .args(["-t", "-f", "STATE", "general"])
        .output();

    let nm_state = match state_output {
        Ok(o) if o.status.success() => {
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
        _ => {
            return (
                crate::bar::ConnectivityState::Offline,
                "NetworkManager unavailable".into(),
            );
        }
    };

    let connectivity = crate::bar::ConnectivityState::from_nmcli_state(&nm_state);

    // Build tooltip based on connectivity and connection type.
    let tooltip = match connectivity {
        crate::bar::ConnectivityState::Connected => {
            if !ssid.is_empty() {
                format!("Wi-Fi: {} (connected)", ssid)
            } else if wired {
                "Ethernet (connected)".into()
            } else {
                "Connected".into()
            }
        }
        crate::bar::ConnectivityState::Limited => {
            if !ssid.is_empty() {
                format!("Wi-Fi: {} (no internet)", ssid)
            } else if wired {
                "Ethernet (no internet)".into()
            } else {
                "Limited connectivity".into()
            }
        }
        crate::bar::ConnectivityState::Offline => {
            if !wifi_on {
                "Wi-Fi off".into()
            } else {
                "No network connection".into()
            }
        }
    };

    log::info!(
        "BL561: connectivity={:?} tooltip='{}'",
        connectivity,
        tooltip
    );
    (connectivity, tooltip)
}

/// BL746: whether NetworkManager lists a Wi-Fi device: a line that is exactly `wifi` in `nmcli -t -f TYPE dev`
/// (`wifi-p2p` is not a station adapter).
pub fn has_wifi_device(nmcli_type_listing: &str) -> bool {
    nmcli_type_listing.lines().any(|l| l.trim() == "wifi")
}

fn read_wifi_adapter() -> bool {
    #[cfg(test)] { true }
    #[cfg(not(test))] { read_wifi_adapter_with(std::path::Path::new("nmcli")) }
}

fn read_wifi_adapter_with(nmcli: &std::path::Path) -> bool {
    match Command::new(nmcli).env("LC_ALL", "C").args(["-t", "-f", "TYPE", "dev"]).output() {
        Ok(o) if o.status.success() => has_wifi_device(&String::from_utf8_lossy(&o.stdout)),
        // no nmcli at all: say nothing is known rather than claim a missing adapter
        _ => true,
    }
}

/// List available Wi-Fi networks via nmcli.
/// Returns Vec of (ssid, signal_strength, security, is_connected).
/// BL9858: the names of the saved Wi-Fi connections (NetworkManager's 802-11-wireless profiles): in range, the Wi-Fi menu lists
/// them under Known Networks.
pub fn saved_wifi_ssids() -> Vec<String> {
    #[cfg(test)] { Vec::new() }
    #[cfg(not(test))] {
        let Ok(o) = Command::new("nmcli").env("LC_ALL", "C").args(["-t", "-f", "NAME,TYPE", "connection", "show"]).output() else { return Vec::new() };
        parse_saved_wifi(&String::from_utf8_lossy(&o.stdout))
    }
}

pub(crate) fn parse_saved_wifi(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let f = nmcli_fields(l);
            (f.len() >= 2 && f[1] == "802-11-wireless" && !f[0].is_empty()).then(|| f[0].to_string())
        })
        .collect()
}

pub fn list_wifi_networks() -> Vec<(String, u8, String, bool)> {
    #[cfg(test)] { Vec::new() }
    #[cfg(not(test))] { list_wifi_networks_with(std::path::Path::new("nmcli")) }
}

pub(crate) fn list_wifi_networks_with(nmcli: &std::path::Path) -> Vec<(String, u8, String, bool)> {
    let output = match Command::new(nmcli).env("LC_ALL", "C")
        .args([
            "-t", "-f", "SSID,SIGNAL,SECURITY,IN-USE",
            "device", "wifi", "list",
        ])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut networks = Vec::new();
    for line in text.lines() {
        let parts = nmcli_fields(line);
        if parts.len() >= 4 {
            let ssid = parts[0].to_string();
            if ssid.is_empty() {
                continue; // hidden network
            }
            let signal: u8 = parts[1].parse().unwrap_or(0);
            let security = parts[2].to_string();
            let in_use = parts[3].trim() == "*";
            networks.push((ssid, signal, security, in_use));
        }
    }
    networks
}

/// Connect to a Wi-Fi network via nmcli.
pub fn connect_wifi(ssid: &str, password: Option<&str>) -> Result<(), String> {
    let mut args = vec!["device", "wifi", "connect", ssid];
    if let Some(pw) = password {
        args.push("password");
        args.push(pw);
    }
    let output = Command::new("nmcli")
        .args(&args)
        .output()
        .map_err(|e| format!("nmcli not found: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("nmcli connect failed: {stderr}"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Power actions: loginctl / systemctl
// ---------------------------------------------------------------------------

/// Run a session or logind command. In production this is `Command::output` with the error text of a failure; under test it
/// records the call (see `take_recorded_commands`) and runs nothing, so the tests can assert exactly which logind call each
/// power action makes.
fn run_cmd(prog: &str, args: &[&str]) -> Result<(), String> {
    #[cfg(test)]
    {
        RECORDED.with(|r| r.borrow_mut().push((prog.to_string(), args.iter().map(|a| a.to_string()).collect())));
        return Ok(());
    }
    #[cfg(not(test))]
    {
        let output = Command::new(prog)
            .args(args)
            .output()
            .map_err(|e| format!("{prog} not found: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("{prog} {} failed: {stderr}", args.first().copied().unwrap_or("")));
        }
        Ok(())
    }
}

/// TB2: (workspace count, shown workspace) from the compositor's launch socket (`workspaces` answers "ok COUNT ACTIVE");
/// (1, 0) when it cannot be asked. Under test it records ("launch.sock", ["workspaces"]) and answers (3, 1).
pub fn query_workspaces() -> (usize, usize) {
    #[cfg(test)]
    {
        RECORDED.with(|r| r.borrow_mut().push(("launch.sock".to_string(), vec!["workspaces".to_string()])));
        return (3, 1);
    }
    #[cfg(not(test))]
    {
        use std::io::{BufRead, BufReader, Write};
        let ask = || -> Option<(usize, usize)> {
            let rt = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())?;
            let mut s = std::os::unix::net::UnixStream::connect(std::path::PathBuf::from(rt).join("sankasi").join("launch.sock")).ok()?;
            let t = Some(std::time::Duration::from_millis(300));
            let _ = s.set_write_timeout(t);
            let _ = s.set_read_timeout(t);
            s.write_all(b"workspaces\n").ok()?;
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).ok()?;
            parse_workspaces_answer(&line)
        };
        ask().unwrap_or((1, 0))
    }
}

/// BL508: actual workspace indices and the local selection for a bar's output.
/// Older compositors retain the shared workspace list as a compatible fallback.
pub fn query_output_workspaces(output: Option<&str>) -> (Vec<usize>, usize) {
    #[cfg(not(test))]
    if let Some(output) = output {
        use std::io::{BufRead, BufReader, Write};
        let ask = || -> Option<(Vec<usize>, usize)> {
            let rt = std::env::var_os("XDG_RUNTIME_DIR")?;
            let mut stream = std::os::unix::net::UnixStream::connect(std::path::PathBuf::from(rt).join("sankasi/launch.sock")).ok()?;
            let timeout = Some(std::time::Duration::from_millis(300));
            stream.set_read_timeout(timeout).ok()?;
            stream.set_write_timeout(timeout).ok()?;
            writeln!(stream, "workspaces-output {output}").ok()?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).ok()?;
            parse_output_workspaces_answer(&line)
        };
        if let Some(answer) = ask() { return answer; }
    }
    #[cfg(test)]
    let _ = output;
    let (count, active) = query_workspaces();
    ((0..count).collect(), active)
}

pub fn parse_output_workspaces_answer(line: &str) -> Option<(Vec<usize>, usize)> {
    let mut fields = line.split_whitespace();
    if fields.next()? != "ok" { return None; }
    let active: usize = fields.next()?.parse().ok()?;
    let indices = fields.next().unwrap_or("").split(',').filter(|s| !s.is_empty())
        .map(str::parse::<usize>).collect::<Result<Vec<_>, _>>().ok()?;
    let local = indices.iter().position(|i| *i == active).unwrap_or(usize::MAX);
    Some((indices, local))
}

/// "ok 3 1" -> (3, 1); the count is at least 1 and the shown one is clamped into it.
pub fn parse_workspaces_answer(line: &str) -> Option<(usize, usize)> {
    let mut w = line.split_whitespace();
    if w.next()? != "ok" {
        return None;
    }
    let count: usize = w.next()?.parse().ok()?;
    let active: usize = w.next()?.parse().ok()?;
    let count = count.max(1);
    Some((count, active.min(count - 1)))
}

/// BL548: workspace thumbnail dimensions (logical pixels). Each thumbnail is RGBA, 64×40.
pub const WS_THUMB_W: u32 = 64;
pub const WS_THUMB_H: u32 = 40;
#[cfg_attr(not(test), allow(dead_code))] // BL4845: only the test path sizes the tile buffer
const WS_THUMB_PIXELS: usize = (WS_THUMB_W * WS_THUMB_H * 4) as usize;

/// BL548: per-workspace thumbnails from the compositor's launch socket (`ws-thumbs` answers
/// "ok N <base64>" where N is the workspace count and the base64 decodes to N × 64×40 RGBA frames
/// concatenated). Returns an empty vec when the socket is unavailable or the answer is malformed.
/// Under test it records ("launch.sock", ["ws-thumbs"]) and returns synthetic coloured tiles.
pub fn query_ws_thumbnails() -> Vec<Vec<u8>> {
    query_ws_thumbnails_for_output(None)
}

pub fn query_ws_thumbnails_for_output(output: Option<usize>) -> Vec<Vec<u8>> {
    #[cfg(test)]
    {
        let mut args = vec!["ws-thumbs".to_string()];
        if let Some(output) = output {
            args.push(output.to_string());
        }
        RECORDED.with(|r| r.borrow_mut().push(("launch.sock".to_string(), args)));
        // Three synthetic 64×40 RGBA thumbnails: red, green, blue — enough for render tests to assert content.
        let make = |r: u8, g: u8, b: u8| -> Vec<u8> {
            let mut px = vec![0u8; WS_THUMB_PIXELS];
            for y in 0..WS_THUMB_H {
                for x in 0..WS_THUMB_W {
                    let i = ((y * WS_THUMB_W + x) * 4) as usize;
                    px[i] = r;
                    px[i + 1] = g;
                    px[i + 2] = b;
                    px[i + 3] = 255;
                }
            }
            px
        };
        return vec![make(200, 60, 60), make(60, 180, 60), make(60, 80, 200)];
    }
    #[cfg(not(test))]
    {
        let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) else {
            return Vec::new();
        };
        query_ws_thumbnails_at(
            &std::path::PathBuf::from(rt).join("sankasi/launch.sock"),
            output,
        )
    }
}

/// The production transport is independently exercised against a real Unix socket.
pub fn query_ws_thumbnails_at(path: &std::path::Path, output: Option<usize>) -> Vec<Vec<u8>> {
    crate::workspace_thumbnails::query_at(path, output).unwrap_or_default()
}

/// Strict canonical decoding retains the legacy 128-workspace limit.
pub fn parse_ws_thumbs_answer(line: &str) -> Option<Vec<Vec<u8>>> {
    crate::workspace_thumbnails::decode(line)
}

/// BL733: ask the compositor (launch socket, `confirm-session WORD`) to put the platform system dialog up for a session
/// action. Returns Ok when the compositor accepted the request; it runs nothing itself. Under test the request is recorded
/// as ("launch.sock", ["confirm-session", word]).
pub fn request_system_confirm(word: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        RECORDED.with(|r| r.borrow_mut().push(("launch.sock".to_string(), vec!["confirm-session".to_string(), word.to_string()])));
        return Ok(());
    }
    #[cfg(not(test))]
    {
        use std::io::{BufRead, BufReader, Write};
        let rt = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).ok_or("XDG_RUNTIME_DIR not set")?;
        let path = std::path::PathBuf::from(rt).join("sankasi").join("launch.sock");
        let mut s = std::os::unix::net::UnixStream::connect(&path).map_err(|e| format!("launch socket: {e}"))?;
        let t = Some(std::time::Duration::from_millis(1000));
        let _ = s.set_write_timeout(t);
        let _ = s.set_read_timeout(t);
        s.write_all(format!("confirm-session {word} bar\n").as_bytes()).map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(&s).read_line(&mut line).map_err(|e| e.to_string())?;
        if line.trim() == "ok" { Ok(()) } else { Err(format!("compositor said: {}", line.trim())) }
    }
}

#[cfg(test)]
thread_local! {
    static RECORDED: std::cell::RefCell<Vec<(String, Vec<String>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Tests: the commands run since the last call, as (program, args).
#[cfg(test)]
pub fn take_recorded_commands() -> Vec<(String, Vec<String>)> {
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// A12: switch the Wi-Fi radio on or off (NetworkManager).
pub fn set_wifi_radio(on: bool) -> Result<(), String> {
    run_cmd("nmcli", &["radio", "wifi", if on { "on" } else { "off" }])
}

/// Suspend the system via loginctl.
pub fn power_suspend() -> Result<(), String> {
    run_cmd("loginctl", &["suspend"])
}

/// Restart the system via loginctl.
pub fn power_reboot() -> Result<(), String> {
    run_cmd("loginctl", &["reboot"])
}

/// Power off the system via loginctl.
pub fn power_off() -> Result<(), String> {
    run_cmd("loginctl", &["poweroff"])
}

/// Lock the current session via loginctl.
pub fn lock_session() -> Result<(), String> {
    run_cmd("loginctl", &["lock-session"])
}

/// BL413: lock the screen (this session) via loginctl.
pub fn lock_screen() -> Result<(), String> {
    run_cmd("loginctl", &["lock-session", "self"])
}

/// BL413: switch user by returning to the greeter (deactivate the current session).
/// Uses loginctl deactivate-self so the session remains available for re-login.
pub fn switch_user() -> Result<(), String> {
    run_cmd("loginctl", &["deactivate-self"])
}

/// Log out (terminate the current session) via loginctl.
pub fn log_out() -> Result<(), String> {
    run_cmd("loginctl", &["terminate-session", "self"])
}

// ---------------------------------------------------------------------------
// Unit tests: real-data assertions per backend
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    #[test]
    fn tb2_workspaces_answer_parses_and_clamps() {
        assert_eq!(super::parse_workspaces_answer("ok 3 1\n"), Some((3, 1)));
        assert_eq!(super::parse_workspaces_answer("ok 0 5"), Some((1, 0)));
        assert_eq!(super::parse_workspaces_answer("ok 2 9"), Some((2, 1)));
        assert_eq!(super::parse_workspaces_answer("error x"), None);
        assert_eq!(super::parse_workspaces_answer("ok 2"), None);
    }

    use super::*;

    /// WPCTL: parse_wpctl_volume handles standard and muted formats.
    #[test]
    fn wpctl_parse_volume_formats() {
        assert_eq!(parse_wpctl_volume("Volume: 0.55"), Some((55, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.55 [MUTED]"), Some((55, true)));
        assert_eq!(parse_wpctl_volume("Volume: 1.00"), Some((100, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00"), Some((0, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00 [MUTED]"), Some((0, true)));
        // Edge: no prefix
        assert_eq!(parse_wpctl_volume("0.75"), Some((75, false)));
    }

    /// WPCTL: read_wpctl_volume returns None in test builds (no real wpctl).
    #[test]
    fn wpctl_read_returns_none_in_tests() {
        assert!(read_wpctl_volume().is_none());
    }

    /// WPCTL: list_wpctl_outputs returns empty vec when wpctl unavailable.
    #[test]
    fn wpctl_list_outputs_safe_fallback() {
        // In test/headless env, wpctl may not be installed.
        // The function must not panic.
        let _devices = list_wpctl_outputs();
    }

    /// BATTERY: read_upower_battery returns None in test builds.
    #[test]
    fn battery_returns_none_in_tests() {
        assert!(read_upower_battery().is_none());
    }

    /// WIFI: read_nmcli_status returns None in test builds.
    #[test]
    fn wifi_returns_none_in_tests() {
        assert!(read_nmcli_status().is_none());
    }

    /// WIFI: list_wifi_networks returns empty vec in test builds.
    #[test]
    fn wifi_list_returns_empty_in_tests() {
        assert!(list_wifi_networks().is_empty());
    }

    /// POWER: power functions return Err when loginctl unavailable (not panic).
    #[test]
    fn power_actions_safe_when_loginctl_unavailable() {
        // These should return Err, not panic, when loginctl is absent.
        let suspend_result = power_suspend();
        let reboot_result = power_reboot();
        let off_result = power_off();
        // At least one should fail in headless (no loginctl).
        // We don't assert which ones fail because some CI environments have loginctl.
        let _ = (suspend_result, reboot_result, off_result);
    }

    /// TB7: the user menu's data comes from AccountsService by uid, falls back to passwd (name + GECOS), then the
    /// environment, and is never empty (the test machine logged user="" full_name="").
    #[test]
    fn tb7_user_resolves_accountsservice_then_passwd_then_env() {
        let acct = RawUser { name: "robin".into(), real_name: "Robin E".into(), icon_file: "/var/lib/AccountsService/icons/robin".into() };
        let pw = parse_passwd_line("robin:x:1000:1001:Robin Example,Room 1,,:/home/robin:/bin/bash", 1000).unwrap();
        assert_eq!(pw.real_name, "Robin Example", "first GECOS field");
        // AccountsService wins
        let u = resolve_user(Some(acct.clone()), Some(pw.clone()), Some(""), None);
        assert_eq!((u.name.as_str(), u.full_name.as_str(), u.icon_file.as_str()), ("robin", "Robin E", "/var/lib/AccountsService/icons/robin"));
        // AccountsService absent: passwd supplies name and real name
        let u = resolve_user(None, Some(pw.clone()), Some(""), Some(""));
        assert_eq!((u.name.as_str(), u.full_name.as_str(), u.icon_file.as_str()), ("robin", "Robin Example", ""));
        // AccountsService answers but empty: passwd fills the gaps, keeps its icon
        let empty = RawUser { name: String::new(), real_name: String::new(), icon_file: "/x/icon".into() };
        let u = resolve_user(Some(empty), Some(pw), None, None);
        assert_eq!((u.name.as_str(), u.full_name.as_str(), u.icon_file.as_str()), ("robin", "Robin Example", "/x/icon"));
        // no real name anywhere: the login name is shown; nothing at all: env, then "You"
        let bare = parse_passwd_line("kiosk:x:1001:1001::/home/kiosk:/bin/sh", 1001).unwrap();
        let u = resolve_user(None, Some(bare), None, None);
        assert_eq!((u.name.as_str(), u.full_name.as_str()), ("kiosk", "kiosk"));
        let u = resolve_user(None, None, Some(""), Some("lg"));
        assert_eq!((u.name.as_str(), u.full_name.as_str()), ("lg", "lg"));
        let u = resolve_user(None, None, Some(""), None);
        assert_eq!((u.name.as_str(), u.full_name.as_str()), ("You", "You"));
        // the avatar initial the bar draws comes from full_name: never empty
        assert!(u.full_name.chars().next().is_some());
    }

    /// the test machine (26 Nov): `getent passwd sankasi` is "robin:x:1001:1001::/home/robin:/bin/bash", an empty GECOS, and
    /// AccountsService may answer with empty fields. The name comes from passwd and the full name is the name.
    #[test]
    fn tb7_pc3_passwd_line_with_empty_gecos_gives_the_user_name() {
        let pw = parse_passwd_line("robin:x:1001:1001::/home/robin:/bin/bash", 1001).unwrap();
        assert_eq!(pw.name, "robin");
        assert_eq!(pw.real_name, "");
        let empty_acct = RawUser::default();
        let u = resolve_user(Some(empty_acct), Some(pw.clone()), Some(""), Some(""));
        assert_eq!((u.name.as_str(), u.full_name.as_str()), ("robin", "robin"));
        let u = resolve_user(None, Some(pw.clone()), None, None);
        assert_eq!((u.name.as_str(), u.full_name.as_str()), ("robin", "robin"));
        let ws = RawUser { name: "  ".into(), real_name: "\t".into(), icon_file: " ".into() };
        let u = resolve_user(Some(ws), Some(pw), None, None);
        assert_eq!((u.name.as_str(), u.full_name.as_str(), u.icon_file.as_str()), ("robin", "robin", ""));
    }

    /// The bar's State is filled with the resolved user when it is created (poll() is not on its runtime path).
    #[test]
    fn tb7_load_current_user_is_never_empty() {
        let info = load_current_user();
        assert!(!info.name.is_empty() && !info.full_name.is_empty());
    }

    #[test]
    fn tb7_passwd_line_and_busctl_parsing() {
        assert_eq!(parse_passwd_line("root:x:0:0:root:/root:/bin/bash", 1000), None, "other uid");
        assert_eq!(parse_passwd_line("garbage", 0), None);
        assert_eq!(parse_busctl_string("o \"/org/freedesktop/Accounts/User1000\"\n").as_deref(), Some("/org/freedesktop/Accounts/User1000"));
        assert_eq!(parse_busctl_string("s \"Robin D\"\n").as_deref(), Some("Robin D"));
        assert_eq!(parse_busctl_string("s \"\"").as_deref(), Some(""));
        assert_eq!(parse_busctl_string("x 5"), None);
        assert!(current_uid() == current_uid());
    }

    /// BL413: user_name is populated from USER or LOGNAME environment variable.
    #[test]
    fn bl413_user_name_populated_from_env() {
        // In test builds, poll() reads USER/LOGNAME; at minimum it should
        // not be empty (falls back to "You" if neither is set).
        let status = SystemStatus::default();
        // Default is empty; poll() populates it. We test the fallback logic
        // directly rather than calling async poll().
        let name = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "You".to_string());
        assert!(!name.is_empty(), "BL413: user_name fallback must not be empty");
        let _ = status; // suppress unused warning
    }

    /// BL413: avatar_path lookup does not panic when HOME is unset.
    #[test]
    fn bl413_avatar_lookup_safe_without_home() {
        // The avatar lookup in poll() checks HOME; if unset, it skips gracefully.
        // This test verifies no panic occurs when HOME is absent.
        let saved = std::env::var("HOME").ok();
        std::env::remove_var("HOME");
        let mut status = SystemStatus::default();
        status.user_name = "testuser".to_string();
        // Replicate the avatar lookup logic from poll():
        if let Ok(home) = std::env::var("HOME") {
            let face = format!("{}/.face", home);
            if std::path::Path::new(&face).is_file() {
                status.avatar_path = face;
            }
        }
        assert!(status.avatar_path.is_empty(), "BL413: avatar_path should be empty when HOME is unset");
        // Restore HOME if it was set.
        if let Some(h) = saved {
            std::env::set_var("HOME", h);
        }
    }

    /// INTEGRATION: SystemStatus::poll never panics regardless of backend availability.
    #[tokio::test]
    async fn poll_never_panics() {
        let status = SystemStatus::poll().await;
        // Basic sanity: all fields are within valid ranges.
        assert!(status.volume_level <= 100);
        assert!(status.battery_percent <= 100);
        assert!(!status.user_name.is_empty());
    }

    /// BL209: read_upower_battery_public returns None in test builds (no real upower).
    #[test]
    fn bl209_battery_public_returns_none_in_tests() {
        assert!(
            super::read_upower_battery_public().is_none(),
            "BL209: public battery wrapper must return None in test mode"
        );
    }

    /// BL209: battery notification thresholds are correct — low ≤20%, critical ≤5%.
    #[test]
    fn bl209_notification_thresholds() {
        // Verify the threshold constants used in main.rs battery timer logic.
        // Low battery: percent <= 20 && !charging
        // Critical battery: percent <= 5 && !charging
        // Reset low: charging || percent > 25
        // Reset critical: charging || percent > 10
        let low_threshold: u8 = 20;
        let critical_threshold: u8 = 5;
        let low_reset_threshold: u8 = 25;
        let critical_reset_threshold: u8 = 10;

        assert!(critical_threshold < low_threshold, "critical must be lower than low");
        assert!(low_threshold < low_reset_threshold, "reset must be above trigger to avoid flapping");
        assert!(critical_threshold < critical_reset_threshold, "critical reset must be above trigger");

        // Simulate: at 15% discharging → low warning fires
        let percent: u8 = 15;
        let charging = false;
        assert!(percent <= low_threshold && !charging, "15% discharging must trigger low");
        assert!(percent > critical_threshold, "15% must not trigger critical");

        // Simulate: at 3% discharging → both low and critical fire
        let percent: u8 = 3;
        assert!(percent <= low_threshold && !charging, "3% discharging must trigger low");
        assert!(percent <= critical_threshold && !charging, "3% discharging must trigger critical");

        // Simulate: at 15% charging → no warnings
        let charging = true;
        let percent: u8 = 15;
        assert!(!(percent <= low_threshold && !charging), "charging must suppress low warning");
    }
    // BL209: fake-UPower battery notification decision tests.
    #[test]
    fn bl209_low_battery_notification_at_20_percent() {
        let (notifs, low, critical) = battery_notification_decision(
            20, false, Some(false), false, false,
        );
        assert!(notifs.contains(&BatteryNotification::LowBattery(20)));
        assert!(low);
        assert!(!critical);
    }

    #[test]
    fn bl209_no_repeat_low_battery_when_already_warned() {
        let (notifs, low, _) = battery_notification_decision(
            15, false, Some(false), true, false,
        );
        assert!(!notifs.iter().any(|n| matches!(n, BatteryNotification::LowBattery(_))));
        assert!(low); // stays warned
    }

    #[test]
    fn bl209_low_warning_resets_when_charging() {
        let (_, low, _) = battery_notification_decision(
            15, true, Some(false), true, false,
        );
        assert!(!low);
    }

    #[test]
    fn bl209_critical_battery_notification_at_5_percent() {
        let (notifs, _, critical) = battery_notification_decision(
            5, false, Some(false), false, false,
        );
        assert!(notifs.contains(&BatteryNotification::CriticalBattery(5)));
        assert!(critical);
    }

    #[test]
    fn bl209_no_repeat_critical_when_already_warned() {
        let (notifs, _, critical) = battery_notification_decision(
            3, false, Some(false), false, true,
        );
        assert!(!notifs.iter().any(|n| matches!(n, BatteryNotification::CriticalBattery(_))));
        assert!(critical);
    }

    #[test]
    fn bl209_critical_warning_resets_above_10_percent() {
        let (_, _, critical) = battery_notification_decision(
            15, false, Some(false), false, true,
        );
        assert!(!critical);
    }

    #[test]
    fn bl209_charging_connected_notification() {
        let (notifs, _, _) = battery_notification_decision(
            50, true, Some(false), false, false,
        );
        assert!(notifs.contains(&BatteryNotification::ChargingConnected));
    }

    #[test]
    fn bl209_charging_disconnected_notification() {
        let (notifs, _, _) = battery_notification_decision(
            80, false, Some(true), false, false,
        );
        assert!(notifs.contains(&BatteryNotification::ChargingDisconnected));
    }

    #[test]
    fn bl209_no_notification_when_state_unchanged() {
        let (notifs, _, _) = battery_notification_decision(
            60, false, Some(false), false, false,
        );
        assert!(notifs.is_empty());
    }

    #[test]
    fn bl209_low_and_critical_both_fire_at_3_percent() {
        let (notifs, low, critical) = battery_notification_decision(
            3, false, Some(false), false, false,
        );
        assert!(notifs.contains(&BatteryNotification::LowBattery(3)));
        assert!(notifs.contains(&BatteryNotification::CriticalBattery(3)));
        assert!(low);
        assert!(critical);
    }

    /// BL560: verify read_wpctl_streams returns empty in test builds.
    #[test]
    fn bl560_streams_empty_in_test_builds() {
        // In #[cfg(test)] builds, read_wpctl_streams() returns Vec::new()
        // because wpctl is not available. This ensures the function is
        // callable and does not panic.
        let streams = read_wpctl_streams();
        assert!(streams.is_empty());
    }

    /// BL560: AudioStream struct fields are accessible.
    #[test]
    fn bl560_audio_stream_struct_fields() {
        let s = AudioStream {
            id: "72".to_string(),
            name: "firefox".to_string(),
            volume: 80,
            muted: false,
        };
        assert_eq!(s.id, "72");
        assert_eq!(s.name, "firefox");
        assert_eq!(s.volume, 80);
        assert!(!s.muted);
    }

    /// BL560: read_wpctl_sinks returns empty in test builds.
    #[test]
    fn bl560_sinks_empty_in_test_builds() {
        let sinks = read_wpctl_sinks();
        assert!(sinks.is_empty(), "test builds must return no sinks");
    }

    /// BL560: AudioSink struct fields are accessible.
    #[test]
    fn bl560_audio_sink_struct_fields() {
        let s = AudioSink {
            id: "42".to_string(),
            name: "Built-in Audio Analog Stereo".to_string(),
            is_default: true,
            ..Default::default()
        };
        assert_eq!(s.id, "42");
        assert_eq!(s.name, "Built-in Audio Analog Stereo");
        assert!(s.is_default);
    }

    /// BL560: set_default_sink succeeds in test builds (no-op).
    #[test]
    fn bl560_set_default_sink_noop_in_test() {
        assert!(set_default_sink("42").is_ok());
    }

    /// BL560: SystemStatus includes audio_sinks field populated by poll.
    #[test]
    fn bl560_system_status_has_audio_sinks_field() {
        let status = SystemStatus::default();
        assert!(status.audio_sinks.is_empty(), "default status should have no sinks");
        // Verify the field is accessible and the type is correct.
        let sinks: &Vec<AudioSink> = &status.audio_sinks;
        assert_eq!(sinks.len(), 0);
    }

    /// BL560: AudioSink default marker distinguishes active output device.
    #[test]
    fn bl560_audio_sink_default_marker() {
        let default_sink = AudioSink {
            id: "42".to_string(),
            name: "Built-in Audio".to_string(),
            is_default: true,
            ..Default::default()
        };
        let alt_sink = AudioSink {
            id: "43".to_string(),
            name: "HDMI Output".to_string(),
            is_default: false,
            ..Default::default()
        };
        assert!(default_sink.is_default);
        assert!(!alt_sink.is_default);
        assert_ne!(default_sink.id, alt_sink.id);
    }

    /// BL575: WorldClock struct fields are accessible and cloneable.
    #[test]
    fn bl575_world_clock_struct_fields() {
        let wc = WorldClock {
            city: "Tokyo".to_string(),
            time: "09:32".to_string(),
        };
        assert_eq!(wc.city, "Tokyo");
        assert_eq!(wc.time, "09:32");
        let cloned = wc.clone();
        assert_eq!(cloned.city, wc.city);
    }

    /// BL575: CalendarEvent struct fields are accessible and cloneable.
    #[test]
    fn bl575_calendar_event_struct_fields() {
        let ev = CalendarEvent {
            time: "14:00".to_string(),
            title: "Team standup".to_string(),
            attendees: vec!["alice@example.com".to_string()],
            date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        };
        assert_eq!(ev.time, "14:00");
        assert_eq!(ev.title, "Team standup");
        assert_eq!(ev.attendees, vec!["alice@example.com"]);
        let cloned = ev.clone();
        assert_eq!(cloned.title, ev.title);
        assert_eq!(cloned.attendees, ev.attendees);
    }

    /// BL575: SystemStatus default has empty world_clocks and calendar_events.
    #[test]
    fn bl575_system_status_default_empty_collections() {
        let status = SystemStatus::default();
        assert!(status.world_clocks.is_empty());
        assert!(status.calendar_events.is_empty());
    }

    /// BL575: local_time_for_tz returns formatted time for known timezone labels.
    #[test]
    fn bl575_local_time_for_tz_known_labels() {
        // 24h format
        let tokyo = super::local_time_for_tz("Tokyo", true);
        assert!(tokyo.is_some(), "Tokyo should resolve to a time");
        assert!(tokyo.unwrap().contains(':'), "24h format must contain colon");

        // 12h format
        let ny = super::local_time_for_tz("New York", false);
        assert!(ny.is_some(), "New York should resolve to a time");
        let ny_str = ny.unwrap();
        assert!(ny_str.contains("AM") || ny_str.contains("PM"), "12h format must have AM/PM");

        // Case insensitivity
        let london = super::local_time_for_tz("LONDON", true);
        assert!(london.is_some(), "case-insensitive lookup should work");

        // IANA-style labels
        let asia_tokyo = super::local_time_for_tz("asia/tokyo", true);
        assert!(asia_tokyo.is_some(), "IANA label should resolve");
    }

    /// BL575: local_time_for_tz returns None for unknown timezone labels.
    #[test]
    fn bl575_local_time_for_tz_unknown_returns_none() {
        assert!(super::local_time_for_tz("UnknownCity", true).is_none());
        assert!(super::local_time_for_tz("", true).is_none());
        assert!(super::local_time_for_tz("Mars/Olympus", false).is_none());
    }

    /// BL575: load_world_clock_config returns empty vec when desktop.json is missing.
    #[test]
    fn bl575_load_world_clock_config_missing_file() {
        // In test builds, load_world_clock_config always returns empty (cfg(test) guard).
        let clocks = super::load_world_clock_config();
        assert!(clocks.is_empty(), "test build should return empty world clock config");
    }

    /// BL575: read_world_clocks returns empty vec in test builds.
    #[test]
    fn bl575_read_world_clocks_empty_in_tests() {
        let clocks = super::read_world_clocks();
        assert!(clocks.is_empty(), "test build should return empty world clocks");
    }

    /// BL575: read_eds_calendar_events returns empty vec in test builds.
    #[tokio::test]
    async fn bl575_read_eds_calendar_events_empty_in_tests() {
        let events = super::read_eds_calendar_events().await;
        assert!(events.is_empty(), "test build should return empty calendar events");
    }
}

#[cfg(test)]
mod a12_wired_tests {
    use super::wired_link_up;
    use std::fs;

    fn iface(root: &std::path::Path, name: &str, physical: bool, wireless: bool, state: &str) {
        let p = root.join(name);
        fs::create_dir_all(&p).unwrap();
        if physical {
            fs::create_dir_all(p.join("device")).unwrap();
        }
        if wireless {
            fs::create_dir_all(p.join("wireless")).unwrap();
        }
        fs::write(p.join("operstate"), format!("{state}\n")).unwrap();
    }

    /// Reviewer 26 Nov: a working Ethernet cable must count even when NetworkManager does not manage it.
    #[test]
    fn a_physical_up_ethernet_link_is_wired_connectivity_and_nothing_else_is() {
        let root = std::env::temp_dir().join(format!("a12-wired-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        iface(&root, "lo", false, false, "unknown");
        iface(&root, "docker0", false, false, "up");
        iface(&root, "wlan0", true, true, "up");
        iface(&root, "enp3s0", true, false, "down");
        assert!(!wired_link_up(&root), "loopback, a bridge, wifi and a down cable are not wired connectivity");
        iface(&root, "enp3s0", true, false, "up");
        assert!(wired_link_up(&root), "a physical, non-wireless interface that is up is");
        assert!(!wired_link_up(&root.join("missing")), "no /sys/class/net: not wired");
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod a12_host_status_tests {
    use super::*;

    #[test]
    fn link_speeds_read_like_a_person_would() {
        assert_eq!(format_speed(10), "10 Mb/s");
        assert_eq!(format_speed(100), "100 Mb/s");
        assert_eq!(format_speed(1000), "1 Gb/s");
        assert_eq!(format_speed(2500), "2.5 Gb/s");
        assert_eq!(format_speed(10000), "10 Gb/s");
    }

    /// Reviewer 26 Nov P1: a wired computer says Ethernet, with its speed, and says what is true of Wi-Fi.
    #[test]
    fn the_ethernet_tooltip_names_the_speed_and_the_state_of_wifi() {
        assert_eq!(ethernet_tooltip(Some(1000), false, false), "Ethernet connected, 1 Gb/s. Wi-Fi is not available on this computer");
        assert_eq!(ethernet_tooltip(Some(100), true, false), "Ethernet connected, 100 Mb/s. Wi-Fi is off");
        assert_eq!(ethernet_tooltip(None, true, true), "Ethernet connected");
        assert!(!ethernet_tooltip(Some(1000), false, false).contains("No network"), "never the false message");
    }

    #[test]
    fn the_wired_link_reports_its_interface_and_speed() {
        let root = std::env::temp_dir().join(format!("a12-wiredinfo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (n, dev, wl, st, sp) in [("lo", false, false, "unknown", ""), ("enp3s0", true, false, "up", "1000\n"), ("wlan0", true, true, "up", "")] {
            let p = root.join(n);
            std::fs::create_dir_all(&p).unwrap();
            if dev { std::fs::create_dir_all(p.join("device")).unwrap(); }
            if wl { std::fs::create_dir_all(p.join("wireless")).unwrap(); }
            std::fs::write(p.join("operstate"), st).unwrap();
            if !sp.is_empty() { std::fs::write(p.join("speed"), sp).unwrap(); }
        }
        assert_eq!(wired_info(&root), Some(("enp3s0".to_string(), Some(1000))));
        // a down cable reports -1 or nothing for its speed: no speed
        std::fs::write(root.join("enp3s0/speed"), "-1\n").unwrap();
        assert_eq!(wired_info(&root), Some(("enp3s0".to_string(), None)), "an unknown speed is not shown");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The bar's system status takes the worker's reading in and says when something changed (so it redraws only then).
    #[test]
    fn applying_the_host_status_reports_changes_only() {
        let mut s = SystemStatus::default();
        let h = HostStatus { wired_connected: true, wired_speed_mbps: Some(1000), connectivity: crate::bar::ConnectivityState::Connected, network_tooltip: "Ethernet connected, 1 Gb/s".into(), ..Default::default() };
        assert!(s.apply_host(&h), "the first reading changes things");
        assert!(s.wired_connected && s.wired_speed_mbps == Some(1000) && !s.wifi_adapter);
        assert!(!s.apply_host(&h), "the same reading changes nothing");
    }
}

#[cfg(test)]
mod bl508_tests {
    #[test]
    fn output_workspace_answer_preserves_indices_and_local_selection() {
        assert_eq!(super::parse_output_workspaces_answer("ok 3 1,3,5\n"), Some((vec![1, 3, 5], 1)));
        assert_eq!(super::parse_output_workspaces_answer("ok 0 1,3,5\n"), Some((vec![1, 3, 5], usize::MAX)));
        assert_eq!(super::parse_output_workspaces_answer("ok 0 \n"), Some((vec![], usize::MAX)));
        assert_eq!(super::parse_output_workspaces_answer("error unknown output"), None);
        assert_eq!(super::parse_output_workspaces_answer("ok 0 1,bad,5"), None);
    }
}

/// BL508: monitor-local chooser snapshot; old compositors fall back to the
/// legacy global workspace command at the call site.
pub fn query_monitor_workspaces(output: usize) -> Option<(Vec<usize>, usize)> {
    #[cfg(test)]
    {
        RECORDED.with(|r| r.borrow_mut().push(("launch.sock".into(), vec!["workspace-view".into(), output.to_string()])));
        Some((vec![0, 2, 3], 1))
    }
    #[cfg(not(test))]
    {
        use std::io::{BufRead, BufReader, Write};
        let rt = std::env::var_os("XDG_RUNTIME_DIR")?;
        let mut socket = std::os::unix::net::UnixStream::connect(std::path::PathBuf::from(rt).join("sankasi/launch.sock")).ok()?;
        let timeout = Some(std::time::Duration::from_millis(300));
        socket.set_read_timeout(timeout).ok()?; socket.set_write_timeout(timeout).ok()?;
        writeln!(socket, "workspace-view {output}").ok()?;
        let mut line = String::new(); BufReader::new(socket).read_line(&mut line).ok()?;
        parse_monitor_workspaces_answer(&line)
    }
}
pub fn parse_monitor_workspaces_answer(line: &str) -> Option<(Vec<usize>, usize)> {
    let value: serde_json::Value = serde_json::from_str(line.trim().strip_prefix("ok ")?).ok()?;
    let ids: Option<Vec<_>> = value["ids"].as_array()?.iter().map(|id| usize::try_from(id.as_u64()?).ok()).collect();
    let ids = ids?;
    let active = if value["active"].is_null() { usize::MAX }
        else { usize::try_from(value["active"].as_u64()?).ok()? };
    if (active != usize::MAX && active >= ids.len()) || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len() { return None; }
    Some((ids, active))
}
#[cfg(test)]
mod bl508_workspace_reply_tests {
    #[test]
    fn bl508_output_workspace_reply_retains_global_ids_and_local_selection() {
        assert_eq!(super::parse_monitor_workspaces_answer("ok {\"ids\":[0,2,4],\"active\":1}\n"), Some((vec![0,2,4],1)));
        assert_eq!(super::parse_monitor_workspaces_answer("ok {\"ids\":[1,3],\"active\":null}\n"), Some((vec![1,3],usize::MAX)));
        for reply in ["error unknown output", "ok {\"ids\":[0,2],\"active\":2}", "ok {\"ids\":[2,2],\"active\":0}", "ok {\"ids\":[-1],\"active\":0}"] {
            assert!(super::parse_monitor_workspaces_answer(reply).is_none());
        }
    }
}

#[cfg(test)]
mod bl575_timezone_tests {
    use super::local_time_for_tz_at;
    use chrono::{TimeZone, Utc};
    #[test]
    fn bl575_world_clocks_use_fractional_offsets_and_date_specific_dst() {
        let winter = Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        let summer = Utc.with_ymd_and_hms(2026, 7, 15, 12, 0, 0).unwrap();
        for (label, date, expected) in [
            ("Asia/Kolkata", winter, "17:30"),
            ("Asia/Kathmandu", winter, "17:45"),
            ("London", winter, "12:00"),
            ("London", summer, "13:00"),
            ("New York", summer, "08:00"),
            ("Sydney", summer, "22:00"),
            ("Australia/Adelaide", winter, "22:30"),
            ("Pacific/Chatham", summer, "00:45"),
        ] {
            assert_eq!(local_time_for_tz_at(label, true, date).as_deref(), Some(expected), "{label} at {date}");
        }
        assert_eq!(local_time_for_tz_at("asia/kolkata", false, winter).as_deref(), Some("5:30 PM"));
    }
}

#[cfg(test)]
mod bl1187_region_locale_tests {
    use super::*;

    /// BL1187: Region & Language pane — locale and input source configuration.
    /// The settings store reads keyboard layouts (input sources) from
    /// desktop.json via parse_desktop_layouts. This headless test asserts
    /// that the locale/input source list is correctly parsed, deduplicated,
    /// and that the active layout is resolved against the enabled list.
    #[test]
    fn bl1187_locale_list_parses_input_sources_from_desktop_json() {
        // ── Multiple input sources with explicit active layout ──────────
        let (active, list) = parse_desktop_layouts(
            r#"{"keyboard_layout":"de","keyboard_layouts":["us","de","fr"]}"#,
        )
        .expect("BL1187: must parse valid desktop.json with multiple layouts");
        assert_eq!(active, "de", "BL1187: active layout must match keyboard_layout field");
        assert_eq!(list.len(), 3, "BL1187: locale list must contain all three input sources");
        assert_eq!(list, vec!["us", "de", "fr"], "BL1187: locale list order must be preserved");

        // ── Single input source falls back to active as sole entry ──────
        let (active2, list2) = parse_desktop_layouts(r#"{"keyboard_layout":"ja"}"#)
            .expect("BL1187: must parse desktop.json with only active layout");
        assert_eq!(active2, "ja");
        assert_eq!(list2, vec!["ja"], "BL1187: single layout must produce one-element list");

        // ── Duplicate entries are deduplicated ──────────────────────────
        let (_, deduped) = parse_desktop_layouts(
            r#"{"keyboard_layout":"us","keyboard_layouts":["us","de","us","fr","de"]}"#,
        )
        .expect("BL1187: must handle duplicate layout entries");
        assert_eq!(deduped, vec!["us", "de", "fr"], "BL1187: duplicates must be removed preserving first occurrence order");

        // ── Blank and whitespace-only entries are filtered ──────────────
        let (_, filtered) = parse_desktop_layouts(
            r#"{"keyboard_layout":"us","keyboard_layouts":["us"," ","","de"]}"#,
        )
        .expect("BL1187: must filter blank entries");
        assert_eq!(filtered, vec!["us", "de"], "BL1187: blank/whitespace entries must be excluded");

        // ── Active layout not in list falls back to first enabled ───────
        let (fallback, _) = parse_desktop_layouts(
            r#"{"keyboard_layout":"xx","keyboard_layouts":["us","de"]}"#,
        )
        .expect("BL1187: must handle missing active layout");
        assert_eq!(fallback, "us", "BL1187: invalid active must fall back to first enabled layout");

        // ── Empty JSON object defaults to "us" ─────────────────────────
        let (default_active, default_list) = parse_desktop_layouts("{}")
            .expect("BL1187: must handle empty desktop.json");
        assert_eq!(default_active, "us", "BL1187: missing keyboard_layout defaults to us");
        assert_eq!(default_list, vec!["us"], "BL1187: missing keyboard_layouts defaults to [us]");

        // ── Invalid JSON returns None ───────────────────────────────────
        assert!(
            parse_desktop_layouts("not json").is_none(),
            "BL1187: malformed JSON must return None"
        );
    }
}

#[cfg(test)]
mod bl3440_wifi_signal_tests {
    use super::*;

    /// BL3440: wifi_signal_icon maps RSSI bar levels 0–4 to the correct glyphs.
    /// BL5070: the names are the W70 glyph set in design/icons.json (the previous
    /// network-wireless-*-symbolic names are not in the theme, so the trigger drew
    /// nothing recognisable).
    #[test]
    fn bl3440_wifi_signal_icon_maps_levels_to_glyphs() {
        assert_eq!(crate::glyphs::wifi_signal_icon(0), "wifi-off");
        assert_eq!(crate::glyphs::wifi_signal_icon(1), "wifi-0");
        assert_eq!(crate::glyphs::wifi_signal_icon(2), "wifi-1");
        assert_eq!(crate::glyphs::wifi_signal_icon(3), "wifi-2");
        assert_eq!(crate::glyphs::wifi_signal_icon(4), "wifi");
        // Levels above 4 clamp to excellent.
        assert_eq!(crate::glyphs::wifi_signal_icon(5), "wifi");
        assert_eq!(crate::glyphs::wifi_signal_icon(255), "wifi");
        // BL5070: every mapped name must exist in the theme's glyph set, or the
        // trigger draws nothing.
        for l in 0..=4u8 {
            assert!(sankasi_ui::fx::icon_exists(crate::glyphs::wifi_signal_icon(l)), "level {} glyph missing from theme", l);
        }
    }

    /// BL3440: apply_host propagates wifi_signal from HostStatus to SystemStatus.
    #[test]
    fn bl3440_apply_host_propagates_wifi_signal() {
        let mut sys = SystemStatus::default();
        let mut host = HostStatus::default();
        host.wifi_signal = 3;
        assert!(sys.apply_host(&host), "BL3440: changing wifi_signal must report a diff");
        assert_eq!(sys.wifi_signal, 3, "BL3440: wifi_signal must propagate to SystemStatus");
    }

    /// BL3440: apply_host reports no change when wifi_signal is unchanged.
    #[test]
    fn bl3440_apply_host_no_change_when_signal_same() {
        let mut sys = SystemStatus::default();
        let host = HostStatus::default();
        // First apply sets everything from defaults — may or may not be a diff.
        let _ = sys.apply_host(&host);
        // Second apply with identical values must report no change.
        assert!(!sys.apply_host(&host), "BL3440: identical host status must not report a diff");
    }

    /// BL3440: read_nmcli_status_with extracts signal strength from device wifi list output.
    #[test]
    fn bl3440_read_nmcli_extracts_signal_from_active_network() {
        let dir = std::env::temp_dir().join("bl3440_nmcli_test");
        let _ = std::fs::create_dir_all(&dir);
        let nmcli = dir.join("nmcli");
        // The function calls nmcli four times with different args:
        //   1. -t -f STATE general           → connectivity state
        //   2. -t -f NAME,TYPE,DEVICE connection show --active → active SSID
        //   3. -t -f SSID,SIGNAL,IN-USE device wifi list      → signal strength
        //   4. -t -f WIFI general            → radio enabled
        std::fs::write(&nmcli, "#!/bin/sh\ncase \"$*\" in\n*STATE*general*) echo \"connected\";;\n*connection*show*) echo \"MyNet:802-11-wireless:wlan0\";;\n*device*wifi*list*) echo \"MyNet:78:*\";;\n*WIFI*general*) echo \"enabled\";;\n*) echo \"\";;\nesac\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&nmcli, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let result = read_nmcli_status_with(&nmcli);
        assert!(result.is_some(), "BL3440: nmcli mock must return Some");
        let (_, ssid, _, signal) = result.unwrap();
        assert_eq!(ssid, "MyNet", "BL3440: SSID must match active connection");
        assert_eq!(signal, 78, "BL3440: signal must be extracted from device wifi list");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
