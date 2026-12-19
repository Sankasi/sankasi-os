//! BL318: Per-app window rules read from a TOML config file.
//!
//! Config location: `$XDG_CONFIG_HOME/sankasi/window-rules.toml` (or `~/.config/sankasi/window-rules.toml`).
//!
//! ```toml
//! [[rules]]
//! app_id = "org.mozilla.firefox"
//! maximized = true
//! workspace = 2
//! floating = false
//!
//! [[rules]]
//! app_id = "org.sankasi.terminal"
//! maximized = false
//! floating = true
//! ```
//!
//! Rules are applied when a new window is added via `apply_rules`. The compositor
//! reads the config once at startup and caches it; missing or malformed files are
//! silently ignored (no rules applied).

use serde::Deserialize;
use std::path::PathBuf;

/// A single window rule for a specific app_id.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct WindowRule {
    /// The xdg_toplevel app_id to match (exact string match).
    pub app_id: String,
    /// If true, open the window maximized. If false, open restored (floating size).
    /// None means don't override the default maximize behaviour.
    #[serde(default)]
    pub maximized: Option<bool>,
    /// Workspace index (0-based) to place the window on. None means use the active workspace.
    #[serde(default)]
    pub workspace: Option<usize>,
    /// If true, the window opens as a floating (non-tiled) window. Currently stored
    /// for future tiling integration; the compositor treats non-maximized windows as
    /// floating by default.
    #[serde(default)]
    pub floating: Option<bool>,
    /// BL547: per-app opacity (0.0–1.0). Applied via alpha modifier protocol when available;
    /// None means use the default full opacity. Clamped to [0.0, 1.0] at read time.
    #[serde(default)]
    pub opacity: Option<f64>,
    /// BL1640: the window animation behaviour of the app: inferred, none, document, utility or alert (fluid.md 12.3).
    #[serde(default)]
    pub animation: Option<String>,
    // BL2527: extended matching and action fields
    /// Title regex pattern (Rust regex syntax). If set, rule only matches when window title matches.
    #[serde(default)]
    pub title_regex: Option<String>,
    /// Window type filter: "normal", "dialog", "utility", "splash". None matches all types.
    #[serde(default)]
    pub window_type: Option<String>,
    /// Force window position to (x, y) on map/configure. None means no override.
    #[serde(default)]
    pub force_position: Option<(i32, i32)>,
    /// Force window size to (w, h) on map/configure. None means no override.
    #[serde(default)]
    pub force_size: Option<(u32, u32)>,
    /// Skip this window from the taskbar/dock.
    #[serde(default)]
    pub skip_taskbar: Option<bool>,
    /// Keep this window above all others.
    #[serde(default)]
    pub always_on_top: Option<bool>,
}

/// Top-level config structure for window-rules.toml.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct WindowRulesConfig {
    #[serde(default)]
    pub rules: Vec<WindowRule>,
}

/// Find the window-rules.toml config file path.
fn config_path() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = {
        let mut v = Vec::new();
        if let Some(config_home) =
            std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty())
        {
            let ch = PathBuf::from(config_home);
            v.push(ch.join("sankasi").join("window-rules.toml"));
            v.push(ch.join("window-rules.toml"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            v.push(
                PathBuf::from(home)
                    .join(".config")
                    .join("sankasi")
                    .join("window-rules.toml"),
            );
        }
        v
    };
    candidates.into_iter().find(|p| p.exists())
}

/// Load window rules from a specific path. Returns an empty config if the file
/// doesn't exist or can't be parsed (logged at debug level).
fn load_rules_from(path: &std::path::Path) -> WindowRulesConfig {
    let data = match std::fs::read_to_string(path) {
        Ok(d) => d,
        Err(e) => {
            tracing::debug!("BL318: failed to read {:?}: {}", path, e);
            return WindowRulesConfig::default();
        }
    };
    match toml::from_str::<WindowRulesConfig>(&data) {
        Ok(cfg) => {
            tracing::info!(
                "BL318: loaded {} window rule(s) from {:?}",
                cfg.rules.len(),
                path
            );
            cfg
        }
        Err(e) => {
            tracing::debug!("BL318: failed to parse {:?}: {}", path, e);
            WindowRulesConfig::default()
        }
    }
}

