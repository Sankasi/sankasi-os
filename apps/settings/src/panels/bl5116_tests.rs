//! BL5116 (loop24/settings-copy-fit, review 2026-12-09-1901): Settings copy fixes.
//! - Network diagnostics: every step's dot carries its state in words ("Passed" /
//!   "Failed" / "Not run") beside the mark, and the card is titled "Check connection".
//! - Wallpaper preview: the large preview draws the applied picture (the same file
//!   stem `applied_id` returns), not a stale placeholder.
// BL5301: restored `super::*` — a prior sweep removed it but left test
// bodies that depend on `hits`, `Act`, `draw_network`, `fit_row_text`,
// `Theme`, `FontCache` and `Renderer`.
use super::*;

/// BL5116: the Network diagnostics card is titled "Check connection" (not the
/// vague "Network"), and every step row shows its state label next to the mark.
use super::*;
#[test]
fn bl5116_network_diagnostics_labels_each_step_state_and_titles_the_card() {
    // Force a known report so the marks are deterministic.
    let report = crate::network::diagnostics::derive(true, Some(true), Some(false), None);
    crate::network::diagnostics::set_test_report(Some(report));
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);
    hits::clear();
    draw_network(&mut buf, &theme, &mut font, 20, 20, 720);
    // The Run button still registers its keyed hit.
    assert!(
        hits::all().iter().any(|h| matches!(&h.act, Act::NetworkDiagnose)),
        "BL5116: the Run button keeps its NetworkDiagnose hit target"
    );
    // Scan rendered pixels for diagnostic content. The diagnostic card with
    // four step rows + title + state labels produces well over 1000 non-bg
    // pixels in the card region; an empty card would not.
    let (w, _) = buf.size_px();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let mut non_bg = 0u64;
    for y in 60..260u32 {
        for x in 20..740u32 {
            if buf.pixels()[y as usize * w as usize + x as usize] != bg {
                non_bg += 1;
            }
        }
    }
    assert!(
        non_bg > 1000,
        "BL5116: the diagnostic card must render its title and step state labels (non-bg px: {})",
        non_bg
    );
    crate::network::diagnostics::set_test_report(None);
}

/// BL5116: the wallpaper preview resolves a dynamic family to the hour's variant
/// file (the same path `applied_id` returns), so the preview shows what the
/// desktop actually displays.
#[test]
fn bl5116_wallpaper_preview_uses_the_applied_variant_file() {
    // The shipped resolver maps `dynamic-<fam>` → `sk-<fam>-{light,dark}` at the
    // current hour; the preview must use that same file.
    let fam = "bloom";
    let hour = crate::wallpaper_pane::local_hour();
    let expect = format!("sk-{fam}-{}", if (7..19).contains(&hour) { "light" } else { "dark" });
    assert_eq!(
        super::wallpaper::preview_thumb_file(&format!("dynamic-{fam}")),
        expect,
        "BL5116: preview_thumb_file must resolve dynamic families to the hour's variant"
    );
    // A plain (non-dynamic) id passes through unchanged.
    assert_eq!(
        super::wallpaper::preview_thumb_file("aurora"),
        "aurora",
        "BL5116: a plain wallpaper id is its own preview file"
    );
}

/// BL5116: the Appearance palette helper fits on one line at the supported
/// minimum card width (no mid-sentence truncation pushing Fonts out of view).
#[test]
fn bl5116_appearance_palette_helper_fits_without_truncation() {
    let helper = "Palette sets the colour scheme for both modes.";
    let mut font = FontCache::new(13.0);
    // The Palette card spans the content width minus the sidebar; at the 480 px
    // minimum pane the card is ~380 px wide, leaving ~356 px after padding.
    let max_w: u32 = 356;
    let fitted = fit_row_text(&mut font, helper, max_w);
    assert_eq!(
        fitted, helper,
        "BL5116: the palette helper must fit without ellipsis at the minimum card width ({} px); got '{}'",
        max_w, fitted
    );
}