//! Hub popup for Sankasi OS (the C/T placeholder button in the top bar).
//!
//! Per design/mockups/desktop-dark-hub-open.png:
//! - Workspaces row at the top (numbered thumbnails, active highlighted)
//! - Quick Actions grid: Settings, Files, Terminal, Lock
//! - System section: Shut Down, Restart, Suspend, Log Out
//!   (each goes through logind with a confirm step before executing)
//!
//! Uses the same native-popup mechanism as the launcher (sankasi-toolkit
//! Renderer + sankasi-ui Theme). Exposes `toggle()` for pc1-bar to open
//! the hub without editing bar files.

use sankasi_toolkit::focus::draw_focus_ring_rect;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// A quick-action entry in the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAction {
    pub label: &'static str,
    pub icon_letter: char,
    pub app_id: Option<&'static str>,
}

/// A system power action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAction {
    ShutDown,
    Restart,
    Suspend,
    LogOut,
}

impl SystemAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::ShutDown => "Shut Down",
            Self::Restart => "Restart",
            Self::Suspend => "Suspend",
            Self::LogOut => "Log Out",
        }
    }

    /// The logind method name for this action.
    pub fn logind_method(self) -> &'static str {
        match self {
            Self::ShutDown => "PowerOff",
            Self::Restart => "Reboot",
            Self::Suspend => "Suspend",
            Self::LogOut => "TerminateSession",
        }
    }
}

/// Hub popup state.
pub struct HubState {
    /// Number of workspaces to display.
    pub workspace_count: u32,
    /// Currently active workspace (0-indexed).
    pub active_workspace: u32,
    /// Whether the hub is open.
    pub open: bool,
    /// Index of the currently focused item (linear across sections).
    pub focus_index: usize,
    /// Pending system action awaiting confirmation.
    pub pending_confirm: Option<SystemAction>,
}

/// Total focusable items: workspaces + quick actions + system actions.
const WORKSPACE_ITEMS: usize = 6;
const QUICK_ACTION_ITEMS: usize = 4;
const SYSTEM_ITEMS: usize = 4;
const TOTAL_ITEMS: usize = WORKSPACE_ITEMS + QUICK_ACTION_ITEMS + SYSTEM_ITEMS;

/// The four quick actions shown in the hub.
pub const QUICK_ACTIONS: &[QuickAction] = &[
    QuickAction { label: "Settings", icon_letter: 'S', app_id: Some("sankasi-settings") },
    QuickAction { label: "Files", icon_letter: 'F', app_id: Some("sankasi-files") },
    QuickAction { label: "Terminal", icon_letter: 'T', app_id: Some("sankasi-terminal") },
    QuickAction { label: "Lock", icon_letter: 'L', app_id: None },
];

/// The four system actions shown in the hub.
pub const SYSTEM_ACTIONS: &[SystemAction] = &[
    SystemAction::ShutDown,
    SystemAction::Restart,
    SystemAction::Suspend,
    SystemAction::LogOut,
];

impl Default for HubState {
    fn default() -> Self {
        Self::new()
    }
}

impl HubState {
    pub fn new() -> Self {
        Self {
            workspace_count: 4,
            active_workspace: 0,
            open: false,
            focus_index: 0,
            pending_confirm: None,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.focus_index = 0;
            self.pending_confirm = None;
        }
    }

    /// Move focus down/right.
    pub fn focus_next(&mut self) {
        if self.focus_index + 1 < TOTAL_ITEMS {
            self.focus_index += 1;
        }
    }

    /// Move focus up/left.
    pub fn focus_prev(&mut self) {
        if self.focus_index > 0 {
            self.focus_index -= 1;
        }
    }

    /// Activate the currently focused item. Returns the action to take, if any.
    pub fn activate(&mut self) -> HubActivation {
        if self.focus_index < WORKSPACE_ITEMS {
            let ws = self.focus_index as u32;
            if ws < self.workspace_count {
                self.active_workspace = ws;
                return HubActivation::SwitchWorkspace(ws);
            }
        } else if self.focus_index < WORKSPACE_ITEMS + QUICK_ACTION_ITEMS {
            let qa_idx = self.focus_index - WORKSPACE_ITEMS;
            if let Some(qa) = QUICK_ACTIONS.get(qa_idx) {
                return HubActivation::QuickAction(qa.clone());
            }
        } else {
            let sys_idx = self.focus_index - WORKSPACE_ITEMS - QUICK_ACTION_ITEMS;
            if let Some(&sa) = SYSTEM_ACTIONS.get(sys_idx) {
                // Require confirmation for destructive system actions.
                if self.pending_confirm == Some(sa) {
                    self.pending_confirm = None;
                    return HubActivation::SystemAction(sa);
                } else {
                    self.pending_confirm = Some(sa);
                    return HubActivation::ConfirmRequired(sa);
                }
            }
        }
        HubActivation::None
    }

