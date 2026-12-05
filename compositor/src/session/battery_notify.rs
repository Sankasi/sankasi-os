//! BL209: Battery and power notifications via UPower (or sysfs fallback).
//!
//! Monitors battery state and emits notifications for:
//! - Low battery (≤20%, not charging)
//! - Critical battery (≤5%, not charging) — triggers suspend action
//! - Charging state changes (plugged/unplugged)
//!
//! Uses a fake UPower backend for testing without real hardware or D-Bus.

use serde::{Deserialize, Serialize};

/// Battery state snapshot from UPower or sysfs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryInfo {
    /// Whether a battery is present.
    pub present: bool,
    /// Charge percentage 0–100.
    pub percent: u8,
    /// Whether the battery is currently charging.
    pub charging: bool,
    /// Whether AC power is connected (may differ from charging if full).
    pub on_ac: bool,
}

impl Default for BatteryInfo {
    fn default() -> Self {
        Self {
            present: false,
            percent: 0,
            charging: false,
            on_ac: false,
        }
    }
}

/// Notification events emitted by the battery monitor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatteryEvent {
    /// Battery dropped to ≤20% while discharging.
    LowBattery { percent: u8 },
    /// Battery dropped to ≤5% while discharging; critical action recommended.
    CriticalBattery { percent: u8 },
    /// Charger was plugged in.
    ChargingStarted,
    /// Charger was unplugged.
    ChargingStopped,
}

/// Thresholds for battery notifications.
pub const LOW_BATTERY_THRESHOLD: u8 = 20;
pub const CRITICAL_BATTERY_THRESHOLD: u8 = 5;

/// Backend trait abstracting UPower/sysfs reads for testability.
pub trait BatteryBackend {
    /// Read current battery state.
    fn read_battery(&self) -> BatteryInfo;
}

/// Fake UPower backend for testing without real hardware or D-Bus.
#[derive(Clone, Debug)]
pub struct FakeUPower {
    info: BatteryInfo,
}

impl FakeUPower {
    pub fn new(info: BatteryInfo) -> Self {
        Self { info }
    }

    /// Create a fake backend simulating a laptop at 50% on AC.
    pub fn laptop_half_charged() -> Self {
        Self::new(BatteryInfo {
            present: true,
            percent: 50,
            charging: true,
            on_ac: true,
        })
    }

    /// Create a fake backend simulating a laptop at 15% discharging (low).
    pub fn laptop_low() -> Self {
        Self::new(BatteryInfo {
            present: true,
            percent: 15,
            charging: false,
            on_ac: false,
        })
    }

    /// Create a fake backend simulating a laptop at 3% discharging (critical).
    pub fn laptop_critical() -> Self {
        Self::new(BatteryInfo {
            present: true,
            percent: 3,
            charging: false,
            on_ac: false,
        })
    }

    /// Create a fake backend with no battery (desktop).
    pub fn desktop() -> Self {
        Self::new(BatteryInfo::default())
    }

    /// Update the simulated battery state (for multi-step tests).
    pub fn set_info(&mut self, info: BatteryInfo) {
        self.info = info;
    }
}

impl BatteryBackend for FakeUPower {
    fn read_battery(&self) -> BatteryInfo {
        self.info.clone()
    }
}

/// Real sysfs backend reading from /sys/class/power_supply/.
pub struct SysfsBattery;

impl BatteryBackend for SysfsBattery {
    fn read_battery(&self) -> BatteryInfo {
        let base = std::path::Path::new("/sys/class/power_supply");
        // Find first BAT* directory.
        let bat_dir = match std::fs::read_dir(base) {
            Ok(entries) => entries
                .flatten()
                .find(|e| {
                    e.file_name()
                        .to_str()
                        .map(|n| n.starts_with("BAT"))
                        .unwrap_or(false)
                })
                .map(|e| e.path()),
            Err(_) => None,
        };

        let Some(dir) = bat_dir else {
            return BatteryInfo::default();
        };

        let read_attr = |name: &str| -> Option<String> {
            std::fs::read_to_string(dir.join(name))
                .ok()
                .map(|s| s.trim().to_string())
        };

        let capacity = read_attr("capacity")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);

        let status = read_attr("status").unwrap_or_default();
        let charging = status == "Charging";
        let on_ac = status == "Charging" || status == "Full" || status == "Not charging";

        BatteryInfo {
            present: true,
            percent: capacity.min(100),
            charging,
            on_ac,
        }
    }
}

/// Battery monitor that tracks state transitions and emits events.
pub struct BatteryMonitor<B: BatteryBackend> {
    backend: B,
    last_info: Option<BatteryInfo>,
    /// Whether we've already fired the low battery event for this discharge cycle.
    low_notified: bool,
    /// Whether we've already fired the critical battery event for this discharge cycle.
    critical_notified: bool,
}

