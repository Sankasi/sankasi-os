//! TM2: the session rail: Local, saved SSH hosts and running containers in one list on the left of the terminal.
//! Clicking an entry opens a tab running it. The rail is hidden, expanded (200 px) or collapsed to icons (52 px).

use crate::config::TermConfig;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const EXPANDED_W: u32 = 200;
pub const COLLAPSED_W: u32 = 52;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailMode {
    Hidden,
    Expanded,
    Collapsed,
}

impl RailMode {
    pub fn width(self) -> u32 {
        match self {
            RailMode::Hidden => 0,
            RailMode::Expanded => EXPANDED_W,
            RailMode::Collapsed => COLLAPSED_W,
        }
    }

    /// hidden -> expanded -> collapsed -> hidden
    pub fn next(self) -> RailMode {
        match self {
            RailMode::Hidden => RailMode::Expanded,
            RailMode::Expanded => RailMode::Collapsed,
            RailMode::Collapsed => RailMode::Hidden,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RailMode::Hidden => "hidden",
            RailMode::Expanded => "expanded",
            RailMode::Collapsed => "collapsed",
        }
    }

    pub fn from_str(s: &str) -> RailMode {
        match s {
            "expanded" => RailMode::Expanded,
            "collapsed" => RailMode::Collapsed,
            _ => RailMode::Hidden,
        }
    }
}

/// A running container found through `docker ps` or `podman ps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    pub runtime: &'static str,
    pub name: String,
    pub image: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Local,
    Ssh(usize),
    Container(Container),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub section: &'static str,
    pub label: String,
    pub detail: String,
    pub target: Target,
}

/// The rail's entries: Local, every saved SSH host, every running container.
pub fn items(config: &TermConfig, containers: &[Container]) -> Vec<Item> {
    let mut v = vec![Item { section: "LOCAL", label: "Local shell".into(), detail: "this computer".into(), target: Target::Local }];
    for (i, h) in config.ssh_hosts.iter().enumerate() {
        v.push(Item { section: "SSH", label: h.label.clone(), detail: h.host.clone(), target: Target::Ssh(i) });
    }
    for c in containers {
        v.push(Item { section: "CONTAINERS", label: c.name.clone(), detail: format!("{} \u{2022} {}", c.runtime, c.image), target: Target::Container(c.clone()) });
    }
    v
}

/// The program, its arguments and the tab title that open `target`. Arguments are an argv list, never a shell string.
pub fn command_for(target: &Target, config: &TermConfig) -> (String, Vec<String>, String) {
    match target {
        Target::Local => {
            let shell = if config.shell.is_empty() { "/bin/bash".to_string() } else { config.shell.clone() };
            (shell, vec![], "bash".into())
        }
        Target::Ssh(i) => match config.ssh_hosts.get(*i) {
            Some(h) => ("ssh".into(), h.ssh_args(), h.label.clone()),
            None => ("ssh".into(), vec![], "ssh".into()),
        },
        Target::Container(c) => (
            c.runtime.into(),
            vec!["exec".into(), "-it".into(), c.name.clone(), "sh".into(), "-c".into(), "command -v bash >/dev/null && exec bash || exec sh".into()],
            c.name.clone(),
        ),
    }
}

/// Parse `docker ps --format '{{.Names}}\t{{.Image}}'` output.
pub fn parse_ps(runtime: &'static str, out: &str) -> Vec<Container> {
    out.lines()
        .filter_map(|l| {
            let (name, image) = l.split_once('\t')?;
            let name = name.trim();
            (!name.is_empty()).then(|| Container { runtime, name: name.into(), image: image.trim().into() })
        })
        .collect()
}

