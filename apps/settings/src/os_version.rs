//! BL3339: the About pane's OS version: /etc/os-release read in one place, the build date out of BUILD_ID, the comparison of two
//! versions and the detection of a newer one (the update badge). `Sankasi OS <version>` never says Debian or Linux (BL385).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::cmp::Ordering;
use std::sync::Mutex;

/// The fields of /etc/os-release About uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OsRelease {
    pub pretty_name: Option<String>,
    pub version_id: Option<String>,
    pub build_id: Option<String>,
    pub base_version: Option<String>,
}

fn field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
}

impl OsRelease {
    pub fn parse(text: &str) -> OsRelease {
        OsRelease {
            pretty_name: field(text, "PRETTY_NAME"),
            version_id: field(text, "VERSION_ID"),
            build_id: field(text, "BUILD_ID"),
            base_version: field(text, "BASE_VERSION"),
        }
    }
    pub fn load() -> OsRelease {
        OsRelease::parse(&std::fs::read_to_string("/etc/os-release").unwrap_or_default())
    }
    /// The version About shows (VERSION_ID, "0.1.0" when the image does not say).
    pub fn version(&self) -> String {
        self.version_id.clone().unwrap_or_else(|| "0.1.0".into())
    }
}

/// `202611280303` (the image's BUILD_ID: year, month, day, hour, minute) as `2026-11-28`.
pub fn build_date(build_id: &str) -> Option<String> {
    let id = build_id.trim();
    if id.len() < 8 || !id.bytes().take(8).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (&id[0..4], &id[4..6], &id[6..8]);
    let (mi, di): (u32, u32) = (m.parse().ok()?, d.parse().ok()?);
    ((1..=12).contains(&mi) && (1..=31).contains(&di)).then(|| format!("{y}-{m}-{d}"))
}

/// `Sankasi OS 0.1.0`, and the build date after it when the image recorded one: `Sankasi OS 0.1.0 (built 2026-11-28)`.
pub fn version_line(r: &OsRelease) -> String {
    let base = format!("Sankasi OS {}", r.version());
    match r.build_id.as_deref().and_then(build_date) {
        Some(d) => format!("{base} (built {d})"),
        None => base,
    }
}

/// A package version as its release numbers and its build: `1:0.2.0+202611300101.gabc` is ([0, 2, 0], 202611300101).
fn parts(v: &str) -> (Vec<u64>, u64) {
    let v = v.split_once(':').map_or(v, |(_, rest)| rest);
    let (release, meta) = v.split_once('+').unwrap_or((v, ""));
    let nums = release.split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect();
    let build = meta.split('.').find_map(|p| p.parse::<u64>().ok()).unwrap_or(0);
    (nums, build)
}

/// Release numbers first, then the build.
pub fn compare(a: &str, b: &str) -> Ordering {
    let ((an, ab), (bn, bb)) = (parts(a), parts(b));
    let n = an.len().max(bn.len());
    for i in 0..n {
        let (x, y) = (an.get(i).copied().unwrap_or(0), bn.get(i).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    ab.cmp(&bb)
}

/// Whether `candidate` is newer than `installed`.
pub fn newer(installed: &str, candidate: &str) -> bool {
    compare(candidate, installed) == Ordering::Greater
}

/// The `Candidate:` version of `apt-cache policy <package>`.
pub fn policy_candidate(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("Candidate:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != "(none)")
}

static NEWER: Mutex<Option<String>> = Mutex::new(None);

/// Tests that set the process-wide newer version hold this so they do not see each other's.
#[cfg(test)]
pub static NEWER_LOCK: Mutex<()> = Mutex::new(());

/// The newer version the last detection found (None: up to date, or not looked yet). The update badge is shown while this is Some.
pub fn newer_version() -> Option<String> {
    NEWER.lock().ok().and_then(|n| n.clone())
}

pub fn set_newer_version(v: Option<String>) {
    if let Ok(mut n) = NEWER.lock() {
        *n = v;
    }
}

/// The package the OS version is the version of.
pub const OS_PACKAGE: &str = "sankasi-desktop";

/// The newer version of the OS package, from the installed and the candidate versions (`None` when there is none or either is
/// unknown).
pub fn detect(installed: Option<&str>, policy_text: &str) -> Option<String> {
    let installed = installed?;
    let candidate = policy_candidate(policy_text)?;
    newer(installed, &candidate).then_some(candidate)
}

/// Look for a newer OS version in the background (what a check for updates starts): `apt-cache policy` on a worker thread, the answer
/// in `newer_version`.
pub fn detect_in_background() {
    let _ = std::thread::Builder::new().name("os-newer-version".into()).spawn(|| {
        let installed = crate::system_info::package_version();
        let policy = crate::service_cli::command("apt-cache").args(["policy", OS_PACKAGE]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        set_newer_version(detect(installed.as_deref(), &policy));
    });
}

#[cfg(test)]
#[path = "bl3339_tests.rs"]
mod bl3339_tests;
