//! BL9844 (design-gap/wallpaper-applied-state): the picture and the fit every connected display shows, read from the
//! configuration the person saved (`desktop.json`) with the compositor's own rule.
//!
//! The compositor (`sankasi_compositor::shell::wallpaper_choice_for`) reads desktop.json and resolves each output: the
//! display's own `wallpaper_per_output` / `fit_mode_per_output` entry, else a slideshow's picture when the slideshow is
//! on and the display has none of its own, else the global `wallpaper`; a `dynamic-` family is that family's light or
//! dark picture by the clock; then the picture is looked up in the wallpaper directories, else `/etc/sankasi/wallpaper`,
//! else the platform default, else `fjord`. `fit_mode_per_output` is a display's own whatever its text, else the global
//! `wallpaper_fit_mode`, parsed by `WallpaperFitMode::from_str`. The functions here call those very functions, so they
//! cannot drift from the desktop; Settings' preview and selection mark ask them (per display), and the agreement test
//! asks them beside the pane.

use sankasi_compositor::{
    config::platform_files as pf,
    decode::WallpaperFitMode,
    shell,
};
use std::path::{Path, PathBuf};

/// What one connected display shows: the picture's file (the desktop's own reading of desktop.json) and the fit it is
/// drawn at. An empty `path` is the plain desktop: nothing resolved (no picture file, no default, nothing forced).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Displayed {
    /// the display's output name (`eDP-1`, `DP-1`, ...).
    pub output: String,
    /// the file the desktop draws for it (its file name without the extension is the picture's id).
    pub path: PathBuf,
    /// the fit the desktop draws it at.
    pub fit: WallpaperFitMode,
    /// the slideshow is on and this display has no picture of its own: the desktop shows a slideshow picture of the
    /// moment, which no id names (the gallery marks nothing for it).
    pub slideshow: bool,
}

/// The connected displays' names: the compositor's active output state (`desktop_config::list_outputs`), a name once.
pub fn connected_outputs() -> Vec<String> {
    let mut names: Vec<String> = crate::desktop_config::list_outputs().into_iter().map(|d| d.name).collect();
    names.sort();
    names.dedup();
    names
}

/// What `output` shows now, by the compositor's own reading of desktop.json (`wallpaper_choice_for`, a fresh reading).
pub fn displayed(output: &str) -> Displayed {
    let (path, fit) = shell::wallpaper_choice_for(output);
    Displayed {
        output: output.to_string(),
        path: PathBuf::from(path),
        fit,
        slideshow: slideshow_now(&crate::desktop_config::load(), output),
    }
}

/// What every connected display shows (the same order as [`connected_outputs`]).
pub fn displayed_all() -> Vec<Displayed> {
    connected_outputs().iter().map(|o| displayed(o)).collect()
}

/// True when the slideshow is on (minutes above 0) and `output` holds no picture of its own: the desktop shows a
/// slideshow picture of the moment (the folder slideshow's, else the pool's), by the compositor's own rule
/// (`effective_setting`).
pub fn slideshow_now(cfg: &crate::desktop_config::DesktopConfig, output: &str) -> bool {
    let own = cfg.wallpaper_per_output.get(output).is_some_and(|s| !s.is_empty());
    if own || cfg.wallpaper_slideshow_minutes == 0 {
        return false;
    }
    let folder = cfg.wallpaper_slideshow_folder.trim();
    if !folder.is_empty() {
        return !sankasi_slideshow::slideshow_folder::enumerate_images(Path::new(folder)).is_empty();
    }
    !shell::slideshow_pool_ids(&cfg.wallpaper_slideshow_pool).is_empty()
}

/// The picture file the desktop shows for `output`: [`displayed`]'s path's name without its extension, or `None` for the
/// plain desktop (nothing resolved).
pub fn shown_stem(output: &str) -> Option<String> {
    let d = displayed(output);
    d.path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}

/// The fit name the desktop uses for `output`: [`WallpaperFitMode::from_str`] over desktop.json's `fit_mode_per_output`
/// entry for it, else the global `wallpaper_fit_mode` ("fill", "fit", "center", "tile").
pub fn shown_fit(output: &str) -> &'static str {
    let cfg = crate::desktop_config::load();
    let mode = cfg
        .fit_mode_per_output
        .get(output)
        .map(String::as_str)
        .unwrap_or(cfg.wallpaper_fit_mode.as_str());
    WallpaperFitMode::from_str(mode).as_str()
}

