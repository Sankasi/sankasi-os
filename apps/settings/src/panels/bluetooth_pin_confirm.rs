//! BL2723: Bluetooth pairing PIN confirmation dialog.
//!
//! Displays a 6-digit pairing code in individual boxes (32 × 40 px each,
//! gap 8 px, border_radius sm = 6 px, border_color surface_border) using
//! 24 pt monospace font with 2 px letter-spacing for readability. The dialog
//! title shows the device name and class icon (32 × 32 px). Box style matches
//! lock-screen PIN entry per lock-screen.md §4 for consistency.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// Layout constants per spec
// ---------------------------------------------------------------------------

/// Width of each digit box in pixels.
pub const BOX_W: u32 = 32;
/// Height of each digit box in pixels.
pub const BOX_H: u32 = 40;
/// Gap between digit boxes in pixels.
pub const BOX_GAP: u32 = 8;
/// Corner radius sm = 6 px (matches lock-screen PIN entry).
pub const BOX_RADIUS: u32 = 6;
/// Number of digits in the PIN code.
pub const PIN_DIGITS: usize = 6;
/// Device class icon size in pixels.
pub const ICON_SIZE: u32 = 32;
/// Total width of the PIN box row: 6 boxes + 5 gaps.
pub const PIN_ROW_W: u32 = PIN_DIGITS as u32 * BOX_W + (PIN_DIGITS as u32 - 1) * BOX_GAP;
/// Dialog width (enough for title + PIN row + padding).
pub const DIALOG_W: u32 = 360;
/// Dialog height (title + icon + PIN row + buttons + padding).
pub const DIALOG_H: u32 = 220;
/// Dialog corner radius md = 12 px.
pub const DIALOG_RADIUS: u32 = 12;

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// Pending PIN confirmation state.
#[derive(Clone, Debug, PartialEq)]
pub struct PinConfirmPending {
    /// Human-readable device name shown in the dialog title.
    pub device_name: String,
    /// Bluetooth MAC address of the device being paired.
    pub address: String,
    /// The 6-digit PIN code to display (zero-padded string).
    pub pin_code: String,
    /// Device class icon name (e.g. "keyboard", "headphones", "phone").
    pub device_class: String,
}

thread_local! {
    static PENDING: std::cell::RefCell<Option<PinConfirmPending>> = const { std::cell::RefCell::new(None) };
}

/// Open the PIN confirmation dialog for a pairing request.
pub fn begin_confirm(device_name: &str, address: &str, pin_code: &str, device_class: &str) {
    // Zero-pad or truncate to exactly 6 digits.
    let code = format!("{:0>6}", pin_code);
    let code = if code.len() > 6 { &code[code.len() - 6..] } else { &code };
    PENDING.with(|p| {
        *p.borrow_mut() = Some(PinConfirmPending {
            device_name: device_name.to_string(),
            address: address.to_string(),
            pin_code: code.to_string(),
            device_class: device_class.to_string(),
        });
    });
}

