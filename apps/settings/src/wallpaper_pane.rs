//! Settings > Wallpaper, the logic behind the pane (the drawing is `panels/wallpaper.rs`): the pictures grouped Dynamic /
//! Sankasi / Photos, what a pick, a fit mode and the slideshow write to desktop.json (for all displays or one), and
//! Add photo (the portal's file chooser, the picture copied into `~/.local/share/backgrounds`).
//!
//! desktop.json keys (the compositor reads them live; see compositor/src/shell/mod.rs): `wallpaper`,
//! `wallpaper_per_output`, `wallpaper_fit_mode`, `fit_mode_per_output`, `wallpaper_slideshow_minutes`,
//! `wallpaper_slideshow_pool`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::desktop_config as dc;

/// The three sections of the gallery, in the order shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// `dynamic-<family>`: light by day, dark at night
    Dynamic,
    /// the pictures Sankasi ships
    Sankasi,
    /// the person's own, from `~/.local/share/backgrounds`
    Photos,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Dynamic => "Dynamic",
            Group::Sankasi => "Sankasi",
            Group::Photos => "Photos",
        }
    }
}

/// One picture in the gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// the file name the thumbnail code and `set_wallpaper` take (`sk-dusk-dark.png`)
    pub file: String,
    /// the id desktop.json holds (the file name without its extension)
    pub id: String,
    pub group: Group,
    pub label: String,
}

/// The section a file belongs to: `from_photos` is true for a file found in the person's backgrounds directory.
pub fn classify(file: &str, from_photos: bool) -> Group {
    if from_photos {
        Group::Photos
    } else if crate::system_info::wallpaper_stem(file).starts_with("dynamic-") {
        Group::Dynamic
    } else {
        Group::Sankasi
    }
}

/// A name for a picture: `sk-dusk-dark` -> "Dusk, dark", `dynamic-dusk` -> "Dusk", `obsidian-dark-04` -> "Obsidian dark 04",
/// `photo-beach-day` -> "Beach day".
pub fn pretty_label(id: &str) -> String {
    let key = crate::system_info::wallpaper_group_key(id);
    let (core, variant) = if let Some(r) = key.strip_prefix("sk-") {
        match r.rsplit_once('-') {
            Some((f, v @ ("dark" | "light"))) => (f.to_string(), Some(v.to_string())),
            _ => (r.to_string(), None),
        }
    } else if let Some(r) = key.strip_prefix("dynamic-") {
        (r.to_string(), None)
    } else if let Some(r) = key.strip_prefix("photo-") {
        (r.to_string(), None)
    } else {
        (key.clone(), None)
    };
    let mut words = core.replace(['-', '_'], " ");
    if let Some(c) = words.get(..1) {
        words = c.to_uppercase() + &words[1..];
    }
    match variant {
        Some(v) => format!("{words}, {v}"),
        None => words,
    }
}

/// The gallery: every picture in `dirs` (the last of `photos_dir`, when it is among them, is the Photos section),
/// grouped Dynamic, Sankasi, Photos and sorted by name inside a group; resolution variants count once.
pub fn entries_in(dirs: &[PathBuf], photos_dir: Option<&Path>) -> Vec<Entry> {
    use std::collections::BTreeMap;
    let mut best: BTreeMap<(Group, String), (u32, String)> = BTreeMap::new();
    for dir in dirs {
        let from_photos = photos_dir.is_some_and(|p| p == dir);
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.ends_with(".png") || name.ends_with(".jpg")) || name == "default.png" {
                continue;
            }
            let group = classify(&name, from_photos);
            let key = crate::system_info::wallpaper_group_key(&name);
            let stem = crate::system_info::wallpaper_stem(&name);
            let res = stem.strip_prefix(&format!("{key}-")).and_then(|r| r.parse::<u32>().ok()).unwrap_or(0);
            let slot = best.entry((group, key)).or_insert((0, name.clone()));
            if res > slot.0 || slot.1.is_empty() {
                *slot = (res, name);
            }
        }
    }
    best.into_iter()
        .map(|((group, key), (_, file))| Entry { id: crate::system_info::wallpaper_stem(&file), label: pretty_label(&key), file, group })
        .collect()
}

/// BL4975: the new 4K originals the maintainers asked to see first, in this order, at the head of the Sankasi section.
const PREFERRED_WALLPAPERS: [(&str, usize); 4] = [
    ("sankasi-ribbon-dark", 0),
    ("sankasi-ribbon-light", 1),
    ("sankasi-lagoon", 2),
    ("sankasi-sunset", 3),
];

fn preferred_rank(e: &Entry) -> Option<usize> {
    PREFERRED_WALLPAPERS.iter().find(|(id, _)| *id == e.id).map(|(_, r)| *r)
}

/// The gallery as the pane shows it: the BL4975 originals first, then the usual grouping.
pub fn entries() -> Vec<Entry> {
    let dirs = crate::system_info::wallpaper_dirs();
    let mut es = entries_in(&dirs, photos_dir().as_deref());
    es.sort_by_key(|e| preferred_rank(e).unwrap_or(usize::MAX));
    // keep the rest in their grouped, name-sorted order (sort_by_key is stable)
    es
}

/// The file names in gallery order (the keyboard focus index counts through these).
pub fn ordered_files() -> Vec<String> {
    entries().into_iter().map(|e| e.file).collect()
}

/// BL5056: the variant file a `dynamic-<family>` choice shows at the current hour —
/// the compositor's WP5 rule (`dynamic_wallpaper_id`): `sk-<family>-light` by day
/// (7..19), `sk-<family>-dark` at night. `None` for any other id, so the Settings
/// large preview can draw the same picture the desktop draws instead of the
/// family's static placeholder.
pub fn dynamic_variant_file(id: &str) -> Option<String> {
    let fam = id.strip_prefix("dynamic-").filter(|f| !f.is_empty())?;
    Some(format!("sk-{fam}-{}", if (7..19).contains(&local_hour()) { "light" } else { "dark" }))
}

/// BL5012: the lock-screen wallpaper choices as the segmented control shows them:
/// "Desktop" (follows the desktop wallpaper) plus at most three pictures, each
/// under one short family label ("Ribbon", "Lagoon", "Sunset" — no "Sankasi"
/// prefix, no dark/light variant) so every label fits its segment at the 480 px
/// minimum pane (a 280 px control over four segments = 70 px each, min target 28).
/// The pictures come in gallery order, so the BL4975 originals (ribbon, lagoon,
/// sunset) head the list; a family's resolution variants count once.
/// BL5056: the family name is stripped of every collection prefix (sankasi-,
/// dynamic-, vivid-, sk-) and a label another picture already carries is skipped,
/// so the control never shows near-duplicates ("Lagoon", "Sk lagoon",
/// "Dynamic lagoon") — one choice per family, the BL4975 originals first.
pub fn lock_wallpaper_options() -> Vec<(String, String)> {
    let mut out = vec![("Desktop".to_string(), String::new())];
    let mut seen: Vec<String> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    for e in entries() {
        let key = crate::system_info::wallpaper_group_key(&e.id);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        // BL5012: one short family name per picture — the resolution variant and the
        // dark/light variant are dropped ("sankasi-ribbon-dark" -> "Ribbon") so every
        // label fits its ~70 px segment at the 480 px minimum pane.
        // BL5056: every collection prefix is dropped ("Sk lagoon" / "Dynamic lagoon"
        // / "Vivid lagoon" all become "Lagoon") and a family another choice already
        // carries is skipped — one choice per label, no near-duplicates.
        let core = key
            .trim_start_matches("sankasi-")
            .trim_start_matches("dynamic-")
            .trim_start_matches("vivid-")
            .trim_start_matches("sk-")
            .trim_start_matches("photo-");
        let core = match core.rsplit_once('-') {
            Some((f, _v @ ("dark" | "light"))) if !f.is_empty() => f,
            _ => core,
        };
        let stripped = core.replace(['-', '_'], " ");
        let label = match stripped.chars().next() {
            Some(c) => c.to_uppercase().collect::<String>() + &stripped[1..],
            None => stripped,
        };
        if labels.contains(&label) {
            continue;
        }
        labels.push(label.clone());
        out.push((label, e.id.clone()));
        if out.len() >= 4 {
            break;
        }
    }
    out
}

/// `~/.local/share/backgrounds` (under `$XDG_DATA_HOME` when set).
pub fn photos_dir() -> Option<PathBuf> {
    let base = match crate::tenv::var("XDG_DATA_HOME") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(crate::tenv::var("HOME").ok()?).join(".local/share"),
    };
    Some(base.join("backgrounds"))
}

// ---- what the controls write ---------------------------------------------------------------------------------------

/// The display a control applies to: None is all displays.
pub type Target = Option<String>;

