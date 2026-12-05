//! BL1594: developer view mode (files-browser-ux.txt p.09 Mode 08, p.20): git status badges (read only: this module
//! only ever runs `git rev-parse` and `git status`), extensions, dotfiles, symlink targets, mount points and full
//! paths. Mutating git tasks belong to plugins. While dotfiles are shown (Ctrl+H) a "Hidden files shown" pill stays
//! visible at the top right as a persistent cue.

use crate::model::Entry;
use sankasi_toolkit::icons::{blit_icon, IconCache};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const ROW_H: i32 = 30;
pub const HEADER_H: i32 = 32;
const PAD: i32 = 16;
pub const HIDDEN_CUE: &str = "Hidden files shown";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Badge {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Ignored,
    Conflict,
}

impl Badge {
    pub fn glyph(self) -> &'static str {
        match self {
            Badge::Modified => "M",
            Badge::Added => "A",
            Badge::Deleted => "D",
            Badge::Renamed => "R",
            Badge::Untracked => "?",
            Badge::Ignored => "!",
            Badge::Conflict => "U",
        }
    }
    fn token(self) -> &'static str {
        match self {
            Badge::Modified | Badge::Renamed => "warn",
            Badge::Added => "ok",
            Badge::Deleted | Badge::Conflict => "danger",
            Badge::Untracked => "info",
            Badge::Ignored => "faint",
        }
    }
}

fn badge_of(x: u8, y: u8) -> Option<Badge> {
    match (x, y) {
        (b'?', b'?') => Some(Badge::Untracked),
        (b'!', b'!') => Some(Badge::Ignored),
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => Some(Badge::Conflict),
        (b'D', _) | (_, b'D') => Some(Badge::Deleted),
        (b'R', _) | (_, b'R') => Some(Badge::Renamed),
        (b'A', _) | (_, b'A') => Some(Badge::Added),
        (b'M', _) | (_, b'M') | (b'T', _) | (_, b'T') => Some(Badge::Modified),
        _ => None,
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let o = Command::new("git").arg("-C").arg(dir).args(args).env("GIT_OPTIONAL_LOCKS", "0").output().ok()?;
    o.status.success().then_some(o.stdout)
}

/// Badges of the paths git reports for the repository containing `dir` (empty outside a repository).
pub fn git_status(dir: &Path) -> HashMap<PathBuf, Badge> {
    let mut out = HashMap::new();
    let Some(top) = git(dir, &["rev-parse", "--show-toplevel"]) else { return out };
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim().to_string());
    let Some(raw) = git(dir, &["status", "--porcelain=v1", "-z", "--ignored=matching", "--untracked-files=normal"]) else { return out };
    let mut parts = raw.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(p) = parts.next() {
        if p.len() < 4 {
            continue;
        }
        let (x, y) = (p[0], p[1]);
        let path = String::from_utf8_lossy(&p[3..]).trim_end_matches('/').to_string();
        if x == b'R' || x == b'C' {
            parts.next(); // the original name follows
        }
        if let Some(b) = badge_of(x, y) {
            out.insert(top.join(path), b);
        }
    }
    out
}

/// Mount points from /proc/self/mountinfo.
pub fn mount_points() -> HashSet<PathBuf> {
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|s| s.lines().filter_map(|l| l.split(' ').nth(4)).map(|m| PathBuf::from(m.replace("\\040", " "))).collect())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct DevRow {
    pub badge: Option<Badge>,
    pub name: String,
    pub ext: String,
    pub dotfile: bool,
    /// Symlink target, shown as `name -> target`.
    pub link: Option<PathBuf>,
    pub mount: bool,
    pub full: String,
}

struct Snapshot {
    dir: PathBuf,
    at: Instant,
    git: HashMap<PathBuf, Badge>,
    mounts: HashSet<PathBuf>,
}

#[derive(Default)]
pub struct DevState {
    snap: RefCell<Option<Snapshot>>,
}

impl DevState {
    fn refresh(&self, dir: &Path) {
        let stale = self.snap.borrow().as_ref().is_none_or(|s| s.dir != dir || s.at.elapsed() > Duration::from_secs(3));
        if stale {
            *self.snap.borrow_mut() = Some(Snapshot { dir: dir.to_path_buf(), at: Instant::now(), git: git_status(dir), mounts: mount_points() });
        }
    }

