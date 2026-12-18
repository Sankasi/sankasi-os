//! BL1584: deep links (docs/design/settings-host.md section 7).
//!
//! Scheme: `sankasi-settings://<pane>` or `sankasi-settings://<pane>/<section>`.
//! `<pane>` is a current or previous pane identity; `<section>` is the section's name lowercased with runs of
//! non-alphanumerics turned into one hyphen ("Night Light" is `night-light`). The scheme addresses panes and
//! nothing else: a URL naming any other content is refused, and a pane that is not installed fails with a named
//! error that says which component is missing.

use super::declaration::PaneSet;
use super::resolve::{resolve, Via};
use super::vocabulary::{builtin_source, Vocabulary};

pub const SCHEME: &str = "sankasi-settings://";
/// BL3471: the short form other apps and the copied search links use: `settings://pane/<pane>[#setting-<setting>]`. It names the same
/// places as the shipped `sankasi-settings://<pane>[/<section>]` (settings-host.md 7 wins; the alias maps onto it): the fragment's
/// setting is the section.
pub const ALIAS_PREFIX: &str = "settings://pane/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// Not a settings link at all, or broken syntax.
    Malformed(String),
    /// A URL that names content other than a pane (a file path, another scheme, path traversal).
    ArbitraryContent(String),
    /// The pane is not installed; `component` is what the caller must tell the user is missing.
    PaneNotInstalled { pane: String, component: String },
    /// The pane exists but has no such section.
    UnknownSection { pane: String, section: String },
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkError::Malformed(m) => write!(f, "malformed settings link: {m}"),
            LinkError::ArbitraryContent(u) => write!(f, "settings links address panes only, refused: {u}"),
            LinkError::PaneNotInstalled { pane, component } => {
                write!(f, "settings pane `{pane}` is not installed: component `{component}` is missing")
            }
            LinkError::UnknownSection { pane, section } => write!(f, "pane `{pane}` has no section `{section}`"),
        }
    }
}

impl std::error::Error for LinkError {}

/// A syntactically valid link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub pane: String,
    pub section: Option<String>,
}

fn is_slug(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The section's link form.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

pub fn parse(url: &str) -> Result<Link, LinkError> {
    let url = url.trim();
    if url.is_empty() {
        return Err(LinkError::Malformed("empty link".into()));
    }
    if let Some(rest) = url.strip_prefix(ALIAS_PREFIX) {
        return parse_alias(url, rest);
    }
    let rest = match url.strip_prefix(SCHEME) {
        Some(r) => r,
        None => {
            // another scheme, an absolute or relative path: arbitrary content, not a pane
            if url.contains("://") || url.starts_with('/') || url.starts_with('.') || url.starts_with('~') || url.contains('\\') {
                return Err(LinkError::ArbitraryContent(url.to_string()));
            }
            return Err(LinkError::Malformed(format!("expected `{SCHEME}<pane>[/<section>]`")));
        }
    };
    if rest.contains("..") || rest.contains('%') || rest.contains('\\') || rest.contains('.') || rest.contains('~') {
        return Err(LinkError::ArbitraryContent(url.to_string()));
    }
    if rest.contains('?') || rest.contains('#') || rest.contains(' ') {
        return Err(LinkError::Malformed("query, fragment and spaces are not part of a settings link".into()));
    }
    let mut parts = rest.split('/');
    let pane = parts.next().unwrap_or("");
    let section = parts.next();
    if parts.next().is_some() {
        return Err(LinkError::Malformed("at most `<pane>/<section>`".into()));
    }
    if pane.is_empty() {
        return Err(LinkError::Malformed("no pane named".into()));
    }
    if !is_slug(pane) {
        return Err(LinkError::Malformed(format!("`{pane}` is not a pane identity")));
    }
    if let Some(s) = section {
        if !is_slug(s) {
            return Err(LinkError::Malformed(format!("`{s}` is not a section name")));
        }
    }
    Ok(Link { pane: pane.to_string(), section: section.map(|s| s.to_string()) })
}

/// `<pane>[#setting-<setting>]` of the alias form.
fn parse_alias(url: &str, rest: &str) -> Result<Link, LinkError> {
    if rest.contains("..") || rest.contains('%') || rest.contains('\\') || rest.contains('~') || rest.contains(' ') || rest.contains('?') {
        return Err(LinkError::ArbitraryContent(url.to_string()));
    }
    let (pane, fragment) = match rest.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (rest, None),
    };
    if pane.is_empty() {
        return Err(LinkError::Malformed("no pane named".into()));
    }
    if !is_slug(pane) {
        return Err(LinkError::Malformed(format!("`{pane}` is not a pane identity")));
    }
    let section = match fragment {
        None => None,
        Some(f) => {
            let setting = f.strip_prefix("setting-").ok_or_else(|| LinkError::Malformed("the fragment is `#setting-<setting>`".into()))?;
            if !is_slug(setting) {
                return Err(LinkError::Malformed(format!("`{setting}` is not a setting name")));
            }
            Some(setting.to_string())
        }
    };
    Ok(Link { pane: pane.to_string(), section })
}

