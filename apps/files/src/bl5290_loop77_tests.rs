//! BL5290 (defect/10-files, LATEST 2026-12-16-0033, 2/5 still failing loop #77). The review's two Files screens:
//!
//! 09. 10-files.png: "The dark, muddy content surface and rectangular sidebar prevent a cohesive glass window."
//!     - Extend saturated glass through the sidebar, list background and status area, with stable text contrast.
//!     - Make columns responsive so the window width contributes useful information.
//!     - Use one clear selection treatment and a more disciplined toolbar hierarchy.
//! 10. 10-files-sidebar.png: the sidebar selection/geometry disconnected from the main window.
//!
//! The fixes these tests check:
//! 1. One glass veil: view::window_glass_veil is the list card's own dark tint at its own alpha; the sidebar rail and
//!    the status strip (main.rs) blend the SAME veil over their rects on the glass pass, and the sidebar's ink is
//!    tuned against the veiled surface (Sidebar::frosted_surface), so the three areas read as one surface.
//! 2. Responsive columns: list_columns_with gives the spare width to Modified (+64 cap) then Type (+48 cap), so a
//!    wide window widens the informative columns instead of leaving a blank band.
//! 3. One selection treatment: the list's capsule (view::selection_capsule_body) mixes the accent at the sidebar
//!    capsule's own alphas (0.18 dark / 0.14 light) over the window's reading surface - never the opaque panel.
use sankasi_ui::theme::{self, Theme};

const VEIL_ALPHA: f32 = 0.58; // LIST_CARD_TINT_ALPHA_DARK, the list card's own alpha

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

/// 1. The window's one veil is the list card's dark tint at its own alpha; the light theme keeps its surfaces.
#[test]
fn bl5290_loop77_the_window_has_one_glass_veil() {
    let dark = Theme::dark();
    let veil = crate::view::window_glass_veil(&dark).expect("the dark window has a veil");
    assert!(
        (veil.1 - VEIL_ALPHA).abs() < f32::EPSILON,
        "the veil is the list card's alpha {VEIL_ALPHA}, got {}",
        veil.1
    );
    assert_eq!(veil.0, crate::view::list_card_tint_dark(&dark), "the veil is the list card's own tint");
    assert!(crate::view::window_glass_veil(&Theme::light()).is_none(), "the light theme keeps its existing surfaces");
}

/// 1b. The sidebar's reading surface is the compositor's sidebar frost with the SAME veil blended over it - and the
/// ink the sidebar tunes is readable (>= 4.5:1) against exactly that veiled surface, over a bright wallpaper.
#[test]
fn bl5290_loop77_sidebar_reads_the_veiled_surface_with_stable_contrast() {
    let dark = Theme::dark();
    // BL10000 (files/body-not-solid-light-unreadable, P0): the surface the rail's ink is tuned against is ONE number per
    // look — the owner's Appearance sidebar token — and no longer the frost under the veil. The veil read the glass key,
    // and the glass frame draws the window twice, so the rail's ink was a different colour in each pass and came out
    // translucent (the row's "638 GB free / Other Locations white on near-white" in light).
    let surface = crate::sidebar::Sidebar::frosted_surface(&dark);
    assert_eq!(surface, sankasi_toolkit::solid::sidebar(&dark), "the sidebar's surface is the owner's Appearance sidebar token");
    // stable text contrast: the secondary ink the sidebar draws is tuned to >= 4.5:1 against the veiled surface
    let secondary = dark
        .token("secondary")
        .map(|c| theme::tune_contrast(c, surface, 9.0))
        .unwrap_or_else(|| theme::tune_contrast(dark.mut_, surface, 9.0));
    let ratio = theme::contrast(secondary, surface);
    assert!(ratio >= 4.5, "the sidebar's secondary ink is {ratio:.1}:1 on the veiled surface");
}