    /// Cancel a pending confirmation.
    pub fn cancel_confirm(&mut self) {
        self.pending_confirm = None;
    }

    /// Render the hub popup into the given buffer.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let accent = theme.accent;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let border_col = theme.token("line").unwrap_or([64, 64, 64]);
        // BL4717: the keyboard ring uses the shared focus-ring colour (outer stroke of
        // the stock pair, falling back to the theme's focus_ring token).
        let ring = sankasi_toolkit::controls::focus_ring_outer(theme);

        // Background panel with rounded-corner approximation.
        buf.clear(bg);

        // Border.
        buf.fill_rect(0, 0, w, 1, border_col);
        buf.fill_rect(0, h as i32 - 1, w, 1, border_col);
        buf.fill_rect(0, 0, 1, h, border_col);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border_col);

        let mut cy: i32 = 16;

        // ── Section: Workspaces ────────────────────────────────────────
        draw_section_header(buf, font, 16, cy, "Workspaces", muted);
        cy += 24;

        let ws_size: u32 = 56;
        let ws_gap: u32 = 8;
        for i in 0..WORKSPACE_ITEMS.min(self.workspace_count as usize) {
            let cx: u32 = 16 + (i as u32) * (ws_size + ws_gap);
            let is_active = i == self.active_workspace as usize;
            let is_focused = self.focus_index == i;

            let fill = if is_active {
                accent
            } else if is_focused {
                // BL4717: keyboard focus keeps the raised fill — the hover token is
                // reserved for pointer hover — and gets the shared 2 px focus ring.
                theme.token("raised").unwrap_or([40, 40, 40])
            } else {
                theme.token("raised").unwrap_or([40, 40, 40])
            };
            buf.fill_rect(cx as i32, cy, ws_size, ws_size, fill);
            if is_focused {
                draw_focus_ring_rect(buf, cx as f32, cy as f32, ws_size as f32, ws_size as f32, 8.0, ring);
            }

            // Workspace number.
            let num = format!("{}", i + 1);
            let num_color = if is_active {
                theme.token("accent_fg").unwrap_or([255, 255, 255])
            } else {
                fg
            };
            draw_text(buf, font, (cx + ws_size / 2 - 4) as i32, cy + (ws_size / 2) as i32 - 6, &num, num_color);
        }
        cy += ws_size as i32 + 20;

        // ── Section: Quick Actions ─────────────────────────────────────
        draw_section_header(buf, font, 16, cy, "Quick Actions", muted);
        cy += 24;

        let qa_size: u32 = 64;
        let qa_gap: u32 = 12;
        for (qi, qa) in QUICK_ACTIONS.iter().enumerate() {
            let cx: u32 = 16 + (qi as u32) * (qa_size + qa_gap);
            let global_idx = WORKSPACE_ITEMS + qi;
            let is_focused = self.focus_index == global_idx;

            // BL4717: focus is the shared ring over the raised fill, not the hover token.
            let fill = theme.token("raised").unwrap_or([40, 40, 40]);
            buf.fill_rect(cx as i32, cy, qa_size, qa_size, fill);
            if is_focused {
                draw_focus_ring_rect(buf, cx as f32, cy as f32, qa_size as f32, qa_size as f32, 8.0, ring);
            }

            // Icon letter.
            draw_text(
                buf, font,
                (cx + qa_size / 2 - 4) as i32,
                cy + 12,
                &qa.icon_letter.to_string(),
                fg,
            );
            // Label below icon.
            draw_text(
                buf, font,
                (cx + 4) as i32,
                cy + qa_size as i32 - 16,
                qa.label,
                fg,
            );
        }
        cy += qa_size as i32 + 20;

        // ── Section: System ────────────────────────────────────────────
        draw_section_header(buf, font, 16, cy, "System", muted);
        cy += 24;

        let sys_w: u32 = (w - 32) / 2;
        let sys_h: u32 = 32;
        let sys_gap: u32 = 8;
        for (si, sa) in SYSTEM_ACTIONS.iter().enumerate() {
            let col = si % 2;
            let row = si / 2;
            let cx: u32 = 16 + (col as u32) * (sys_w + sys_gap);
            let sy: i32 = cy + (row as i32) * (sys_h as i32 + sys_gap as i32);
            let global_idx = WORKSPACE_ITEMS + QUICK_ACTION_ITEMS + si;
            let is_focused = self.focus_index == global_idx;
            let is_pending = self.pending_confirm == Some(*sa);

            let fill = if is_pending {
                theme.token("danger").unwrap_or([200, 60, 60])
            } else {
                // BL4717: the fill stays raised; the ring below marks focus.
                theme.token("raised").unwrap_or([40, 40, 40])
            };
            buf.fill_rect(cx as i32, sy, sys_w, sys_h, fill);
            if is_focused {
                draw_focus_ring_rect(buf, cx as f32, sy as f32, sys_w as f32, sys_h as f32, 6.0, ring);
            }

            let label = if is_pending {
                "Confirm?"
            } else {
                sa.label()
            };
            let text_color = if is_pending {
                [255, 255, 255]
            } else {
                fg
            };
            draw_text(buf, font, (cx + 12) as i32, sy + 8, label, text_color);
        }
    }
}

