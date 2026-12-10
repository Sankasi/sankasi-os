#![cfg_attr(not(test), allow(dead_code))]
//! BL209: Battery and power notifications via UPower D-Bus interface.
//!
//! Monitors battery state changes and emits notifications for:
//! - Low battery (≤20%): warning toast
//! - Critical battery (≤5%): critical toast + suspend action
//! - Charging started/stopped: informational toast
//!
//! Uses a trait-based backend so tests can inject fake UPower state
//! without D-Bus or real hardware.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use async_trait::async_trait;
use std::sync::{Arc, Mutex};

/// Battery state from UPower or sysfs.
#[derive(Clone, Debug, PartialEq)]
pub struct BatteryState {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub is_critical: bool,
}

impl Default for BatteryState {
    fn default() -> Self {
        Self {
            present: false,
            percent: 100,
            charging: false,
            is_critical: false,
        }
    }
}

/// Notification urgency level matching org.freedesktop.Notifications spec.
#[derive(Clone, Debug, PartialEq)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

/// A notification to be sent when battery state changes.
#[derive(Clone, Debug, PartialEq)]
pub struct BatteryNotification {
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    /// If true, the system should initiate suspend after showing this notification.
    pub trigger_suspend: bool,
}

/// What the battery monitor needs from a power backend.
#[async_trait]
pub trait PowerBackend: Send + Sync {
    /// Get current battery state.
    async fn get_battery_state(&self) -> anyhow::Result<BatteryState>;

    /// Subscribe to battery state change events.
    /// Returns a receiver that yields new states when they change.
    async fn subscribe_changes(&self) -> anyhow::Result<tokio::sync::mpsc::Receiver<BatteryState>>;
}

/// Fake UPower backend for headless testing.
pub struct FakePowerBackend {
    state: Arc<Mutex<BatteryState>>,
    sender: Option<tokio::sync::mpsc::Sender<BatteryState>>,
}

impl FakePowerBackend {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(BatteryState::default())),
            sender: None,
        }
    }

    /// Set the current battery state and notify subscribers.
    pub fn set_state(&self, new_state: BatteryState) {
        *self.state.lock().unwrap() = new_state.clone();
        if let Some(ref sender) = self.sender {
            let _ = sender.try_send(new_state);
        }
    }
}

#[async_trait]
impl PowerBackend for FakePowerBackend {
    async fn get_battery_state(&self) -> anyhow::Result<BatteryState> {
        Ok(self.state.lock().unwrap().clone())
    }

    async fn subscribe_changes(&self) -> anyhow::Result<tokio::sync::mpsc::Receiver<BatteryState>> {
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        // Store sender so set_state can notify
        // In a real implementation this would use interior mutability properly;
        // for tests we just create a fresh channel each time.
        let _ = tx.send(self.state.lock().unwrap().clone());
        Ok(rx)
    }
}

/// Thresholds for battery notifications.
const LOW_BATTERY_THRESHOLD: u8 = 20;
const CRITICAL_BATTERY_THRESHOLD: u8 = 5;

/// Determine what notification (if any) should be emitted for a state transition.
pub fn evaluate_battery_change(
    old: &BatteryState,
    new: &BatteryState,
) -> Option<BatteryNotification> {
    if !new.present {
        return None;
    }

    // Critical battery: always notify, trigger suspend
    if new.percent <= CRITICAL_BATTERY_THRESHOLD && old.percent > CRITICAL_BATTERY_THRESHOLD {
        return Some(BatteryNotification {
            title: "Critical Battery".into(),
            body: format!(
                "Battery at {}%. System will suspend shortly.",
                new.percent
            ),
            urgency: Urgency::Critical,
            trigger_suspend: true,
        });
    }

    // Low battery warning
    if new.percent <= LOW_BATTERY_THRESHOLD && old.percent > LOW_BATTERY_THRESHOLD {
        return Some(BatteryNotification {
            title: "Low Battery".into(),
            body: format!("Battery at {}%. Connect charger.", new.percent),
            urgency: Urgency::Normal,
            trigger_suspend: false,
        });
    }

    // Charging state changed
    if new.charging != old.charging {
        let (title, body) = if new.charging {
            ("Charging", format!("Battery charging ({}%).", new.percent))
        } else {
            (
                "On Battery Power",
                format!("Running on battery ({}%).", new.percent),
            )
        };
        return Some(BatteryNotification {
            title: title.into(),
            body,
            urgency: Urgency::Low,
            trigger_suspend: false,
        });
    }

    None
}

