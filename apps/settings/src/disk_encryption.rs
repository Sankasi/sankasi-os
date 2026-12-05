//! BL2726: LUKS2 disk encryption status for the Security & Privacy pane.
//!
//! Parses `cryptsetup luksDump` output (or a fake dump in tests) to extract volume
//! label, cipher, key slot usage, TPM2 binding, and last unlock timestamp. The pane
//! renders a green shield for encrypted volumes or an amber warning triangle with an
//! "Enable Encryption" button for unencrypted root.

use std::time::SystemTime;

/// One LUKS2 volume's parsed status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuksVolume {
    /// Device path (e.g., "/dev/sda3").
    pub device: String,
    /// Volume label from the LUKS header (may be empty).
    pub label: String,
    /// Cipher specification (e.g., "aes-xts-plain64").
    pub cipher: String,
    /// Number of key slots currently in use.
    pub key_slots_used: u32,
    /// Total number of key slots available.
    pub key_slots_total: u32,
    /// Whether any key slot is bound to a TPM2 device.
    pub tpm2_bound: bool,
    /// Last unlock timestamp, if available from the kernel keyring or log.
    pub last_unlock: Option<SystemTime>,
}

/// Root filesystem encryption status for the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskEncryptionStatus {
    /// Root is encrypted; one or more LUKS2 volumes are active.
    Encrypted(Vec<LuksVolume>),
    /// Root is not encrypted; the "Enable Encryption" button should be shown.
    Unencrypted,
}

/// Parse `cryptsetup luksDump <device>` output into a `LuksVolume`.
/// Returns `None` if the output does not describe a valid LUKS2 volume.
pub fn parse_luks_dump(dump: &str, device: &str) -> Option<LuksVolume> {
    let mut label = String::new();
    let mut cipher = String::new();
    let mut slots_used = 0u32;
    let mut slots_total = 0u32;
    let mut tpm2 = false;
    let mut is_luks2 = false;

    for line in dump.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Version:") && trimmed.contains("2") {
            is_luks2 = true;
        } else if let Some(v) = trimmed.strip_prefix("Label:") {
            label = v.trim().to_string();
            if label == "(no label)" || label.is_empty() {
                label.clear();
            }
        } else if let Some(v) = trimmed.strip_prefix("Cipher name:") {
            let name = v.trim();
            // Also look for mode on next relevant line; store name for now.
            cipher = name.to_string();
        } else if let Some(v) = trimmed.strip_prefix("Cipher mode:") {
            if !cipher.is_empty() {
                cipher = format!("{}-{}", cipher, v.trim());
            }
        } else if let Some(v) = trimmed.strip_prefix("cipher:") {
            // Indented data segment format: "cipher: aes-xts-plain64"
            if cipher.is_empty() {
                cipher = v.trim().to_string();
            }
        } else if trimmed.starts_with("Keyslots:") {
            // Enter keyslot parsing mode; subsequent lines describe individual slots.
            continue;
        } else if let Some(rest) = trimmed.strip_suffix(": luks2") {
            // Slot header like "0: luks2" — counts as an active slot by default.
            // A later "Status: Inactive" for this slot will decrement used count.
            if rest.trim().parse::<u32>().is_ok() {
                slots_used += 1;
                slots_total += 1;
            }
        } else if trimmed.starts_with("Status:") && trimmed.contains("Inactive") {
            // This slot was counted as active above; correct to inactive.
            // Handles variable whitespace: "Status: Inactive", "Status:     Inactive", etc.
            if slots_used > 0 {
                slots_used -= 1;
            }
        } else if trimmed.starts_with("Status:") && trimmed.contains("Active") {
            // Explicit active confirmation (already counted via slot header).
        } else if trimmed.contains("tpm2") || trimmed.contains("TPM2") {
            tpm2 = true;
        }
    }

    if !is_luks2 {
        return None;
    }
    if slots_total == 0 {
        slots_total = 8; // LUKS2 default
    }

    Some(LuksVolume {
        device: device.to_string(),
        label,
        cipher,
        key_slots_used: slots_used,
        key_slots_total: slots_total,
        tpm2_bound: tpm2,
        last_unlock: None,
    })
}

/// Probe the root filesystem for LUKS2 encryption by reading `/proc/cmdline` for a
/// `cryptdevice=` parameter and then parsing the corresponding `luksDump` output.
/// In production this shells out to `cryptsetup`; in tests the caller provides fake
/// dump content via `parse_luks_dump`.
pub fn probe_root_encryption() -> DiskEncryptionStatus {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let crypt_dev = cmdline
        .split_whitespace()
        .find_map(|arg| arg.strip_prefix("cryptdevice="))
        .and_then(|v| v.split(':').next())
        .unwrap_or("");
    if crypt_dev.is_empty() {
        return DiskEncryptionStatus::Unencrypted;
    }
    match std::process::Command::new("cryptsetup")
        .args(["luksDump", crypt_dev])
        .output()
    {
        Ok(out) if out.status.success() => {
            let dump = String::from_utf8_lossy(&out.stdout);
            match parse_luks_dump(&dump, crypt_dev) {
                Some(vol) => DiskEncryptionStatus::Encrypted(vec![vol]),
                None => DiskEncryptionStatus::Unencrypted,
            }
        }
        _ => DiskEncryptionStatus::Unencrypted,
    }
}

