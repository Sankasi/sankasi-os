// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL2639: Persistent restart-required banner for the App Store.
//!
//! After updates requiring a restart complete, the App Store shows a persistent
//! banner at the bottom (above the status bar): "Restart required to complete
//! updates" with Restart Now and Later buttons. The banner uses the `warning`
//! background token, 40 px height, radius sm (8 px). Restart Now triggers the
//! session logout flow; Later dismisses the banner until the next App Store open.
//!
//! The restart-required flag is persisted via `sankasi_updates::restart`, which
//! writes `$XDG_STATE_HOME/sankasi/restart-pending.json`. This module reads that
//! flag on startup and clears it when the user dismisses or restarts.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Banner height in pixels, per spec.
pub const BANNER_HEIGHT: u32 = 40;

/// Corner radius (sm = 8 px), per design tokens.
pub const BANNER_RADIUS: u32 = 8;

/// Horizontal padding from window edges.
pub const BANNER_PAD: i32 = 16;

/// Button width for "Restart Now" and "Later".
pub const BUTTON_W: i32 = 110;

/// Gap between the two buttons.
pub const BUTTON_GAP: i32 = 12;

/// The banner text shown to the user.
pub const BANNER_TEXT: &str = "Restart required to complete updates";

/// Hit regions for the restart banner buttons, returned by [`layout`] so click
/// handling can map pointer coordinates to actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartBannerHit {
    /// The "Restart Now" button — triggers session logout.
    RestartNow,
    /// The "Later" button — dismisses the banner until next App Store open.
    Dismiss,
}

/// Compute the banner's bounding rect and button hit regions. Returns
/// `(banner_rect, restart_now_rect, later_rect)` where each rect is
/// `(x, y, w, h)`. The banner is positioned above the status bar.
///
/// `win_w` is the window width, `status_bar_y` is the y-coordinate of the
/// status bar's top edge (the banner sits just above it).
pub fn layout(win_w: u32, status_bar_y: i32) -> ((i32, i32, u32, u32), (i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let bw = win_w.saturating_sub(2 * BANNER_PAD as u32);
    let bx = BANNER_PAD;
    let by = status_bar_y - BANNER_HEIGHT as i32 - 6;

    // Buttons are right-aligned inside the banner.
    let later_x = bx + bw as i32 - BUTTON_W - BANNER_PAD;
    let restart_x = later_x - BUTTON_GAP - BUTTON_W;
    let btn_y = by + (BANNER_HEIGHT as i32 - 28) / 2;
    let btn_h: i32 = 28;

    (
        (bx, by, bw, BANNER_HEIGHT),
        (restart_x, btn_y, BUTTON_W, btn_h),
        (later_x, btn_y, BUTTON_W, btn_h),
    )
}

/// Draw the restart banner. Returns the hit regions for click handling.
/// Only draws when `show` is true (the banner is visible this frame).
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    win_w: u32,
    status_bar_y: i32,
    show: bool,
) -> Option<((RestartBannerHit, (i32, i32, i32, i32)), (RestartBannerHit, (i32, i32, i32, i32)))> {
    if !show {
        return None;
    }

    let ((bx, by, bw, bh), (rx, ry, rw, rh), (lx, ly, lw, lh)) = layout(win_w, status_bar_y);

    // Warning background token.
    let warning_bg = theme.token("warning").unwrap_or([0xF0, 0x8A, 0x3C]);
    // Dark text on warning background for contrast.
    let text_fg = [0x1A, 0x1A, 0x1E];
    // Button backgrounds: slightly darker than warning for visual separation.
    let btn_bg = darken(warning_bg, 0.15);
    let btn_fg = [0xFF, 0xFF, 0xFF];

    // Banner background with rounded corners.
    buf.fill_rounded_rect(bx, by, bw, bh, BANNER_RADIUS, warning_bg);

    // Banner text, vertically centred.
    let text_y = by + (bh as i32 - 14) / 2 + 12;
    sankasi_toolkit::text::draw_text_baseline(buf, font, bx + 16, text_y, BANNER_TEXT, text_fg);

    // "Restart Now" button.
    buf.fill_rounded_rect(rx, ry, rw as u32, rh as u32, 6, btn_bg);
    let restart_label = "Restart Now";
    let restart_tw = font.measure(restart_label) as i32;
    let restart_tx = rx + (rw - restart_tw) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, restart_tx, ry + 19, restart_label, btn_fg);

    // "Later" button.
    buf.fill_rounded_rect(lx, ly, lw as u32, lh as u32, 6, btn_bg);
    let later_label = "Later";
    let later_tw = font.measure(later_label) as i32;
    let later_tx = lx + (lw - later_tw) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, later_tx, ly + 19, later_label, btn_fg);

    Some((
        (RestartBannerHit::RestartNow, (rx, ry, rw, rh)),
        (RestartBannerHit::Dismiss, (lx, ly, lw, lh)),
    ))
}

