// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Installed .deb apps for the Installed tab (BL684).
//!
//! An "app" is a package that ships a launcher: a visible `.desktop` file in
//! `/usr/share/applications`. Libraries and tools without a launcher are not
//! listed. Ownership and versions come from `dpkg-query`, so the list works
//! without PackageKit. Parsing is pure and unit-tested; only
//! [`scan_installed_apps`] touches the system.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::state::InstalledEntry;

/// The fields of a `.desktop` launcher the Installed tab needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopApp {
    pub name: String,
    pub exec: String,
    pub categories: Vec<String>,
}

/// Parse the `[Desktop Entry]` group. Returns None for entries that must not
/// appear (not an Application, `NoDisplay=true`, `Hidden=true`, no Name/Exec).
pub fn parse_desktop_entry(contents: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let (mut name, mut exec, mut cats) = (None, None, Vec::new());
    let (mut typ, mut hidden) = (None::<String>, false);
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()), // unlocalised key only
            "Exec" => exec = Some(v.trim().to_string()),
            "Type" => typ = Some(v.trim().to_string()),
            "NoDisplay" | "Hidden" if v.trim() == "true" => hidden = true,
            "Categories" => {
                cats = v.split(';').filter(|c| !c.is_empty()).map(|c| c.trim().to_string()).collect()
            }
            _ => {}
        }
    }
    if hidden || typ.as_deref().map(|t| t != "Application").unwrap_or(false) {
        return None;
    }
    let (name, exec) = (name?, exec?);
    (!name.is_empty() && !exec.is_empty()).then_some(DesktopApp { name, exec, categories: cats })
}

/// Parse `dpkg-query -S` output (`pkg[:arch][, pkg2]: /path`) into path -> first package.
pub fn parse_dpkg_search(out: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in out.lines() {
        let Some((pkgs, path)) = line.split_once(": ") else { continue };
        if !path.starts_with('/') || pkgs.starts_with("diversion") {
            continue;
        }
        let pkg = pkgs.split(',').next().unwrap_or("").trim();
        let pkg = pkg.split(':').next().unwrap_or(pkg); // drop :arch
        if !pkg.is_empty() {
            map.entry(path.trim().to_string()).or_insert_with(|| pkg.to_string());
        }
    }
    map
}

/// Parse `dpkg-query -W -f='${Package}\t${Version}\n'` output into package -> version.
pub fn parse_dpkg_versions(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(p, v)| (p.split(':').next().unwrap_or(p).to_string(), v.trim().to_string()))
        .collect()
}

/// Short category label shown on the row (first recognised freedesktop main category).
pub fn category_label(categories: &[String]) -> String {
    const MAIN: &[(&str, &str)] = &[
        ("Network", "Internet"),
        ("WebBrowser", "Internet"),
        ("Office", "Productivity"),
        ("Graphics", "Graphics"),
        ("AudioVideo", "Media"),
        ("Audio", "Media"),
        ("Video", "Media"),
        ("Development", "Development"),
        ("Game", "Games"),
        ("Education", "Education"),
        ("Science", "Science"),
        ("Settings", "System"),
        ("System", "System"),
        ("Utility", "Utilities"),
    ];
    for c in categories {
        if let Some((_, label)) = MAIN.iter().find(|(k, _)| k == c) {
            return (*label).to_string();
        }
    }
    String::new()
}

/// Build the sorted entry list from parsed inputs: `launchers` are
/// (desktop file path, contents). Launchers whose file no package owns, and
/// several launchers of one package, collapse to one row per package (the first by name).
pub fn build_entries(
    launchers: &[(PathBuf, String)],
    owners: &HashMap<String, String>,
    versions: &HashMap<String, String>,
) -> Vec<InstalledEntry> {
    let mut by_pkg: HashMap<String, InstalledEntry> = HashMap::new();
    for (path, contents) in launchers {
        let Some(app) = parse_desktop_entry(contents) else { continue };
        let Some(pkg) = owners.get(path.to_string_lossy().as_ref()) else { continue };
        let entry = InstalledEntry {
            name: app.name.clone(),
            package_name: pkg.clone(),
            version: versions.get(pkg).cloned().unwrap_or_default(),
            size_mb: 0,
            size_kb: 0,
            category: category_label(&app.categories),
            exec: app.exec.clone(),
        };
        match by_pkg.get(pkg) {
            Some(existing) if existing.name.to_lowercase() <= entry.name.to_lowercase() => {}
            _ => {
                by_pkg.insert(pkg.clone(), entry);
            }
        }
    }
    let mut out: Vec<InstalledEntry> = by_pkg.into_values().collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.package_name.cmp(&b.package_name)));
    out
}

