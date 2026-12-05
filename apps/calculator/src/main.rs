//! BL2672: Sankasi OS Calculator with history panel.
//!
//! A simple calculator application with expression evaluation and a history
//! panel accessible via the H key. History stores the last 50 calculations
//! in XDG_DATA_HOME/sankasi-calculator/history.json, pruned on launch.
//! The history panel shows timestamp, expression, and result for each entry;
//! clicking an entry reinserts its expression into the display. Clearing
//! history requires confirmation.

mod history;
mod gui;

use std::io::{self, Write};

/// BL2671: calculator mode — basic or scientific.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcMode {
    /// Basic mode: +−×÷, =, C, backspace, decimal.
    Basic,
    /// Scientific mode: adds sin, cos, tan, log, ln, √, ^, π, e, parentheses.
    Scientific,
}

/// Application state.
struct CalculatorApp {
    /// Current expression being typed.
    display: String,
    /// Last computed result (shown after =).
    last_result: Option<String>,
    /// Whether the history panel is visible.
    history_visible: bool,
    /// Whether the clear-confirmation dialog is visible.
    confirm_clear_visible: bool,
    /// Cached history entries (newest first) for display.
    history_entries: Vec<history::HistoryEntry>,
    /// BL2671: current calculator mode (basic or scientific).
    mode: CalcMode,
}

impl CalculatorApp {
    fn new() -> Self {
        // Prune history on launch per BL2672 design decision.
        let _ = history::load_history();
        CalculatorApp {
            display: String::new(),
            last_result: None,
            history_visible: false,
            confirm_clear_visible: false,
            history_entries: history::entries_newest_first(),
            mode: CalcMode::Basic,
        }
    }

    /// Handle a character input (digit, operator, parenthesis, dot).
    fn input_char(&mut self, c: char) {
        // If we just computed a result and user types an operator, continue with result
        if let Some(ref result) = self.last_result {
            if "+-*/".contains(c) {
                self.display = result.clone();
                self.last_result = None;
            } else if c.is_ascii_digit() || c == '.' {
                // Start fresh expression
                self.display.clear();
                self.last_result = None;
            }
        }
        self.display.push(c);
    }

    /// Handle backspace.
    fn backspace(&mut self) {
        if self.last_result.is_some() {
            self.display.clear();
            self.last_result = None;
        } else {
            self.display.pop();
        }
    }

    /// Evaluate the current expression and record to history.
    fn evaluate(&mut self) {
        let expr = self.display.trim().to_string();
        if expr.is_empty() {
            return;
        }
        match sankasi_calculator::eval_expression(&expr) {
            sankasi_calculator::EvalResult::Ok(value) => {
                let result = format_result(value);
                // Record to history
                let _ = history::record_calculation(&expr, &result);
                self.history_entries = history::entries_newest_first();
                self.last_result = Some(result.clone());
                self.display = result;
            }
            sankasi_calculator::EvalResult::Err(e) => {
                let msg = e.message().to_string();
                self.last_result = Some(msg.clone());
                self.display = msg;
            }
        }
    }

    /// Toggle history panel visibility.
    fn toggle_history(&mut self) {
        self.history_visible = !self.history_visible;
        if self.history_visible {
            self.history_entries = history::entries_newest_first();
        }
        self.confirm_clear_visible = false;
    }

    /// Reinsert a history entry's expression into the display.
    fn select_history_entry(&mut self, index: usize) {
        if index < self.history_entries.len() {
            self.display = self.history_entries[index].expression.clone();
            self.last_result = None;
            self.history_visible = false;
        }
    }

    /// Show clear confirmation dialog.
    fn request_clear(&mut self) {
        self.confirm_clear_visible = true;
    }

    /// Confirm and execute history clear.
    fn confirm_clear(&mut self) {
        let _ = history::clear_history();
        self.history_entries.clear();
        self.confirm_clear_visible = false;
    }

    /// Cancel clear confirmation.
    fn cancel_clear(&mut self) {
        self.confirm_clear_visible = false;
    }

    /// Clear the current display.
    fn clear_display(&mut self) {
        self.display.clear();
        self.last_result = None;
    }

    /// BL2671: toggle between basic and scientific mode, preserving the
    /// current expression so the user does not lose their input.
    fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            CalcMode::Basic => CalcMode::Scientific,
            CalcMode::Scientific => CalcMode::Basic,
        };
    }
}

/// BL2671: layout constants per spec.
pub const BASIC_HEIGHT: u32 = 320;
pub const SCIENTIFIC_HEIGHT: u32 = 440;
pub const MODE_SLIDE_MS: u64 = 200;
pub const DISPLAY_FONT_SIZE: f32 = 24.0;

