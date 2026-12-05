//! Battery and thermal policy for background indexing: pause on a low battery or a hot device.
use std::path::Path;

/// Pause below this battery percentage while discharging.
pub const LOW_BATTERY_PERCENT: u8 = 20;
/// Pause at or above this temperature (degrees Celsius).
pub const HOT_CELSIUS: f32 = 85.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerState {
    pub discharging: bool,
    pub battery_percent: Option<u8>,
    pub max_temp_c: Option<f32>,
}

/// Why indexing should pause right now, if it should.
pub fn pause_reason(p: &PowerState) -> Option<&'static str> {
    if p.discharging && p.battery_percent.is_some_and(|b| b < LOW_BATTERY_PERCENT) {
        return Some("low battery");
    }
    if p.max_temp_c.is_some_and(|t| t >= HOT_CELSIUS) {
        return Some("device is hot");
    }
    None
}

/// Read the state from a sysfs-shaped tree (`power_supply/*/{status,capacity}`, `thermal/thermal_zone*/temp`).
pub fn read_from(sys_class: &Path) -> PowerState {
    let mut st = PowerState::default();
    if let Ok(rd) = std::fs::read_dir(sys_class.join("power_supply")) {
        for e in rd.flatten() {
            let d = e.path();
            if std::fs::read_to_string(d.join("type")).map(|t| t.trim() == "Battery").unwrap_or(false) {
                st.discharging |= std::fs::read_to_string(d.join("status")).map(|s| s.trim() == "Discharging").unwrap_or(false);
                if let Some(c) = std::fs::read_to_string(d.join("capacity")).ok().and_then(|c| c.trim().parse::<u8>().ok()) {
                    st.battery_percent = Some(st.battery_percent.map_or(c, |b| b.min(c)));
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(sys_class.join("thermal")) {
        for e in rd.flatten() {
            if let Some(t) = std::fs::read_to_string(e.path().join("temp")).ok().and_then(|t| t.trim().parse::<f32>().ok()) {
                let c = t / 1000.0;
                st.max_temp_c = Some(st.max_temp_c.map_or(c, |m| m.max(c)));
            }
        }
    }
    st
}

pub fn read() -> PowerState {
    read_from(Path::new("/sys/class"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn low_battery_and_heat_pause_but_a_full_charger_does_not() {
        let t = tempfile::tempdir().unwrap();
        let bat = t.path().join("power_supply/BAT0");
        fs::create_dir_all(&bat).unwrap();
        fs::write(bat.join("type"), "Battery\n").unwrap();
        fs::write(bat.join("status"), "Discharging\n").unwrap();
        fs::write(bat.join("capacity"), "12\n").unwrap();
        let st = read_from(t.path());
        assert_eq!(pause_reason(&st), Some("low battery"));
        fs::write(bat.join("status"), "Charging\n").unwrap();
        assert_eq!(pause_reason(&read_from(t.path())), None);
        let z = t.path().join("thermal/thermal_zone0");
        fs::create_dir_all(&z).unwrap();
        fs::write(z.join("temp"), "91000\n").unwrap();
        assert_eq!(pause_reason(&read_from(t.path())), Some("device is hot"));
    }
}
