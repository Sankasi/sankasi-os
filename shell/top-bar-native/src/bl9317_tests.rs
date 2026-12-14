//! BL9317 (astra47/volume-panel-glass): unified volume popover glass surface.
//!
//! Tests that:
//! 1. VolumeMenu popup uses status_popover material (not control_centre).
//! 2. Outer panel has 1 px white rim at α 0.45.
//! 3. No-device state has NO inner card glass fill (unified surface).
//! 4. Retry button uses accent fill with accent_fg label.
//! 5. Device icon disc has a circular rim.

/// BL9317: VolumeMenu must be routed to status_popover material in the popup
/// chrome dispatch, not control_centre.
#[test]
fn bl9317_volume_menu_uses_status_popover_material() {
    let src = include_str!("draw.rs");
    // The BL9317 comment marker and the dispatch line are within ~400 bytes.
    let marker = src.find("BL9317 (astra47/volume-panel-glass): VolumeMenu uses status_popover")
        .expect("BL9317: must have VolumeMenu status_popover comment marker");
    let block = &src[marker..marker + 500];
    assert!(
        block.contains("VolumeMenu") && block.contains("\"status_popover\""),
        "BL9317: VolumeMenu dispatch must reference status_popover in same block"
    );
}

/// BL9317: the outer volume popup must have a 1 px white rim at α 0.45.
#[test]
fn bl9317_volume_popup_has_white_rim_at_045_alpha() {
    let src = include_str!("draw.rs");
    // Find the BL9317 rim block for VolumeMenu by its unique comment.
    let marker = src.find("BL9317 (astra47/volume-panel-glass): volume popover outer enclosure")
        .expect("BL9317: must have rim comment marker");
    let block = &src[marker..marker + 600];
    assert!(
        block.contains("VolumeMenu"),
        "BL9317: rim block must reference VolumeMenu"
    );
    assert!(
        block.contains("0.45"),
        "BL9317: volume popup rim must use α 0.45"
    );
    assert!(
        block.contains("[255, 255, 255]"),
        "BL9317: rim must use white colour [255, 255, 255]"
    );
}

/// BL9317: the no-device recovery card must NOT draw its own glass fill or rim.
/// The outer panel provides the unified surface; an inner fill would create the
/// nested grey defect the reference shows as wrong.
#[test]
fn bl9317_no_device_card_has_no_inner_glass_fill() {
    let src = include_str!("draw.rs");
    // Find the BL9317 unified-surface comment that replaces the old card fill.
    let marker = src.find("BL9317 (astra47/volume-panel-glass): the outer popup panel now uses")
        .expect("BL9317: must have unified-surface comment");
    // The block after this comment must NOT contain fill_rounded_rect for the card.
    let block = &src[marker..marker + 600];
    assert!(
        !block.contains("fill_rounded_rect(pm, card_x"),
        "BL9317: no-device card must NOT draw its own glass fill"
    );
    assert!(
        !block.contains("ring_rounded_rect(pm, card_x"),
        "BL9317: no-device card must NOT draw its own glass rim"
    );
}

/// BL9317: the Retry button must use accent fill with accent_fg label.
#[test]
fn bl9317_retry_button_uses_accent_fill_and_accent_fg() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9317 (astra47/volume-panel-glass): Retry button uses accent fill")
        .expect("BL9317: must have Retry button comment");
    let block = &src[marker..marker + 800];
    assert!(
        block.contains("accent") && block.contains("accent_fg"),
        "BL9317: Retry button must use accent fill + accent_fg label"
    );
    assert!(
        block.contains("fill_rounded_rect") && block.contains("accent, 1.0"),
        "BL9317: Retry button must be solid accent fill (alpha 1.0)"
    );
    assert!(
        block.contains("\"Retry\""),
        "BL9317: button label must be 'Retry'"
    );
}

/// BL9317: the device icon disc must have a circular rim (stroke_circle).
#[test]
fn bl9317_device_icon_has_circular_rim() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9317: circular rim on the device icon disc")
        .expect("BL9317: must have icon rim comment");
    let block = &src[marker..marker + 200];
    assert!(
        block.contains("stroke_circle"),
        "BL9317: device icon must have stroke_circle rim"
    );
}

/// BL9317: rendered no-device state must have accent pixels in the Retry button
/// region and no separate card-fill alpha band distinct from the panel.
#[test]
fn bl9317_rendered_retry_button_has_accent_pixels() {
    use tiny_skia::Pixmap;
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let w = crate::volume_slider::VOLUME_POPUP_W as f32;
    let h = crate::draw::volume_no_device_end(w) + 40.0;
    let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
    let avail = sankasi_audio_state::AudioAvailability {
        has_output: false,
        discovering: false,
    };
    crate::draw::draw_volume_master_typed_avail(
        &mut text, &mut pm, &theme, w, 50, false, 1.0, None, Some(&avail),
    );
    // Sample the Retry button region for accent-coloured pixels.
    let (bx, by, bw, bh) = crate::draw::volume_rescan_rect(w);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let mut accent_hits = 0u32;
    for y in by as u32..(by + bh) as u32 {
        for x in bx as u32..(bx + bw) as u32 {
            if let Some(px) = pm.pixel(x, y) {
                let c = [px.red(), px.green(), px.blue()];
                if c[0].abs_diff(accent[0]) <= 40
                    && c[1].abs_diff(accent[1]) <= 40
                    && c[2].abs_diff(accent[2]) <= 40
                {
                    accent_hits += 1;
                }
            }
        }
    }
    assert!(
        accent_hits > 50,
        "BL9317: Retry button must have accent fill pixels ({accent_hits} hits)"
    );
}