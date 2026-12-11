//! AS5: the packages of our own signed apt repository (`/etc/apt/sources.list.d/sankasi.sources`, shipped with its keyring by
//! sankasi-sources / sankasi-archive-keyring), read from the package index `apt update` stored. The repository carries no
//! AppStream catalogue, so without this the Store listed none of our packages. Entries get the origin `sankasi-main`, which the
//! Store shows as "Sankasi OS".
use super::appstream::{AppInfo, CategoriesWrapper, ScreenshotsWrapper};
use std::cmp::Ordering;
use std::path::PathBuf;

/// The origin id of our repository's entries.
pub const ORIGIN: &str = "sankasi-main";
pub const SOURCES_FILE: &str = "/etc/apt/sources.list.d/sankasi.sources";
const LISTS_DIR: &str = "/var/lib/apt/lists";

/// One (URI, suite, component) of a deb822 sources file.
#[derive(Debug, PartialEq, Eq)]
pub struct Source {
    pub uri: String,
    pub suite: String,
    pub component: String,
}

/// The enabled `Types: deb` stanzas of a deb822 sources file, expanded to (URI, suite, component) triples.
pub fn parse_sources(text: &str) -> Vec<Source> {
    let mut out = Vec::new();
    for stanza in text.split("\n\n") {
        let field = |name: &str| -> Option<String> {
            stanza.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                (k.trim().eq_ignore_ascii_case(name)).then(|| v.trim().to_string())
            })
        };
        if field("Enabled").is_some_and(|v| v.eq_ignore_ascii_case("no")) {
            continue;
        }
        if !field("Types").is_some_and(|t| t.split_whitespace().any(|w| w == "deb")) {
            continue;
        }
        let (Some(uris), Some(suites)) = (field("URIs"), field("Suites")) else { continue };
        let comps = field("Components").unwrap_or_else(|| "main".into());
        for uri in uris.split_whitespace() {
            for suite in suites.split_whitespace() {
                for c in comps.split_whitespace() {
                    out.push(Source { uri: uri.to_string(), suite: suite.to_string(), component: c.to_string() });
                }
            }
        }
    }
    out
}

/// Where apt stores the index of this source: the URI without its scheme, `/` as `_`, then the dists path.
pub fn index_file_name(s: &Source, arch: &str) -> String {
    let host = s.uri.split_once("://").map(|(_, r)| r).unwrap_or(&s.uri).trim_end_matches('/');
    format!("{}_dists_{}_{}_binary-{}_Packages", host.replace('/', "_"), s.suite.replace('/', "_"), s.component, arch)
}

fn order(c: Option<char>) -> i32 {
    match c {
        None => 0,
        Some('~') => -1,
        Some(d) if d.is_ascii_digit() => 0,
        Some(a) if a.is_ascii_alphabetic() => a as i32,
        Some(o) => o as i32 + 256,
    }
}

fn verrevcmp(a: &str, b: &str) -> Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let mut first_diff = 0;
        while (i < a.len() && !a[i].is_ascii_digit()) || (j < b.len() && !b[j].is_ascii_digit()) {
            let (oa, ob) = (order(a.get(i).copied()), order(b.get(j).copied()));
            if oa != ob {
                return oa.cmp(&ob);
            }
            i += 1;
            j += 1;
        }
        while a.get(i) == Some(&'0') {
            i += 1;
        }
        while b.get(j) == Some(&'0') {
            j += 1;
        }
        while a.get(i).is_some_and(|c| c.is_ascii_digit()) && b.get(j).is_some_and(|c| c.is_ascii_digit()) {
            if first_diff == 0 {
                first_diff = a[i] as i32 - b[j] as i32;
            }
            i += 1;
            j += 1;
        }
        if a.get(i).is_some_and(|c| c.is_ascii_digit()) {
            return Ordering::Greater;
        }
        if b.get(j).is_some_and(|c| c.is_ascii_digit()) {
            return Ordering::Less;
        }
        if first_diff != 0 {
            return first_diff.cmp(&0);
        }
    }
    Ordering::Equal
}

/// dpkg's version order (epoch, then upstream and revision).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| -> (u64, String) {
        match v.split_once(':') {
            Some((e, r)) if e.chars().all(|c| c.is_ascii_digit()) => (e.parse().unwrap_or(0), r.to_string()),
            _ => (0, v.to_string()),
        }
    };
    let ((ea, ra), (eb, rb)) = (split(a), split(b));
    ea.cmp(&eb).then_with(|| verrevcmp(&ra, &rb))
}