/// Headless test harness: simulates 60 calculations and verifies history.
#[cfg(test)]
mod bl2672_tests {
    use super::*;
    use std::sync::Mutex;
    // BL2672: serialize env var access across parallel tests
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn bl2672_sixty_calculations_prunes_to_fifty() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("sixty");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        let mut app = CalculatorApp::new();

        // Perform 60 calculations
        for i in 0..60 {
            app.display = format!("{i} + 1");
            app.evaluate();
        }

        // History must contain exactly 50 entries
        assert_eq!(app.history_entries.len(), history::MAX_HISTORY,
            "BL2672: history must show {expected} most recent after 60 calculations",
            expected = history::MAX_HISTORY);

        // Newest entry must be "59 + 1" = "60"
        assert_eq!(app.history_entries[0].expression, "59 + 1",
            "BL2672: newest history entry must be the 60th calculation");
        assert_eq!(app.history_entries[0].result, "60");

        // Oldest surviving entry must be "10 + 1" = "11"
        assert_eq!(app.history_entries[49].expression, "10 + 1",
            "BL2672: oldest surviving entry must be the 11th calculation");

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2672_click_repopulates_display() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("click");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        let mut app = CalculatorApp::new();

        // Perform a few calculations
        app.display = "2 + 3".into();
        app.evaluate();
        app.display = "10 * 5".into();
        app.evaluate();
        app.display = "100 / 4".into();
        app.evaluate();

        // Open history and click the second entry (10 * 5)
        app.toggle_history();
        assert!(app.history_visible);
        app.select_history_entry(1);

        // Display must now show "10 * 5"
        assert_eq!(app.display, "10 * 5",
            "BL2672: clicking history entry must repopulate display with its expression");
        assert!(!app.history_visible,
            "BL2672: history panel must close after selecting an entry");

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2672_clear_requires_confirmation_then_empties() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("confirm");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        let mut app = CalculatorApp::new();

        // Add some history
        app.display = "1 + 1".into();
        app.evaluate();
        app.display = "2 + 2".into();
        app.evaluate();
        assert_eq!(app.history_entries.len(), 2);

        // Request clear — must show confirmation, not clear immediately
        app.request_clear();
        assert!(app.confirm_clear_visible,
            "BL2672: clear must require confirmation");
        assert_eq!(app.history_entries.len(), 2,
            "BL2672: history must NOT be cleared before confirmation");

        // Confirm clear
        app.confirm_clear();
        assert_eq!(app.history_entries.len(), 0,
            "BL2672: history must be empty after confirmed clear");
        assert!(!app.confirm_clear_visible,
            "BL2672: confirmation dialog must close after clear");

        // Verify persistence: reload must also be empty
        let reloaded = history::load_history();
        assert_eq!(reloaded.entries.len(), 0,
            "BL2672: cleared history must persist across reload");

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2672_cancel_clear_preserves_history() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("cancel");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        let mut app = CalculatorApp::new();
        app.display = "7 * 8".into();
        app.evaluate();

        app.request_clear();
        app.cancel_clear();

        assert!(!app.confirm_clear_visible);
        assert_eq!(app.history_entries.len(), 1,
            "BL2672: cancelling clear must preserve history");

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2672_persistence_survives_restart() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("restart");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        // First "session": perform calculations
        {
            let mut app = CalculatorApp::new();
            app.display = "42 / 6".into();
            app.evaluate();
            app.display = "99 - 1".into();
            app.evaluate();
        }

        // Second "session": verify history survived
        {
            let app = CalculatorApp::new();
            assert_eq!(app.history_entries.len(), 2,
                "BL2672: history must survive app restart");
            assert_eq!(app.history_entries[0].expression, "99 - 1");
            assert_eq!(app.history_entries[1].expression, "42 / 6");
        }

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2672_h_key_toggles_history_panel() {
        let _lock = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let data_home = dir.path().join("toggle");
        std::fs::create_dir_all(&data_home).unwrap();
        std::env::set_var("XDG_DATA_HOME", &data_home);

        let mut app = CalculatorApp::new();
        assert!(!app.history_visible);

        app.toggle_history();
        assert!(app.history_visible, "BL2672: H key must open history panel");

        app.toggle_history();
        assert!(!app.history_visible, "BL2672: H key must close history panel");

        std::env::remove_var("XDG_DATA_HOME");
    }
}

