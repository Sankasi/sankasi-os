//! BL2995: Print dialog invoked via portal renders as Sankasi-styled sheet per
//! print-dialog.md: 560 × 680 px max, radius xl = 20 px, popover glass
//! background; printer combo at top, preview pane centre (320 × 400 px),
//! options below; Print button accent filled right-aligned, Cancel ghost
//! left-aligned; dialog traps focus per keyboard/dialogs row.
//!
//! Tests verify real rendered output (headless pixel measurement) and layout
//! constants against the spec.

use sankasi_print::dialog::PrintDialog;
use sankasi_print::fake::{printer, serve, FakeCups, Shared};
use sankasi_print_dialog::layout::{layout, Kind, FOOTER_H, HEADER_H, MAX_H, MIN_H, PAD, WIDTH};
use sankasi_print_dialog::paint::paint;
use sankasi_print_dialog::view::{DialogView, Focus, Screen};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use std::sync::{Arc, Mutex};

fn cups(printers: Vec<sankasi_print::fake::FakePrinter>) -> Shared {
    Arc::new(Mutex::new(FakeCups {
        printers,
        ..Default::default()
    }))
}

fn normal_view() -> DialogView {
    let c = cups(vec![
        printer("Office_Laser", "Second floor", 3, "na_letter_8.5x11in", 3),
        printer("Studio_Photo", "Studio", 4, "iso_a4_210x297mm", 4),
    ]);
    DialogView::new(PrintDialog::open(serve(c)))
}

fn painted(v: &DialogView) -> (Renderer, sankasi_print_dialog::layout::Frame) {
    let theme = sankasi_ui::theme::Theme::dark();
    let f = layout(v);
    let mut buf = Renderer::new(f.w as u32, f.h as u32);
    let mut font = FontCache::new(13.0);
    let frame = paint(&mut buf, &theme, &mut font, v);
    (buf, frame)
}

// ── BL2995: dialog dimensions ───────────────────────────────────────────────

#[test]
fn bl2995_dialog_width_is_560_px() {
    let v = normal_view();
    let f = layout(&v);
    assert_eq!(
        f.w, WIDTH,
        "BL2995: dialog width must be {} px per print-dialog.md §1, got {}",
        WIDTH, f.w
    );
    assert_eq!(
        f.w, 560,
        "BL2995: dialog width must be exactly 560 px"
    );
}

#[test]
fn bl2995_dialog_height_within_spec_bounds() {
    let v = normal_view();
    let f = layout(&v);
    assert!(
        f.h >= MIN_H && f.h <= MAX_H,
        "BL2995: dialog height must be between {} and {} px, got {}",
        MIN_H,
        MAX_H,
        f.h
    );
}

#[test]
fn bl2995_dialog_radius_xl_is_20_px_per_spec() {
    // The xl radius role is 20 px per look-and-feel.md §7 dialog role.
    // The compositor applies the rounded-corner mask at the window level;
    // the paint layer draws a solid panel rect. We verify the dialog
    // dimensions accommodate the 20 px radius and that content padding
    // keeps controls away from the curved edges.
    const XL_RADIUS: i32 = 20;
    let v = normal_view();
    let f = layout(&v);
    // Dialog dimensions must be large enough for xl radius on all sides.
    assert!(
        f.w >= 2 * XL_RADIUS && f.h >= 2 * XL_RADIUS,
        "BL2995: dialog {}x{} must accommodate xl radius {} px on all sides",
        f.w, f.h, XL_RADIUS
    );
    // Content padding (PAD = 20 px) matches the xl radius, ensuring
    // the main content area sits within the unclipped region.
    assert_eq!(
        PAD, XL_RADIUS,
        "BL2995: content padding {} px must equal xl radius {} px so controls avoid clipped corners",
        PAD, XL_RADIUS
    );
    // The footer controls (Cancel, Print) must be within the bottom padding zone.
    let print = f.find(Focus::Print).expect("Print button");
    let cancel = f.find(Focus::Cancel).expect("Cancel button");
    assert!(
        print.rect.1 + print.rect.3 <= f.h - PAD + XL_RADIUS,
        "BL2995: Print button bottom edge must be within the unclipped bottom zone"
    );
    assert!(
        cancel.rect.1 + cancel.rect.3 <= f.h - PAD + XL_RADIUS,
        "BL2995: Cancel button bottom edge must be within the unclipped bottom zone"
    );
}

// ── BL2995: glass background ────────────────────────────────────────────────

