//! BL3578: the Interface Font Size setting (Settings > Fonts: Small 12, Medium 13, Large 15, Extra Large 17 px), as every process sees it.
//!
//! Settings stores it as `font_size` in `~/.config/sankasi/desktop.json` (apps/settings desktop_config). This module is the one reader: the
//! UI scale is that size over the 13 px body size of the type scale. The toolkit's text (every role-sized `FontCache`), the top bar's text
//! and the compositor's shell surfaces multiply their body-relative sizes by it. The file is looked at once a second at most (the way the
//! selected theme is, `theme::selected_theme_cached`), so a change in Settings reaches every open process live, without a restart.

use std::cell::Cell;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The body size of the type scale (token `type.scale.body.size`): scale 1.0.
pub const BASE_PX: f32 = 13.0;
/// What Settings accepts (desktop_config::set_font_size clamps to the same range).
pub const MIN_PX: f32 = 10.0;
pub const MAX_PX: f32 = 24.0;
const REREAD: Duration = Duration::from_secs(1);

thread_local! {
    static OVERRIDE: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Test seam: this thread sees `px` as the setting (None: read the file again). Tests run one per thread, so this never leaks between them.
pub fn set_override(px: Option<f32>) {
    OVERRIDE.with(|o| o.set(px));
}

/// The font size in desktop.json text: `font_size`, a number in [`MIN_PX`, `MAX_PX`]; 13 when missing or not a number.
pub fn font_px_of(desktop_json: &str) -> f32 {
    serde_json::from_str::<serde_json::Value>(desktop_json)
        .ok()
        .and_then(|v| v.get("font_size").and_then(|n| n.as_f64()))
        .map_or(BASE_PX, |n| (n as f32).clamp(MIN_PX, MAX_PX))
}

fn read_file(home: Option<&Path>) -> f32 {
    let Some(home) = home else { return BASE_PX };
    std::fs::read_to_string(home.join(".config").join("sankasi").join("desktop.json")).map_or(BASE_PX, |t| font_px_of(&t))
}

/// The Interface Font Size now, in px: the setting (re-read at most once a second) or this thread's test override.
pub fn ui_font_px() -> f32 {
    if let Some(px) = OVERRIDE.with(|o| o.get()) {
        return px;
    }
    static C: Mutex<Option<(Instant, f32)>> = Mutex::new(None);
    let mut g = C.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, px)) = g.as_ref() {
        if at.elapsed() < REREAD {
            return *px;
        }
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let px = read_file(home.as_deref());
    *g = Some((Instant::now(), px));
    px
}

/// The multiplier every body-relative text size takes: [`ui_font_px`] over [`BASE_PX`] (1.0 at the default).
pub fn ui_scale() -> f32 {
    ui_font_px() / BASE_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_read_from_font_size_clamped_and_defaults_to_13() {
        assert_eq!(font_px_of(r#"{"font_size": 17}"#), 17.0);
        assert_eq!(font_px_of(r#"{"font_size": 12, "other": 1}"#), 12.0);
        assert_eq!(font_px_of(r#"{"font_size": 99}"#), MAX_PX);
        assert_eq!(font_px_of(r#"{"font_size": 3}"#), MIN_PX);
        assert_eq!(font_px_of(r#"{}"#), BASE_PX);
        assert_eq!(font_px_of("not json"), BASE_PX);
        assert_eq!(font_px_of(r#"{"font_size": "big"}"#), BASE_PX);
    }

    #[test]
    fn the_scale_is_the_size_over_13_and_the_override_is_per_thread() {
        set_override(Some(17.0));
        assert!((ui_scale() - 17.0 / 13.0).abs() < 1e-6);
        let other = std::thread::spawn(|| ui_font_px()).join().unwrap();
        assert!((10.0..=24.0).contains(&other), "another thread does not see this thread's override: {other}");
        set_override(Some(13.0));
        assert_eq!(ui_scale(), 1.0);
        set_override(None);
    }

    #[test]
    fn a_file_in_a_home_is_read() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(".config").join("sankasi");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("desktop.json"), r#"{"font_size": 15}"#).unwrap();
        assert_eq!(read_file(Some(home.path())), 15.0);
        assert_eq!(read_file(Some(Path::new("/nonexistent-home"))), BASE_PX);
        assert_eq!(read_file(None), BASE_PX);
    }
}
