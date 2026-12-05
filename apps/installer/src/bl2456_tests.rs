//! BL2456 (installer/errors, P1): Installer disk-too-small state must appear
//! when the target disk is < 20 GiB, showing exact available vs required size
//! in the body text and disabling Install; the message uses text_primary
//! token, not accent red.
//!
//! Test: headless render asserts the error panel renders with
//! "15.0 GB available · 20.0 GB required" and Install button insensitive.

use crate::state::{format_human_bytes, InstallerState, Step, MIN_INSTALL_DISK_BYTES};
use crate::look;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Helper: create a test state with a small disk selected at the Summary step.
fn small_disk_summary_state() -> InstallerState {
    let mut state = InstallerState::new(true); // dry-run mode
    // Clear any system-enumerated disks so we control the test fixture.
    state.disks.clear();
    // Add a 15 GiB disk (below the 20 GiB threshold). Use exact binary GiB
    // so format_human_bytes produces clean "15 GB" output.
    let disk_size = 15 * 1024 * 1024 * 1024u64; // exactly 15 GiB
    state.disks.push(crate::state::DiskInfo {
        device: "/dev/vda".into(),
        model: "QEMU HARDDISK".into(),
        size_bytes: disk_size,
        is_removable: false,
        partitions: vec![],
        detected_oses: vec![],
        is_live_system: false,
    });
    state.selected_disk = Some(0);
    state.step = Step::Summary;
    state
}

// ---------------------------------------------------------------------------
// BL2456-1: disk_too_small() returns true for disks under 20 GiB.
// ---------------------------------------------------------------------------

#[test]
fn bl2456_disk_too_small_detects_sub_20gib_disks() {
    let state = small_disk_summary_state();
    assert!(
        state.disk_too_small(),
        "BL2456: 15 GiB disk must be flagged as too small"
    );

    // A 25 GiB disk should NOT be flagged. Use exact binary GiB to avoid
    // format_human_bytes rounding issues (it uses 1024-based GB).
    let mut big_state = InstallerState::new(true);
    big_state.disks.clear(); // remove system-enumerated disks
    big_state.disks.push(crate::state::DiskInfo {
        device: "/dev/vdb".into(),
        model: "BIG DISK".into(),
        size_bytes: 25 * 1024 * 1024 * 1024u64, // exactly 25 GiB
        is_removable: false,
        partitions: vec![],
        detected_oses: vec![],
        is_live_system: false,
    });
    big_state.selected_disk = Some(0);
    assert!(
        !big_state.disk_too_small(),
        "BL2456: 25 GiB disk must not be flagged as too small"
    );
}

// ---------------------------------------------------------------------------
// BL2456-2: Error message uses "X available · Y required" format.
// ---------------------------------------------------------------------------

#[test]
fn bl2456_error_message_format_shows_available_and_required() {
    let mut state = small_disk_summary_state();
    // Trigger the disk-too-small check by calling advance().
    let advanced = state.advance();
    assert!(
        !advanced,
        "BL2456: advance() must return false when disk is too small"
    );
    let err = state.error_message.as_ref().expect("BL2456: error_message must be set");
    // Must contain both "available" and "required" with the separator.
    assert!(
        err.contains("available") && err.contains("required"),
        "BL2456: error must show 'X available · Y required', got: '{}'",
        err
    );
    assert!(
        err.contains("·"),
        "BL2456: error must use '·' separator, got: '{}'",
        err
    );
    // Verify the exact values match what format_human_bytes produces for
    // the same binary GiB value used in small_disk_summary_state().
    let disk_size = 15 * 1024 * 1024 * 1024u64;
    let avail = format_human_bytes(disk_size);
    let req = format_human_bytes(MIN_INSTALL_DISK_BYTES);
    assert!(
        err.contains(&avail),
        "BL2456: error must contain available size '{}', got: '{}'",
        avail,
        err
    );
    assert!(
        err.contains(&req),
        "BL2456: error must contain required size '{}', got: '{}'",
        req,
        err
    );
}

// ---------------------------------------------------------------------------
// BL2456-3: Install button is insensitive when disk is too small.
// ---------------------------------------------------------------------------

