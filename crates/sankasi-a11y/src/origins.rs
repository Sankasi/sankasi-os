//! Window origins: where each window is on the screen, as the compositor knows it. Wayland gives a client no screen position, so an app's
//! accessibility tree is in window coordinates; the compositor writes this registry (`$XDG_RUNTIME_DIR/sankasi/windows.json`, or
//! `$SANKASI_WINDOW_REGISTRY`) whenever a window moves, opens or closes, and the provider reads it to answer `CoordType::SCREEN`
//! extents (mouse review and flat review by position in Orca).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowOrigin {
    pub app_id: String,
    pub title: String,
    /// the client area's top-left and size on the screen (logical px)
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub focused: bool,
    /// BL5321: the window's title bar on the screen (logical px): the rect a press must land in for the
    /// window to be dragged. Absent for a window the compositor gives no title bar (chromeless). A reader
    /// that grabs "28 px above the window" presses the wallpaper for one that draws its own row inside its
    /// geometry (Files, Terminal, Settings, Store), so the registry names the bar instead of a guess.
    pub titlebar: Option<TitleBar>,
    /// BL5321: the snap zone the window is being dragged into, when the compositor is showing one (a drag
    /// toward an edge). Absent when no preview is up: a reader that captures a drag can wait for this
    /// instead of guessing when the preview appears on screen.
    pub snap_preview: Option<String>,
}

/// A window's title bar as the registry gives it (logical px, screen coordinates).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleBar {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// the client draws that row inside its own area (a unified title row): the bar is inside `WindowOrigin`'s
    /// x/y/w/h, and a point above them is not the title bar
    pub unified: bool,
}

pub fn registry_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SANKASI_WINDOW_REGISTRY").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("sankasi").join("windows.json"))
}

/// The registry file's text for `windows`.
pub fn to_json(windows: &[WindowOrigin]) -> String {
    let v: Vec<serde_json::Value> = windows
        .iter()
        .map(|w| {
            let mut o = serde_json::json!({"app_id": w.app_id, "title": w.title, "x": w.x, "y": w.y, "w": w.w, "h": w.h, "focused": w.focused});
            if let Some(z) = &w.snap_preview {
                o["snap_preview"] = serde_json::Value::String(z.clone());
            }
            if let Some(tb) = &w.titlebar {
                o["titlebar"] = serde_json::json!({"x": tb.x, "y": tb.y, "w": tb.w, "h": tb.h, "unified": tb.unified});
            }
            o
        })
        .collect();
    serde_json::to_string(&serde_json::json!({ "windows": v })).unwrap_or_default()
}

/// Write the registry (to a temp file beside it, then renamed, so a reader never sees half of it). Returns whether anything was written.
pub fn write(path: &Path, windows: &[WindowOrigin]) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, to_json(windows)).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

pub fn read(path: &Path) -> Vec<WindowOrigin> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    v["windows"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|w| WindowOrigin {
                    app_id: w["app_id"].as_str().unwrap_or("").to_string(),
                    title: w["title"].as_str().unwrap_or("").to_string(),
                    x: w["x"].as_i64().unwrap_or(0) as i32,
                    y: w["y"].as_i64().unwrap_or(0) as i32,
                    w: w["w"].as_u64().unwrap_or(0) as u32,
                    h: w["h"].as_u64().unwrap_or(0) as u32,
                    focused: w["focused"].as_bool().unwrap_or(false),
                    snap_preview: w["snap_preview"].as_str().map(str::to_string),
                    titlebar: w["titlebar"].as_object().map(|t| TitleBar {
                        x: t["x"].as_i64().unwrap_or(0) as i32,
                        y: t["y"].as_i64().unwrap_or(0) as i32,
                        w: t["w"].as_u64().unwrap_or(0) as u32,
                        h: t["h"].as_u64().unwrap_or(0) as u32,
                        unified: t["unified"].as_bool().unwrap_or(false),
                    }),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The window an app's tree belongs to: the one with its title and app id, else its title, else its app id.
pub fn find<'a>(windows: &'a [WindowOrigin], app_id: &str, title: &str) -> Option<&'a WindowOrigin> {
    windows
        .iter()
        .find(|w| w.app_id == app_id && w.title == title)
        .or_else(|| windows.iter().find(|w| !title.is_empty() && w.title == title))
        .or_else(|| windows.iter().find(|w| w.app_id == app_id))
}

static CACHE: Mutex<Option<(Instant, PathBuf, Vec<WindowOrigin>)>> = Mutex::new(None);

/// The screen position of the window (read from the registry, at most five times a second): None when there is no registry or the window is
/// not in it (the extents then stay in window coordinates, as before).
pub fn origin_of(app_id: &str, title: &str) -> Option<(i32, i32)> {
    let path = registry_path()?;
    let mut g = CACHE.lock().ok()?;
    let fresh = g.as_ref().is_some_and(|(t, p, _)| *p == path && t.elapsed() < Duration::from_millis(200));
    if !fresh {
        *g = Some((Instant::now(), path.clone(), read(&path)));
    }
    let (_, _, windows) = g.as_ref()?;
    find(windows, app_id, title).map(|w| (w.x, w.y))
}
