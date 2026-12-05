//! BL3202: shared Help menu and About dialog for Sankasi OS apps.
//!
//! Every app exposes a Help menu (rightmost menubar item) with three entries:
//! - "Keyboard Shortcuts" — opens the shortcut overlay filtered to the current app
//! - "User Guide" — opens `https://docs.sankasi.org/{app_id}/` in the default browser
//! - "About" — opens a 400×300 px about-dialog (`material.popover`, slow-token 360 ms scale 0.96→1.0)
//!
//! The about dialog shows: app icon (64×64), app name (`title2` 20/26 w600),
//! version (`body` 13/18 `text_secondary`), credits (`caption` 12/16 `text_muted`).

use sankasi_toolkit::controls::aa_round_rect;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

/// BL3202: about dialog dimensions per spec.
pub const ABOUT_W: i32 = 400;
pub const ABOUT_H: i32 = 300;
/// BL3202: app icon size in the about dialog.
pub const ICON_SIZE: i32 = 64;
/// BL3202: slow token duration for about-dialog enter animation (look-and-feel.md §9).
pub const ABOUT_ANIM_MS: u64 = 360;
/// BL3202: fast token duration for menu open animation (look-and-feel.md §9).
pub const MENU_OPEN_MS: u64 = 140;

/// BL3202: metadata an app provides for its About dialog and Help menu.
#[derive(Clone, Debug)]
pub struct AppInfo {
    /// Unique app identifier (e.g. "terminal", "settings", "weather").
    pub app_id: &'static str,
    /// Human-readable app name displayed in the About dialog.
    pub app_name: &'static str,
    /// Version string (typically `env!("CARGO_PKG_VERSION")`).
    pub version: &'static str,
    /// Credits line shown at the bottom of the About dialog.
    pub credits: &'static str,
}

/// BL3202: state of the about dialog (animation tracking).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AboutState {
    /// Dialog is closed.
    Closed,
    /// Dialog is animating in (elapsed_ms since open).
    Opening { elapsed_ms: u64 },
    /// Dialog is fully visible.
    Open,
}

impl AboutState {
    /// Whether the dialog is currently visible (opening or fully open).
    pub fn is_visible(self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Animation progress 0.0 → 1.0 over ABOUT_ANIM_MS.
    pub fn progress(self) -> f32 {
        match self {
            Self::Closed => 0.0,
            Self::Opening { elapsed_ms } => {
                (elapsed_ms as f64 / ABOUT_ANIM_MS as f64).min(1.0) as f32
            }
            Self::Open => 1.0,
        }
    }

    /// Scale factor for the enter animation: 0.96 → 1.0 per look-and-feel.md §9.
    pub fn scale(self) -> f32 {
        0.96 + 0.04 * self.progress()
    }

    /// Advance the animation by `delta_ms`. Returns true if still animating.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        match *self {
            Self::Opening { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= ABOUT_ANIM_MS {
                    *self = Self::Open;
                    false
                } else {
                    *self = Self::Opening { elapsed_ms: next };
                    true
                }
            }
            _ => false,
        }
    }
}

/// BL3202: the three Help menu entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpEntry {
    KeyboardShortcuts,
    UserGuide,
    About,
}

impl HelpEntry {
    /// Display label for the menu entry.
    pub fn label(self) -> &'static str {
        match self {
            Self::KeyboardShortcuts => "Keyboard Shortcuts",
            Self::UserGuide => "User Guide",
            Self::About => "About",
        }
    }

    /// All three entries in display order.
    pub fn all() -> [HelpEntry; 3] {
        [Self::KeyboardShortcuts, Self::UserGuide, Self::About]
    }
}

/// BL3202: build the User Guide URL for an app.
pub fn user_guide_url(app_id: &str) -> String {
    format!("https://docs.sankasi.org/{}/", app_id)
}

/// BL3202: open the User Guide URL in the default browser via `xdg-open`.
/// Returns Ok(()) if the command was spawned successfully.
pub fn open_user_guide(app_id: &str) -> Result<(), String> {
    let url = user_guide_url(app_id);
    std::process::Command::new("xdg-open")
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open browser: {}", e))
}