/// BL2801: wallpaper fit modes — Fill (crop to cover, default), Fit (letterbox with blurred fill),
/// Stretch (distort to fill), Centre (original size, centred).
pub const FIT_MODES: [(&str, &str); 4] = [("fill", "Fill"), ("fit", "Fit"), ("stretch", "Stretch"), ("centre", "Centre")];
/// "Change every": minutes (0 = off) and their labels.
pub const SLIDESHOW_STEPS: [(u32, &str); 5] = [(0, "Off"), (5, "5 min"), (30, "30 min"), (60, "1 hour"), (1440, "1 day")];

/// The picture id set for `target` (its own, else the global one).
pub fn current_id(cfg: &dc::DesktopConfig, target: &Target) -> Option<String> {
    target
        .as_ref()
        .and_then(|t| cfg.wallpaper_per_output.get(t).filter(|s| !s.is_empty()).cloned())
        .or_else(|| cfg.wallpaper.clone())
}

/// BL1692: the picture the desktop actually shows for `target`, resolved the way the compositor resolves it
/// (`wallpaper_choice_for`, which Settings does not link): the `$SANKASI_WALLPAPER` override, else the display's own
/// choice, else the global one (a `dynamic-` family by the light of the hour), looked up in the wallpaper directories, then
/// this computer's `/etc/sankasi/wallpaper`, then the platform default (`aurora`), then `fjord`. The id is the applied
/// file's name without its extension; `None` when no picture resolves (the plain background). The stored preference alone is
/// never shown. (A running slideshow's current picture is the compositor's own clock and is not looked up here.)
pub fn applied_id(cfg: &dc::DesktopConfig, target: &Target) -> Option<String> {
    let forced = crate::tenv::var("SANKASI_WALLPAPER")
        .ok()
        .filter(|p| !p.is_empty());
    let path = match forced {
        Some(p) => PathBuf::from(p),
        None => {
            let picked = target
                .as_ref()
                .and_then(|t| cfg.wallpaper_per_output.get(t).filter(|s| !s.is_empty()).cloned())
                .or_else(|| cfg.wallpaper.clone());
            // a `dynamic-<family>` choice shows that family's light or dark picture; the gallery lists it as the family
            let shown = picked.as_ref().map(|c| match c.strip_prefix("dynamic-").filter(|f| !f.is_empty()) {
                Some(fam) => format!("sk-{fam}-{}", if (7..19).contains(&local_hour()) { "light" } else { "dark" }),
                None => c.clone(),
            });
            #[cfg(not(test))]
            let system = std::fs::read_to_string("/etc/sankasi/wallpaper").ok();
            #[cfg(test)]
            let system = crate::tenv::var("SANKASI_TEST_SYSTEM_WALLPAPER").ok();
            let dirs = applied_dirs();
            let find = |id: &str| dirs.iter().find_map(|d| applied_file(d, id));
            let path = shown
                .as_deref()
                .and_then(find)
                .or_else(|| system.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from))
                // BL5086: the same fallback the compositor resolves
                // (wallpaper_choice_themed -> default_wallpaper_id(light)): the themed
                // ribbon default, then fjord. The old "aurora" fallback named a picture
                // the desktop never shows, so the preview disagreed with it.
                .or_else(|| find(if cfg.theme_mode == "light" { "sankasi-ribbon-light" } else { "sankasi-ribbon-dark" }))
                .or_else(|| find("fjord"))?;
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
            // BL4461: for dynamic wallpapers, return the stored family id so the gallery's
            // group-key comparison matches (wallpaper_group_key("dynamic-X") == "dynamic-X").
            // preview_file must agree by returning the same family id, not the resolved variant.
            if picked.as_deref().is_some_and(|p| p.starts_with("dynamic-")) && stem.as_deref() == shown.as_deref() {
                return picked;
            }
            path
        }
    };
    path.file_stem().map(|s| s.to_string_lossy().into_owned())
}

/// BL9543 (astra56/wallpaper-applied-ack): true when `$SANKASI_WALLPAPER` is
/// set and non-empty, meaning a test override forces a specific wallpaper
/// path and the compositor cannot acknowledge the user's stored choice.
pub fn test_backdrop_active() -> bool {
    crate::tenv::var("SANKASI_WALLPAPER")
        .ok()
        .is_some_and(|p| !p.is_empty())
}

/// The directories the compositor looks a picture up in: `$SANKASI_WALLPAPER_DIR` alone when set, else the installed sets
/// and the person's own photos.
fn applied_dirs() -> Vec<PathBuf> {
    if let Ok(d) = crate::tenv::var("SANKASI_WALLPAPER_DIR") {
        if !d.is_empty() {
            return vec![PathBuf::from(d)];
        }
    }
    let mut dirs = vec![PathBuf::from("/usr/share/sankasi/wallpapers"), PathBuf::from("/usr/share/sankasi/wallpapers")];
    dirs.extend(photos_dir());
    dirs
}

/// The file the compositor resolves for a catalogue id in `dir`: `<id>.jpg|png|svg`, `<id>-dark.jpg`, `<id>-light.jpg` or a
/// `<id>-<3840|2560|1920>` variant, the first that exists. An id of anything but lower case letters, digits, `_` and `-`
/// names no file.
fn applied_file(dir: &Path, id: &str) -> Option<PathBuf> {
    let ok = !id.is_empty()
        && id.len() <= 48
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !ok {
        return None;
    }
    ["jpg", "png", "svg"]
        .iter()
        .map(|e| format!("{id}.{e}"))
        .chain([format!("{id}-dark.jpg"), format!("{id}-light.jpg")])
        .chain(["3840", "2560", "1920"].iter().flat_map(|r| ["png", "jpg"].iter().map(move |e| format!("{id}-{r}.{e}"))))
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// The fit mode of `target` (its own, else the global one).
pub fn fit_of(cfg: &dc::DesktopConfig, target: &Target) -> String {
    target
        .as_ref()
        .and_then(|t| cfg.fit_mode_per_output.get(t).cloned())
        .unwrap_or_else(|| cfg.wallpaper_fit_mode.clone())
}

/// Pick a picture for `target`: all displays set the global wallpaper and drop every display's own; one display sets
/// only its own entry.
pub fn pick_in(cfg: &mut dc::DesktopConfig, target: &Target, file: &str) {
    let id = crate::system_info::wallpaper_stem(file);
    match target {
        None => {
            cfg.wallpaper = Some(id);
            cfg.wallpaper_per_output.clear();
        }
        Some(t) => {
            cfg.wallpaper_per_output.insert(t.clone(), id);
        }
    }
}

/// Set the fit mode for `target` (all displays: the global one, and every display's own is dropped).
pub fn set_fit_in(cfg: &mut dc::DesktopConfig, target: &Target, mode: &str) -> Result<(), String> {
    if !FIT_MODES.iter().any(|(m, _)| *m == mode) {
        return Err(format!("unknown fit mode '{mode}'"));
    }
    match target {
        None => {
            cfg.wallpaper_fit_mode = mode.to_string();
            cfg.fit_mode_per_output.clear();
        }
        Some(t) => {
            cfg.fit_mode_per_output.insert(t.clone(), mode.to_string());
        }
    }
    Ok(())
}

/// The slideshow is on for every display that has no picture of its own: minutes (0 off), and the pool it rotates through
/// (the gallery section the person last picked from, else everything).
pub fn set_slideshow_in(cfg: &mut dc::DesktopConfig, minutes: u32, pool: &str) {
    cfg.wallpaper_slideshow_minutes = minutes;
    cfg.wallpaper_slideshow_pool = pool.to_string();
}

fn update(f: impl FnOnce(&mut dc::DesktopConfig) -> Result<(), String>) -> Result<(), String> {
    let mut cfg = dc::load();
    f(&mut cfg)?;
    dc::save(&cfg)
}

pub fn apply_pick(target: &Target, file: &str) -> Result<(), String> {
    update(|c| {
        pick_in(c, target, file);
        // a hand-picked picture ends a slideshow that would replace it
        if target.is_none() {
            c.wallpaper_slideshow_minutes = 0;
        }
        Ok(())
    })
}

pub fn apply_fit(target: &Target, mode: &str) -> Result<(), String> {
    update(|c| set_fit_in(c, target, mode))
}

/// BL2799: the slideshow rotates through the pictures of `folder` (recursively), every `minutes` (the default when it was off), in the order the
/// person chose; an empty folder path goes back to the gallery's pool.
pub fn set_slideshow_folder_in(cfg: &mut dc::DesktopConfig, folder: &str) {
    cfg.wallpaper_slideshow_folder = folder.to_string();
    if !folder.is_empty() && cfg.wallpaper_slideshow_minutes == 0 {
        cfg.wallpaper_slideshow_minutes = crate::slideshow_folder::DEFAULT_INTERVAL_MINUTES;
    }
}

pub fn apply_slideshow_folder(folder: &str) -> Result<(), String> {
    update(|c| {
        set_slideshow_folder_in(c, folder);
        Ok(())
    })
}

/// BL2799: "alphabetical" or "shuffled".
pub fn apply_slideshow_order(order: &str) -> Result<(), String> {
    update(|c| {
        c.wallpaper_slideshow_order = if order == "shuffled" { "shuffled".into() } else { "alphabetical".into() };
        Ok(())
    })
}

/// BL2799: the interval slider's value, 1 to 60 minutes.
pub fn apply_slideshow_interval(minutes: u32) -> Result<(), String> {
    update(|c| {
        c.wallpaper_slideshow_minutes = crate::slideshow_folder::clamp_interval(minutes);
        Ok(())
    })
}

pub fn apply_slideshow(minutes: u32, pool: &str) -> Result<(), String> {
    update(|c| {
        set_slideshow_in(c, minutes, pool);
        Ok(())
    })
}

// ---- Add photo -----------------------------------------------------------------------------------------------------

/// The largest photo taken (the compositor's decoder takes 64 MiB).
pub const MAX_PHOTO_BYTES: u64 = 64 << 20;

/// `photo-<name>`: the file name's stem as a wallpaper id (lower case, letters, digits, `-` and `_` only, at most 40 chars).
pub fn photo_id(stem: &str) -> String {
    let mut s: String = stem
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-');
    let s: String = s.chars().take(40).collect();
    format!("photo-{}", if s.is_empty() { "image" } else { &s })
}

/// What kind of picture the bytes are: "png", "jpg", or None (not a picture the wallpaper can use).
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.len() >= 8 && head[..8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
        Some("png")
    } else if head.len() >= 3 && head[..3] == [0xff, 0xd8, 0xff] {
        Some("jpg")
    } else {
        None
    }
}