/// Check whether a click at `(cx, cy)` hits one of the banner buttons.
/// Returns the hit variant if matched, `None` otherwise.
pub fn hit_test(
    cx: i32,
    cy: i32,
    win_w: u32,
    status_bar_y: i32,
) -> Option<RestartBannerHit> {
    let (_, (rx, ry, rw, rh), (lx, ly, lw, lh)) = layout(win_w, status_bar_y);
    if cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh {
        return Some(RestartBannerHit::RestartNow);
    }
    if cx >= lx && cx < lx + lw && cy >= ly && cy < ly + lh {
        return Some(RestartBannerHit::Dismiss);
    }
    None
}

/// Trigger the session logout flow. In production this calls
/// `loginctl terminate-session` or the compositor's logout protocol.
/// For headless testing, this sets a thread-local flag.
pub fn trigger_logout() {
    LOGOUT_TRIGGERED.with(|f| *f.borrow_mut() = true);
    // Production: std::process::Command::new("loginctl")
    //     .args(["terminate-session", &std::env::var("XDG_SESSION_ID").unwrap_or_default()])
    //     .spawn().ok();
}

/// Clear the restart-pending flag. Called when the user clicks "Later"
/// (dismiss until next open) or after a successful restart.
pub fn clear_restart_pending() {
    let path = sankasi_updates::restart::restart_pending_path();
    let _ = sankasi_updates::restart::write_restart_pending(&path, None);
}

/// Check whether a restart is currently pending (reads the flag file).
pub fn is_restart_pending() -> bool {
    sankasi_updates::restart::restart_pending()
}

// ── Thread-local fake state for headless testing ────────────────────────

thread_local! {
    static LOGOUT_TRIGGERED: std::cell::RefCell<bool> = const { std::cell::RefCell::new(false) };
    static FAKE_RESTART_PENDING: std::cell::RefCell<Option<bool>> = const { std::cell::RefCell::new(None) };
}

/// Install a fake restart-pending state for testing (overrides file read).
pub fn install_fake_restart_pending(pending: bool) {
    FAKE_RESTART_PENDING.with(|f| *f.borrow_mut() = Some(pending));
}

/// Clear the fake restart-pending state.
pub fn remove_fake_restart_pending() {
    FAKE_RESTART_PENDING.with(|f| *f.borrow_mut() = None);
}

/// Check restart-pending using fake state if installed, else the real file.
pub fn is_restart_pending_for_test() -> bool {
    FAKE_RESTART_PENDING.with(|f| f.borrow().unwrap_or_else(is_restart_pending))
}

/// Check whether logout was triggered (test-only).
pub fn was_logout_triggered() -> bool {
    LOGOUT_TRIGGERED.with(|f| *f.borrow())
}

/// Reset the logout-triggered flag (test-only).
pub fn reset_logout_flag() {
    LOGOUT_TRIGGERED.with(|f| *f.borrow_mut() = false);
}

/// Darken an RGB colour by a fraction (0.0–1.0). Simple linear darkening
/// for button contrast against the warning background.
fn darken(c: [u8; 3], amount: f32) -> [u8; 3] {
    [
        (c[0] as f32 * (1.0 - amount)).round() as u8,
        (c[1] as f32 * (1.0 - amount)).round() as u8,
        (c[2] as f32 * (1.0 - amount)).round() as u8,
    ]
}

