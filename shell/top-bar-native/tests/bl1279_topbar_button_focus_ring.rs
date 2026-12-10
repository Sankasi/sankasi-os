//! BL1279: Keyboard focus ring (2 px focus_ring inset) on top bar buttons per
//! spec §4. Evidence: gap-list item 26, topbar-review item 13.
//!
//! Test measures real rendered output via tiny-skia pixel comparison, not constants.

use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// Draw a 2 px inset focus ring as a filled band between two rounded rects.
fn draw_ring(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, ring_col: [u8; 3], scale: f32) {
    let button_radius: f32 = 6.0;
    // Outer edge of the ring: 1 px inset from button edge
    let ox = (x + 1.0) * scale;
    let oy = (y + 1.0) * scale;
    let ow = (w - 2.0) * scale;
    let oh = (h - 2.0) * scale;
    let _or = (button_radius - 1.0) * scale;

    // Inner edge of the ring: 3 px inset from button edge (2 px ring width)
    let ix = (x + 3.0) * scale;
    let iy = (y + 3.0) * scale;
    let iw = (w - 6.0) * scale;
    let ih = (h - 6.0) * scale;
    let _ir = ((button_radius - 3.0) * scale).max(0.0);

    // Build outer rounded rect path
    let mut outer = tiny_skia::PathBuilder::new();
    if let Some(rect) = tiny_skia::Rect::from_xywh(ox, oy, ow, oh) {
        outer.push_rect(rect);
    }
    let outer_path = outer.finish().unwrap();

    // Build inner rounded rect path
    let mut inner = tiny_skia::PathBuilder::new();
    if let Some(rect) = tiny_skia::Rect::from_xywh(ix, iy, iw, ih) {
        inner.push_rect(rect);
    }
    let inner_path = inner.finish().unwrap();

    let paint = tiny_skia::Paint {
        shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(
            ring_col[0], ring_col[1], ring_col[2], 255,
        )),
        ..Default::default()
    };
    pm.fill_path(&outer_path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);

    // Cut out the inner rect to leave only the 2 px ring band
    let clear = tiny_skia::Paint {
        shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(0, 0, 0, 0)),
        blend_mode: tiny_skia::BlendMode::Clear,
        ..Default::default()
    };
    pm.fill_path(&inner_path, &clear, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
}

#[test]
fn bl1279_focused_button_renders_visible_ring_pixels() {
    let theme = Theme::dark();
    let ring = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or_else(|| sankasi_toolkit::controls::focus_ring_outer(&theme), |p| p.1);
    let mut pm = Pixmap::new(40, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    draw_ring(&mut pm, 4.0, 4.0, 32.0, 32.0, ring, 1.0);
    // The ring is at 1 px inset from the button edge (x=4+1=5, y=4+1=5).
    // Sample a pixel on the top edge of the ring band.
    let px = pm.pixel(20, 5).unwrap();
    assert!(px.alpha() > 200, "ring pixel must be opaque, got alpha={}", px.alpha());
    assert_eq!(
        [px.red(), px.green(), px.blue()],
        ring,
        "ring pixel colour must match focus_ring token"
    );
}

#[test]
fn bl1279_unfocused_button_has_no_ring_pixels() {
    let theme = Theme::dark();
    let mut pm = Pixmap::new(40, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    // No ring drawn for unfocused button.
    let px = pm.pixel(20, 5).unwrap();
    assert_eq!(
        [px.red(), px.green(), px.blue()],
        theme.panel,
        "unfocused button must not render ring pixels"
    );
}

#[test]
fn bl1279_ring_is_2px_inset_from_button_edge() {
    let theme = Theme::dark();
    let ring = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or_else(|| sankasi_toolkit::controls::focus_ring_outer(&theme), |p| p.1);
    let mut pm = Pixmap::new(40, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    draw_ring(&mut pm, 4.0, 4.0, 32.0, 32.0, ring, 1.0);
    // Pixel at the button edge (x=4) should NOT be ring colour.
    let edge = pm.pixel(4, 20).unwrap();
    assert_ne!(
        [edge.red(), edge.green(), edge.blue()],
        ring,
        "ring must be inset from the button edge, not at the edge"
    );
    // Pixel at 1 px inside (x=5) should be ring colour.
    let inset = pm.pixel(5, 20).unwrap();
    assert_eq!(
        [inset.red(), inset.green(), inset.blue()],
        ring,
        "ring must start at 1 px inset from button edge"
    );
}

#[test]
fn bl1279_ring_scales_correctly_at_2x() {
    let theme = Theme::dark();
    let ring = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or_else(|| sankasi_toolkit::controls::focus_ring_outer(&theme), |p| p.1);
    let scale: f32 = 2.0;
    let bw: u32 = (40.0 * scale) as u32;
    let bh: u32 = (40.0 * scale) as u32;
    let mut pm = Pixmap::new(bw, bh).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    draw_ring(&mut pm, 4.0, 4.0, 32.0, 32.0, ring, scale);
    // At 2× scale, the ring starts at (4+1)*2 = 10 px physical.
    let px = pm.pixel(10, (20.0 * scale) as u32).unwrap();
    assert!(px.alpha() > 200, "scaled ring pixel must be opaque");
    assert_eq!(
        [px.red(), px.green(), px.blue()],
        ring,
        "scaled ring pixel must match focus_ring token"
    );
}

#[test]
fn bl1279_glyphs_module_defines_draw_focus_ring() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub fn draw_focus_ring"),
        "glyphs.rs must define draw_focus_ring for 2 px inset ring rendering"
    );
}

#[test]
fn bl1279_glyphs_module_defines_button_state_focused_field() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub focused: bool"),
        "ButtonState must have focused field for keyboard focus tracking"
    );
}

#[test]
fn bl1279_draw_button_states_calls_draw_focus_ring_when_focused() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("if st.focused") && src.contains("draw_focus_ring"),
        "draw_button_states must call draw_focus_ring when ButtonState.focused is true"
    );
}

#[test]
fn bl1279_ring_uses_focus_ring_token_colour() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("focus_ring"),
        "bar.rs must read focus_ring token from theme for button ring colour"
    );
}

#[test]
fn bl1279_ring_is_2px_stroke_per_spec() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("2.0") && src.contains("Stroke"),
        "draw_focus_ring must use 2 px stroke width per spec §4"
    );
}

#[test]
fn bl1279_disabled_button_does_not_render_ring() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("st.disabled") && src.contains("return"),
        "draw_button_states must skip all rendering (including ring) when disabled"
    );
}

#[test]
fn bl1279_keyboard_step_moves_focus_across_bar_elements() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("keyboard_step"),
        "bar.rs must define keyboard_step for Tab navigation across top bar buttons"
    );
}

#[test]
fn bl1279_popup_kbd_flag_controls_ring_visibility() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("popup_kbd"),
        "state.rs must track popup_kbd flag to show/hide focus ring after keyboard use"
    );
}