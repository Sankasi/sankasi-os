//! Flathub catalog loader: fetches app metadata from the Flathub AppStream repository.
//!
//! Downloads and parses `https://dl.flathub.org/repo/appstream/x86_64/appstream.xml.gz`
//! (or a cached copy) and converts each `<component>` into an `AppInfo` with
//! `source: AppSource::Flatpak`. Failed refreshes retain the last validated
//! catalog, including its timestamp; an absent cache yields an empty catalog.

use crate::store_core::appstream::AppInfo;
use crate::store_core::AppSource;

/// URL for the Flathub AppStream metadata (x86_64).
pub(super) const FLATHUB_APPSTREAM_URL: &str =
    "https://dl.flathub.org/repo/appstream/x86_64/appstream.xml.gz";

/// Local cache path for the downloaded AppStream XML.
pub(super) fn cache_path() -> std::path::PathBuf {
    let dir = dirs_or_fallback();
    dir.join("flathub-appstream.xml.gz")
}

fn dirs_or_fallback() -> std::path::PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".cache").join("sankasi-store")
    } else {
        std::path::PathBuf::from("/tmp/sankasi-store-cache")
    }
}

/// Load Flatpak apps from Flathub AppStream metadata.
///
/// Returns an empty vec if the download fails and no cache exists (CI, offline).
/// The caller merges these with deb apps into the unified catalog.
pub fn load_flathub_catalog() -> Vec<AppInfo> {
    super::catalog_cache::CatalogCache::system().refresh().apps
}

/// BL4378: the cache file of a downloaded vendor icon, in the AppStream icon-cache layout the
/// icon loader already scans (`<cache>/<origin>/<size>x<size>/<name>.png`, origin `flathub`):
/// only 64 and 128 px are fetched, the sizes the Store's cards and detail pages draw.
pub fn vendor_icon_cache_path(cache: &std::path::Path, icon_name: &str, size: u32) -> std::path::PathBuf {
    let safe: String = icon_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    cache.join("flathub").join(format!("{size}x{size}")).join(format!("{safe}.png"))
}

/// BL4378: download a vendor icon URL and store it as a PNG under `cache`. Returns whether a
/// (new) file is there afterwards. Never fatal: a missing network must not break the Store.
pub fn fetch_vendor_icon(url: &str, dest: &std::path::Path) -> bool {
    if dest.is_file() {
        return true;
    }
    let response = match ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(2))
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .get(url)
        .call()
    {
        Ok(r) => r,
        Err(error) => {
            log::info!("vendor icon fetch skipped: {error}");
            return false;
        }
    };
    let mut bytes = Vec::new();
        // Cap the download: read at most 4 MiB, then check the PNG magic (a bigger payload is not an icon).
    let mut reader = response.into_reader();
    let mut buf = [0u8; 65536];
    loop {
        match std::io::Read::read(&mut reader, &mut buf) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&buf[..n]);
                if bytes.len() > 4 << 20 {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    if !is_png(&bytes) {
        return false;
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Atomic publish: a concurrent frame must never read a partial file.
    let tmp = dest.with_extension("part");
    if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, dest).is_ok() {
        true
    } else {
        let _ = std::fs::remove_file(&tmp);
        false
    }
}

fn is_png(b: &[u8]) -> bool {
    b.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
}

/// BL4378: the apps of the last validated catalog (cache or empty), without a network round trip.
pub fn cached_catalog_apps() -> Vec<AppInfo> {
    super::catalog_cache::CatalogCache::system().cached().apps
}

/// BL4378: fetch vendor icons for apps whose AppStream icon carries a remote URL, into `cache` at 64
/// and 128 px, up to `budget` downloads per call (the cache warms over sessions; one cold start must
/// not sit on the network for a 4000-app catalog). Returns the number of files fetched.
pub fn prefetch_vendor_icons(cache: &std::path::Path, apps: &[AppInfo], budget: usize) -> usize {
    if std::env::var_os("SANKASI_STORE_NO_ICON_UNPACK").is_some() {
        return 0;
    }
    let mut fetched = 0;
    for app in apps {
        if fetched >= budget {
            break;
        }
        let Some(icon) = app.icon.as_ref() else { continue };
        let Some(url) = icon.url.as_deref() else { continue };
        for size in [64u32, 128] {
            let dest = vendor_icon_cache_path(cache, &icon.name, size);
            if !dest.is_file() && fetch_vendor_icon(url, &dest) {
                fetched += 1;
            }
        }
    }
    if fetched > 0 {
        crate::icon_loader::bump_icon_generation();
    }
    fetched
}

