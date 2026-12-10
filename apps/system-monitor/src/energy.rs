//! BL3264: per-app energy. `EnergySource` says what the whole machine draws right now; the monitor shares that between the processes by
//! the CPU time each used since the last sample. A machine that cannot say (a desktop without a battery, a laptop on mains) gives
//! `None`, and the window shows an em dash, never a zero.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::BTreeMap;
use std::path::PathBuf;

pub trait EnergySource {
    /// The whole machine's draw in microwatts, or None when this machine cannot say.
    fn power_uw(&mut self) -> Option<u64>;
}

/// A source that never knows: a desktop.
pub struct NoEnergy;

impl EnergySource for NoEnergy {
    fn power_uw(&mut self) -> Option<u64> {
        None
    }
}

/// The batteries under `/sys/class/power_supply` (tests point it at a fixture tree). Only a battery that is discharging tells the
/// machine's draw: while it charges, `power_now` is the charging rate.
pub struct SysfsBattery {
    root: PathBuf,
}

impl SysfsBattery {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn system() -> Self {
        Self::new("/sys/class/power_supply")
    }
}

fn read_u64(path: PathBuf) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

impl EnergySource for SysfsBattery {
    fn power_uw(&mut self) -> Option<u64> {
        let mut total: Option<u64> = None;
        for entry in std::fs::read_dir(&self.root).ok()?.flatten() {
            let dir = entry.path();
            if std::fs::read_to_string(dir.join("type")).map(|t| t.trim() != "Battery").unwrap_or(true) {
                continue;
            }
            if std::fs::read_to_string(dir.join("status")).map(|s| s.trim() != "Discharging").unwrap_or(true) {
                continue;
            }
            let uw = read_u64(dir.join("power_now")).or_else(|| {
                // microamps x microvolts / 1e6 = microwatts
                let (i, v) = (read_u64(dir.join("current_now"))?, read_u64(dir.join("voltage_now"))?);
                Some((i as u128 * v as u128 / 1_000_000) as u64)
            });
            if let Some(uw) = uw {
                total = Some(total.unwrap_or(0) + uw);
            }
        }
        total
    }
}

/// A source with a number you set (tests).
pub struct FixedEnergy(pub Option<u64>);

impl EnergySource for FixedEnergy {
    fn power_uw(&mut self) -> Option<u64> {
        self.0
    }
}

/// What one app used over the session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppEnergy {
    /// seconds the app has been seen running
    pub seconds: f64,
    /// microwatt-seconds it was charged
    pub uw_seconds: f64,
}

impl AppEnergy {
    pub fn average_uw(&self) -> u64 {
        if self.seconds <= 0.0 { 0 } else { (self.uw_seconds / self.seconds).round() as u64 }
    }
}

/// The per-app totals of the session.
#[derive(Clone, Debug, Default)]
pub struct EnergyLedger {
    apps: BTreeMap<String, AppEnergy>,
}

impl EnergyLedger {
    pub fn add(&mut self, app: &str, uw: u64, seconds: f64) {
        let e = self.apps.entry(app.to_string()).or_default();
        e.seconds += seconds;
        e.uw_seconds += uw as f64 * seconds;
    }

    /// Apps by average draw, highest first (ties by name).
    pub fn by_average(&self) -> Vec<(String, AppEnergy)> {
        let mut v: Vec<(String, AppEnergy)> = self.apps.iter().map(|(k, e)| (k.clone(), e.clone())).collect();
        v.sort_by(|a, b| b.1.average_uw().cmp(&a.1.average_uw()).then_with(|| a.0.cmp(&b.0)));
        v
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

/// `1234567` -> "1,234,567".
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "1 h 05 min" / "4 min 07 s" / "12 s".
pub fn fmt_duration(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}