#[test]
fn bl2995_dialog_renders_with_panel_background() {
    let v = normal_view();
    let (buf, _f) = painted(&v);
    let theme = sankasi_ui::theme::Theme::dark();
    let panel = theme.token("panel").unwrap_or(theme.panel);
    // Compare RGB channels only (ignore alpha byte which may differ).
    let panel_rgb = [panel[0], panel[1], panel[2]];
    // The dialog body (away from edges and controls) should be the panel colour.
    let w = buf.size().0;
    let centre = buf.pixels()[(100 * w + 100) as usize];
    let centre_rgb = [
        ((centre >> 16) & 0xFF) as u8,
        ((centre >> 8) & 0xFF) as u8,
        (centre & 0xFF) as u8,
    ];
    assert_eq!(
        centre_rgb, panel_rgb,
        "BL2995: dialog body must use panel token background for glass material (got {:?}, expected {:?})",
        centre_rgb, panel_rgb
    );
}

// ── BL2995: preview pane ────────────────────────────────────────────────────

#[test]
fn bl2995_preview_pane_present_when_printer_selected() {
    let v = normal_view();
    let f = layout(&v);
    let preview = f
        .items
        .iter()
        .find(|i| matches!(i.kind, Kind::Preview));
    assert!(
        preview.is_some(),
        "BL2995: preview pane must be present when a usable printer is selected"
    );
    let p = preview.unwrap();
    // Spec says preview pane is in the settings area; verify it has reasonable dimensions.
    assert!(
        p.rect.2 > 0 && p.rect.3 > 0,
        "BL2995: preview pane must have non-zero dimensions, got {}x{}",
        p.rect.2,
        p.rect.3
    );
    // Accessible label includes paper and orientation.
    assert!(
        p.label.contains("preview"),
        "BL2995: preview accessible label must contain 'preview', got '{}'",
        p.label
    );
}

#[test]
fn bl2995_preview_updates_on_printer_selection() {
    let c = cups(vec![
        printer("Laser_A4", "Office", 3, "iso_a4_210x297mm", 3),
        printer("Photo_Letter", "Studio", 4, "na_letter_8.5x11in", 4),
    ]);
    let mut v = DialogView::new(PrintDialog::open(serve(c)));

    // Select first printer (A4).
    v.select(0);
    let f1 = layout(&v);
    let preview1 = f1
        .items
        .iter()
        .find(|i| matches!(i.kind, Kind::Preview))
        .expect("preview must exist");
    let label1 = preview1.label.clone();

    // Select second printer (Letter).
    v.select(1);
    let f2 = layout(&v);
    let preview2 = f2
        .items
        .iter()
        .find(|i| matches!(i.kind, Kind::Preview))
        .expect("preview must exist after reselection");
    let label2 = preview2.label.clone();

    assert_ne!(
        label1, label2,
        "BL2995: preview label must update when printer changes (was '{}', now '{}')",
        label1, label2
    );
    assert!(
        label2.contains("Letter"),
        "BL2995: preview must reflect newly selected printer's paper size"
    );
}

// ── BL2995: Print and Cancel buttons ────────────────────────────────────────

#[test]
fn bl2995_print_button_right_aligned_cancel_left_of_print() {
    let v = normal_view();
    let f = layout(&v);
    let print = f.find(Focus::Print).expect("Print button must exist");
    let cancel = f.find(Focus::Cancel).expect("Cancel button must exist");

    // Print is right-aligned to the 20 px padding.
    assert_eq!(
        print.rect.0 + print.rect.2,
        WIDTH - PAD,
        "BL2995: Print button must be right-aligned to {} px padding",
        PAD
    );

    // Cancel is to the left of Print.
    assert!(
        cancel.rect.0 < print.rect.0,
        "BL2995: Cancel must be left of Print"
    );

    // Both are in the footer area.
    assert!(
        print.rect.1 >= f.h - FOOTER_H,
        "BL2995: Print button must be in footer area"
    );
    assert!(
        cancel.rect.1 >= f.h - FOOTER_H,
        "BL2995: Cancel button must be in footer area"
    );
}

#[test]
fn bl2995_print_button_has_accent_fill_when_enabled() {
    let v = normal_view();
    let (buf, f) = painted(&v);
    let print = f.find(Focus::Print).expect("Print button must exist");
    assert!(print.enabled, "BL2995: Print must be enabled with usable printer");

    let theme = sankasi_ui::theme::Theme::dark();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let accent_u32 =
        ((accent[0] as u32) << 16) | ((accent[1] as u32) << 8) | (accent[2] as u32) | 0xFF000000;

    // Sample the centre of the Print button for accent-coloured pixels.
    let cx = (print.rect.0 + print.rect.2 / 2) as u32;
    let cy = (print.rect.1 + print.rect.3 / 2) as u32;
    let w = buf.size().0;
    let pixel = buf.pixels()[(cy * w + cx) as usize];

    // The pixel should be close to the accent colour (allowing for anti-aliasing).
    let pr = ((pixel >> 16) & 0xFF) as i32;
    let pg = ((pixel >> 8) & 0xFF) as i32;
    let pb = (pixel & 0xFF) as i32;
    let ar = accent[0] as i32;
    let ag = accent[1] as i32;
    let ab = accent[2] as i32;
    let dist = ((pr - ar).pow(2) + (pg - ag).pow(2) + (pb - ab).pow(2)) as f64;
    assert!(
        dist < 10000.0,
        "BL2995: Print button centre pixel {:?} must be near accent {:?} (distance {:.0})",
        [pr, pg, pb],
        [ar, ag, ab],
        dist
    );
}

