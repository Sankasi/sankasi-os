//! S11: the folder picker the trusted surface draws.
//!
//! An app asks for a folder; the platform (not the app, not its page) draws this picker on the compositor's own screen,
//! in Graphite Dark with the 10 px radius (`folder_picker.json`, platform data like `trusted_surface.json`). Only the
//! person's press on Open makes a grant: it writes a one-use token for exactly this app and this folder into the
//! person's own runtime directory (`$XDG_RUNTIME_DIR/sankasi/picker-tokens`, mode 0700), which `runtime/picker_token.py`
//! spends when `files.grant` arrives. The app never sees the picker's pixels or its input, cannot write the token, and a
//! request without one is refused (tests/test_picker_token_s11.py).
//!
//! This module is the picker's model, layout, hit testing, drawing and token writing, with no display in it; the
//! compositor's event loop feeds it input and puts the pixels on the output like the consent question.
use super::trusted_surface::fill_round;
use super::{draw_aa_text, inter_font};
use ab_glyph::{Font, ScaleFont};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

fn look() -> &'static serde_json::Value {
    static V: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    // Built at build time from `folder_picker.json` (build.rs): the compositor parses no JSON text of its own (CG6), and a
    // look that went through the decoder could be unreadable at the moment a security question is shown.
    V.get_or_init(|| include!(concat!(env!("OUT_DIR"), "/folder_picker_look.rs")))
}

fn colour(name: &str) -> [u8; 3] {
    let h = look()["colours"][name]
        .as_str()
        .unwrap_or("#ff00ff")
        .trim_start_matches('#');
    let n = u32::from_str_radix(h, 16).unwrap_or(0xff00ff);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn num(name: &str) -> f32 {
    look()[name].as_f64().unwrap_or(0.0) as f32
}

fn word(name: &str) -> &'static str {
    look()["words"][name].as_str().unwrap_or("")
}

/// How long a token lives, from the platform data (never more than `TOKEN_MAX`).
pub const TOKEN_MAX: u64 = 120;

pub fn token_seconds() -> u64 {
    look()["token_seconds"]
        .as_u64()
        .unwrap_or(60)
        .clamp(1, TOKEN_MAX)
}

/// What the person can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Row(usize),
    Up,
    Home,
    Open,
    Cancel,
}

#[derive(Debug)]
pub struct FolderPicker {
    pub app_id: String,
    /// the app's name from its verified install (empty: only the id is known)
    pub label: String,
    home: PathBuf,
    dir: PathBuf,
    dirs: Vec<String>,
    /// opening one file with the app (`start` named a file): the picker is a yes or no about that file
    file: Option<PathBuf>,
    pub error: String,
}