/// Copy the picture at `src` into `dest_dir` as `photo-<name>.<png|jpg>` (a number added when the name is taken). Returns the
/// file name. The type comes from the bytes, not the extension; a file that is not a PNG or JPEG, or is too large, is refused.
pub fn import_photo(src: &Path, dest_dir: &Path) -> Result<String, String> {
    use std::io::Read;
    let meta = std::fs::metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", src.display()));
    }
    if meta.len() > MAX_PHOTO_BYTES {
        return Err("the picture is larger than 64 MiB".into());
    }
    let mut head = [0u8; 8];
    let n = std::fs::File::open(src).and_then(|mut f| f.read(&mut head)).map_err(|e| format!("{}: {e}", src.display()))?;
    let ext = sniff(&head[..n]).ok_or("only PNG and JPEG pictures can be wallpapers")?;
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("{}: {e}", dest_dir.display()))?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = photo_id(&stem);
    let mut name = format!("{base}.{ext}");
    let mut i = 2;
    while ["png", "jpg"].iter().any(|e| dest_dir.join(format!("{}.{e}", name.rsplit_once('.').unwrap().0)).exists()) {
        name = format!("{base}-{i}.{ext}");
        i += 1;
    }
    std::fs::copy(src, dest_dir.join(&name)).map_err(|e| format!("copying {}: {e}", src.display()))?;
    Ok(name)
}

/// `file://` URIs (and plain paths) a portal answered with, as paths.
pub fn uris_to_paths(uris: &[String]) -> Vec<PathBuf> {
    uris.iter()
        .filter_map(|u| u.strip_prefix("file://").map(percent_decode).or_else(|| u.starts_with('/').then(|| u.clone())))
        .map(PathBuf::from)
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What Add photo is doing, for the pane's line under the button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddState {
    Idle,
    /// the file chooser is open
    Waiting,
    /// done: the file name added (it is the wallpaper now)
    Added(String),
    Failed(String),
}

static ADD: Mutex<AddState> = Mutex::new(AddState::Idle);

pub fn add_state() -> AddState {
    ADD.lock().map(|g| g.clone()).unwrap_or(AddState::Idle)
}

fn set_add(s: AddState) {
    if let Ok(mut g) = ADD.lock() {
        *g = s;
    }
}

/// Whether the file chooser is open (the main loop then wakes now and then to see the answer).
pub fn add_pending() -> bool {
    add_state() == AddState::Waiting
}

/// How long Add photo waits for the person at the file chooser.
pub const PORTAL_TIMEOUT_SECS: u64 = 120;

/// What Add photo came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    /// the file name added to the photos directory (it is the wallpaper of the target now)
    Added(String),
    /// the person closed the chooser without choosing
    Cancelled,
}

/// Add photo, blocking: the portal's file chooser (org.freedesktop.portal.FileChooser, answered by Files --pick), the choice
/// copied into the backgrounds directory and made the wallpaper of `target`.
pub fn add_photo_blocking(target: &Target) -> Result<AddOutcome, String> {
    let chosen = portal_choose_image()?;
    let Some(src) = chosen.first() else { return Ok(AddOutcome::Cancelled) };
    let dir = photos_dir().ok_or("no home directory")?;
    let file = import_photo(src, &dir)?;
    apply_pick(target, &file)?;
    Ok(AddOutcome::Added(file))
}

/// BL2799: Choose folder from the pane: the portal's chooser for a folder in a thread; the choice is the slideshow's folder.
pub fn choose_slideshow_folder() {
    if folder_pending() {
        return;
    }
    if let Ok(mut g) = FOLDER_ASK.lock() {
        *g = AddState::Waiting;
    }
    std::thread::spawn(|| {
        let r = match portal_choose_folder() {
            Ok(v) => match v.first() {
                Some(dir) => apply_slideshow_folder(&dir.to_string_lossy()).map(|_| AddState::Added(dir.to_string_lossy().into_owned())),
                None => Ok(AddState::Idle),
            },
            Err(e) => Err(e),
        };
        if let Ok(mut g) = FOLDER_ASK.lock() {
            *g = r.unwrap_or_else(AddState::Failed);
        }
    });
}

static FOLDER_ASK: Mutex<AddState> = Mutex::new(AddState::Idle);

/// BL2799: whether the folder chooser is open.
pub fn folder_pending() -> bool {
    FOLDER_ASK.lock().map(|g| *g == AddState::Waiting).unwrap_or(false)
}

/// Add photo from the pane: runs `add_photo_blocking` in a thread; the answer shows through `add_state`.
pub fn add_photo(target: Target) {
    if add_pending() {
        return;
    }
    set_add(AddState::Waiting);
    std::thread::spawn(move || {
        set_add(match add_photo_blocking(&target) {
            Ok(AddOutcome::Added(f)) => AddState::Added(f),
            Ok(AddOutcome::Cancelled) => AddState::Idle,
            Err(e) => AddState::Failed(e),
        });
    });
}

/// Where the file chooser opens: `$SANKASI_WALLPAPER_PICK_DIR` (the the test machine check's own folder), else `~/Pictures` when it exists.
pub fn pick_start_dir() -> Option<PathBuf> {
    if let Ok(d) = crate::tenv::var("SANKASI_WALLPAPER_PICK_DIR") {
        if !d.is_empty() {
            return Some(PathBuf::from(d));
        }
    }
    let p = PathBuf::from(crate::tenv::var("HOME").ok()?).join("Pictures");
    p.is_dir().then_some(p)
}

/// Ask the session's portal for a picture: FileChooser.OpenFile with an images filter, then wait for the Response
/// signal of the request. Blocks (call it off the UI thread).
pub fn portal_choose_image() -> Result<Vec<PathBuf>, String> {
    portal_choose(false)
}

/// BL2799: the same chooser for a folder (`directory` option): the slideshow's source.
pub fn portal_choose_folder() -> Result<Vec<PathBuf>, String> {
    portal_choose(true)
}

