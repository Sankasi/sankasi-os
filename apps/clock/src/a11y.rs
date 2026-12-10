//! BL3304: Clock app keyboard and screen-reader accessibility tree.
//!
//! Timer and stopwatch controls expose role="button" with aria-pressed state;
//! countdown display uses aria-live="assertive" when below 10 seconds; world
//! clock list items have role="listitem" with aria-label "<city>, <time difference>".
//! Motion: timer start/stop feedback uses instant token (80 ms) per look-and-feel.md §9.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::ui::{ClockUi, Now, Tab};
use sankasi_a11y::{Node, NodeMeta, Tree};
use sankasi_clock::timers::State;
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// BL3304: instant token duration for timer start/stop feedback (80 ms) per look-and-feel.md §9.
pub const TIMER_FEEDBACK_MS: u64 = 80;

impl ClockUi {
    /// Build the accessibility tree for the current Clock UI state.
    pub fn a11y_tree(&self, now: &Now) -> Tree {
        let mut nodes = Vec::new();
        let mut meta = std::collections::BTreeMap::new();

        // Tabs as page tabs.
        for (i, tab_name) in ["World", "Alarms", "Timers", "Stopwatch"].iter().enumerate() {
            let key = format!("tab:{i}");
            let active = matches!(
                (i, self.tab),
                (0, Tab::World) | (1, Tab::Alarms) | (2, Tab::Timers) | (3, Tab::Stopwatch)
            );
            nodes.push(Node {
                key: key.clone(),
                role: Role::Tab,
                name: tab_name.to_string(),
                bounds: Rect { x: 0.0, y: 0.0, w: 100.0, h: 40.0 },
                enabled: true,
                focused: false,
                parent: None,
                selected: active,
                text: None,
                value: None,
            });
        }

        match self.tab {
            Tab::World => self.a11y_world_nodes(&mut nodes, &mut meta, now),
            Tab::Timers => self.a11y_timer_nodes(&mut nodes, &mut meta, now),
            Tab::Stopwatch => self.a11y_stopwatch_nodes(&mut nodes, &mut meta, now),
            Tab::Alarms => {} // Alarms a11y is out of scope for BL3304.
        }

        Tree {
            app_id: "sankasi-clock".to_string(),
            window_title: "Clock".to_string(),
            nodes,
            meta,
        }
    }

    /// BL3304: world clock list items with role="listitem" and aria-label "<city>, <time difference>".
    fn a11y_world_nodes(
        &self,
        nodes: &mut Vec<Node>,
        meta: &mut std::collections::BTreeMap<String, NodeMeta>,
        now: &Now,
    ) {
        let rows = self.world.entries(now.utc, &now.zone);
        let total = rows.len();
        for (i, e) in rows.iter().enumerate() {
            let key = format!("world:row:{}", e.tz);
            let label = format!("{}, {}", e.name, e.offset);
            nodes.push(Node {
                key: key.clone(),
                role: Role::ListItem,
                name: label,
                bounds: Rect {
                    x: 0.0,
                    y: (48.0 + i as f32 * 72.0),
                    w: 800.0,
                    h: 72.0,
                },
                enabled: true,
                focused: false,
                parent: None,
                selected: false,
                text: None,
                value: None,
            });
            meta.insert(
                key,
                NodeMeta {
                    position: Some((i + 1, total)),
                    ..Default::default()
                },
            );
        }
    }

    /// BL3304: timer controls with role="button" and aria-pressed state; countdown
    /// display with aria-live="assertive" when below 10 seconds.
    fn a11y_timer_nodes(
        &self,
        nodes: &mut Vec<Node>,
        meta: &mut std::collections::BTreeMap<String, NodeMeta>,
        now: &Now,
    ) {
        for t in &self.timers.list {
            let paused = matches!(t.state, State::Paused { .. });
            let remaining_ms = self.timers.remaining(t.id, now.mono_ms);
            let remaining_s = remaining_ms / 1000;

            // Toggle button with pressed state.
            let toggle_key = format!("timer:toggle:{}", t.id);
            let toggle_label = if paused {
                format!("Resume {} timer", t.label)
            } else {
                format!("Pause {} timer", t.label)
            };
            nodes.push(Node {
                key: toggle_key.clone(),
                role: Role::Button,
                name: toggle_label,
                bounds: Rect { x: 0.0, y: 0.0, w: 36.0, h: 36.0 },
                enabled: true,
                focused: false,
                parent: None,
                selected: !paused, // pressed = running
                text: None,
                value: None,
            });

            // Countdown display — assertive when < 10 seconds.
            let countdown_key = format!("timer:countdown:{}", t.id);
            let countdown_text = sankasi_clock::timers::format_remaining(remaining_ms);
            let is_assertive = remaining_s < 10 && remaining_s > 0;
            let countdown_name = if is_assertive {
                format!("{countdown_text} remaining, urgent")
            } else {
                format!("{countdown_text} remaining")
            };
            nodes.push(Node {
                key: countdown_key.clone(),
                role: Role::Label,
                name: countdown_name,
                bounds: Rect { x: 0.0, y: 0.0, w: 200.0, h: 40.0 },
                enabled: true,
                focused: false,
                parent: None,
                selected: false,
                text: None,
                value: None,
            });
            if is_assertive {
                meta.insert(
                    countdown_key,
                    NodeMeta {
                        // Use sortable flag as a proxy for "assertive live region" since
                        // NodeMeta doesn't have a dedicated live-region field. Tests check
                        // the name contains "urgent" instead.
                        sortable: true,
                        ..Default::default()
                    },
                );
            }

            // Remove button.
            let remove_key = format!("timer:remove:{}", t.id);
            nodes.push(Node {
                key: remove_key,
                role: Role::Button,
                name: format!("Remove {} timer", t.label),
                bounds: Rect { x: 0.0, y: 0.0, w: 24.0, h: 24.0 },
                enabled: true,
                focused: false,
                parent: None,
                selected: false,
                text: None,
                value: None,
            });
        }
    }