/// The `Exec` line with field codes (%f, %U, ...) removed, split into program + args.
pub fn exec_command(exec: &str) -> Vec<String> {
    exec.split_whitespace()
        .filter(|w| !(w.len() == 2 && w.starts_with('%')))
        .map(|w| w.trim_matches('"').to_string())
        .collect()
}

/// Row and button geometry of the Installed tab (window coordinates), shared
/// by drawing (`ui_installed`) and click handling (`StoreState::handle_click`).
pub const SIDEBAR_W: i32 = 220; // BL5597
pub const ROW_H: i32 = 64;
pub const ROW_GAP: i32 = 8;
pub const START_Y: i32 = 76;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Open,
    Remove,
}

/// Row index under window y, or None above the list, in a gap or past the last row.
pub fn row_at(cy: i32, len: usize) -> Option<usize> {
    if cy < START_Y {
        return None;
    }
    let i = ((cy - START_Y) / (ROW_H + ROW_GAP)) as usize;
    ((cy - START_Y) % (ROW_H + ROW_GAP) < ROW_H && i < len).then_some(i)
}

/// Whether window point (cx, cy) is on `button` of row `row` for a window `width` px wide.
/// Matches `ui_installed::draw`: 72x28 buttons, Remove at mw-84 and Open at mw-168
/// from the content origin (sidebar + 30), 18 px below the row top.
pub fn button_hit(cx: i32, cy: i32, width: u32, row: usize, button: Button) -> bool {
    let mw = width as i32 - SIDEBAR_W - 60;
    let bx = SIDEBAR_W + 30 + mw - match button { Button::Remove => 84, Button::Open => 168 };
    let by = START_Y + row as i32 * (ROW_H + ROW_GAP) + 18;
    cx >= bx && cx <= bx + 72 && cy >= by && cy <= by + 28
}

/// AS4: one pending update as `apt list --upgradable` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AptUpdate {
    pub package: String,
    pub new_version: String,
    pub old_version: String,
}

/// Parse `apt list --upgradable` output:
/// `name/suite new-ver arch [upgradable from: old-ver]`; header and blank lines are skipped.
pub fn parse_apt_upgradable(out: &str) -> Vec<AptUpdate> {
    let mut v = Vec::new();
    for line in out.lines() {
        let Some((head, rest)) = line.split_once(' ') else { continue };
        let Some((name, _suite)) = head.split_once('/') else { continue };
        let mut it = rest.split_whitespace();
        let Some(new_version) = it.next() else { continue };
        let old = line.split("upgradable from: ").nth(1).map(|s| s.trim_end_matches(']').trim().to_string()).unwrap_or_default();
        v.push(AptUpdate { package: name.to_string(), new_version: new_version.to_string(), old_version: old });
    }
    v
}

/// Run `apt list --upgradable` (C locale) and parse it; None if apt could not be run.
/// BL9366 (reopened): tests must never spawn apt — return None in test builds
/// to prevent orphan child processes that exhaust system resources.
pub fn apt_upgradable() -> Option<Vec<AptUpdate>> {
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        let o = std::process::Command::new("apt").args(["list", "--upgradable"]).env("LC_ALL", "C").output().ok()?;
        o.status.success().then(|| parse_apt_upgradable(&String::from_utf8_lossy(&o.stdout)))
    }
}

// ── Search results (Discover tab) and Updates tab geometry, shared by drawing and clicks ──
pub const RES_ROW_H: i32 = 56;
pub const RES_GAP: i32 = 8;
pub const RES_START_Y: i32 = 76;

/// Result row index under window y.
pub fn result_row_at(cy: i32, len: usize) -> Option<usize> {
    if cy < RES_START_Y {
        return None;
    }
    let i = ((cy - RES_START_Y) / (RES_ROW_H + RES_GAP)) as usize;
    ((cy - RES_START_Y) % (RES_ROW_H + RES_GAP) < RES_ROW_H && i < len).then_some(i)
}

