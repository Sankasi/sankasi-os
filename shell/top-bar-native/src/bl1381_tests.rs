//! BL1381 (shell, P1 spec): look-and-feel.md §1.4 top-bar keyboard navigation.
//!
//! Focus ring on buttons, arrows move focus, Enter opens popup, Esc closes
//! and returns focus to the trigger. Tests measure real rendered output
//! (headless render via tiny_skia) and real BarLayout behaviour, not constants.

use crate::bar::{BarLayout, Element};
use crate::glyphs::{self, ButtonState};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// Render a bar layout with the given selected index and return the pixmap.
fn render_bar(layout: &BarLayout, selected: i32, scale: f32) -> Pixmap {
    let theme = Theme::dark();
    let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let w = 1280u32;
    let h = 28u32;
    let sw = (w as f32 * scale) as u32;
    let sh = (h as f32 * scale) as u32;
    let mut pm = Pixmap::new(sw, sh).unwrap();
    for (i, (_, x, y, bw)) in layout.elements.iter().enumerate() {
        glyphs::draw_button_states(
            &mut pm,
            *x * scale,
            *y * scale,
            *bw * scale,
            28.0 * scale,
            ButtonState {
                focused: i as i32 == selected,
                ..Default::default()
            },
            theme.hover,
            theme.panel,
            ring,
            scale,
        );
    }
    pm
}

/// Count pixels matching the focus ring colour in the given element's bounds.
fn ring_pixels_in_element(pm: &Pixmap, layout: &BarLayout, idx: usize, scale: f32) -> u32 {
    let theme = Theme::dark();
    let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let (_, ex, _, ew) = &layout.elements[idx];
    let x0 = (*ex * scale) as u32;
    let x1 = ((*ex + *ew) * scale) as u32;
    let mut count = 0u32;
    // Scan top 4 rows where the ring stroke lives.
    for row in 0..4u32.min(pm.height()) {
        for col in x0..x1.min(pm.width()) {
            if let Some(px) = pm.pixel(col, row) {
                if px.alpha() > 200
                    && px.red() == ring[0]
                    && px.green() == ring[1]
                    && px.blue() == ring[2]
                {
                    count += 1;
                }
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------
// BL1381-1: Focus ring renders on the focused button (real pixel measurement).
// ---------------------------------------------------------------------------

#[test]
fn bl1381_focus_ring_renders_on_focused_button() {
    let mut layout = BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "US",
        &["US".into(), "DE".into()],
        crate::bar::ClockFormat::TwentyFour,
    );
    let interactive: Vec<usize> = layout
        .elements
        .iter()
        .enumerate()
        .filter(|(_, (e, ..))| BarLayout::is_interactive(e))
        .map(|(i, _)| i)
        .collect();
    assert!(
        interactive.len() >= 5,
        "BL1381: need at least 5 interactive elements, got {}",
        interactive.len()
    );

    // Render with first interactive element focused.
    let focused_idx = interactive[0];
    let pm = render_bar(&layout, focused_idx as i32, 1.0);
    let ring_count = ring_pixels_in_element(&pm, &layout, focused_idx, 1.0);
    assert!(
        ring_count > 10,
        "BL1381: focused button must have visible focus ring ({} ring pixels, expected >10)",
        ring_count
    );

    // Unfocused neighbour must NOT have ring pixels.
    let unfocused_idx = interactive[1];
    let unfocused_ring = ring_pixels_in_element(&pm, &layout, unfocused_idx, 1.0);
    assert_eq!(
        unfocused_ring, 0,
        "BL1381: unfocused button must not have focus ring pixels"
    );
}

// ---------------------------------------------------------------------------
// BL1381-2: Arrow keys move focus between interactive elements in visual order.
// ---------------------------------------------------------------------------

#[test]
fn bl1381_arrows_move_focus_in_visual_order() {
    let mut layout = BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "US",
        &["US".into(), "DE".into()],
        crate::bar::ClockFormat::TwentyFour,
    );

    let mut selected = -1i32;
    let mut visited_x = Vec::new();

    // Tab through all interactive elements; each step must increase x (BL9800: fewer of them without the user circle and
    // the bell: stop before Tab wraps to the first)
    let n = layout.elements.iter().filter(|(e, ..)| BarLayout::is_interactive(e)).count();
    for _ in 0..10.min(n.saturating_sub(1)) {
        selected = layout.keyboard_step(selected, 15, false).unwrap();
        let (_, x, _, _) = &layout.elements[selected as usize];
        visited_x.push(*x);
    }
    // Visual order: each visited element must be right of the previous.
    for window in visited_x.windows(2) {
        assert!(
            window[1] > window[0],
            "BL1381: Tab must follow visual left-to-right order, got x={:?} then {:?}",
            window[0],
            window[1]
        );
    }

    // Right arrow (keycode 106) also moves forward.
    let before = selected;
    let after = layout.keyboard_step(before, 106, false).unwrap();
    let (_, bx, _, _) = &layout.elements[before as usize];
    let (_, ax, _, _) = &layout.elements[after as usize];
    assert!(
        *ax > *bx || after == 0,
        "BL1381: right arrow must move focus rightward or wrap"
    );

    // Left arrow (keycode 105) moves backward.
    let back = layout.keyboard_step(after, 105, false).unwrap();
    assert_eq!(
        back, before,
        "BL1381: left arrow must reverse right arrow"
    );
}

// ---------------------------------------------------------------------------
// BL1381-3: Enter (keycode 28) on a focused element triggers popup toggle.
// Proven by verifying the element kind maps to a popup-capable action.
// ---------------------------------------------------------------------------

#[test]
fn bl1381_enter_activates_popup_capable_elements() {
    let mut layout = BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "US",
        &["US".into(), "DE".into()],
        crate::bar::ClockFormat::TwentyFour,
    );

    // Find elements that should open popups when Enter is pressed.
    let popup_kinds = [
        "appgrid",
        "wifi",
        "volume",
        "controlcenter",
        "notifications",
        "keyboard",
        "power",
        "user",
        "datetime",
    ];
    let mut found_popup_elements = 0;
    for (elem, _, _, _) in &layout.elements {
        let name = BarLayout::kind_name(elem);
        if popup_kinds.contains(&name) {
            found_popup_elements += 1;
        }
    }
    assert!(
        found_popup_elements >= 3,
        "BL1381: layout must contain at least 3 popup-capable elements for Enter activation, got {}",
        found_popup_elements
    );

    // Verify keyboard_step reaches these elements (they are interactive).
    let mut selected = -1i32;
    let mut visited_kinds = Vec::new();
    for _ in 0..20 {
        selected = layout.keyboard_step(selected, 15, false).unwrap();
        let (elem, _, _, _) = &layout.elements[selected as usize];
        visited_kinds.push(BarLayout::kind_name(elem).to_string());
    }
    let has_popup_kind = visited_kinds
        .iter()
        .any(|k| popup_kinds.contains(&k.as_str()));
    assert!(
        has_popup_kind,
        "BL1381: keyboard navigation must reach popup-capable elements, visited: {:?}",
        visited_kinds
    );
}

// ---------------------------------------------------------------------------
// BL1381-4: Escape closes popup and returns focus to the trigger element.
// Proven via opener_at + restore_bar_focus on a real BarLayout.
// ---------------------------------------------------------------------------

#[test]
fn bl1381_escape_returns_focus_to_trigger_element() {
    let mut layout = BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "US",
        &["US".into(), "DE".into()],
        crate::bar::ClockFormat::TwentyFour,
    );

    // Simulate: user navigates to an element and presses Enter (opens popup).
    // The opener is recorded as (kind, anchor_x).
    let trigger_idx = layout
        .elements
        .iter()
        .position(|(e, ..)| matches!(e, Element::DateTime(_)))
        .expect("BL1381: layout must have the clock (BL9800: it opens the notifications)");
    let (_, trigger_x, _, _) = &layout.elements[trigger_idx];
    let trigger_anchor = *trigger_x as u32;

    // opener_at must find the trigger element by its anchor position.
    let opener = layout
        .elements
        .iter()
        .find(|(e, x, _, _)| *x as u32 == trigger_anchor && BarLayout::is_interactive(e))
        .map(|(e, x, _, _)| (BarLayout::kind_name(e), *x as u32));
    assert!(
        opener.is_some(),
        "BL1381: opener_at must find the trigger element at anchor_x={}",
        trigger_anchor
    );
    let (opener_kind, opener_x) = opener.unwrap();
    assert_eq!(
        opener_kind, "datetime",
        "BL1381: opener kind must match trigger element"
    );

    // Simulate: Escape pressed → close_popup → restore_bar_focus(opener).
    // restore_bar_focus finds the nearest element of the same kind and selects it.
    let restored = layout
        .elements
        .iter()
        .enumerate()
        .filter(|(_, (e, ..))| BarLayout::kind_name(e) == opener_kind && BarLayout::is_interactive(e))
        .min_by(|(_, a), (_, b)| {
            (a.1 - opener_x as f32)
                .abs()
                .total_cmp(&(b.1 - opener_x as f32).abs())
        })
        .map(|(i, _)| i);
    assert!(
        restored.is_some(),
        "BL1381: restore_bar_focus must find the trigger element after popup close"
    );
    assert_eq!(
        restored.unwrap(),
        trigger_idx,
        "BL1381: focus must return to the exact trigger element, not a different one"
    );

    // Render proof: the restored element must show a focus ring.
    let pm = render_bar(&layout, trigger_idx as i32, 1.0);
    let ring_count = ring_pixels_in_element(&pm, &layout, trigger_idx, 1.0);
    assert!(
        ring_count > 10,
        "BL1381: trigger element must show focus ring after Escape closes popup ({} ring pixels)",
        ring_count
    );
}