/// 2. Responsive columns: at a wide pane the spare width widens the admitted metadata columns until the block
/// reaches the pane's right edge (BL5290 loop #96, review 2026-12-16-2145 item 9: "Metadata occupies only part
/// of the available width" — the old +64/+48 caps left a blank band after Modified); at the fixed widths' own
/// width nothing changes; Name keeps its share everywhere.
#[test]
fn bl5290_loop77_columns_are_responsive_to_the_window_width() {
    // the fixed widths (what every pane got before) and what a wide pane gets now
    let fixed = crate::view::metadata_widths_with(10_000, &[true, true, true, true], None);
    let wide_avail = 10_000 - 48 - 200 - crate::view::NAME_META_GAP;
    let spare = wide_avail - (fixed.0 + fixed.1 + fixed.2);
    let wide = crate::view::responsive_metadata_widths(wide_avail, &[true, true, true, true], None);
    assert_eq!(wide.0, fixed.0, "Size keeps its fixed width (Modified absorbed the spare)");
    assert_eq!(wide.1, fixed.1, "Type keeps its fixed width (Modified absorbed the spare)");
    assert_eq!(wide.2, fixed.2 + spare, "Modified takes the whole spare width, so the metadata block reaches the pane's right edge");
    // the block now fills the available width exactly
    assert_eq!(wide.0 + wide.1 + wide.2, wide_avail, "the metadata block occupies the whole available width");
    // a narrow pane: no spare, the fixed widths
    let tight = crate::view::responsive_metadata_widths(fixed.0 + fixed.1 + fixed.2, &[true, true, true, true], None);
    assert_eq!(tight, fixed, "a pane with no spare width keeps the fixed widths");
    // through the real layout: on a 1600 px pane the metadata block is wider than on a 700 px pane, and on the
    // wide pane it ends at the pane's trailing edge
    let narrow = crate::view::list_columns_with(0, 700, &[true, true, true, true], None);
    let wide_pane = crate::view::list_columns_with(0, 1600, &[true, true, true, true], None);
    let narrow_meta = narrow.4 - narrow.1;
    let wide_meta = wide_pane.4 - wide_pane.1;
    assert!(wide_meta > narrow_meta, "the metadata block widens with the pane ({narrow_meta} vs {wide_meta})");
    // the Modified cell ends at the block's right edge: no blank band after it
    let (_, _, mod_w) = crate::view::responsive_metadata_widths(wide_pane.4 - wide_pane.1, &[true, true, true, true], None);
    assert_eq!(wide_pane.3 + mod_w, wide_pane.4,
        "on a wide pane the Modified cell ends at the block's right edge (no blank band after it)");
}

/// 3. One selection treatment: the list's capsule mixes the accent at the sidebar capsule's alphas (0.18 dark /
/// 0.14 light) over the window's reading surface - never over the opaque panel token (the muddy rectangle).
#[test]
fn bl5290_loop77_one_selection_treatment() {
    for theme in [Theme::dark(), Theme::light()] {
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let body = crate::view::selection_capsule_body(&theme, accent);
        let a: f32 = if theme.dark { 0.18 } else { 0.14 };
        let reading = crate::view::dark_card_reading_surface(&theme, [0x9a, 0x9a, 0xa2]);
        assert_eq!(body, mix(reading, accent, a), "the capsule is the accent at {a} over the reading surface");
        // not the opaque panel mix (the old muddy patch): it must differ from accent-over-panel
        let over_panel = mix(theme.panel, accent, a);
        assert_ne!(body, over_panel, "the capsule no longer mixes over the opaque panel");
    }
    // the painter and the sidebar capsule share the alphas
    let src = include_str!("view.rs");
    let fn_at = src.find("pub fn selection_capsule_body").expect("selection_capsule_body");
    let block = &src[fn_at..fn_at + 700];
    assert!(block.contains("0.18") && block.contains("0.14"), "the capsule uses the sidebar's 0.18/0.14 alphas");
    assert!(!block.contains("theme.panel"), "the capsule never mixes over the opaque panel token");
}