/// Load window rules from the config file. Returns an empty config if the file
/// doesn't exist or can't be parsed (logged at debug level).
pub fn load_rules() -> WindowRulesConfig {
    match config_path() {
        Some(p) => load_rules_from(&p),
        None => {
            tracing::debug!("BL318: no window-rules.toml found");
            WindowRulesConfig::default()
        }
    }
}

/// BL1638: the collection behaviours a rule gives the windows of an app (`collection = ["allWorkspaces", ...]`, the names of
/// fluid.md 12.2). Read from the same file as `WindowRule`, which ignores the key.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct CollectionRule {
    pub app_id: String,
    #[serde(default)]
    pub collection: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct CollectionRulesConfig {
    #[serde(default)]
    pub rules: Vec<CollectionRule>,
}

/// The collection rules of window-rules.toml (empty when there is no file or it does not parse).
pub fn load_collection_rules() -> Vec<CollectionRule> {
    config_path().map(|p| load_collection_rules_from(&p)).unwrap_or_default()
}

fn load_collection_rules_from(path: &std::path::Path) -> Vec<CollectionRule> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|d| toml::from_str::<CollectionRulesConfig>(&d).ok())
        .map(|c| c.rules.into_iter().filter(|r| !r.collection.is_empty()).collect())
        .unwrap_or_default()
}

/// Parse a rule text (for tests and for a rule handed over by the shell).
pub fn parse_collection_rules(text: &str) -> Vec<CollectionRule> {
    toml::from_str::<CollectionRulesConfig>(text)
        .map(|c| c.rules.into_iter().filter(|r| !r.collection.is_empty()).collect())
        .unwrap_or_default()
}

/// BL2527: match a rule against app_id, optional title regex, and optional window type.
/// Returns the first rule whose app_id matches AND whose title_regex (if any) matches the title
/// AND whose window_type (if any) matches the given type string.
pub fn find_rule_for<'a>(cfg: &'a WindowRulesConfig, app_id: &str, title: &str, window_type: &str) -> Option<&'a WindowRule> {
    cfg.rules.iter().find(|r| {
        if r.app_id != app_id { return false; }
        // BL2527: title regex filter
        if let Some(ref pattern) = r.title_regex {
            match regex::Regex::new(pattern) {
                Ok(re) => { if !re.is_match(title) { return false; } }
                Err(_) => { return false; } // invalid regex never matches
            }
        }
        // BL2527: window type filter
        if let Some(ref wt) = r.window_type {
            if wt != window_type { return false; }
        }
        true
    })
}

/// Find the first matching rule for the given app_id (legacy, no title/type filtering).
pub fn find_rule<'a>(cfg: &'a WindowRulesConfig, app_id: &str) -> Option<&'a WindowRule> {
    find_rule_for(cfg, app_id, "", "")
}

/// Apply window rules to a newly opened window. Called from `windows::add_window`
/// after the WindowState is created but before it's inserted into state.windows.
///
/// Returns `(maximized_override, workspace_override, opacity_override)` where:
/// - `maximized_override`: Some(true/false) if a rule overrides the default, None otherwise
/// - `workspace_override`: Some(index) if a rule specifies a workspace, None otherwise
/// - `opacity_override`: Some(0.0–1.0) if a rule sets per-app opacity, None otherwise
/// BL2527: result of applying window rules, including force-position, force-size, skip-taskbar, always-on-top.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppliedRule {
    pub maximized: Option<bool>,
    pub workspace: Option<usize>,
    pub floating: Option<bool>,
    pub opacity: Option<f64>,
    pub force_position: Option<(i32, i32)>,
    pub force_size: Option<(u32, u32)>,
    pub skip_taskbar: Option<bool>,
    pub always_on_top: Option<bool>,
}

/// BL2527: apply window rules with full matching (app_id + title regex + window type).
pub fn apply_rules_full(
    cfg: &WindowRulesConfig,
    app_id: &str,
    title: &str,
    window_type: &str,
) -> AppliedRule {
    let rule = match find_rule_for(cfg, app_id, title, window_type) {
        Some(r) => r,
        None => return AppliedRule::default(),
    };
    tracing::debug!(
        app_id = %app_id,
        title = %title,
        window_type = %window_type,
        maximized = ?rule.maximized,
        workspace = ?rule.workspace,
        force_position = ?rule.force_position,
        force_size = ?rule.force_size,
        skip_taskbar = ?rule.skip_taskbar,
        always_on_top = ?rule.always_on_top,
        "BL2527: applying window rule"
    );
    AppliedRule {
        maximized: rule.maximized,
        workspace: rule.workspace,
        floating: rule.floating,
        opacity: rule.opacity.map(|o| o.clamp(0.0, 1.0)),
        force_position: rule.force_position,
        force_size: rule.force_size,
        skip_taskbar: rule.skip_taskbar,
        always_on_top: rule.always_on_top,
    }
}