/// Parse a gzipped AppStream XML file into Flatpak AppInfo entries.
/// BL4845: superseded by the checked/downloaded paths; kept for tests.
#[allow(dead_code)]
fn parse_flathub_xml_gz(path: &std::path::Path) -> Vec<AppInfo> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            log::warn!("failed to open Flathub cache {:?}: {}", path, e);
            return sample_flatpak_apps();
        }
    };
    let mut decoder = GzDecoder::new(file);
    let mut xml = String::new();
    if decoder.read_to_string(&mut xml).is_err() {
        log::warn!("failed to decompress Flathub cache");
        return sample_flatpak_apps();
    }
    parse_flathub_xml(&xml)
}

/// Parse raw gzipped bytes (just downloaded) into Flatpak AppInfo entries.
/// BL4845: only the in-file tests exercise it now.
#[allow(dead_code)]
fn parse_flathub_bytes(bytes: &[u8]) -> Vec<AppInfo> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let mut decoder = GzDecoder::new(bytes);
    let mut xml = String::new();
    if decoder.read_to_string(&mut xml).is_err() {
        log::warn!("failed to decompress downloaded Flathub data");
        return sample_flatpak_apps();
    }
    parse_flathub_xml(&xml)
}

/// Parse AppStream XML string into Flatpak AppInfo entries.
///
/// Reuses the same serde deserialization as deb AppStream but tags every
/// entry with `source: AppSource::Flatpak` and sets origin to "flathub".
/// BL4845: callers use parse_flathub_xml_checked; kept for tests.
#[allow(dead_code)]
fn parse_flathub_xml(xml: &str) -> Vec<AppInfo> {
    parse_flathub_xml_checked(xml).unwrap_or_else(|error| {
        log::warn!("failed to parse Flathub AppStream XML: {}", error);
        sample_flatpak_apps()
    })
}