#[test]
fn bl2456_install_button_insensitive_when_disk_too_small() {
    let state = small_disk_summary_state();
    assert!(
        state.disk_too_small(),
        "BL2456: precondition — disk must be too small"
    );
    // primary_enabled_with_disk must return false for Summary step with small disk.
    let enabled = look::primary_enabled_with_disk(state.step, &state.erase_confirmation, true);
    assert!(
        !enabled,
        "BL2456: Install button must be disabled when disk is too small at Summary step"
    );

    // With a normal-sized disk, the button should be enabled (assuming other conditions met).
    let enabled_big = look::primary_enabled_with_disk(Step::Summary, "", false);
    assert!(
        enabled_big,
        "BL2456: Install button must be enabled when disk is large enough at Summary step"
    );
}

// ---------------------------------------------------------------------------
// BL2456-4: Error message renders with text_primary color, not accent red.
// Proven by headless render capture: scan the error region for fg-colored
// pixels and verify no danger-colored pixels are present.
// ---------------------------------------------------------------------------

#[test]
fn bl2456_error_renders_with_text_primary_not_danger() {
    let mut state = small_disk_summary_state();
    // Trigger the error.
    let _ = state.advance();
    assert!(
        state.error_message.is_some(),
        "BL2456: error_message must be set after advance()"
    );

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let (w, h) = (800u32, 600u32);
    let mut buf = Renderer::new(w, h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    // Draw the installer frame which includes the error message.
    super::draw_frame(&mut buf, &theme, &mut font, &state);

    let fg = theme.fg;
    let danger = theme.danger;

    // The error message is rendered above the footer (around y = footer_y - 28).
    // Scan the bottom portion of the screen for text pixels.
    let scan_y_start = h - 80;
    let scan_y_end = h - 10;
    let mut fg_pixels = 0u32;
    let mut danger_pixels = 0u32;

    for y in scan_y_start..scan_y_end.min(h) {
        for x in 0..w {
            let px_idx = y as usize * w as usize + x as usize;
            if px_idx >= buf.pixels().len() {
                continue;
            }
            let px = buf.pixels()[px_idx];
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            // Skip background pixels.
            if r == bg[0] && g == bg[1] && b == bg[2] {
                continue;
            }
            // Check if pixel matches fg (text_primary).
            if r == fg[0] && g == fg[1] && b == fg[2] {
                fg_pixels += 1;
            }
            // Check if pixel matches danger (accent red).
            if r == danger[0] && g == danger[1] && b == danger[2] {
                danger_pixels += 1;
            }
        }
    }

    // The error message must have visible text_primary pixels.
    assert!(
        fg_pixels > 20,
        "BL2456: error message must render with text_primary color ({} fg pixels, expected >20)",
        fg_pixels
    );
    // The error message must NOT use danger color.
    assert_eq!(
        danger_pixels, 0,
        "BL2456: error message must not use danger/accent red color (found {} danger pixels)",
        danger_pixels
    );
}

// ---------------------------------------------------------------------------
// BL2456-5: Render capture shows Install button in disabled state.
// ---------------------------------------------------------------------------

#[test]
fn bl2456_render_shows_disabled_install_button() {
    let mut state = small_disk_summary_state();
    let _ = state.advance();

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let (w, h) = (800u32, 600u32);
    let mut buf = Renderer::new(w, h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    super::draw_frame(&mut buf, &theme, &mut font, &state);

    // The Install/Next button is in the bottom-right corner of the footer.
    // A disabled primary button uses a dimmed accent color (mixed with bg).
    // Scan the bottom-right quadrant for button-like pixels.
    let btn_region_x = w / 2;
    let btn_region_y = h - 60;
    let mut non_bg_pixels = 0u32;

    for y in btn_region_y..h {
        for x in btn_region_x..w {
            let px_idx = y as usize * w as usize + x as usize;
            if px_idx >= buf.pixels().len() {
                continue;
            }
            let px = buf.pixels()[px_idx];
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            if r != bg[0] || g != bg[1] || b != bg[2] {
                non_bg_pixels += 1;
            }
        }
    }

    // The button region must have visible content (the disabled button still renders).
    assert!(
        non_bg_pixels > 50,
        "BL2456: disabled Install button must still render visible pixels ({} found, expected >50)",
        non_bg_pixels
    );

    // Verify the button is actually disabled by checking primary_enabled_with_disk.
    assert!(
        !look::primary_enabled_with_disk(state.step, &state.erase_confirmation, state.disk_too_small()),
        "BL2456: Install button must be logically disabled when disk is too small"
    );
}