/// Legacy: apply window rules by app_id only (no title/type filtering).
pub fn apply_rules_for(
    cfg: &WindowRulesConfig,
    app_id: &str,
) -> (Option<bool>, Option<usize>, Option<f64>) {
    let applied = apply_rules_full(cfg, app_id, "", "");
    (applied.maximized, applied.workspace, applied.opacity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_config(dir: &std::path::Path, content: &str) {
        let sankasi = dir.join("sankasi");
        std::fs::create_dir_all(&sankasi).unwrap();
        let mut f = std::fs::File::create(sankasi.join("window-rules.toml")).unwrap();
        f.write_all(content.as_bytes()).unwrap();
    }

    #[test]
    fn bl318_load_valid_config() {
        let tmp = tempfile::tempdir().unwrap();
        write_config(
            tmp.path(),
            r#"
[[rules]]
app_id = "org.mozilla.firefox"
maximized = true
workspace = 2

[[rules]]
app_id = "org.sankasi.terminal"
maximized = false
floating = true
"#,
        );
        let path = tmp.path().join("sankasi").join("window-rules.toml");
        let cfg = load_rules_from(&path);
        assert_eq!(cfg.rules.len(), 2);
        assert_eq!(cfg.rules[0].app_id, "org.mozilla.firefox");
        assert_eq!(cfg.rules[0].maximized, Some(true));
        assert_eq!(cfg.rules[0].workspace, Some(2));
        assert_eq!(cfg.rules[1].app_id, "org.sankasi.terminal");
        assert_eq!(cfg.rules[1].maximized, Some(false));
        assert_eq!(cfg.rules[1].floating, Some(true));
        assert_eq!(cfg.rules[1].workspace, None);
    }

    #[test]
    fn bl318_missing_config_returns_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nonexistent.toml");
        let cfg = load_rules_from(&path);
        assert!(cfg.rules.is_empty());
    }

    #[test]
    fn bl318_malformed_config_returns_empty() {
        let tmp = tempfile::tempdir().unwrap();
        write_config(tmp.path(), "this is not valid toml {{{{");
        let path = tmp.path().join("sankasi").join("window-rules.toml");
        let cfg = load_rules_from(&path);
        assert!(cfg.rules.is_empty());
    }

    #[test]
    fn bl318_find_rule_matches_exact_app_id() {
        let cfg = WindowRulesConfig {
            rules: vec![
                WindowRule {
                    app_id: "org.mozilla.firefox".into(),
                    maximized: Some(true),
                    workspace: Some(1),
                    floating: None,
                    opacity: None,
                    animation: None,
                    title_regex: None,
                    window_type: None,
                    force_position: None,
                    force_size: None,
                    skip_taskbar: None,
                    always_on_top: None,
                },
                WindowRule {
                    app_id: "org.sankasi.terminal".into(),
                    maximized: Some(false),
                    workspace: None,
                    floating: Some(true),
                    opacity: None,
                    animation: None,
                    title_regex: None,
                    window_type: None,
                    force_position: None,
                    force_size: None,
                    skip_taskbar: None,
                    always_on_top: None,
                },
            ],
        };
        let r = find_rule(&cfg, "org.mozilla.firefox").unwrap();
        assert_eq!(r.maximized, Some(true));
        assert_eq!(r.workspace, Some(1));

        let r2 = find_rule(&cfg, "org.sankasi.terminal").unwrap();
        assert_eq!(r2.floating, Some(true));

        assert!(find_rule(&cfg, "org.gnome.Calculator").is_none());
    }

    #[test]
    fn bl318_apply_rules_returns_overrides() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "test.app".into(),
                maximized: Some(false),
                workspace: Some(3),
                floating: Some(true),
                opacity: None,
                animation: None,
                title_regex: None,
                window_type: None,
                force_position: None,
                force_size: None,
                skip_taskbar: None,
                always_on_top: None,
            }],
        };
        let (max, ws, _op) = apply_rules_for(&cfg, "test.app");
        assert_eq!(max, Some(false));
        assert_eq!(ws, Some(3));

        let (max2, ws2, _op2) = apply_rules_for(&cfg, "unknown.app");
        assert_eq!(max2, None);
        assert_eq!(ws2, None);
    }

    #[test]
    fn bl318_partial_rule_only_specified_fields() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "partial.app".into(),
                maximized: None,
                workspace: Some(0),
                floating: None,
                opacity: None,
                animation: None,
                title_regex: None,
                window_type: None,
                force_position: None,
                force_size: None,
                skip_taskbar: None,
                always_on_top: None,
            }],
        };
        let (max, ws, _op) = apply_rules_for(&cfg, "partial.app");
        assert_eq!(max, None); // not overridden
        assert_eq!(ws, Some(0)); // workspace set
    }

    #[test]
    fn bl318_empty_rules_file() {
        let tmp = tempfile::tempdir().unwrap();
        write_config(tmp.path(), "");
        let path = tmp.path().join("sankasi").join("window-rules.toml");
        let cfg = load_rules_from(&path);
        assert!(cfg.rules.is_empty());
    }

    #[test]
    fn bl318_first_matching_rule_wins() {
        let cfg = WindowRulesConfig {
            rules: vec![
                WindowRule {
                    app_id: "dup.app".into(),
                    maximized: Some(true),
                    workspace: Some(0),
                    floating: None,
                    opacity: None,
                    animation: None,
                    title_regex: None,
                    window_type: None,
                    force_position: None,
                    force_size: None,
                    skip_taskbar: None,
                    always_on_top: None,
                },
                WindowRule {
                    app_id: "dup.app".into(),
                    maximized: Some(false),
                    workspace: Some(5),
                    floating: None,
                    opacity: None,
                    animation: None,
                    title_regex: None,
                    window_type: None,
                    force_position: None,
                    force_size: None,
                    skip_taskbar: None,
                    always_on_top: None,
                },
            ],
        };
        let (max, ws, _op) = apply_rules_for(&cfg, "dup.app");
        assert_eq!(max, Some(true)); // first rule wins
        assert_eq!(ws, Some(0));
    }

    // -----------------------------------------------------------------------
    // BL2527: extended window rules — title regex, window type, force-position/size, skip-taskbar, always-on-top
    // -----------------------------------------------------------------------

    #[test]
    fn bl2527_force_position_and_size_applied() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "org.mozilla.firefox".into(),
                maximized: None,
                workspace: None,
                floating: None,
                opacity: None,
                animation: None,
                title_regex: None,
                window_type: None,
                force_position: Some((100, 100)),
                force_size: Some((1200, 800)),
                skip_taskbar: None,
                always_on_top: None,
            }],
        };
        let applied = apply_rules_full(&cfg, "org.mozilla.firefox", "", "");
        assert_eq!(applied.force_position, Some((100, 100)), "BL2527: force-position must be (100,100)");
        assert_eq!(applied.force_size, Some((1200, 800)), "BL2527: force-size must be 1200x800");
    }

    #[test]
    fn bl2527_skip_taskbar_and_always_on_top() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "test.app".into(),
                maximized: None,
                workspace: None,
                floating: None,
                opacity: None,
                animation: None,
                title_regex: None,
                window_type: None,
                force_position: None,
                force_size: None,
                skip_taskbar: Some(true),
                always_on_top: Some(true),
            }],
        };
        let applied = apply_rules_full(&cfg, "test.app", "", "");
        assert_eq!(applied.skip_taskbar, Some(true), "BL2527: skip_taskbar must be true");
        assert_eq!(applied.always_on_top, Some(true), "BL2527: always_on_top must be true");
    }

    #[test]
    fn bl2527_title_regex_filters_match() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "org.mozilla.firefox".into(),
                maximized: Some(true),
                workspace: None,
                floating: None,
                opacity: None,
                animation: None,
                title_regex: Some(".*Private Browsing.*".into()),
                window_type: None,
                force_position: None,
                force_size: None,
                skip_taskbar: None,
                always_on_top: None,
            }],
        };
        // Matching title
        let applied = apply_rules_full(&cfg, "org.mozilla.firefox", "Mozilla Firefox (Private Browsing)", "");
        assert_eq!(applied.maximized, Some(true), "BL2527: rule must match when title matches regex");
        // Non-matching title
        let applied2 = apply_rules_full(&cfg, "org.mozilla.firefox", "Mozilla Firefox", "");
        assert_eq!(applied2.maximized, None, "BL2527: rule must NOT match when title does not match regex");
    }

    #[test]
    fn bl2527_window_type_filters_match() {
        let cfg = WindowRulesConfig {
            rules: vec![WindowRule {
                app_id: "test.app".into(),
                maximized: None,
                workspace: None,
                floating: Some(true),
                opacity: None,
                animation: None,
                title_regex: None,
                window_type: Some("dialog".into()),
                force_position: None,
                force_size: None,
                skip_taskbar: None,
                always_on_top: None,
            }],
        };
        let applied = apply_rules_full(&cfg, "test.app", "", "dialog");
        assert_eq!(applied.floating, Some(true), "BL2527: rule must match dialog window type");
        let applied2 = apply_rules_full(&cfg, "test.app", "", "normal");
        assert_eq!(applied2.floating, None, "BL2527: rule must NOT match normal window type");
    }

    #[test]
    fn bl2527_no_rule_returns_default_applied() {
        let cfg = WindowRulesConfig { rules: vec![] };
        let applied = apply_rules_full(&cfg, "unknown.app", "any title", "normal");
        assert_eq!(applied, AppliedRule::default(), "BL2527: no matching rule must return default");
    }

    #[test]
    fn bl2527_config_loads_new_fields_from_toml() {
        let tmp = tempfile::tempdir().unwrap();
        write_config(
            tmp.path(),
            r#"
[[rules]]
app_id = "org.mozilla.firefox"
force_position = [100, 100]
force_size = [1200, 800]
skip_taskbar = true
always_on_top = false
title_regex = ".*Firefox.*"
window_type = "normal"
"#,
        );
        let path = tmp.path().join("sankasi").join("window-rules.toml");
        let cfg = load_rules_from(&path);
        assert_eq!(cfg.rules.len(), 1);
        let r = &cfg.rules[0];
        assert_eq!(r.force_position, Some((100, 100)));
        assert_eq!(r.force_size, Some((1200, 800)));
        assert_eq!(r.skip_taskbar, Some(true));
        assert_eq!(r.always_on_top, Some(false));
        assert_eq!(r.title_regex.as_deref(), Some(".*Firefox.*"));
        assert_eq!(r.window_type.as_deref(), Some("normal"));
    }
}