/// BL3473: the link Copy Link puts on the clipboard for a search result: its pane and, for a setting, the setting.
#[cfg(feature = "panes")]
pub fn search_result_link(panel_index: usize, option: Option<&str>) -> Option<String> {
    let panel = *crate::state::PANELS.get(panel_index)?;
    Some(alias_of(super::glue::id_of(panel), option))
}

/// The alias form of a place: what the Copy Link action of a search result puts on the clipboard.
pub fn alias_of(pane: &str, setting: Option<&str>) -> String {
    match setting {
        Some(s) => format!("{ALIAS_PREFIX}{pane}#setting-{}", slug(s)),
        None => format!("{ALIAS_PREFIX}{pane}"),
    }
}

/// The shipped form of a link (what the alias maps onto).
pub fn canonical(link: &Link) -> String {
    match &link.section {
        Some(s) => format!("{SCHEME}{}/{s}", link.pane),
        None => format!("{SCHEME}{}", link.pane),
    }
}

/// Where a link lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Current identity of the pane.
    pub pane: String,
    /// The section's name as the pane declares it.
    pub section: Option<String>,
    pub via: Via,
}

/// BL3473: the pane's setting (option row) whose link form is `want`.
#[cfg(feature = "panes")]
fn setting_named(pane_id: &str, want: &str) -> Option<String> {
    let panel = super::glue::panel_for(pane_id)?;
    crate::state::options_of(&panel).into_iter().find(|o| slug(o) == want).map(str::to_string)
}
#[cfg(not(feature = "panes"))]
fn setting_named(_pane_id: &str, _want: &str) -> Option<String> {
    None
}

/// Resolve `url` against the installed panes. A previous-identity-only URL resolves to the current pane.
pub fn open(set: &PaneSet, url: &str) -> Result<Target, LinkError> {
    let link = parse(url)?;
    let res = resolve(set, &link.pane).ok_or_else(|| LinkError::PaneNotInstalled { pane: link.pane.clone(), component: link.pane.clone() })?;
    let section = match &link.section {
        None => None,
        Some(want) => {
            let src = builtin_source(&res.pane.vocabulary);
            let vocab = src.and_then(|s| Vocabulary::parse(&res.pane.vocabulary, s).ok());
            let found = vocab.and_then(|v| v.sections.into_iter().find(|s| slug(&s.name) == *want)).map(|s| s.name);
            // BL3473: or a setting of the pane (`settings://pane/display#setting-brightness` is what Copy Link makes of a search result)
            match found.or_else(|| setting_named(&res.pane.id, want)) {
                Some(name) => Some(name),
                None => return Err(LinkError::UnknownSection { pane: res.pane.id.clone(), section: want.clone() }),
            }
        }
    };
    Ok(Target { pane: res.pane.id.clone(), section, via: res.via })
}

#[cfg(feature = "panes")]
/// Open a link in the running settings state: select the pane and highlight the section.
pub fn open_in(state: &mut crate::state::SettingsState, url: &str) -> Result<Target, LinkError> {
    open_in_set(super::sidebar::runtime_set(), state, url)
}

