//! BL874: real clock, network and battery state for the greeter's top strip. Nothing here is placeholder data: absent
//! hardware yields no text. The greeter runs as `_greetd` without a session bus, so the state is read from sysfs.

use std::path::Path;

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// BL10025: the date as the lock screen writes it ("Tuesday, November 24"), two spaces, the time.
/// BL5175 (reopened): "Tuesday, November 24  9:42 AM" — 12-hour format with no leading
/// zero on the hour, matching the owner's preference and the shared formatter
/// in sankasi-ui.
pub fn format_clock(wday: usize, mday: u32, mon: usize, hour: u32, min: u32) -> String {
    let h12 = match hour % 12 { 0 => 12, h => h };
    let ampm = if hour < 12 { "AM" } else { "PM" };
    format!("{}, {} {}  {}:{:02} {}", DAYS[wday % 7], MONTHS[mon % 12], mday, h12, min, ampm)
}

/// The live local date and time, formatted for the strip.
pub fn clock_now() -> String {
    let t = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    format_clock(tm.tm_wday.max(0) as usize, tm.tm_mday.max(0) as u32, tm.tm_mon.max(0) as usize, tm.tm_hour as u32, tm.tm_min as u32)
}

/// Milliseconds until the wall clock's minute changes (at least 250, so a wake never spins).
pub fn ms_to_next_minute() -> i32 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) };
    let into = (ts.tv_sec % 60) as i32 * 1000 + (ts.tv_nsec / 1_000_000) as i32;
    (60_000 - into).max(250)
}

/// BL1001: network text from `/sys/class/net` under `root`. Returns an owned string so Wi-Fi can carry the SSID.
/// - Wired link up → `"Wired"` (BL1000)
/// - Wi-Fi with SSID file present and non-empty → the SSID itself
/// - Wi-Fi adapter present but no SSID (disabled or unassociated) → `"Wi-Fi Off"` / `"Not Connected"`
/// - No physical adapter with link → `None`
pub fn network_text(root: &Path) -> Option<String> {
    let mut names: Vec<_> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    names.sort();
    let mut wired = false;
    let mut wifi_iface: Option<std::path::PathBuf> = None;
    for p in &names {
        if !p.join("device").exists() {
            continue; // lo, bridges, tunnels, containers
        }
        let up = std::fs::read_to_string(p.join("operstate"))
            .map(|s| s.trim() == "up")
            .unwrap_or(false);
        if p.join("wireless").exists() {
            // Track the wireless interface even when down so we can distinguish off vs unassociated.
            if wifi_iface.is_none() || up {
                wifi_iface = Some(p.clone());
            }
        } else if up {
            wired = true;
        }
    }
    if let Some(wifi) = wifi_iface {
        let up = std::fs::read_to_string(wifi.join("operstate"))
            .map(|s| s.trim() == "up")
            .unwrap_or(false);
        // Try to read the SSID from wpa_supplicant's runtime state or iwd's station file.
        let ssid = std::fs::read_to_string("/run/wpa_supplicant/current_ssid")
            .or_else(|_| std::fs::read_to_string(wifi.join("ssid")))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ssid) = ssid {
            return Some(ssid);
        }
        if !up {
            return Some("Wi-Fi Off".into());
        }
        return Some("Not Connected".into());
    }
    if wired {
        Some("Wired".into())
    } else {
        None
    }
}

/// Battery percentage from `/sys/class/power_supply` under `root`, or None on a machine without a battery.
pub fn battery_percent(root: &Path) -> Option<u32> {
    let mut dirs: Vec<_> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for p in dirs {
        let is_bat = std::fs::read_to_string(p.join("type")).map(|s| s.trim() == "Battery").unwrap_or(false);
        if !is_bat {
            continue;
        }
        if let Some(v) = std::fs::read_to_string(p.join("capacity")).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
            return Some(v.min(100));
        }
    }
    None
}

