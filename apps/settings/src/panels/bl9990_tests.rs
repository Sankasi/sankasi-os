//! BL9990 (owner/settings-mouse-preview-overlap, P0): VERIFY FAIL of BL9979 on PC5, dark and light — Settings >
//! Mouse. The Touchpad section is gone, but the pointer speed preview box still covered the end of "Move the slider:
//! the cursor shows the travel", and six stray dots sat beside Natural scrolling.
//!
//! Both halves are measured here on the pane as it is drawn: the instruction line's own text box against the top of
//! the preview surface, and the strip beside the Natural scrolling label for the arrows' detached triangles.
use super::*;

/// The Mouse pane drawn at `scale` in `theme`, with every text box it logged and the preview surface's rect.
fn mouse_pane(theme: &Theme, scale: f32, w: u32) -> (Renderer, Vec<(String, i32, i32, i32, i32)>, (i32, i32, u32, u32)) {
    TEXT_BOXES.with(|l| l.borrow_mut().clear());
    let mut font = FontCache::new(13.0 * scale);
    let mut buf = Renderer::new_scaled_f(900, 1400, scale);
    draw_mouse_only(&mut buf, theme, &mut font, 0, 0, w);
    let boxes = TEXT_BOXES.with(|l| l.borrow().clone());
    let preview = MOUSE_CONTROLS.with(|c| {
        c.borrow()
            .iter()
            .find(|(_, _, _, _, kind)| *kind == MouseControl::SpeedPreview)
            .map(|(x, y, pw, ph, _)| (*x, *y, *pw, *ph))
            .expect("BL9990: the Mouse pane registers the pointer speed preview")
    });
    (buf, boxes, preview)
}

fn box_of(boxes: &[(String, i32, i32, i32, i32)], text: &str) -> (i32, i32, i32, i32) {
    boxes
        .iter()
        // a prefix: the line is ellipsized at 2x and at the narrow owner-laptop width
        .find(|(t, _, _, _, _)| t.starts_with(text))
        .map(|(_, x, y, w, h)| (*x, *y, *w, *h))
        .unwrap_or_else(|| panic!("BL9990: the Mouse pane draws no line starting {text:?}"))
}

/// The preview surface starts a real gap below the instruction line's own box — at 1x and 2x, in both appearances,
/// at the width an owner laptop gives the pane — so its frost and rim can never cover the end of the line.
#[test]
fn bl9990_the_pointer_speed_preview_starts_below_its_instruction_line() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1.0f32, 2.0] {
            for w in [400u32, 300] {
                let (_, boxes, (px, py, pw, ph)) = mouse_pane(&theme, scale, w);
                let font = FontCache::new(13.0 * scale);
                let cy = box_of(&boxes, "Pointer speed preview").1 - 6;
                let (_, hy, _, hh) = box_of(&boxes, "Move the slider");
                // the pane's own geometry is the geometry the helpers say it is
                assert_eq!(hy, mouse_hint_y(cy), "BL9990: at {scale}x in {name} the instruction line moved off its band");
                assert_eq!(py, mouse_preview_y(&font, cy), "BL9990: at {scale}x in {name} the preview is not where the gutter puts it");
                // the line's own box, and the surface that must not touch it
                let gap = py - (hy + hh);
                assert!(
                    gap >= PREVIEW_HINT_GAP,
                    "BL9990: at {scale}x in {name} at {w} px the preview covers the instruction line — the gap is {gap} px, {PREVIEW_HINT_GAP} wanted"
                );
                // and the surface stays inside its card, over the card's 12 px bottom gutter
                let card_h = mouse_preview_card_h(&font, cy) as i32;
                assert!(
                    py + ph as i32 + PREVIEW_GUTTER_BOTTOM as i32 <= cy + card_h,
                    "BL9990: at {scale}x in {name} the preview's bottom gutter is short ({} + {PREVIEW_GUTTER_BOTTOM} > {card_h})",
                    ph
                );
                assert!(px > 0 && ph == SPEED_PREVIEW_H, "BL9990: the preview keeps its {SPEED_PREVIEW_H} px height");
            }
        }
    }
}

/// The six detached triangles the old hand-rasterised arrows left beside "Natural scrolling" are gone: the strip
/// between the label and the row's switch holds nothing but the card.
#[test]
fn bl9990_no_stray_dots_beside_natural_scrolling() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1.0f32, 2.0] {
            let (buf, boxes, _) = mouse_pane(&theme, scale, 400);
            let (lx, ly, lw, lh) = box_of(&boxes, "Natural scrolling");
            let ink = theme.mut_;
            let (bw, bh) = buf.size_px();
            // the strip the arrows used to occupy: 8 px after the label, CONTROL_ROW_HEIGHT tall
            let x0 = (buf.px(lx + lw + 6) as u32).min(bw);
            let x1 = (buf.px(lx + lw + 6 + 34) as u32).min(bw);
            let y0 = (buf.px(ly - CONTROL_ROW_HEIGHT as i32 / 2).max(0) as u32).min(bh);
            let y1 = (buf.px(ly + lh + CONTROL_ROW_HEIGHT as i32 / 2) as u32).min(bh);
            let near = |c: [u8; 3], p: u32| {
                let (r, g, b) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
                (r as i32 - c[0] as i32).abs() <= 16 && (g as i32 - c[1] as i32).abs() <= 16 && (b as i32 - c[2] as i32).abs() <= 16
            };
            let mut found = 0;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    if near(ink, buf.pixels()[(yy * bw + xx) as usize]) {
                        found += 1;
                    }
                }
            }
            assert_eq!(found, 0, "BL9990: at {scale}x in {name} the strip beside Natural scrolling still holds {found} arrow pixels in the muted ink");
        }
    }
}