impl<B: BatteryBackend> BatteryMonitor<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            last_info: None,
            low_notified: false,
            critical_notified: false,
        }
    }

    /// Poll the battery and return any events that occurred since the last poll.
    /// Call this periodically (e.g., every 30 seconds) from the compositor main loop.
    pub fn poll(&mut self) -> Vec<BatteryEvent> {
        let info = self.backend.read_battery();
        let mut events = Vec::new();

        if !info.present {
            self.last_info = Some(info);
            return events;
        }

        // Charging state change detection.
        if let Some(ref prev) = self.last_info {
            if prev.charging != info.charging && info.present {
                if info.charging {
                    events.push(BatteryEvent::ChargingStarted);
                    // Reset notification flags when plugging in.
                    self.low_notified = false;
                    self.critical_notified = false;
                } else {
                    events.push(BatteryEvent::ChargingStopped);
                }
            }
        }

        // Low battery notification (only when discharging).
        if !info.charging
            && info.percent <= LOW_BATTERY_THRESHOLD
            && !self.low_notified
        {
            events.push(BatteryEvent::LowBattery {
                percent: info.percent,
            });
            self.low_notified = true;
        }

        // Critical battery notification (only when discharging).
        if !info.charging
            && info.percent <= CRITICAL_BATTERY_THRESHOLD
            && !self.critical_notified
        {
            events.push(BatteryEvent::CriticalBattery {
                percent: info.percent,
            });
            self.critical_notified = true;
        }

        // Reset flags when battery recovers above thresholds while discharging.
        if !info.charging {
            if info.percent > LOW_BATTERY_THRESHOLD {
                self.low_notified = false;
            }
            if info.percent > CRITICAL_BATTERY_THRESHOLD {
                self.critical_notified = false;
            }
        }

        self.last_info = Some(info);
        events
    }

    /// Get the most recent battery info.
    pub fn current_info(&self) -> Option<&BatteryInfo> {
        self.last_info.as_ref()
    }
}

/// Format a battery event as a notification summary and body for the notification daemon.
pub fn event_to_notification(event: &BatteryEvent) -> (&'static str, String) {
    match event {
        BatteryEvent::LowBattery { percent } => (
            "Low Battery",
            format!("{}% remaining. Connect your charger.", percent),
        ),
        BatteryEvent::CriticalBattery { percent } => (
            "Critical Battery",
            format!(
                "{}% remaining! System will suspend soon to prevent data loss.",
                percent
            ),
        ),
        BatteryEvent::ChargingStarted => ("Charging", "Power adapter connected.".to_string()),
        BatteryEvent::ChargingStopped => (
            "On Battery",
            "Power adapter disconnected.".to_string(),
        ),
    }
}

#[cfg(test)]
mod bl209_tests {
    use super::*;

    #[test]
    fn bl209_fake_upower_laptop_half_charged() {
        let fake = FakeUPower::laptop_half_charged();
        let info = fake.read_battery();
        assert!(info.present);
        assert_eq!(info.percent, 50);
        assert!(info.charging);
        assert!(info.on_ac);
    }

    #[test]
    fn bl209_fake_upower_desktop_no_battery() {
        let fake = FakeUPower::desktop();
        let info = fake.read_battery();
        assert!(!info.present);
        assert_eq!(info.percent, 0);
    }