/// BL3202: draw the About dialog overlay centred on the window.
/// Uses `material.popover` background, slow-token scale animation.
pub fn draw_about_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    info: &AppInfo,
    state: AboutState,
    win_w: u32,
    win_h: u32,
) {
    if !state.is_visible() {
        return;
    }

    let scale = state.scale();
    let dw = (ABOUT_W as f32 * scale) as i32;
    let dh = (ABOUT_H as f32 * scale) as i32;
    let dx = ((win_w as i32) - dw) / 2;
    let dy = ((win_h as i32) - dh) / 2;

    // Dim background.
    let dim_alpha = (state.progress() * 120.0) as u8;
    buf.fill_rect_alpha(0, 0, win_w, win_h, [0, 0, 0], dim_alpha);

    // material.popover background per depth-text-glass-rev1.md §2.1.
    let popover_bg = theme.token("popover").unwrap_or([35, 38, 45]);
    aa_round_rect(buf, dx as f32, dy as f32, dw as f32, dh as f32, 12.0, popover_bg);

    // Border.
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    buf.fill_rect(dx, dy, dw as u32, 1, border);
    buf.fill_rect(dx, dy + dh - 1, dw as u32, 1, border);
    buf.fill_rect(dx, dy, 1, dh as u32, border);
    buf.fill_rect(dx + dw - 1, dy, 1, dh as u32, border);

    // App icon placeholder (64×64 centred square in accent colour).
    let icon_x = dx + (dw - ICON_SIZE) / 2;
    let icon_y = dy + 24;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    aa_round_rect(buf, icon_x as f32, icon_y as f32, ICON_SIZE as f32, ICON_SIZE as f32, 12.0, accent);

    // App name: title2 20/26 w600.
    let mut title_font = FontCache::for_role(Role::Title2);
    let name_y = icon_y + ICON_SIZE + 16;
    let name_w = title_font.measure(info.app_name).ceil() as i32;
    draw_text_top(buf, &mut title_font, dx + (dw - name_w) / 2, name_y, info.app_name, theme.fg);

    // Version: body 13/18 text_secondary.
    let mut body_font = FontCache::for_role(Role::Body);
    let ver_y = name_y + 30;
    let ver_text = format!("Version {}", info.version);
    let ver_w = body_font.measure(&ver_text).ceil() as i32;
    let text_sec = theme.token("text_secondary").unwrap_or([160, 165, 175]);
    draw_text_top(buf, &mut body_font, dx + (dw - ver_w) / 2, ver_y, &ver_text, text_sec);

    // Credits: caption 12/16 text_muted.
    let mut cap_font = FontCache::for_role(Role::Caption);
    let cred_y = ver_y + 28;
    let cred_w = cap_font.measure(info.credits).ceil() as i32;
    let muted = theme.token("text_muted").unwrap_or([146, 156, 168]);
    draw_text_top(buf, &mut cap_font, dx + (dw - cred_w) / 2, cred_y, info.credits, muted);

    // Close button at bottom.
    let btn_label = "Close";
    let btn_w: i32 = 80;
    let btn_h: i32 = 32;
    let btn_x = dx + (dw - btn_w) / 2;
    let btn_y = dy + dh - btn_h - 20;
    aa_round_rect(buf, btn_x as f32, btn_y as f32, btn_w as f32, btn_h as f32, 6.0, accent);
    let bl_w = body_font.measure(btn_label).ceil() as i32;
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    draw_text_top(buf, &mut body_font, btn_x + (btn_w - bl_w) / 2, btn_y + 8, btn_label, accent_fg);
}

/// BL3202: check if a click hits the About dialog's close button.
/// Returns true if the click should close the dialog.
pub fn about_close_hit(x: i32, y: i32, win_w: u32, win_h: u32) -> bool {
    let dw = ABOUT_W;
    let dh = ABOUT_H;
    let dx = ((win_w as i32) - dw) / 2;
    let dy = ((win_h as i32) - dh) / 2;
    let btn_w: i32 = 80;
    let btn_h: i32 = 32;
    let btn_x = dx + (dw - btn_w) / 2;
    let btn_y = dy + dh - btn_h - 20;
    x >= btn_x && x < btn_x + btn_w && y >= btn_y && y < btn_y + btn_h
}

