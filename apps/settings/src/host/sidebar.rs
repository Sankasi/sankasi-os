//! BL1580 (live): the sidebar is built at runtime from the pane declarations and the ordering file.
//!
//! The built-in declarations come with the binary; further `*.toml` declaration files may sit in the panes directory
//! (`SANKASI_SETTINGS_PANES_DIR`, default `/usr/share/sankasi/settings/panes.d`). A pane that no ordering section names
//! lands in the catch-all, so declaring a pane is enough for it to appear. An invalid extra file is refused with the
//! field named (logged) and the other panes are unaffected.

use super::declaration::{panel_for, Declaration, DeclError, PaneSet, BUILTIN_PANES_TOML};
use super::ordering::Ordering;
use crate::panels::Panel;
use std::sync::OnceLock;

/// A pane that is declared but has no built-in implementation: it appears in the sidebar from its declaration alone.
#[derive(Debug)]
pub struct Contributed {
    pub id: &'static str,
    pub title: &'static str,
    pub symbol: &'static str,
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// "my-pane" -> "My Pane": the title of a pane that declares none (the six declared fields carry no title).
pub fn title_from_id(id: &str) -> String {
    id.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_of(d: &Declaration) -> String {
    panel_for(&d.id).map(|p| p.label().to_string()).unwrap_or_else(|| title_from_id(&d.id))
}

/// The panel for a declaration: the built-in pane it is bound to, or a contributed pane.
pub fn panel_of(d: &Declaration) -> Panel {
    panel_for(&d.id).unwrap_or_else(|| {
        Panel::Contributed(Box::leak(Box::new(Contributed { id: leak(d.id.clone()), title: leak(title_from_id(&d.id)), symbol: leak(d.symbol.clone()) })))
    })
}

/// The sidebar's panes in display order for `set` laid out by `ordering`.
pub fn build(set: &PaneSet, ordering: &Ordering) -> Vec<Panel> {
    ordering.visible_order(set, &title_of).iter().filter_map(|id| set.get(id)).map(panel_of).collect()
}

/// Built-in declarations plus every valid extra declaration file. Invalid extras come back as errors.
pub fn load_set(extra: &[(String, String)]) -> (PaneSet, Vec<(String, DeclError)>) {
    let mut src = BUILTIN_PANES_TOML.to_string();
    let mut refused = Vec::new();
    for (name, text) in extra {
        let candidate = format!("{src}\n{text}\n");
        match PaneSet::parse(&candidate) {
            Ok(_) => src = candidate,
            Err(e) => refused.push((name.clone(), e)),
        }
    }
    (PaneSet::parse(&src).expect("built-in declarations are valid"), refused)
}

fn panes_dir() -> std::path::PathBuf {
    crate::tenv::var("SANKASI_SETTINGS_PANES_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| "/usr/share/sankasi/settings/panes.d".into())
}

fn read_extra() -> Vec<(String, String)> {
    let mut files: Vec<_> = std::fs::read_dir(panes_dir()).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.retain(|p| p.extension().map(|e| e == "toml").unwrap_or(false));
    files.sort();
    files.into_iter().filter_map(|p| std::fs::read_to_string(&p).ok().map(|t| (p.display().to_string(), t))).collect()
}

/// Whether the pane's content can be loaded: a built-in pane, or a component that put its bundle (a directory `<id>/` or a
/// file `<id>.pane`) in the panes directory. No content, no row (section 10).
pub fn has_content(id: &str, dir: &std::path::Path) -> bool {
    panel_for(id).is_some() || dir.join(id).is_dir() || dir.join(format!("{id}.pane")).exists()
}

/// The panes whose content is present: the set the sidebar and deep links work from.
pub fn installed(set: &PaneSet, dir: &std::path::Path) -> PaneSet {
    set.filtered(|d| has_content(&d.id, dir))
}

/// The installed panes of this session.
pub fn runtime_set() -> &'static PaneSet {
    static SET: OnceLock<PaneSet> = OnceLock::new();
    SET.get_or_init(|| {
        let (set, refused) = load_set(&read_extra());
        for (file, e) in refused {
            log::error!("settings pane declaration refused ({file}): {e}");
        }
        installed(&set, &panes_dir())
    })
}

fn built() -> &'static [Panel] {
    static BUILT: OnceLock<Vec<Panel>> = OnceLock::new();
    BUILT.get_or_init(|| build(runtime_set(), &Ordering::builtin()))
}

/// The sidebar's panes. Behaves as a `&'static [Panel]` (index, `len`, `iter`, `for p in PANELS`).
#[derive(Clone, Copy)]
pub struct PanelList;

impl std::ops::Deref for PanelList {
    type Target = [Panel];
    fn deref(&self) -> &[Panel] {
        built()
    }
}

impl IntoIterator for PanelList {
    type Item = &'static Panel;
    type IntoIter = std::slice::Iter<'static, Panel>;
    fn into_iter(self) -> Self::IntoIter {
        built().iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // BL9900: Trackpad, the macOS-style page beside the combined Mouse & Touchpad row
    // BL9883: Wi-Fi is its own pane, beside Network in the Network section, after it.
    // BL10004: Storage joined the sidebar as its own row (sorted section, between Startup Disk and Transfer & Reset).
    // BL9914: the General hub joined the General section, first.
    const SIDEBAR_ORDER: [&str; 40] = [
        "Wi-Fi", "Bluetooth", "Network", "Battery", "General", "Accessibility", "Appearance", "Desktop & Dock", "Displays", "Spotlight", "Wallpaper",
        "Notifications", "Sound", "Focus", "Screen Time", "Lock Screen", "Privacy & Security", "Biometrics", "Users & Groups",
        "Keyboard", "Mouse & Trackpad", "Printers", "Region & Language", "Date & Time", "About", "Updates", "Default Apps", "Apps", "Startup", "Login Items & Extensions", "Storage", "Nearby Sharing & Continuity", "Autofill & Passwords", "Sharing", "Backups", "Startup Disk", "Transfer & Reset", "Sankasi Assistant", "Fonts", "Media Sharing",
    ];

    fn fixture_dir(with_content: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for id in with_content {
            std::fs::create_dir_all(d.path().join(id)).unwrap();
        }
        d
    }

    const FANCY: &str = "[[pane]]\nid = \"fancy-widgets\"\nroam = [\"preference\"]\nvocabulary = \"vocab/fancy-widgets.toml\"\nsymbol = \"star\"\n";

    #[test]
    fn parity_the_runtime_sidebar_lists_every_built_in_pane_once_with_its_label() {
        let labels: Vec<&str> = crate::state::PANELS.iter().map(|p| p.label()).collect();
        assert_eq!(labels, SIDEBAR_ORDER);
        let mut sorted = labels.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 40, // BL9900: Trackpad; BL9940: Desktop & Dock; BL9891: Spotlight; BL9883: Wi-Fi; BL10004: Storage; BL9914: General; BL9909: Login Items & Extensions
            // BL3526: the Biometrics pane, BL2780: Focus
             "every declared pane appears exactly once");
        let (set, refused) = load_set(&[]);
        assert!(refused.is_empty());
        let built: Vec<&str> = build(&set, &Ordering::builtin()).iter().map(|p| p.label()).collect();
        assert_eq!(built, SIDEBAR_ORDER);
    }