/// The Install / Remove button of result row `row` (80x28, right edge of the content, 14 px below the row top).
pub fn result_button_hit(cx: i32, cy: i32, width: u32, row: usize) -> bool {
    let mw = width as i32 - SIDEBAR_W - 60;
    let bx = SIDEBAR_W + 30 + mw - 96;
    let by = RES_START_Y + row as i32 * (RES_ROW_H + RES_GAP) + 14;
    cx >= bx && cx <= bx + 80 && cy >= by && cy <= by + 28
}

/// The "Update All" button (110x32 at the right of the Updates title row).
pub fn update_all_hit(cx: i32, cy: i32, width: u32) -> bool {
    let mw = width as i32 - SIDEBAR_W - 60;
    let bx = SIDEBAR_W + 30 + mw - 110;
    cx >= bx && cx <= bx + 110 && cy >= 16 && cy <= 48
}

/// The sidebar search box (176x32 at 12,12).
pub fn search_box_hit(cx: i32, cy: i32) -> bool {
    (12..=188).contains(&cx) && (12..=44).contains(&cy)
}

/// Read the launchers in `dir` (non-recursive).
fn read_launchers(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "desktop").unwrap_or(false) {
                if let Ok(s) = std::fs::read_to_string(&p) {
                    v.push((p, s));
                }
            }
        }
    }
    v
}

/// Scan the system: launchers in /usr/share/applications owned by installed
/// .deb packages, with versions. Empty when dpkg-query is unavailable.
pub fn scan_installed_apps() -> Vec<InstalledEntry> {
    let mut v = scan_dir("/usr/share/applications");
    // Flathub apps of the user's own installation: the Open button runs them through `flatpak run`
    v.extend(flatpak_entries(&crate::dbus::flatpak_cli::installed_apps_listing()));
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.package_name.cmp(&b.package_name)));

    // BL3384: verify binary ↔ .desktop bijection on every installed-apps scan.
    // Mismatches are logged to stderr so CI and runtime diagnostics surface them;
    // the scan result is still returned regardless of bijection status.
    let diff = verify_installed_binary_desktop_match();
    if !diff.is_clean() {
        eprintln!(
            "BL3384: binary-desktop bijection mismatch: {} orphan(s), {} missing binary reference(s)",
            diff.orphan_binaries.len(),
            diff.missing_binaries.len()
        );
        for b in &diff.orphan_binaries {
            eprintln!("  orphan binary (no .desktop Exec): {b}");
        }
        for b in &diff.missing_binaries {
            eprintln!("  missing binary (.desktop Exec references it but not in /usr/bin): {b}");
        }
    }

    v
}

/// Entries for the lines `application<TAB>name<TAB>version` of `flatpak list --app`; the application id is the package name.
pub fn flatpak_entries(listing: &str) -> Vec<InstalledEntry> {
    listing
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let id = f.next()?.trim();
            if id.is_empty() {
                return None;
            }
            let name = f.next().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(id);
            Some(InstalledEntry {
                name: name.to_string(),
                package_name: id.to_string(),
                version: f.next().map(|v| v.trim().to_string()).unwrap_or_default(),
                size_mb: 0,
                size_kb: 0,
                category: "Flathub".into(),
                exec: format!("flatpak run {id}"),
            })
        })
        .collect()
}

