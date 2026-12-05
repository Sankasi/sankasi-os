//! TS20: Keyboard shortcuts for workspace switching and overview.
//!
//! Ctrl+Alt+Left/Right switch to the previous/next workspace (wrapping at boundaries).
//! Super+Tab opens the overview. Both are configurable in Settings; this module provides
//! the default bindings and the decision logic that maps a key event to an action.
//!
//! Pure: no input device, no compositor state. The compositor translates raw key events
//! into [`ShortcutInput`] and calls [`resolve_shortcut`] to get the action or refusal.

use serde::{Deserialize, Serialize};

/// A keyboard shortcut input event, abstracted from the platform's key representation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShortcutInput {
    /// Whether the Control modifier is held.
    pub ctrl: bool,
    /// Whether the Alt modifier is held.
    pub alt: bool,
    /// Whether the Super (Meta/Windows) modifier is held.
    pub super_key: bool,
    /// The key name (e.g. "Left", "Right", "Tab"). Case-insensitive comparison.
    pub key: String,
}

/// The action a resolved shortcut triggers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShortcutAction {
    /// Switch to the previous workspace (wraps to last if at first).
    WorkspacePrevious,
    /// Switch to the next workspace (wraps to first if at last).
    WorkspaceNext,
    /// Open the workspace/window overview.
    Overview,
}

/// A configured shortcut binding: maps an input pattern to an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutBinding {
    /// The input pattern that triggers this binding.
    pub input: ShortcutInput,
    /// The action to perform when the pattern matches.
    pub action: ShortcutAction,
}

impl ShortcutBinding {
    /// Whether this binding matches the given input.
    pub fn matches(&self, input: &ShortcutInput) -> bool {
        self.input.ctrl == input.ctrl
            && self.input.alt == input.alt
            && self.input.super_key == input.super_key
            && self.input.key.eq_ignore_ascii_case(&input.key)
    }
}

/// The default TS20 shortcut bindings.
pub fn default_bindings() -> Vec<ShortcutBinding> {
    vec![
        ShortcutBinding {
            input: ShortcutInput {
                ctrl: true,
                alt: true,
                super_key: false,
                key: "Left".into(),
            },
            action: ShortcutAction::WorkspacePrevious,
        },
        ShortcutBinding {
            input: ShortcutInput {
                ctrl: true,
                alt: true,
                super_key: false,
                key: "Right".into(),
            },
            action: ShortcutAction::WorkspaceNext,
        },
        ShortcutBinding {
            input: ShortcutInput {
                ctrl: false,
                alt: false,
                super_key: true,
                key: "Tab".into(),
            },
            action: ShortcutAction::Overview,
        },
    ]
}

/// Resolve a shortcut input against a set of bindings.
///
/// Returns the first matching action, or `None` if no binding matches.
/// The compositor is responsible for consuming the key event when an action is returned.
pub fn resolve_shortcut(
    input: &ShortcutInput,
    bindings: &[ShortcutBinding],
) -> Option<ShortcutAction> {
    bindings
        .iter()
        .find(|b| b.matches(input))
        .map(|b| b.action.clone())
}