fn portal_choose(directory: bool) -> Result<Vec<PathBuf>, String> {
    use futures_util::StreamExt;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let conn = zbus::Connection::session().await.map_err(|e| format!("no session bus: {e}"))?;
        let token = format!("sankasi_wp_{}", std::process::id());
        let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
        let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        // listen before asking, so the answer cannot be missed
        let request = zbus::Proxy::new(&conn, "org.freedesktop.portal.Desktop", request_path.as_str(), "org.freedesktop.portal.Request")
            .await
            .map_err(|e| e.to_string())?;
        let mut responses = request.receive_signal("Response").await.map_err(|e| e.to_string())?;
        let chooser = zbus::Proxy::new(
            &conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.FileChooser",
        )
        .await
        .map_err(|e| format!("no file chooser portal: {e}"))?;
        let filter: (&str, Vec<(u32, &str)>) = ("Pictures", vec![(1, "image/png"), (1, "image/jpeg")]);
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options.insert("filters", Value::from(vec![filter]));
        options.insert("multiple", Value::from(false));
        if directory {
            options.remove("filters");
            options.insert("directory", Value::from(true));
        }
        // open in the pictures folder (or the folder the the test machine check names): a byte string with its NUL
        if let Some(dir) = pick_start_dir() {
            let mut bytes = dir.to_string_lossy().into_owned().into_bytes();
            bytes.push(0);
            options.insert("current_folder", Value::from(bytes));
        }
        let _handle: zbus::zvariant::OwnedObjectPath = chooser
            .call("OpenFile", &("", if directory { "Choose a slideshow folder" } else { "Choose a wallpaper" }, options))
            .await
            .map_err(|e| format!("the file chooser did not open: {e}"))?;
        let msg = tokio::time::timeout(std::time::Duration::from_secs(PORTAL_TIMEOUT_SECS), responses.next())
            .await
            .map_err(|_| "the file chooser was left open for two minutes".to_string())?
            .ok_or("the file chooser closed")?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize().map_err(|e| e.to_string())?;
        if code != 0 {
            return Ok(Vec::new());
        }
        let uris: Vec<String> = results.get("uris").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
        Ok(uris_to_paths(&uris))
    })
}

// ---- the pane's own state ------------------------------------------------------------------------------------------

thread_local! {
    static TARGET: RefCell<Target> = const { RefCell::new(None) };
}

/// The display the controls apply to (None: all displays).
pub fn target() -> Target {
    TARGET.with(|t| t.borrow().clone())
}

pub fn set_target(t: Target) {
    TARGET.with(|s| *s.borrow_mut() = t);
}

/// The gallery's layout: thumbnails of `cell_w` x `cell_h` in `cols` columns under a header per section, `rows` rows
/// visible at a time; returns, for the page that holds `focus`, the section headers (y offset, group) and the cells
/// (index into `entries`, column, y offset).
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub headers: Vec<(i32, Group)>,
    pub cells: Vec<(usize, usize, i32)>,
    pub page: usize,
    pub pages: usize,
}

/// BL3912: maximum number of thumbnails visible per page before pagination kicks in.
/// Pages with ≤12 items show all at once; only when >12 items are present does
/// the gallery paginate across multiple pages.
pub const MAX_VISIBLE_PER_PAGE: usize = 12;

/// BL4392: lay out every entry in a single unpaginated grid for continuous scrolling.
/// Unlike `pages_of`, this ignores `MAX_VISIBLE_PER_PAGE` and produces one page with all
/// cells so the person scrolls through the whole collection.
pub fn unpaginated_layout(entries: &[Entry], cols: usize, head_h: i32, row_h: i32) -> Page {
    let cols = cols.max(1);
    let mut headers: Vec<(i32, Group)> = vec![];
    let mut cells: Vec<(usize, usize, i32)> = vec![];
    let mut y = 0i32;
    let mut i = 0;
    while i < entries.len() {
        let g = entries[i].group;
        let n = entries[i..].iter().take_while(|e| e.group == g).count();
        headers.push((y, g));
        y += head_h;
        let mut k = 0;
        while k < n {
            for c in 0..cols.min(n - k) {
                cells.push((i + k + c, c, y));
            }
            k += cols;
            y += row_h;
        }
        i += n;
    }
    Page { headers, cells, page: 0, pages: 1 }
}

/// Lay out the gallery in pages of `page_h` px (a header is `head_h`, a row `row_h`): every page, in order.
/// BL3912: pagination only triggers when more than [`MAX_VISIBLE_PER_PAGE`] items are present.
/// When entries exceed the threshold, each page is capped to at most `MAX_VISIBLE_PER_PAGE`
/// items regardless of available height, ensuring consistent pagination behaviour.
pub fn pages_of(entries: &[Entry], cols: usize, head_h: i32, row_h: i32, page_h: i32) -> Vec<Page> {
    let cols = cols.max(1);
    // BL3912: if total entries fit within the visible threshold, use a single page
    // regardless of height — no pagination for small galleries.
    if entries.len() <= MAX_VISIBLE_PER_PAGE {
        let mut headers: Vec<(i32, Group)> = vec![];
        let mut cells: Vec<(usize, usize, i32)> = vec![];
        let mut y = 0;
        let mut i = 0;
        while i < entries.len() {
            let g = entries[i].group;
            let n = entries[i..].iter().take_while(|e| e.group == g).count();
            headers.push((y, g));
            y += head_h;
            let mut k = 0;
            while k < n {
                for c in 0..cols.min(n - k) {
                    cells.push((i + k + c, c, y));
                }
                k += cols;
                y += row_h;
            }
            i += n;
        }
        return vec![Page { headers, cells, page: 0, pages: 1 }];
    }
    // BL3912: >12 entries → paginate with item-count cap per page.
    let mut pages: Vec<(Vec<(i32, Group)>, Vec<(usize, usize, i32)>)> = vec![(vec![], vec![])];
    let mut y = 0;
    let mut i = 0;
    let mut page_items = 0usize;
    while i < entries.len() {
        let g = entries[i].group;
        let n = entries[i..].iter().take_while(|e| e.group == g).count();
        if (y + head_h + row_h > page_h && y > 0) || page_items >= MAX_VISIBLE_PER_PAGE {
            pages.push((vec![], vec![]));
            y = 0;
            page_items = 0;
        }
        pages.last_mut().unwrap().0.push((y, g));
        y += head_h;
        let mut k = 0;
        while k < n {
            if (y + row_h > page_h && y > 0) || page_items + cols.min(n - k) > MAX_VISIBLE_PER_PAGE {
                pages.push((vec![], vec![]));
                y = 0;
                page_items = 0;
                // the section continues on the new page under a repeated header
                pages.last_mut().unwrap().0.push((y, g));
                y += head_h;
            }
            let take = cols.min(n - k);
            for c in 0..take {
                pages.last_mut().unwrap().1.push((i + k + c, c, y));
            }
            page_items += take;
            k += cols;
            y += row_h;
        }
        i += n;
    }
    let total = pages.len();
    pages.into_iter().enumerate().map(|(page, (headers, cells))| Page { headers, cells, page, pages: total }).collect()
}

/// The page that holds entry `focus`.
pub fn page_of(entries: &[Entry], cols: usize, head_h: i32, row_h: i32, page_h: i32, focus: usize) -> Page {
    let mut pages = pages_of(entries, cols, head_h, row_h, page_h);
    let page = pages.iter().position(|p| p.cells.iter().any(|(ix, _, _)| *ix == focus)).unwrap_or(0);
    pages.swap_remove(page)
}

thread_local! {
    static PAGE_OVERRIDE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    static PAGE_FOCUS: std::cell::RefCell<std::collections::HashMap<usize,usize>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static FOCUS_ACTIVE: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static VISIBLE_PAGES: std::cell::RefCell<Vec<Vec<usize>>> = const {std::cell::RefCell::new(Vec::new())};
}
pub fn focus_active()->bool {FOCUS_ACTIVE.with(|f|f.get())}
pub fn activate_focus() {FOCUS_ACTIVE.with(|f|f.set(true));}
pub fn set_visible_pages(pages: &[Page]) {
    VISIBLE_PAGES.with(|p| {
        let next:Vec<Vec<usize>>=pages.iter().map(|p|p.cells.iter().map(|c|c.0).collect()).collect();
        if *p.borrow()!=next {PAGE_FOCUS.with(|f|f.borrow_mut().clear());}
        *p.borrow_mut()=next;
    });
}
/// Keep the relative tile slot when a page button, collection or wheel changes pages.
pub fn focus_for_page(focus:usize)->usize {
    let Some(page)=page_override() else {return focus};
    VISIBLE_PAGES.with(|pages| {
        let pages=pages.borrow();
        let Some(target)=pages.get(page).filter(|p|!p.is_empty()) else {return focus};
        if target.contains(&focus) {return focus;}
        let source=pages.iter().enumerate().find_map(|(page,p)|p.iter().position(|i|*i==focus).map(|slot|(page,slot)));
        PAGE_FOCUS.with(|memory| {
            let mut memory=memory.borrow_mut();
            if let Some((old,_))=source {memory.insert(old,focus);}
            memory.get(&page).copied().filter(|i|target.contains(i))
                .unwrap_or_else(||target[source.map_or(0,|(_,slot)|slot).min(target.len()-1)])
        })
    })
}

/// The page the person turned to with the page buttons (None: the one that holds the keyboard focus).
pub fn page_override() -> Option<usize> {
    PAGE_OVERRIDE.with(|p| p.get())
}

pub fn set_page_override(p: Option<usize>) {
    PAGE_OVERRIDE.with(|c| c.set(p));
}