/// The folders of `dir` the picker shows: folders only, no hidden ones, no links (a link could point out of home).
pub fn list_dirs(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

impl FolderPicker {
    /// Starts at `start` when it is a folder inside `home`, else at home. `app_id` is the app the host serves, never a
    /// name the app sent.
    pub fn new(app_id: &str, home: &Path, start: Option<&Path>) -> FolderPicker {
        let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
        let file = start
            .and_then(|s| s.canonicalize().ok())
            .filter(|s| s.is_file() && s.starts_with(&home) && !hidden(s, &home));
        if let Some(file) = file {
            return FolderPicker {
                app_id: app_id.to_string(),
                label: String::new(),
                dir: file.parent().map(Path::to_path_buf).unwrap_or(home.clone()),
                home,
                dirs: vec![],
                file: Some(file),
                error: String::new(),
            };
        }
        let dir = start
            .and_then(|s| s.canonicalize().ok())
            .filter(|s| s.is_dir() && s.starts_with(&home) && !hidden(s, &home))
            .unwrap_or_else(|| home.clone());
        let dirs = list_dirs(&dir);
        FolderPicker {
            app_id: app_id.to_string(),
            label: String::new(),
            home,
            dir,
            dirs,
            file: None,
            error: String::new(),
        }
    }

    /// The app's name from its verified install, shown beside its id.
    pub fn with_label(mut self, label: &str) -> FolderPicker {
        self.label = label.chars().filter(|c| !c.is_control()).take(48).collect();
        self
    }

    /// Who is asking, as the picker words it: the verified name when present, else the id alone.
    pub fn who(&self) -> String {
        if self.label.is_empty() {
            self.app_id.clone()
        } else {
            self.label.clone()
        }
    }

    /// The current path as a breadcrumb relative to home: `Home`, or `Home > Dir > Sub`.
    pub fn breadcrumb(&self) -> String {
        let rel = self.dir.strip_prefix(&self.home).unwrap_or(Path::new(""));
        let parts: Vec<&str> = rel
            .components()
            .map(|c| c.as_os_str().to_str().unwrap_or(""))
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            word("home").to_string()
        } else {
            let mut b = word("home").to_string();
            for p in parts {
                b.push_str(" > ");
                b.push_str(p);
            }
            b
        }
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn dirs(&self) -> &[String] {
        &self.dirs
    }

    pub fn at_home(&self) -> bool {
        self.dir == self.home
    }

    fn go(&mut self, to: PathBuf) {
        // a link or a name with a separator in it never takes the picker out of home
        match to.canonicalize() {
            Ok(real)
                if real.is_dir() && real.starts_with(&self.home) && !hidden(&real, &self.home) =>
            {
                self.dirs = list_dirs(&real);
                self.dir = real;
                self.error.clear();
            }
            _ => self.error = "Choose a folder inside your home folder.".into(),
        }
    }

    pub fn open_row(&mut self, i: usize) {
        if let Some(name) = self.dirs.get(i).cloned() {
            if !name.contains('/') {
                self.go(self.dir.join(name));
            }
        }
    }

    pub fn up(&mut self) {
        if !self.at_home() {
            if let Some(p) = self.dir.parent() {
                self.go(p.to_path_buf());
            }
        }
    }

    pub fn home(&mut self) {
        self.go(self.home.clone());
    }

    /// The person pressed `hit`. Returns the folder and its token when that was Open and the token could be written.
    pub fn press(&mut self, hit: Hit, tokens_dir: &Path) -> Press {
        if let (Some(file), Hit::Open) = (self.file.clone(), hit) {
            return match mint(tokens_dir, &self.app_id, &file, token_seconds()) {
                Ok(token) => Press::Chosen { path: file, token },
                Err(e) => {
                    self.error = format!("Could not record your choice: {e}");
                    Press::Browsing
                }
            };
        }
        if self.file.is_some() && !matches!(hit, Hit::Cancel) {
            return Press::Browsing; // a yes or no: there is nowhere to go
        }
        match hit {
            Hit::Row(i) => self.open_row(i),
            Hit::Up => self.up(),
            Hit::Home => self.home(),
            Hit::Cancel => return Press::Cancelled,
            Hit::Open => match mint(tokens_dir, &self.app_id, &self.dir, token_seconds()) {
                Ok(token) => {
                    return Press::Chosen {
                        path: self.dir.clone(),
                        token,
                    }
                }
                Err(e) => self.error = format!("Could not record your choice: {e}"),
            },
        }
        Press::Browsing
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    Browsing,
    Cancelled,
    Chosen { path: PathBuf, token: String },
}

/// A hidden folder anywhere below home.
fn hidden(p: &Path, home: &Path) -> bool {
    p.strip_prefix(home)
        .map(|r| {
            r.components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        })
        .unwrap_or(true)
}

fn random_hex(bytes: usize) -> std::io::Result<String> {
    let mut b = vec![0u8; bytes];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Write the one-use token for `app_id` and `path` (the format `runtime/picker_token.py` spends): file `<id>.json` in
/// `dir` (mode 0700 made if need be), mode 0600, new (never over another). Returns the token: id (32 hex) then secret
/// (64 hex).
pub fn mint(dir: &Path, app_id: &str, path: &Path, ttl: u64) -> std::io::Result<String> {
    if app_id.is_empty() || !path.is_absolute() || ttl == 0 || ttl > TOKEN_MAX {
        return Err(std::io::Error::other("a token is for an app and a folder"));
    }
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let (id, secret) = (random_hex(16)?, random_hex(32)?);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let body = serde_json::json!({
        "app": app_id, "path": path.to_string_lossy(), "secret": secret,
        "issued": now, "expires": now + ttl as f64,
    });
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(format!("{id}.json")))?;
    f.write_all(body.to_string().as_bytes())?;
    Ok(format!("{id}{secret}"))
}

/// Where everything goes on an output of `w` x `h` physical pixels at scale `s`.
#[derive(Debug, Clone)]
pub struct Layout {
    pub panel: (i32, i32, i32, i32),
    pub rows: Vec<(usize, (i32, i32, i32, i32))>,
    pub buttons: Vec<(Hit, (i32, i32, i32, i32))>,
    pub list: (i32, i32, i32, i32),
    pub scale: f32,
    /// the output this was made for
    pub size: (u32, u32),
}

pub fn layout(p: &FolderPicker, w: u32, h: u32, scale: f32, first: usize) -> Layout {
    let s = scale.max(0.1);
    let pad = num("padding") * s;
    let pw = (num("panel_width") * s).min(w as f32 - 16.0 * s).max(64.0);
    let ph = (num("panel_height") * s).min(h as f32 - 16.0 * s).max(64.0);
    let px = ((w as f32 - pw) / 2.0).round() as i32;
    let py = ((h as f32 - ph) / 2.0).round() as i32;
    let (bh, bw, gap) = (
        (num("button_height") * s).round() as i32,
        (num("button_width") * s).round() as i32,
        (num("button_gap") * s).round() as i32,
    );
    let right = px + (pw - pad).round() as i32;
    let by = py + (ph - pad).round() as i32 - bh;
    let left = px + pad.round() as i32;
    let nav_w = (num("nav_width") * s).round() as i32;
    let head = (pad + 78.0 * s).round() as i32; // intro, app, folder path
    let nav_y = py + head;
    let mut buttons = vec![
        (Hit::Cancel, (right - 2 * bw - gap, by, bw, bh)),
        (Hit::Open, (right - bw, by, bw, bh)),
        (Hit::Home, (left, nav_y, nav_w, bh)),
    ];
    if p.file().is_some() {
        buttons.retain(|(b, _)| matches!(b, Hit::Open | Hit::Cancel));
    } else if !p.at_home() {
        buttons.push((Hit::Up, (left + nav_w + gap, nav_y, nav_w, bh)));
    }
    let list_y = nav_y + bh + gap;
    let list_h = (by - gap * 3 - list_y).max(0);
    let list = (left, list_y, right - left, list_h);
    let (rh, rg) = (
        (num("row_height") * s).round().max(1.0) as i32,
        (num("row_gap") * s).round() as i32,
    );
    let mut rows = vec![];
    let mut y = list_y;
    for i in first.min(p.dirs().len())..p.dirs().len() {
        if y + rh > list_y + list_h {
            break; // the rest are reached by typing into the platform's list later; the picker never draws outside itself
        }
        rows.push((i, (left, y, right - left, rh)));
        y += rh + rg;
    }
    Layout {
        panel: (px, py, pw as i32, ph as i32),
        rows,
        buttons,
        list,
        scale: s,
        size: (w, h),
    }
}

#[allow(clippy::too_many_arguments)]
fn put(
    px: &mut [u8],
    w: u32,
    h: u32,
    font: &ab_glyph::FontRef<'_>,
    s: f32,
    t: &str,
    x: i32,
    y: i32,
    size: f32,
    c: [u8; 3],
) {
    draw_aa_text(
        px,
        w,
        h,
        x.max(0) as u32,
        y.max(0) as u32,
        t,
        [c[0], c[1], c[2], 255],
        font,
        size * s,
    );
}

fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// What a press at (`x`, `y`) hits, if anything.
pub fn hit(l: &Layout, x: i32, y: i32) -> Option<Hit> {
    l.buttons
        .iter()
        .find(|(_, r)| inside(*r, x, y))
        .map(|(h, _)| *h)
        .or_else(|| {
            l.rows
                .iter()
                .find(|(_, r)| inside(*r, x, y))
                .map(|(i, _)| Hit::Row(*i))
        })
}

/// The picker on an otherwise finished frame (dimmed behind it by the caller, as the consent question).
pub fn draw(px: &mut [u8], w: u32, h: u32, p: &FolderPicker, l: &Layout, hover: Option<Hit>) {
    let s = l.scale;
    let rad = (num("radius") * s) as i32;
    let edge = s.max(1.0) as i32;
    let r = l.panel;
    fill_round(px, w, h, r, rad, colour("edge"));
    fill_round(
        px,
        w,
        h,
        (r.0 + edge, r.1 + edge, r.2 - 2 * edge, r.3 - 2 * edge),
        rad - edge,
        colour("panel"),
    );
    fill_round(
        px,
        w,
        h,
        (r.0 + rad, r.1 + edge, r.2 - 2 * rad, (3.0 * s) as i32),
        0,
        colour("strip"),
    );
    let font = inter_font();
    let pad = (num("padding") * s) as i32;
    let who = p.who();
    let wants = if p.file().is_some() {
        word("wants_file")
    } else {
        word("wants_folder")
    };
    let intro_line = format!("{who} {wants}");
    put(
        px,
        w,
        h,
        &font,
        s,
        &intro_line,
        r.0 + pad,
        r.1 + pad,
        15.0,
        colour("text"),
    );
    put(
        px,
        w,
        h,
        &font,
        s,
        &p.breadcrumb(),
        r.0 + pad,
        r.1 + pad + (26.0 * s) as i32,
        12.0,
        colour("muted"),
    );
    let brad = (num("button_radius") * s) as i32;
    let rrad = (num("row_radius") * s) as i32;
    for (i, rect) in &l.rows {
        if hover == Some(Hit::Row(*i)) {
            fill_round(px, w, h, *rect, rrad, colour("row_hot"));
        }
        put(
            px,
            w,
            h,
            &font,
            s,
            &p.dirs()[*i],
            rect.0 + (12.0 * s) as i32,
            rect.1 + (rect.3 as f32 / 2.0 - 8.0 * s) as i32,
            14.0,
            colour("text"),
        );
    }
    if p.dirs().is_empty() && p.file().is_none() {
        put(
            px,
            w,
            h,
            &font,
            s,
            word("empty"),
            l.list.0 + (12.0 * s) as i32,
            l.list.1 + (8.0 * s) as i32,
            14.0,
            colour("muted"),
        );
    }
    if !p.error.is_empty() {
        put(
            px,
            w,
            h,
            &font,
            s,
            &p.error,
            r.0 + pad,
            r.1 + r.3 - pad - (num("button_height") * s) as i32 - (22.0 * s) as i32,
            12.0,
            colour("error"),
        );
    }
    for (b, rect) in &l.buttons {
        let hot = hover == Some(*b);
        let (label, face, ink) = match b {
            Hit::Open => (
                word("open"),
                colour(if hot { "open_hot" } else { "open" }),
                colour("open_text"),
            ),
            Hit::Cancel => (
                word("cancel"),
                colour(if hot { "other_hot" } else { "other" }),
                colour("text"),
            ),
            Hit::Up => (
                word("up"),
                colour(if hot { "other_hot" } else { "other" }),
                colour("text"),
            ),
            _ => (
                word("home"),
                colour(if hot { "other_hot" } else { "other" }),
                colour("text"),
            ),
        };
        fill_round(px, w, h, *rect, brad, face);
        let size = 14.0 * s;
        let tw: f32 = label
            .chars()
            .map(|c| font.as_scaled(size).h_advance(font.glyph_id(c)))
            .sum();
        let th = font.as_scaled(size).height();
        draw_aa_text(
            px,
            w,
            h,
            (rect.0 as f32 + (rect.2 as f32 - tw) / 2.0).max(0.0) as u32,
            (rect.1 as f32 + (rect.3 as f32 - th) / 2.0).max(0.0) as u32,
            label,
            [ink[0], ink[1], ink[2], 255],
            &font,
            size,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sankasi-fp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn home(tag: &str) -> PathBuf {
        let h = tmp(&format!("home-{tag}")).canonicalize().unwrap();
        for d in ["Chosen/sub", "Sibling", ".hidden"] {
            std::fs::create_dir_all(h.join(d)).unwrap();
        }
        std::os::unix::fs::symlink("/etc", h.join("link")).unwrap();
        h
    }

    #[test]
    fn the_look_is_graphite_dark_with_the_10px_radius() {
        assert_eq!(look()["radius"], 10);
        assert_eq!(colour("panel"), [0x30, 0x31, 0x33]);
        assert_eq!(colour("edge"), [0x41, 0x42, 0x45]);
        assert_eq!(colour("text"), [0xF5, 0xF5, 0xF5]);
        assert!(token_seconds() <= TOKEN_MAX);
    }

    #[test]
    fn it_lists_folders_only_not_hidden_not_links() {
        let h = home("it_lists_folders_only_not_hidden_not_links");
        let p = FolderPicker::new("com.example.a", &h, None);
        assert_eq!(p.dirs(), ["Chosen", "Sibling"]);
        assert!(p.at_home());
    }

    #[test]
    fn it_never_leaves_home() {
        let h = home("it_never_leaves_home");
        let mut p = FolderPicker::new("com.example.a", &h, Some(Path::new("/etc")));
        assert_eq!(p.dir(), h, "a start outside home starts at home");
        p.up();
        assert_eq!(p.dir(), h, "up stops at home");
        p.go(h.join("link"));
        assert_eq!(p.dir(), h, "a link out of home is not followed");
        assert!(!p.error.is_empty());
        p.go(h.join(".hidden"));
        assert_eq!(p.dir(), h, "a hidden folder is not entered");
        p.open_row(0);
        assert_eq!(p.dir(), h.join("Chosen"));
        p.up();
        assert_eq!(p.dir(), h);
    }

    #[test]
    fn open_writes_a_token_for_this_app_and_exactly_this_folder() {
        let h = home("open_writes_a_token_for_this_app_and_exactly_this_folder");
        let td = tmp("tok-open_writes_a_token_for_this_app_and_exactly_this_folder").join("t");
        let mut p = FolderPicker::new("com.example.a", &h, None);
        assert_eq!(p.press(Hit::Row(0), &td), Press::Browsing);
        assert!(!td.exists(), "browsing writes nothing");
        let Press::Chosen { path, token } = p.press(Hit::Open, &td) else {
            panic!("Open chooses")
        };
        assert_eq!(path, h.join("Chosen"));
        assert_eq!(token.len(), 96);
        let f = td.join(format!("{}.json", &token[..32]));
        let body: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(body["app"], "com.example.a");
        assert_eq!(body["path"], h.join("Chosen").to_string_lossy().as_ref());
        assert_eq!(body["secret"], &token[32..]);
        let life = body["expires"].as_f64().unwrap() - body["issued"].as_f64().unwrap();
        assert!(life > 0.0 && life <= TOKEN_MAX as f64);
        assert_eq!(
            std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&td).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn a_file_is_a_yes_or_no_and_the_token_is_for_that_file() {
        let h = home("a_file_is_a_yes_or_no_and_the_token_is_for_that_file");
        let f = h.join("Chosen/in.txt");
        std::fs::write(&f, "x").unwrap();
        let td = tmp("tok-file").join("t");
        let mut p = FolderPicker::new("com.example.a", &h, Some(&f));
        assert_eq!(p.file(), Some(f.as_path()));
        assert!(layout(&p, 1280, 800, 1.0, 0).rows.is_empty());
        assert!(layout(&p, 1280, 800, 1.0, 0)
            .buttons
            .iter()
            .all(|(b, _)| matches!(b, Hit::Open | Hit::Cancel)));
        assert_eq!(p.press(Hit::Home, &td), Press::Browsing);
        assert_eq!(p.file(), Some(f.as_path()));
        let Press::Chosen { path, token } = p.press(Hit::Open, &td) else {
            panic!()
        };
        assert_eq!(path, f);
        let body: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(td.join(format!("{}.json", &token[..32]))).unwrap(),
        )
        .unwrap();
        assert_eq!(body["path"], f.to_string_lossy().as_ref());
        // a file outside home or a hidden one is no file to confirm: the picker starts at home
        let hid = h.join(".hidden/secret");
        std::fs::write(&hid, "x").unwrap();
        assert!(FolderPicker::new("a", &h, Some(&hid)).file().is_none());
        assert!(FolderPicker::new("a", &h, Some(Path::new("/etc/hostname")))
            .file()
            .is_none());
    }

    #[test]
    fn the_prompt_shows_the_friendly_name_and_a_breadcrumb() {
        let h = home("the_prompt_shows_the_friendly_name_and_a_breadcrumb");
        let f = h.join("Chosen/in.txt");
        std::fs::write(&f, "x").unwrap();
        let p = FolderPicker::new("org.sankasi.photos", &h, None).with_label("Photos");
        assert_eq!(
            p.who(),
            "Photos",
            "the friendly name alone, no app_id in parens"
        );
        assert_eq!(
            p.breadcrumb(),
            "Home",
            "at home the breadcrumb is just Home"
        );
        let sub = FolderPicker::new("org.sankasi.photos", &h, Some(h.join("Chosen").as_path()));
        assert_eq!(sub.breadcrumb(), "Home > Chosen");
        assert_eq!(
            FolderPicker::new("com.x.y", &h, None).who(),
            "com.x.y",
            "no verified name: the id alone"
        );
        // a name the request could carry is not trusted to be tidy: no control characters, a short length
        let p =
            FolderPicker::new("a.b", &h, None).with_label(&format!("Evil\n{}", "x".repeat(200)));
        assert!(!p.who().contains('\n') && p.label.chars().count() <= 48);
        // drawn: the named picker differs from the bare one (intro line includes the friendly name)
        let (w, hh) = (1280u32, 800u32);
        let mut named = vec![0u8; (w * hh * 4) as usize];
        let mut bare = named.clone();
        let q = FolderPicker::new("org.sankasi.photos", &h, None);
        let l = layout(&q, w, hh, 1.0, 0);
        draw(
            &mut named,
            w,
            hh,
            &FolderPicker::new("org.sankasi.photos", &h, None).with_label("Photos"),
            &l,
            None,
        );
        draw(&mut bare, w, hh, &q, &l, None);
        assert_ne!(named, bare);
    }

    #[test]
    fn cancel_writes_no_token() {
        let h = home("cancel_writes_no_token");
        let td = tmp("tok-cancel_writes_no_token").join("t");
        let mut p = FolderPicker::new("com.example.a", &h, None);
        assert_eq!(p.press(Hit::Cancel, &td), Press::Cancelled);
        assert!(!td.exists());
    }

    #[test]
    fn a_token_is_never_made_for_no_app_or_a_long_life() {
        let td = tmp("tok-a_token_is_never_made_for_no_app_or_a_long_life");
        assert!(mint(&td, "", Path::new("/a"), 60).is_err());
        assert!(mint(&td, "x", Path::new("a"), 60).is_err());
        assert!(mint(&td, "x", Path::new("/a"), TOKEN_MAX + 1).is_err());
        assert!(mint(&td, "x", Path::new("/a"), 0).is_err());
    }

    #[test]
    fn layout_sits_inside_the_screen_and_presses_hit_what_is_drawn() {
        let h = home("layout_sits_inside_the_screen_and_presses_hit_what_is_drawn");
        let mut p = FolderPicker::new("com.example.a", &h, None);
        for (w, hh, s) in [
            (1920u32, 1080u32, 1.0f32),
            (3840, 2160, 2.0),
            (640, 480, 1.0),
        ] {
            let l = layout(&p, w, hh, s, 0);
            let r = l.panel;
            assert!(
                r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= w as i32 && r.1 + r.3 <= hh as i32,
                "{w}x{hh}"
            );
            for b in l
                .buttons
                .iter()
                .map(|x| &x.1)
                .chain(l.rows.iter().map(|x| &x.1))
            {
                assert!(
                    b.0 >= r.0 && b.1 >= r.1 && b.0 + b.2 <= r.0 + r.2 && b.1 + b.3 <= r.1 + r.3
                );
            }
            for (b, rect) in &l.buttons {
                assert_eq!(hit(&l, rect.0 + rect.2 / 2, rect.1 + rect.3 / 2), Some(*b));
            }
            assert_eq!(hit(&l, 0, 0), None, "outside the panel hits nothing");
            let (i, rect) = l.rows[0];
            assert_eq!(hit(&l, rect.0 + 4, rect.1 + 4), Some(Hit::Row(i)));
        }
        p.open_row(0);
        assert!(
            layout(&p, 1920, 1080, 1.0, 0)
                .buttons
                .iter()
                .any(|(b, _)| *b == Hit::Up),
            "Up is offered below home"
        );
        assert!(
            !layout(&FolderPicker::new("a", &h, None), 1920, 1080, 1.0, 0)
                .buttons
                .iter()
                .any(|(b, _)| *b == Hit::Up)
        );
    }

    #[test]
    fn it_draws_a_panel_of_the_platform_colours() {
        let h = home("it_draws_a_panel_of_the_platform_colours");
        let p = FolderPicker::new("com.example.a", &h, None);
        let (w, hh) = (1280u32, 800u32);
        let mut px = vec![0u8; (w * hh * 4) as usize];
        let l = layout(&p, w, hh, 1.0, 0);
        draw(&mut px, w, hh, &p, &l, Some(Hit::Open));
        let at = |x: i32, y: i32| {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            [px[i], px[i + 1], px[i + 2]]
        };
        let r = l.panel;
        assert_eq!(at(r.0 + r.2 - 30, r.1 + 40), colour("panel"));
        let (_, open) = *l.buttons.iter().find(|(b, _)| *b == Hit::Open).unwrap();
        assert_eq!(at(open.0 + 3, open.1 + 3), colour("open_hot"));
        assert_eq!(at(r.0, r.1 + r.3 / 2), colour("edge"), "the edge");
        assert_eq!(
            at(r.0, r.1),
            [0, 0, 0],
            "the corner is rounded, not painted"
        );
    }

    /// The token this side writes is the one `runtime/picker_token.py` spends: once, for this app and this folder only.
    /// SB4: parked — requires runtime/picker_token.py from the monorepo (not carried over in the compositor split).
    #[test]
    #[ignore = "requires runtime/picker_token.py from monorepo (SB4)"]
    fn the_runtime_spends_the_token_this_side_wrote() {
        let h = home("the_runtime_spends_the_token_this_side_wrote");
        let td = tmp("tok-spend").join("t");
        let tok = mint(&td, "com.example.a", &h.join("Chosen"), 60).unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let run = |app: &str, path: &Path| {
            std::process::Command::new("python3")
                .current_dir(root)
                .env("SANKASI_PICKER_TOKENS_DIR", &td)
                .args(["-c", "import sys; from runtime import picker_token as p; p.spend(sys.argv[1], sys.argv[2], sys.argv[3])", app])
                .arg(path)
                .arg(&tok)
                .output()
        };
        let Ok(wrong) = run("com.example.b", &h.join("Chosen")) else {
            return; // no python on this host
        };
        assert!(!wrong.status.success(), "another app: refused");
        let again = run("com.example.a", &h.join("Chosen")).unwrap();
        assert!(!again.status.success(), "the wrong try spent it");
        let tok2 = mint(&td, "com.example.a", &h.join("Chosen"), 60).unwrap();
        let Ok(ok) = std::process::Command::new("python3")
            .current_dir(root)
            .env("SANKASI_PICKER_TOKENS_DIR", &td)
            .args(["-c", "import sys; from runtime import picker_token as p; p.spend(sys.argv[1], sys.argv[2], sys.argv[3])", "com.example.a"])
            .arg(h.join("Chosen"))
            .arg(&tok2)
            .output()
        else {
            return; // no python on this host
        };
        if !ok.status.success() {
            let stderr = String::from_utf8_lossy(&ok.stderr);
            if stderr.contains("ModuleNotFoundError") || stderr.contains("No module named") {
                return; // runtime module not available in this environment
            }
            panic!("spend failed: {}", stderr);
        }
    }
}
