// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! AS2: the version and sizes the app page shows come from apt (`apt-cache show`), the same source the the test machine check compares with;
//! AppStream's DEP-11 data has the upstream release but no package size.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AptInfo {
    /// The candidate version of the package.
    pub version: String,
    /// `Installed-Size`, bytes (apt reports KiB).
    pub installed_bytes: u64,
    /// `Size`: the .deb's download size, bytes.
    pub download_bytes: u64,
}

/// The first (candidate) stanza of `apt-cache show` output.
pub fn parse_apt_show(text: &str) -> Option<AptInfo> {
    let stanza = text.split("\n\n").find(|s| s.lines().any(|l| l.starts_with("Package:")))?;
    let mut info = AptInfo::default();
    for l in stanza.lines() {
        if let Some(v) = l.strip_prefix("Version:") {
            info.version = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Installed-Size:") {
            info.installed_bytes = v.trim().parse::<u64>().unwrap_or(0) * 1024;
        } else if let Some(v) = l.strip_prefix("Size:") {
            info.download_bytes = v.trim().parse().unwrap_or(0);
        }
    }
    (!info.version.is_empty()).then_some(info)
}

/// Ask apt about `package` (none when apt-cache is missing or the package is unknown). Under test nothing is run.
pub fn apt_show(package: &str) -> Option<AptInfo> {
    #[cfg(test)]
    {
        let _ = package;
        return None;
    }
    #[cfg(not(test))]
    {
        if package.is_empty() || package.starts_with('-') {
            return None;
        }
        let out = std::process::Command::new("apt-cache").args(["show", "--no-all-versions", package]).output().ok()?;
        out.status.success().then(|| parse_apt_show(&String::from_utf8_lossy(&out.stdout))).flatten()
    }
}

/// BL2220: spare room wanted on top of the installed size.
pub const SPACE_MARGIN: u64 = 100_000_000;

/// BL2220: a warning when the target has less free space than the app's installed size plus the margin, naming the shortfall.
pub fn space_warning(installed_bytes: u64, free_bytes: u64) -> Option<String> {
    let need = installed_bytes + SPACE_MARGIN;
    (free_bytes < need).then(|| format!("Not enough free space: {} more is needed ({} installed plus {} spare, {} free).", format_size(need - free_bytes), format_size(installed_bytes), format_size(SPACE_MARGIN), format_size(free_bytes)))
}

thread_local! {
    /// Tests give the free space of the target.
    static FREE_OVERRIDE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn set_test_free_space(v: Option<u64>) {
    FREE_OVERRIDE.with(|f| f.set(v));
}

/// Free bytes where apps are installed (`statvfs` of /usr).
pub fn free_bytes_for_install() -> Option<u64> {
    if let Some(v) = FREE_OVERRIDE.with(|f| f.get()) {
        return Some(v);
    }
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        let path = std::ffi::CString::new("/usr").ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(path.as_ptr(), &mut st) } == 0).then(|| st.f_bavail as u64 * st.f_frsize as u64)
    }
}

/// "12.3 MB" for a byte count (decimal megabytes, as the app page shows).
pub fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{} kB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_show_gives_version_and_sizes_of_the_first_stanza() {
        let t = "Package: gitg\nVersion: 44-2\nInstalled-Size: 2048\nSize: 500000\nDescription: x\n\nPackage: gitg\nVersion: 43-1\nInstalled-Size: 1\nSize: 1\n";
        assert_eq!(parse_apt_show(t), Some(AptInfo { version: "44-2".into(), installed_bytes: 2048 * 1024, download_bytes: 500_000 }));
        assert_eq!(parse_apt_show("E: no packages found"), None);
    }

    #[test]
    fn sizes_are_formatted_in_decimal_units() {
        assert_eq!(format_size(12_345_678), "12.3 MB");
        assert_eq!(format_size(4_500), "4 kB");
        assert_eq!(format_size(12), "12 B");
    }
}