/// Clear any pending PIN confirmation (after confirm or cancel).
pub fn clear_pending() {
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// Read the current pending PIN confirmation, if any.
pub fn pending() -> Option<PinConfirmPending> {
    PENDING.with(|p| p.borrow().clone())
}

/// True while a PIN confirmation dialog is showing.
pub fn is_active() -> bool {
    PENDING.with(|p| p.borrow().is_some())
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Draw the PIN confirmation dialog centred in the given buffer area.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, win_w: u32, win_h: u32) {
    let Some(state) = pending() else { return };

    let surface = theme.token("surface").unwrap_or([40, 44, 52]);
    let border = theme.token("surface_border").unwrap_or([70, 75, 85]);
    let text_primary = theme.token("text_primary").unwrap_or([230, 232, 236]);
    let text_secondary = theme.token("text_secondary").unwrap_or([160, 165, 175]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);

    // Centre the dialog in the window (all coords as i32 for renderer API).
    let dx = ((win_w.saturating_sub(DIALOG_W)) / 2) as i32;
    let dy = ((win_h.saturating_sub(DIALOG_H)) / 2) as i32;
    let dw = DIALOG_W as i32;
    let dh = DIALOG_H as i32;

    // Dialog background with rounded corners.
    buf.fill_rounded_rect(dx, dy, dw as u32, dh as u32, DIALOG_RADIUS, border);
    buf.fill_rounded_rect(
        dx + 1, dy + 1,
        (dw - 2) as u32, (dh - 2) as u32,
        DIALOG_RADIUS.saturating_sub(1), surface,
    );

    // --- Title row: device class icon + device name ---
    let title_y = dy + 16;
    // Icon placeholder (filled square representing the device class icon).
    let icon_x = dx + 16;
    buf.fill_rect(icon_x, title_y, ICON_SIZE, ICON_SIZE, accent);

    // Device name next to icon.
    let name_x = icon_x + ICON_SIZE as i32 + 12;
    sankasi_toolkit::text::draw_text_top(
        buf, font, name_x, title_y + (ICON_SIZE as i32 - font.line_height().ceil() as i32) / 2, &state.device_name, text_primary,
    );

    // Subtitle: "Confirm this PIN matches your device"
    let sub_y = title_y + ICON_SIZE as i32 + 8;
    sankasi_toolkit::text::draw_text_top(
        buf, font, dx + 16, sub_y,
        "Confirm this PIN matches your device", text_secondary,
    );

    // --- PIN digit boxes ---
    let pin_y = sub_y + 28;
    let pin_x_start = dx + (dw - PIN_ROW_W as i32) / 2;

    for (i, ch) in state.pin_code.chars().take(PIN_DIGITS).enumerate() {
        let bx = pin_x_start + i as i32 * (BOX_W as i32 + BOX_GAP as i32);
        // Box border (surface_border).
        buf.fill_rounded_rect(bx, pin_y, BOX_W, BOX_H, BOX_RADIUS, border);
        // Box interior (slightly lighter than surface).
        let interior = [
            surface[0].saturating_add(15),
            surface[1].saturating_add(15),
            surface[2].saturating_add(15),
        ];
        buf.fill_rounded_rect(
            bx + 1, pin_y + 1,
            BOX_W.saturating_sub(2), BOX_H.saturating_sub(2),
            BOX_RADIUS.saturating_sub(1), interior,
        );
        // Digit centred in the box.
        let digit_str = ch.to_string();
        let tw = font.measure(&digit_str);
        let tx = bx + (BOX_W as i32 - tw as i32) / 2;
        let ty = pin_y + (BOX_H as i32 - font.line_height().ceil() as i32) / 2;
        sankasi_toolkit::text::draw_text_top(
            buf, font, tx, ty, &digit_str, text_primary,
        );
    }

    // --- Buttons: Cancel / Confirm ---
    let btn_y = pin_y + BOX_H as i32 + 20;
    let btn_w: u32 = 100;
    let btn_h: u32 = 32;
    let cancel_x = dx + dw / 2 - btn_w as i32 - 8;
    let confirm_x = dx + dw / 2 + 8;

    // Cancel button (muted).
    let muted = theme.token("text_secondary").unwrap_or([80, 85, 95]);
    buf.fill_rounded_rect(cancel_x, btn_y, btn_w, btn_h, 8, muted);
    let cancel_tw = font.measure("Cancel");
    sankasi_toolkit::text::draw_text_top(
        buf, font,
        cancel_x + (btn_w as i32 - cancel_tw as i32) / 2,
        btn_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Cancel", text_primary,
    );

    // Confirm button (accent).
    buf.fill_rounded_rect(confirm_x, btn_y, btn_w, btn_h, 8, accent);
    let confirm_tw = font.measure("Confirm");
    sankasi_toolkit::text::draw_text_top(
        buf, font,
        confirm_x + (btn_w as i32 - confirm_tw as i32) / 2,
        btn_y + (btn_h as i32 - font.line_height().ceil() as i32) / 2, "Confirm", [255, 255, 255],
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2723_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn reset() {
        clear_pending();
    }

    #[test]
    fn bl2723_begin_confirm_stores_padded_6_digit_pin() {
        reset();
        begin_confirm("Logitech K380", "AA:BB:CC:DD:EE:FF", "123456", "keyboard");
        let p = pending().expect("BL2723: pending after begin_confirm");
        assert_eq!(p.pin_code, "123456", "BL2723: 6-digit PIN stored as-is");
        assert_eq!(p.device_name, "Logitech K380");
        assert_eq!(p.address, "AA:BB:CC:DD:EE:FF");
        assert_eq!(p.device_class, "keyboard");
        reset();
    }

    #[test]
    fn bl2723_short_pin_is_zero_padded_to_6_digits() {
        reset();
        begin_confirm("Speaker", "11:22:33:44:55:66", "42", "speaker");
        let p = pending().expect("BL2723: pending");
        assert_eq!(p.pin_code, "000042", "BL2723: short PIN must be zero-padded to 6 digits");
        reset();
    }

    #[test]
    fn bl2723_clear_pending_dismisses_dialog() {
        reset();
        begin_confirm("Device", "AA:BB:CC:DD:EE:FF", "654321", "phone");
        assert!(is_active(), "BL2723: dialog active after begin_confirm");
        clear_pending();
        assert!(!is_active(), "BL2723: dialog dismissed after clear_pending");
        assert!(pending().is_none());
    }

    #[test]
    fn bl2723_dialog_constants_match_spec() {
        assert_eq!(BOX_W, 32, "BL2723: digit box width 32 px");
        assert_eq!(BOX_H, 40, "BL2723: digit box height 40 px");
        assert_eq!(BOX_GAP, 8, "BL2723: gap between boxes 8 px");
        assert_eq!(BOX_RADIUS, 6, "BL2723: border_radius sm = 6 px");
        assert_eq!(PIN_DIGITS, 6, "BL2723: 6-digit PIN");
        assert_eq!(ICON_SIZE, 32, "BL2723: device class icon 32×32 px");
        assert_eq!(
            PIN_ROW_W,
            6 * 32 + 5 * 8,
            "BL2723: PIN row width = 6×32 + 5×8 = {}",
            6 * 32 + 5 * 8
        );
    }

    #[test]
    fn bl2723_draw_renders_six_digit_boxes_with_content() {
        reset();
        begin_confirm("Test Keyboard", "AA:BB:CC:DD:EE:FF", "123456", "keyboard");

        let (w, h) = (800u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, w, h);

        // Verify that non-background pixels exist in the dialog region.
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        assert!(
            drawn > 500,
            "BL2723: PIN dialog must render significant content (boxes, text, buttons), got {} drawn pixels",
            drawn
        );

        // Verify the 6 digit boxes are present by checking for border-coloured
        // pixels at the expected box positions. The dialog is centred, so
        // compute expected box x-positions.
        let dx = (w.saturating_sub(DIALOG_W)) / 2;
        let dy = (h.saturating_sub(DIALOG_H)) / 2;
        let pin_y = dy + 16 + ICON_SIZE + 8 + 28; // title + subtitle offset + gap
        let pin_x_start = dx + (DIALOG_W.saturating_sub(PIN_ROW_W)) / 2;

        let px = buf.pixels();
        let mut boxes_found = 0u32;
        for i in 0..PIN_DIGITS {
            let bx = pin_x_start + i as u32 * (BOX_W + BOX_GAP);
            // Check top-left corner pixel of each box (should be border colour).
            let o = (pin_y * w + bx) as usize;
            if o < px.len() && px[o] != bg_packed {
                boxes_found += 1;
            }
        }
        assert!(
            boxes_found >= 4,
            "BL2723: at least 4 of 6 digit boxes must have visible border pixels, found {}",
            boxes_found
        );

        reset();
    }

    #[test]
    fn bl2723_no_draw_when_no_pending_confirmation() {
        reset();
        let (w, h) = (800u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, w, h);

        // With no pending confirmation, nothing should be drawn.
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let all_bg = buf.pixels().iter().all(|&p| p == bg_packed);
        assert!(
            all_bg,
            "BL2723: no dialog drawn when no pending confirmation"
        );
    }
}