//! AS1: AppStream metadata in the form Debian ships it: DEP-11 YAML (`/var/lib/swcatalog/yaml/*.yml.gz`, what `apt update`
//! fetches and `appstreamcli` reads). The Store used to read only XML catalogues, which Debian leaves nearly empty, so the
//! real archive's applications never reached the Browse tab.
//!
//! The file is a stream of YAML documents: a header (`File: DEP-11`, `Origin: debian-trixie-main`, ...) then one document per
//! component. This is a line parser for the subset DEP-11 uses (block maps two spaces deep, `- ` lists, folded `>-` text), not
//! a YAML library; it reads the `C` (untranslated) text and keeps only `Type: desktop-application` components.
use super::appstream::{AppInfo, CategoriesWrapper, IconEntry, Screenshot, ScreenshotsWrapper, UrlEntry};
use std::io::BufRead;

#[derive(Default)]
struct Doc {
    typ: String,
    id: String,
    package: String,
    licence: String,
    name: String,
    summary: String,
    desc: Vec<String>,
    desc_capture: bool,
    categories: Vec<String>,
    icon_cached: Vec<(String, u32)>,
    icon_stock: String,
    shots: Vec<(String, String)>, // (caption, url)
    version: String,
    releases: Vec<super::appstream::Release>,
    release_desc: bool,
    release_timestamp: bool,
    homepage: String,
    /// BL2219: the other URLs (bugtracker, help) as (type, url).
    other_urls: Vec<(String, String)>,
    /// BL2218: `ContentRating:` attributes as (id, level).
    rating: Vec<(String, String)>,
    top: String,
    sub: String,
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        return v[1..v.len() - 1].replace("\\\"", "\"");
    }
    v.to_string()
}

fn split_key(t: &str) -> Option<(&str, &str)> {
    let (k, v) = t.split_once(':')?;
    if k.is_empty() || k.contains(' ') && !k.starts_with("- ") {
        return None;
    }
    Some((k, v.trim()))
}

/// Plain text of the HTML a description holds: paragraphs separated by a blank line, list items as "• ".
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag.trim_start_matches('/').to_lowercase();
                let closing = tag.starts_with('/');
                match t.as_str() {
                    "p" if closing => out.push('\u{1}'),
                    "p" => out.push('\u{1}'),
                    "li" if !closing => out.push('\u{2}'),
                    "li" => out.push('\u{3}'),
                    "ul" | "ol" => out.push('\u{1}'),
                    _ => {}
                }
            }
            _ if in_tag => tag.push(c),
            _ => out.push(c),
        }
    }
    // fold the source's line breaks and runs of spaces inside a paragraph; the markers keep paragraph and bullet breaks
    let mut res = String::new();
    let mut cur = String::new();
    let mut kind = '\u{1}';
    let mut parts: Vec<(char, String)> = Vec::new();
    for c in out.chars() {
        if matches!(c, '\u{1}' | '\u{2}' | '\u{3}') {
            parts.push((kind, std::mem::take(&mut cur)));
            kind = c;
        } else {
            cur.push(c);
        }
    }
    parts.push((kind, cur));
    for (k, text) in parts {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        if !res.is_empty() {
            res.push_str(if k == '\u{2}' { "\n" } else { "\n\n" });
        }
        if k == '\u{2}' {
            res.push('\u{2022}');
            res.push(' ');
        }
        res.push_str(&text);
    }
    res.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'")
}

