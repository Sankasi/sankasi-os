//! BL4970 (loop13/battery-state, P0): one source of truth for the battery
//! charging/discharging/full state. The desktop battery widget used to read
//! /sys/class/power_supply/AC/online and print "charging" whenever the plug
//! was in, while Settings read the real battery state through UPower and the
//! top bar parsed the UPower state field — so a laptop sat at 100% plugged
//! with Settings saying "On battery", the widget saying "charging" and the
//! bar glyph on its own reading. Every consumer now normalises the same
//! status string through this crate.

/// The charge state a battery can be in (BL4970).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeState {
    /// The battery is taking charge (sysfs "Charging", UPower "charging" or "pending-charge").
    Charging,
    /// The battery is draining (sysfs "Discharging", UPower "discharging" or "pending-discharge").
    Discharging,
    /// The battery is full and the system is on external power (sysfs/UPower "Full").
    Full,
    /// The firmware reports nothing usable (sysfs "Unknown"/"Not charging"/absent).
    Unknown,
}

/// Normalise a battery status string from either sysfs
/// (/sys/class/power_supply/BAT*/status) or UPower (`state:` field).
/// Matching is case-insensitive so one function covers both vocabularies.
pub fn charge_state(status: &str) -> ChargeState {
    let s = status.trim().to_ascii_lowercase();
    match s.as_str() {
        "charging" | "pending-charge" => ChargeState::Charging,
        "discharging" | "pending-discharge" => ChargeState::Discharging,
        "full" | "fully-charged" | "fully charged" => ChargeState::Full,
        _ => ChargeState::Unknown,
    }
}

/// Whether the battery is actively taking charge — the one shared definition
/// behind every "charging" label in the shell. Plugged in but full is NOT
/// charging; that is the the test laptop disagreement this crate removes.
pub fn is_charging(status: &str) -> bool {
    charge_state(status) == ChargeState::Charging
}

/// Whether the battery is full (on external power, no charge flowing).
pub fn is_full(status: &str) -> bool {
    charge_state(status) == ChargeState::Full
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4970_sysfs_vocabularies_normalise() {
        assert_eq!(charge_state("Charging"), ChargeState::Charging);
        assert_eq!(charge_state("Discharging"), ChargeState::Discharging);
        assert_eq!(charge_state("Full"), ChargeState::Full);
        assert_eq!(charge_state("Unknown"), ChargeState::Unknown);
        assert_eq!(charge_state("Not charging"), ChargeState::Unknown);
        assert_eq!(charge_state(""), ChargeState::Unknown);
    }

    #[test]
    fn bl4970_upower_vocabularies_normalise() {
        assert_eq!(charge_state("charging"), ChargeState::Charging);
        assert_eq!(charge_state("pending-charge"), ChargeState::Charging);
        assert_eq!(charge_state("discharging"), ChargeState::Discharging);
        assert_eq!(charge_state("pending-discharge"), ChargeState::Discharging);
        assert_eq!(charge_state("fully-charged"), ChargeState::Full);
        assert_eq!(charge_state("fully charged"), ChargeState::Full);
    }

    #[test]
    fn bl4970_plugged_but_full_is_not_charging() {
        // The the test laptop disagreement: AC/online reads 1 but the battery is Full.
        assert!(!is_charging("Full"));
        assert!(is_charging("Charging"));
        assert!(!is_charging("Discharging"));
    }
}
