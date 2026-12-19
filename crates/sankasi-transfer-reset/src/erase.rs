//! BL10074 (2): "Erase All Content and Settings…", the Erase Assistant.
//!
//! The plan names what goes (every account and its files, Wi-Fi passwords, installed apps' data, Bluetooth pairings)
//! and what stays (Sankasi itself, the firmware), then the computer signs the session out, wipes `/home` and the system
//! configuration, removes the extra users and restarts into the first-run Setup Assistant — the installer's account and
//! look steps (`/var/lib/sankasi/welcome-done` pending, which is the marker `sankasi-welcome` and the session read).
//!
//! On an encrypted disk the erase does not walk the files: it destroys the LUKS key and re-creates the volume, which
//! is what macOS does with FileVault.
//!
//! The commands are written, not run here: the running system cannot erase itself, so [`crate::handoff`] arms them as
//! a one-shot for the next boot.

use crate::disk::DiskLayout;

/// What an erase removes.
pub const REMOVED: &[&str] = &[
    "All user accounts and their files (every /home directory)",
    "Wi-Fi networks and their passwords",
    "Installed apps' data and preferences",
    "Bluetooth pairings",
    "System settings, the journal and the package cache",
];

/// What an erase keeps. Sankasi itself stays installed; the firmware and its settings are untouched.
pub const KEPT: &[&str] = &["Sankasi itself (the operating system stays installed)", "The firmware and its boot entries", "The recovery boot"];

/// How the volume is erased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// A plain filesystem: `/home` and the system configuration are wiped in place.
    Wipe,
    /// A LUKS volume: the key (and with it the header) is destroyed and the volume re-created empty.
    DestroyLuksKey,
}

/// The erase plan for a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub method: Method,
    /// The device the LUKS container lives on, when [`Method::DestroyLuksKey`].
    pub luks_device: Option<String>,
    /// The accounts that are removed (every account except the first one, which the Setup Assistant replaces).
    pub removed_users: Vec<String>,
}

impl Plan {
    /// The plan for `layout`, listing the machine's extra accounts.
    pub fn new(layout: &DiskLayout, users: &[String]) -> Self {
        let method = if layout.encrypted { Method::DestroyLuksKey } else { Method::Wipe };
        Self {
            method,
            luks_device: layout.luks_device.clone(),
            removed_users: users.to_vec(),
        }
    }

    /// The dry-run summary the sheet shows before the red confirmation.
    pub fn summary(&self) -> crate::Summary {
        let mut after = vec![
            "Sankasi signs you out.".to_string(),
            "/home and the system configuration are wiped.".to_string(),
        ];
        if !self.removed_users.is_empty() {
            after.push(format!("These accounts are removed: {}.", self.removed_users.join(", ")));
        }
        after.push("The computer restarts into the first-run Setup Assistant (account and look).".to_string());
        crate::Summary {
            title: match self.method {
                Method::Wipe => "Erase All Content and Settings",
                Method::DestroyLuksKey => "Erase All Content and Settings (encrypted disk: the disk key is destroyed)",
            },
            changes: REMOVED.iter().map(|s| s.to_string()).collect(),
            kept: KEPT.iter().map(|s| s.to_string()).collect(),
            after,
            warning: "Everything on this computer is deleted. This cannot be undone.".to_string(),
        }
    }
}

/// The one-shot script's path on the target system.
pub const SCRIPT: &str = "/var/lib/sankasi/erase-content.sh";

/// The commands the one-shot boot runs. `disk` is the device Sankasi's root is on.
pub fn script(plan: &Plan) -> Vec<String> {
    let mut out = vec![
        "#!/bin/sh".to_string(),
        "# BL10074: Erase All Content and Settings — run once, from the one-shot boot.".to_string(),
        "set -eu".to_string(),
        "log=/var/log/sankasi-erase.log".to_string(),
        "exec >>\"$log\" 2>&1".to_string(),
        "echo \"$(date -Is) erase starting\"".to_string(),
    ];
    match plan.method {
        Method::Wipe => {
            out.push("# sign the session out: every graphical and user session goes".to_string());
            out.push("loginctl terminate-seats || true".to_string());
            out.push("# Wi-Fi passwords and Bluetooth pairings".to_string());
            out.push("rm -f /etc/NetworkManager/system-connections/*".to_string());
            out.push("rm -rf /var/lib/NetworkManager".to_string());
            out.push("rm -rf /var/lib/bluetooth/*".to_string());
            out.push("# apps' data and preferences outside /home".to_string());
            out.push("rm -rf /var/lib/sankasi/app-state".to_string());
            out.push("rm -rf /var/cache/apt/archives/*".to_string());
            out.push("# wipe /home: its own filesystem when it has one, otherwise its directories".to_string());
            out.push("home_src=$(findmnt -n -o SOURCE /home || true)".to_string());
            out.push("if [ -n \"$home_src\" ]; then".to_string());
            out.push("  umount /home || true".to_string());
            out.push("  wipefs -a \"$home_src\"".to_string());
            out.push("  mkfs.ext4 -F \"$home_src\"".to_string());
            out.push("  sed -i '\\|\\s/home\\s|d' /etc/fstab".to_string());
            out.push("  mkdir -p /home && mount /home".to_string());
            out.push("else".to_string());
            out.push("  rm -rf /home/lost+found /home/* /home/.[!.]*".to_string());
            out.push("fi".to_string());
            out.push("# every account but the first, and the system configuration".to_string());
            for u in &plan.removed_users {
                out.push(format!("userdel -r --force {u} || true"));
            }
            out.push("rm -rf /var/lib/AccountsService/users/*".to_string());
            out.push("rm -rf /etc/sankasi /var/lib/sankasi/settings /var/log/journal/*".to_string());
            out.push("rm -rf /tmp/* /var/tmp/*".to_string());
        }
        Method::DestroyLuksKey => {
            let dev = plan.luks_device.as_deref().unwrap_or("");
            out.push("loginctl terminate-seats || true".to_string());
            out.push(format!("umount -R / || true"));
            out.push(format!("# the key is destroyed: the data on {dev} becomes unreadable"));
            out.push(format!("cryptsetup erase --batch-mode {dev} || cryptsetup luksErase --batch-mode {dev}"));
            out.push(format!("cryptsetup luksFormat --batch-mode --type luks2 {dev}"));
            out.push("echo wiped".to_string());
        }
    }
    out.push("# the first-run Setup Assistant runs at the next login".to_string());
    out.push("rm -f /var/lib/sankasi/welcome-completed".to_string());
    out.push("touch /var/lib/sankasi/welcome-done".to_string());
    out.push("rm -f /var/lib/sankasi/erase-done".to_string());
    out.push("touch /var/lib/sankasi/erase-done".to_string());
    out.push("sync".to_string());
    out.push("echo \"$(date -Is) erase complete, rebooting\"".to_string());
    out
}