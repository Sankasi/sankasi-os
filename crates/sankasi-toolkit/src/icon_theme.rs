//! The Sankasi freedesktop icon theme (`/usr/share/icons/Sankasi`, source `design/icon-theme/Sankasi`).
//!
//! Application icons are layered, colourful SVGs and are drawn as they are. Symbolic icons (`*-symbolic.svg`, 24 px grid,
//! 1.5 px stroke) are drawn as a mask and tinted with the caller's colour. Names follow the freedesktop naming spec
//! (`system-shutdown`, `folder-download`, `audio-volume-muted`, ...); the theme carries aliases for the short names the
//! apps already use (`display`, `home`, `trash`), so a lookup tries `<name>-symbolic` and then `<name>`.
//!
//! Lookup order for the theme directory: `$SANKASI_ICON_THEME_DIR`, `$XDG_DATA_HOME/icons/Sankasi`,
//! `/usr/local/share/icons/Sankasi`, `/usr/share/icons/Sankasi`, and in debug builds the repository copy.
//! Unknown names fall back to the generic application icon only when asked (`render_app_or_generic`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tiny_skia::{Pixmap, Transform};

use crate::icons::IconBitmap;

/// Directories searched inside the theme, symbolic contexts first.
const CONTEXTS: &[&str] = &[
    "actions", "status", "places", "devices", "categories", "mimetypes", "emblems", "apps",
];

/// The name that always resolves (the polished fallback application icon).
pub const GENERIC_APP_ICON: &str = "sankasi-generic-app";

/// Candidate theme roots, best first.
pub fn theme_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SANKASI_ICON_THEME_DIR") {
        v.push(PathBuf::from(d));
    }
    if let Some(h) = std::env::var_os("XDG_DATA_HOME") {
        v.push(PathBuf::from(h).join("icons/Sankasi"));
    }
    v.push(PathBuf::from("/usr/local/share/icons/Sankasi"));
    v.push(PathBuf::from("/usr/share/icons/Sankasi"));
    #[cfg(debug_assertions)]
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi"));
    v
}

fn theme_root() -> Option<&'static PathBuf> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| theme_roots().into_iter().find(|r| r.join("index.theme").is_file())).as_ref()
}

/// Colour appearance for application icons: 0 = not decided yet, 1 = light, 2 = dark.
static APPEARANCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Choose the appearance explicitly (an app that follows its own theme calls this when the theme changes).
pub fn set_dark(dark: bool) {
    APPEARANCE.store(if dark { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
}

/// True when application icons use the dark-appearance drawings (Sankasi-Dark). Until `set_dark` is called this follows the
/// platform look in `~/.config` (sankasi-ui), and is light when that is not set.
pub fn is_dark() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    match APPEARANCE.load(Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let dark = std::env::var_os("HOME")
                .and_then(|h| sankasi_ui::theme::platform_look_dark(Path::new(&h)))
                .unwrap_or(false);
            APPEARANCE.store(if dark { 2 } else { 1 }, Relaxed);
            dark
        }
    }
}

/// Find the SVG for an icon name. `px` picks the simplified 16/24 px application drawings and the 16 px symbolic set when small;
/// application icons come from the dark variants in the dark appearance.
pub fn find(name: &str, px: u32) -> Option<PathBuf> {
    find_in_with(theme_root()?, name, px, is_dark())
}

/// As [`find`], in an explicit theme root, light appearance (tests).
pub fn find_in(root: &Path, name: &str, px: u32) -> Option<PathBuf> {
    find_in_with(root, name, px, false)
}

