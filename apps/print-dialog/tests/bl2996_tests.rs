//! BL2996 (print-dialog.md 5: 120 × 160 px, beside the settings): Print preview pane — viewport at actual paper proportions,
//! page navigation via arrow buttons and keyboard, "Page X of Y" indicator centred
//! below preview, skeleton pulse loading state (1.5 s period), regeneration within
//! 300 ms of option change.

use sankasi_print::dialog::PrintDialog;
use sankasi_print::fake::{printer, serve, FakeCups, Shared};
use sankasi_print_dialog::layout::{layout, Kind};
use sankasi_print_dialog::view::{
    DialogView, Focus, DEFAULT_PREVIEW_PAGES, PREVIEW_H, PREVIEW_REGEN_BUDGET_MS,
    PREVIEW_W, SKELETON_PULSE_PERIOD_MS,
};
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

// ── Constants ───────────────────────────────────────────────────────────────

#[test]
fn bl2996_preview_viewport_is_320x400() {
    assert_eq!(PREVIEW_W, 120, "print-dialog.md 5: the thumbnail is 120 px wide");
    assert_eq!(PREVIEW_H, 160, "print-dialog.md 5: the thumbnail is 160 px high");
}

#[test]
fn bl2996_skeleton_pulse_period_is_1500ms() {
    assert_eq!(
        SKELETON_PULSE_PERIOD_MS, 1500,
        "BL2996: skeleton pulse period must be 1.5 s"
    );
}

#[test]
fn bl2996_preview_regen_budget_is_300ms() {
    assert_eq!(
        PREVIEW_REGEN_BUDGET_MS, 300,
        "BL2996: preview regeneration must complete within 300 ms"
    );
}

#[test]
fn bl2996_default_preview_has_10_pages() {
    assert_eq!(
        DEFAULT_PREVIEW_PAGES, 10,
        "BL2996: default preview document must have 10 pages"
    );
}

// ── Initial state ───────────────────────────────────────────────────────────

#[test]
fn bl2996_new_dialog_starts_on_page_1_of_10() {
    let v = normal_view();
    assert_eq!(v.preview_page, 0, "BL2996: initial page must be 0 (displayed as page 1)");
    assert_eq!(v.preview_total_pages, 10, "BL2996: total pages must be 10");
    assert_eq!(
        v.preview_indicator(),
        "Page 1 of 10",
        "BL2996: indicator must read 'Page 1 of 10'"
    );
}

// ── Page navigation ─────────────────────────────────────────────────────────

#[test]
fn bl2996_arrow_navigates_to_page_5_and_indicator_updates() {
    let mut v = normal_view();
    for _ in 0..4 {
        assert!(v.preview_next_page(), "BL2996: next page must succeed");
    }
    assert_eq!(
        v.preview_page, 4,
        "BL2996: must be on page index 4 after 4 next-page calls"
    );
    assert_eq!(
        v.preview_indicator(),
        "Page 5 of 10",
        "BL2996: indicator must read 'Page 5 of 10'"
    );
}

#[test]
fn bl2996_prev_page_stops_at_first_page() {
    let mut v = normal_view();
    assert!(!v.preview_prev_page(), "BL2996: prev on first page must return false");
    assert_eq!(v.preview_page, 0, "BL2996: page must remain 0");
}

#[test]
fn bl2996_next_page_stops_at_last_page() {
    let mut v = normal_view();
    for _ in 0..9 {
        v.preview_next_page();
    }
    assert_eq!(v.preview_page, 9, "BL2996: must be on last page (index 9)");
    assert!(!v.preview_next_page(), "BL2996: next on last page must return false");
    assert_eq!(v.preview_indicator(), "Page 10 of 10");
}

#[test]
fn bl2996_keyboard_arrow_navigates_preview_when_focused() {
    let mut v = normal_view();
    v.focus = Some(Focus::PreviewNext);
    // Down arrow → next page.
    v.arrow(true);
    assert_eq!(
        v.preview_page, 1,
        "BL2996: down arrow on PreviewNext must advance to page 2"
    );
    // Up arrow → previous page.
    v.arrow(false);
    assert_eq!(
        v.preview_page, 0,
        "BL2996: up arrow on PreviewNext must go back to page 1"
    );
}

// ── Loading state ───────────────────────────────────────────────────────────