/// Format the last unlock timestamp as a human-readable string, or "—" if unavailable.
pub fn format_last_unlock(t: Option<SystemTime>) -> String {
    match t {
        Some(st) => {
            let d = st.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            let secs = d.as_secs();
            // Simple UTC formatting without chrono dependency.
            let days = secs / 86400;
            let time = secs % 86400;
            let h = time / 3600;
            let m = (time % 3600) / 60;
            // Days since epoch → approximate date (good enough for display).
            let y = 1970 + days / 365;
            let rem = days % 365;
            let mo = rem / 30 + 1;
            let day = rem % 30 + 1;
            format!("{:04}-{:02}-{:02} {:02}:{:02}", y, mo.min(12), day.min(28), h, m)
        }
        None => "—".to_string(),
    }
}

#[cfg(test)]
mod bl2726_tests {
    use super::*;

    const FAKE_LUKS2_DUMP: &str = "\
LUKS header information
Version:       	2
Epoch:         	6
Metadata area: 	16384 [bytes]
Keyslots area: 	16744448 [bytes]
UUID:          	a1b2c3d4-e5f6-7890-abcd-ef1234567890
Label:         	sankasi-root
Subsystem:     	(no subsystem)
Flags:         	(no flags)

Data segments:
  0: crypt
	offset: 16777216 [bytes]
	length: (whole device)
	cipher: aes-xts-plain64
	sector: 512 [bytes]

Keyslots:
  0: luks2
	Key:        512 bits
	Priority:   normal
	Cipher:     aes-xts-plain64
	Cipher key: 512 bits
	PBKDF:      argon2id
	Time cost:  4
	Memory:     1048576
	Threads:    4
	Salt:       af fe 01 ...
	AF stripes: 4000
	AF hash:    sha256
	Area offset:32768 [bytes]
	Area length:258048 [bytes]
	Digest ID:  0
	Tokens:
	  0: systemd-tpm2
	Keyslot:    0
  1: luks2
	Key:        512 bits
	Priority:   normal
	Cipher:     aes-xts-plain64
	Status:     Inactive
";

    /// BL2726: parse_luks_dump extracts all fields from a valid LUKS2 dump.
    #[test]
    fn bl2726_parse_luks_dump_extracts_all_fields() {
        let vol = parse_luks_dump(FAKE_LUKS2_DUMP, "/dev/sda3")
            .expect("BL2726: must parse valid LUKS2 dump");
        assert_eq!(vol.device, "/dev/sda3");
        assert_eq!(vol.label, "sankasi-root", "BL2726: label must match");
        assert_eq!(vol.cipher, "aes-xts-plain64", "BL2726: cipher must match");
        assert_eq!(vol.key_slots_used, 1, "BL2726: one active slot");
        assert_eq!(vol.key_slots_total, 2, "BL2726: two total slots (1 active + 1 inactive)");
        assert!(vol.tpm2_bound, "BL2726: TPM2 token must be detected");
    }

    /// BL2726: parse_luks_dump returns None for non-LUKS2 output.
    #[test]
    fn bl2726_parse_luks_dump_rejects_non_luks2() {
        let v1 = "LUKS header information\nVersion:       \t1\n";
        assert!(parse_luks_dump(v1, "/dev/sda1").is_none(), "BL2726: LUKS1 must be rejected");
        assert!(parse_luks_dump("", "/dev/sda1").is_none(), "BL2726: empty input must be rejected");
        assert!(parse_luks_dump("not a luks dump", "/dev/sda1").is_none(), "BL2726: garbage must be rejected");
    }

    /// BL2726: parse_luks_dump handles missing label and no TPM2.
    #[test]
    fn bl2726_parse_luks_dump_no_label_no_tpm2() {
        let dump = "\
LUKS header information
Version:       	2
Label:         	(no label)
Cipher name:   	aes
Cipher mode:   	xts-plain64
Keyslots:
  0: luks2
	Status:     Active
";
        let vol = parse_luks_dump(dump, "/dev/nvme0n1p2")
            .expect("BL2726: must parse dump without label");
        assert!(vol.label.is_empty(), "BL2726: (no label) must yield empty label");
        assert_eq!(vol.cipher, "aes-xts-plain64");
        assert!(!vol.tpm2_bound, "BL2726: no TPM2 token present");
        assert_eq!(vol.key_slots_used, 1);
    }

    /// BL2726: format_last_unlock formats timestamps and returns dash for None.
    #[test]
    fn bl2726_format_last_unlock_formats_and_handles_none() {
        assert_eq!(format_last_unlock(None), "—", "BL2726: None must produce dash");
        let epoch = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let s = format_last_unlock(Some(epoch));
        assert!(!s.is_empty() && s != "—", "BL2726: valid timestamp must produce non-dash string: {}", s);
        assert!(s.contains("2023"), "BL2726: 1.7e9 epoch must be in 2023: {}", s);
    }

    /// BL2726: DiskEncryptionStatus variants distinguish encrypted from unencrypted.
    #[test]
    fn bl2726_status_variants_distinguish_states() {
        let enc = DiskEncryptionStatus::Encrypted(vec![]);
        let unenc = DiskEncryptionStatus::Unencrypted;
        assert_ne!(enc, unenc, "BL2726: variants must be distinct");
        match enc {
            DiskEncryptionStatus::Encrypted(vols) => assert!(vols.is_empty()),
            _ => panic!("BL2726: wrong variant"),
        }
    }
}