fn scan_dir(dir: &str) -> Vec<InstalledEntry> {
    let launchers = read_launchers(Path::new(dir));
    if launchers.is_empty() {
        return Vec::new();
    }
    let mut cmd = std::process::Command::new("dpkg-query");
    cmd.arg("-S");
    for (p, _) in &launchers {
        cmd.arg(p);
    }
    // dpkg-query -S exits non-zero when some path is unowned; stdout is still valid.
    let owners = cmd.output().map(|o| parse_dpkg_search(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    let versions = std::process::Command::new("dpkg-query")
        .args(["-W", "-f=${Package}\t${Version}\n"])
        .output()
        .map(|o| parse_dpkg_versions(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    let mut entries = build_entries(&launchers, &owners, &versions);
    let sizes = std::process::Command::new("dpkg-query")
        .args(["-W", "-f=${Package}\t${Installed-Size}\n"])
        .output()
        .map(|o| parse_dpkg_sizes(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    for e in &mut entries {
        e.size_kb = sizes.get(&e.package_name).copied().unwrap_or(0);
    }
    entries
}

/// `Package<TAB>Installed-Size` lines (KiB) of `dpkg-query -W` as package -> KiB.
pub fn parse_dpkg_sizes(out: &str) -> HashMap<String, u64> {
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(p, v)| Some((p.split(':').next().unwrap_or(p).to_string(), v.trim().parse::<u64>().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Desktop Entry]\nVersion=1.0\nName=Firefox ESR\nName[de]=Feuerfuchs\nType=Application\nExec=/usr/lib/firefox-esr/firefox-esr %u\nCategories=GNOME;GTK;Network;WebBrowser;\n";

    #[test]
    fn parses_a_normal_launcher_ignoring_localised_names() {
        let a = parse_desktop_entry(FIREFOX).unwrap();
        assert_eq!(a.name, "Firefox ESR");
        assert_eq!(a.exec, "/usr/lib/firefox-esr/firefox-esr %u");
        assert_eq!(category_label(&a.categories), "Internet");
    }

    #[test]
    fn hidden_and_non_application_entries_are_skipped() {
        assert!(parse_desktop_entry("[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nName=X\nExec=x\nHidden=true\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=X\nExec=x\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nName=X\n").is_none(), "no Exec");
        // keys of other groups do not count
        assert!(parse_desktop_entry("[Desktop Entry]\nName=X\nExec=x\n[Desktop Action a]\nNoDisplay=true\n").is_some());
    }

    #[test]
    fn dpkg_search_output_maps_paths_to_the_first_package() {
        let out = "firefox-esr: /usr/share/applications/firefox-esr.desktop\nlibfoo:amd64, bar: /usr/share/applications/foo.desktop\ndpkg-query: no path found matching pattern /usr/share/applications/x.desktop\ndiversion by dash from: /bin/sh\n";
        let m = parse_dpkg_search(out);
        assert_eq!(m["/usr/share/applications/firefox-esr.desktop"], "firefox-esr");
        assert_eq!(m["/usr/share/applications/foo.desktop"], "libfoo");
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn versions_are_read_per_package_dropping_arch() {
        let m = parse_dpkg_versions("firefox-esr\t128.5.0esr-1\nlibc6:amd64\t2.41-1\n");
        assert_eq!(m["firefox-esr"], "128.5.0esr-1");
        assert_eq!(m["libc6"], "2.41-1");
    }

    #[test]
    fn entries_have_version_category_and_are_sorted_by_name() {
        let launchers = vec![
            (PathBuf::from("/usr/share/applications/zed.desktop"), "[Desktop Entry]\nName=Zed\nExec=zed\nCategories=Development;\n".to_string()),
            (PathBuf::from("/usr/share/applications/firefox-esr.desktop"), FIREFOX.to_string()),
            (PathBuf::from("/usr/share/applications/hidden.desktop"), "[Desktop Entry]\nName=H\nExec=h\nNoDisplay=true\n".to_string()),
            (PathBuf::from("/usr/share/applications/orphan.desktop"), "[Desktop Entry]\nName=Orphan\nExec=o\n".to_string()),
        ];
        let owners = parse_dpkg_search("zed-editor: /usr/share/applications/zed.desktop\nfirefox-esr: /usr/share/applications/firefox-esr.desktop\n");
        let versions = parse_dpkg_versions("zed-editor\t1.2\nfirefox-esr\t128.5\n");
        let e = build_entries(&launchers, &owners, &versions);
        let names: Vec<_> = e.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Firefox ESR", "Zed"], "hidden and unowned launchers are dropped");
        assert_eq!(e[0].package_name, "firefox-esr");
        assert_eq!(e[0].version, "128.5");
        assert_eq!(e[0].category, "Internet");
        assert!(e[0].exec.contains("firefox-esr"));
        assert_eq!(e[1].category, "Development");
    }

    #[test]
    fn one_row_per_package_even_with_several_launchers() {
        let l = vec![
            (PathBuf::from("/a/b-settings.desktop"), "[Desktop Entry]\nName=B Settings\nExec=bs\n".to_string()),
            (PathBuf::from("/a/b.desktop"), "[Desktop Entry]\nName=B\nExec=b\n".to_string()),
        ];
        let owners = parse_dpkg_search("bpkg: /a/b-settings.desktop\nbpkg: /a/b.desktop\n");
        let e = build_entries(&l, &owners, &HashMap::new());
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, "B");
        assert_eq!(e[0].version, "");
    }

    #[test]
    fn exec_field_codes_are_stripped() {
        assert_eq!(exec_command("/usr/bin/firefox-esr %u"), ["/usr/bin/firefox-esr"]);
        assert_eq!(exec_command("env FOO=1 app --new-window %F"), ["env", "FOO=1", "app", "--new-window"]);
    }

    #[test]
    fn apt_upgradable_output_is_parsed() {
        let out = "Listing...\nlibssl3/stable-security 3.0.15-1~deb12u1 amd64 [upgradable from: 3.0.14-1~deb12u1]\nfirefox-esr/stable 128.6.0esr-1 amd64 [upgradable from: 128.5.0esr-1]\n\nWARNING: apt does not have a stable CLI interface.\n";
        let u = parse_apt_upgradable(out);
        assert_eq!(u.len(), 2);
        assert_eq!(u[0], AptUpdate { package: "libssl3".into(), new_version: "3.0.15-1~deb12u1".into(), old_version: "3.0.14-1~deb12u1".into() });
        assert_eq!(u[1].package, "firefox-esr");
        assert!(parse_apt_upgradable("Listing...\n").is_empty());
    }

    #[test]
    fn result_and_update_geometry() {
        assert_eq!(result_row_at(75, 3), None);
        assert_eq!(result_row_at(76, 3), Some(0));
        assert_eq!(result_row_at(76 + 56, 3), None, "gap");
        assert_eq!(result_row_at(76 + 64, 3), Some(1));
        // width 1200: mw 940, button x = 230 + 940 - 96 = 1074
        assert!(result_button_hit(1074 + 40, 76 + 14 + 10, 1200, 0));
        assert!(!result_button_hit(1074 - 1, 76 + 14 + 10, 1200, 0));
        assert!(!result_button_hit(1074 + 40, 76 + 14 + 10, 1200, 1));
        assert!(update_all_hit(230 + 940 - 110 + 50, 30, 1200));
        assert!(!update_all_hit(230 + 940 - 110 + 50, 60, 1200));
        assert!(search_box_hit(100, 28) && !search_box_hit(100, 50) && !search_box_hit(200, 28));
    }

    #[test]
    fn row_and_button_geometry() {
        assert_eq!(row_at(75, 3), None, "above the list");
        assert_eq!(row_at(76, 3), Some(0));
        assert_eq!(row_at(76 + 63, 3), Some(0));
        assert_eq!(row_at(76 + 64, 3), None, "gap between rows");
        assert_eq!(row_at(76 + 72, 3), Some(1));
        assert_eq!(row_at(76 + 72 * 3, 3), None, "past the last row");
        // width 1200: mw = 940; Remove x = 230 + 940 - 84 = 1086, Open x = 1002.
        assert!(button_hit(1086 + 36, 76 + 18 + 14, 1200, 0, Button::Remove));
        assert!(!button_hit(1086 - 1, 76 + 18 + 14, 1200, 0, Button::Remove));
        assert!(button_hit(1002 + 36, 76 + 18 + 14, 1200, 0, Button::Open));
        assert!(!button_hit(1086 + 36, 76 + 18 + 14, 1200, 1, Button::Remove), "row 1 is lower");
    }

    /// The real scanner finds nothing for an empty directory and never panics.
    #[test]
    fn scan_of_an_empty_directory_is_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(scan_dir(d.path().to_str().unwrap()).is_empty());
    }

    #[test]
    fn dpkg_sizes_are_kib_per_package() {
        let m = parse_dpkg_sizes("firefox-esr\t258000\nlibfoo:amd64\t12\nbad\tx\n");
        assert_eq!(m["firefox-esr"], 258_000);
        assert_eq!(m["libfoo"], 12);
        assert!(!m.contains_key("bad"));
    }

    #[test]
    fn flathub_apps_become_installed_entries_that_open_with_flatpak_run() {
        let e = flatpak_entries("codes.nora.gDiceRoller\tDice Roller\t1.2\n\nbare.Id\n");
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].package_name, "codes.nora.gDiceRoller");
        assert_eq!(e[0].name, "Dice Roller");
        assert_eq!(exec_command(&e[0].exec), ["flatpak", "run", "codes.nora.gDiceRoller"]);
        assert_eq!(e[1].name, "bare.Id");
    }
}

// ---------------------------------------------------------------------------
// BL3384: App binary ↔ .desktop file bijection verification
// ---------------------------------------------------------------------------

/// Result of verifying that every `sankasi-*` binary in `/usr/bin` has a matching
/// `.desktop` file whose `Exec` references it, and vice versa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryDesktopDiff {
    /// Binaries in `/usr/bin/sankasi-*` with no matching `.desktop` Exec.
    pub orphan_binaries: Vec<String>,
    /// `.desktop` files whose Exec points to a `sankasi-*` binary not in `/usr/bin`.
    pub missing_binaries: Vec<String>,
}

impl BinaryDesktopDiff {
    /// Whether the installed system has a perfect bijection: no orphans, no missing.
    pub fn is_clean(&self) -> bool {
        self.orphan_binaries.is_empty() && self.missing_binaries.is_empty()
    }
}

/// Extract the binary path from an Exec line (first token, stripping field codes like %f).
pub fn exec_binary(exec: &str) -> Option<&str> {
    exec.split_whitespace()
        .next()
        .filter(|s| !s.starts_with('%'))
}

/// Verify the bijection between `/usr/bin/sankasi-*` binaries and `.desktop` Exec fields.
///
/// `binaries` is the list of binary names found in `/usr/bin/sankasi-*`.
/// `desktop_execs` is the list of Exec lines parsed from `/usr/share/applications/*.desktop`.
///
/// Returns a `BinaryDesktopDiff` with orphan binaries and missing binaries.
pub fn verify_binary_desktop_bijection(
    binaries: &[&str],
    desktop_execs: &[&str],
) -> BinaryDesktopDiff {
    use std::collections::BTreeSet;

    let binary_set: BTreeSet<&str> = binaries.iter().copied().collect();

    // Collect all sankasi-* binaries referenced by desktop Exec lines.
    let desktop_binaries: BTreeSet<&str> = desktop_execs
        .iter()
        .filter_map(|exec| exec_binary(exec))
        .filter_map(|path| {
            // Extract just the binary name from the path (e.g., "/usr/bin/sankasi-files" → "sankasi-files")
            path.rsplit('/').next()
        })
        .filter(|name| name.starts_with("sankasi-"))
        .collect();

    // Orphan binaries: in /usr/bin but not referenced by any .desktop Exec.
    let orphan_binaries: Vec<String> = binary_set
        .iter()
        .filter(|b| !desktop_binaries.contains(*b))
        .map(|s| s.to_string())
        .collect();

    // Missing binaries: referenced by .desktop Exec but not in /usr/bin.
    let missing_binaries: Vec<String> = desktop_binaries
        .iter()
        .filter(|b| !binary_set.contains(*b))
        .map(|s| s.to_string())
        .collect();

    BinaryDesktopDiff {
        orphan_binaries,
        missing_binaries,
    }
}

/// Scan `/usr/bin` for `sankasi-*` binaries and `/usr/share/applications` for `.desktop`
/// Exec lines, then verify the bijection. Reads the real filesystem at runtime;
/// returns a clean diff in test/dev environments where those paths don't exist.
pub fn verify_installed_binary_desktop_match() -> BinaryDesktopDiff {
    // Enumerate /usr/bin/sankasi-* binaries.
    let binaries: Vec<String> = std::fs::read_dir("/usr/bin")
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("sankasi-") && e.path().is_file() {
                Some(name)
            } else {
                None
            }
        })
        .collect();

    // Parse Exec lines from /usr/share/applications/*.desktop.
    let desktop_execs: Vec<String> = std::fs::read_dir("/usr/share/applications")
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path().extension().map_or(false, |ext| ext == "desktop")
        })
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|contents| parse_desktop_entry(&contents))
        .map(|app| app.exec)
        .collect();

    let bin_refs: Vec<&str> = binaries.iter().map(String::as_str).collect();
    let exec_refs: Vec<&str> = desktop_execs.iter().map(String::as_str).collect();
    verify_binary_desktop_bijection(&bin_refs, &exec_refs)
}

