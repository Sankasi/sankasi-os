//! BL10031: the Controls Gallery window: every shared control in every state, Light and Dark (sankasi_toolkit::gallery).
//! `sankasi-settings --controls-gallery [dark|light]` opens it, and so does SANKASI_CONTROLS_GALLERY=dark|light|both (the the test machine tour). It is a window
//! of its own, not a pane: it is not in the sidebar, in the search or in the single-instance handover.
use sankasi_toolkit::gallery::{self, View};

const FLAG: &str = "--controls-gallery";

/// The view asked for by the command line or the environment value, if the gallery is asked for at all.
pub fn requested(args: &[String], env: Option<&str>) -> Option<View> {
    if let Some(v) = args.iter().find_map(|a| a.strip_prefix(FLAG)?.strip_prefix('=')) {
        return Some(View::parse(v));
    }
    match args.iter().position(|a| a == FLAG) {
        Some(i) => Some(View::parse(args.get(i + 1).map_or("", String::as_str))),
        None => env.filter(|v| !v.is_empty()).map(View::parse),
    }
}

/// Run the window when it was asked for: true when this process was the gallery.
/// Its app id is its own: the compositor keeps windows of sankasi-settings 900 px wide, too narrow for the page.
pub fn run_if_requested() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(view) = requested(&args, std::env::var("SANKASI_CONTROLS_GALLERY").ok().as_deref()) else { return false };
    let theme = sankasi_ui::theme::current_theme();
    if let Err(e) = gallery::run(view, "sankasi-controls-gallery", theme.token("accent").unwrap_or(theme.accent)) {
        eprintln!("sankasi-settings: the Controls Gallery: {e}");
        std::process::exit(1);
    }
    true
}

/// Open the gallery from the About pane, in a process of its own.
pub fn open() -> std::io::Result<()> {
    let mut child = std::process::Command::new(std::env::current_exe()?).arg(FLAG).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::hits::{self, Act};
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl10031_the_flag_and_the_environment_choose_the_view() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested(&args(&["--controls-gallery", "light"]), None), Some(View::Light));
        assert_eq!(requested(&args(&["--controls-gallery=dark"]), None), Some(View::Dark));
        assert_eq!(requested(&args(&["--controls-gallery"]), None), Some(View::Both));
        assert_eq!(requested(&args(&[]), Some("dark")), Some(View::Dark));
        assert_eq!(requested(&args(&["--panel", "about"]), None), None);
    }

    #[test]
    fn bl10031_about_shows_the_link_only_with_the_technical_details_open() {
        let shown = || {
            hits::clear();
            let mut buf = Renderer::new(900, 900);
            let flow = crate::about_updates::UpdateFlow::new();
            crate::panels::draw_about_at(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), 0, 0, 640, &flow, std::time::Instant::now());
            hits::all().into_iter().find(|h| h.act == Act::ControlsGallery)
        };
        if crate::panels::build_identifier_open() { crate::panels::toggle_build_identifier(); }
        assert!(shown().is_none(), "hidden while the details are closed");
        crate::panels::toggle_build_identifier();
        let hit = shown();
        crate::panels::toggle_build_identifier();
        assert!(hit.is_some(), "in the open details");
    }
}