    #[test]
    fn a_declared_pane_with_its_content_bundle_appears_in_the_catch_all_with_no_code_change() {
        let dir = fixture_dir(&["fancy-widgets"]);
        let (set, refused) = load_set(&[("fancy.toml".into(), FANCY.into())]);
        assert!(refused.is_empty());
        let set = installed(&set, dir.path());
        let panels = build(&set, &Ordering::builtin());
        assert_eq!(panels.len(), SIDEBAR_ORDER.len() + 1);
        let last = panels.last().unwrap();
        assert_eq!((last.label(), last.icon_name()), ("Fancy Widgets", "star"));
        let first: Vec<&str> = panels[..SIDEBAR_ORDER.len()].iter().map(|p| p.label()).collect();
        assert_eq!(first, SIDEBAR_ORDER);
        let laid = Ordering::builtin().lay_out(&set, &title_of);
        assert_eq!(laid.last().unwrap().panes, vec!["fancy-widgets".to_string()]);
    }

    #[test]
    fn a_declaration_with_no_content_bundle_has_no_row_and_its_deep_link_names_the_missing_component() {
        let dir = fixture_dir(&[]);
        let (declared, _) = load_set(&[("fancy.toml".into(), FANCY.into())]);
        assert!(declared.get("fancy-widgets").is_some());
        let set = installed(&declared, dir.path());
        let panels = build(&set, &Ordering::builtin());
        assert_eq!(panels.len(), SIDEBAR_ORDER.len(), "no content, no row");
        assert!(!panels.iter().any(|p| p.label() == "Fancy Widgets"));
        let e = crate::host::link::open(&set, "sankasi-settings://fancy-widgets").unwrap_err();
        assert_eq!(e, crate::host::link::LinkError::PaneNotInstalled { pane: "fancy-widgets".into(), component: "fancy-widgets".into() });
        assert!(e.to_string().contains("component `fancy-widgets` is missing"));
    }

    #[test]
    fn the_dead_page_wording_no_longer_exists_in_the_settings_source() {
        fn walk(dir: &std::path::Path, needle: &str, hits: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, needle, hits);
                } else if p.extension().map(|x| x == "rs").unwrap_or(false) && !p.ends_with("host/sidebar.rs") {
                    if std::fs::read_to_string(&p).unwrap_or_default().contains(needle) {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
        let needle = ["has not supplied", " its content"].concat();
        let mut hits = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &needle, &mut hits);
        assert!(hits.is_empty(), "dead-page wording still present: {hits:?}");
    }

    #[test]
    fn a_contributed_pane_body_is_a_scoped_loading_state_under_its_declared_header() {
        let dir = fixture_dir(&["fancy-widgets"]);
        let (declared, _) = load_set(&[("fancy.toml".into(), FANCY.into())]);
        let panels = build(&installed(&declared, dir.path()), &Ordering::builtin());
        let fancy = *panels.last().unwrap();
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = sankasi_toolkit::render::Renderer::new(700, 300);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        let blank = buf.pixels().to_vec();
        fancy.draw(&mut buf, &theme, &mut font, 20, 10, 600);
        assert_ne!(buf.pixels(), &blank[..], "header and loading line are painted");
    }

    #[test]
    fn an_invalid_extra_declaration_is_refused_naming_the_field_and_the_others_survive() {
        let bad = "[[pane]]\nid = \"broken\"\nroam = []\nvocabulary = \"vocab/b.toml\"\ncolour = \"Not A Token\"\nsymbol = \"star\"\n";
        let good = "[[pane]]\nid = \"fine\"\nroam = []\nvocabulary = \"vocab/f.toml\"\nsymbol = \"star\"\n";
        let (set, refused) = load_set(&[("bad.toml".into(), bad.into()), ("good.toml".into(), good.into())]);
        assert_eq!(refused.len(), 1);
        assert_eq!((refused[0].0.as_str(), refused[0].1.field.as_str()), ("bad.toml", "colour"));
        assert!(set.get("fine").is_some() && set.get("broken").is_none());
    }

    #[test]
    fn contributed_pane_titles_come_from_the_identity() {
        assert_eq!(title_from_id("my-new-pane"), "My New Pane");
    }
}