pub(super) fn parse_flathub_xml_checked(xml: &str) -> Result<Vec<AppInfo>, String> {
    use crate::store_core::appstream::{IconEntry, Screenshot, UrlEntry};
    use quick_xml::events::{BytesStart, Event};
    use quick_xml::Reader;

    // Real Flathub AppStream repeats <summary>, <description> and <name> once per language
    // (xml:lang="de" ...) and carries many <icon> elements per component, which serde
    // rejects as "duplicate field `summary`". So this is a streaming reader that skips
    // translated elements and keeps the first useful value for each field.
    fn attr(e: &BytesStart, key: &str) -> Option<String> {
        e.attributes()
            .flatten()
            .find(|a| a.key.as_ref() == key.as_bytes())
            .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
    }

    #[derive(Default)]
    struct St {
        cur: Option<AppInfo>,
        cur_is_app: bool,
        desc: Vec<String>,
        icon_type: String,
        image_type: String,
        url_type: String,
        shot_has_image: bool,
    }

    fn open(e: &BytesStart, parent: Option<&str>, st: &mut St) {
        let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
        match name.as_str() {
            "component" => {
                st.cur = Some(AppInfo::default());
                st.cur_is_app = matches!(attr(e, "type").as_deref(), None | Some("desktop-application") | Some("desktop"));
                st.desc.clear();
            }
            "release" => {
                if let (Some(c), Some("releases")) = (st.cur.as_mut(), parent) {
                    if c.version.is_empty() {
                        if let Some(v) = attr(e, "version") {
                            c.version = v;
                        }
                    }
                }
            }
            "icon" => st.icon_type = attr(e, "type").unwrap_or_default(),
            "image" => st.image_type = attr(e, "type").unwrap_or_default(),
            "url" => st.url_type = attr(e, "type").unwrap_or_default(),
            "screenshot" => st.shot_has_image = false,
            _ => {}
        }
    }

    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<(String, bool)> = Vec::new(); // (element name, inside a translated element)
    let mut apps: Vec<AppInfo> = Vec::new();
    let mut st = St::default();
    let mut saw_root = false;

    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let localized = attr(&e, "xml:lang").is_some() || stack.last().map_or(false, |s| s.1);
                saw_root |= name == "components";
                open(&e, stack.last().map(|s| s.0.as_str()), &mut st);
                stack.push((name, localized));
            }
            Event::Empty(e) => {
                saw_root |= e.name().as_ref() == b"components";
                open(&e, stack.last().map(|s| s.0.as_str()), &mut st);
            }
            Event::End(_) => {
                let Some((name, _)) = stack.pop() else {
                    return Err("unbalanced closing tag".into());
                };
                if name == "component" {
                    if let Some(mut a) = st.cur.take() {
                        if st.cur_is_app && !a.id.is_empty() {
                            if a.description.is_empty() {
                                a.description = st.desc.join("\n\n");
                            }
                            a.source = AppSource::Flatpak;
                            a.origin = "flathub".into();
                            if a.package_name.is_empty() {
                                a.package_name = a.id.clone();
                            }
                            apps.push(a);
                        }
                    }
                    st.desc.clear();
                }
            }
            Event::Text(t) => {
                if st.cur.is_none() || stack.iter().any(|s| s.1) {
                    continue;
                }
                let text = t.unescape().map_err(|e| e.to_string())?;
                let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if one_line.is_empty() {
                    continue;
                }
                let path: Vec<&str> = stack.iter().map(|s| s.0.as_str()).collect();
                let Some(i) = path.iter().position(|p| *p == "component") else { continue };
                let rel = &path[i + 1..];
                let c = st.cur.as_mut().expect("checked above");
                match rel {
                    ["id"] if c.id.is_empty() => c.id = one_line,
                    ["name"] if c.name.is_empty() => c.name = one_line,
                    ["summary"] if c.summary.is_empty() => c.summary = one_line,
                    ["pkgname"] if c.package_name.is_empty() => c.package_name = one_line,
                    ["version"] if c.version.is_empty() => c.version = one_line,
                    ["project_license"] if c.licence.is_empty() => c.licence = one_line,
                    ["categories", "category"] => c.categories.items.push(one_line),
                    ["description"] | ["description", _] | ["description", _, _] => st.desc.push(one_line),
                    ["icon"] if matches!(st.icon_type.as_str(), "stock" | "cached" | "remote" | "") => {
                        // BL4378: keep reading every <icon>: the first gives the theme/cache name, the first
                        // `remote` one carries the vendor logo's URL to fetch into the user cache.
                        let name = one_line.trim_end_matches(".png").trim_end_matches(".svg").to_string();
                        let url = if st.icon_type == "remote" { Some(one_line.clone()) } else { None };
                        c.icon = Some(match c.icon.take() {
                            Some(prev) => IconEntry { name: prev.name, url: prev.url.or(url) },
                            None => IconEntry { name, url },
                        });
                    }
                    ["url"] => c.urls.push(UrlEntry { url_type: st.url_type.clone(), text: one_line }),
                    ["screenshots", "screenshot", "image"] if !st.shot_has_image && matches!(st.image_type.as_str(), "source" | "") => {
                        st.shot_has_image = true;
                        c.screenshots.items.push(Screenshot { url: one_line, caption: String::new() });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !saw_root {
        return Err("no <components> element".into());
    }
    if !stack.is_empty() {
        return Err("document ended inside an open element".into());
    }
    for a in apps.iter_mut() {
        a.extract_homepage();
    }
    log::info!("parsed {} Flatpak apps from Flathub AppStream", apps.len());
    // Limit to avoid huge catalogs in memory; real store would paginate.
    apps.truncate(4000);
    Ok(apps)
}

/// Built-in sample Flatpak apps for headless rendering and testing.
///
/// These represent popular Flathub apps that may not have deb equivalents,
/// exercising the source toggle and mixed-catalog UI paths.
pub fn sample_flatpak_apps() -> Vec<AppInfo> {
    vec![
        make_flatpak_app("org.gimp.GIMP", "GIMP", "2.10.38", "GNU Image Manipulation Program", &["Graphics"], 284),
        make_flatpak_app("org.videolan.VLC", "VLC", "3.0.21", "Multimedia player and framework", &["Multimedia", "AudioVideo"], 45),
        make_flatpak_app("org.mozilla.firefox", "Firefox", "133.0", "Web browser for the modern web", &["Internet", "WebBrowser"], 98),
        make_flatpak_app("com.visualstudio.code", "VS Code", "1.96", "Source code editor with debugging support", &["Development", "Editor"], 120),
        make_flatpak_app("org.libreoffice.LibreOffice", "LibreOffice", "24.8", "Full-featured office productivity suite", &["Office", "Productivity"], 340),
        make_flatpak_app("org.blender.Blender", "Blender", "4.3", "3D modelling, animation and rendering", &["Graphics", "3D"], 210),
        make_flatpak_app("org.inkscape.Inkscape", "Inkscape", "1.4.1", "Vector graphics editor", &["Graphics", "VectorGraphics"], 88),
        make_flatpak_app("com.spotify.Client", "Spotify", "1.2.26", "Music streaming service", &["Multimedia", "Audio"], 150),
        make_flatpak_app("com.discordapp.Discord", "Discord", "0.0.76", "Voice and text chat platform", &["Internet", "Communication"], 95),
        make_flatpak_app("org.telegram.desktop", "Telegram", "5.7", "Cloud-based messaging app", &["Internet", "Communication"], 65),
    ]
}

fn make_flatpak_app(id: &str, name: &str, version: &str, summary: &str, cats: &[&str], size_mb: u64) -> AppInfo {
    AppInfo {
        id: id.into(),
        name: name.into(),
        summary: summary.into(),
        description: format!("{} is available as a Flatpak from Flathub. {}", name, summary),
        package_name: id.into(),
        categories: crate::store_core::appstream::CategoriesWrapper {
            items: cats.iter().map(|s| s.to_string()).collect(),
        },
        icon: None,
        screenshots: crate::store_core::appstream::ScreenshotsWrapper { items: vec![] },
        installed_size: size_mb * 1_000_000,
        version: version.into(),
        origin: "flathub".into(),
        urls: vec![],
        licence: String::new(),
        homepage: String::new(), content_rating: Default::default(),
        source: AppSource::Flatpak,
        permissions: vec![],
        custom_values: crate::store_core::appstream::CustomValuesWrapper { items: vec![] },
        releases: Default::default(),
        rating: 0.0,
        sources: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_flatpak_apps_have_correct_source() {
        let apps = sample_flatpak_apps();
        assert!(!apps.is_empty());
        for app in &apps {
            assert_eq!(app.source, AppSource::Flatpak, "{} should be Flatpak", app.id);
            assert_eq!(app.origin, "flathub", "{} should have flathub origin", app.id);
            assert!(!app.package_name.is_empty(), "{} should have package_name", app.id);
        }
    }

    #[test]
    fn sample_flatpak_apps_have_unique_ids() {
        let apps = sample_flatpak_apps();
        let mut ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), apps.len(), "sample Flatpak apps should have unique IDs");
    }

    #[test]
    fn sample_flatpak_apps_have_categories() {
        let apps = sample_flatpak_apps();
        for app in &apps {
            assert!(!app.categories.items.is_empty(), "{} should have at least one category", app.id);
        }
    }

    #[test]
    fn parse_flathub_xml_handles_empty() {
        let apps = parse_flathub_xml("");
        // Empty XML falls back to samples.
        assert!(!apps.is_empty());
    }

    #[test]
    fn parse_flathub_xml_tags_source() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<components>
  <component type="desktop-application">
    <id>org.test.Sample</id>
    <name>Sample App</name>
    <summary>A test application</summary>
    <description><p>Test description</p></description>
    <pkgname>org.test.Sample</pkgname>
    <categories><category>Utility</category></categories>
    <version>1.0.0</version>
  </component>
</components>"#;
        let apps = parse_flathub_xml(xml);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].source, AppSource::Flatpak);
        assert_eq!(apps[0].origin, "flathub");
        assert_eq!(apps[0].id, "org.test.Sample");
    }

    #[test]
    fn parse_flathub_xml_sets_package_name_from_id() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<components>
  <component type="desktop-application">
    <id>org.example.NoPkg</id>
    <name>No Pkg App</name>
    <summary>App without pkgname</summary>
    <description>Desc</description>
    <version>2.0</version>
  </component>
