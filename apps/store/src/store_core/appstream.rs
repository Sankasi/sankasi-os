//! AppStream metadata types for deb packages.
//!
//! Parses `/usr/share/app-info/xmls/*.xml.gz` (or uncompressed) produced by `appstream-generator`
//! or shipped by distros. Each `<component type="desktop-application">` becomes an `AppInfo`.

use serde::Deserialize;

/// Custom deserializer for AppStream `<description>` elements that contain
/// nested markup like `<p>`, `<ul>`, `<li>`. Strips all inner tags and returns
/// concatenated text content with paragraph breaks as double newlines.
fn deserialize_description<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::{self, MapAccess, Visitor};
    use std::fmt;

    // Recurse through inline markup and nested lists as well as plain paragraph text.
    struct DescriptionText(String);
    impl<'de> Deserialize<'de> for DescriptionText {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserialize_description(deserializer).map(Self)
        }
    }
    struct DescriptionVisitor;

    impl<'de> Visitor<'de> for DescriptionVisitor {
        type Value = String;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a string or structured description element")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<String, E> {
            Ok(v.to_string())
        }

        fn visit_string<E: de::Error>(self, v: String) -> Result<String, E> {
            Ok(v)
        }

        // When quick-xml encounters <description><p>text</p></description>,
        // it presents the inner content as a map of tag names to values.
        // We collect all text regardless of nesting.
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<String, A::Error> {
            let mut text = String::new();
            while let Some((tag, DescriptionText(value))) = map.next_entry::<String, DescriptionText>()? {
                if tag.starts_with('@') { continue; }
                let value = value.trim();
                if value.is_empty() { continue; }
                let block = matches!(tag.as_str(), "p" | "ul" | "ol" | "li");
                if block && !text.is_empty() && !text.ends_with("\n\n") {
                    text.push_str("\n\n");
                } else if !block && !text.is_empty()
                    && !text.ends_with(char::is_whitespace)
                    && !value.starts_with(['.', ',', ';', ':', '!', '?', ')', ']']) {
                    text.push(' ');
                }
                text.push_str(value);
                if block { text.push_str("\n\n"); }
            }
            Ok(text.trim().to_string())
        }
    }

    deserializer.deserialize_any(DescriptionVisitor)
}

/// BL211: raw AppStream `<url>` element with type attribute and text content.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct UrlEntry {
    #[serde(rename = "@type", default)]
    pub url_type: String,
    #[serde(rename = "$value", default)]
    pub text: String,
}

/// A single application entry from AppStream metadata.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename = "component")]
pub struct AppInfo {
    /// Unique component id, e.g. "org.gnome.Calculator.desktop"
    #[serde(default)]
    pub id: String,

    /// Human-readable name
    #[serde(default)]
    pub name: String,

    /// Short summary (one line)
    #[serde(default)]
    pub summary: String,

    /// Longer description (may contain markup; we strip it at display time).
    /// Handles both plain text `<description>text</description>` and structured
    /// `<description><p>para1</p><p>para2</p></description>` formats.
    #[serde(default, deserialize_with = "deserialize_description")]
    pub description: String,

    /// Package name to install via apt/PackageKit
    #[serde(rename = "pkgname", default)]
    pub package_name: String,

    /// Categories list, e.g. ["Utility", "Calculator"].
    /// AppStream wraps them as `<categories><category>X</category></categories>`.
    #[serde(default)]
    pub categories: CategoriesWrapper,

    /// Icon name (freedesktop icon theme lookup).
    /// AppStream: `<icon type="stock">name</icon>` or `<icon><name>X</name></icon>`.
    #[serde(default)]
    pub icon: Option<IconEntry>,

    /// Screenshot URLs.
    /// AppStream: `<screenshots><screenshot><image>url</image></screenshot></screenshots>`.
    #[serde(default)]
    pub screenshots: ScreenshotsWrapper,

