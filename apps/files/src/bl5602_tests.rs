//! BL5602 (defect/files-dark-legibility): filenames are light on the darker dark-theme card and keep 4.5:1 over the worst wallpapers in
//! both themes; the list columns are centred in a very wide pane.
use crate::view;
use sankasi_ui::theme::{contrast, Theme};

const WALLPAPERS: [[u8; 3]; 6] = [[255, 255, 255], [0, 0, 0], [255, 255, 0], [0, 255, 255], [128, 128, 128], [255, 120, 80]];

#[test]
fn bl5602_filenames_keep_4_5_to_1_over_the_worst_wallpapers_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let ink = view::primary_text(&theme);
        for wp in WALLPAPERS {
            let surface = view::glass_surface_over(&theme, wp);
            let c = contrast(ink, surface);
            assert!(c >= 4.5, "dark={} filename ink {ink:?} over wallpaper {wp:?} (card {surface:?}): {c:.2}:1", theme.dark);
        }
    }
}

#[test]
fn bl5602_dark_theme_filenames_are_light_ink() {
    let theme = Theme::dark();
    let ink = view::primary_text(&theme);
    assert!(ink.iter().all(|c| *c > 200), "dark theme filenames are light, not black: {ink:?}");
    assert!(view::LIST_CARD_TINT_ALPHA_DARK > 0.42);
    // the light theme is unchanged: dark ink
    let light = view::primary_text(&Theme::light());
    assert!(light.iter().all(|c| *c < 120), "light theme keeps dark ink: {light:?}");
}

#[test]
fn bl5602_columns_are_centred_in_very_wide_panes() {
    let (name_x, _, _, _, end) = view::list_columns(0, 3200);
    let (left, right) = (name_x, 3200 - end);
    assert!(left > 300, "the column block is centred in a 3200 px pane: name at {name_x}");
    assert!((left - right).abs() < 80, "left margin {left} and right margin {right} balance");
    // an ordinary pane is untouched
    let (n, _, _, _, e) = view::list_columns(0, 1200);
    assert!(n < 60 && e > 1100);
}