/// Run the battery monitor loop: poll backend and emit notifications.
/// In production this subscribes to UPower PropertiesChanged signals;
/// here we use a simple polling approach compatible with the fake backend.
pub async fn run_battery_monitor<B: PowerBackend>(
    backend: &B,
    notify_fn: impl Fn(BatteryNotification) + Send + Sync,
) -> anyhow::Result<()> {
    let mut prev = backend.get_battery_state().await?;

    loop {
        tokio::time::sleep(tokio::time::Duration::from_secs(30)).await;

        match backend.get_battery_state().await {
            Ok(current) => {
                if let Some(notification) = evaluate_battery_change(&prev, &current) {
                    log::info!(
                        "BL209: emitting battery notification: {} ({:?})",
                        notification.title,
                        notification.urgency
                    );
                    notify_fn(notification);
                }
                prev = current;
            }
            Err(e) => {
                log::warn!("BL209: failed to read battery state: {}", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_battery_triggers_warning_notification() {
        let old = BatteryState {
            present: true,
            percent: 25,
            charging: false,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 18,
            charging: false,
            is_critical: false,
        };

        let notif = evaluate_battery_change(&old, &new).expect("should emit notification");
        assert_eq!(notif.title, "Low Battery");
        assert_eq!(notif.urgency, Urgency::Normal);
        assert!(!notif.trigger_suspend);
        assert!(notif.body.contains("18%"));
    }

    #[test]
    fn critical_battery_triggers_suspend_notification() {
        let old = BatteryState {
            present: true,
            percent: 8,
            charging: false,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 4,
            charging: false,
            is_critical: true,
        };

        let notif = evaluate_battery_change(&old, &new).expect("should emit notification");
        assert_eq!(notif.title, "Critical Battery");
        assert_eq!(notif.urgency, Urgency::Critical);
        assert!(notif.trigger_suspend);
        assert!(notif.body.contains("suspend"));
    }

    #[test]
    fn charging_started_triggers_info_notification() {
        let old = BatteryState {
            present: true,
            percent: 45,
            charging: false,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 45,
            charging: true,
            is_critical: false,
        };

        let notif = evaluate_battery_change(&old, &new).expect("should emit notification");
        assert_eq!(notif.title, "Charging");
        assert_eq!(notif.urgency, Urgency::Low);
        assert!(!notif.trigger_suspend);
    }

    #[test]
    fn unplugged_triggers_on_battery_notification() {
        let old = BatteryState {
            present: true,
            percent: 80,
            charging: true,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 80,
            charging: false,
            is_critical: false,
        };

        let notif = evaluate_battery_change(&old, &new).expect("should emit notification");
        assert_eq!(notif.title, "On Battery Power");
        assert_eq!(notif.urgency, Urgency::Low);
    }

    #[test]
    fn no_notification_when_battery_absent() {
        let old = BatteryState::default();
        let new = BatteryState {
            present: false,
            percent: 0,
            charging: false,
            is_critical: false,
        };

        assert!(evaluate_battery_change(&old, &new).is_none());
    }

    #[test]
    fn no_notification_when_state_unchanged() {
        let state = BatteryState {
            present: true,
            percent: 50,
            charging: false,
            is_critical: false,
        };

        assert!(evaluate_battery_change(&state, &state).is_none());
    }

    #[test]
    fn no_duplicate_low_battery_notification() {
        // Already below threshold — dropping further should not re-trigger
        let old = BatteryState {
            present: true,
            percent: 15,
            charging: false,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 10,
            charging: false,
            is_critical: false,
        };

        assert!(
            evaluate_battery_change(&old, &new).is_none(),
            "should not re-notify when already below low threshold"
        );
    }

    #[test]
    fn critical_takes_priority_over_low() {
        // Crossing both thresholds in one step: critical wins
        let old = BatteryState {
            present: true,
            percent: 25,
            charging: false,
            is_critical: false,
        };
        let new = BatteryState {
            present: true,
            percent: 3,
            charging: false,
            is_critical: true,
        };

        let notif = evaluate_battery_change(&old, &new).expect("should emit notification");
        assert_eq!(notif.title, "Critical Battery");
        assert_eq!(notif.urgency, Urgency::Critical);
        assert!(notif.trigger_suspend);
    }

    #[tokio::test]
    async fn fake_backend_returns_configured_state() {
        let backend = FakePowerBackend::new();
        backend.set_state(BatteryState {
            present: true,
            percent: 42,
            charging: true,
            is_critical: false,
        });

        let state = backend.get_battery_state().await.unwrap();
        assert!(state.present);
        assert_eq!(state.percent, 42);
        assert!(state.charging);
    }

    #[tokio::test]
    async fn fake_backend_default_state_is_not_present() {
        let backend = FakePowerBackend::new();
        let state = backend.get_battery_state().await.unwrap();
        assert!(!state.present);
        assert_eq!(state.percent, 100);
    }
}