/// BL1226: Settings' content column and sidebar share a fixed logical width.
/// Height remains resizable; this is distinct from a fixed-size utility.
pub fn fixed_width(app_id: &str) -> Option<u32> {
    (app_id == "sankasi-settings").then_some(900)
}
/// BL2499: apps that are dialogs by nature: they never open maximised, with or without a parent.
pub fn is_dialog_app(app_id: &str) -> bool {
    app_id == "sankasi-print-dialog"
}

/// The GNOME keyring prompt's (gcr-prompter) name space: every id under it is the prompt or a variant of it.
const KEYRING_ID_PREFIX: &str = "org.gnome.keyring.";

/// BL10101 (compositor/keyring-csd): whether a window draws its OWN header bar, so the compositor must draw no title bar of its
/// own — two title bars round one dialog. gcr-prompter is a GTK client-side-decoration dialog: it never negotiates
/// xdg-decoration, so the compositor's speculative frame would stay around the header bar GTK draws itself. Its app id is the
/// one thing that arrives before its first buffer, so it is what identifies the prompt here.
///
/// The match is the prompt's own name space or the prompter's binary name, never a loose substring: an unrelated app whose id
/// happens to contain "keyring" keeps its frame.
pub fn draws_own_header(app_id: &str) -> bool {
    app_id.starts_with(KEYRING_ID_PREFIX) || app_id == "gcr-prompter" || app_id.ends_with(".gcr-prompter")
}