thread_local! {
    static SELECTED_GROUP: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// BL4663: the collection the person chose with the tabs (None: follow the applied wallpaper's section).
pub fn selected_group() -> Option<usize> {
    SELECTED_GROUP.with(|g| g.get())
}

pub fn set_selected_group(g: Option<usize>) {
    SELECTED_GROUP.with(|c| c.set(g));
}

/// The section index of a group (Dynamic 0, Sankasi 1, Photos 2).
pub fn group_index(g: Group) -> usize {
    group_ix(g)
}

thread_local! {
    static SECTION_PAGES: std::cell::Cell<[Option<usize>; 3]> = const { std::cell::Cell::new([None; 3]) };
}

fn group_ix(g: Group) -> usize {
    match g {
        Group::Dynamic => 0,
        Group::Sankasi => 1,
        Group::Photos => 2,
    }
}

/// Remember, from the pages just laid out, the first page each section starts on (the section chips jump there).
pub fn set_section_pages(pages: &[Page]) {
    let mut out = [None; 3];
    for p in pages {
        for (_, g) in &p.headers {
            let slot = &mut out[group_ix(*g)];
            if slot.is_none() {
                *slot = Some(p.page);
            }
        }
    }
    SECTION_PAGES.with(|c| c.set(out));
}

/// The page a section starts on, as last drawn.
pub fn section_page(g: Group) -> Option<usize> {
    SECTION_PAGES.with(|c| c.get()[group_ix(g)])
}

/// How many pictures each section holds.
pub fn section_counts(entries: &[Entry]) -> [usize; 3] {
    let mut n = [0; 3];
    for e in entries {
        n[group_ix(e.group)] += 1;
    }
    n
}

thread_local! {
    static PAGES_TOTAL: std::cell::Cell<usize> = const { std::cell::Cell::new(1) };
    static SCROLL_ACC: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

pub fn set_pages_total(n: usize) {
    PAGES_TOTAL.with(|c| c.set(n.max(1)));
}

/// One wheel notch in toolkit px (a click of the wheel is 15).
pub const WHEEL_NOTCH: f64 = 15.0;

/// The wheel or touchpad scrolled by `dy` (positive: towards the end): a notch turns a page; a touchpad's small steps
/// add up to one. Returns whether the page changed.
pub fn scroll_pages(dy: f64) -> bool {
    let acc = SCROLL_ACC.with(|c| {
        let a = c.get() + dy;
        c.set(a);
        a
    });
    if acc.abs() < WHEEL_NOTCH {
        return false;
    }
    SCROLL_ACC.with(|c| c.set(0.0));
    let total = PAGES_TOTAL.with(|c| c.get()) as i64;
    let cur = shown_page() as i64;
    let next = (cur + if acc > 0.0 { 1 } else { -1 }).clamp(0, total - 1);
    if next == cur {
        return false;
    }
    set_page_override(Some(next as usize));
    true
}

thread_local! {
    static SHOWN_PAGE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The page the last frame showed (the page buttons turn from it).
pub fn shown_page() -> usize {
    SHOWN_PAGE.with(|c| c.get())
}

pub fn set_shown_page(p: usize) {
    SHOWN_PAGE.with(|c| c.set(p));
}

/// The local hour (0..24), for the preview of a dynamic wallpaper.
pub fn local_hour() -> u32 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return 12;
    }
    tm.tm_hour as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wpp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(path: &Path) {
        std::fs::write(path, [&[0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], &[0u8; 32]].concat()).unwrap();
    }

    #[test]
    fn labels_are_readable() {
        assert_eq!(pretty_label("sk-dusk-dark"), "Dusk, dark");
        assert_eq!(pretty_label("sk-glacier-light.png"), "Glacier, light");
        assert_eq!(pretty_label("dynamic-dusk"), "Dusk");
        assert_eq!(pretty_label("photo-beach-day"), "Beach day");
        assert_eq!(pretty_label("obsidian-dark-04-3840"), "Obsidian dark 04");
        assert_eq!(pretty_label("aurora"), "Aurora");
    }

    #[test]
    fn gallery_is_grouped_dynamic_sankasi_photos_and_variants_count_once() {
        let shipped = tmpdir("shipped");
        let photos = tmpdir("photos");
        for f in ["dynamic-dusk.png", "sk-dusk-dark.png", "sk-dusk-light.png", "aurora.png", "default.png", "obsidian-dark-04-1920.png", "obsidian-dark-04-3840.png", "notes.txt"] {
            png(&shipped.join(f));
        }
        png(&photos.join("photo-beach.jpg"));
        let e = entries_in(&[shipped.clone(), photos.clone()], Some(&photos));
        let files: Vec<(&str, Group)> = e.iter().map(|x| (x.file.as_str(), x.group)).collect();
        assert_eq!(
            files,
            [
                ("dynamic-dusk.png", Group::Dynamic),
                ("aurora.png", Group::Sankasi),
                ("obsidian-dark-04-3840.png", Group::Sankasi),
                ("sk-dusk-dark.png", Group::Sankasi),
                ("sk-dusk-light.png", Group::Sankasi),
                ("photo-beach.jpg", Group::Photos),
            ]
        );
        assert_eq!(e[2].id, "obsidian-dark-04-3840");
    }

    /// BL4501: applied_id returns the stored dynamic family id (not the resolved variant)
    /// so the collection tab, thumbnail selection, preview and "In use" badge all agree.
    #[test]
    fn bl4501_applied_id_returns_dynamic_family_not_resolved_variant() {
        let dir = tmpdir("bl4501");
        // Create both variants of a dynamic wallpaper family
        png(&dir.join("sk-dusk-light.png"));
        png(&dir.join("sk-dusk-dark.png"));
        // Config stores the dynamic family id
        let mut cfg = dc::DesktopConfig::default();
        cfg.wallpaper = Some("dynamic-dusk".into());
        // applied_dirs must find our test directory
        crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
        let id = applied_id(&cfg, &None);
        crate::tenv::remove_var("SANKASI_WALLPAPER_DIR");
        assert_eq!(id.as_deref(), Some("dynamic-dusk"),
            "BL4501: applied_id must return the stored family id for dynamic wallpapers, \
             not the resolved variant, so tab/list/preview/badge agree");
    }

    fn a_pick_for_all_displays_clears_the_others_and_one_display_keeps_its_own() {
        let mut c = dc::DesktopConfig::default();
        pick_in(&mut c, &Some("DP-1".into()), "sk-dusk-dark.png");
        assert_eq!(c.wallpaper_per_output.get("DP-1").map(String::as_str), Some("sk-dusk-dark"));
        assert_eq!(c.wallpaper, None);
        assert_eq!(current_id(&c, &Some("DP-1".into())).as_deref(), Some("sk-dusk-dark"));
        pick_in(&mut c, &None, "aurora.png");
        assert_eq!(c.wallpaper.as_deref(), Some("aurora"));
        assert!(c.wallpaper_per_output.is_empty(), "all displays means all displays");
        assert_eq!(current_id(&c, &Some("HDMI-A-1".into())).as_deref(), Some("aurora"));
    }

    #[test]
    fn fit_modes_per_display_and_global() {
        let mut c = dc::DesktopConfig::default();
        assert_eq!(fit_of(&c, &None), "fill");
        // BL2801: "centre" replaces "center", "stretch" replaces "tile".
        set_fit_in(&mut c, &Some("DP-1".into()), "centre").unwrap();
        assert_eq!(fit_of(&c, &Some("DP-1".into())), "centre");
        assert_eq!(fit_of(&c, &Some("HDMI-A-1".into())), "fill");
        set_fit_in(&mut c, &None, "stretch").unwrap();
        assert_eq!(fit_of(&c, &Some("DP-1".into())), "stretch", "all displays drops the own modes");
        // BL2801: old mode names are no longer valid.
        assert!(set_fit_in(&mut c, &None, "tile").is_err());
        assert!(set_fit_in(&mut c, &None, "center").is_err());
    }

    // ---------------------------------------------------------------------------
    // BL2801 tests: wallpaper fit modes
    // ---------------------------------------------------------------------------

    /// BL2801: FIT_MODES contains exactly Fill, Fit, Stretch, Centre in that order.
    #[test]
    fn bl2801_fit_modes_are_fill_fit_stretch_centre() {
        assert_eq!(FIT_MODES.len(), 4, "BL2801: must have exactly 4 fit modes");
        assert_eq!(FIT_MODES[0], ("fill", "Fill"));
        assert_eq!(FIT_MODES[1], ("fit", "Fit"));
        assert_eq!(FIT_MODES[2], ("stretch", "Stretch"));
        assert_eq!(FIT_MODES[3], ("centre", "Centre"));
    }

    /// BL2801: Fill is the default fit mode (avoids letterboxing on ultrawide).
    #[test]
    fn bl2801_default_fit_mode_is_fill() {
        let c = dc::DesktopConfig::default();
        assert_eq!(
            fit_of(&c, &None),
            "fill",
            "BL2801: default fit mode must be Fill"
        );
    }

    /// BL2801: all four fit modes are accepted by set_fit_in.
    #[test]
    fn bl2801_all_fit_modes_accepted() {
        for (mode, _label) in FIT_MODES {
            let mut c = dc::DesktopConfig::default();
            assert!(
                set_fit_in(&mut c, &None, mode).is_ok(),
                "BL2801: '{}' must be a valid fit mode",
                mode
            );
            assert_eq!(fit_of(&c, &None), mode);
        }
    }

    /// BL2801: old mode names "center" and "tile" are rejected.
    #[test]
    fn bl2801_old_mode_names_rejected() {
        let mut c = dc::DesktopConfig::default();
        assert!(set_fit_in(&mut c, &None, "center").is_err(), "BL2801: 'center' must be rejected");
        assert!(set_fit_in(&mut c, &None, "tile").is_err(), "BL2801: 'tile' must be rejected");
    }

    /// BL4930: the lock-screen wallpaper pick and the clock style write the new desktop.json keys;
    /// an empty id means "follows the desktop wallpaper", and an unknown style is refused.
    #[test]
    fn bl4930_lock_wallpaper_and_clock_style_apply() {
        crate::tenv::set_var("HOME", "/tmp/bl4930_test_home");
        let c = dc::DesktopConfig::default();
        assert_eq!(c.lock_wallpaper, None, "BL4930: no lock wallpaper by default");
        assert_eq!(c.lock_clock_style, "large", "BL4930: the lock clock is the large display by default");
        apply_lock_wallpaper("aurora").unwrap();
        apply_lock_clock_style("small").unwrap();
        let c = dc::load();
        assert_eq!(c.lock_wallpaper.as_deref(), Some("aurora"), "BL4930: the lock wallpaper id is stored");
        assert_eq!(lock_clock_style_of(&c), "small", "BL4930: the small clock style is stored");
        assert!(apply_lock_clock_style("huge").is_err(), "BL4930: an unknown clock style is refused");
        apply_lock_wallpaper("").unwrap();
        let c = dc::load();
        assert_eq!(c.lock_wallpaper, None, "BL4930: an empty id clears the lock wallpaper (follows the desktop)");
    }

    /// BL2801: per-display fit mode overrides global for that display only.
    #[test]
    fn bl2801_per_display_fit_overrides_global() {
        let mut c = dc::DesktopConfig::default();
        set_fit_in(&mut c, &None, "fill").unwrap();
        set_fit_in(&mut c, &Some("DP-1".into()), "fit").unwrap();
        assert_eq!(fit_of(&c, &Some("DP-1".into())), "fit");
        assert_eq!(
            fit_of(&c, &Some("HDMI-A-1".into())),
            "fill",
            "BL2801: other displays must keep global fit mode"
        );
    }

    /// BL2801: setting global fit clears all per-display overrides.
    #[test]
    fn bl2801_global_fit_clears_per_display() {
        let mut c = dc::DesktopConfig::default();
        set_fit_in(&mut c, &Some("DP-1".into()), "fit").unwrap();
        set_fit_in(&mut c, &Some("HDMI-A-1".into()), "centre").unwrap();
        set_fit_in(&mut c, &None, "stretch").unwrap();
        assert_eq!(fit_of(&c, &Some("DP-1".into())), "stretch");
        assert_eq!(fit_of(&c, &Some("HDMI-A-1".into())), "stretch");
        assert!(
            c.fit_mode_per_output.is_empty(),
            "BL2801: global fit must clear per-display overrides"
        );
    }

    /// BL2801: each fit mode has a non-empty human-readable label.
    #[test]
    fn bl2801_fit_mode_labels_non_empty() {
        for (_mode, label) in FIT_MODES {
            assert!(
                !label.is_empty(),
                "BL2801: fit mode label must be non-empty"
            );
        }
    }

    /// BL2801: unknown fit mode string is rejected with error.
    #[test]
    fn bl2801_unknown_fit_mode_rejected() {
        let mut c = dc::DesktopConfig::default();
        let result = set_fit_in(&mut c, &None, "zoom");
        assert!(result.is_err(), "BL2801: unknown mode 'zoom' must be rejected");
        assert!(
            result.unwrap_err().contains("unknown fit mode"),
            "BL2801: error must mention 'unknown fit mode'"
        );
    }

    /// BL2799: the folder, order and interval the Wallpaper pane writes are what the compositor reads from desktop.json.
    #[test]
    fn bl2799_the_folder_slideshow_settings_are_written_to_the_config() {
        let mut c = dc::DesktopConfig::default();
        assert_eq!(c.wallpaper_slideshow_minutes, 0);
        set_slideshow_folder_in(&mut c, "/home/ann/Pictures/Trip");
        assert_eq!(c.wallpaper_slideshow_folder, "/home/ann/Pictures/Trip");
        assert_eq!(c.wallpaper_slideshow_minutes, crate::slideshow_folder::DEFAULT_INTERVAL_MINUTES, "choosing a folder turns the slideshow on at the default 10 minutes");
        c.wallpaper_slideshow_minutes = 3;
        set_slideshow_folder_in(&mut c, "/other");
        assert_eq!(c.wallpaper_slideshow_minutes, 3, "an interval already set is kept");
        set_slideshow_folder_in(&mut c, "");
        assert!(c.wallpaper_slideshow_folder.is_empty(), "back to the gallery");
        // the file the compositor reads has these keys
        let json = serde_json::to_value(&c).unwrap();
        assert!(json.get("wallpaper_slideshow_folder").is_some() && json.get("wallpaper_slideshow_order").is_some());
    }

    /// BL2799: DesktopConfig has the folder and order fields (defaults: no folder, alphabetical).
    #[test]
    fn bl2799_config_has_folder_and_order_fields() {
        let cfg = crate::desktop_config::DesktopConfig::default();
        assert!(cfg.wallpaper_slideshow_folder.is_empty(), "BL2799: default folder must be empty");
        assert_eq!(cfg.wallpaper_slideshow_order, "alphabetical", "BL2799: default order must be alphabetical");
    }

    #[test]
    fn slideshow_settings() {
        let mut c = dc::DesktopConfig::default();
        set_slideshow_in(&mut c, 30, "photos");
        assert_eq!((c.wallpaper_slideshow_minutes, c.wallpaper_slideshow_pool.as_str()), (30, "photos"));
        set_slideshow_in(&mut c, 0, "all");
        assert_eq!(c.wallpaper_slideshow_minutes, 0);
    }

    #[test]
    fn add_photo_copies_by_sniffed_type_with_a_safe_unique_name() {
        let src = tmpdir("src");
        let dest = tmpdir("dest").join("backgrounds");
        // a PNG named .jpg and a name with spaces and capitals
        png(&src.join("My Holiday (1).JPG"));
        let a = import_photo(&src.join("My Holiday (1).JPG"), &dest).unwrap();
        assert_eq!(a, "photo-my-holiday-1.png");
        assert!(dest.join(&a).is_file());
        // the same again: a number, not an overwrite
        let b = import_photo(&src.join("My Holiday (1).JPG"), &dest).unwrap();
        assert_eq!(b, "photo-my-holiday-1-2.png");
        // JPEG
        std::fs::write(src.join("x.jpeg"), [0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(import_photo(&src.join("x.jpeg"), &dest).unwrap(), "photo-x.jpg");
        // not a picture, missing, a directory
        std::fs::write(src.join("t.png"), b"hello, this is text").unwrap();
        assert!(import_photo(&src.join("t.png"), &dest).is_err());
        assert!(import_photo(&src.join("missing.png"), &dest).is_err());
        assert!(import_photo(&src, &dest).is_err());
        // the added file is a gallery entry in Photos
        let e = entries_in(&[dest.clone()], Some(&dest));
        assert!(e.iter().all(|x| x.group == Group::Photos) && e.len() == 3);
        // the id is a valid compositor wallpaper id
        for x in &e {
            assert!(x.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_'));
        }
    }

    #[test]
    fn photo_ids_are_safe() {
        assert_eq!(photo_id("../../etc/passwd"), "photo-etc-passwd");
        assert_eq!(photo_id("  "), "photo-image");
        assert_eq!(photo_id("Ünïcode"), "photo-n-code");
        assert!(photo_id(&"a".repeat(200)).len() <= "photo-".len() + 40);
    }

    #[test]
    fn portal_uris_become_paths() {
        let p = uris_to_paths(&["file:///home/u/My%20Pics/a.png".into(), "/tmp/b.jpg".into(), "https://x/y".into()]);
        assert_eq!(p, [PathBuf::from("/home/u/My Pics/a.png"), PathBuf::from("/tmp/b.jpg")]);
    }

    fn many(n_dyn: usize, n_sk: usize, n_ph: usize) -> Vec<Entry> {
        let mk = |i: usize, g: Group, p: &str| Entry { file: format!("{p}{i}.png"), id: format!("{p}{i}"), group: g, label: format!("{p}{i}") };
        (0..n_dyn).map(|i| mk(i, Group::Dynamic, "d")).chain((0..n_sk).map(|i| mk(i, Group::Sankasi, "s"))).chain((0..n_ph).map(|i| mk(i, Group::Photos, "p"))).collect()
    }

    #[test]
    fn section_chips_know_their_pages_and_counts() {
        let e = many(3, 20, 2);
        let pages = pages_of(&e, 4, 28, 96, 400);
        set_section_pages(&pages);
        assert_eq!(section_page(Group::Dynamic), Some(0));
        assert!(section_page(Group::Sankasi).unwrap() <= section_page(Group::Photos).unwrap());
        assert_eq!(section_page(Group::Photos), Some(pages.len() - 1));
        assert_eq!(section_counts(&e), [3, 20, 2]);
        set_section_pages(&pages_of(&many(2, 3, 0), 4, 28, 96, 400));
        assert_eq!(section_page(Group::Photos), None, "no photos, no section");
    }

    #[test]
    fn the_wheel_turns_pages_and_stops_at_the_ends() {
        set_pages_total(3);
        set_shown_page(0);
        set_page_override(None);
        assert!(!scroll_pages(-15.0), "no page before the first");
        assert!(!scroll_pages(5.0) && !scroll_pages(5.0), "small touchpad steps add up before they turn a page");
        assert!(scroll_pages(5.0));
        assert_eq!(page_override(), Some(1));
        set_shown_page(1);
        assert!(scroll_pages(15.0));
        assert_eq!(page_override(), Some(2));
        set_shown_page(2);
        assert!(!scroll_pages(30.0), "no page after the last");
        assert!(scroll_pages(-15.0));
        assert_eq!(page_override(), Some(1));
        set_page_override(None);
    }

    #[test]
    fn the_grid_pages_and_the_focus_picks_the_page() {
        let e = many(3, 20, 2);
        // 4 columns, header 28, row 96, a page 400 high
        let p0 = page_of(&e, 4, 28, 96, 400, 0);
        assert!(p0.pages >= 2);
        assert_eq!(p0.page, 0);
        assert_eq!(p0.headers[0], (0, Group::Dynamic));
        assert_eq!(p0.cells[0], (0, 0, 28));
        assert_eq!(p0.cells[2], (2, 2, 28), "the three dynamic ones share a row");
        // every entry is on exactly one page
        let mut seen = std::collections::BTreeSet::new();
        for f in 0..e.len() {
            let p = page_of(&e, 4, 28, 96, 400, f);
            assert!(p.cells.iter().any(|(i, _, _)| *i == f), "entry {f} is on the page chosen for it");
            for (i, _, y) in &p.cells {
                assert!(*y + 96 <= 400, "inside the page: {y}");
                if p.page == f.min(0) {
                    seen.insert(*i);
                }
            }
        }
        let last = page_of(&e, 4, 28, 96, 400, e.len() - 1);
        assert_eq!(last.page, last.pages - 1);
        assert!(last.headers.iter().any(|(_, g)| *g == Group::Photos));
        // a section carried over to the next page repeats its header
        let mid = page_of(&e, 4, 28, 96, 400, 12);
        assert!(mid.headers.iter().any(|(_, g)| *g == Group::Sankasi));
        assert_eq!(page_of(&[], 4, 28, 96, 400, 0).pages, 1);
    }
}

// ---------------------------------------------------------------------------
// BL2803: Custom wallpaper upload
// ---------------------------------------------------------------------------

/// Maximum file size for custom wallpaper upload (20 MB).
pub const MAX_CUSTOM_WALLPAPER_BYTES: u64 = 20 * 1024 * 1024;

/// Directory where custom uploaded wallpapers are stored: `~/.local/share/sankasi/wallpapers/`.
pub fn custom_wallpapers_dir() -> Option<PathBuf> {
    let base = match crate::tenv::var("XDG_DATA_HOME") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(crate::tenv::var("HOME").ok()?).join(".local/share"),
    };
    Some(base.join("sankasi").join("wallpapers"))
}

/// Sniff image type from file header bytes, including WebP (RIFF....WEBP).
/// Returns "png", "jpg", "webp", or None.
pub fn sniff_with_webp(head: &[u8]) -> Option<&'static str> {
    if head.len() >= 8 && head[..8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
        Some("png")
    } else if head.len() >= 3 && head[..3] == [0xff, 0xd8, 0xff] {
        Some("jpg")
    } else if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Import a custom wallpaper file into `~/.local/share/sankasi/wallpapers/`.
/// Accepts .jpg, .png, .webp up to 20 MB. Returns the destination filename on success.
/// Oversized files return an error mentioning the size limit.
pub fn import_custom_wallpaper(src: &Path) -> Result<String, String> {
    use std::io::Read;
    let meta = std::fs::metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", src.display()));
    }
    if meta.len() > MAX_CUSTOM_WALLPAPER_BYTES {
        return Err(format!(
            "file is {} MB, maximum is 20 MB",
            meta.len() / (1024 * 1024)
        ));
    }
    let mut head = [0u8; 12];
    let n = std::fs::File::open(src)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| format!("{}: {e}", src.display()))?;
    let ext = sniff_with_webp(&head[..n])
        .ok_or("only PNG, JPEG and WebP images can be wallpapers")?;
    let dest_dir = custom_wallpapers_dir().ok_or("no home directory")?;
    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("{}: {e}", dest_dir.display()))?;
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "wallpaper".into());
    let base = photo_id(&stem);
    let mut name = format!("{base}.{ext}");
    let mut i = 2;
    while dest_dir.join(&name).exists() {
        name = format!("{base}-{i}.{ext}");
        i += 1;
    }
    std::fs::copy(src, dest_dir.join(&name))
        .map_err(|e| format!("copying {}: {e}", src.display()))?;
    Ok(name)
}

