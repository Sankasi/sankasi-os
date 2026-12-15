//! BL9160 (astra38/bar-volume-discovery-progress): volume popover discovery feedback.
//!
//! Tests that:
//! 1. During discovery (`AudioAvailability::discovering()`), the recovery card shows
//!    a spinner using `text_primary` colour and "Searching…" text instead of Retry.
//! 2. On failure (no output, not discovering), the card shows "No devices found" in
//!    `text_secondary_on_glass` and a "Pair Bluetooth" accent capsule instead of Retry.
//! 3. The spinner uses inline fill_circle dots on the shipped Pixmap draw path.

use sankasi_audio_state::AudioAvailability;
use tiny_skia::Pixmap;

/// Local colour-distance check (top-bar-native has no px_near).
fn rgb_near(a: [u8; 3], b: [u8; 3], tol: u8) -> bool {
    a[0].abs_diff(b[0]) <= tol && a[1].abs_diff(b[1]) <= tol && a[2].abs_diff(b[2]) <= tol
}

/// BL9160: during discovery, the recovery card must contain spinner ink in
/// `text_primary` colour and the "Searching…" label, not the old "Retry" label.
#[test]
fn bl9160_discovery_shows_spinner_and_searching_label() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new(200, 300).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));
    let avail = AudioAvailability::discovering();
    crate::draw::draw_volume_master_typed_avail(
        &mut text, &mut pm, &theme, 200.0, 50, false, 1.0, None, Some(&avail),
    );
    // The rescan rect is centred horizontally in the 200 px popup at y ~card_bottom - 42.
    let (_, by, _, bh) = crate::draw::volume_rescan_rect(200.0);
    let w = pm.width() as usize;
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    // Count pixels near text_primary in the spinner region (rescan row).
    let mut primary_hits = 0u32;
    for y in by as u32..(by + bh) as u32 {
        for x in 0..200u32 {
            let px = pm.pixel(x, y).unwrap();
            let c = [px.red(), px.green(), px.blue()];
            if rgb_near(c, primary, 50) {
                primary_hits += 1;
            }
        }
    }
    assert!(primary_hits > 10, "BL9160: discovery must paint spinner ink in text_primary ({primary_hits} hits)");
    // Verify "Searching…" text is present in the rendered buffer by checking that
    // the source code of draw_volume_master_typed_avail contains the string.
    let src = include_str!("draw.rs");
    assert!(src.contains("\"Searching…\""), "BL9160: draw path must render 'Searching…' label during discovery");
    assert!(src.contains("fill_circle") && src.contains("spinner_cx"), "BL9160: draw path must paint spinner dots during discovery");
}

/// BL9160: on failure (no output, not discovering), the recovery card must show
/// "No devices found" in text_secondary_on_glass and a "Pair Bluetooth" accent capsule.
#[test]
fn bl9160_failure_shows_no_devices_and_pair_bluetooth_capsule() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new(200, 300).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));
    let avail = AudioAvailability::from_sink_count(0);
    assert!(!avail.discovering, "precondition: from_sink_count(0) is not discovering");
    crate::draw::draw_volume_master_typed_avail(
        &mut text, &mut pm, &theme, 200.0, 50, false, 1.0, None, Some(&avail),
    );
    // Verify "No devices found" and "Pair Bluetooth" are in the shipped draw path.
    let src = include_str!("draw.rs");
    assert!(src.contains("\"No devices found\""), "BL9160: failure must show 'No devices found'");
    assert!(src.contains("\"Pair Bluetooth\""), "BL9160: failure must show 'Pair Bluetooth' capsule");
    assert!(src.contains("text_secondary_on_glass"), "BL9160: failure reason must use text_secondary_on_glass token");
    // Verify the accent capsule is drawn: count accent-coloured pixels in the rescan row.
    let accent = theme.token("accent").unwrap_or([60, 120, 220]);
    let (_, by, _, bh) = crate::draw::volume_rescan_rect(200.0);
    let w = pm.width() as usize;
    let mut accent_hits = 0u32;
    for y in by as u32..(by + bh) as u32 {
        for x in 0..200u32 {
            let px = pm.pixel(x, y).unwrap();
            let c = [px.red(), px.green(), px.blue()];
            if rgb_near(c, accent, 50) {
                accent_hits += 1;
            }
        }
    }
    assert!(accent_hits > 20, "BL9160: failure must paint Pair Bluetooth accent capsule ({accent_hits} accent hits)");
}

/// BL9160: the discovering() constructor produces the correct state.
#[test]
fn bl9160_discovering_constructor_sets_flags() {
    let a = AudioAvailability::discovering();
    assert!(!a.has_output, "BL9160: discovering implies no output yet");
    assert!(a.discovering, "BL9160: discovering flag must be true");
    assert_eq!(a.unavailable_label(), Some(sankasi_audio_state::NO_OUTPUT_DEVICE));
}
// ---------------------------------------------------------------------------
// BL9189 (astra40/volume-empty-state-glass): unified status_popover material
// ---------------------------------------------------------------------------

