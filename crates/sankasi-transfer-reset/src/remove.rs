//! BL10074 (3): "Remove Sankasi from This Computer…".
//!
//! The running system cannot delete itself, so the removal is a plan plus a script: the plan is what the sheet shows
//! (and what the dry run of the the build host harness checks), the script is what the one-shot recovery boot runs
//! ([`crate::handoff`]). The plan depends on what the machine holds:
//!
//! * a dual boot with Windows — Sankasi's partitions go, Sankasi's files and NVRAM entries leave the shared EFI
//!   partition, Windows Boot Manager becomes the default, and the freed space is either grown into the Windows
//!   partition or left free;
//! * a Sankasi-only disk — the computer will have no operating system, so the sheet offers to write a bootable USB
//!   installer for another system first and then requires typing `REMOVE SANKASI`.
//!
//! Both end by rebooting: into Windows when there is one, into the firmware's setup when there is not
//! (`systemctl reboot --firmware-setup`).

use crate::disk::DiskLayout;

/// The word the person types before a removal of a Sankasi-only computer may run.
pub const CONFIRMATION_WORD: &str = "REMOVE SANKASI";

/// The one-shot script's path on the target system.
pub const SCRIPT: &str = "/var/lib/sankasi/remove-sankasi.sh";

/// The marker the USB step leaves when the person wrote an installer for another system first.
pub const USB_MARKER: &str = "/run/sankasi/usb-installer-written";

/// What the machine is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    /// Sankasi shares the disk with Windows.
    DualBootWindows,
    /// Sankasi is the only operating system: removing it leaves the computer without one.
    SankasiOnly,
    /// The probe could not read the disk; a removal refuses rather than guess.
    Unknown,
}

/// What the person chose in the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Dual boot: grow the Windows partition into the freed space instead of leaving it free.
    pub grow_windows: bool,
    /// Sankasi only: write a bootable USB installer for another operating system before removing.
    pub make_usb_installer: bool,
}

/// One step of the plan, as the sheet lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub title: &'static str,
    pub detail: String,
}

/// A removal plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub setup: Setup,
    pub steps: Vec<Step>,
    /// Whether the sheet requires [`CONFIRMATION_WORD`] to be typed.
    pub requires_typed_word: bool,
    /// The partitions and boot entries the removal deletes.
    pub scope: crate::disk::RemovalScope,
    pub options: Options,
}

impl Plan {
    /// The plan for `layout`. [`Setup::Unknown`] yields a plan with no steps and an error summary.
    pub fn new(layout: &DiskLayout, options: Options) -> Plan {
        let setup = classify(layout);
        let scope = layout.removal_scope();
        let mut plan = Plan { setup, steps: Vec::new(), requires_typed_word: false, scope, options };
        match setup {
            Setup::DualBootWindows => plan.dual_boot_steps(layout),
            Setup::SankasiOnly => plan.sankasi_only_steps(layout),
            Setup::Unknown => plan.steps.push(Step {
                title: "Cannot read this computer's disks",
                detail: layout.error.clone().unwrap_or_else(|| "no disk layout".into()),
            }),
        }
        plan
    }