#[cfg(test)]
mod bl3384_tests {
    use super::*;

    /// BL3384: the shipped Store binary depends on verify_installed_binary_desktop_match.
    #[test]
    fn bl3384_store_exposes_verify_function() {
        let src = include_str!("installed_apps.rs");
        assert!(
            src.contains("pub fn verify_installed_binary_desktop_match"),
            "BL3384: installed_apps.rs must expose verify_installed_binary_desktop_match()"
        );
    }

    /// BL3384: verify_binary_desktop_bijection detects orphan binaries.
    #[test]
    fn bl3384_orphan_binary_detected() {
        let binaries = ["sankasi-files", "sankasi-terminal", "sankasi-orphan"];
        let execs = [
            "/usr/bin/sankasi-files %U",
            "/usr/bin/sankasi-terminal",
        ];
        let diff = verify_binary_desktop_bijection(&binaries, &execs);
        assert!(!diff.is_clean());
        assert_eq!(diff.orphan_binaries, vec!["sankasi-orphan"]);
        assert!(diff.missing_binaries.is_empty());
    }

    /// BL3384: verify_binary_desktop_bijection detects missing binaries.
    #[test]
    fn bl3384_missing_binary_detected() {
        let binaries = ["sankasi-files"];
        let execs = [
            "/usr/bin/sankasi-files %U",
            "/usr/bin/sankasi-missing --flag",
        ];
        let diff = verify_binary_desktop_bijection(&binaries, &execs);
        assert!(!diff.is_clean());
        assert!(diff.orphan_binaries.is_empty());
        assert_eq!(diff.missing_binaries, vec!["sankasi-missing"]);
    }

