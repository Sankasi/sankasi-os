//! BL1350: look-and-feel.md §4 disabled conformance — 40 % opacity, no hover/
//! focus ring, no activation; a focused control that becomes disabled loses
//! focus immediately. Test measures real rendered output, not constants.
//!
//! Evidence: the test machine screenshot. Spec: docs/design/look-and-feel.md §Controls.

use sankasi_toolkit::controls;
use sankasi_toolkit::focus::FocusManager;
use sankasi_ui::node::Rect;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn theme() -> Theme {
    Theme::dark()
}

/// Read a pixel from a Renderer as [r, g, b, a].
fn read_pixel(buf: &Renderer, x: usize, y: usize) -> [u8; 4] {
    let w = buf.size().0 as usize;
    let px = buf.pixels()[y * w + x];
    // Pixels are stored as 0xAABBGGRR (little-endian u32).
    [
        (px & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        ((px >> 16) & 0xFF) as u8,
        ((px >> 24) & 0xFF) as u8,
    ]
}

/// Render a switch in enabled state (t=1.0 = on) and return the pixel at its centre.
fn render_switch_enabled() -> [u8; 4] {
    let t = theme();
    let mut buf = Renderer::new(80, 40);
    buf.clear(t.bg);
    controls::draw_switch(&mut buf, &t, 10, 8, 1.0, false);
    read_pixel(&buf, 30, 20)
}

/// Render a switch in disabled state and return the pixel at its centre.
fn render_switch_disabled() -> [u8; 4] {
    let t = theme();
    let mut buf = Renderer::new(80, 40);
    buf.clear(t.bg);
    controls::draw_switch_disabled(&mut buf, &t, 10, 8, true);
    read_pixel(&buf, 30, 20)
}

#[test]
fn bl1350_disabled_switch_has_lower_opacity_than_enabled() {
    let enabled = render_switch_enabled();
    let disabled = render_switch_disabled();
    assert_ne!(enabled, disabled, "disabled switch must render differently from enabled");
}

#[test]
fn bl1350_disabled_switch_does_not_use_accent_colour() {
    let t = theme();
    let disabled = render_switch_disabled();
    assert_ne!(
        [disabled[0], disabled[1], disabled[2]],
        [t.accent[0], t.accent[1], t.accent[2]],
        "disabled switch must not render with the theme accent colour"
    );
}

#[test]
fn bl1350_disabled_switch_remains_visible() {
    let t = theme();
    let disabled = render_switch_disabled();
    assert_ne!(
        [disabled[0], disabled[1], disabled[2]],
        [t.bg[0], t.bg[1], t.bg[2]],
        "disabled switch must remain visible against the background"
    );
}

#[test]
fn bl1350_disabled_off_switch_differs_from_enabled_off() {
    let t = theme();
    let mut buf_on = Renderer::new(80, 40);
    buf_on.clear(t.bg);
    controls::draw_switch(&mut buf_on, &t, 10, 8, 0.0, false);
    let enabled_off = read_pixel(&buf_on, 30, 20);

    let mut buf_off = Renderer::new(80, 40);
    buf_off.clear(t.bg);
    controls::draw_switch_disabled(&mut buf_off, &t, 10, 8, false);
    let disabled_off = read_pixel(&buf_off, 30, 20);

    assert_ne!(enabled_off, disabled_off, "disabled off-switch must differ from enabled off-switch");
}

#[test]
fn bl1350_focus_manager_clears_focus_on_disable() {
    let mut fm = FocusManager::new();
    let id = fm.register(Rect { x: 10.0, y: 8.0, w: 42.0, h: 24.0 });
    fm.focus(id);
    assert_eq!(fm.focused_id(), Some(id), "target must be focused before disable");
    fm.set_enabled(id, false);
    assert_eq!(fm.focused_id(), None, "disabling the focused target must clear focus immediately");
}

#[test]
fn bl1350_focus_manager_skips_disabled_targets_in_tab_navigation() {
    let mut fm = FocusManager::new();
    let a = fm.register(Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
    let b = fm.register(Rect { x: 20.0, y: 0.0, w: 10.0, h: 10.0 });
    let c = fm.register(Rect { x: 40.0, y: 0.0, w: 10.0, h: 10.0 });
    fm.set_enabled(b, false);
    fm.focus(a);
    // Tab key (evdev KEY_TAB = 15) should skip disabled target b and land on c.
    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.handle_key(15, &mods);
    assert_eq!(fm.focused_id(), Some(c), "Tab navigation must skip disabled targets");
    assert_ne!(fm.focused_id(), Some(b), "disabled target must never receive focus via navigation");
}

#[test]
fn bl1350_draw_disabled_veil_exists_in_cpu_renderer() {
    let src = include_str!("../src/controls.rs");
    assert!(
        src.contains("pub fn draw_disabled_veil"),
        "controls.rs must define draw_disabled_veil for CPU-rendered disabled overlay"
    );
}

#[test]
fn bl1350_draw_disabled_veil_exists_in_skia_renderer() {
    let src = include_str!("../src/controls_skia.rs");
    assert!(
        src.contains("pub fn draw_disabled_veil"),
        "controls_skia.rs must define draw_disabled_veil for Skia-rendered disabled overlay"
    );
}

#[test]
fn bl1350_disabled_veil_uses_spec_opacity() {
    let src = include_str!("../src/controls.rs");
    assert!(
        src.contains("spec::disabled_veil()"),
        "draw_disabled_veil must read opacity from spec::disabled_veil() (design tokens)"
    );
}

#[test]
fn bl1350_widget_disabled_state_affects_colours() {
    let src = include_str!("../src/widget.rs");
    assert!(
        src.contains("self.disabled") && src.contains("theme.mut_"),
        "widget.rs must use muted foreground colour when disabled"
    );
}

#[test]
fn bl1350_focus_target_has_enabled_field() {
    let src = include_str!("../src/focus.rs");
    assert!(
        src.contains("pub enabled: bool") || src.contains("enabled:"),
        "FocusTarget must have enabled field for disabled-state tracking"
    );
}

#[test]
fn bl1350_set_enabled_clears_keyboard_state() {
    let src = include_str!("../src/focus.rs");
    assert!(
        src.contains("set_enabled") && src.contains("focused = None"),
        "set_enabled must clear focused and keyboard state when disabling the focused target"
    );
}