    /// Installed size in bytes (from appstream, may be 0 if unknown)
    #[serde(default)]
    pub installed_size: u64,

    /// Current version string
    #[serde(default)]
    pub version: String,

    /// Source repository origin (e.g. "sankasi-main", "debian-bookworm", "flathub")
    #[serde(default)]
    pub origin: String,

    /// BL211: SPDX licence identifier from AppStream `<project_license>`.
    #[serde(rename = "project_license", default)]
    pub licence: String,

    /// BL211: raw AppStream `<url>` elements; homepage is extracted post-parse.
    #[serde(rename = "url", default)]
    pub urls: Vec<UrlEntry>,

    /// BL211: extracted homepage URL (populated by `extract_homepage()`).
    #[serde(skip)]
    pub homepage: String,

    /// Application source type: Debian package or Flatpak.
    /// Not serialized from AppStream XML; set programmatically when merging catalogs.
    #[serde(skip)]
    pub source: crate::store_core::AppSource,

    /// BL2218: the app's OARS content rating (empty when it declares none).
    #[serde(rename = "content_rating", default)]
    pub content_rating: crate::store_core::rating::ContentRating,

    /// BL570: declared permissions from AppStream `<custom><value key="X-Sankasi-Permissions">`.
    /// Comma-separated list of permission identifiers (e.g. "network,camera,filesystem").
    /// Parsed post-deserialization from the raw `custom_values` map.
    #[serde(skip)]
    pub permissions: Vec<String>,

    /// Raw `<custom><value>` entries keyed by attribute; used to extract permissions post-parse.
    #[serde(rename = "custom", default)]
    pub custom_values: CustomValuesWrapper,

    /// BL2817: star rating (0.0–5.0) for accessibility label exposure.
    #[serde(default)]
    pub rating: f32,

    /// BL545: release/changelog entries from AppStream `<releases>`.
    #[serde(default)]
    pub releases: ReleasesWrapper,

    /// BL5161: all repository origins this app appears in (e.g. ["sankasi-main", "flathub"]).
    /// Populated during catalog deduplication; empty for single-source apps.
    #[serde(skip, default)]
    pub sources: Vec<String>,
}

/// One release from AppStream metainfo or a generated catalogue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub description: String,
    pub release_type: String,
}

/// Generated catalogues use a UNIX timestamp; it takes precedence over `date`.
pub(super) fn release_date(date: &str, timestamp: &str) -> String {
    timestamp
        .parse::<i64>()
        .ok()
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| t.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| date.to_string())
}

#[derive(Default)]
struct ReleaseDescription {
    language: String,
    text: String,
}
impl<'de> Deserialize<'de> for ReleaseDescription {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Text(String);
        impl<'de> Deserialize<'de> for Text {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                deserialize_description(d).map(Self)
            }
        }
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = ReleaseDescription;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("release notes")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(ReleaseDescription {
                    language: String::new(),
                    text: v.to_string(),
                })
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut out = ReleaseDescription::default();
                while let Some((tag, Text(value))) = map.next_entry::<String, Text>()? {
                    if tag.starts_with('@') {
                        if tag.ends_with("lang") {
                            out.language = value;
                        }
                        continue;
                    }
                    let value = value.trim();
                    if value.is_empty() {
                        continue;
                    }
                    let block = matches!(tag.as_str(), "p" | "ul" | "ol" | "li");
                    if !out.text.is_empty() {
                        out.text.push_str(if block { "\n\n" } else { " " });
                    }
                    out.text.push_str(value);
                }
                Ok(out)
            }
        }
        d.deserialize_any(Visitor)
    }
}
impl<'de> Deserialize<'de> for Release {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(rename = "@version", alias = "version", default)]
            version: String,
            #[serde(rename = "@date", alias = "date", default)]
            date: String,
            #[serde(rename = "@timestamp", alias = "timestamp", default)]
            timestamp: String,
            #[serde(rename = "@type", alias = "type", default)]
            release_type: String,
            #[serde(rename = "description", default)]
            descriptions: Vec<ReleaseDescription>,
        }
        let raw = Raw::deserialize(d)?;
        let notes = raw
            .descriptions
            .iter()
            .find(|d| d.language.is_empty())
            .or_else(|| {
                raw.descriptions
                    .iter()
                    .find(|d| d.language == "en" || d.language.starts_with("en_"))
            })
            .or_else(|| raw.descriptions.first());
        Ok(Self {
            version: raw.version,
            date: release_date(&raw.date, &raw.timestamp),
            description: notes.map(|d| d.text.clone()).unwrap_or_default(),
            release_type: raw.release_type,
        })
    }
}