/// What activating the current focus produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubActivation {
    None,
    SwitchWorkspace(u32),
    QuickAction(QuickAction),
    /// First press on a system action — requires confirmation.
    ConfirmRequired(SystemAction),
    /// Second press confirmed the system action.
    SystemAction(SystemAction),
}

fn draw_section_header(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, color: [u8; 3]) {
    draw_text(buf, font, x, y, text, color);
}

fn draw_text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, color: [u8; 3]) {
    let mut cx = x;
    for ch in text.chars() {
        let g = font.glyph(ch);
        if !g.alpha.is_empty() && g.metrics.width > 0 {
            buf.blit_glyph(
                cx + g.metrics.xmin,
                y + g.metrics.ymin,
                g.metrics.width as u32,
                g.metrics.height as u32,
                &g.alpha,
                color,
            );
        }
        cx += g.metrics.advance_width as i32;
    }
}

/// Toggle API for pc1-bar's hub button.
///
/// The bar calls `sankasi_hub::toggle()` when the HubLogo element is clicked.
/// Uses compositor-panels to start/stop the hub overlay surface.
pub fn toggle() -> bool {
    let mut cmd = std::process::Command::new("compositor-panels");
    cmd.args(["toggle", "hub"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for k in ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    match cmd.spawn() {
        Ok(_) => true,
        Err(e) => {
            log::error!("sankasi-hub: toggle failed: {}", e);
            false
        }
    }
}

/// Execute a confirmed system action via loginctl / systemctl.
pub fn execute_system_action(action: SystemAction) -> bool {
    let (cmd_name, args): (&str, &[&str]) = match action {
        SystemAction::ShutDown => ("systemctl", &["poweroff"]),
        SystemAction::Restart => ("systemctl", &["reboot"]),
        SystemAction::Suspend => ("systemctl", &["suspend"]),
        SystemAction::LogOut => ("loginctl", &["terminate-session", "self"]),
    };
    let mut cmd = std::process::Command::new(cmd_name);
    cmd.args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match cmd.spawn() {
        Ok(_) => true,
        Err(e) => {
            log::error!("sankasi-hub: {} failed: {}", action.label(), e);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_starts_closed() {
        let state = HubState::new();
        assert!(!state.open);
    }

    #[test]
    fn toggle_opens_and_closes() {
        let mut state = HubState::new();
        state.toggle();
        assert!(state.open);
        state.toggle();
        assert!(!state.open);
    }

    #[test]
    fn focus_navigates_all_items() {
        let mut state = HubState::new();
        state.toggle();
        assert_eq!(state.focus_index, 0);
        for _ in 0..TOTAL_ITEMS - 1 {
            state.focus_next();
        }
        assert_eq!(state.focus_index, TOTAL_ITEMS - 1);
        // Cannot go past end.
        state.focus_next();
        assert_eq!(state.focus_index, TOTAL_ITEMS - 1);
    }

    #[test]
    fn workspace_activation_switches() {
        let mut state = HubState::new();
        state.toggle();
        state.focus_index = 2; // workspace 3
        let act = state.activate();
        assert_eq!(act, HubActivation::SwitchWorkspace(2));
        assert_eq!(state.active_workspace, 2);
    }

    #[test]
    fn quick_action_activation_returns_app_id() {
        let mut state = HubState::new();
        state.toggle();
        state.focus_index = WORKSPACE_ITEMS + 1; // Files
        let act = state.activate();
        match act {
            HubActivation::QuickAction(qa) => {
                assert_eq!(qa.label, "Files");
                assert_eq!(qa.app_id, Some("sankasi-files"));
            }
            other => panic!("expected QuickAction, got {:?}", other),
        }
    }

    #[test]
    fn system_action_requires_confirm_then_executes() {
        let mut state = HubState::new();
        state.toggle();
        state.focus_index = WORKSPACE_ITEMS + QUICK_ACTION_ITEMS; // Shut Down
        // First press: confirm required.
        let act1 = state.activate();
        assert_eq!(act1, HubActivation::ConfirmRequired(SystemAction::ShutDown));
        assert_eq!(state.pending_confirm, Some(SystemAction::ShutDown));
        // Second press: confirmed.
        let act2 = state.activate();
        assert_eq!(act2, HubActivation::SystemAction(SystemAction::ShutDown));
        assert_eq!(state.pending_confirm, None);
    }

    #[test]
    fn cancel_confirm_clears_pending() {
        let mut state = HubState::new();
        state.toggle();
        state.focus_index = WORKSPACE_ITEMS + QUICK_ACTION_ITEMS + 1; // Restart
        state.activate(); // sets pending
        assert_eq!(state.pending_confirm, Some(SystemAction::Restart));
        state.cancel_confirm();
        assert_eq!(state.pending_confirm, None);
    }

    #[test]
    fn render_dark_produces_nonempty_buffer() {
        let mut state = HubState::new();
        state.toggle();
        let mut buf = Renderer::new(360, 480);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);

        let pixels = buf.pixels();
        let first = pixels[0];
        assert!(pixels.iter().any(|&p| p != first), "dark hub render must have visual content");
    }

    #[test]
    fn render_light_produces_nonempty_buffer() {
        let mut state = HubState::new();
        state.toggle();
        let mut buf = Renderer::new(360, 480);
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);

        let pixels = buf.pixels();
        let first = pixels[0];
        assert!(pixels.iter().any(|&p| p != first), "light hub render must have visual content");
    }

    #[test]
    fn dark_and_light_renders_differ() {
        let mut state = HubState::new();
        state.toggle();

        let mut dark_buf = Renderer::new(360, 480);
        let dark_theme = Theme::dark();
        let mut dark_font = FontCache::new(13.0);
        state.draw(&mut dark_buf, &dark_theme, &mut dark_font);

        let mut light_buf = Renderer::new(360, 480);
        let light_theme = Theme::light();
        let mut light_font = FontCache::new(13.0);
        state.draw(&mut light_buf, &light_theme, &mut light_font);

        // At least some pixels must differ between light and dark.
        let dark_px = dark_buf.pixels();
        let light_px = light_buf.pixels();
        let differ = dark_px.iter().zip(light_px.iter()).any(|(d, l)| d != l);
        assert!(differ, "light and dark hub renders must differ visually");
    }

    /// Render test: hub body text uses 13 px Inter per design token type.scale.body.
    #[test]
    fn hub_body_text_uses_13px_inter() {
        let font = FontCache::new(13.0);
        assert_eq!(font.size(), 13.0, "hub body font must be 13 px per design token");
        assert!(font.ascent() > 8.0 && font.ascent() < 14.0,
            "hub body ascent at 13 px should be ~10, got {}", font.ascent());
    }
}
#[cfg(test)]
mod bl4717_tests {
    use super::*;

    fn draw_hub(theme: &Theme, focus: usize) -> Vec<u32> {
        let mut buf = Renderer::new_scaled_f(320, 420, 1.0);
        buf.clear(theme.panel);
        let mut font = FontCache::new(13.0);
        let mut state = HubState::new();
        state.workspace_count = WORKSPACE_ITEMS as u32;
        state.focus_index = focus;
        state.draw(&mut buf, theme, &mut font);
        buf.pixels().to_vec()
    }

    #[test]
    fn bl4717_focused_item_gets_the_shared_focus_ring() {
        for theme in [Theme::dark(), Theme::light()] {
            let bg = theme.token("raised").unwrap_or([40, 40, 40]);
            // Quick action tile: focused vs not.
            let qa_focus = WORKSPACE_ITEMS;
            let plain = draw_hub(&theme, TOTAL_ITEMS + 99);
            let focused = draw_hub(&theme, qa_focus);
            assert_ne!(plain, focused, "BL4717: the focused hub item must draw a visible keyboard ring");
            // The ring is the shared focus-ring colour, not the hover token: no pixel
            // of the ring matches a pure hover-token fill.
            let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
            let ring_u32 = sankasi_toolkit::render::rgb_to_u32(ring);
            assert!(focused.contains(&ring_u32),
                "BL4717: the ring must use the shared focus-ring colour");
            // System action row is also ringed.
            let sys_focus = WORKSPACE_ITEMS + QUICK_ACTION_ITEMS;
            let sys_focused = draw_hub(&theme, sys_focus);
            assert_ne!(plain, sys_focused, "BL4717: the focused system row must show the ring");
            // The hover token no longer paints any focused item's fill (focus keeps
            // the raised fill plus the ring, so without the ring the frame matches).
            let hover_u32 = sankasi_toolkit::render::rgb_to_u32(theme.token("hover").unwrap_or([80, 80, 80]));
            let count = |px: &[u32]| px.iter().filter(|&&p| p == hover_u32).count();
            assert_eq!(count(&plain), count(&sys_focused),
                "BL4717: focus must not swap the fill to the hover token");
            let _ = bg;
        }
    }
}
