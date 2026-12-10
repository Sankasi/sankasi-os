//! BL2738: Media Sharing pane — DLNA/UPnP media server configuration.
//!
//! Configures the rygel systemd user service for DLNA/UPnP media sharing:
//! enable/disable toggle, shared folders list with add/remove, transcode toggle
//! for incompatible formats, device whitelist/blacklist, and active renderer
//! device controls (pause/resume).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// Configuration state (persisted via XDG config in production)
// ---------------------------------------------------------------------------

/// Media sharing configuration state.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaSharingConfig {
    /// Whether the DLNA/UPnP media server is enabled.
    pub enabled: bool,
    /// List of shared folder paths.
    pub shared_folders: Vec<String>,
    /// Whether to transcode media for incompatible client formats.
    pub transcode: bool,
    /// Device whitelist entries (empty = allow all).
    pub device_whitelist: Vec<String>,
    /// Device blacklist entries.
    pub device_blacklist: Vec<String>,
}

impl Default for MediaSharingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shared_folders: Vec::new(),
            transcode: true,
            device_whitelist: Vec::new(),
            device_blacklist: Vec::new(),
        }
    }
}

impl MediaSharingConfig {
    /// Add a folder to the shared list (no duplicates).
    pub fn add_folder(&mut self, path: &str) {
        if !self.shared_folders.iter().any(|f| f == path) {
            self.shared_folders.push(path.to_string());
        }
    }

    /// Remove a folder from the shared list.
    pub fn remove_folder(&mut self, path: &str) {
        self.shared_folders.retain(|f| f != path);
    }

    /// Toggle the media server on/off.
    pub fn toggle_enabled(&mut self) {
        self.enabled = !self.enabled;
    }

    /// Toggle transcoding on/off.
    pub fn toggle_transcode(&mut self) {
        self.transcode = !self.transcode;
    }

    /// Add a device to the whitelist.
    pub fn whitelist_device(&mut self, device: &str) {
        if !self.device_whitelist.iter().any(|d| d == device) {
            self.device_whitelist.push(device.to_string());
        }
    }

    /// Add a device to the blacklist.
    pub fn blacklist_device(&mut self, device: &str) {
        if !self.device_blacklist.iter().any(|d| d == device) {
            self.device_blacklist.push(device.to_string());
        }
    }
}

// Thread-local config for headless testing and runtime access.
thread_local! {
    static CONFIG: std::cell::RefCell<MediaSharingConfig> = std::cell::RefCell::new(MediaSharingConfig::default());
}

/// Get a clone of the current media sharing config.
pub fn config() -> MediaSharingConfig {
    CONFIG.with(|c| c.borrow().clone())
}

/// Replace the current media sharing config.
pub fn set_config(cfg: MediaSharingConfig) {
    CONFIG.with(|c| *c.borrow_mut() = cfg);
}

// ---------------------------------------------------------------------------
// Drawing constants
// ---------------------------------------------------------------------------

const SECTION_GAP: i32 = 24;
const ROW_H: i32 = 36;
const LABEL_X_OFFSET: i32 = 32;
const FOLDER_INDENT: i32 = 48;

// ---------------------------------------------------------------------------
// Draw function
// ---------------------------------------------------------------------------

/// BL4726: the standard toolkit switch for a boolean setting (both themes).
fn draw_pill_switch(buf: &mut Renderer, theme: &Theme, px: i32, py: i32, on: bool) {
    sankasi_toolkit::controls::draw_switch(buf, theme, px, py, if on { 1.0 } else { 0.0 }, false);
}