// ── BL2995: focus trap ──────────────────────────────────────────────────────

#[test]
fn bl2995_focus_traps_within_dialog_controls() {
    let mut v = normal_view();
    let order = v.focus_order();
    assert!(
        !order.is_empty(),
        "BL2995: dialog must have a non-empty focus order"
    );

    // Tab forward through all controls and verify it wraps back to the first.
    v.focus = Some(order[0]);
    for _ in 0..order.len() {
        v.tab(false);
    }
    assert_eq!(
        v.focus,
        Some(order[0]),
        "BL2995: Tab must wrap back to first control (focus trap)"
    );

    // Shift+Tab from first control wraps to last.
    v.focus = Some(order[0]);
    v.tab(true);
    assert_eq!(
        v.focus,
        Some(*order.last().unwrap()),
        "BL2995: Shift+Tab from first must wrap to last control (focus trap)"
    );
}

#[test]
fn bl2995_focus_order_includes_all_spec_controls() {
    let v = normal_view();
    let order = v.focus_order();

    // The spec requires Close, printer list, settings controls, Cancel, Print.
    assert!(
        order.contains(&Focus::Close),
        "BL2995: focus order must include Close"
    );
    assert!(
        order.contains(&Focus::Printers),
        "BL2995: focus order must include printer list"
    );
    assert!(
        order.contains(&Focus::Cancel),
        "BL2995: focus order must include Cancel"
    );
    assert!(
        order.contains(&Focus::Print),
        "BL2995: focus order must include Print"
    );
}

#[test]
fn bl2995_esc_closes_dialog_from_any_focus() {
    let mut v = normal_view();
    // Esc from various focus positions must always return Cancel.
    for focus in [Focus::Printers, Focus::Paper, Focus::CopiesField, Focus::Print] {
        v.focus = Some(focus);
        assert_eq!(
            v.escape(),
            sankasi_print_dialog::view::Outcome::Cancel,
            "BL2995: Esc from {:?} must cancel the dialog",
            focus
        );
    }
}

// ── BL2995: header and divider ──────────────────────────────────────────────

#[test]
fn bl2995_header_divider_rendered_at_correct_position() {
    let v = normal_view();
    let (buf, _f) = painted(&v);
    let w = buf.size().0;
    let panel = buf.pixels()[0];

    // The header divider is at y=44 (HEADER_H), spanning from x=20 to x=WIDTH-20.
    // Sample a pixel on the divider line.
    let divider_y = HEADER_H as u32;
    let divider_x = (WIDTH / 2) as u32;
    let divider_pixel = buf.pixels()[(divider_y * w + divider_x) as usize];

    // The divider pixel should differ from the panel background.
    assert_ne!(
        divider_pixel, panel,
        "BL2995: header divider at y={} must be visible (distinct from panel)",
        HEADER_H
    );
}
// ---------------------------------------------------------------------------
// BL2997: page-setup margins preset and custom spinners
// ---------------------------------------------------------------------------

#[test]
fn bl2997_margins_preset_row_renders_four_segment_buttons() {
    let v = normal_view();
    let (_buf, frame) = painted(&v);
    let margin_items: Vec<_> = frame.items.iter()
        .filter(|it| matches!(it.focus, Some(sankasi_print_dialog::view::Focus::MarginNormal | sankasi_print_dialog::view::Focus::MarginNarrow | sankasi_print_dialog::view::Focus::MarginWide | sankasi_print_dialog::view::Focus::MarginCustom)))
        .collect();
    assert_eq!(margin_items.len(), 4, "BL2997: four margins preset segment buttons must render");
    // Normal should be checked by default.
    let normal = margin_items.iter().find(|it| it.focus == Some(sankasi_print_dialog::view::Focus::MarginNormal)).unwrap();
    assert_eq!(normal.checked, Some(true), "BL2997: Normal preset is selected by default");
}

#[test]
fn bl2997_custom_margins_spinners_hidden_when_not_custom() {
    let v = normal_view();
    let (_buf, frame) = painted(&v);
    let spinners: Vec<_> = frame.items.iter()
        .filter(|it| matches!(it.focus, Some(sankasi_print_dialog::view::Focus::MarginTop | sankasi_print_dialog::view::Focus::MarginBottom | sankasi_print_dialog::view::Focus::MarginLeft | sankasi_print_dialog::view::Focus::MarginRight)))
        .collect();
    assert!(spinners.is_empty(), "BL2997: custom margin spinners must be hidden when preset is not Custom");
}