/// As [`find_in`] with an explicit appearance; the dark variants are the `Sankasi-Dark` directory next to `root`.
pub fn find_in_with(root: &Path, name: &str, px: u32, dark: bool) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    let stem = name.strip_suffix(".svg").unwrap_or(name);
    let base = stem.strip_suffix("-symbolic").unwrap_or(stem);
    let small = if px <= 18 { Some("16x16") } else if px <= 26 { Some("24x24") } else { None };
    let mut roots: Vec<PathBuf> = Vec::new();
    if dark {
        roots.push(root.with_file_name("Sankasi-Dark"));
    }
    roots.push(root.to_path_buf());
    // application icons: the appearance's own drawing, small ones first
    for r in &roots {
        if let Some(s) = small {
            let p = r.join(s).join("apps").join(format!("{stem}.svg"));
            if p.exists() {
                return Some(p);
            }
        }
        let p = r.join("scalable/apps").join(format!("{stem}.svg"));
        if p.exists() && !is_symbolic(&p) {
            return Some(p);
        }
    }
    for ctx in CONTEXTS {
        let dir = root.join("scalable").join(ctx);
        for cand in [dir.join(format!("{base}-symbolic.svg")), dir.join(format!("{stem}.svg"))] {
            if !cand.exists() {
                continue;
            }
            // a 16 px symbolic drawing (heavier stroke) when there is one; aliases resolve through their target's name
            if px <= 18 {
                if let Ok(real) = std::fs::canonicalize(&cand) {
                    if let (Some(fname), Some(cdir)) = (real.file_name(), real.parent().and_then(|d| d.file_name())) {
                        let p16 = root.join("16x16").join(cdir).join(fname);
                        if p16.exists() {
                            return Some(p16);
                        }
                    }
                }
            }
            return Some(cand);
        }
    }
    None
}

/// True when the file is a symbolic icon (tinted by the caller).
pub fn is_symbolic(path: &Path) -> bool {
    std::fs::canonicalize(path)
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().ends_with("-symbolic")))
        .unwrap_or(false)
}

/// Render an SVG file to a straight-alpha RGBA bitmap at `px` x `px`; symbolic icons take their colour from `tint`.
pub fn render_file(path: &Path, px: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    render_file_scaled(path, px, 1, tint)
}

/// As [`render_file`] for a buffer scale: `px` logical, `px * scale` physical pixels (the bitmap records the scale).
pub fn render_file_scaled(path: &Path, logical: u32, scale: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    let scale = scale.max(1);
    let px = logical * scale;
    if px == 0 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    render_data(&data, is_symbolic(path), logical, scale, tint)
}

/// BL1591: render embedded SVG bytes (a symbolic glyph tinted with `tint`) at `logical` px and `scale`.
pub fn render_svg_data(data: &[u8], logical: u32, scale: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    render_data(data, true, logical, scale.max(1), tint)
}

/// BL5128: render an embedded colour SVG (gradients, multi-colour paths) without
/// forcing every pixel to the tint colour. Use this for icons like folder-documents-color
/// that carry their own palette; `render_svg_data` is for symbolic/monochrome icons.
pub fn render_color_svg_data(data: &[u8], logical: u32, scale: u32) -> Option<IconBitmap> {
    render_data(data, false, logical, scale.max(1), [0, 0, 0])
}