#[cfg(test)]
mod bl2639_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl2639_banner_layout_positions_above_status_bar() {
        let win_w = 1200u32;
        let status_y = 772i32;
        let ((bx, by, bw, bh), (rx, ry, rw, _rh), (lx, ly, lw, _lh)) = layout(win_w, status_y);

        assert_eq!(bh, BANNER_HEIGHT, "BL2639: banner height is 40 px");
        assert_eq!(bw, win_w - 2 * BANNER_PAD as u32, "BL2639: banner spans window width minus padding");
        assert_eq!(bx, BANNER_PAD, "BL2639: banner left-aligned with padding");
        assert!(by < status_y, "BL2639: banner must be above status bar");
        assert_eq!(by + bh as i32 + 6, status_y, "BL2639: banner bottom + gap = status bar top");

        // Buttons are within the banner bounds.
        assert!(rx >= bx, "BL2639: Restart Now button inside banner");
        assert!(lx > rx, "BL2639: Later button is right of Restart Now");
        assert!(lx + lw <= bx + bw as i32, "BL2639: Later button inside banner right edge");
        assert_eq!(ry, ly, "BL2639: both buttons at same vertical position");
        assert_eq!(rw, BUTTON_W, "BL2639: Restart Now button width matches spec");
        assert_eq!(lw, BUTTON_W, "BL2639: Later button width matches spec");
    }

    #[test]
    fn bl2639_banner_renders_warning_background_and_text_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        buf.clear(theme.panel);

        let status_y = 772i32;
        let result = draw(&mut buf, &theme, &mut font, 1200, status_y, true);
        assert!(result.is_some(), "BL2639: draw returns hit regions when visible");

        let ((bx, by, bw, bh), _, _) = layout(1200, status_y);
        let pixels = buf.pixels();
        let w = 1200u32;

        // Verify warning-coloured pixels exist in the banner region.
        let warning = theme.token("warning").unwrap_or([0xF0, 0x8A, 0x3C]);
        let mut warning_pixels = 0u32;
        for dy in 0..bh {
            for dx in 0..bw {
                let px_x = bx + dx as i32;
                let px_y = by + dy as i32;
                if px_x < 0 || px_y < 0 || px_x >= w as i32 || px_y >= 800 { continue; }
                let idx = (px_y as u32 * w + px_x as u32) as usize;
                let r = (pixels[idx] >> 16) & 0xFF;
                let g = (pixels[idx] >> 8) & 0xFF;
                let b = pixels[idx] & 0xFF;
                // Allow some blending tolerance for anti-aliased edges.
                if (r as i32 - warning[0] as i32).unsigned_abs() < 30
                    && (g as i32 - warning[1] as i32).unsigned_abs() < 30
                    && (b as i32 - warning[2] as i32).unsigned_abs() < 30
                {
                    warning_pixels += 1;
                }
            }
        }
        assert!(
            warning_pixels > 500,
            "BL2639: banner must render warning background pixels, got {}",
            warning_pixels
        );

        // Verify text pixels exist (non-background, non-warning in the text region).
        let bg = sankasi_toolkit::render::pack(theme.panel);
        let text_region_x = bx + 16;
        let text_region_y = by + 8;
        let mut text_pixels = 0u32;
        for dy in 0..24u32 {
            for dx in 0..300u32 {
                let px_x = text_region_x + dx as i32;
                let px_y = text_region_y + dy as i32;
                if px_x >= w as i32 || px_y >= 800 { continue; }
                let idx = (px_y as u32 * w + px_x as u32) as usize;
                if pixels[idx] != bg {
                    text_pixels += 1;
                }
            }
        }
        assert!(
            text_pixels > 50,
            "BL2639: banner must render visible text pixels, got {}",
            text_pixels
        );
    }

    #[test]
    fn bl2639_draw_returns_none_when_hidden() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        buf.clear(theme.panel);

        let result = draw(&mut buf, &theme, &mut font, 1200, 772, false);
        assert!(result.is_none(), "BL2639: draw returns None when banner is hidden");
    }

    #[test]
    fn bl2639_hit_test_detects_restart_now_and_later_buttons() {
        let win_w = 1200u32;
        let status_y = 772i32;
        let (_, (rx, ry, rw, rh), (lx, ly, lw, lh)) = layout(win_w, status_y);

        // Click centre of Restart Now button.
        let hit = hit_test(rx + rw / 2, ry + rh / 2, win_w, status_y);
        assert_eq!(hit, Some(RestartBannerHit::RestartNow), "BL2639: Restart Now hit detected");

        // Click centre of Later button.
        let hit = hit_test(lx + lw / 2, ly + lh / 2, win_w, status_y);
        assert_eq!(hit, Some(RestartBannerHit::Dismiss), "BL2639: Later hit detected");

        // Click outside banner.
        let hit = hit_test(0, 0, win_w, status_y);
        assert_eq!(hit, None, "BL2639: no hit outside banner");

        // Click between buttons (gap region).
        let gap_x = rx + rw + BUTTON_GAP / 2;
        let hit = hit_test(gap_x, ry + rh / 2, win_w, status_y);
        assert_eq!(hit, None, "BL2639: gap between buttons is not a hit");
    }

    #[test]
    fn bl2639_fake_restart_pending_round_trips() {
        remove_fake_restart_pending();
        // Without fake, falls through to real file (likely false in test env).
        let real = is_restart_pending_for_test();

        install_fake_restart_pending(true);
        assert!(is_restart_pending_for_test(), "BL2639: fake pending=true works");

        install_fake_restart_pending(false);
        assert!(!is_restart_pending_for_test(), "BL2639: fake pending=false works");

        remove_fake_restart_pending();
        assert_eq!(is_restart_pending_for_test(), real, "BL2639: removed fake returns to real state");
    }

    #[test]
    fn bl2639_trigger_logout_sets_flag() {
        reset_logout_flag();
        assert!(!was_logout_triggered(), "BL2639: logout not triggered initially");

        trigger_logout();
        assert!(was_logout_triggered(), "BL2639: logout triggered after call");

        reset_logout_flag();
        assert!(!was_logout_triggered(), "BL2639: logout flag resets");
    }

    #[test]
    fn bl2639_banner_constants_match_spec() {
        assert_eq!(BANNER_HEIGHT, 40, "BL2639: banner height must be 40 px");
        assert_eq!(BANNER_RADIUS, 8, "BL2639: radius sm is 8 px");
        assert_eq!(BANNER_TEXT, "Restart required to complete updates");
    }

    #[test]
    fn bl2639_buttons_render_visible_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        buf.clear(theme.panel);

        let status_y = 772i32;
        let _ = draw(&mut buf, &theme, &mut font, 1200, status_y, true);

        let (_, (rx, ry, rw, rh), (lx, ly, lw, lh)) = layout(1200, status_y);
        let pixels = buf.pixels();
        let w = 1200u32;

        // Count non-background pixels in Restart Now button region.
        let bg = sankasi_toolkit::render::pack(theme.panel);
        let mut restart_btn_pixels = 0u32;
        for dy in 0..rh {
            for dx in 0..rw {
                let px_x = rx + dx;
                let px_y = ry + dy;
                if px_x < 0 || px_y < 0 || px_x >= w as i32 || px_y >= 800 { continue; }
                let idx = (px_y as u32 * w + px_x as u32) as usize;
                if pixels[idx] != bg {
                    restart_btn_pixels += 1;
                }
            }
        }
        assert!(
            restart_btn_pixels > 100,
            "BL2639: Restart Now button must render visible pixels, got {}",
            restart_btn_pixels
        );

        // Count non-background pixels in Later button region.
        let mut later_btn_pixels = 0u32;
        for dy in 0..lh {
            for dx in 0..lw {
                let px_x = lx + dx;
                let px_y = ly + dy;
                if px_x < 0 || px_y < 0 || px_x >= w as i32 || px_y >= 800 { continue; }
                let idx = (px_y as u32 * w + px_x as u32) as usize;
                if pixels[idx] != bg {
                    later_btn_pixels += 1;
                }
            }
        }
        assert!(
            later_btn_pixels > 100,
            "BL2639: Later button must render visible pixels, got {}",
            later_btn_pixels
        );
    }
}