/// Run `<runtime> ps` with a 2 s limit; empty when the runtime is missing, stopped or slow.
fn list_with(runtime: &'static str) -> Vec<Container> {
    let Ok(mut child) = std::process::Command::new(runtime)
        .args(["ps", "--format", "{{.Names}}\t{{.Image}}"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => {
                let mut s = String::new();
                if let Some(mut o) = child.stdout.take() {
                    use std::io::Read;
                    let _ = o.read_to_string(&mut s);
                }
                return parse_ps(runtime, &s);
            }
            Ok(Some(_)) | Err(_) => return Vec::new(),
            Ok(None) if Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

pub struct Rail {
    pub mode: RailMode,
    pub hover: Option<usize>,
    containers: Arc<Mutex<Option<Vec<Container>>>>,
    pub shown_containers: Vec<Container>,
}

impl Rail {
    pub fn new(mode: RailMode) -> Self {
        Rail { mode, hover: None, containers: Arc::new(Mutex::new(None)), shown_containers: Vec::new() }
    }

    /// Look for containers on a background thread (docker, then podman); `poll_containers` picks the answer up.
    pub fn refresh_containers(&self) {
        let slot = self.containers.clone();
        std::thread::spawn(move || {
            let mut all = list_with("docker");
            all.extend(list_with("podman"));
            *slot.lock().unwrap() = Some(all);
        });
    }

    /// True when a new container list arrived (the rail then needs a redraw).
    pub fn poll_containers(&mut self) -> bool {
        match self.containers.lock().unwrap().take() {
            Some(list) => {
                let changed = list != self.shown_containers;
                self.shown_containers = list;
                changed
            }
            None => false,
        }
    }
}

const ROW_H: u32 = 34;
const HEADER_H: u32 = 30;
const TOP_PAD: u32 = 10;

/// Row rectangles (y, h, item index or None for a header) from the rail's top.
pub fn layout(items: &[Item], collapsed: bool) -> Vec<(i32, u32, Option<usize>, &'static str)> {
    let mut out = Vec::new();
    let mut y = TOP_PAD as i32;
    let mut section = "";
    for (i, it) in items.iter().enumerate() {
        if it.section != section {
            section = it.section;
            if !collapsed {
                out.push((y, HEADER_H, None, it.section));
                y += HEADER_H as i32;
            } else if i > 0 {
                y += 10;
            }
        }
        out.push((y, ROW_H, Some(i), it.section));
        y += ROW_H as i32;
    }
    out
}

/// The item under a point inside the rail (coordinates relative to the rail's top-left).
pub fn hit(items: &[Item], collapsed: bool, x: f64, y: f64, width: u32) -> Option<usize> {
    if x < 0.0 || x >= width as f64 {
        return None;
    }
    layout(items, collapsed)
        .into_iter()
        .find(|&(ry, rh, idx, _)| idx.is_some() && y >= ry as f64 && y < (ry + rh as i32) as f64)
        .and_then(|(_, _, idx, _)| idx)
}

/// Draw the rail from y = `top` down `height` px at the left edge: the `side` surface, a hairline on its right, section
/// headers, one row per entry (hover in the `hover` colour) with a round monogram chip, and labels when expanded.
pub fn draw(rail: &Rail, items: &[Item], buf: &mut Renderer, theme: &Theme, font: &mut FontCache, top: i32, height: u32) {
    let w = rail.mode.width();
    if w == 0 {
        return;
    }
    let collapsed = rail.mode == RailMode::Collapsed;
    buf.fill_rect(0, top, w, height, theme.side);
    buf.fill_rect(w as i32 - 1, top, 1, height, sankasi_toolkit::anim::mix(theme.side, theme.line, 0.8));
    for (ry, rh, idx, section) in layout(items, collapsed) {
        let y = top + ry;
        if y + rh as i32 > top + height as i32 {
            break;
        }
        match idx {
            None => {
                let b = sankasi_toolkit::text::baseline_for_row(font, y, rh);
                sankasi_toolkit::text::draw_text_baseline(buf, font, 16, b, section, theme.mut_);
            }
            Some(i) => {
                let it = &items[i];
                if rail.hover == Some(i) {
                    buf.fill_rounded_rect(6, y, w - 13, rh - 2, sankasi_toolkit::anim::RADIUS_SM, theme.hover);
                }
                // monogram chip: a filled circle in the accent (local), ok (ssh) or info (container) colour
                let chip = match it.target {
                    Target::Local => theme.accent,
                    Target::Ssh(_) => theme.ok,
                    Target::Container(_) => theme.token("info").unwrap_or(theme.accent),
                };
                let (cx, cs) = (if collapsed { (w as i32 - 24) / 2 } else { 14 }, 24u32);
                buf.fill_rounded_rect(cx, y + (rh as i32 - cs as i32) / 2 - 1, cs, cs, cs / 2, chip);
                let letter: String = it.label.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                let lb = sankasi_toolkit::text::baseline_for_row(font, y + (rh as i32 - cs as i32) / 2 - 1, cs);
                let lw = font.measure(&letter) as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, font, cx + (cs as i32 - lw) / 2, lb, &letter, theme.accent_fg);
                if !collapsed {
                    let b = sankasi_toolkit::text::baseline_for_row(font, y, rh - 2);
                    let label: String = it.label.chars().take(18).collect();
                    sankasi_toolkit::text::draw_text_baseline(buf, font, 46, b - 6, &label, theme.fg);
                    let detail: String = it.detail.chars().take(24).collect();
                    sankasi_toolkit::text::draw_text_baseline(buf, font, 46, b + 8, &detail, theme.mut_);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SshHost;

    fn cfg() -> TermConfig {
        let mut c = TermConfig::default();
        c.ssh_hosts = vec![
            SshHost { label: "Staging".into(), host: "deploy@stage.example".into(), port: Some(2222), identity_file: None, agent_forwarding: false },
            SshHost { label: "Prod".into(), host: "root@prod.example".into(), port: None, identity_file: Some("/k/id".into()), agent_forwarding: true },
        ];
        c
    }

    #[test]
    fn mode_cycles_and_has_the_specified_widths() {
        assert_eq!(RailMode::Hidden.next(), RailMode::Expanded);
        assert_eq!(RailMode::Expanded.next(), RailMode::Collapsed);
        assert_eq!(RailMode::Collapsed.next(), RailMode::Hidden);
        assert_eq!((RailMode::Hidden.width(), RailMode::Expanded.width(), RailMode::Collapsed.width()), (0, 200, 52));
        for m in [RailMode::Hidden, RailMode::Expanded, RailMode::Collapsed] {
            assert_eq!(RailMode::from_str(m.as_str()), m);
        }
        assert_eq!(RailMode::from_str("nonsense"), RailMode::Hidden);
    }

    #[test]
    fn items_list_local_ssh_hosts_and_containers_in_sections() {
        let cs = vec![Container { runtime: "docker", name: "web".into(), image: "nginx:1".into() }];
        let it = items(&cfg(), &cs);
        let kinds: Vec<(&str, &str)> = it.iter().map(|i| (i.section, i.label.as_str())).collect();
        assert_eq!(kinds, [("LOCAL", "Local shell"), ("SSH", "Staging"), ("SSH", "Prod"), ("CONTAINERS", "web")]);
        assert_eq!(it[3].detail, "docker \u{2022} nginx:1");
    }

    #[test]
    fn ssh_opens_ssh_with_argv_and_a_container_opens_exec_it() {
        let c = cfg();
        let (prog, args, title) = command_for(&Target::Ssh(0), &c);
        assert_eq!((prog.as_str(), title.as_str()), ("ssh", "Staging"));
        assert_eq!(args, ["-p", "2222", "deploy@stage.example"]);
        let (_, args, _) = command_for(&Target::Ssh(1), &c);
        assert_eq!(args, ["-A", "-i", "/k/id", "root@prod.example"]);
        let ct = Container { runtime: "podman", name: "db;rm -rf".into(), image: "pg".into() };
        let (prog, args, _) = command_for(&Target::Container(ct), &c);
        assert_eq!(prog, "podman");
        assert_eq!(&args[..4], ["exec", "-it", "db;rm -rf", "sh"], "the name is one argument, never part of a shell string");
        let (shell, args, _) = command_for(&Target::Local, &c);
        assert!(shell.starts_with('/') && args.is_empty());
    }

    #[test]
    fn ps_output_is_parsed_and_junk_ignored() {
        let v = parse_ps("docker", "web\tnginx:1\n\nnoseparator\ndb\tpostgres:16\n");
        assert_eq!(v.len(), 2);
        assert_eq!((v[1].name.as_str(), v[1].image.as_str()), ("db", "postgres:16"));
    }

    #[test]
    fn layout_and_hit_test_agree() {
        let it = items(&cfg(), &[]);
        let rows = layout(&it, false);
        assert_eq!(rows.iter().filter(|r| r.2.is_none()).count(), 2, "headers for LOCAL and SSH");
        let (y, h, idx, _) = *rows.iter().find(|r| r.2 == Some(1)).unwrap();
        assert_eq!(hit(&it, false, 40.0, (y + h as i32 / 2) as f64, 200), Some(1));
        assert_eq!(hit(&it, false, 250.0, (y + 5) as f64, 200), None, "outside the rail");
        assert_eq!(hit(&it, false, 40.0, 2.0, 200), None, "above the first row");
        let _ = idx;
        let col = layout(&it, true);
        assert_eq!(col.iter().filter(|r| r.2.is_none()).count(), 0, "collapsed: no headers");
        let (y, h, _, _) = *col.iter().find(|r| r.2 == Some(2)).unwrap();
        assert_eq!(hit(&it, true, 20.0, (y + h as i32 / 2) as f64, 52), Some(2));
    }

    #[test]
    fn draws_the_side_surface_hover_and_chips_and_nothing_when_hidden() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let it = items(&cfg(), &[]);
        let mut buf = Renderer::new(400, 400);
        buf.clear(theme.bg);
        let mut rail = Rail::new(RailMode::Hidden);
        draw(&rail, &it, &mut buf, &theme, &mut font, 36, 300);
        let bgp = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        assert!(buf.pixels().iter().all(|&p| p == bgp), "hidden draws nothing");
        rail.mode = RailMode::Expanded;
        rail.hover = Some(1);
        draw(&rail, &it, &mut buf, &theme, &mut font, 36, 300);
        let side = sankasi_toolkit::render::rgb_to_u32(theme.side);
        assert_eq!(buf.pixels()[(60 * 400 + 190) as usize], side, "the rail surface");
        assert_eq!(buf.pixels()[(60 * 400 + 250) as usize], bgp, "content to the right is untouched");
        let hov = sankasi_toolkit::render::rgb_to_u32(theme.hover);
        assert!(buf.pixels().iter().filter(|&&p| p == hov).count() > 500, "the hovered row is filled");
        let ok = sankasi_toolkit::render::rgb_to_u32(theme.ok);
        assert!(buf.pixels().iter().filter(|&&p| p == ok).count() > 100, "an SSH chip is drawn in the ok colour");
    }

    #[test]
    fn container_listing_degrades_to_empty_without_a_runtime() {
        // a runtime that is not installed yields no containers and no panic
        assert!(list_with("sankasi-no-such-runtime").is_empty());
    }
}