    fn dual_boot_steps(&mut self, layout: &DiskLayout) {
        let names: Vec<String> = self.scope.partitions.clone();
        let windows = layout.windows_entry().map(|e| e.id.clone()).unwrap_or_default();
        self.steps.push(Step {
            title: "Delete the Sankasi partitions",
            detail: if names.is_empty() {
                "No Sankasi partition of its own was found; the shared partitions are kept.".into()
            } else {
                format!("{} on {} are deleted with their data.", names.join(", "), layout.disk)
            },
        });
        self.steps.push(Step {
            title: "Remove Sankasi's files from the EFI partition",
            detail: match layout.esp_mount.as_deref() {
                Some(m) => format!("{m}/EFI/sankasi is deleted; the EFI partition and Windows' files stay."),
                None => "The EFI partition is not mounted; its Sankasi files cannot be found.".into(),
            },
        });
        self.steps.push(Step {
            title: "Remove Sankasi's boot entries",
            detail: if self.scope.entries.is_empty() {
                "The firmware holds no Sankasi entry.".into()
            } else {
                format!("Firmware entries {} are deleted.", self.scope.entries.join(", "))
            },
        });
        self.steps.push(Step {
            title: "Make Windows Boot Manager the default",
            detail: if windows.is_empty() {
                "Windows was found on the disk but the firmware lists no Windows entry; the fallback path is left in place.".into()
            } else {
                format!("Entry {windows} (Windows Boot Manager) becomes the first boot option.")
            },
        });
        self.steps.push(if self.options.grow_windows {
            Step {
                title: "Grow the Windows partition into the freed space",
                detail: format!("The partition table of {} is extended; Windows keeps its data and shows the new size at its next boot.", layout.disk),
            }
        } else {
            Step {
                title: "Leave the freed space free",
                detail: "The space stays unallocated on the disk; Windows keeps its own partition as it is.".into(),
            }
        });
        self.steps.push(Step {
            title: "Restart into Windows",
            detail: "The computer restarts and boots Windows Boot Manager.".into(),
        });
    }

    fn sankasi_only_steps(&mut self, layout: &DiskLayout) {
        self.requires_typed_word = true;
        self.steps.push(Step {
            title: "This computer will have no operating system",
            detail: format!("Sankasi is the only system on {}. After the removal the firmware finds nothing to boot.", layout.disk),
        });
        if self.options.make_usb_installer {
            self.steps.push(Step {
                title: "Write a bootable USB installer for another operating system first",
                detail: format!("The removal waits until a USB installer is written ({USB_MARKER} appears); the computer is not left without a way to install another system."),
            });
        }
        let names: Vec<String> = self.scope.partitions.clone();
        self.steps.push(Step {
            title: "Delete every Sankasi partition",
            detail: if names.is_empty() {
                "No partition of its own was found.".into()
            } else {
                format!("{} on {} are deleted with their data.", names.join(", "), layout.disk)
            },
        });
        self.steps.push(Step {
            title: "Remove Sankasi's boot entries",
            detail: if self.scope.entries.is_empty() {
                "The firmware holds no Sankasi entry.".into()
            } else {
                format!("Firmware entries {} are deleted.", self.scope.entries.join(", "))
            },
        });
        self.steps.push(Step {
            title: "Restart into the firmware setup",
            detail: "The computer restarts into its firmware setup, where another operating system can be installed or booted from USB.".into(),
        });
    }

    /// The dry-run summary: the sheet's text and the line the the build host harness compares.
    pub fn summary(&self) -> crate::Summary {
        match self.setup {
            Setup::DualBootWindows => crate::Summary {
                title: "Remove Sankasi from This Computer (dual boot with Windows)",
                changes: self.steps.iter().map(|s| format!("{} — {}", s.title, s.detail)).collect(),
                kept: vec![
                    "Windows and its files".to_string(),
                    "The shared EFI partition and Windows' boot files".to_string(),
                    "The firmware's settings".to_string(),
                ],
                after: vec!["The computer restarts into Windows.".to_string()],
                warning: "Sankasi and its files are deleted. This cannot be undone.".to_string(),
            },
            Setup::SankasiOnly => crate::Summary {
                title: "Remove Sankasi from This Computer (no other operating system)",
                changes: self.steps.iter().map(|s| format!("{} — {}", s.title, s.detail)).collect(),
                kept: vec!["The firmware's settings".to_string()],
                after: vec!["The computer restarts into its firmware setup.".to_string()],
                warning: format!("The computer will have no operating system. Type {CONFIRMATION_WORD} to continue.").to_string(),
            },
            Setup::Unknown => crate::Summary {
                title: "Remove Sankasi from This Computer",
                changes: self.steps.iter().map(|s| format!("{} — {}", s.title, s.detail)).collect(),
                kept: Vec::new(),
                after: Vec::new(),
                warning: "The disks could not be read, so nothing can be removed.".to_string(),
            },
        }
    }
}