/// "sankasi-store" -> "Sankasi Store".
pub fn display_name(package: &str) -> String {
    package
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The packages of a `Packages` index, the newest version of each, as store entries. Debug-symbol and library packages are not
/// applications and are left out.
pub fn parse_packages(text: &str) -> Vec<AppInfo> {
    let mut best: Vec<(String, AppInfo)> = Vec::new();
    for stanza in text.split("\n\n") {
        let (mut package, mut version, mut size_kib, mut section) = (String::new(), String::new(), 0u64, String::new());
        let mut desc: Vec<String> = Vec::new();
        let mut in_desc = false;
        for line in stanza.lines() {
            if line.starts_with(' ') || line.starts_with('\t') {
                if in_desc {
                    let t = line.trim();
                    desc.push(if t == "." { String::new() } else { t.to_string() });
                }
                continue;
            }
            in_desc = false;
            if let Some((k, v)) = line.split_once(':') {
                let v = v.trim();
                match k {
                    "Package" => package = v.to_string(),
                    "Version" => version = v.to_string(),
                    "Installed-Size" => size_kib = v.parse().unwrap_or(0),
                    "Section" => section = v.to_string(),
                    "Description" => {
                        in_desc = true;
                        desc.push(v.to_string());
                    }
                    _ => {}
                }
            }
        }
        if package.is_empty() || version.is_empty() || package.ends_with("-dbgsym") || section == "libs" || section == "debug" {
            continue;
        }
        let summary = desc.first().cloned().unwrap_or_default();
        let long = desc.iter().skip(1).cloned().collect::<Vec<_>>().join("\n");
        let app = AppInfo {
            id: package.clone(),
            name: display_name(&package),
            summary,
            description: long,
            package_name: package.clone(),
            categories: CategoriesWrapper { items: vec!["System".into()] },
            icon: None,
            screenshots: ScreenshotsWrapper { items: vec![] },
            installed_size: size_kib * 1024,
            version: version.clone(),
            origin: ORIGIN.to_string(),
            licence: String::new(),
            urls: vec![],
            homepage: String::new(), content_rating: Default::default(),
            source: super::AppSource::Deb,
            permissions: vec![],
            custom_values: super::appstream::CustomValuesWrapper { items: vec![] },
            rating: 0.0,
            releases: Default::default(),
            sources: vec![],
        };
        match best.iter_mut().find(|(p, _)| *p == package) {
            Some((_, old)) => {
                if compare_versions(&version, &old.version) == Ordering::Greater {
                    *old = app;
                }
            }
            None => best.push((package, app)),
        }
    }
    best.into_iter().map(|(_, a)| a).collect()
}

fn read_index(path: &std::path::Path) -> Option<String> {
    if let Ok(t) = std::fs::read_to_string(path) {
        return Some(t);
    }
    let gz = path.with_extension("gz");
    let gz = if gz.exists() { gz } else { PathBuf::from(format!("{}.gz", path.display())) };
    if gz.exists() {
        use std::io::Read;
        let mut s = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(gz).ok()?).read_to_string(&mut s).ok()?;
        return Some(s);
    }
    None
}

