#![cfg_attr(not(test), allow(dead_code))]
//! BL581: Thermal throttling notification via sysfs thermal zones.
//!
//! Monitors CPU/GPU thermal zones and emits notifications when temperature
//! exceeds a configurable threshold. Reports current temperature and the
//! process consuming the most CPU (likely cause of thermal load).
//!
//! Uses a trait-based backend so tests can inject fake thermal state
//! without real sysfs or hardware.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use async_trait::async_trait;
use std::sync::{Arc, Mutex};

/// A thermal zone read from sysfs.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalZone {
    /// Zone name (e.g. "x86_pkg_temp", "acpitz").
    pub name: String,
    /// Current temperature in millidegrees Celsius.
    pub temp_millideg: i32,
    /// Trip point threshold in millidegrees (0 = no trip configured).
    pub trip_temp_millideg: i32,
}

impl ThermalZone {
    /// Current temperature in degrees Celsius.
    pub fn temp_celsius(&self) -> f32 {
        self.temp_millideg as f32 / 1000.0
    }

    /// Trip threshold in degrees Celsius.
    pub fn trip_celsius(&self) -> f32 {
        self.trip_temp_millideg as f32 / 1000.0
    }

    /// Whether this zone exceeds its trip threshold.
    pub fn is_throttling(&self) -> bool {
        self.trip_temp_millideg > 0 && self.temp_millideg >= self.trip_temp_millideg
    }
}

/// Notification urgency level matching org.freedesktop.Notifications spec.
#[derive(Clone, Debug, PartialEq)]
pub enum Urgency {
    Normal,
    Critical,
}

/// A thermal notification to be sent when a zone exceeds its threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalNotification {
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    /// The zone that triggered the notification.
    pub zone_name: String,
    /// Temperature at trigger time in degrees C.
    pub temp_celsius: f32,
}

/// What the thermal monitor needs from a thermal backend.
#[async_trait]
pub trait ThermalBackend: Send + Sync {
    /// Read all available thermal zones.
    async fn read_zones(&self) -> anyhow::Result<Vec<ThermalZone>>;

    /// Get the name and CPU% of the top CPU-consuming process.
    async fn top_cpu_process(&self) -> anyhow::Result<(String, f32)>;
}

/// Fake thermal backend for headless testing.
pub struct FakeThermalBackend {
    zones: Arc<Mutex<Vec<ThermalZone>>>,
    top_proc: Arc<Mutex<(String, f32)>>,
}

impl FakeThermalBackend {
    pub fn new() -> Self {
        Self {
            zones: Arc::new(Mutex::new(Vec::new())),
            top_proc: Arc::new(Mutex::new(("idle".into(), 0.0))),
        }
    }

    /// Set the thermal zones returned by read_zones.
    pub fn set_zones(&self, zones: Vec<ThermalZone>) {
        *self.zones.lock().unwrap() = zones;
    }

    /// Set the top CPU process returned by top_cpu_process.
    pub fn set_top_process(&self, name: &str, cpu_pct: f32) {
        *self.top_proc.lock().unwrap() = (name.into(), cpu_pct);
    }
}

#[async_trait]
impl ThermalBackend for FakeThermalBackend {
    async fn read_zones(&self) -> anyhow::Result<Vec<ThermalZone>> {
        Ok(self.zones.lock().unwrap().clone())
    }

    async fn top_cpu_process(&self) -> anyhow::Result<(String, f32)> {
        Ok(self.top_proc.lock().unwrap().clone())
    }
}

/// Real sysfs thermal backend that reads /sys/class/thermal/.
pub struct SysfsThermalBackend;

#[async_trait]
impl ThermalBackend for SysfsThermalBackend {
    async fn read_zones(&self) -> anyhow::Result<Vec<ThermalZone>> {
        let mut zones = Vec::new();
        let thermal_dir = std::path::Path::new("/sys/class/thermal");
        if !thermal_dir.exists() {
            return Ok(zones);
        }
        let entries = std::fs::read_dir(thermal_dir)?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("thermal_zone") {
                continue;
            }
            let type_path = entry.path().join("type");
            let temp_path = entry.path().join("temp");
            let trip_path = entry.path().join("trip_point_0_temp");

            let zone_type = std::fs::read_to_string(&type_path)
                .unwrap_or_default()
                .trim()
                .to_string();
            let temp_str = std::fs::read_to_string(&temp_path)
                .unwrap_or_default()
                .trim()
                .to_string();
            let trip_str = std::fs::read_to_string(&trip_path)
                .unwrap_or_default()
                .trim()
                .to_string();

            let temp_millideg: i32 = temp_str.parse().unwrap_or(0);
            let trip_millideg: i32 = trip_str.parse().unwrap_or(0);

            zones.push(ThermalZone {
                name: zone_type,
                temp_millideg,
                trip_temp_millideg: trip_millideg,
            });
        }
        Ok(zones)
    }

    async fn top_cpu_process(&self) -> anyhow::Result<(String, f32)> {
        // Parse ps output for highest CPU% process.
        let output = std::process::Command::new("ps")
            .args(["-eo", "comm=,%cpu=", "--sort=-%cpu"])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(line) = stdout.lines().next() {
            let parts: Vec<&str> = line.trim().rsplitn(2, ' ').collect();
            if parts.len() == 2 {
                let cpu: f32 = parts[0].parse().unwrap_or(0.0);
                let name = parts[1].trim().to_string();
                return Ok((name, cpu));
            }
        }
        Ok(("unknown".into(), 0.0))
    }
}

