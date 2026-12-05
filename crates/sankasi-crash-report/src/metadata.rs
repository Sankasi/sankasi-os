//! BL3298: what a crash report says about the computer: the app version, the OS version (`/etc/os-release`), the kernel (`uname`), the GPU model
//! (`lspci`) and the active theme; never the user name, the host name (at most a salted hash, for telling duplicates apart) or file contents. The
//! sources are behind `SystemSource` so tests give fixtures.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub trait SystemSource {
    fn os_release(&self) -> String;
    fn kernel(&self) -> String;
    fn lspci(&self) -> String;
    fn theme(&self) -> Option<String>;
    fn hostname(&self) -> Option<String>;
}

/// The real computer.
pub struct RealSystem;

impl SystemSource for RealSystem {
    fn os_release(&self) -> String {
        std::fs::read_to_string("/etc/os-release").unwrap_or_default()
    }

    fn kernel(&self) -> String {
        // SAFETY: uname fills the struct it is given
        let mut u: libc::utsname = unsafe { std::mem::zeroed() };
        if unsafe { libc::uname(&mut u) } != 0 {
            return String::new();
        }
        let c = |p: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(p.as_ptr()) }.to_string_lossy().into_owned();
        format!("{} {}", c(&u.sysname), c(&u.release))
    }

    fn lspci(&self) -> String {
        std::process::Command::new("lspci").arg("-mm").stdin(std::process::Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    }

    fn theme(&self) -> Option<String> {
        // the theme the shell is wearing: the name the theme service keeps in the person's settings
        let home = std::env::var_os("HOME")?;
        let t = std::fs::read_to_string(std::path::Path::new(&home).join(".config/sankasi/theme")).ok()?;
        Some(t.trim().to_string()).filter(|t| !t.is_empty())
    }

    fn hostname(&self) -> Option<String> {
        std::fs::read_to_string("/etc/hostname").ok().map(|h| h.trim().to_string()).filter(|h| !h.is_empty())
    }
}

/// The metadata block of a report. There is no field for a user name, a host name or file contents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    pub app_name: String,
    pub app_version: String,
    pub os_name: String,
    pub os_version: String,
    pub kernel: String,
    pub gpu: String,
    pub theme: String,
    /// a salted hash of the host name (16 hex digits): the same computer gives the same value, the name cannot be read back
    pub device_hash: String,
}

/// `KEY=value` lines of os-release, quotes removed.
pub fn parse_os_release(text: &str, key: &str) -> String {
    text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('='))).map(|v| v.trim().trim_matches('"').to_string()).unwrap_or_default()
}

/// The first display controller of `lspci -mm`: `slot "VGA compatible controller" "Vendor" "Device" ...`.
pub fn parse_gpu(lspci: &str) -> String {
    for l in lspci.lines() {
        let f: Vec<&str> = l.split('"').collect();
        // f = [slot, class, "", vendor, "", device, ...]
        if f.len() >= 6 {
            let class = f[1].to_ascii_lowercase();
            if class.contains("vga") || class.contains("3d controller") || class.contains("display controller") {
                return format!("{} {}", f[3], f[5]).trim().to_string();
            }
        }
    }
    String::new()
}

const SALT: &str = "sankasi-crash-device-v1";

pub fn device_hash(hostname: &str) -> String {
    let d = Sha256::digest(format!("{SALT}:{hostname}").as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn collect(src: &dyn SystemSource, app_name: &str, app_version: &str) -> Metadata {
    let os = src.os_release();
    Metadata {
        app_name: app_name.to_string(),
        app_version: app_version.to_string(),
        os_name: parse_os_release(&os, "NAME"),
        os_version: parse_os_release(&os, "VERSION_ID"),
        kernel: src.kernel(),
        gpu: parse_gpu(&src.lspci()),
        theme: src.theme().unwrap_or_default(),
        device_hash: src.hostname().map(|h| device_hash(&h)).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub struct Fixture;
    impl SystemSource for Fixture {
        fn os_release(&self) -> String {
            "PRETTY_NAME=\"Sankasi OS 1.2\"\nNAME=\"Sankasi OS\"\nVERSION_ID=\"1.2\"\n".into()
        }
        fn kernel(&self) -> String {
            "Linux 6.12.1".into()
        }
        fn lspci(&self) -> String {
            "00:00.0 \"Host bridge\" \"Intel\" \"Hostbridge\" -r01\n00:02.0 \"VGA compatible controller\" \"Intel Corporation\" \"UHD Graphics 620\" -r07 \"Dell\" \"XPS\"\n".into()
        }
        fn theme(&self) -> Option<String> {
            Some("obsidian".into())
        }
        fn hostname(&self) -> Option<String> {
            Some("laptop-7".into())
        }
    }

    #[test]
    fn every_required_field_is_present_and_no_hostname_or_username_is_in_the_json() {
        let m = collect(&Fixture, "Notes", "2.4.1");
        assert_eq!((m.app_name.as_str(), m.app_version.as_str(), m.os_name.as_str(), m.os_version.as_str()), ("Notes", "2.4.1", "Sankasi OS", "1.2"));
        assert_eq!((m.kernel.as_str(), m.gpu.as_str(), m.theme.as_str()), ("Linux 6.12.1", "Intel Corporation UHD Graphics 620", "obsidian"));
        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("laptop-7"), "the host name is not in the payload: {json}");
        assert_eq!(m.device_hash.len(), 16);
        assert_eq!(m.device_hash, collect(&Fixture, "Other", "1").device_hash, "the same computer, the same hash");
        assert_ne!(m.device_hash, device_hash("laptop-8"));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        for k in ["hostname", "username", "user", "files", "file_contents", "home"] {
            assert!(v.get(k).is_none(), "no {k} field");
        }
    }

    #[test]
    fn a_computer_without_a_gpu_or_theme_gives_empty_fields_not_errors() {
        struct Bare;
        impl SystemSource for Bare {
            fn os_release(&self) -> String { String::new() }
            fn kernel(&self) -> String { String::new() }
            fn lspci(&self) -> String { String::new() }
            fn theme(&self) -> Option<String> { None }
            fn hostname(&self) -> Option<String> { None }
        }
        let m = collect(&Bare, "A", "1");
        assert!(m.gpu.is_empty() && m.theme.is_empty() && m.device_hash.is_empty());
    }

    #[test]
    fn the_real_system_reads_a_kernel_and_os() {
        let m = collect(&RealSystem, "A", "1");
        assert!(m.kernel.starts_with("Linux"), "{}", m.kernel);
    }
}