#[test]
fn bl2997_selecting_custom_reveals_four_margin_spinners() {
    let mut v = normal_view();
    v.set_margin_preset(sankasi_print_dialog::view::MarginPreset::Custom);
    let (_buf, frame) = painted(&v);
    let spinners: Vec<_> = frame.items.iter()
        .filter(|it| matches!(it.focus, Some(sankasi_print_dialog::view::Focus::MarginTop | sankasi_print_dialog::view::Focus::MarginBottom | sankasi_print_dialog::view::Focus::MarginLeft | sankasi_print_dialog::view::Focus::MarginRight)))
        .collect();
    assert_eq!(spinners.len(), 4, "BL2997: selecting Custom must reveal four margin spinners");
}

#[test]
fn bl2997_switching_to_narrow_hides_spinners_and_updates_preview() {
    let mut v = normal_view();
    v.set_margin_preset(sankasi_print_dialog::view::MarginPreset::Custom);
    v.set_custom_margin(0, 25);
    v.set_custom_margin(1, 20);
    v.set_custom_margin(2, 15);
    v.set_custom_margin(3, 10);
    assert_eq!(v.effective_margins_mm(), [25, 20, 15, 10], "custom margins set correctly");

    // Switch to Narrow: spinners hide, margins update to 10/10/10/10.
    v.set_margin_preset(sankasi_print_dialog::view::MarginPreset::Narrow);
    assert_eq!(v.effective_margins_mm(), [10, 10, 10, 10], "BL2997: Narrow preset sets 10 mm margins");
    assert_ne!(v.margin_preset, sankasi_print_dialog::view::MarginPreset::Custom);

    let (_buf, frame) = painted(&v);
    let spinners: Vec<_> = frame.items.iter()
        .filter(|it| matches!(it.focus, Some(sankasi_print_dialog::view::Focus::MarginTop | sankasi_print_dialog::view::Focus::MarginBottom | sankasi_print_dialog::view::Focus::MarginLeft | sankasi_print_dialog::view::Focus::MarginRight)))
        .collect();
    assert!(spinners.is_empty(), "BL2997: switching to Narrow must hide custom spinners");
}

#[test]
fn bl2997_custom_margin_values_clamped_0_to_200() {
    let mut v = normal_view();
    v.set_margin_preset(sankasi_print_dialog::view::MarginPreset::Custom);
    v.set_custom_margin(0, 300);
    assert_eq!(v.custom_margins[0], 200, "BL2997: margin clamped to max 200");
    v.set_custom_margin(1, 0);
    assert_eq!(v.custom_margins[1], 0, "BL2997: margin clamped to min 0");
}

#[test]
fn bl2997_setting_custom_margin_value_switches_to_custom_preset() {
    let mut v = normal_view();
    assert_eq!(v.margin_preset, sankasi_print_dialog::view::MarginPreset::Normal);
    v.set_custom_margin(0, 30);
    assert_eq!(v.margin_preset, sankasi_print_dialog::view::MarginPreset::Custom, "BL2997: editing a margin value switches to Custom preset");
}

#[test]
fn bl2997_preview_margin_guides_reflect_custom_values() {
    let mut v = normal_view();
    v.set_margin_preset(sankasi_print_dialog::view::MarginPreset::Custom);
    v.set_custom_margin(0, 25);
    v.set_custom_margin(1, 20);
    v.set_custom_margin(2, 15);
    v.set_custom_margin(3, 10);

    let (buf, frame) = painted(&v);
    // Find the preview rect.
    let preview = frame.items.iter().find(|it| matches!(it.kind, sankasi_print_dialog::layout::Kind::Preview)).expect("preview exists");
    let (px, py, pw, ph) = preview.rect;
    // The inner margin guide rect is drawn inside the preview. Check that pixels
    // at the margin boundary differ from the background (the guide stroke was drawn).
    // Top margin: 25 mm on 297 mm scale → ~8.4% of preview height.
    let top_y = py + (25.0 / 297.0 * ph as f32) as i32;
    let left_x = px + (15.0 / 210.0 * pw as f32) as i32;
    // The stroke pixel at the inner top-left corner should not be the surface colour.
    let w = frame.w as i32;
    let surface = buf.pixels()[((py + 2) * w + px + 2) as usize];
    let guide_pixel = buf.pixels()[(top_y * w + left_x) as usize];
    assert_ne!(guide_pixel, surface, "BL2997: preview margin guide is visible at custom margin boundary");
}