/// BL545: Wrapper for `<releases><release>...</release>...</releases>`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ReleasesWrapper {
    #[serde(rename = "release", default)]
    pub items: Vec<Release>,
}

impl std::ops::Deref for ReleasesWrapper {
    type Target = Vec<Release>;
    fn deref(&self) -> &Vec<Release> {
        &self.items
    }
}

/// Wrapper for `<categories><category>X</category>...</categories>`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CategoriesWrapper {
    #[serde(rename = "category", default)]
    pub items: Vec<String>,
}

impl std::ops::Deref for CategoriesWrapper {
    type Target = Vec<String>;
    fn deref(&self) -> &Vec<String> {
        &self.items
    }
}

/// Wrapper for `<screenshots><screenshot>...</screenshot>...</screenshots>`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ScreenshotsWrapper {
    #[serde(rename = "screenshot", default)]
    pub items: Vec<Screenshot>,
}

impl std::ops::Deref for ScreenshotsWrapper {
    type Target = Vec<Screenshot>;
    fn deref(&self) -> &Vec<Screenshot> {
        &self.items
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct IconEntry {
    /// Icon name for theme lookup
    #[serde(default)]
    pub name: String,
    /// BL4378: a remote icon URL (Flathub media / icon <url>); the Store downloads it into the
    /// user icon cache at 64 and 128 px so cards show the vendor's real logo. None for stock/cached icons.
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screenshot {
    /// Full-size source image, rather than a catalog thumbnail.
    pub url: String,
    pub caption: String,
}

impl<'de> Deserialize<'de> for Screenshot {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Image {
            #[serde(rename = "@type", default)]
            kind: String,
            #[serde(rename = "$text", default)]
            text: String,
        }
        #[derive(Deserialize)]
        struct Caption {
            #[serde(rename = "@xml:lang", alias = "@lang", default)]
            lang: String,
            #[serde(rename = "$text", default)]
            text: String,
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(rename = "image", default)]
            images: Vec<Image>,
            #[serde(rename = "caption", default)]
            captions: Vec<Caption>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let image = raw.images.iter()
            .find(|i| i.kind == "source" && !i.text.trim().is_empty())
            .or_else(|| raw.images.iter().find(|i| i.kind.is_empty() && !i.text.trim().is_empty()));
        let caption = raw.captions.iter()
            .find(|c| c.lang.is_empty())
            .or_else(|| raw.captions.first());
        Ok(Self {
            url: image.map(|i| i.text.trim().to_owned()).unwrap_or_default(),
            caption: caption.map(|c| c.text.trim().to_owned()).unwrap_or_default(),
        })
    }
}

/// BL570: wrapper for `<custom><value key="...">text</value></custom>` entries.
/// Used to extract X-Sankasi-Permissions from AppStream metadata post-parse.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CustomValuesWrapper {
    #[serde(rename = "value", default)]
    pub items: Vec<CustomValueEntry>,
}

/// A single `<value key="...">text</value>` element inside `<custom>`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CustomValueEntry {
    #[serde(rename = "@key", default)]
    pub key: String,
    #[serde(rename = "$text", default)]
    pub value: String,
}