/// Evaluate thermal zones and produce a notification if any zone is throttling.
/// Returns None if no zone exceeds its threshold.
pub fn evaluate_thermal_state<B: ThermalBackend>(
    zones: &[ThermalZone],
) -> Option<ThermalNotification> {
    // Find the hottest throttling zone.
    let throttling = zones.iter().filter(|z| z.is_throttling()).max_by(|a, b| {
        a.temp_millideg.cmp(&b.temp_millideg)
    })?;

    Some(ThermalNotification {
        title: "Thermal Throttling".into(),
        body: format!(
            "{} reached {:.1}°C (threshold {:.1}°C)",
            throttling.name,
            throttling.temp_celsius(),
            throttling.trip_celsius()
        ),
        urgency: Urgency::Critical,
        zone_name: throttling.name.clone(),
        temp_celsius: throttling.temp_celsius(),
    })
}

/// Format a thermal notification body including the top CPU process.
pub fn format_thermal_body(notification: &ThermalNotification, proc_name: &str, cpu_pct: f32) -> String {
    format!(
        "{}. Top process: {} ({:.0}% CPU)",
        notification.body, proc_name, cpu_pct
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl581_zone_below_threshold_does_not_trigger() {
        let zones = vec![ThermalZone {
            name: "x86_pkg_temp".into(),
            temp_millideg: 65000,
            trip_temp_millideg: 85000,
        }];
        assert!(evaluate_thermal_state::<FakeThermalBackend>(&zones).is_none());
    }

    #[test]
    fn bl581_zone_at_threshold_triggers_notification() {
        let zones = vec![ThermalZone {
            name: "x86_pkg_temp".into(),
            temp_millideg: 85000,
            trip_temp_millideg: 85000,
        }];
        let notif = evaluate_thermal_state::<FakeThermalBackend>(&zones);
        assert!(notif.is_some());
        let n = notif.unwrap();
        assert_eq!(n.zone_name, "x86_pkg_temp");
        assert!((n.temp_celsius - 85.0).abs() < 0.1);
        assert_eq!(n.urgency, Urgency::Critical);
    }

    #[test]
    fn bl581_zone_above_threshold_triggers_with_correct_temp() {
        let zones = vec![ThermalZone {
            name: "acpitz".into(),
            temp_millideg: 92500,
            trip_temp_millideg: 90000,
        }];
        let notif = evaluate_thermal_state::<FakeThermalBackend>(&zones).unwrap();
        assert_eq!(notif.zone_name, "acpitz");
        assert!((notif.temp_celsius - 92.5).abs() < 0.1);
    }

    #[test]
    fn bl581_multiple_zones_picks_hottest_throttling() {
        let zones = vec![
            ThermalZone {
                name: "zone_a".into(),
                temp_millideg: 88000,
                trip_temp_millideg: 85000,
            },
            ThermalZone {
                name: "zone_b".into(),
                temp_millideg: 95000,
                trip_temp_millideg: 90000,
            },
            ThermalZone {
                name: "zone_c".into(),
                temp_millideg: 70000,
                trip_temp_millideg: 85000, // not throttling
            },
        ];
        let notif = evaluate_thermal_state::<FakeThermalBackend>(&zones).unwrap();
        assert_eq!(notif.zone_name, "zone_b");
        assert!((notif.temp_celsius - 95.0).abs() < 0.1);
    }

    #[test]
    fn bl581_no_trip_configured_does_not_trigger() {
        let zones = vec![ThermalZone {
            name: "x86_pkg_temp".into(),
            temp_millideg: 99000,
            trip_temp_millideg: 0, // no trip point
        }];
        assert!(evaluate_thermal_state::<FakeThermalBackend>(&zones).is_none());
    }

    #[test]
    fn bl581_format_body_includes_process_info() {
        let notif = ThermalNotification {
            title: "Thermal Throttling".into(),
            body: "x86_pkg_temp reached 92.0°C (threshold 85.0°C)".into(),
            urgency: Urgency::Critical,
            zone_name: "x86_pkg_temp".into(),
            temp_celsius: 92.0,
        };
        let body = format_thermal_body(&notif, "ffmpeg", 95.0);
        assert!(body.contains("ffmpeg"));
        assert!(body.contains("95%"));
        assert!(body.contains("92.0°C"));
    }

    #[tokio::test]
    async fn bl581_fake_backend_returns_configured_zones() {
        let backend = FakeThermalBackend::new();
        backend.set_zones(vec![ThermalZone {
            name: "test_zone".into(),
            temp_millideg: 80000,
            trip_temp_millideg: 85000,
        }]);
        let zones = backend.read_zones().await.unwrap();
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].name, "test_zone");
        assert_eq!(zones[0].temp_millideg, 80000);
    }

    #[tokio::test]
    async fn bl581_fake_backend_returns_configured_process() {
        let backend = FakeThermalBackend::new();
        backend.set_top_process("stress", 98.5);
        let (name, cpu) = backend.top_cpu_process().await.unwrap();
        assert_eq!(name, "stress");
        assert!((cpu - 98.5).abs() < 0.1);
    }
}