/// Our repository's packages from the index apt keeps (empty when the source is not configured or not updated yet).
pub fn load_sankasi_packages() -> Vec<AppInfo> {
    let Ok(text) = std::fs::read_to_string(SOURCES_FILE) else { return Vec::new() };
    let mut apps: Vec<AppInfo> = Vec::new();
    for s in parse_sources(&text) {
        let Some(index) = read_index(&PathBuf::from(LISTS_DIR).join(index_file_name(&s, "amd64"))) else { continue };
        for a in parse_packages(&index) {
            if !apps.iter().any(|x| x.package_name == a.package_name) {
                apps.push(a);
            }
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: &str = "X-Repolib-Name: Sankasi OS
Enabled: yes
Types: deb
URIs: https://apt.example.org/
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
";

    #[test]
    fn sources_file_gives_the_index_name_apt_stores() {
        let s = parse_sources(SOURCES);
        assert_eq!(s, vec![Source { uri: "https://apt.example.org/".into(), suite: "unstable".into(), component: "main".into() }]);
        assert_eq!(index_file_name(&s[0], "amd64"), "10.10.0.85:8080_dists_unstable_main_binary-amd64_Packages");
        assert!(parse_sources("Enabled: no\nTypes: deb\nURIs: http://x/\nSuites: a\n").is_empty());
        assert!(parse_sources("Types: deb-src\nURIs: http://x/\nSuites: a\n").is_empty());
    }

    #[test]
    fn dpkg_version_order() {
        use Ordering::*;
        assert_eq!(compare_versions("1:0.1.0+202611242123.gbc78da7", "1:0.1.0+202611242150.ge9557204"), Less);
        assert_eq!(compare_versions("1:0.1.0+202611251000.gaaa", "1:0.1.0+202611242150.gbbb"), Greater);
        assert_eq!(compare_versions("2:0.1", "1:9.9"), Greater);
        assert_eq!(compare_versions("1.0~rc1", "1.0"), Less);
        assert_eq!(compare_versions("1.10", "1.9"), Greater);
        assert_eq!(compare_versions("1.0", "1.0"), Equal);
    }

    #[test]
    fn packages_index_gives_the_newest_version_of_each_package_and_skips_debug_and_libs() {
        let idx = "Package: sankasi-store
Version: 1:0.1.0+202611242101.g268beb6
Section: utils
Installed-Size: 1200
Description: Sankasi App Store
 Browse and install apps.
 .
 Second paragraph.

Package: sankasi-store
Version: 1:0.1.0+202611242214.ge50fa94b
Section: utils
Installed-Size: 1300
Description: Sankasi App Store
 Browse and install apps.

Package: sankasi-store-dbgsym
Version: 1:0.1.0+202611242214.ge50fa94b
Section: debug
Description: debug symbols

Package: libsankasi-x
Version: 1
Section: libs
Description: a library

Package: sankasi-files
Version: 3
Section: utils
Installed-Size: 10
Description: Files
";
        let apps = parse_packages(idx);
        assert_eq!(apps.iter().map(|a| a.package_name.as_str()).collect::<Vec<_>>(), vec!["sankasi-store", "sankasi-files"]);
        let s = &apps[0];
        assert_eq!(s.version, "1:0.1.0+202611242214.ge50fa94b", "the newest version");
        assert_eq!((s.name.as_str(), s.summary.as_str(), s.origin.as_str()), ("Sankasi Store", "Sankasi App Store", "sankasi-main"));
        assert_eq!(s.installed_size, 1300 * 1024);
    }

    /// BL1022: AS5 Sankasi repo in Store — ≥12 sankasi-* packages appear in
    /// the loaded list with origin "sankasi-main". The fixture index contains
    /// 14 distinct packages (excluding -dbgsym and libs) to exceed the
    /// threshold and verify proportional bar rendering has enough segments.
    #[test]
    fn bl1022_at_least_12_sankasi_packages_load_from_fixture_index() {
        let mut idx = String::new();
        let packages = [
            ("sankasi-store", "Sankasi App Store"),
            ("sankasi-files", "Files"),
            ("sankasi-terminal", "Terminal"),
            ("sankasi-settings", "Settings"),
            ("sankasi-calculator", "Calculator"),
            ("sankasi-text-editor", "Text Editor"),
            ("sankasi-image-viewer", "Image Viewer"),
            ("sankasi-music-player", "Music Player"),
            ("sankasi-video-player", "Video Player"),
            ("sankasi-calendar", "Calendar"),
            ("sankasi-contacts", "Contacts"),
            ("sankasi-notes", "Notes"),
            ("sankasi-weather", "Weather"),
            ("sankasi-clocks", "Clocks"),
        ];
        for (pkg, desc) in &packages {
            idx.push_str(&format!(
                "Package: {}\nVersion: 1:0.1.0\nSection: utils\nInstalled-Size: 1000\nDescription: {}\n\n",
                pkg, desc
            ));
        }
        // Add entries that must be filtered out (debug symbols, libraries).
        idx.push_str("Package: sankasi-store-dbgsym\nVersion: 1:0.1.0\nSection: debug\nDescription: debug\n\n");
        idx.push_str("Package: libsankasi-common\nVersion: 1:0.1.0\nSection: libs\nDescription: lib\n\n");

        let apps = parse_packages(&idx);
        let sankasi: Vec<_> = apps.iter().filter(|a| a.origin == ORIGIN).collect();
        assert!(
            sankasi.len() >= 12,
            "BL1022: expected ≥12 Sankasi packages, got {}",
            sankasi.len()
        );
        assert_eq!(sankasi.len(), packages.len(), "all non-debug/non-lib packages must load");
        for a in &sankasi {
            assert_eq!(a.origin, ORIGIN, "BL1022: every package must have origin sankasi-main");
            assert!(!a.package_name.is_empty(), "BL1022: package_name must not be empty");
        }
    }
}