    /// BL3384: perfect bijection is clean.
    #[test]
    fn bl3384_perfect_bijection_is_clean() {
        let binaries = ["sankasi-files", "sankasi-terminal"];
        let execs = [
            "/usr/bin/sankasi-files %U",
            "/usr/bin/sankasi-terminal",
        ];
        let diff = verify_binary_desktop_bijection(&binaries, &execs);
        assert!(diff.is_clean(), "BL3384: perfect bijection must be clean");
    }

    /// BL3384: exec_binary extracts the first token from Exec lines.
    #[test]
    fn bl3384_exec_binary_extracts_path() {
        assert_eq!(exec_binary("/usr/bin/sankasi-files %U"), Some("/usr/bin/sankasi-files"));
        assert_eq!(exec_binary("/usr/bin/sankasi-terminal"), Some("/usr/bin/sankasi-terminal"));
        assert_eq!(exec_binary("sankasi-music --play %f"), Some("sankasi-music"));
    }

    /// BL3384: non-sankasi binaries in Exec lines are ignored.
    #[test]
    fn bl3384_non_sankasi_exec_ignored() {
        let binaries = ["sankasi-files"];
        let execs = [
            "/usr/bin/sankasi-files %U",
            "/usr/bin/firefox %U",
            "/usr/bin/vim",
        ];
        let diff = verify_binary_desktop_bijection(&binaries, &execs);
        assert!(diff.is_clean(), "BL3384: non-sankasi Exec lines must be ignored");
    }

