//! BL10074 (owner/settings-transfer-or-reset): the decisions behind Settings > Transfer or Reset.
//!
//! macOS Ventura and later put three destructive choices under System Settings > General > Transfer or Reset:
//! "Reset All Settings…", "Erase All Content and Settings…" and, on a Mac that can be un-made, "Erase Content and
//! Settings" from the Recovery boot. This crate holds the part of that feature that is a decision rather than a
//! drawing, so the Settings pane, the installer's Welcome screen and the one-shot recovery boot all read the same
//! plan:
//!
//! * [`reset`] — "Reset All Settings": every Sankasi setting back to its default, files and apps kept.
//! * [`erase`] — "Erase All Content and Settings": the Erase Assistant's list of what goes and what stays, the
//!   encrypted-disk case (destroy the LUKS key and re-create the volume) and the reboot into the first-run Setup
//!   Assistant.
//! * [`disk`] and [`remove`] — "Remove Sankasi from This Computer": the disk layout is probed for real (`lsblk`,
//!   `efibootmgr -v`), the plan differs between a dual boot with Windows and a Sankasi-only disk, and the removal is
//!   written as a script the one-shot recovery boot runs (the running system cannot delete itself).
//! * [`handoff`] — arming that one-shot boot: the script, its marker and a `systemd` one-shot unit under any root.
//!
//! Every destructive entry point takes the same guards: an administrator's password, the typed confirmation word
//! ([`remove::CONFIRMATION_WORD`] for a removal), and a dry-run summary of the plan that is shown before the red
//! confirmation ([`remove::plan`], [`erase::plan`], [`reset::plan`]).
#![allow(dead_code)] // the pane, the installer and the recovery boot do not all call every entry point yet

pub mod admin;
pub mod disk;
pub mod erase;
pub mod handoff;
pub mod remove;
pub mod reset;

#[cfg(test)]
mod tests;

use std::fmt;

/// The three choices of the pane, in the order macOS lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Choice {
    /// Reset All Settings… — settings only, files and apps kept.
    ResetAllSettings,
    /// Erase All Content and Settings… — the Erase Assistant.
    EraseAllContent,
    /// Remove Sankasi from This Computer… — the machine is handed back to its firmware.
    RemoveSankasi,
}

impl Choice {
    /// The button label, as the pane draws it.
    pub fn label(self) -> &'static str {
        match self {
            Choice::ResetAllSettings => "Reset All Settings…",
            Choice::EraseAllContent => "Erase All Content and Settings…",
            Choice::RemoveSankasi => "Remove Sankasi from This Computer…",
        }
    }

    /// Whether the choice destroys data rather than settings.
    pub fn destructive(self) -> bool {
        !matches!(self, Choice::ResetAllSettings)
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The words a plan lists, in the order it shows them: what changes, what is kept, and what happens after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub title: &'static str,
    pub changes: Vec<String>,
    pub kept: Vec<String>,
    pub after: Vec<String>,
    /// The line drawn in the danger colour above the final confirmation.
    pub warning: String,
}

impl Summary {
    /// The dry-run text, one line per entry: what the confirmation sheet shows and what the log keeps.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(self.title);
        out.push('\n');
        for c in &self.changes {
            out.push_str("• ");
            out.push_str(c);
            out.push('\n');
        }
        if !self.kept.is_empty() {
            out.push_str("Kept\n");
            for k in &self.kept {
                out.push_str("• ");
                out.push_str(k);
                out.push('\n');
            }
        }
        for a in &self.after {
            out.push_str("• ");
            out.push_str(a);
            out.push('\n');
        }
        out.push_str(&self.warning);
        out
    }
}