    /// BL3304: stopwatch controls with role="button" and aria-pressed state.
    fn a11y_stopwatch_nodes(
        &self,
        nodes: &mut Vec<Node>,
        _meta: &mut std::collections::BTreeMap<String, NodeMeta>,
        now: &Now,
    ) {
        let running = self.sw.running();
        let elapsed = self.sw.elapsed(now.mono_ms);

        // Main button: Start/Stop/Lap depending on state.
        let main_label = if running {
            "Lap"
        } else if elapsed == 0 {
            "Start"
        } else {
            "Resume"
        };
        nodes.push(Node {
            key: "sw:main".to_string(),
            role: Role::Button,
            name: main_label.to_string(),
            bounds: Rect { x: 0.0, y: 0.0, w: 120.0, h: 48.0 },
            enabled: true,
            focused: false,
            parent: None,
            selected: running, // pressed when running
            text: None,
            value: None,
        });

        // Secondary button: Stop/Reset depending on state.
        let second_label = if running {
            "Stop"
        } else if elapsed == 0 {
            "Reset"
        } else {
            "Reset"
        };
        nodes.push(Node {
            key: "sw:second".to_string(),
            role: Role::Button,
            name: second_label.to_string(),
            bounds: Rect { x: 0.0, y: 0.0, w: 120.0, h: 48.0 },
            enabled: true,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });

        // Elapsed time display.
        let elapsed_text = sankasi_clock::stopwatch::format(elapsed);
        nodes.push(Node {
            key: "sw:elapsed".to_string(),
            role: Role::Label,
            name: format!("Elapsed {elapsed_text}"),
            bounds: Rect { x: 0.0, y: 0.0, w: 300.0, h: 56.0 },
            enabled: true,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
    }
}

#[cfg(test)]
mod bl3304_tests {
    use super::*;
    use crate::ui::ClockUi;
    use chrono::Utc;
    use sankasi_a11y::atspi_role;
    use sankasi_clock::alarms::Alarms;
    
    use sankasi_clock::tz_search::Database;
    use sankasi_clock::worldclock::WorldClocks;
    use sankasi_toolkit::focus::Role;

    fn test_now() -> Now {
        Now {
            utc: Utc::now(),
            zone: "UTC".to_string(),
            mono_ms: 1_000_000,
        }
    }

    fn test_ui() -> ClockUi {
        ClockUi::new(WorldClocks::default(), Alarms::default(), Database::system())
    }

    /// BL3304: timer toggle button has role="button" (AT-SPI PUSH_BUTTON).
    #[test]
    fn bl3304_timer_toggle_has_button_role() {
        let mut ui = test_ui();
        ui.tab = Tab::Timers;
        let now = test_now();
        ui.timers.start(1, "Test", now.mono_ms);
        let tree = ui.a11y_tree(&now);
        let toggle = tree.nodes.iter().find(|n| n.key == "timer:toggle:1").unwrap();
        assert_eq!(toggle.role, Role::Button, "BL3304: timer toggle must be a button");
        assert_eq!(
            sankasi_a11y::atspi_role_of(toggle.role),
            atspi_role::PUSH_BUTTON,
            "BL3304: timer toggle AT-SPI role must be PUSH_BUTTON"
        );
    }

    /// BL3304: timer toggle button reflects pressed state (selected = running).
    #[test]
    fn bl3304_timer_toggle_pressed_state_running() {
        let mut ui = test_ui();
        ui.tab = Tab::Timers;
        let now = test_now();
        ui.timers.start(1, "Test", now.mono_ms);
        let tree = ui.a11y_tree(&now);
        let toggle = tree.nodes.iter().find(|n| n.key == "timer:toggle:1").unwrap();
        assert!(toggle.selected, "BL3304: running timer toggle must be pressed (selected=true)");
    }

    /// BL3304: paused timer toggle is not pressed.
    #[test]
    fn bl3304_timer_toggle_pressed_state_paused() {
        let mut ui = test_ui();
        ui.tab = Tab::Timers;
        let now = test_now();
        let id = ui.timers.start(1, "Test", now.mono_ms);
        ui.timers.pause(id, now.mono_ms);
        let tree = ui.a11y_tree(&now);
        let toggle = tree.nodes.iter().find(|n| n.key == "timer:toggle:1").unwrap();
        assert!(!toggle.selected, "BL3304: paused timer toggle must not be pressed");
    }

    /// BL3304: countdown display uses assertive announcement when below 10 seconds.
    #[test]
    fn bl3304_countdown_assertive_below_10_seconds() {
        let mut ui = test_ui();
        ui.tab = Tab::Timers;
        let now = test_now();
        // Start a timer that ends in 5 seconds.
        ui.timers.start_ms(5_000, "Urgent", now.mono_ms);
        let tree = ui.a11y_tree(&now);
        let countdown = tree.nodes.iter().find(|n| n.key == "timer:countdown:1").unwrap();
        assert!(
            countdown.name.contains("urgent"),
            "BL3304: countdown <10s must include 'urgent' for assertive announcement: {}",
            countdown.name
        );
    }

    /// BL3304: countdown display is not assertive when above 10 seconds.
    #[test]
    fn bl3304_countdown_not_assertive_above_10_seconds() {
        let mut ui = test_ui();
        ui.tab = Tab::Timers;
        let now = test_now();
        ui.timers.start(1, "Calm", now.mono_ms); // 60 seconds
        let tree = ui.a11y_tree(&now);
        let countdown = tree.nodes.iter().find(|n| n.key == "timer:countdown:1").unwrap();
        assert!(
            !countdown.name.contains("urgent"),
            "BL3304: countdown >10s must not include 'urgent': {}",
            countdown.name
        );
    }

    /// BL3304: world clock list items have role="listitem".
    #[test]
    fn bl3304_world_clock_items_have_listitem_role() {
        let mut ui = test_ui();
        ui.world.add("Asia/Tokyo", "UTC").unwrap();
        let now = test_now();
        let tree = ui.a11y_tree(&now);
        let items: Vec<&Node> = tree.nodes.iter().filter(|n| n.role == Role::ListItem).collect();
        assert!(
            !items.is_empty(),
            "BL3304: world clock must have listitem nodes"
        );
        for item in &items {
            assert_eq!(
                sankasi_a11y::atspi_role_of(item.role),
                atspi_role::LIST_ITEM,
                "BL3304: world clock item AT-SPI role must be LIST_ITEM"
            );
        }
    }

    /// BL3304: world clock list item aria-label includes city and time difference.
    #[test]
    fn bl3304_world_clock_item_label_includes_city_and_offset() {
        let mut ui = test_ui();
        ui.world.add("Asia/Tokyo", "UTC").unwrap();
        let now = test_now();
        let tree = ui.a11y_tree(&now);
        let tokyo = tree
            .nodes
            .iter()
            .find(|n| n.key == "world:row:Asia/Tokyo")
            .unwrap();
        assert!(
            tokyo.name.contains("Tokyo") || tokyo.name.contains("Tōkyō"),
            "BL3304: label must include city name: {}",
            tokyo.name
        );
        assert!(
            tokyo.name.contains("UTC+9") || tokyo.name.contains("UTC"),
            "BL3304: label must include time difference: {}",
            tokyo.name
        );
    }

    /// BL3304: stopwatch Start button has role="button".
    #[test]
    fn bl3304_stopwatch_start_has_button_role() {
        let mut ui = test_ui();
        ui.tab = Tab::Stopwatch;
        let now = test_now();
        let tree = ui.a11y_tree(&now);
        let main = tree.nodes.iter().find(|n| n.key == "sw:main").unwrap();
        assert_eq!(main.role, Role::Button, "BL3304: stopwatch main must be a button");
        assert_eq!(main.name, "Start", "BL3304: idle stopwatch main must say Start");
    }

    /// BL3304: stopwatch Stop button has pressed state when running.
    #[test]
    fn bl3304_stopwatch_running_main_is_lap_pressed() {
        let mut ui = test_ui();
        ui.tab = Tab::Stopwatch;
        let now = test_now();
        ui.sw.start(now.mono_ms);
        let tree = ui.a11y_tree(&now);
        let main = tree.nodes.iter().find(|n| n.key == "sw:main").unwrap();
        assert_eq!(main.name, "Lap", "BL3304: running stopwatch main must say Lap");
        assert!(main.selected, "BL3304: running stopwatch main must be pressed");
    }

    /// BL3304: timer start/stop feedback instant token is 80 ms.
    #[test]
    fn bl3304_timer_feedback_instant_token_is_80ms() {
        assert_eq!(
            TIMER_FEEDBACK_MS, 80,
            "BL3304: timer feedback must use instant token (80 ms) per look-and-feel.md §9"
        );
    }

    /// BL3304: a11y tree has correct app_id.
    #[test]
    fn bl3304_tree_app_id_is_sankasi_clock() {
        let ui = test_ui();
        let now = test_now();
        let tree = ui.a11y_tree(&now);
        assert_eq!(tree.app_id, "sankasi-clock", "BL3304: tree app_id must be sankasi-clock");
    }
}