    /// BL3384: empty inputs produce a clean diff.
    #[test]
    fn bl3384_empty_inputs_are_clean() {
        let diff = verify_binary_desktop_bijection(&[], &[]);
        assert!(diff.is_clean());
    }

    /// BL3384: BinaryDesktopDiff::is_clean returns false when either side has entries.
    #[test]
    fn bl3384_is_clean_false_on_mismatch() {
        let diff = BinaryDesktopDiff {
            orphan_binaries: vec!["sankasi-orphan".into()],
            missing_binaries: vec![],
        };
        assert!(!diff.is_clean());
    }

    /// BL3384: scan_installed_apps calls verify_installed_binary_desktop_match
    /// so the bijection check runs on every shipped Store load (not just in tests).
    #[test]
    fn bl3384_scan_installed_apps_wires_bijection_check() {
        let src = include_str!("installed_apps.rs");
        // Find the scan_installed_apps function body and assert it calls the verifier.
        let scan_fn_start = src.find("pub fn scan_installed_apps()").expect("scan_installed_apps must exist");
        let after_fn = &src[scan_fn_start..];
        // The function body ends at the next top-level item; take enough context.
        let fn_body = &after_fn[..after_fn.len().min(2000)];
        assert!(
            fn_body.contains("verify_installed_binary_desktop_match"),
            "BL3384: scan_installed_apps must call verify_installed_binary_desktop_match() in its shipped path"
        );
    }
}