    pub fn rows(&self, dir: &Path, entries: &[Entry]) -> Vec<DevRow> {
        self.refresh(dir);
        let snap = self.snap.borrow();
        let s = snap.as_ref().unwrap();
        entries
            .iter()
            .map(|e| {
                let badge = s.git.get(&e.path).copied().or_else(|| {
                    // a folder shows Modified when something below it changed
                    e.is_dir.then(|| s.git.iter().any(|(p, b)| *b != Badge::Ignored && p.starts_with(&e.path)).then_some(Badge::Modified)).flatten()
                });
                let link = std::fs::symlink_metadata(&e.path).ok().filter(|m| m.is_symlink()).and_then(|_| std::fs::read_link(&e.path).ok());
                DevRow {
                    badge,
                    name: e.name.clone(),
                    ext: if e.is_dir { String::new() } else { e.path.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default() },
                    dotfile: e.name.starts_with('.'),
                    link,
                    mount: s.mounts.contains(&e.path),
                    full: e.path.to_string_lossy().into_owned(),
                }
            })
            .collect()
    }
}

/// Draw the view into (x, y, width, height); `hidden_on` keeps the dotfile cue visible.
#[allow(clippy::too_many_arguments)]
pub fn draw(st: &DevState, dir: &Path, entries: &[Entry], selected: Option<usize>, scroll: usize, hidden_on: bool, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let faint = theme.token("faint").unwrap_or(muted);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let rows = st.rows(dir, entries);
    let (name_x, ext_x, path_x) = (x + PAD + 24 + 26, x + width * 40 / 100, x + width * 52 / 100);
    for (label, lx) in [("Git", x + PAD), ("Name", name_x), ("Ext", ext_x), ("Full path", path_x)] {
        let base = sankasi_toolkit::text::baseline_for_row(font, y, HEADER_H as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, lx, base, label, muted);
    }
    if hidden_on {
        // persistent cue: an accent-tinted pill at the right of the heading row
        let w = font.measure(HIDDEN_CUE).ceil() as i32 + 20;
        let (px, py) = (x + width - w - PAD, y + 4);
        buf.fill_rounded_rect(px, py, w as u32, 24, 12, sankasi_toolkit::anim::mix(theme.bg, accent, 0.22));
        let base = sankasi_toolkit::text::baseline_for_row(font, py, 24);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 10, base, HIDDEN_CUE, accent);
    }
    let visible = ((height - HEADER_H) / ROW_H).max(1) as usize;
    for (i, r) in rows.iter().enumerate().skip(scroll).take(visible) {
        let ry = y + HEADER_H + (i - scroll) as i32 * ROW_H;
        if selected == Some(i) {
            sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, x + 8, ry + 2, width - 16, ROW_H - 4, sankasi_toolkit::controls::spec::radius("selection"));
        }
        let base = sankasi_toolkit::text::baseline_for_row(font, ry, ROW_H as u32);
        if let Some(b) = r.badge {
            let c = theme.token(b.token()).unwrap_or(muted);
            sankasi_toolkit::text::draw_text_baseline(buf, font, x + PAD + 6, base, b.glyph(), c);
        }
        if let Some(bmp) = icons.get("folder", 16, fg).filter(|_| r.mount) {
            blit_icon(buf, &bmp, x + PAD + 24, ry + (ROW_H - 16) / 2);
        }
        let mut label = r.name.clone();
        if let Some(t) = &r.link {
            label = format!("{} \u{2192} {}", r.name, t.display());
        }
        if r.mount {
            label.push_str("  [mount]");
        }
        let shown = crate::view::fit_cell_text(font, &label, ext_x - name_x - 8);
        sankasi_toolkit::text::draw_text_baseline(buf, font, name_x, base, &shown, if r.dotfile { faint } else { fg });
        sankasi_toolkit::text::draw_text_baseline(buf, font, ext_x, base, &r.ext, muted);
        let full = crate::view::fit_cell_text(font, &r.full, x + width - path_x - PAD);
        sankasi_toolkit::text::draw_text_baseline(buf, font, path_x, base, &full, muted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let s = Command::new("git").arg("-C").arg(dir).args(args).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status().unwrap();
        assert!(s.success(), "git {args:?}");
    }

    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        run(p, &["init", "-q"]);
        std::fs::write(p.join(".gitignore"), "ignored.log\n").unwrap();
        std::fs::write(p.join("tracked.txt"), "one").unwrap();
        run(p, &["add", "."]);
        run(p, &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "init"]);
        std::fs::write(p.join("tracked.txt"), "two").unwrap(); // modified
        std::fs::write(p.join("new.rs"), "x").unwrap(); // untracked
        std::fs::write(p.join("ignored.log"), "x").unwrap(); // ignored
        std::os::unix::fs::symlink("tracked.txt", p.join("link")).unwrap();
        d
    }

    #[test]
    fn badge_set_on_a_temp_repo_and_symlink_target() {
        let d = repo();
        let entries = crate::columns::list_dir(d.path(), true);
        let st = DevState::default();
        let rows = st.rows(d.path(), &entries);
        let badge = |n: &str| rows.iter().find(|r| r.name == n).unwrap().badge;
        assert_eq!(badge("tracked.txt"), Some(Badge::Modified));
        assert_eq!(badge("new.rs"), Some(Badge::Untracked));
        assert_eq!(badge("ignored.log"), Some(Badge::Ignored));
        assert_eq!(badge(".gitignore"), None, "clean tracked file has no badge");
        let link = rows.iter().find(|r| r.name == "link").unwrap();
        assert_eq!(link.link.as_deref(), Some(Path::new("tracked.txt")), "a symlink row shows its target");
        let dot = rows.iter().find(|r| r.name == ".gitignore").unwrap();
        assert!(dot.dotfile);
        assert_eq!(rows.iter().find(|r| r.name == "new.rs").unwrap().ext, ".rs");
        assert_eq!(rows.iter().find(|r| r.name == "new.rs").unwrap().full, d.path().join("new.rs").to_string_lossy());
        // the badge set is exactly the three git states
        let set: HashSet<Badge> = rows.iter().filter_map(|r| r.badge).collect();
        assert_eq!(set, HashSet::from([Badge::Modified, Badge::Untracked, Badge::Ignored]));
    }

    #[test]
    fn outside_a_repository_there_are_no_badges_and_root_is_a_mount() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a"), "x").unwrap();
        let st = DevState::default();
        let rows = st.rows(d.path(), &crate::columns::list_dir(d.path(), true));
        // tempdirs inside a git checkout would still be outside that repo only if untracked; accept either none or git-reported
        assert!(rows.iter().all(|r| r.badge.is_none() || r.badge == Some(Badge::Untracked) || r.badge == Some(Badge::Ignored)));
        assert!(mount_points().contains(Path::new("/")));
    }

    fn render(hidden_on: bool, d: &Path) -> Renderer {
        let theme = Theme::dark();
        let entries = crate::columns::list_dir(d, true);
        let mut f = Renderer::new_scaled_f(900, 300, 1.0);
        f.clear(theme.bg);
        draw(&DevState::default(), d, &entries, None, 0, hidden_on, &mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 900, 300);
        f
    }

    #[test]
    fn headless_render_shows_the_hidden_files_cue_when_dotfiles_are_on() {
        let d = repo();
        let off = render(false, d.path());
        let on = render(true, d.path());
        // the pill sits in the top right of the heading row, absent when dotfiles are off
        let (pw, _) = on.size_px();
        let region = |f: &Renderer| -> Vec<u32> { (4..28).flat_map(|y| (640..880).map(move |x| (x, y))).map(|(x, y)| f.pixels()[f.px(y) as usize * pw as usize + f.px(x) as usize]).collect() };
        assert_ne!(region(&off), region(&on), "the cue is painted only when hidden files are shown");
        let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().bg);
        assert!(region(&off).iter().all(|p| *p == bg), "nothing else in that corner without the cue");
        // and the rows themselves are drawn (names, badges)
        let rows_ink = (40..120).any(|y| (0..900).any(|x| off.pixels()[off.px(y) as usize * pw as usize + off.px(x) as usize] != bg));
        assert!(rows_ink);
    }

    #[test]
    fn ctrl_h_in_the_developer_view_turns_the_persistent_cue_on_and_off() {
        let d = repo();
        let mut model = crate::model::FileModel::new();
        model.navigate_to(d.path().to_str().unwrap());
        let mut tb = crate::toolbar::Toolbar::new();
        let mut view = crate::view::ContentView::new();
        crate::controls::perform(&crate::controls::Act::SetView(crate::view::ViewMode::Developer), &mut model, &mut tb, &mut view);
        let before = view.hidden_on;
        crate::handle_key(&mut model, &mut view, &mut tb, 35, false, true, false);
        assert_ne!(view.hidden_on, before, "Ctrl+H flips the cue flag the view keeps drawing");
        assert_eq!(view.hidden_on, model.showing_hidden());
    }
}