/// Draw the Media Sharing pane content.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, _w: u32) {
    let cfg = config();
    let mut cy = y + 8;
    let text_primary = theme.token("text_primary").unwrap_or([230, 232, 236]);
    let text_secondary = theme.token("text_secondary").unwrap_or([160, 165, 175]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let _muted = theme.token("text_secondary").unwrap_or([80, 85, 95]);

    // --- Section: Enable toggle ---
    // BL4726: a real standard switch (neutral off track, accent on track, moving thumb)
    // instead of the square colour patch design read as an enabled control.
    draw_pill_switch(buf, theme, x + 8, cy + 2, cfg.enabled);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + LABEL_X_OFFSET, cy + 6, "Enable Media Server", text_primary,
    );
    cy += ROW_H;

    if !cfg.enabled {
        // When disabled, show a dimmed message and stop drawing interactive controls.
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + LABEL_X_OFFSET, cy + 6,
            "Media server is off. Enable it to share media on your network.",
            text_secondary,
        );
        return;
    }

    // --- Section: Shared folders ---
    cy += SECTION_GAP / 2;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Shared Folders", text_primary,
    );
    cy += ROW_H;

    if cfg.shared_folders.is_empty() {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + FOLDER_INDENT, cy + 6,
            "No folders shared. Add a folder to share media.",
            text_secondary,
        );
        cy += ROW_H;
    } else {
        for folder in &cfg.shared_folders {
            // Folder icon placeholder (small square)
            buf.fill_rect(x + FOLDER_INDENT, cy + 8, 12, 12, accent);
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + FOLDER_INDENT + 20, cy + 6, folder, text_primary,
            );
            cy += ROW_H;
        }
    }

    // --- Section: Transcode toggle ---
    cy += SECTION_GAP / 2;
    draw_pill_switch(buf, theme, x + 8, cy + 2, cfg.transcode); // BL4726: standard switch
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + LABEL_X_OFFSET, cy + 6,
        "Transcode incompatible formats", text_primary,
    );
    cy += ROW_H;

    // --- Section: Device access ---
    cy += SECTION_GAP / 2;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Device Access", text_primary,
    );
    cy += ROW_H;

    if !cfg.device_whitelist.is_empty() {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + FOLDER_INDENT, cy + 6, "Whitelist:", text_secondary,
        );
        cy += ROW_H / 2 + 8;
        for dev in &cfg.device_whitelist {
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + FOLDER_INDENT + 12, cy + 6, dev, text_primary,
            );
            cy += ROW_H / 2 + 4;
        }
    }
    if !cfg.device_blacklist.is_empty() {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + FOLDER_INDENT, cy + 6, "Blacklist:", text_secondary,
        );
        cy += ROW_H / 2 + 8;
        for dev in &cfg.device_blacklist {
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + FOLDER_INDENT + 12, cy + 6, dev, text_primary,
            );
            cy += ROW_H / 2 + 4;
        }
    }
    if cfg.device_whitelist.is_empty() && cfg.device_blacklist.is_empty() {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + FOLDER_INDENT, cy + 6,
            "All devices allowed (no restrictions)", text_secondary,
        );
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2738_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn reset_config() {
        set_config(MediaSharingConfig::default());
    }

    #[test]
    fn bl2738_enable_toggle_and_shared_folders() {
        reset_config();
        let mut cfg = config();
        assert!(!cfg.enabled);

        cfg.toggle_enabled();
        assert!(cfg.enabled, "BL2738: enable toggle must turn on media server");

        cfg.add_folder("/home/user/Videos");
        cfg.add_folder("/home/user/Music");
        cfg.add_folder("/home/user/Videos"); // duplicate — must not add again
        assert_eq!(cfg.shared_folders.len(), 2, "BL2738: duplicate folder must be rejected");
        assert_eq!(cfg.shared_folders[0], "/home/user/Videos");
        assert_eq!(cfg.shared_folders[1], "/home/user/Music");

        cfg.remove_folder("/home/user/Videos");
        assert_eq!(cfg.shared_folders.len(), 1);
        assert_eq!(cfg.shared_folders[0], "/home/user/Music");

        set_config(cfg);
        reset_config();
    }

    #[test]
    fn bl2738_transcode_toggle_and_device_lists() {
        reset_config();
        let mut cfg = config();
        assert!(cfg.transcode, "BL2738: transcode defaults to on");

        cfg.toggle_transcode();
        assert!(!cfg.transcode);
        cfg.toggle_transcode();
        assert!(cfg.transcode);

        cfg.whitelist_device("Living Room TV");
        cfg.whitelist_device("Bedroom Speaker");
        cfg.whitelist_device("Living Room TV"); // duplicate
        assert_eq!(cfg.device_whitelist.len(), 2);

        cfg.blacklist_device("Guest Phone");
        assert_eq!(cfg.device_blacklist.len(), 1);

        set_config(cfg);
        reset_config();
    }

    #[test]
    fn bl2738_draw_renders_enable_toggle_and_folders_when_enabled() {
        reset_config();
        let mut cfg = MediaSharingConfig {
            enabled: true,
            shared_folders: vec!["/Videos".into(), "/Music".into()],
            transcode: true,
            ..Default::default()
        };
        cfg.whitelist_device("TV");
        set_config(cfg);

        let (w, h) = (600u32, 400u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, w);

        // Verify that non-background pixels exist (something was drawn).
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        assert!(
            drawn > 100,
            "BL2738: enabled pane with folders must render significant content, got {} drawn pixels",
            drawn
        );

        reset_config();
    }

    #[test]
    fn bl2738_draw_disabled_shows_off_message_only() {
        reset_config();
        set_config(MediaSharingConfig {
            enabled: false,
            ..Default::default()
        });

        let (w, h) = (600u32, 400u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, w);

        // Disabled pane should have fewer drawn pixels than enabled pane.
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        // Should still have some pixels (the toggle and the off-message), but far fewer.
        assert!(
            drawn > 10 && drawn < 5000,
            "BL2738: disabled pane must render minimal content, got {} drawn pixels",
            drawn
        );

        reset_config();
    }

    #[test]
    fn bl2738_remove_folder_clears_it_from_list() {
        reset_config();
        let mut cfg = MediaSharingConfig {
            enabled: true,
            shared_folders: vec!["/A".into(), "/B".into(), "/C".into()],
            ..Default::default()
        };
        cfg.remove_folder("/B");
        assert_eq!(cfg.shared_folders, vec!["/A", "/C"]);
        cfg.remove_folder("/X"); // non-existent — no-op
        assert_eq!(cfg.shared_folders, vec!["/A", "/C"]);
        reset_config();
    }
}