/// Compute the target workspace index after a previous/next switch.
///
/// Wraps at boundaries: previous from 0 goes to `count - 1`, next from `count - 1` goes to 0.
/// Returns `None` if `count` is 0 (no workspaces) or `current >= count`.
pub fn workspace_target(action: &ShortcutAction, current: usize, count: usize) -> Option<usize> {
    if count == 0 || current >= count {
        return None;
    }
    match action {
        ShortcutAction::WorkspacePrevious => {
            Some(if current == 0 { count - 1 } else { current - 1 })
        }
        ShortcutAction::WorkspaceNext => Some((current + 1) % count),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<ShortcutBinding> {
        default_bindings()
    }

    #[test]
    fn ts20_ctrl_alt_left_resolves_to_workspace_previous() {
        let input = ShortcutInput {
            ctrl: true,
            alt: true,
            super_key: false,
            key: "Left".into(),
        };
        assert_eq!(
            resolve_shortcut(&input, &defaults()),
            Some(ShortcutAction::WorkspacePrevious)
        );
    }

    #[test]
    fn ts20_ctrl_alt_right_resolves_to_workspace_next() {
        let input = ShortcutInput {
            ctrl: true,
            alt: true,
            super_key: false,
            key: "Right".into(),
        };
        assert_eq!(
            resolve_shortcut(&input, &defaults()),
            Some(ShortcutAction::WorkspaceNext)
        );
    }

    #[test]
    fn ts20_super_tab_resolves_to_overview() {
        let input = ShortcutInput {
            ctrl: false,
            alt: false,
            super_key: true,
            key: "Tab".into(),
        };
        assert_eq!(
            resolve_shortcut(&input, &defaults()),
            Some(ShortcutAction::Overview)
        );
    }

    #[test]
    fn ts20_unmatched_input_returns_none() {
        let input = ShortcutInput {
            ctrl: false,
            alt: false,
            super_key: false,
            key: "A".into(),
        };
        assert_eq!(resolve_shortcut(&input, &defaults()), None);
    }

    #[test]
    fn ts20_wrong_modifier_does_not_match() {
        // Ctrl+Tab without Super should not trigger overview
        let input = ShortcutInput {
            ctrl: true,
            alt: false,
            super_key: false,
            key: "Tab".into(),
        };
        assert_eq!(resolve_shortcut(&input, &defaults()), None);
    }

    #[test]
    fn ts20_key_is_case_insensitive() {
        let input = ShortcutInput {
            ctrl: true,
            alt: true,
            super_key: false,
            key: "left".into(), // lowercase
        };
        assert_eq!(
            resolve_shortcut(&input, &defaults()),
            Some(ShortcutAction::WorkspacePrevious)
        );
    }

    #[test]
    fn ts20_custom_binding_overrides_default() {
        let custom = vec![ShortcutBinding {
            input: ShortcutInput {
                ctrl: false,
                alt: false,
                super_key: true,
                key: "W".into(),
            },
            action: ShortcutAction::Overview,
        }];
        let input = ShortcutInput {
            ctrl: false,
            alt: false,
            super_key: true,
            key: "W".into(),
        };
        assert_eq!(
            resolve_shortcut(&input, &custom),
            Some(ShortcutAction::Overview)
        );
        // Default Super+Tab no longer matches in custom set
        let tab = ShortcutInput {
            ctrl: false,
            alt: false,
            super_key: true,
            key: "Tab".into(),
        };
        assert_eq!(resolve_shortcut(&tab, &custom), None);
    }

    #[test]
    fn ts20_workspace_target_wraps_previous() {
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspacePrevious, 0, 4),
            Some(3)
        );
    }

    #[test]
    fn ts20_workspace_target_wraps_next() {
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspaceNext, 3, 4),
            Some(0)
        );
    }

    #[test]
    fn ts20_workspace_target_middle() {
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspaceNext, 1, 4),
            Some(2)
        );
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspacePrevious, 2, 4),
            Some(1)
        );
    }

    #[test]
    fn ts20_workspace_target_zero_count_returns_none() {
        assert_eq!(workspace_target(&ShortcutAction::WorkspaceNext, 0, 0), None);
    }

    #[test]
    fn ts20_workspace_target_current_out_of_range_returns_none() {
        assert_eq!(workspace_target(&ShortcutAction::WorkspaceNext, 5, 4), None);
    }

    #[test]
    fn ts20_workspace_target_non_switch_action_returns_none() {
        assert_eq!(workspace_target(&ShortcutAction::Overview, 0, 4), None);
    }

    #[test]
    fn ts20_single_workspace_wraps_to_itself() {
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspaceNext, 0, 1),
            Some(0)
        );
        assert_eq!(
            workspace_target(&ShortcutAction::WorkspacePrevious, 0, 1),
            Some(0)
        );
    }

    #[test]
    fn ts20_bindings_are_serializable() {
        let bindings = default_bindings();
        let json = serde_json::to_string(&bindings).unwrap();
        let restored: Vec<ShortcutBinding> = serde_json::from_str(&json).unwrap();
        assert_eq!(bindings, restored);
    }
}
