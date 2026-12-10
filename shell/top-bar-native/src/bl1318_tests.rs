//! BL1318: App menu (☰) button must show selected fill when its popover is open.
//! Evidence: gap-list item 5, topbar-review item 12.
use super::*;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::popup::PopupKind;

/// BL1318: app_grid_fill returns Some(selected) when open, None when closed.
#[test]
fn bl1318_app_grid_fill_returns_selected_when_open() {
    let selected = [0x27u8, 0x3A, 0x56];
    assert_eq!(app_grid_fill(true, Some(selected)), Some(selected),
        "BL1318: open state must return selected fill colour");
    assert_eq!(app_grid_fill(false, Some(selected)), None,
        "BL1318: closed state must return no fill");
}

/// BL1318: draw_launcher_trigger paints a filled rounded rect when open.
#[test]
fn bl1318_launcher_trigger_paints_fill_when_open() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1u32, 2] {
            let mut pm = Pixmap::new(40 * scale, 40 * scale).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));
            let blank = pm.clone();
            draw_launcher_trigger(&mut pm, &theme, 2.0, 2.0, 36.0, 36.0, true, 0.0, scale as f32);
            // Centre pixel must differ from background when fill is painted.
            let cx = (20 * scale) as u32;
            let cy = (20 * scale) as u32;
            assert_ne!(pm.pixel(cx, cy), blank.pixel(cx, cy),
                "BL1318: open launcher trigger must paint non-background fill at centre (scale={})", scale);
        }
    }
}

/// BL1318: the AppMenu element rendering path references popup_kind and app_grid_fill.
#[test]
fn bl1318_draw_code_binds_app_menu_to_popup_open_state() {
    let src = include_str!("draw.rs");
    assert!(src.contains("PopupKind::AppMenu"),
        "BL1318: draw.rs must reference PopupKind::AppMenu for open-state detection");
    assert!(src.contains("app_grid_fill(menu_open"),
        "BL1318: AppMenu rendering must call app_grid_fill with menu_open flag");
    assert!(src.contains("fill_rounded_rect"),
        "BL1318: AppMenu rendering must paint a rounded rect fill when open");
}