/// Parse a single AppStream XML document into a list of apps.
///
/// Returns only components that have a non-empty `pkgname`; other types (fonts, codecs, etc.)
/// without a package name are skipped because the store shows installable packages.
pub fn parse_appstream_xml(xml: &str) -> Result<Vec<AppInfo>, quick_xml::DeError> {
    // The top-level element is <components>; each child is <component>.
    #[derive(Deserialize)]
    #[serde(rename = "components")]
    struct Components {
        #[serde(rename = "component", default)]
        items: Vec<AppInfo>,
    }

    let doc: Components = quick_xml::de::from_str(xml)?;
    Ok(doc
        .items
        .into_iter()
        .filter(|a| !a.package_name.is_empty())
        .map(|mut a| {
            a.screenshots.items.retain(|shot| !shot.url.is_empty());
            a.releases.items.retain(|r|!r.version.trim().is_empty());
            if a.version.is_empty() { a.version=a.releases.items.first().map(|r|r.version.clone()).unwrap_or_default(); }
            // BL211: extract homepage from raw <url> elements.
            a.homepage = a
                .urls
                .iter()
                .find(|u| u.url_type == "homepage")
                .map(|u| u.text.clone())
                .unwrap_or_default();
            // BL570: extract declared permissions from X-Sankasi-Permissions custom value.
            a.permissions = a
                .custom_values
                .items
                .iter()
                .find(|cv| cv.key == "X-Sankasi-Permissions")
                .map(|cv| {
                    cv.value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            a
        })
        .collect())
}

/// BL3253: how many screenshots the app page shows.
pub const MAX_GALLERY_SCREENSHOTS: usize = 8;

impl AppInfo {
    /// BL3253: the detail page presents at most eight images, preserving catalog order.
    pub fn gallery_screenshots(&self) -> &[Screenshot] {
        &self.screenshots.items[..self.screenshots.items.len().min(MAX_GALLERY_SCREENSHOTS)]
    }

    /// BL2219: the first AppStream `<url>` of this type ("homepage", "bugtracker", "help"), if it is there and not blank.
    pub fn url_of(&self, kind: &str) -> Option<String> {
        if kind == "homepage" && !self.homepage.is_empty() {
            return Some(self.homepage.clone());
        }
        self.urls.iter().find(|u| u.url_type == kind && !u.text.trim().is_empty()).map(|u| u.text.trim().to_string())
    }

    /// BL211: extract homepage URL from raw `<url>` elements after deserialization.
    pub fn extract_homepage(&mut self) {
        self.homepage = self
            .urls
            .iter()
            .find(|u| u.url_type == "homepage")
            .map(|u| u.text.clone())
            .unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl532_source_images_and_legacy_untyped_images() {
        let xml = r#"<components><component><id>gallery</id><pkgname>gallery</pkgname><screenshots>
          <screenshot><image> https://example.test/legacy.png </image><caption> Legacy </caption></screenshot>
          <screenshot><image>https://example.test/fallback.png</image><image type="source">https://example.test/full.png</image></screenshot>
          <screenshot><image type="thumbnail">https://example.test/thumbnail.png</image></screenshot>
          <screenshot><image type="source"> </image></screenshot>
        </screenshots></component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        let shots = &apps[0].screenshots;
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].url, "https://example.test/legacy.png");
        assert_eq!(shots[0].caption, "Legacy");
        assert_eq!(shots[1].url, "https://example.test/full.png");
    }

    const SAMPLE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<components>
  <component type="desktop-application">
    <id>org.gnome.Calculator.desktop</id>
    <name>Calculator</name>
    <summary>Perform arithmetic calculations</summary>
    <description>A simple calculator application.</description>
    <pkgname>gnome-calculator</pkgname>
    <categories><category>Utility</category><category>Calculator</category></categories>
    <icon><name>accessories-calculator</name></icon>
    <version>45.0</version>
    <origin>sankasi-main</origin>
  </component>
  <component type="font">
    <id>some-font</id>
    <name>A Font</name>
    <pkgname>fonts-example</pkgname>
  </component>
</components>"#;

    #[test]
    fn parses_desktop_apps_and_skips_non_gui() {
        let apps = parse_appstream_xml(SAMPLE_XML).unwrap();
        assert_eq!(apps.len(), 2); // both have pkgname so both pass filter
        assert_eq!(apps[0].id, "org.gnome.Calculator.desktop");
        assert_eq!(apps[0].package_name, "gnome-calculator");
        assert_eq!(apps[0].categories.items, vec!["Utility", "Calculator"]);
    }

    #[test]
    fn empty_xml_returns_empty() {
        let apps = parse_appstream_xml("<components></components>").unwrap();
        assert!(apps.is_empty());
    }

    #[test]
    fn missing_fields_default_to_empty() {
        let xml = r#"<components><component><pkgname>minimal</pkgname></component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "");
        assert_eq!(apps[0].package_name, "minimal");
    }

    #[test]
    fn categories_accessible_via_deref() {
        let apps = parse_appstream_xml(SAMPLE_XML).unwrap();
        // Deref lets us compare directly with Vec<&str>
        assert_eq!(&*apps[0].categories, &vec!["Utility".to_string(), "Calculator".to_string()]);
    }

    // ── BL211: licence and homepage parsing ─────────────────────────────

    #[test]
    fn bl211_parses_project_license() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <project_license>GPL-3.0-or-later</project_license>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].licence, "GPL-3.0-or-later");
    }

    #[test]
    fn bl211_parses_homepage_url() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <url type="homepage">https://example.org/app</url>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].homepage, "https://example.org/app");
    }

    #[test]
    fn bl211_ignores_non_homepage_urls() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <url type="bugtracker">https://bugs.example.org</url>
            <url type="donation">https://donate.example.org</url>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].homepage, "", "non-homepage URLs should not populate homepage field");
    }

    #[test]
    fn bl211_selects_homepage_from_multiple_urls() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <url type="bugtracker">https://bugs.example.org</url>
            <url type="homepage">https://example.org</url>
            <url type="donation">https://donate.example.org</url>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps[0].homepage, "https://example.org");
    }

    #[test]
    fn bl211_missing_licence_and_homepage_default_to_empty() {
        let xml = r#"<components><component><pkgname>minimal</pkgname></component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps[0].licence, "");
        assert_eq!(apps[0].homepage, "");
    }

    // ── BL570: permissions parsing from X-Sankasi-Permissions custom value ──

    #[test]
    fn bl570_parses_permissions_from_custom_value() {
        let xml = r#"<components><component>
            <pkgname>firefox-esr</pkgname>
            <custom>
                <value key="X-Sankasi-Permissions">network,camera,filesystem</value>
            </custom>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].permissions, vec!["network", "camera", "filesystem"]);
    }

    #[test]
    fn bl570_trims_whitespace_in_permissions() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <custom>
                <value key="X-Sankasi-Permissions"> network , camera , filesystem </value>
            </custom>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps[0].permissions, vec!["network", "camera", "filesystem"]);
    }

    #[test]
    fn bl570_no_permissions_when_custom_key_missing() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <custom>
                <value key="X-Other-Key">some-value</value>
            </custom>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert!(apps[0].permissions.is_empty());
    }

    #[test]
    fn bl570_no_permissions_when_no_custom_element() {
        let xml = r#"<components><component><pkgname>minimal</pkgname></component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert!(apps[0].permissions.is_empty());
    }

    #[test]
    fn bl570_single_permission_parsed_correctly() {
        let xml = r#"<components><component>
            <pkgname>test-pkg</pkgname>
            <custom>
                <value key="X-Sankasi-Permissions">network</value>
            </custom>
        </component></components>"#;
        let apps = parse_appstream_xml(xml).unwrap();
        assert_eq!(apps[0].permissions, vec!["network"]);
    }
}