impl Doc {
    fn line(&mut self, raw: &str) {
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let t = raw.trim();
        if t.is_empty() {
            if self.top == "Description" && self.desc_capture {
                self.desc.push(String::new());
            }
            return;
        }
        if indent == 0 && !t.starts_with("- ") && t != "-" {
            if let Some((k, v)) = split_key(t) {
                self.top = k.to_string();
                self.sub.clear();
                self.desc_capture = false;
                match k {
                    "Type" => self.typ = unquote(v),
                    "ID" => self.id = unquote(v),
                    "Package" => self.package = unquote(v),
                    "ProjectLicense" => self.licence = unquote(v),
                    _ => {}
                }
            }
            return;
        }
        match self.top.as_str() {
            "Name" | "Summary" => {
                if indent == 2 && t.starts_with("C:") {
                    let v = unquote(&t[2..]);
                    if self.top == "Name" {
                        self.name = v;
                    } else {
                        self.summary = v;
                    }
                }
            }
            "Description" => {
                if indent == 2 {
                    if let Some(rest) = t.strip_prefix("C:") {
                        let rest = rest.trim();
                        if rest.is_empty() || rest.starts_with('>') || rest.starts_with('|') {
                            self.desc_capture = true;
                        } else {
                            self.desc.push(unquote(rest));
                            self.desc_capture = false;
                        }
                    } else {
                        self.desc_capture = false;
                    }
                } else if indent >= 4 && self.desc_capture {
                    self.desc.push(t.to_string());
                }
            }
            "Categories" => {
                if let Some(c) = t.strip_prefix("- ") {
                    self.categories.push(unquote(c));
                }
            }
            "Url" => {
                if indent == 2 {
                    if let Some(v) = t.strip_prefix("homepage:") {
                        self.homepage = unquote(v);
                    } else if let Some((k, v)) = split_key(t) {
                        if matches!(k, "bugtracker" | "help") {
                            self.other_urls.push((k.to_string(), unquote(v)));
                        }
                    }
                }
            }
            "ContentRating" => {
                // `oars-1.1:` at indent 2, its attributes (`violence-cartoon: mild`) at indent 4
                if indent >= 4 {
                    if let Some((k, v)) = split_key(t) {
                        self.rating.push((k.to_string(), unquote(v)));
                    }
                }
            }
            "Icon" => {
                if indent == 2 && !t.starts_with("- ") {
                    if let Some((k, v)) = split_key(t) {
                        self.sub = k.to_string();
                        if k == "stock" {
                            self.icon_stock = unquote(v);
                        }
                    }
                } else if self.sub == "cached" {
                    if let Some(n) = t.strip_prefix("- name:") {
                        self.icon_cached.push((unquote(n), 0));
                    } else if let Some(w) = t.strip_prefix("width:") {
                        if let Some(last) = self.icon_cached.last_mut() {
                            last.1 = w.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
            "Screenshots" => {
                if t.starts_with("- ") {
                    self.shots.push((String::new(), String::new()));
                    self.sub.clear();
                    if let Some((k, _)) = split_key(&t[2..]) {
                        self.sub = k.to_string();
                    }
                } else if indent == 2 {
                    if let Some((k, _)) = split_key(t) {
                        self.sub = k.to_string();
                    }
                } else if indent == 4 {
                    if let Some(last) = self.shots.last_mut() {
                        if self.sub == "source-image" {
                            if let Some(u) = t.strip_prefix("url:") {
                                last.1 = unquote(u);
                            }
                        } else if self.sub == "caption" {
                            if let Some(c) = t.strip_prefix("C:") {
                                last.0 = unquote(c);
                            }
                        }
                    }
                }
            }
            "Releases" => {
                let text = if let Some(first) = t.strip_prefix("- ").filter(|_| indent == 0) {
                    self.releases.push(Default::default());
                    self.release_desc = false;
                    self.release_timestamp = false;
                    first
                } else {
                    t
                };
                if let Some(last) = self.releases.last_mut() {
                    if indent <= 2 {
                        self.release_desc = false;
                        if let Some((key, value)) = split_key(text) {
                            let value = unquote(value);
                            match key {
                                "version" => {
                                    last.version = value.clone();
                                    if self.version.is_empty() {
                                        self.version = value;
                                    }
                                }
                                "date" if !self.release_timestamp => last.date = value,
                                "unix-timestamp" => {
                                    last.date = super::appstream::release_date(&last.date, &value);
                                    self.release_timestamp = value
                                        .parse::<i64>()
                                        .ok()
                                        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                                        .is_some();
                                }
                                "type" => last.release_type = value,
                                _ => {}
                            }
                        }
                    } else if indent == 4 {
                        self.release_desc = false;
                        if let Some(value) = text.strip_prefix("C:") {
                            let value = value.trim();
                            self.release_desc = true;
                            if !value.is_empty() && !value.starts_with(['>', '|']) {
                                last.description.push_str(&unquote(value));
                            }
                        }
                    } else if indent >= 6 && self.release_desc {
                        if !last.description.is_empty() {
                            last.description.push(' ');
                        }
                        last.description.push_str(text);
                    }
                }
            }
            _ => {}
        }
    }

    fn finish(self, origin: &str, media_base: &str) -> Option<AppInfo> {
        if self.typ != "desktop-application" || self.package.is_empty() || self.name.is_empty() {
            return None;
        }
        // the 64 px cached icon (Debian ships 48, 64 and 128), by its theme name without the extension
        let cached = self
            .icon_cached
            .iter()
            .find(|(_, w)| *w == 64)
            .or_else(|| self.icon_cached.first())
            .map(|(n, _)| n.trim_end_matches(".png").trim_end_matches(".svg").to_string());
        let icon_name = cached.or(if self.icon_stock.is_empty() { None } else { Some(self.icon_stock.clone()) });
        let desc = html_to_text(&self.desc.join("\n"));
        let mut app = AppInfo {
            id: self.id,
            name: self.name,
            summary: self.summary,
            description: desc,
            package_name: self.package,
            categories: CategoriesWrapper { items: self.categories },
            icon: icon_name.map(|name| IconEntry { name, url: None }),
            screenshots: ScreenshotsWrapper {
                items: self.shots.into_iter().filter(|s| !s.1.is_empty()).map(|(caption, url)| Screenshot { url: absolute_media_url(media_base, &url), caption }).collect(),
            },
            installed_size: 0,
            version: self.version,
            origin: origin.to_string(),
            licence: self.licence,
            urls: std::iter::once(("homepage".to_string(), self.homepage.clone())).chain(self.other_urls.into_iter()).map(|(url_type, text)| UrlEntry { url_type, text }).collect(),
            content_rating: super::rating::ContentRating { attributes: self.rating.into_iter().map(|(id, level)| super::rating::ContentAttribute { id, level }).collect() },
            rating: 0.0,
            homepage: self.homepage,
            source: super::AppSource::Deb,
            permissions: vec![],
            custom_values: super::appstream::CustomValuesWrapper { items: vec![] },
            releases: super::appstream::ReleasesWrapper { items: self.releases.into_iter().filter(|r|!r.version.is_empty()).map(|mut r| {r.description=html_to_text(&r.description);r}).collect() },
            sources: vec![],
        };
        app.urls.retain(|u| !u.text.is_empty());
        Some(app)
    }
}

/// A DEP-11 media URL as something that can be fetched: `source-image` and thumbnail URLs are relative to the header's
/// `MediaBaseUrl` (`org/kde/kalk/<hash>/screenshots/image-1_orig.png` under `https://appstream.debian.org/media/trixie`); the Store
/// fetched them as they stood, which is no URL at all, so no screenshot ever loaded (the test machine 26 Nov).
pub fn absolute_media_url(base: &str, url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") || base.is_empty() {
        return url.to_string();
    }
    format!("{}/{}", base.trim_end_matches('/'), url.trim_start_matches('/'))
}

/// The desktop applications of one DEP-11 file, in file order. `default_origin` is used when the header names none.
pub fn parse_dep11<R: BufRead>(reader: R, default_origin: &str) -> Vec<AppInfo> {
    let mut apps = Vec::new();
    let mut origin = default_origin.to_string();
    let mut media_base = String::new();
    let mut doc = Doc::default();
    // 0: before the first ---, 1: the header document, 2: components
    let mut phase = 0;
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line == "---" {
            if phase == 2 {
                if let Some(a) = std::mem::take(&mut doc).finish(&origin, &media_base) {
                    apps.push(a);
                }
            }
            phase = (phase + 1).min(2);
            doc = Doc::default();
            continue;
        }
        match phase {
            1 => {
                if let Some(o) = line.strip_prefix("Origin:") {
                    origin = unquote(o);
                }
                if let Some(m) = line.strip_prefix("MediaBaseUrl:") {
                    media_base = unquote(m);
                }
            }
            2 => doc.line(&line),
            _ => {}
        }
    }
    if phase == 2 {
        if let Some(a) = doc.finish(&origin, &media_base) {
            apps.push(a);
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "---
File: DEP-11
Version: '1.0'
Origin: debian-trixie-main
MediaBaseUrl: https://appstream.debian.org/media/trixie
---
Type: desktop-application
ID: org.gnome.gitg
Package: gitg
ProjectLicense: GPL-2.0+
Name:
  de: gitg-de
  C: gitg
Summary:
  C: Graphical user interface for git
Description:
  de: >-
    <p>Deutsch</p>
  C: >-
    <p>
          gitg is a graphical user interface for git. It aims at being a small,
          fast tool.
        </p>
    <p>Goals:</p>

    <ul>
      <li>Browse local git repositories</li>
      <li>Clone repositories</li>
    </ul>
Categories:
- Development
- RevisionControl
Url:
  homepage: https://wiki.gnome.org/Apps/Gitg
  bugtracker: https://example.org/bugs
Icon:
  cached:
  - name: gitg_org.gnome.gitg.png
    width: 48
    height: 48
  - name: gitg_org.gnome.gitg.png
    width: 64
    height: 64
  remote:
  - url: org/x.png
    width: 128
  stock: org.gnome.gitg
Screenshots:
- default: true
  caption:
    de: Fenster
    C: Main window
  source-image:
    url: https://screenshots.debian.net/a.png
    width: 1248
    height: 600
- source-image:
    url: https://screenshots.debian.net/b.png
Releases:
- version: '44'
  type: stable
  description:
    C: >-
      <p>Bug fixes</p>
---
Type: addon
ID: org.example.addon
Package: addon-pkg
Name:
  C: Addon
---
Type: desktop-application
ID: homebank.desktop
Package: homebank
Name:
  C: HomeBank
Summary:
  C: Free, easy, personal accounting
Categories:
- Office
- Finance
Icon:
  stock: homebank
Releases:
- version: 5.8.1
";

    #[test]
    fn dep11_parses_desktop_applications_and_skips_other_types() {
        let apps = parse_dep11(std::io::Cursor::new(SAMPLE), "x");
        assert_eq!(apps.iter().map(|a| a.package_name.as_str()).collect::<Vec<_>>(), vec!["gitg", "homebank"]);
        let g = &apps[0];
        assert_eq!((g.id.as_str(), g.name.as_str(), g.summary.as_str()), ("org.gnome.gitg", "gitg", "Graphical user interface for git"));
        assert_eq!(g.origin, "debian-trixie-main");
        assert_eq!(g.version, "44", "the first release, unquoted");
        assert_eq!(g.licence, "GPL-2.0+");
        assert_eq!(g.homepage, "https://wiki.gnome.org/Apps/Gitg");
        assert_eq!(g.categories.items, vec!["Development", "RevisionControl"]);
        assert_eq!(g.icon.as_ref().unwrap().name, "gitg_org.gnome.gitg", "the 64 px cached icon, without extension");
        assert_eq!(g.screenshots.items.len(), 2);
        assert_eq!(g.screenshots.items[0].url, "https://screenshots.debian.net/a.png");
        assert_eq!(g.screenshots.items[0].caption, "Main window");
        assert_eq!(g.screenshots.items[1].caption, "");
        let h = &apps[1];
        assert_eq!((h.name.as_str(), h.version.as_str()), ("HomeBank", "5.8.1"));
        assert_eq!(h.icon.as_ref().unwrap().name, "homebank", "stock icon when nothing is cached");
    }

    #[test]
    fn dep11_description_is_plain_text_with_paragraphs_and_bullets() {
        let apps = parse_dep11(std::io::Cursor::new(SAMPLE), "x");
        let d = &apps[0].description;
        assert!(!d.contains('<') && !d.contains("Deutsch"), "{d:?}");
        assert!(d.starts_with("gitg is a graphical user interface for git. It aims at being a small, fast tool."), "{d:?}");
        assert!(d.contains("\n\nGoals:"), "{d:?}");
        assert!(d.contains("\n\u{2022} Browse local git repositories\n\u{2022} Clone repositories"), "{d:?}");
    }

    /// AS1 against the real archive metadata when this machine has it: every `Type: desktop-application` document of the
    /// file is an app (the parser may drop only ones without a package or a name), with real names and icons.
    #[test]
    fn real_debian_dep11_file_parses_to_its_desktop_applications() {
        use std::io::Read;
        let path = "/var/lib/swcatalog/yaml/deb.debian.org_debian_dists_trixie_main_dep11_Components-amd64.yml.gz";
        let Ok(f) = std::fs::File::open(path) else { return };
        let mut text = String::new();
        flate2::read::GzDecoder::new(f).read_to_string(&mut text).unwrap();
        let declared = text.lines().filter(|l| *l == "Type: desktop-application").count();
        let apps = parse_dep11(std::io::Cursor::new(text.as_bytes()), "x");
        assert!(declared > 500, "declared {declared}");
        assert!(apps.len() * 100 >= declared * 98, "parsed {} of {declared}", apps.len());
        assert!(apps.iter().all(|a| !a.name.is_empty() && !a.package_name.is_empty()));
        assert!(apps.iter().filter(|a| a.icon.is_some()).count() * 100 >= apps.len() * 80, "most apps carry an icon");
        assert!(apps.iter().filter(|a| !a.summary.is_empty()).count() * 100 >= apps.len() * 95);
        assert!(apps.iter().any(|a| a.package_name == "gimp"), "gimp is in Debian main");
        assert!(apps.iter().all(|a| a.origin == "debian-trixie-main"));
    }

    /// the test machine 26 Nov: screenshot URLs in DEP-11 are relative to the header's MediaBaseUrl; they come out absolute.
    #[test]
    fn relative_screenshot_urls_are_joined_to_the_media_base() {
        let yaml = "---
File: DEP-11
Origin: debian-trixie-main
MediaBaseUrl: https://appstream.debian.org/media/trixie
---
Type: desktop-application
ID: org.kde.kalk
Package: kalk
Name:
  C: Calculator
Screenshots:
- default: true
  caption:
    C: Calculator Page
  thumbnails:
  - url: org/kde/kalk/abc/screenshots/image-1_224x315@1.png
    width: 224
  source-image:
    url: org/kde/kalk/abc/screenshots/image-1_orig.png
    width: 432
- caption:
    C: Absolute
  source-image:
    url: https://screenshots.debian.net/x.png
";
        let apps = parse_dep11(std::io::Cursor::new(yaml), "x");
        assert_eq!(apps.len(), 1);
        let shots = &apps[0].screenshots.items;
        assert_eq!(shots[0].url, "https://appstream.debian.org/media/trixie/org/kde/kalk/abc/screenshots/image-1_orig.png");
        assert_eq!(shots[1].url, "https://screenshots.debian.net/x.png", "an absolute URL is left alone");
        assert_eq!(absolute_media_url("", "a/b.png"), "a/b.png");
    }
}
