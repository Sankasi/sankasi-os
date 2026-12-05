//! BL2527: window rules engine — matches by app-id, title regex, or window type;
//! applies force-position, force-size, skip-taskbar, always-on-top on map/configure.
//!
//! Config: `$XDG_CONFIG_HOME/sankasi-compositor/window-rules.toml`
//! Rules evaluate once per window at map time, not every frame.

use serde::Deserialize;
use std::path::PathBuf;

/// A single window rule from the TOML config.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Rule {
    /// Match by exact app-id (case-sensitive).
    #[serde(default)]
    pub app_id: Option<String>,
    /// Match by title regex (Rust `regex` crate syntax).
    #[serde(default)]
    pub title_regex: Option<String>,
    /// Match by window type string (e.g. "dialog", "utility", "normal").
    #[serde(default)]
    pub window_type: Option<String>,

    // Actions
    /// Force window position to (x, y) in logical pixels.
    #[serde(default)]
    pub force_position: Option<(i32, i32)>,
    /// Force window size to (w, h) in logical pixels.
    #[serde(default)]
    pub force_size: Option<(u32, u32)>,
    /// Skip this window in the taskbar / window list.
    #[serde(default)]
    pub skip_taskbar: Option<bool>,
    /// Keep this window above all others.
    #[serde(default)]
    pub always_on_top: Option<bool>,
}

/// The top-level TOML structure: `rules = [...]`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WindowRulesConfig {
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// Path to the window rules config file.
pub fn config_path() -> PathBuf {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".config")
        });
    config_dir.join("sankasi-compositor").join("window-rules.toml")
}

/// Load and parse the window rules config. Returns empty rules on missing/invalid file.
pub fn load_rules() -> WindowRulesConfig {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(contents) => match toml::from_str::<WindowRulesConfig>(&contents) {
            Ok(cfg) => cfg,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "BL2527: failed to parse window-rules.toml");
                WindowRulesConfig { rules: vec![] }
            }
        },
        Err(_) => WindowRulesConfig { rules: vec![] },
    }
}

