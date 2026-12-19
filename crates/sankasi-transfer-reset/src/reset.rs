//! BL10074 (1): "Reset All Settings…".
//!
//! Every Sankasi setting goes back to its default; files, apps and accounts stay. The pane lists the groups in the order
//! macOS does, and the settings app performs each group through the same code its per-pane "Reset to Defaults" buttons
//! use, so the two can never drift: a group here is one call into [`ResetBackend`].

/// A group of settings the reset covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Appearance: look (light/dark/auto), accent, transparency, contrast, font size.
    Appearance,
    /// Desktop & Dock: the top bar, the dock, window behaviour.
    DesktopAndDock,
    /// Keyboard and the keyboard shortcuts table (including every rebinding).
    KeyboardShortcuts,
    /// Mouse and Trackpad: pointer speed, scrolling, gestures, click pressure.
    MouseAndTrackpad,
    /// Displays: resolution, scale, arrangement, primary output, brightness.
    Displays,
    /// Notifications: banners, sounds, per-app choices, history.
    Notifications,
    /// Privacy & Security: every grant the permission broker holds.
    PrivacyGrants,
    /// Sound: output and input volume, mute.
    Sound,
}

impl Group {
    /// Every group, in the pane's order.
    pub const ALL: &'static [Group] = &[
        Group::Appearance,
        Group::DesktopAndDock,
        Group::KeyboardShortcuts,
        Group::MouseAndTrackpad,
        Group::Displays,
        Group::Notifications,
        Group::PrivacyGrants,
        Group::Sound,
    ];

    /// The row's title.
    pub fn label(self) -> &'static str {
        match self {
            Group::Appearance => "Appearance",
            Group::DesktopAndDock => "Desktop & Dock",
            Group::KeyboardShortcuts => "Keyboard & Shortcuts",
            Group::MouseAndTrackpad => "Mouse & Trackpad",
            Group::Displays => "Displays",
            Group::Notifications => "Notifications",
            Group::PrivacyGrants => "Privacy & Security",
            Group::Sound => "Sound",
        }
    }

    /// What goes back to its default in this group.
    pub fn what(self) -> &'static str {
        match self {
            Group::Appearance => "Look, accent colour, transparency, contrast and text size",
            Group::DesktopAndDock => "Top bar items, the dock and window behaviour",
            Group::KeyboardShortcuts => "Modifier, repeat and every keyboard shortcut",
            Group::MouseAndTrackpad => "Pointer speed, scrolling, gestures and click pressure",
            Group::Displays => "Resolution, scale, arrangement and brightness",
            Group::Notifications => "Banners, sounds, per-app choices and history",
            Group::PrivacyGrants => "Every app permission the broker holds",
            Group::Sound => "Output and input volume",
        }
    }

    /// Where the setting lives, for the log line the reset writes.
    pub fn store(self) -> &'static str {
        match self {
            Group::KeyboardShortcuts => "desktop.json (shortcuts)",
            Group::PrivacyGrants => "the permission broker",
            Group::Sound => "PipeWire",
            _ => "desktop.json",
        }
    }
}

/// What a reset keeps. Files, apps and accounts are never touched by "Reset All Settings".
pub const KEPT: &[&str] = &[
    "Your files, folders and downloads",
    "Installed apps",
    "User accounts and their passwords",
    "Wi-Fi networks and their passwords",
];

/// The plan of "Reset All Settings…", as the confirmation sheet shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub groups: Vec<Group>,
    pub kept: Vec<&'static str>,
}

impl Plan {
    /// The whole reset: every group, files and apps kept.
    pub fn new() -> Self {
        Self { groups: Group::ALL.to_vec(), kept: KEPT.to_vec() }
    }

    /// The dry-run summary: what changes, what is kept, and that this is not an erase.
    pub fn summary(&self) -> crate::Summary {
        crate::Summary {
            title: "Reset All Settings",
            changes: self.groups.iter().map(|g| format!("{} — {}", g.label(), g.what())).collect(),
            kept: self.kept.iter().map(|s| s.to_string()).collect(),
            after: vec![
                "Sankasi keeps running; open a pane to see the defaults.".to_string(),
                "This is not Erase All Content and Settings: nothing is deleted.".to_string(),
            ],
            warning: "Settings go back to their defaults. Your files are not touched.".to_string(),
        }
    }
}

impl Default for Plan {
    fn default() -> Self {
        Self::new()
    }
}

/// The side effects of a reset, one call per group. The settings app implements this with the same functions its
/// per-pane "Reset to Defaults" buttons call; tests implement it with a recorder.
pub trait ResetBackend {
    fn reset(&mut self, group: Group) -> Result<(), String>;

    /// Reset every group in order. The first failure stops the reset and is reported with the groups already done.
    fn run(&mut self, plan: &Plan) -> Result<Report, String> {
        let mut done = Vec::new();
        for g in &plan.groups {
            self.reset(*g).map_err(|e| {
                let mut msg = format!("{} could not be reset: {e}", g.label());
                if !done.is_empty() {
                    msg.push_str(&format!(" ({} already reset)", done.join(", ")));
                }
                msg
            })?;
            done.push(g.label().to_string());
        }
        Ok(Report { reset: done })
    }
}

/// What a reset did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The labels of the groups that went back to their defaults, in order.
    pub reset: Vec<String>,
}

impl Report {
    /// The line the pane shows and the log keeps.
    pub fn to_text(&self) -> String {
        format!("Reset to defaults: {}", self.reset.join(", "))
    }
}