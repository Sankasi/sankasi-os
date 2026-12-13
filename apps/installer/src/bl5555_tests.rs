//! BL5555 (astra29/installer-cards): installer step content renders in frosted
//! cards with 12 px radius and 1 px rim per card-glass.md §3.2. Progress bar
//! uses thick white fill. Navigation buttons bar remains flat surface.
use super::*;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::theme::Theme;

/// BL5555: installer_card produces pixels distinct from bare background,
/// proving frosted card treatment is rendered on the shipped draw path.
#[test]
fn bl5555_installer_card_renders_frosted_treatment() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(600, 400);
    let bg = [10u8, 10, 10];
    buf.fill_rect(0, 0, 600, 400, bg);
    let (_cx, _cy, _cw, _ch) = look::installer_card(&mut buf, &theme, 40, 40, 520, 320);
    let w = buf.size().0 as usize;
    let bg_u32 = rgb_to_u32(bg);
    // Sample interior pixels of the card — they must differ from background
    let mut distinct = 0u32;
    for y in 60usize..340usize {
        for x in 60usize..540usize {
            let p = buf.pixels()[y * w + x];
            if p != bg_u32 {
                distinct += 1;
            }
        }
    }
    assert!(distinct > 1000,
        "BL5555: installer_card must render >1000 pixels distinct from background (got {})", distinct);
}

/// BL5555: installer_card source uses explicit 12 px radius (not global token).
#[test]
fn bl5555_installer_card_uses_12px_radius() {
    let src = include_str!("look.rs");
    let fn_start = src.find("pub fn installer_card(").expect("installer_card must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "installer_card function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("let r: u32 = 12"),
        "BL5555: installer_card must use explicit 12 px radius");
    assert!(fn_body.contains("rim_colour") && fn_body.contains("0.10"),
        "BL5555: installer_card must apply 1 px rim at text_primary × 0.10 α");
}

/// BL5555: progress bar uses white fill (not accent colour) per liquid-glass spec.
#[test]
fn bl5555_progress_bar_uses_white_fill() {
    let src = include_str!("look.rs");
    let fn_start = src.find("pub fn glass_progress_bar(").expect("glass_progress_bar must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "glass_progress_bar function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("[255, 255, 255]") && fn_body.contains("0.85"),
        "BL5555: progress bar fill must be white at 0.85 alpha");
}

/// BL5555: all step rendering paths use installer_card (not glass_card/draw_card).
#[test]
fn bl5555_step_rendering_uses_installer_card() {
    let main_src = include_str!("main.rs");
    let screens_src = include_str!("screens.rs");
    // Count installer_card calls in step rendering
    let main_calls = main_src.matches("look::installer_card(").count();
    let screens_calls = screens_src.matches("look::installer_card(").count();
    assert!(main_calls >= 4,
        "BL5555: main.rs must have ≥4 installer_card calls for step rendering (got {})", main_calls);
    assert!(screens_calls >= 2,
        "BL5555: screens.rs must have ≥2 installer_card calls (got {})", screens_calls);
}