#[test]
fn bl2996_invalidate_preview_sets_loading_state() {
    let mut v = normal_view();
    assert!(!v.preview_loading, "BL2996: must not be loading initially");
    v.invalidate_preview();
    assert!(v.preview_loading, "BL2996: invalidate must set loading state");
    assert!(
        v.preview_loading_since.is_some(),
        "BL2996: loading timestamp must be set"
    );
}

#[test]
fn bl2996_finish_preview_loading_clears_state() {
    let mut v = normal_view();
    v.invalidate_preview();
    v.finish_preview_loading();
    assert!(!v.preview_loading, "BL2996: finish must clear loading state");
    assert!(
        v.preview_loading_since.is_none(),
        "BL2996: finish must clear timestamp"
    );
}

// ── Paper proportions ───────────────────────────────────────────────────────

#[test]
fn bl2996_preview_page_rect_maintains_paper_proportions() {
    let mut v = normal_view();
    v.paper = "A4".into();
    v.orientation = sankasi_print::ppd::PORTRAIT;
    let (_, _, pw, ph) = v.preview_page_rect();
    let aspect = pw as f64 / ph as f64;
    assert!(
        (aspect - 210.0 / 297.0).abs() < 0.02,
        "BL2996: A4 portrait page rect aspect must be ~0.707, got {:.3}",
        aspect
    );
    assert!(pw <= PREVIEW_W, "BL2996: page width must fit in viewport");
    assert!(ph <= PREVIEW_H, "BL2996: page height must fit in viewport");
}

#[test]
fn bl2996_landscape_swaps_paper_dimensions() {
    let mut v = normal_view();
    v.paper = "A4".into();
    v.orientation = sankasi_print::ppd::LANDSCAPE;
    let (_, _, pw, ph) = v.preview_page_rect();
    let aspect = pw as f64 / ph as f64;
    assert!(
        (aspect - 297.0 / 210.0).abs() < 0.02,
        "BL2996: A4 landscape page rect aspect must be ~1.414, got {:.3}",
        aspect
    );
}

// ── Layout integration ──────────────────────────────────────────────────────

#[test]
fn bl2996_preview_pane_layout_has_navigation_buttons() {
    let v = normal_view();
    let f = layout(&v);
    let has_prev = f.items.iter().any(|i| i.focus == Some(Focus::PreviewPrev));
    let has_next = f.items.iter().any(|i| i.focus == Some(Focus::PreviewNext));
    assert!(has_prev, "BL2996: layout must include PreviewPrev button");
    assert!(has_next, "BL2996: layout must include PreviewNext button");
}

#[test]
fn bl2996_preview_indicator_present_in_layout() {
    let v = normal_view();
    let f = layout(&v);
    let indicator = f
        .items
        .iter()
        .find(|i| i.label.contains("Page") && i.label.contains("of"));
    assert!(
        indicator.is_some(),
        "BL2996: layout must include 'Page X of Y' indicator text"
    );
    assert_eq!(indicator.unwrap().label, "Page 1 of 10");
}

#[test]
fn bl2996_preview_viewport_dimensions_in_layout() {
    let v = normal_view();
    let f = layout(&v);
    let preview = f
        .items
        .iter()
        .find(|i| matches!(i.kind, Kind::Preview))
        .expect("BL2996: preview pane must exist in layout");
    assert_eq!(
        preview.rect.2, PREVIEW_W,
        "BL2996: preview pane width in layout must be {} px, got {}",
        PREVIEW_W, preview.rect.2
    );
    assert_eq!(
        preview.rect.3, PREVIEW_H,
        "BL2996: preview pane height in layout must be {} px, got {}",
        PREVIEW_H, preview.rect.3
    );
}

#[test]
fn bl2996_prev_button_disabled_on_first_page() {
    let v = normal_view();
    let f = layout(&v);
    let prev = f
        .items
        .iter()
        .find(|i| i.focus == Some(Focus::PreviewPrev))
        .expect("BL2996: PreviewPrev button must exist");
    assert!(
        !prev.enabled,
        "BL2996: prev button must be disabled on first page"
    );
}

#[test]
fn bl2996_next_button_enabled_on_first_page() {
    let v = normal_view();
    let f = layout(&v);
    let next = f
        .items
        .iter()
        .find(|i| i.focus == Some(Focus::PreviewNext))
        .expect("BL2996: PreviewNext button must exist");
    assert!(
        next.enabled,
        "BL2996: next button must be enabled when more pages exist"
    );
}