/// BL2499: whether a toplevel with no parent is a dialog: the xdg-dialog-v1 modal hint, a fixed size (min = max), or a dialog app.
pub fn is_parentless_dialog(app_id: &str, modal_hint: bool, min: (i32, i32), max: (i32, i32)) -> bool {
    let fixed = min.0 > 0 && min.1 > 0 && min == max;
    modal_hint || fixed || is_dialog_app(app_id)
}

/// BL2499: the size a dialog opens at: its minimum, else its maximum, else 560 x 480.
pub fn dialog_size(min: (i32, i32), max: (i32, i32)) -> (u32, u32) {
    let pick = |lo: i32, hi: i32, d: u32| if lo > 0 { lo as u32 } else if hi > 0 { hi as u32 } else { d };
    (pick(min.0, max.0, 560), pick(min.1, max.1, 480))
}

pub fn constrain(app_id: &str, mut rect: crate::state::Rect) -> crate::state::Rect {
    if let Some(width) = fixed_width(app_id) {
        rect.width = width;
        rect.height = rect.height.max(480);
    }
    rect
}

/// BL1363: a new Settings window uses the work area's height, with desktop
/// breathing room, while keeping the fixed width. Apply only at startup: the
/// ordinary constraint deliberately leaves later vertical resizing alone.
/// `titlebar` is outside the client until unified-title negotiation absorbs it.
pub fn initial_settings_geometry(app_id: &str, area: crate::state::Rect, titlebar: u32) -> Option<crate::state::Rect> {
    let width = fixed_width(app_id)?;
    let margin = 24.min(area.height.saturating_sub(480 + titlebar) / 2);
    Some(crate::state::Rect {
        x: area.x + area.width.saturating_sub(width) as i32 / 2,
        y: area.y + (margin + titlebar) as i32,
        width,
        height: area.height.saturating_sub(margin * 2 + titlebar).max(1),
    })
}