#[cfg(feature = "panes")]
/// `open_in` against a given set of installed panes (what a renamed pane's previous identity resolves through).
pub fn open_in_set(set: &PaneSet, state: &mut crate::state::SettingsState, url: &str) -> Result<Target, LinkError> {
    let target = open(set, url)?;
    let index = crate::state::PANELS
        .iter()
        .position(|p| super::declaration::id_of(*p) == target.pane)
        .ok_or_else(|| LinkError::PaneNotInstalled { pane: target.pane.clone(), component: target.pane.clone() })?;
    let panel = crate::state::PANELS[index];
    state.jump_to_panel(index);
    let section: Option<&'static str> = target.section.as_deref().and_then(|name| {
        super::vocabulary::of(&panel).sections.iter().map(|(n, _)| *n).find(|n| *n == name).or_else(|| crate::state::options_of(&panel).into_iter().find(|o| *o == name))
    });
    state.set_highlight_option(section);
    if let Some(s) = section {
        state.request_section(s);
    }
    Ok(target)
}

/// BL2101: the link a command line asks to open (`--open <url>` or the bare link the desktop opener passes).
pub fn url_of(args: &[String]) -> Option<String> {
    if let Some(i) = args.iter().position(|a| a == "--open") {
        return args.get(i + 1).cloned();
    }
    args.iter().skip(1).find(|a| a.starts_with("sankasi-settings://") || a.starts_with("settings://")).cloned()
}

/// BL2568: `--panel <pane> [--highlight <what>]`: a pane named on the command line, optionally with a row to highlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelRequest {
    pub pane: String,
    pub highlight: Option<String>,
}

/// The pane request of a command line (`--panel storage --highlight cleanup`), `None` without `--panel`.
pub fn panel_request(args: &[String]) -> Option<PanelRequest> {
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).filter(|v| !v.starts_with("--")).cloned()
    };
    let at = args.iter().position(|a| a == "--panel")?;
    Some(PanelRequest { pane: args.get(at + 1).filter(|v| !v.starts_with("--")).cloned().unwrap_or_default(), highlight: value("--highlight") })
}

/// The Storage pane's id and the rows its highlight hook names. Until the Storage pane exists (BL2552) the request lands on About's
/// Storage row.
pub const STORAGE_PANE: &str = "storage";
/// The label the Storage pane washes when asked for `--highlight cleanup`.
pub const CLEANUP_HIGHLIGHT: &str = "Cleanup suggestions";
/// About's Storage card, the stand-in landing.
pub const STORAGE_ROW_HIGHLIGHT: &str = "Storage";

/// Where a pane request lands: the settings link to open and the row label to highlight there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landing {
    pub url: String,
    pub highlight: Option<&'static str>,
}

/// Resolve a pane request against the installed panes.
pub fn landing(set: &PaneSet, req: &PanelRequest) -> Result<Landing, LinkError> {
    let pane = slug(&req.pane);
    if pane.is_empty() {
        return Err(LinkError::Malformed("--panel needs a pane name".into()));
    }
    if resolve(set, &pane).is_some() {
        let highlight = (pane == STORAGE_PANE && req.highlight.as_deref().is_some_and(|h| h.eq_ignore_ascii_case("cleanup"))).then_some(CLEANUP_HIGHLIGHT);
        return Ok(Landing { url: format!("{SCHEME}{pane}"), highlight });
    }
    if pane == STORAGE_PANE {
        return Ok(Landing { url: format!("{SCHEME}about"), highlight: Some(STORAGE_ROW_HIGHLIGHT) });
    }
    Err(LinkError::PaneNotInstalled { pane: pane.clone(), component: pane })
}

/// The `&'static` form of a highlight label the command line carried through the environment.
pub fn static_highlight(label: &str) -> Option<&'static str> {
    [CLEANUP_HIGHLIGHT, STORAGE_ROW_HIGHLIGHT].into_iter().find(|l| l.eq_ignore_ascii_case(label))
}

#[cfg(feature = "panes")]
/// Open a pane request in the running state: select the pane and wash the row.
pub fn open_request_in(state: &mut crate::state::SettingsState, req: &PanelRequest) -> Result<Landing, LinkError> {
    let land = landing(super::sidebar::runtime_set(), req)?;
    open_in(state, &land.url)?;
    state.set_highlight_option(land.highlight);
    Ok(land)
}

/// BL2101: the failure shown in the window when a link does not open: which pane was asked for and what is missing.
pub fn failure_of(e: &LinkError) -> super::failure::PaneFailure {
    let pane = match e {
        LinkError::PaneNotInstalled { pane, .. } | LinkError::UnknownSection { pane, .. } => pane.clone(),
        LinkError::Malformed(_) | LinkError::ArbitraryContent(_) => "link".to_string(),
    };
    super::failure::PaneFailure { pane, message: e.to_string() }
}

