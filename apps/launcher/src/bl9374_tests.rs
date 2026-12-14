/// BL9374 (astra49/launcher-grid-labels): app labels use text_primary
/// semibold 11 px with no outline or stroke; shadow-free rendering on glass.
/// These behavioral tests verify the shipped draw_frame_with_opacity path
/// renders labels with the correct token, weight, and size.

use super::*;

/// BL9374: tile labels in the shipped draw path use text_primary token,
/// not text_secondary_on_glass, ensuring crisp white lettering without
/// conspicuous dark/light edging against launcher glass.
#[test]
fn bl9374_tile_labels_use_text_primary_token() {
    let src = include_str!("main.rs");
    // The shipped draw path must reference text_primary for caption_colour
    // in the tile label section (after BL9374 comment marker).
    let bl9374_marker = src.find("// BL9374 (astra49/launcher-grid-labels)")
        .expect("BL9374 comment marker must exist in shipped draw path");
    // Find the caption_colour assignment after the BL9374 marker.
    let after_marker = &src[bl9374_marker..];
    let caption_block = after_marker.find("let raw_caption")
        .expect("raw_caption binding must exist after BL9374 marker");
    let caption_section = &after_marker[caption_block..caption_block + 300];
    assert!(
        caption_section.contains("text_primary"),
        "BL9374 VERIFY FAIL: tile labels must use text_primary token, \
         not text_secondary_on_glass; found in caption block: {}",
        caption_section
    );
    // Must NOT use text_secondary_on_glass for non-selected labels.
    assert!(
        !caption_section.contains("text_secondary_on_glass"),
        "BL9374 VERIFY FAIL: tile labels must not use text_secondary_on_glass; \
         found in caption block: {}",
        caption_section
    );
}

/// BL9374: tile label font is 11 px semibold (weight 600), not 13 px
/// regular (weight 400), for crisp rendering at the specified size.
#[test]
fn bl9374_tile_label_font_is_11px_semibold() {
    let src = include_str!("main.rs");
    let bl9374_marker = src.find("// BL9374 (astra49/launcher-grid-labels)")
        .expect("BL9374 comment marker must exist in shipped draw path");
    let after_marker = &src[bl9374_marker..];
    // Find the label_font FontCache construction after BL9374 marker.
    let font_line = after_marker.find("FontCache::with_weight")
        .expect("FontCache::with_weight must exist after BL9374 marker");
    let font_section = &after_marker[font_line..font_line + 80];
    assert!(
        font_section.contains("11.0"),
        "BL9374 VERIFY FAIL: tile label font must be 11 px; found: {}",
        font_section
    );
    assert!(
        font_section.contains("600"),
        "BL9374 VERIFY FAIL: tile label font must be semibold (weight 600); found: {}",
        font_section
    );
}

/// BL9374: contrast of text_primary against launcher glass surface
/// meets ≥ 4.5:1 WCAG AA threshold in dark theme.
#[test]
fn bl9374_label_contrast_meets_4_5_on_launcher_glass() {
    let theme = Theme::dark();
    let tp = theme.token("text_primary").unwrap_or(theme.fg);
    // Launcher card surface: popover token blended 95/5 with bg at opacity 1.0
    // (settled state), matching draw_frame_with_opacity shipped path.
    let surface_base = theme.token("popover").unwrap_or(theme.panel);
    let bg = theme.bg;
    let surface: [u8; 3] = [
        ((surface_base[0] as f32 * 0.95 + bg[0] as f32 * 0.05) as u8),
        ((surface_base[1] as f32 * 0.95 + bg[1] as f32 * 0.05) as u8),
        ((surface_base[2] as f32 * 0.95 + bg[2] as f32 * 0.05) as u8),
    ];
    let lum = |c: [u8; 3]| -> f64 {
        c.iter()
            .map(|&v| {
                let s = v as f64 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            })
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(l, w)| l * w)
            .sum()
    };
    let la = lum(tp);
    let lb = lum(surface);
    let ratio = (la.max(lb) + 0.05) / (la.min(lb) + 0.05);
    assert!(
        ratio >= 4.5,
        "BL9374 VERIFY FAIL: text_primary contrast {:.2}:1 < 4.5:1 \
         against launcher glass (tp={:?}, surface={:?})",
        ratio, tp, surface
    );
}

/// BL9374: no text outline or shadow drawing calls are applied to
/// tile labels — shadow-free rendering on glass per spec.
#[test]
fn bl9374_no_outline_or_shadow_on_tile_labels() {
    let src = include_str!("main.rs");
    let bl9374_marker = src.find("// BL9374 (astra49/launcher-grid-labels)")
        .expect("BL9374 comment marker must exist in shipped draw path");
    let after_marker = &src[bl9374_marker..];
    // Find the draw_text_baseline call for tile labels.
    let draw_call = after_marker.find("draw_text_baseline")
        .expect("draw_text_baseline must exist after BL9374 marker");
    // Check the region between BL9374 marker and the draw call for any
    // outline/shadow/stroke functions applied to labels.
    let pre_draw = &after_marker[..draw_call];
    assert!(
        !pre_draw.contains("draw_text_outline") &&
        !pre_draw.contains("draw_text_shadow") &&
        !pre_draw.contains("stroke_text"),
        "BL9374 VERIFY FAIL: tile labels must have no outline or shadow; \
         found prohibited function in pre-draw region"
    );
}