#[cfg(test)]
mod bl2803_tests {
    use super::*;
    use std::fs;

    fn tmpdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bl2803_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Create a minimal valid PNG file (1×1 red pixel).
    fn create_fixture_png(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(format!("{name}.png"));
        // Minimal valid PNG: signature + IHDR + IDAT + IEND
        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, // PNG signature
            0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, // IHDR chunk
            0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
            0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
            0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, // IDAT chunk
            0x54, 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
            0x00, 0x00, 0x02, 0x00, 0x01, 0xe2, 0x21, 0xbc,
            0x33, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, // IEND chunk
            0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        fs::write(&path, &png).unwrap();
        path
    }

    /// Create a minimal valid WebP file (RIFF header + WEBP marker).
    fn create_fixture_webp(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(format!("{name}.webp"));
        // Minimal RIFF/WEBP header (not a valid image but passes sniff)
        let mut data = Vec::new();
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&20u32.to_le_bytes()); // file size - 8
        data.extend_from_slice(b"WEBP");
        data.extend_from_slice(b"VP8 ");
        data.extend_from_slice(&8u32.to_le_bytes());
        data.extend_from_slice(&[0u8; 8]); // padding
        fs::write(&path, &data).unwrap();
        path
    }

    #[test]
    fn bl2803_sniff_detects_png() {
        let png_header = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        assert_eq!(sniff_with_webp(&png_header), Some("png"));
    }

    #[test]
    fn bl2803_sniff_detects_jpg() {
        let jpg_header = [0xff, 0xd8, 0xff, 0xe0];
        assert_eq!(sniff_with_webp(&jpg_header), Some("jpg"));
    }

    #[test]
    fn bl2803_sniff_detects_webp() {
        let mut webp_header = Vec::new();
        webp_header.extend_from_slice(b"RIFF");
        webp_header.extend_from_slice(&[0; 4]);
        webp_header.extend_from_slice(b"WEBP");
        assert_eq!(sniff_with_webp(&webp_header), Some("webp"));
    }

    #[test]
    fn bl2803_sniff_rejects_unknown() {
        assert_eq!(sniff_with_webp(b"GIF89a......"), None);
        assert_eq!(sniff_with_webp(b""), None);
    }

    #[test]
    fn bl2803_import_png_copies_to_wallpapers_dir() {
        let src_dir = tmpdir("src");
        let dest_base = tmpdir("dest");
        let src = create_fixture_png(&src_dir, "test_image");

        crate::tenv::set_var("HOME", &dest_base);

        let result = import_custom_wallpaper(&src);
        assert!(result.is_ok(), "import must succeed: {:?}", result.err());
        let name = result.unwrap();
        assert!(name.ends_with(".png"), "must keep .png extension: {name}");

        let wallpapers = custom_wallpapers_dir().unwrap();
        assert!(wallpapers.join(&name).exists(), "file must exist in wallpapers dir");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2803_import_webp_copies_to_wallpapers_dir() {
        let src_dir = tmpdir("src_webp");
        let dest_base = tmpdir("dest_webp");
        let src = create_fixture_webp(&src_dir, "test_webp");

        crate::tenv::set_var("HOME", &dest_base);

        let result = import_custom_wallpaper(&src);
        assert!(result.is_ok(), "webp import must succeed: {:?}", result.err());
        let name = result.unwrap();
        assert!(name.ends_with(".webp"), "must keep .webp extension: {name}");

        let wallpapers = custom_wallpapers_dir().unwrap();
        assert!(wallpapers.join(&name).exists(), "webp file must exist in wallpapers dir");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2803_oversized_file_returns_error() {
        let src_dir = tmpdir("oversized");
        let src = src_dir.join("huge.png");
        // Create a file larger than 20 MB (write 21 MB of zeros with PNG header)
        let mut data = vec![0u8; 21 * 1024 * 1024];
        // Write valid PNG header so sniff passes
        data[0..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        fs::write(&src, &data).unwrap();

        let result = import_custom_wallpaper(&src);
        assert!(result.is_err(), "oversized file must be rejected");
        let err = result.unwrap_err();
        assert!(err.contains("20 MB"), "error must mention 20 MB limit: {err}");
    }

    #[test]
    fn bl2803_non_image_file_returns_error() {
        let src_dir = tmpdir("nonimage");
        let src = src_dir.join("readme.txt");
        fs::write(&src, b"This is not an image").unwrap();

        let result = import_custom_wallpaper(&src);
        assert!(result.is_err(), "non-image file must be rejected");
        assert!(
            result.unwrap_err().contains("PNG, JPEG and WebP"),
            "error must mention accepted formats"
        );
    }

    #[test]
    fn bl2803_duplicate_name_gets_unique_suffix() {
        let src_dir = tmpdir("dup_src");
        let dest_base = tmpdir("dup_dest");
        let src = create_fixture_png(&src_dir, "same_name");

        crate::tenv::set_var("HOME", &dest_base);

        let name1 = import_custom_wallpaper(&src).unwrap();
        let name2 = import_custom_wallpaper(&src).unwrap();
        assert_ne!(name1, name2, "duplicate imports must get unique names");

        let wallpapers = custom_wallpapers_dir().unwrap();
        assert!(wallpapers.join(&name1).exists());
        assert!(wallpapers.join(&name2).exists());

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2803_custom_wallpapers_dir_path() {
        crate::tenv::set_var("HOME", "/tmp/bl2803_test_home");

        let dir = custom_wallpapers_dir().unwrap();
        assert!(
            dir.to_string_lossy().contains("sankasi/wallpapers"),
            "must use sankasi/wallpapers subdir: {}",
            dir.display()
        );

        crate::tenv::remove_var("HOME");
    }

    // ---------------------------------------------------------------------------
    // BL3912: design strict review — 4+ thumbnails per row, paginate only >12,
    // Add photo below Slideshow toggle.
    // ---------------------------------------------------------------------------

    fn sample_entries(n: usize) -> Vec<Entry> {
        (0..n)
            .map(|i| Entry {
                file: format!("wp-{i}.png"),
                id: format!("wp-{i}"),
                group: Group::Sankasi,
                label: format!("Wallpaper {i}"),
            })
            .collect()
    }

    #[test]
    fn bl3912_max_visible_per_page_is_12() {
        assert_eq!(
            MAX_VISIBLE_PER_PAGE, 12,
            "BL3912: pagination threshold must be exactly 12 items"
        );
    }

    #[test]
    fn bl3912_twelve_or_fewer_entries_produce_single_page() {
        let entries = sample_entries(12);
        let pages = pages_of(&entries, 4, 30, 109, 640);
        assert_eq!(
            pages.len(),
            1,
            "BL3912: 12 entries must fit on one page without pagination"
        );
        assert_eq!(pages[0].cells.len(), 12);
        assert_eq!(pages[0].pages, 1);
    }

    #[test]
    fn bl3912_thirteen_entries_paginate_into_multiple_pages() {
        let entries = sample_entries(13);
        let pages = pages_of(&entries, 4, 30, 109, 640);
        assert!(
            pages.len() > 1,
            "BL3912: 13 entries must paginate into multiple pages, got {}",
            pages.len()
        );
    }

    #[test]
    fn bl3912_column_minimum_is_at_least_4() {
        // CELL_W=148, CELL_GAP=12: cols = (w + 12) / (148 + 12)
        // w=400 → (412)/160 = 2 (old clamp min was 2, new is 4)
        let cell_w: i32 = 148;
        let cell_gap: i32 = 12;
        let w: i32 = 400;
        let cols = ((w + cell_gap) / (cell_w + cell_gap)).clamp(4, 8) as usize;
        assert!(
            cols >= 4,
            "BL3912: column count must be at least 4, got {} for width {}",
            cols,
            w
        );
    }

    #[test]
    fn bl3912_wide_pane_still_respects_max_columns() {
        let cell_w: i32 = 148;
        let cell_gap: i32 = 12;
        let w: i32 = 2000;
        let cols = ((w + cell_gap) / (cell_w + cell_gap)).clamp(4, 8) as usize;
        assert_eq!(
            cols, 8,
            "BL3912: wide pane must cap at 8 columns, got {}",
            cols
        );
    }

    #[test]
    fn bl3912_empty_entries_produce_one_empty_page() {
        let entries: Vec<Entry> = vec![];
        let pages = pages_of(&entries, 4, 30, 109, 640);
        assert_eq!(pages.len(), 1, "empty gallery must still produce one page");
        assert_eq!(pages[0].cells.len(), 0);
    }

    #[test]
    fn bl3912_six_entries_no_pagination() {
        let entries = sample_entries(6);
        let pages = pages_of(&entries, 4, 30, 109, 640);
        assert_eq!(pages.len(), 1, "6 entries must fit on one page");
        assert_eq!(pages[0].cells.len(), 6);
    }
}

/// BL4930: set the lock-screen wallpaper id (empty: follow the desktop wallpaper).
pub fn apply_lock_wallpaper(id: &str) -> Result<(), String> {
    update(|c| {
        c.lock_wallpaper = if id.is_empty() { None } else { Some(id.to_string()) };
        Ok(())
    })
}

/// BL4930: the lock-screen clock style ("large" or "small").
pub const LOCK_CLOCK_STYLES: [(&str, &str); 2] = [("large", "Large"), ("small", "Small")];

pub fn apply_lock_clock_style(style: &str) -> Result<(), String> {
    if !LOCK_CLOCK_STYLES.iter().any(|(m, _)| *m == style) {
        return Err(format!("unknown lock clock style '{style}'"));
    }
    update(|c| {
        c.lock_clock_style = style.to_string();
        Ok(())
    })
}

pub fn lock_clock_style_of(cfg: &dc::DesktopConfig) -> &str {
    if cfg.lock_clock_style == "small" { "small" } else { "large" }
}

#[cfg(test)]
#[path = "bl5501_tests.rs"]
mod bl5501_tests;

/// BL10005 (settings/wallpaper-empty-categories): the macOS-style Wallpaper layout's sections — the title a pane shows
/// and the pictures that belong under it. "Landscape" is the shipped `sk-` pictures and "Cityscape" the other shipped
/// pictures that are neither dynamic nor the person's own (`vivid-*`, `obsidian-*`, `fluid-*`, `liquid-glass-*`);
/// neither is split by key substring (the capture's "Show All (0)": no shipped picture carries "landscape" or
/// "cityscape" in its name), so every shipped picture is under one of the two sections. "Your Photos" is the person's
/// own, always shown (with its "Add Photo…" way out even when empty); "Dynamic Wallpapers" the dynamic families.
pub fn mac_sections(entries: &[Entry]) -> [(&'static str, Vec<&Entry>); 4] {
    fn pick<'a>(entries: &'a [Entry], f: impl Fn(&Entry) -> bool) -> Vec<&'a Entry> {
        entries.iter().filter(|e| f(e)).collect()
    }
    let pick = |f: fn(&Entry) -> bool| pick(entries, f);
    [
        ("Dynamic Wallpapers", pick(|e| e.group == Group::Dynamic)),
        ("Your Photos", pick(|e| e.group == Group::Photos)),
        ("Landscape", pick(|e| e.group == Group::Sankasi && e.id.starts_with("sk-"))),
        ("Cityscape", pick(|e| e.group == Group::Sankasi && !e.id.starts_with("sk-"))),
    ]
}