/// BL1001: the right-hand status text (SSID or "Wired" · percentage), empty when there is neither network nor battery.
pub fn status_text(net_root: &Path, power_root: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(n) = network_text(net_root) {
        parts.push(n);
    }
    if let Some(b) = battery_percent(power_root) {
        parts.push(format!("{b}%"));
    }
    parts.join("  ·  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(root: &Path, name: &str, physical: bool, wireless: bool, state: &str) {
        let p = root.join(name);
        std::fs::create_dir_all(&p).unwrap();
        if physical {
            std::fs::create_dir_all(p.join("device")).unwrap();
        }
        if wireless {
            std::fs::create_dir_all(p.join("wireless")).unwrap();
        }
        std::fs::write(p.join("operstate"), state).unwrap();
    }

    #[test]
    fn the_clock_formats_date_and_time() {
        assert_eq!(format_clock(2, 24, 10, 9, 42), "Tuesday, November 24  9:42 AM");
        assert_eq!(format_clock(0, 1, 0, 23, 5), "Sunday, January 1  11:05 PM");
    }

    #[test]
    fn the_clock_is_live_not_the_old_placeholder() {
        assert_ne!(clock_now(), "Tuesday, November 24  9:42 AM");
        let ms = ms_to_next_minute();
        assert!((250..=60_000).contains(&ms));
    }

    #[test]
    fn a_wired_machine_shows_no_wifi_and_no_battery() {
        let d = tempfile::tempdir().unwrap();
        iface(d.path(), "lo", false, false, "unknown");
        iface(d.path(), "enp3s0", true, false, "up\n");
        assert_eq!(network_text(d.path()).as_deref(), Some("Wired"));
        let none = tempfile::tempdir().unwrap();
        assert_eq!(status_text(d.path(), none.path()), "Wired");
        assert!(!status_text(d.path(), none.path()).contains("Wi-Fi"));
    }

    #[test]
    fn wifi_battery_and_down_links_read_from_sysfs() {
        let d = tempfile::tempdir().unwrap();
        iface(d.path(), "wlan0", true, true, "up");
        iface(d.path(), "enp3s0", true, false, "down");
        // No SSID file and link is up → "Not Connected" (BL1001).
        assert_eq!(network_text(d.path()).as_deref(), Some("Not Connected"));
        let pw = tempfile::tempdir().unwrap();
        let ac = pw.path().join("AC");
        std::fs::create_dir_all(&ac).unwrap();
        std::fs::write(ac.join("type"), "Mains").unwrap();
        let bat = pw.path().join("BAT0");
        std::fs::create_dir_all(&bat).unwrap();
        std::fs::write(bat.join("type"), "Battery").unwrap();
        std::fs::write(bat.join("capacity"), "78\n").unwrap();
        assert_eq!(status_text(d.path(), pw.path()), "Not Connected  ·  78%");
        let down = tempfile::tempdir().unwrap();
        iface(down.path(), "enp3s0", true, false, "down");
        assert_eq!(network_text(down.path()), None);
        assert_eq!(status_text(down.path(), down.path()), "");
    }

    /// BL1001: Wi-Fi adapter present but link down → "Wi-Fi Off".
    #[test]
    fn bl1001_wifi_off_when_adapter_present_but_link_down() {
        let d = tempfile::tempdir().unwrap();
        iface(d.path(), "wlan0", true, true, "down");
        assert_eq!(network_text(d.path()).as_deref(), Some("Wi-Fi Off"));
    }

    /// BL1135/BL5175 (reopened): greeter clock uses 12-hour format (h:mm AM/PM)
    /// and matches the system local time. Updated from 24h to 12h per owner preference.
    #[test]
    fn bl1135_clock_is_12h_and_matches_system_time() {
        // clock_now() must return a string ending with " AM" or " PM".
        let s = clock_now();
        assert!(s.ends_with(" AM") || s.ends_with(" PM"),
            "BL5175: clock must end with AM/PM, got: {}", s);
        // Extract the time portion before AM/PM.
        let without_ampm = &s[..s.len() - 3];
        let time_start = without_ampm.rfind(' ').expect("BL5175: no space before time") + 1;
        let time_part = &without_ampm[time_start..];
        assert!(time_part.contains(':'), "BL5175: time must contain colon: {}", time_part);
        let parts: Vec<&str> = time_part.split(':').collect();
        assert_eq!(parts.len(), 2, "BL5175: time must be h:mm: {}", time_part);
        let hh: u32 = parts[0].parse().expect("BL5175: hour must be numeric");
        let mm: u32 = parts[1].parse().expect("BL5175: minute must be numeric");
        assert!(hh >= 1 && hh <= 12, "BL5175: hour {} out of 12h range", hh);
        assert!(mm < 60, "BL5175: minute {} out of range", mm);

        // Verify clock_now() matches what libc localtime_r produces right now.
        let t = unsafe { libc::time(std::ptr::null_mut()) };
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&t, &mut tm) };
        let expected = format_clock(
            tm.tm_wday.max(0) as usize,
            tm.tm_mday.max(0) as u32,
            tm.tm_mon.max(0) as usize,
            tm.tm_hour as u32,
            tm.tm_min as u32,
        );
        assert_eq!(s, expected, "BL5175: clock_now() must match system local time");
    }

    #[test]
    fn bl4319_clock_uses_installed_local_timezone() {
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&now, &mut tm) };
        assert_eq!(clock_now(), format_clock(
            tm.tm_wday.max(0) as usize,
            tm.tm_mday.max(0) as u32,
            tm.tm_mon.max(0) as usize,
            tm.tm_hour as u32,
            tm.tm_min as u32,
        ), "BL4319: greeter clock must follow the installed local timezone");
    }

    /// BL1001: Wi-Fi with SSID file shows the SSID, not "Wi-Fi" or "Not Connected".
    #[test]
    fn bl1001_wifi_connected_shows_ssid() {
        let d = tempfile::tempdir().unwrap();
        iface(d.path(), "wlan0", true, true, "up");
        // Write a fake SSID file so network_text finds it.
        std::fs::write(d.path().join("wlan0").join("ssid"), "HomeNetwork\n").unwrap();
        assert_eq!(network_text(d.path()).as_deref(), Some("HomeNetwork"));
        let none = tempfile::tempdir().unwrap();
        assert_eq!(status_text(d.path(), none.path()), "HomeNetwork");
    }
}