#[cfg(test)]
mod bl3202_tests {
    use super::*;

    #[test]
    fn bl3202_about_dimensions_match_spec() {
        assert_eq!(ABOUT_W, 400, "BL3202: about dialog width must be 400 px");
        assert_eq!(ABOUT_H, 300, "BL3202: about dialog height must be 300 px");
    }

    #[test]
    fn bl3202_icon_size_is_64px() {
        assert_eq!(ICON_SIZE, 64, "BL3202: app icon must be 64×64 px");
    }

    #[test]
    fn bl3202_about_anim_ms_is_slow_token() {
        assert_eq!(ABOUT_ANIM_MS, 360, "BL3202: about dialog animation must use slow token (360 ms)");
    }

    #[test]
    fn bl3202_menu_open_ms_is_fast_token() {
        assert_eq!(MENU_OPEN_MS, 140, "BL3202: menu open animation must use fast token (140 ms)");
    }

    #[test]
    fn bl3202_help_entries_are_three() {
        assert_eq!(HelpEntry::all().len(), 3, "BL3202: Help menu must have exactly 3 entries");
    }

    #[test]
    fn bl3202_help_entry_labels() {
        assert_eq!(HelpEntry::KeyboardShortcuts.label(), "Keyboard Shortcuts");
        assert_eq!(HelpEntry::UserGuide.label(), "User Guide");
        assert_eq!(HelpEntry::About.label(), "About");
    }

    #[test]
    fn bl3202_user_guide_url_format() {
        let url = user_guide_url("terminal");
        assert_eq!(url, "https://docs.sankasi.org/terminal/", "BL3202: URL must follow docs.sankasi.org/{{app-id}}/ pattern");
    }

    #[test]
    fn bl3202_about_state_closed_not_visible() {
        assert!(!AboutState::Closed.is_visible());
    }

    #[test]
    fn bl3202_about_state_opening_is_visible() {
        assert!(AboutState::Opening { elapsed_ms: 100 }.is_visible());
    }

    #[test]
    fn bl3202_about_state_open_is_visible() {
        assert!(AboutState::Open.is_visible());
    }

    #[test]
    fn bl3202_about_scale_starts_at_096() {
        let s = AboutState::Opening { elapsed_ms: 0 }.scale();
        assert!((s - 0.96).abs() < 0.001, "BL3202: initial scale must be 0.96, got {}", s);
    }

    #[test]
    fn bl3202_about_scale_ends_at_100() {
        let s = AboutState::Open.scale();
        assert!((s - 1.0).abs() < 0.001, "BL3202: final scale must be 1.0, got {}", s);
    }

    #[test]
    fn bl3202_about_tick_completes_at_360ms() {
        let mut state = AboutState::Opening { elapsed_ms: 0 };
        let still = state.tick(360);
        assert!(!still, "BL3202: animation must complete at 360 ms");
        assert_eq!(state, AboutState::Open);
    }

    #[test]
    fn bl3202_about_tick_in_progress() {
        let mut state = AboutState::Opening { elapsed_ms: 0 };
        let still = state.tick(100);
        assert!(still, "BL3202: animation must still be in progress at 100 ms");
        assert!(matches!(state, AboutState::Opening { elapsed_ms: 100 }));
    }

    #[test]
    fn bl3202_about_close_hit_inside_button() {
        // Centre of a 800×600 window: button is centred horizontally near bottom.
        let hit = about_close_hit(400, 414, 800, 600);
        assert!(hit, "BL3202: click at centre-bottom must hit close button");
    }

    #[test]
    fn bl3202_about_close_hit_outside_button() {
        let hit = about_close_hit(0, 0, 800, 600);
        assert!(!hit, "BL3202: click at top-left must not hit close button");
    }

    #[test]
    fn bl3202_about_dialog_renders_nonzero_pixels() {
        let info = AppInfo {
            app_id: "test-app",
            app_name: "Test App",
            version: "1.0.0",
            credits: "Sankasi OS Team",
        };
        let (w, h) = (800u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        draw_about_dialog(&mut buf, &theme, &info, AboutState::Open, w, h);
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
        assert!(drawn > 1000, "BL3202: about dialog must render significant content, got {} pixels", drawn);
    }
}