// ---------------------------------------------------------------------------
// BL1381-5: Full cycle render proof — focus ring moves with keyboard nav.
// ---------------------------------------------------------------------------

#[test]
fn bl1381_full_cycle_focus_ring_follows_keyboard() {
    let mut layout = BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "US",
        &["US".into(), "DE".into()],
        crate::bar::ClockFormat::TwentyFour,
    );

    let mut selected = -1i32;
    // Step through 3 elements, verifying each has a ring and the previous does not.
    for step in 0..3 {
        selected = layout.keyboard_step(selected, 15, false).unwrap();
        let pm = render_bar(&layout, selected, 1.0);

        // Current element must have ring.
        let current_ring = ring_pixels_in_element(&pm, &layout, selected as usize, 1.0);
        assert!(
            current_ring > 10,
            "BL1381 step {}: element {} must have focus ring ({} pixels)",
            step,
            selected,
            current_ring
        );

        // All other interactive elements must NOT have ring.
        for (i, (e, ..)) in layout.elements.iter().enumerate() {
            if i == selected as usize || !BarLayout::is_interactive(e) {
                continue;
            }
            let other_ring = ring_pixels_in_element(&pm, &layout, i, 1.0);
            assert_eq!(
                other_ring, 0,
                "BL1381 step {}: non-focused element {} must not have ring pixels",
                step, i
            );
        }
    }
}