#[cfg(test)]
mod bl2499_dialog_policy {
    use super::*;
    #[test]
    fn dialogs_without_a_parent_are_recognised_and_ordinary_apps_are_not() {
        assert!(is_parentless_dialog("x", true, (0, 0), (0, 0)), "the xdg-dialog modal hint");
        assert!(is_parentless_dialog("x", false, (300, 200), (300, 200)), "min = max");
        assert!(is_parentless_dialog("sankasi-print-dialog", false, (0, 0), (0, 0)), "a known dialog app");
        assert!(!is_parentless_dialog("org.mozilla.firefox", false, (0, 0), (0, 0)), "an ordinary app");
        assert!(!is_parentless_dialog("sankasi-settings", false, (400, 300), (0, 0)), "a minimum alone is not a dialog");
        assert!(!is_parentless_dialog("x", false, (560, 480), (560, 640)), "a range is not a fixed size");
    }
    #[test]
    fn a_dialog_opens_at_its_minimum_then_its_maximum() {
        assert_eq!(dialog_size((560, 480), (560, 640)), (560, 480));
        assert_eq!(dialog_size((0, 0), (320, 200)), (320, 200));
        assert_eq!(dialog_size((0, 0), (0, 0)), (560, 480));
    }
}

#[cfg(test)]
mod bl10101_keyring_csd {
    use super::*;

    /// BL10101: the keyring prompt is the one window whose header bar the client draws, so the compositor keeps off it.
    #[test]
    fn the_keyring_prompt_draws_its_own_header_and_nothing_else_does() {
        assert!(draws_own_header("org.gnome.keyring.Prompter"), "the prompt's own id");
        assert!(draws_own_header("org.gnome.keyring.Prompt"), "the older prompt id");
        assert!(draws_own_header("org.gnome.keyring.Prompter.Dialog"), "a variant of the prompt's name space");
        assert!(draws_own_header("gcr-prompter"), "the prompter's binary name");
        assert!(draws_own_header("org.gnome.keyring.gcr-prompter"), "the prompter under its name space");
    }

    /// BL10101: an unrelated window keeps its frame. The first rule BL10101 shipped matched any id containing "keyring", which
    /// would have taken the frame off an app that merely has the word in its id.
    #[test]
    fn an_unrelated_app_keeps_its_title_bar() {
        for id in [
            "org.mozilla.firefox",
            "sankasi-settings",
            "org.gnome.Settings",
            "keyring-manager",
            "my.keyring.viewer",
            "org.GNOME.Keyring.Prompter",
            "",
        ] {
            assert!(!draws_own_header(id), "{id} must keep the compositor's frame");
        }
    }
}