</components>"#;
        let apps = parse_flathub_xml(xml);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].package_name, "org.example.NoPkg");
    }

    /// Captured from the live dl.flathub.org appstream.xml.gz on 26 Nov 2026: three components
    /// with per-language <summary>/<description>, many <icon>s and remote screenshots.
    /// The old serde parser failed this with "duplicate field `summary`".
    #[test]
    fn parses_real_flathub_sample_with_translations() {
        let xml = include_str!("../../tests/fixtures/flathub-appstream-sample.xml");
        let apps = parse_flathub_xml_checked(xml).expect("real Flathub sample must parse");
        assert_eq!(apps.len(), 3);
        for a in &apps {
            assert_eq!(a.source, AppSource::Flatpak);
            assert_eq!(a.origin, "flathub");
            assert!(a.id.contains('.'), "id {:?}", a.id);
            assert_eq!(a.package_name, a.id);
            assert!(!a.name.is_empty() && !a.summary.is_empty() && !a.description.is_empty());
            assert!(a.icon.is_some(), "{} has an icon name", a.id);
        }
        let l = apps.iter().find(|a| a.id == "ai.loomfy.Loomfy").expect("Loomfy present");
        assert_eq!(l.summary, "Transcribe meetings locally");
        assert!(l.description.starts_with("Loomfy records and transcribes"));
        assert!(!l.description.contains("Meetings lokal"));
        assert_eq!(l.icon.as_ref().map(|i| i.name.as_str()), Some("ai.loomfy.Loomfy"), "the icon name has no file extension");
        let shots: Vec<_> = apps.iter().flat_map(|a| a.screenshots.items.iter()).collect();
        assert!(!shots.is_empty() && shots.iter().all(|s| s.url.starts_with("https://dl.flathub.org/media/")), "{shots:?}");
    }

    #[test]
    fn bl4378_remote_icon_url_is_captured_from_the_appstream() {
        let xml = include_str!("../../tests/fixtures/flathub-appstream-sample.xml");
        let apps = parse_flathub_xml_checked(xml).expect("sample parses");
        let jan = apps.iter().find(|a| a.id == "ai.jan.Jan").expect("Jan present");
        let icon = jan.icon.as_ref().expect("Jan has an icon");
        assert_eq!(icon.name, "ai.jan.Jan");
        assert_eq!(icon.url.as_deref(), Some("https://dl.flathub.org/media/ai/jan/Jan/8fa7cf9d2f60b7e70970d75ea43d2348/icons/128x128/ai.jan.Jan.png"), "the first remote URL is remembered alongside the cached name");
        // Every sample app with a remote icon has its URL captured.
        for a in &apps {
            assert!(a.icon.as_ref().expect("icon").url.as_deref().map(|u| u.starts_with("https://dl.flathub.org/media/")).unwrap_or(false), "{} has a remote icon URL", a.id);
        }
    }

    #[test]
    fn bl4378_vendor_icon_cache_path_is_safe_and_sized() {
        let base = std::path::PathBuf::from("/tmp/x");
        let p = vendor_icon_cache_path(&base, "ai.jan.Jan", 128);
        assert_eq!(p, base.join("flathub").join("128x128").join("ai.jan.Jan.png"), "the layout the icon loader scans");
        // A hostile name collapses to ONE safe path component inside flathub/<size>x<size>/.
        let evil = vendor_icon_cache_path(&base, "../../etc/passwd", 64);
        assert_eq!(evil.parent().unwrap(), base.join("flathub").join("64x64"), "{evil:?}");
        assert_eq!(evil.file_name().unwrap().to_string_lossy(), ".._.._etc_passwd.png", "{evil:?}");
    }

    #[test]
    fn bl4378_fetch_vendor_icon_stores_a_real_png_and_rejects_other_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let png: Vec<u8> = std::iter::once(0x89u8).chain(b"PNG\r\n\x1a\n".iter().copied()).chain(std::iter::repeat(0u8).take(64)).collect();
        let payload = png.clone();
        let (url, srv) = crate::store_core::catalog_cache::tests::raw_server(vec![Some(payload), Some(b"<html>not an icon</html>".to_vec())]);
        let dest = crate::store_core::flathub::vendor_icon_cache_path(dir.path(), "a.B", 64);
        assert!(fetch_vendor_icon(&url, &dest), "a PNG payload is stored");
        assert_eq!(std::fs::read(&dest).unwrap(), png, "the exact bytes are on disk");
        // A cached file short-circuits (no second request consumed).
        assert!(fetch_vendor_icon(&url, &dest));
        let dest2 = crate::store_core::flathub::vendor_icon_cache_path(dir.path(), "c.D", 64);
        assert!(!fetch_vendor_icon(&url, &dest2), "a non-PNG payload is rejected");
        assert!(!dest2.exists());
        srv.join().unwrap();
    }

    #[test]
    fn truncated_download_is_an_error_not_a_partial_catalog() {
        let xml = "<components><component type=\"desktop-application\"><id>a.B</id><name>x";
        assert!(parse_flathub_xml_checked(xml).is_err());
    }

    #[test]
    fn cache_path_is_under_user_cache() {
        let p = cache_path();
        let s = p.to_string_lossy();
        assert!(s.contains("sankasi-store"), "cache path should be under sankasi-store dir");
        assert!(s.ends_with("flathub-appstream.xml.gz"));
    }
}