/// The fit of the pane's own Placement control ("fill", "fit", "stretch", "centre" — the pane writes `centre`, the
/// compositor knows `center`) as the compositor parses it (the same `WallpaperFitMode::from_str`): the pane's Stretch is
/// the compositor's Fill, so a placement control the desktop fits as Fill is marked Fill.
pub fn fit_name_for(pane_mode: &str) -> &'static str {
    WallpaperFitMode::from_str(pane_mode).as_str()
}

/// A display's own fit entry wins whatever its text: a display the pane's Placement set to "stretch" (which the
/// compositor does not know and fits as Fill) is still that display's, not the global mode.
pub fn fit_for(cfg: &crate::desktop_config::DesktopConfig, output: &str) -> WallpaperFitMode {
    let mode = cfg
        .fit_mode_per_output
        .get(output)
        .map(String::as_str)
        .unwrap_or(cfg.wallpaper_fit_mode.as_str());
    WallpaperFitMode::from_str(mode)
}

/// Whether `path` is the file of picture `id` (`<id>.<ext>`, `<id>-dark.jpg`, `<id>-light.jpg` or `<id>-<res>.<ext>`),
/// whatever directory it is in.
pub fn picture_file_of(path: &Path, id: &str) -> bool {
    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { return false };
    stem == id
        || stem == format!("{id}-dark")
        || stem == format!("{id}-light")
        || stem
            .strip_prefix(&format!("{id}-"))
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_config as dc;

    fn cfg_with(f: impl FnOnce(&mut dc::DesktopConfig)) -> dc::DesktopConfig {
        let mut cfg = dc::DesktopConfig::default();
        f(&mut cfg);
        cfg
    }

    #[test]
    fn a_display_own_entry_wins_whatever_its_text() {
        let cfg = cfg_with(|c| {
            c.wallpaper_fit_mode = "fit".into();
            c.fit_mode_per_output.insert("DP-1".into(), "stretch".into());
        });
        assert_eq!(fit_for(&cfg, "DP-1"), WallpaperFitMode::Fill, "stretch is the compositor's Fill");
        assert_eq!(fit_for(&cfg, "eDP-1"), WallpaperFitMode::Fit, "the global mode");
        let cfg = cfg_with(|c| {
            c.wallpaper = Some("aurora".into());
            c.wallpaper_per_output.insert("DP-1".into(), "".into());
        });
        assert!(!slideshow_now(&cfg, "DP-1"), "a slideshow off is no slideshow");
        let cfg = cfg_with(|c| {
            c.wallpaper = Some("aurora".into());
            c.wallpaper_slideshow_minutes = 30;
            c.wallpaper_per_output.insert("DP-1".into(), "".into());
        });
        assert!(slideshow_now(&cfg, "DP-1"), "an empty own entry is no picture of its own");
        let cfg = cfg_with(|c| {
            c.wallpaper = Some("aurora".into());
            c.wallpaper_per_output.insert("DP-1".into(), "fjord".into());
        });
        assert!(!slideshow_now(&cfg, "DP-1"), "a display with its own picture is never a slideshow");
    }

    #[test]
    fn a_picture_file_is_recognised_by_name_only() {
        let p = |s: &str| PathBuf::from("/anywhere").join(s);
        assert!(picture_file_of(&p("aurora.png"), "aurora"));
        assert!(!picture_file_of(&p("sk-dusk-light.png"), "dynamic-dusk"), "the family's variant is the family's picture, not a file of its own");
        assert!(picture_file_of(&p("sk-dusk-light.png"), "sk-dusk"), "the variant is the family's picture");
        assert!(picture_file_of(&p("aurora-dark.jpg"), "aurora"));
        assert!(picture_file_of(&p("aurora-3840.png"), "aurora"));
        assert!(!picture_file_of(&p("aurora.png"), "fjord"));
        assert!(!picture_file_of(&p("not-aurora-2.png"), "aurora"), "a digit run is a resolution, not a name");
        assert!(!picture_file_of(&p("aurora-x.png"), "aurora"));
    }

    #[test]
    fn the_pane_modes_parse_as_the_compositor_parses_them() {
        assert_eq!(fit_name_for("fill"), "fill");
        assert_eq!(fit_name_for("fit"), "fit");
        assert_eq!(fit_name_for("stretch"), "fill", "the pane's Stretch is the compositor's Fill");
        assert_eq!(fit_name_for("centre"), "fill", "the pane writes centre, the compositor knows center");
    }
}