    #[test]
    fn bl209_monitor_emits_low_battery_event() {
        let fake = FakeUPower::laptop_low();
        let mut monitor = BatteryMonitor::new(fake);

        let events = monitor.poll();
        assert!(
            events.iter().any(|e| matches!(e, BatteryEvent::LowBattery { percent: 15 })),
            "should emit LowBattery at 15%: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_emits_critical_battery_event() {
        let fake = FakeUPower::laptop_critical();
        let mut monitor = BatteryMonitor::new(fake);

        let events = monitor.poll();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BatteryEvent::CriticalBattery { percent: 3 })),
            "should emit CriticalBattery at 3%: {:?}",
            events
        );
        // Should also emit LowBattery since 3% < 20%.
        assert!(
            events.iter().any(|e| matches!(e, BatteryEvent::LowBattery { .. })),
            "should also emit LowBattery at 3%: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_does_not_emit_low_when_charging() {
        let fake = FakeUPower::new(BatteryInfo {
            present: true,
            percent: 10,
            charging: true,
            on_ac: true,
        });
        let mut monitor = BatteryMonitor::new(fake);

        let events = monitor.poll();
        assert!(
            !events.iter().any(|e| matches!(e, BatteryEvent::LowBattery { .. })),
            "should NOT emit LowBattery when charging at 10%: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_emits_charging_started_on_plug_in() {
        let mut fake = FakeUPower::new(BatteryInfo {
            present: true,
            percent: 40,
            charging: false,
            on_ac: false,
        });
        let mut monitor = BatteryMonitor::new(fake.clone());

        // First poll establishes baseline (discharging).
        let _ = monitor.poll();

        // Simulate plugging in.
        fake.set_info(BatteryInfo {
            present: true,
            percent: 40,
            charging: true,
            on_ac: true,
        });
        monitor.backend = fake;

        let events = monitor.poll();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BatteryEvent::ChargingStarted)),
            "should emit ChargingStarted: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_emits_charging_stopped_on_unplug() {
        let mut fake = FakeUPower::laptop_half_charged();
        let mut monitor = BatteryMonitor::new(fake.clone());

        // First poll establishes baseline (charging).
        let _ = monitor.poll();

        // Simulate unplugging.
        fake.set_info(BatteryInfo {
            present: true,
            percent: 50,
            charging: false,
            on_ac: false,
        });
        monitor.backend = fake;

        let events = monitor.poll();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BatteryEvent::ChargingStopped)),
            "should emit ChargingStopped: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_no_duplicate_low_battery_events() {
        let fake = FakeUPower::laptop_low();
        let mut monitor = BatteryMonitor::new(fake);

        // First poll should emit LowBattery.
        let events1 = monitor.poll();
        assert!(events1.iter().any(|e| matches!(e, BatteryEvent::LowBattery { .. })));

        // Second poll with same state should NOT emit again.
        let events2 = monitor.poll();
        assert!(
            !events2.iter().any(|e| matches!(e, BatteryEvent::LowBattery { .. })),
            "should not re-emit LowBattery without state change: {:?}",
            events2
        );
    }

    #[test]
    fn bl209_monitor_resets_low_flag_when_plugged_in() {
        let mut fake = FakeUPower::laptop_low();
        let mut monitor = BatteryMonitor::new(fake.clone());

        // First poll emits LowBattery.
        let _ = monitor.poll();

        // Plug in.
        fake.set_info(BatteryInfo {
            present: true,
            percent: 15,
            charging: true,
            on_ac: true,
        });
        monitor.backend = fake.clone();
        let _ = monitor.poll();

        // Unplug again at same level — should re-emit LowBattery.
        fake.set_info(BatteryInfo {
            present: true,
            percent: 15,
            charging: false,
            on_ac: false,
        });
        monitor.backend = fake;
        let events = monitor.poll();
        assert!(
            events.iter().any(|e| matches!(e, BatteryEvent::LowBattery { .. })),
            "should re-emit LowBattery after plug/unplug cycle: {:?}",
            events
        );
    }

    #[test]
    fn bl209_monitor_no_events_for_desktop() {
        let fake = FakeUPower::desktop();
        let mut monitor = BatteryMonitor::new(fake);

        let events = monitor.poll();
        assert!(
            events.is_empty(),
            "desktop with no battery should produce no events: {:?}",
            events
        );
    }

    #[test]
    fn bl209_event_to_notification_formats_correctly() {
        let (summary, body) =
            event_to_notification(&BatteryEvent::LowBattery { percent: 18 });
        assert_eq!(summary, "Low Battery");
        assert!(body.contains("18%"));

        let (summary, body) =
            event_to_notification(&BatteryEvent::CriticalBattery { percent: 3 });
        assert_eq!(summary, "Critical Battery");
        assert!(body.contains("suspend"));

        let (summary, _) = event_to_notification(&BatteryEvent::ChargingStarted);
        assert_eq!(summary, "Charging");

        let (summary, _) = event_to_notification(&BatteryEvent::ChargingStopped);
        assert_eq!(summary, "On Battery");
    }

    #[test]
    fn bl209_sysfs_backend_does_not_panic_without_battery() {
        // SysfsBattery should return default (no battery) gracefully.
        let backend = SysfsBattery;
        let info = backend.read_battery();
        // On CI/headless there's usually no battery; just verify no panic.
        assert!(info.percent <= 100);
    }

    #[test]
    fn bl209_battery_info_serialization_roundtrip() {
        let info = BatteryInfo {
            present: true,
            percent: 72,
            charging: false,
            on_ac: false,
        };
        let json = serde_json::to_string(&info).unwrap();
        let deserialized: BatteryInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(info, deserialized);
    }

    #[test]
    fn bl209_thresholds_are_sane() {
        assert!(
            CRITICAL_BATTERY_THRESHOLD < LOW_BATTERY_THRESHOLD,
            "critical threshold must be lower than low threshold"
        );
        assert!(LOW_BATTERY_THRESHOLD <= 30, "low threshold should be ≤30%");
        assert!(
            CRITICAL_BATTERY_THRESHOLD <= 10,
            "critical threshold should be ≤10%"
        );
    }
}