// ---------------------------------------------------------------------------
// BL2671: basic/scientific mode tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2671_tests {
    use super::*;

    #[test]
    fn bl2671_default_mode_is_basic() {
        let app = CalculatorApp::new();
        assert_eq!(app.mode, CalcMode::Basic, "BL2671: default mode must be Basic");
    }

    #[test]
    fn bl2671_toggle_mode_switches_between_basic_and_scientific() {
        let mut app = CalculatorApp::new();
        assert_eq!(app.mode, CalcMode::Basic);

        app.toggle_mode();
        assert_eq!(app.mode, CalcMode::Scientific, "BL2671: first toggle must switch to Scientific");

        app.toggle_mode();
        assert_eq!(app.mode, CalcMode::Basic, "BL2671: second toggle must switch back to Basic");
    }

    #[test]
    fn bl2671_mode_switch_preserves_expression() {
        let mut app = CalculatorApp::new();
        app.display = "sin(pi/2)".to_string();
        app.toggle_mode();
        assert_eq!(
            app.display, "sin(pi/2)",
            "BL2671: mode switch must preserve current expression"
        );
        app.toggle_mode();
        assert_eq!(
            app.display, "sin(pi/2)",
            "BL2671: switching back must still preserve expression"
        );
    }

    #[test]
    fn bl2671_scientific_mode_evaluates_sin_pi_over_2() {
        let mut app = CalculatorApp::new();
        app.toggle_mode(); // Switch to scientific
        assert_eq!(app.mode, CalcMode::Scientific);

        app.display = "sin(pi/2)".to_string();
        app.evaluate();

        match &app.last_result {
            Some(result) => {
                let value: f64 = result.parse().expect("BL2671: result must be numeric");
                assert!(
                    (value - 1.0).abs() < 1e-10,
                    "BL2671: sin(pi/2) must equal 1.0, got {}",
                    value
                );
            }
            None => panic!("BL2671: sin(pi/2) must produce a result"),
        }
    }

    #[test]
    fn bl2671_layout_constants_match_spec() {
        assert_eq!(BASIC_HEIGHT, 320, "BL2671: basic mode height 320 px");
        assert_eq!(SCIENTIFIC_HEIGHT, 440, "BL2671: scientific mode height 440 px");
        assert_eq!(MODE_SLIDE_MS, 200, "BL2671: mode slide animation 200 ms");
        assert!((DISPLAY_FONT_SIZE - 24.0).abs() < f32::EPSILON, "BL2671: display font 24 px");
    }

    #[test]
    fn bl2671_switch_to_basic_after_scientific_evaluation_retains_result() {
        let mut app = CalculatorApp::new();
        app.toggle_mode(); // Scientific
        app.display = "cos(0)".to_string();
        app.evaluate();
        assert_eq!(app.last_result.as_deref(), Some("1"));

        // Switch back to basic — expression/result must be retained.
        app.toggle_mode();
        assert_eq!(app.mode, CalcMode::Basic);
        assert_eq!(app.display, "1", "BL2671: result retained after mode switch");
        assert_eq!(app.last_result.as_deref(), Some("1"));
    }
}

/// Format a float result: integers display without decimal point.
fn format_result(value: f64) -> String {
 if value.fract() == 0.0 && value.abs() < 1e15 {
 format!("{}", value as i64)
 } else {
 format!("{value}")
 }
}

fn main() {
    env_logger::init();
    log::info!("BL2672: sankasi-calculator starting");

    let mut app = CalculatorApp::new();

    println!("Sankasi Calculator (BL2672)");
    println!("Type expressions, press Enter to evaluate, H for history, C to clear, Q to quit.");
    println!();

    loop {
        print!("> ");
        io::stdout().flush().unwrap();

        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() || line.trim() == "q" || line.trim() == "Q" {
            break;
        }

        let trimmed = line.trim();
        match trimmed {
            "h" | "H" => {
                app.toggle_history();
                if app.history_visible {
                    println!("--- History ({} entries) ---", app.history_entries.len());
                    for (i, entry) in app.history_entries.iter().enumerate() {
                        println!("  [{i}] {} = {} ({})", entry.expression, entry.result, entry.timestamp);
                    }
                    println!("Type entry number to reinsert, 'x' to close.");
                } else {
                    println!("History closed.");
                }
            }
            "c" | "C" => {
                app.request_clear();
                println!("Clear all history? Type 'y' to confirm, 'n' to cancel.");
            }
            "y" | "Y" if app.confirm_clear_visible => {
                app.confirm_clear();
                println!("History cleared.");
            }
            "n" | "N" if app.confirm_clear_visible => {
                app.cancel_clear();
                println!("Clear cancelled.");
            }
            "x" | "X" if app.history_visible => {
                app.history_visible = false;
                println!("History closed.");
            }
            "" => {}
            _ => {
                // Check if it's a history selection number
                if app.history_visible {
                    if let Ok(idx) = trimmed.parse::<usize>() {
                        app.select_history_entry(idx);
                        println!("Expression loaded: {}", app.display);
                        continue;
                    }
                }
                // Treat as expression
                app.display = trimmed.to_string();
                app.evaluate();
                if let Some(ref result) = app.last_result {
                    println!("= {result}");
                }
            }
        }
    }

    log::info!("BL2672: sankasi-calculator exiting");
}