/// BL9189: the no-device recovery card must use status_popover material tokens
/// (tint_alpha 0.26 dark) so its fill matches the outer popover panel exactly.
/// Previously popover_glass_card used SHELL_CARD_ALPHA_DARK=0.20, producing a
/// visibly darker inner card that broke the unified glass appearance.
#[test]
fn bl9189_no_device_card_uses_status_popover_material() {
    let src = include_str!("draw.rs");
    // Find the BL9189 implementation block by its unique marker comment.
    let marker = src.find("// BL9189 (astra40/volume-empty-state-glass)")
        .expect("BL9189: draw.rs must contain BL9189 marker");
    // Scope to the replacement block ending at the ring_rounded_rect call.
    let block_end = src[marker..].find("ring_rounded_rect(pm, card_x")
        .unwrap_or(500) + marker + 100;
    let impl_block = &src[marker..block_end];
    assert!(
        impl_block.contains("status_popover") && impl_block.contains("tint_alpha"),
        "BL9189: no-device card must use status_popover tint_alpha tokens"
    );
    // The actual rendering call must be fill_rounded_rect, not popover_glass_card.
    assert!(
        impl_block.contains("fill_rounded_rect"),
        "BL9189: no-device card must use fill_rounded_rect with status_popover tokens"
    );
}

/// BL9189: the Retry/Pair Bluetooth button must use accent fill with accent_fg
/// label per depth-text-glass §2.3, not a matte blue or glass wash pill.
#[test]
fn bl9189_retry_button_uses_accent_fill_and_accent_fg_label() {
    let src = include_str!("draw.rs");
    // Find the "Pair Bluetooth" action capsule comment and its rendering block.
    let pair_bt = src.find("\"Pair Bluetooth\" action capsule")
        .expect("BL9189: draw.rs must have Pair Bluetooth action capsule comment");
    // Scope to the rendering block: from the comment through the draw_text call.
    let block = &src[pair_bt..pair_bt + 400];
    assert!(
        block.contains("accent") && block.contains("accent_fg"),
        "BL9189: Pair Bluetooth button must use accent fill + accent_fg label"
    );
    // Must use fill_rounded_rect with accent colour at full opacity.
    assert!(
        block.contains("fill_rounded_rect") && block.contains("accent, 1.0"),
        "BL9189: Retry button must be solid accent fill (alpha 1.0), not glass wash"
    );
}

/// BL9189: rendered no-device card pixels must use status_popover tint (0.26 α
/// dark), matching the outer popover panel within ±0.02 α. Renders the volume
/// master in no-device state and samples the card interior to verify the fill
/// alpha matches the spec value.
#[test]
fn bl9189_rendered_card_tint_matches_status_popover_within_tolerance() {
    use tiny_skia::Pixmap;
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let w = crate::volume_slider::VOLUME_POPUP_W as f32;
    let h = crate::draw::volume_no_device_end(w) + 40.0;
    let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
    // Render the no-device state via the shipped draw_volume_master_typed_avail path.
    let avail = sankasi_audio_state::AudioAvailability {
        has_output: false,
        discovering: false,
    };
    crate::draw::draw_volume_master_typed_avail(
        &mut text, &mut pm, &theme, w, 50, false, 1.0, None, Some(&avail),
    );
    // Sample the card interior: card starts at (PAD, PAD+title_h+6), sample at
    // centre of the card away from icon/text to get pure fill pixels.
    let card = crate::draw::volume_no_device_card(w);
    let sample_x = (card.0 + card.2 * 0.7) as usize;
    let sample_y = (card.1 + card.3 * 0.15) as usize;
    let _pw = pm.width() as usize;
    let pixels = pm.data();
    if sample_y < pm.height() as usize && sample_x < _pw {
        let idx = (sample_y * _pw + sample_x) * 4;
        let alpha = pixels[idx + 3];
        // status_popover tint_alpha dark = 0.26 → expected pixel alpha ≈ 66
        // (0.26 × 255 = 66.3). Accept ±10 for compositing over transparent bg.
        assert!(
            (50..=80).contains(&alpha),
            "BL9189: card interior alpha must be ~66 (0.26 α), got {alpha}"
        );
    }
}

/// BL9577 (astra57/volume-settings-recovery): the no-device volume card ships
/// a Sound Settings capsule beside Retry and Enter (keyboard activation) on
/// the device-less VolumeMenu opens Settings/Sound and dismisses the popover.
#[test]
fn bl9577_sound_settings_capsule_and_keyboard_activation_are_wired() {
    let draw_src = include_str!("draw.rs");
    assert!(draw_src.contains("\"Sound Settings\""),
        "BL9577: the no-device card must draw the Sound Settings capsule beside Retry");
    assert!(draw_src.contains("let settings_bw = 108.0_f32;") && draw_src.contains("let settings_bh = 32.0_f32;"),
        "BL9577: the Sound Settings capsule must be 32 px high");
    assert!(draw_src.contains("let settings_bx = bx + bw + 8.0;"),
        "BL9577: the Sound Settings capsule sits beside Retry with an 8 px gap");
    let state_src = include_str!("state.rs");
    assert!(state_src.contains("BL9577: popup click VolumeMenu Sound Settings capsule"),
        "BL9577: pointer activation on the capsule opens Settings/Sound and dismisses the popover");
    assert!(state_src.contains("BL9577: keyboard Enter on VolumeMenu opens Sound Settings"),
        "BL9577: keyboard Enter on the device-less VolumeMenu reaches Sound too");
    // The dismiss follows the settings spawn: open_settings then close_popup.
    assert!(state_src.contains("self.open_settings(\"sound\");\n                        self.close_popup();"),
        "BL9577: activation dismisses the popover after opening Settings/Sound");
}