fn render_data(data: &[u8], symbolic: bool, logical: u32, scale: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    let px = logical * scale;
    if px == 0 {
        return None;
    }
    let tree = usvg::Tree::from_data(data, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let s = (px as f32 / size.width()).min(px as f32 / size.height());
    let mut pm = Pixmap::new(px, px)?;
    let t = Transform::from_scale(s, s)
        .post_translate((px as f32 - size.width() * s) / 2.0, (px as f32 - size.height() * s) / 2.0);
    resvg::render(&tree, t, &mut pm.as_mut());
    let mut out = pm.take();
    for c in out.as_chunks_mut::<4>().0 {
        let a = c[3];
        if symbolic {
            if a > 0 {
                c[0] = tint[0];
                c[1] = tint[1];
                c[2] = tint[2];
            }
        } else if a > 0 && a < 255 {
            // tiny-skia is premultiplied; the blit wants straight alpha
            for ch in &mut c[..3] {
                *ch = ((*ch as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
            }
        }
    }
    Some(IconBitmap { width: logical, height: logical, scale, pixels: out })
}

type Key = (String, u32, u32, bool, [u8; 3]);

fn cache() -> &'static Mutex<HashMap<Key, Option<IconBitmap>>> {
    static C: OnceLock<Mutex<HashMap<Key, Option<IconBitmap>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Render the theme icon `name` at `px`; None when the theme does not have it. Cached per (name, size, tint).
pub fn render(name: &str, px: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    render_scaled(name, px, 1, tint)
}

/// [`render`] at `scale` physical pixels per logical pixel (sharp on a scaled output).
pub fn render_scaled(name: &str, px: u32, scale: u32, tint: [u8; 3]) -> Option<IconBitmap> {
    let key = (name.to_string(), px, scale.max(1), is_dark(), tint);
    if let Some(hit) = cache().lock().ok()?.get(&key) {
        return hit.clone();
    }
    // BL5285 (owner/files-icons-sidebar): check built-in Files icon SVG data
    // before searching on-disk theme directories. This ensures the flat spec
    // icons from docs/design/files-icons.md §2.3/§2.4 always resolve with
    // correct path data at both 24px and 64px size buckets.
    let bmp = crate::files_icons::builtin_svg(name, px * scale.max(1))
        .and_then(|svg| render_svg_data(svg.as_bytes(), px, scale, tint))
        .or_else(|| find(name, px * scale.max(1)).and_then(|p| render_file_scaled(&p, px, scale, tint)));
    cache().lock().ok()?.insert(key, bmp.clone());
    bmp
}

/// Like [`render`], but an unknown application icon name yields the generic fallback icon (never blank, never a box).
pub fn render_app_or_generic(name: &str, px: u32) -> Option<IconBitmap> {
    render(name, px, [0, 0, 0]).or_else(|| render(GENERIC_APP_ICON, px, [0, 0, 0]))
}

/// Whether the theme can resolve `name`.
pub fn has(name: &str) -> bool {
    find(name, 48).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn repo() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    fn theme() -> PathBuf {
        repo().join("design/icon-theme/Sankasi")
    }

    /// Every `Icon=` of our .desktop files, every Settings/Files/bar/Power name the apps ask for.
    fn referenced_names() -> BTreeSet<String> {
        let mut n: BTreeSet<String> = BTreeSet::new();
        for f in std::fs::read_dir(repo().join("apps")).unwrap().flatten() {
            if let Ok(rd) = std::fs::read_dir(f.path()) {
                for e in rd.flatten() {
                    if e.path().extension().is_some_and(|x| x == "desktop") {
                        for l in std::fs::read_to_string(e.path()).unwrap().lines() {
                            if let Some(v) = l.strip_prefix("Icon=") {
                                n.insert(v.trim().to_string());
                            }
                        }
                    }
                }
            }
        }
        for s in [
            // Settings panes
            "display", "network-wireless", "bluetooth", "audio-speakers", "battery", "system-users",
            "preferences-desktop-wallpaper", "input-keyboard", "preferences-desktop-theme", "input-mouse",
            "preferences-system-time", "notification", "security-medium", "preferences-desktop-default-applications",
            "system-software-install", "printer", "help-about", "accessibility", "preferences-desktop-locale",
            "storage", "system-software-update", "sharing", "power-profile",
            // Power
            "system-suspend", "system-reboot", "system-shutdown", "system-lock-screen", "system-log-out",
            // Files sidebar and toolbar
            "home", "desktop", "documents", "downloads", "music", "pictures", "videos", "trash", "recent", "starred",
            "go-previous", "go-next", "go-up", "view-list", "view-grid", "view-sort", "folder-new", "edit-find",
            "edit-copy", "edit-cut", "edit-paste", "edit-delete", "document-properties", "list-add", "window-close",
            "view-more", "folder", "drive-harddisk", "network-server",
            // bar
            "app-menu", "nine-dots", "notifications", "notification-disabled", "power", "show-desktop",
            "battery-full", "battery-good", "battery-low", "battery-empty", "battery-charging",
            "audio-volume-high", "audio-volume-medium", "audio-volume-low", "audio-volume-muted",
            "network-wireless-signal-excellent", "network-wireless-signal-weak", "network-wireless-offline",
            "network-wired", "display-brightness", "microphone", "dialog-warning", "dialog-error",
            // generic fallback
            "application-x-executable", "application-default-icon",
            // names the bar's popovers use (design review 26 Nov 11:22: session rows without icons)
            "refresh-cw", "moon", "log-out", "lock", "power",
        ] {
            n.insert(s.to_string());
        }
        n
    }

    #[test]
    fn every_referenced_icon_name_resolves() {
        let root = theme();
        let miss: Vec<_> = referenced_names().into_iter().filter(|n| find_in(&root, n, 48).is_none()).collect();
        assert!(miss.is_empty(), "icon names the apps reference but the Sankasi theme lacks: {miss:?}");
    }

    #[test]
    fn index_theme_is_a_valid_freedesktop_theme() {
        let t = std::fs::read_to_string(theme().join("index.theme")).unwrap();
        assert!(t.contains("[Icon Theme]") && t.contains("Name=Sankasi") && t.contains("Inherits=hicolor"));
        let dirs = t.lines().find_map(|l| l.strip_prefix("Directories=")).unwrap();
        for d in dirs.split(',') {
            assert!(theme().join(d).is_dir(), "listed directory {d} is missing");
            assert!(t.contains(&format!("[{d}]")), "no section for {d}");
        }
    }

    fn all_svgs(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                all_svgs(&p, out);
            } else if p.extension().is_some_and(|x| x == "svg") && p.exists() {
                out.push(p);
            }
        }
    }

    #[test]
    fn every_svg_renders_at_every_size_without_error() {
        let mut v = Vec::new();
        all_svgs(&theme(), &mut v);
        assert!(v.len() > 150, "theme looks empty: {} files", v.len());
        for p in &v {
            for px in [16u32, 24, 32, 48, 64, 128, 256, 512] {
                // symlinked aliases render the same file; skip duplicates of the target at big sizes to stay fast
                if std::fs::symlink_metadata(p).unwrap().file_type().is_symlink() && px != 24 {
                    continue;
                }
                let b = render_file(p, px, [230, 230, 230]).unwrap_or_else(|| panic!("{} does not render at {px}", p.display()));
                assert_eq!((b.width, b.height), (px, px));
            }
        }
    }

    fn ink(b: &IconBitmap) -> usize {
        b.pixels.chunks_exact(4).filter(|c| c[3] > 16).count()
    }

    /// The app icons are not blank and are colourful. BL4422 (design review 4 Dec 17:39 and the owner's rule "flat icons, no gloss") replaced the
    /// old proxy, at least 40 distinct colours from 64 px up, which only gloss and gradient shading met, with what it stood for: each icon is
    /// mostly ink; its tile is a colour (HSV saturation at least 0.15; a grey is under 0.1), not grey, unless design/icons/tile-colors.json gives that app a
    /// neutral tile; and its glyph contrasts with the tile at 3:1 or more.
    #[test]
    fn app_icons_are_not_blank_and_are_colourful_at_each_size() {
        fn lin(c: u8) -> f64 {
            let c = c as f64 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        fn lum(c: &[u8]) -> f64 {
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        }
        fn sat(c: &[u8]) -> f64 {
            let (mx, mn) = (*c[..3].iter().max().unwrap() as f64, *c[..3].iter().min().unwrap() as f64);
            if mx == 0.0 { 0.0 } else { (mx - mn) / mx }
        }
        let hex = |h: &str| -> Vec<u8> { (0..3).map(|i| u8::from_str_radix(&h[1 + 2 * i..3 + 2 * i], 16).unwrap()).collect() };
        // the apps tile-colors.json gives a neutral tile (both stops below the saturation floor)
        let tiles: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo().join("design/icons/tile-colors.json")).unwrap()).unwrap();
        let neutral = |app: &str| {
            let key = app.trim_start_matches("sankasi-");
            tiles["apps"][key].as_object().is_some_and(|t| ["top", "bottom"].iter().all(|k| t[*k].as_str().is_some_and(|h| sat(&hex(h)) < 0.15)))
        };
        for app in ["sankasi-files", "sankasi-terminal", "sankasi-settings", "sankasi-store", "sankasi-welcome", "sankasi-installer", "sankasi-text", GENERIC_APP_ICON] {
            for px in [16u32, 24, 32, 48, 64, 128, 256, 512] {
                let b = render(app, px, [0, 0, 0]).unwrap_or_else(|| panic!("{app} missing at {px}"));
                let total = (px * px) as usize;
                assert!(ink(&b) * 100 / total > 55, "{app} at {px}px is mostly empty ({} of {total})", ink(&b));
                let n = (b.width * b.scale) as usize;
                let at = |x: usize, y: usize| &b.pixels[(y * n + x) * 4..(y * n + x) * 4 + 4];
                // the tile: the median opaque pixel of the column 12 % in, between 30 % and 70 % of the height (left of every glyph)
                let mut column: Vec<&[u8]> = (n * 3 / 10..n * 7 / 10).map(|y| at(n * 12 / 100, y)).filter(|c| c[3] == 255).collect();
                if column.is_empty() {
                    continue; // 16 / 24 px: the tile edge is antialiased there
                }
                column.sort_by_key(|c| c[0] as u32 + c[1] as u32 + c[2] as u32);
                let tile = column[column.len() / 2];
                if !neutral(app) {
                    assert!(sat(tile) >= 0.15, "{app} at {px}px: its tile {tile:?} is grey, not a colour (saturation {:.2})", sat(tile));
                }
                // the glyph: the pixel of the middle that contrasts most with the tile
                let best = (n * 3 / 10..n * 7 / 10)
                    .flat_map(|y| (n * 3 / 10..n * 7 / 10).map(move |x| (x, y)))
                    .map(|(x, y)| at(x, y))
                    .filter(|c| c[3] == 255)
                    .map(|c| { let (a, t) = (lum(c), lum(tile)); (a.max(t) + 0.05) / (a.min(t) + 0.05) })
                    .fold(1.0f64, f64::max);
                if px >= 32 {
                    assert!(best >= 3.0, "{app} at {px}px: its glyph contrasts with its tile at only {best:.2}:1");
                }
            }
        }
    }

    #[test]
    fn symbolic_icons_take_the_tint_and_keep_a_light_stroke() {
        let b = render("system-shutdown", 24, [200, 100, 50]).expect("power icon");
        let drawn: Vec<_> = b.pixels.chunks_exact(4).filter(|c| c[3] > 0).collect();
        assert!(drawn.len() > 20 && drawn.len() < 24 * 24 / 2, "{} drawn pixels", drawn.len());
        assert!(drawn.iter().all(|c| c[0] == 200 && c[1] == 100 && c[2] == 50));
        // different glyphs for the three Power actions (they were identical blue squares)
        let a = render("system-suspend", 24, [255; 3]).unwrap().pixels;
        let r = render("system-reboot", 24, [255; 3]).unwrap().pixels;
        let s = render("system-shutdown", 24, [255; 3]).unwrap().pixels;
        assert!(a != r && r != s && a != s);
    }

    #[test]
    fn unknown_app_name_gets_the_generic_icon_not_nothing() {
        assert!(render("no-such-icon-xyz", 48, [0; 3]).is_none());
        let g = render_app_or_generic("no-such-icon-xyz", 48).expect("generic fallback");
        assert!(ink(&g) > 48 * 48 / 2);
        assert_eq!(g.pixels, render(GENERIC_APP_ICON, 48, [0; 3]).unwrap().pixels);
    }

    #[test]
    fn icons_render_sharp_at_a_buffer_scale() {
        let b = render_scaled("sankasi-files", 32, 2, [0; 3]).unwrap();
        assert_eq!((b.width, b.height, b.scale), (32, 32, 2));
        assert_eq!(b.pixels.len(), 64 * 64 * 4);
        assert!(ink(&b) > 64 * 64 / 2);
    }

    #[test]
    fn file_type_icons_are_colourful_pages_not_symbolic_glyphs() {
        for n in ["text-x-generic", "application-pdf", "image-x-generic", "audio-x-generic", "video-x-generic", "text-x-python",
                  "application-zip", "text-csv", "x-office-document", "application-octet-stream", "inode-directory", "image-png"] {
            let p = find_in(&theme(), n, 64).unwrap_or_else(|| panic!("no icon for {n}"));
            assert!(!is_symbolic(&p), "{n} should be a colourful icon, found {}", p.display());
            let b = render_file(&p, 64, [0; 3]).unwrap();
            let cols: BTreeSet<[u8; 3]> = b.pixels.chunks_exact(4).filter(|c| c[3] == 255).map(|c| [c[0] / 16, c[1] / 16, c[2] / 16]).collect();
            assert!(cols.len() >= 12, "{n} has only {} colours", cols.len());
        }
    }

    fn mean_luma(b: &IconBitmap) -> f32 {
        let (mut sum, mut n) = (0f32, 0f32);
        for c in b.pixels.chunks_exact(4).filter(|c| c[3] == 255) {
            sum += 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
            n += 1.0;
        }
        sum / n.max(1.0)
    }

    #[test]
    fn dark_appearance_app_icons_are_dimmer_and_complete() {
        let root = theme();
        for app in ["sankasi-files", "sankasi-terminal", "sankasi-settings", "sankasi-store", "sankasi-welcome", "sankasi-installer", "sankasi-text",
                    "sankasi-system-monitor", "sankasi-notifications", "sankasi-screenshot", "sankasi-update-checker", "sankasi-authentication",
                    "sankasi-launcher", GENERIC_APP_ICON, "application-x-executable"] {
            for px in [16u32, 24, 64, 256] {
                let l = find_in_with(&root, app, px, false).unwrap();
                let d = find_in_with(&root, app, px, true).unwrap();
                assert!(d.to_string_lossy().contains("Sankasi-Dark"), "{app}@{px} dark resolves to {}", d.display());
                let (lb, db) = (render_file(&l, px.max(48), [0; 3]).unwrap(), render_file(&d, px.max(48), [0; 3]).unwrap());
                assert!(ink(&db) * 100 / (px.max(48) * px.max(48)) as usize > 55, "{app} dark is mostly empty");
                if app != "sankasi-terminal" && app != "sankasi-system-monitor" {
                    assert!(mean_luma(&db) < mean_luma(&lb), "{app}: dark ({}) is not dimmer than light ({})", mean_luma(&db), mean_luma(&lb));
                }
            }
        }
        // symbolic and file-type icons are not duplicated in the dark theme
        let sym = find_in_with(&root, "system-shutdown", 24, true).unwrap();
        assert!(!sym.to_string_lossy().contains("Sankasi-Dark"));
        assert!(find_in_with(&root, "application-pdf", 64, true).unwrap().to_string_lossy().contains("mimetypes"));
    }

    #[test]
    fn dark_index_theme_inherits_the_light_theme() {
        let t = std::fs::read_to_string(repo().join("design/icon-theme/Sankasi-Dark/index.theme")).unwrap();
        assert!(t.contains("Inherits=Sankasi") && t.contains("[scalable/apps]") && t.contains("[16x16/apps]"));
    }

    #[test]
    fn sixteen_px_symbolic_icons_use_the_heavier_stroke() {
        let root = theme();
        for n in ["system-shutdown", "home", "wifi", "trash", "audio-volume-muted", "display"] {
            let small = find_in(&root, n, 16).unwrap();
            let big = find_in(&root, n, 24).unwrap();
            assert!(small.to_string_lossy().contains("/16x16/"), "{n}@16 -> {}", small.display());
            assert!(big.to_string_lossy().contains("/scalable/"), "{n}@24 -> {}", big.display());
            assert!(std::fs::read_to_string(&small).unwrap().contains("stroke-width=\"1.9\""));
            // heavier stroke = more ink at 16 px than the 24 px drawing scaled down
            let a = render_file(&small, 16, [255; 3]).unwrap();
            let b = render_file(&big, 16, [255; 3]).unwrap();
            let (ia, ib): (u32, u32) = (a.pixels.chunks_exact(4).map(|c| c[3] as u32).sum(), b.pixels.chunks_exact(4).map(|c| c[3] as u32).sum());
            assert!(ia > ib, "{n}: 16 px drawing has no more ink ({ia}) than the scaled 24 px one ({ib})");
        }
    }

    #[test]
    fn symbolic_icons_fill_a_consistent_optical_box() {
        // ink bounding box at 96 px of every symbolic icon: not tiny, not overflowing, roughly centred (chevrons, close and the
        // volume steps are deliberately small or anchored, so the box is checked for the rest)
        let mut v = Vec::new();
        all_svgs(&theme().join("scalable"), &mut v);
        let small_by_design = ["go-previous", "go-next", "go-down", "pan-up", "window-close", "view-grid-dots", "audio-volume-low", "audio-volume-medium", "list-remove", "list-add", "object-select", "view-more", "go-up", "go-top", "battery"];
        for p in v.iter().filter(|p| p.file_name().unwrap().to_string_lossy().ends_with("-symbolic.svg") && !std::fs::symlink_metadata(p).unwrap().file_type().is_symlink()) {
            let n = p.file_stem().unwrap().to_string_lossy().to_string();
            if small_by_design.iter().any(|s| n.starts_with(s)) {
                continue;
            }
            let b = render_file(p, 96, [255; 3]).unwrap();
            let (mut x0, mut y0, mut x1, mut y1) = (96u32, 96u32, 0u32, 0u32);
            for (i, c) in b.pixels.chunks_exact(4).enumerate() {
                if c[3] > 20 {
                    let (x, y) = (i as u32 % 96, i as u32 / 96);
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
            let (w, h) = ((x1 - x0) as f32 / 4.0, (y1 - y0) as f32 / 4.0); // in 24-grid units
            let (cx, cy) = ((x0 + x1) as f32 / 8.0, (y0 + y1) as f32 / 8.0);
            assert!(w.max(h) >= 14.0 && w.max(h) <= 21.5, "{n}: extent {w:.1} x {h:.1}");
            assert!((cx - 12.0).abs() <= 1.3 && (cy - 12.0).abs() <= 1.3, "{n}: centre ({cx:.1}, {cy:.1})");
        }
    }

    #[test]
    fn folder_variants_for_files_are_distinct_colourful_folders() {
        let names = ["folder-color", "folder-documents-color", "folder-download-color", "folder-pictures-color", "folder-music-color",
                     "folder-videos-color", "user-desktop-color", "user-home-color"];
        let mut seen: Vec<Vec<u8>> = Vec::new();
        for n in names {
            let p = find_in(&theme(), n, 128).unwrap_or_else(|| panic!("no icon {n}"));
            assert!(!is_symbolic(&p), "{n} must be colourful");
            for px in [32u32, 64, 256] {
                let b = render_file(&p, px, [0; 3]).unwrap();
                assert!(ink(&b) * 100 / (px * px) as usize > 40, "{n}@{px} is mostly empty");
            }
            let b = render_file(&p, 64, [0; 3]).unwrap();
            assert!(!seen.contains(&b.pixels), "{n} looks like another folder");
            seen.push(b.pixels);
        }
        // the plain sidebar names stay symbolic
        for n in ["folder-documents", "user-home", "user-desktop", "folder-music"] {
            assert!(is_symbolic(&find_in(&theme(), n, 24).unwrap()), "{n} stays the symbolic sidebar icon");
        }
    }

    /// Applications without artwork of their own (or with legacy art that did not render) get a tile in the same style: one per
    /// main category, and the common terminals, monitors and editors are drawn by the theme itself.
    #[test]
    fn category_tiles_and_legacy_app_names_resolve_to_colourful_theme_icons() {
        let cats = ["game", "science", "utility", "development", "multimedia", "graphics", "network", "office", "education", "system"];
        let mut seen: Vec<Vec<u8>> = Vec::new();
        for c in cats {
            let n = format!("sankasi-category-{c}");
            for dark in [false, true] {
                let p = find_in_with(&theme(), &n, 64, dark).unwrap_or_else(|| panic!("{n} missing (dark={dark})"));
                let b = render_file(&p, 96, [0; 3]).unwrap();
                assert!(ink(&b) * 100 / (96 * 96) as usize > 55, "{n} is mostly empty");
                if !dark {
                    assert!(!seen.contains(&b.pixels), "{n} looks like another tile");
                    seen.push(b.pixels);
                }
            }
        }
        for (legacy, tile) in [
            ("xterm", "sankasi-terminal"), ("xterm-color", "sankasi-terminal"), ("uxterm", "sankasi-terminal"), ("zutty", "sankasi-terminal"),
            ("htop", "sankasi-system-monitor"), ("btop", "sankasi-system-monitor"),
            ("gvim", "sankasi-text"), ("vim", "sankasi-text"), ("nano", "sankasi-text"),
            ("nvidia-settings", "sankasi-category-system"), ("display-im7.q16", "sankasi-category-graphics"), ("display-im6.q16", "sankasi-category-graphics"),
            ("applications-games", "sankasi-category-game"), ("applications-internet", "sankasi-category-network"),
        ] {
            let a = std::fs::canonicalize(find_in(&theme(), legacy, 48).unwrap_or_else(|| panic!("{legacy} does not resolve"))).unwrap();
            assert_eq!(a.file_stem().unwrap().to_string_lossy(), tile, "{legacy}");
        }
    }

    #[test]
    fn path_traversal_names_do_not_resolve() {
        assert!(find_in(&theme(), "../index", 48).is_none());
        assert!(find_in(&theme(), "scalable/apps/sankasi-files", 48).is_none());
    }

    /// BL1522: every first-party app must have both a colour icon and a
    /// symbolic counterpart at every size directory declared in index.theme.
    /// Third-party apps keep their own hicolor icons (not checked here).
    #[test]
    fn bl1522_first_party_apps_have_colour_and_symbolic_at_all_sizes() {
        const FIRST_PARTY_APPS: &[&str] = &[
            "files", "terminal", "settings", "store", "browser",
            "mail", "calendar", "docs", "sheets", "code",
            "welcome", "installer",
        ];
        let root = theme();
        // Sizes matching the Directories= entries in index.theme:
        // 16x16/apps, 24x24/apps, scalable/apps
        let sizes: &[u32] = &[16, 24, 64];

        for app in FIRST_PARTY_APPS {
            let colour_name = format!("sankasi-{app}");
            let symbolic_name = format!("sankasi-{app}-symbolic");

            for &px in sizes {
                // Colour icon must resolve for both light and dark appearances.
                for dark in [false, true] {
                    let p = find_in_with(&root, &colour_name, px, dark);
                    assert!(
                        p.is_some(),
                        "BL1522: colour icon '{}' missing at {}px (dark={})",
                        colour_name, px, dark
                    );
                }

                // Symbolic icon must resolve (symbolics are appearance-independent).
                let sym = find_in(&root, &symbolic_name, px);
                assert!(
                    sym.is_some(),
                    "BL1522: symbolic icon '{}' missing at {}px",
                    symbolic_name, px
                );
            }
        }
    }

    /// BL1522: index.theme declares Inherits=hicolor,Adwaita so third-party
    /// apps fall through to the system theme rather than getting Sankasi stubs.
    #[test]
    fn bl1522_index_theme_inherits_hicolor_and_adwaita() {
        let root = theme();
        let index = std::fs::read_to_string(root.join("index.theme"))
            .expect("BL1522: index.theme must exist");
        assert!(
            index.contains("Inherits=hicolor,Adwaita"),
            "BL1522: index.theme must declare Inherits=hicolor,Adwaita"
        );
    }

    /// BL1522: negative case — a name that is not a first-party app and has
    /// no Sankasi drawing must NOT resolve inside the Sankasi theme (it falls
    /// through to hicolor/Adwaita at runtime instead).
    #[test]
    fn bl1522_third_party_app_does_not_resolve_in_sankasi() {
        let root = theme();
        // firefox is a third-party app; Sankasi ships no icon for it.
        assert!(
            find_in(&root, "firefox", 64).is_none(),
            "BL1522: third-party 'firefox' must not resolve inside Sankasi"
        );
    }
}