#[cfg(feature = "panes")]
/// Command line: `--open <url>`. Returns None when the flag is absent.
pub fn cli(args: &[String]) -> Option<Result<Target, LinkError>> {
    cli_in(super::sidebar::runtime_set(), args)
}

#[cfg(feature = "panes")]
/// `cli` against a given set of installed panes.
pub fn cli_in(set: &PaneSet, args: &[String]) -> Option<Result<Target, LinkError>> {
    // BL2101: the desktop opener hands the link as the only argument (`Exec=sankasi-settings %U`)
    if let Some(url) = args.iter().skip(1).find(|a| a.starts_with("sankasi-settings://") || a.starts_with("settings://")) {
        if !args.iter().any(|a| a == "--open") {
            return Some(open(set, url));
        }
    }
    let at = args.iter().position(|a| a == "--open")?;
    Some(match args.get(at + 1) {
        Some(url) => open(set, url),
        None => Err(LinkError::Malformed("--open needs a settings link".into())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::Panel;

    const SET: &str = "[[pane]]\nid = \"displays\"\nprevious = \"display\"\nroam = []\nvocabulary = \"vocab/display.toml\"\nsymbol = \"desktop\"\n";

    #[test]
    fn six_urls_resolve_or_fail_with_the_exact_error_kind() {
        let set = PaneSet::builtin();
        // 1 current id
        let t = open(&set, "sankasi-settings://display").unwrap();
        assert_eq!((t.pane.as_str(), t.section, t.via), ("display", None, Via::Current));
        // 2 previous id resolves to the current pane
        let renamed = PaneSet::parse(SET).unwrap();
        let t = open(&renamed, "sankasi-settings://display").unwrap();
        assert_eq!((t.pane.as_str(), t.via), ("displays", Via::Previous));
        // 3 id + section
        let t = open(&set, "sankasi-settings://display/night-light").unwrap();
        assert_eq!((t.pane.as_str(), t.section.as_deref()), ("display", Some("Night Light")));
        // 4 pane not installed: names the missing component
        let e = open(&set, "sankasi-settings://hologram").unwrap_err();
        assert_eq!(e, LinkError::PaneNotInstalled { pane: "hologram".into(), component: "hologram".into() });
        assert!(e.to_string().contains("component `hologram` is missing"));
        // 5 arbitrary file path
        assert!(matches!(open(&set, "file:///etc/passwd"), Err(LinkError::ArbitraryContent(_))));
        assert!(matches!(open(&set, "/etc/passwd"), Err(LinkError::ArbitraryContent(_))));
        assert!(matches!(open(&set, "sankasi-settings://../../etc/passwd"), Err(LinkError::ArbitraryContent(_))));
        // 6 malformed
        assert!(matches!(open(&set, "sankasi-settings://"), Err(LinkError::Malformed(_))));
        assert!(matches!(open(&set, "display"), Err(LinkError::Malformed(_))));
        assert!(matches!(open(&set, "sankasi-settings://a/b/c"), Err(LinkError::Malformed(_))));
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// BL2568: `--panel storage --highlight cleanup` is read, and lands on the Storage pane with the cleanup
    /// suggestions highlighted. BL10004: the Storage pane now ships as a declared, bound pane, so the built-in
    /// set resolves it; the About stand-in remains only for a set without the pane.
    #[test]
    fn bl2568_panel_storage_highlight_cleanup_lands_on_the_storage_pane() {
        let req = panel_request(&args(&["sankasi-settings", "--panel", "storage", "--highlight", "cleanup"])).unwrap();
        assert_eq!(req, PanelRequest { pane: "storage".into(), highlight: Some("cleanup".into()) });
        assert_eq!(panel_request(&args(&["sankasi-settings"])), None);
        assert_eq!(panel_request(&args(&["s", "--panel", "--highlight", "x"])).unwrap().pane, "", "a flag is not a pane name");
        // BL10004: the built-in set HAS the Storage pane: it opens, with the cleanup suggestions highlighted
        let land = landing(&PaneSet::builtin(), &req).unwrap();
        assert_eq!(land, Landing { url: "sankasi-settings://storage".into(), highlight: Some("Cleanup suggestions") });
        assert!(open(&PaneSet::builtin(), &land.url).is_ok(), "the landing is a real pane");
        // a set without the Storage pane (the BL2568 stand-in): About, its Storage card washed
        let without = PaneSet::builtin().filtered(|d| d.id != STORAGE_PANE);
        let land = landing(&without, &req).unwrap();
        assert_eq!(land, Landing { url: "sankasi-settings://about".into(), highlight: Some(STORAGE_ROW_HIGHLIGHT) });
        assert!(open(&without, &land.url).is_ok(), "the stand-in landing is a real pane");
        // another pane, a pane that does not exist, no name
        assert_eq!(landing(&PaneSet::builtin(), &PanelRequest { pane: "display".into(), highlight: Some("cleanup".into()) }).unwrap(), Landing { url: "sankasi-settings://display".into(), highlight: None });
        assert!(matches!(landing(&PaneSet::builtin(), &PanelRequest { pane: "hologram".into(), highlight: None }), Err(LinkError::PaneNotInstalled { .. })));
        assert!(matches!(landing(&PaneSet::builtin(), &PanelRequest { pane: String::new(), highlight: None }), Err(LinkError::Malformed(_))));
        assert_eq!(static_highlight("storage"), Some("Storage"));
        assert_eq!(static_highlight("cleanup suggestions"), Some("Cleanup suggestions"));
        assert_eq!(static_highlight("nothing"), None);
    }

    /// BL10004 (was BL2568's "opens About and washes its Storage card"): the request now opens the Storage
    /// pane itself, through the runtime set main.rs resolves against, with the cleanup suggestions highlighted.
    #[cfg(feature = "panes")]
    #[test]
    fn bl2568_the_request_opens_the_storage_pane_and_washes_the_cleanup_suggestions() {
        let mut state = crate::state::SettingsState::new();
        let req = PanelRequest { pane: "storage".into(), highlight: Some("cleanup".into()) };
        let land = open_request_in(&mut state, &req).unwrap();
        assert_eq!(land.url, "sankasi-settings://storage", "the request lands on the Storage pane, not About");
        assert!(matches!(crate::state::PANELS[state.active_panel_index()], Panel::Storage));
        assert_eq!(state.highlight_option(), Some(CLEANUP_HIGHLIGHT));
    }

    #[test]
    fn unknown_section_is_a_named_error() {
        let e = open(&PaneSet::builtin(), "sankasi-settings://display/no-such-section").unwrap_err();
        assert_eq!(e, LinkError::UnknownSection { pane: "display".into(), section: "no-such-section".into() });
    }

    #[test]
    fn slug_matches_section_names() {
        assert_eq!(slug("Night Light"), "night-light");
        assert_eq!(slug("IP address"), "ip-address");
        assert_eq!(slug("Wi-Fi"), "wi-fi");
    }

    #[test]
    fn opening_display_by_url_selects_the_display_pane_and_section() {
        let mut state = crate::state::SettingsState::new();
        state.jump_to_panel(crate::state::PANELS.len() - 1); // start somewhere else
        let t = open_in(&mut state, "sankasi-settings://display/night-light").unwrap();
        assert_eq!(t.pane, "display");
        assert!(matches!(crate::state::PANELS[state.active_panel_index()], Panel::Display));
        assert_eq!(state.highlight_option(), Some("Night Light"));
        // an unknown pane leaves the selection alone and names the error
        let before = state.active_panel_index();
        assert!(matches!(open_in(&mut state, "sankasi-settings://hologram"), Err(LinkError::PaneNotInstalled { .. })));
        assert_eq!(state.active_panel_index(), before);
    }

    #[test]
    fn cli_flag_parses_a_link() {
        let args: Vec<String> = ["settings", "--open", "sankasi-settings://sound"].iter().map(|s| s.to_string()).collect();
        assert_eq!(cli(&args).unwrap().unwrap().pane, "sound");
        assert!(cli(&["settings".to_string()]).is_none());
        let bad: Vec<String> = ["settings", "--open", "http://example.com"].iter().map(|s| s.to_string()).collect();
        assert!(matches!(cli(&bad), Some(Err(LinkError::ArbitraryContent(_)))));
    }
}