/// Whether `layout` is a dual boot with Windows or a Sankasi-only disk.
pub fn classify(layout: &DiskLayout) -> Setup {
    if layout.error.is_some() {
        return Setup::Unknown;
    }
    let esp = layout.esp().map(|p| p.dev.clone());
    let windows_on_disk = layout.partitions.iter().any(|p| {
        p.fstype == "ntfs" || (p.fstype == "vfat" && Some(p.dev.as_str()) != esp.as_deref())
    });
    if layout.windows_entry().is_some() || windows_on_disk {
        Setup::DualBootWindows
    } else {
        Setup::SankasiOnly
    }
}

/// Whether the typed text confirms a removal (`REMOVE SANKASI`, exactly).
pub fn confirmation_ok(typed: &str) -> bool {
    typed.trim() == CONFIRMATION_WORD
}

/// The partition number `sgdisk` and `growpart` want: `sda3` → 3, `nvme0n1p2` → 2.
pub fn partition_number(name: &str) -> Option<u32> {
    let digits: String = name.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect();
    digits.parse().ok()
}

/// The one-shot script. It runs as root from the recovery boot, with the Sankasi disk's ESP mounted at
/// `$ESP` (the recovery session mounts it; the script falls back to `/boot/vfat/efi`).
pub fn script(layout: &DiskLayout, plan: &Plan) -> Vec<String> {
    let mut out = vec![
        "#!/bin/sh".to_string(),
        "# BL10074: Remove Sankasi from This Computer — run once, from the one-shot recovery boot.".to_string(),
        "set -eu".to_string(),
        "log=/var/log/sankasi-remove.log".to_string(),
        "exec >>\"$log\" 2>&1".to_string(),
        "echo \"$(date -Is) removal starting\"".to_string(),
        "ESP=${ESP:-/boot/vfat/efi}".to_string(),
        format!("disk={}", layout.disk),
    ];
    if plan.setup == Setup::SankasiOnly && plan.options.make_usb_installer {
        out.push(format!("[ -e {USB_MARKER} ] || {{ echo \"a USB installer for another system has not been written ({USB_MARKER})\"; exit 1; }}"));
    }
    out.push("# the firmware's Sankasi entries go first: a half-deleted loader must not be booted".to_string());
    for e in &plan.scope.entries {
        out.push(format!("efibootmgr -b {e} -B || true"));
    }
    for name in &plan.scope.partitions {
        out.push(format!("wipefs -a /dev/{name} || true"));
        if let Some(n) = partition_number(name) {
            out.push(format!("sgdisk --delete={n} /dev/{} || true", layout.disk));
        }
    }
    match plan.setup {
        Setup::DualBootWindows => {
            out.push("rm -rf \"$ESP/EFI/sankasi\"".to_string());
            if let Some(w) = layout.windows_entry() {
                out.push(format!("efibootmgr -o {} || true", w.id));
            }
            if plan.options.grow_windows {
                let win = layout.partitions.iter().find(|p| p.fstype == "ntfs").map(|p| p.name.clone());
                if let Some(name) = win {
                    if let Some(n) = partition_number(&name) {
                        out.push(format!("growpart /dev/{} {n} || true", layout.disk));
                    }
                }
            }
            out.push("echo \"$(date -Is) removal complete, booting Windows\"".to_string());
            out.push("systemctl reboot --force --force".to_string());
        }
        Setup::SankasiOnly => {
            out.push("rm -rf \"$ESP/EFI/sankasi\" \"$ESP/EFI/BOOT/BOOTX64.EFI\"".to_string());
            out.push("echo \"$(date -Is) removal complete, entering firmware setup\"".to_string());
            out.push("systemctl reboot --firmware-setup".to_string());
        }
        Setup::Unknown => {
            out.push("echo \"the disk layout could not be read; nothing was removed\"".to_string());
            out.push("exit 1".to_string());
        }
    }
    out
}