/// Check whether a rule matches a window's properties.
pub fn rule_matches(rule: &Rule, app_id: &str, title: &str, window_type: &str) -> bool {
    if let Some(ref id) = rule.app_id {
        if id != app_id {
            return false;
        }
    }
    if let Some(ref pattern) = rule.title_regex {
        match regex::Regex::new(pattern) {
            Ok(re) => {
                if !re.is_match(title) {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    if let Some(ref wt) = rule.window_type {
        if wt != window_type {
            return false;
        }
    }
    // At least one match criterion must be specified.
    rule.app_id.is_some() || rule.title_regex.is_some() || rule.window_type.is_some()
}

/// The result of evaluating all rules against a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleActions {
    pub force_position: Option<(i32, i32)>,
    pub force_size: Option<(u32, u32)>,
    pub skip_taskbar: Option<bool>,
    pub always_on_top: Option<bool>,
}

/// Evaluate all rules against a window and collect the resulting actions.
/// Later matching rules override earlier ones for the same action.
pub fn evaluate(rules: &[Rule], app_id: &str, title: &str, window_type: &str) -> RuleActions {
    let mut actions = RuleActions::default();
    for rule in rules {
        if rule_matches(rule, app_id, title, window_type) {
            if let Some(pos) = rule.force_position {
                actions.force_position = Some(pos);
            }
            if let Some(size) = rule.force_size {
                actions.force_size = Some(size);
            }
            if let Some(st) = rule.skip_taskbar {
                actions.skip_taskbar = Some(st);
            }
            if let Some(aot) = rule.always_on_top {
                actions.always_on_top = Some(aot);
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2527_rule_matches_by_app_id() {
        let rule = Rule {
            app_id: Some("firefox".into()),
            title_regex: None,
            window_type: None,
            force_position: Some((100, 100)),
            force_size: Some((1200, 800)),
            skip_taskbar: None,
            always_on_top: None,
        };
        assert!(rule_matches(&rule, "firefox", "any title", "normal"));
        assert!(!rule_matches(&rule, "chromium", "any title", "normal"));
    }

    #[test]
    fn bl2527_rule_matches_by_title_regex() {
        let rule = Rule {
            app_id: None,
            title_regex: Some(r"(?i)mozilla.*firefox".into()),
            window_type: None,
            force_position: None,
            force_size: None,
            skip_taskbar: None,
            always_on_top: None,
        };
        assert!(rule_matches(&rule, "", "Mozilla Firefox", "normal"));
        assert!(rule_matches(&rule, "", "mozilla firefox - homepage", "normal"));
        assert!(!rule_matches(&rule, "", "Chromium", "normal"));
    }

    #[test]
    fn bl2527_rule_matches_by_window_type() {
        let rule = Rule {
            app_id: None,
            title_regex: None,
            window_type: Some("dialog".into()),
            force_position: None,
            force_size: None,
            skip_taskbar: Some(true),
            always_on_top: Some(true),
        };
        assert!(rule_matches(&rule, "", "", "dialog"));
        assert!(!rule_matches(&rule, "", "", "normal"));
    }

    #[test]
    fn bl2527_evaluate_applies_force_position_and_size() {
        let rules = vec![Rule {
            app_id: Some("firefox".into()),
            title_regex: None,
            window_type: None,
            force_position: Some((100, 100)),
            force_size: Some((1200, 800)),
            skip_taskbar: None,
            always_on_top: None,
        }];
        let actions = evaluate(&rules, "firefox", "Mozilla Firefox", "normal");
        assert_eq!(actions.force_position, Some((100, 100)));
        assert_eq!(actions.force_size, Some((1200, 800)));
        assert_eq!(actions.skip_taskbar, None);
        assert_eq!(actions.always_on_top, None);
    }

    #[test]
    fn bl2527_evaluate_later_rules_override_earlier() {
        let rules = vec![
            Rule {
                app_id: Some("firefox".into()),
                title_regex: None,
                window_type: None,
                force_position: Some((0, 0)),
                force_size: Some((800, 600)),
                skip_taskbar: None,
                always_on_top: Some(false),
            },
            Rule {
                app_id: Some("firefox".into()),
                title_regex: None,
                window_type: None,
                force_position: Some((100, 100)),
                force_size: Some((1200, 800)),
                skip_taskbar: Some(true),
                always_on_top: Some(true),
            },
        ];
        let actions = evaluate(&rules, "firefox", "Mozilla Firefox", "normal");
        assert_eq!(actions.force_position, Some((100, 100)), "later rule must override position");
        assert_eq!(actions.force_size, Some((1200, 800)), "later rule must override size");
        assert_eq!(actions.skip_taskbar, Some(true));
        assert_eq!(actions.always_on_top, Some(true));
    }

    #[test]
    fn bl2527_evaluate_no_match_returns_defaults() {
        let rules = vec![Rule {
            app_id: Some("firefox".into()),
            title_regex: None,
            window_type: None,
            force_position: Some((100, 100)),
            force_size: Some((1200, 800)),
            skip_taskbar: None,
            always_on_top: None,
        }];
        let actions = evaluate(&rules, "chromium", "Chromium", "normal");
        assert_eq!(actions, RuleActions::default());
    }

    #[test]
    fn bl2527_config_parses_valid_toml() {
        let toml_str = r#"
[[rules]]
app_id = "firefox"
force_position = [100, 100]
force_size = [1200, 800]

[[rules]]
title_regex = "(?i)dialog"
window_type = "dialog"
skip_taskbar = true
always_on_top = true
"#;
        let cfg: WindowRulesConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.rules.len(), 2);
        assert_eq!(cfg.rules[0].app_id.as_deref(), Some("firefox"));
        assert_eq!(cfg.rules[0].force_position, Some((100, 100)));
        assert_eq!(cfg.rules[0].force_size, Some((1200, 800)));
        assert_eq!(cfg.rules[1].title_regex.as_deref(), Some("(?i)dialog"));
        assert_eq!(cfg.rules[1].skip_taskbar, Some(true));
        assert_eq!(cfg.rules[1].always_on_top, Some(true));
    }

    #[test]
    fn bl2527_load_rules_returns_empty_on_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        let cfg = load_rules();
        assert!(cfg.rules.is_empty(), "missing config must yield empty rules");
        std::env::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl2527_load_rules_parses_real_file() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        let rules_dir = dir.path().join("sankasi-compositor");
        std::fs::create_dir_all(&rules_dir).unwrap();
        std::fs::write(
            rules_dir.join("window-rules.toml"),
            "[[rules]]\napp_id = \"test-app\"\nforce_position = [50, 50]\n",
        )
        .unwrap();
        let cfg = load_rules();
        assert_eq!(cfg.rules.len(), 1);
        assert_eq!(cfg.rules[0].app_id.as_deref(), Some("test-app"));
        assert_eq!(cfg.rules[0].force_position, Some((50, 50)));
        std::env::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl2527_combined_match_requires_all_criteria() {
        let rule = Rule {
            app_id: Some("firefox".into()),
            title_regex: Some(r"(?i)private".into()),
            window_type: None,
            force_position: None,
            force_size: None,
            skip_taskbar: Some(true),
            always_on_top: None,
        };
        // Both app_id AND title must match.
        assert!(rule_matches(&rule, "firefox", "Private Browsing", "normal"));
        assert!(!rule_matches(&rule, "firefox", "Normal Window", "normal"));
        assert!(!rule_matches(&rule, "chromium", "Private Browsing", "normal"));
    }
}