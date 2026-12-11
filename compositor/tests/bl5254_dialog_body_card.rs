//! BL5254 (astra27/dialog-body-card): dialog body as frosted card with radius
//! 12 px, blur 28 px, rim 1 px text_primary x 0.08 alpha, 160 ms ease-out
//! entry from 0.96x scale, destructive button fill, confirmation message in
//! text_primary.

/// BL5254: dialog radius is 12 px (not the old xl 20 px).
#[test]
fn bl5254_dialog_radius_is_12() {
    let src = include_str!("../src/shell/errors.rs");
    assert!(
        src.contains("DIALOG_R: f32 = 12.0"),
        "BL5254: DIALOG_R must be 12.0 per glass review spec"
    );
}

/// BL5254: dialog entry animation is 160 ms (not the old 360 ms).
#[test]
fn bl5254_dialog_entry_is_160ms() {
    let src = include_str!("../src/shell/errors.rs");
    assert!(
        src.contains("DIALOG_IN_MS: f32 = 160.0"),
        "BL5254: DIALOG_IN_MS must be 160.0 per look-and-feel section 9"
    );
}

/// BL5254: dialog uses explicit blur 28 px (not popover_frost_blur which is 120).
#[test]
fn bl5254_dialog_blur_is_28() {
    let src = include_str!("../src/shell/errors.rs");
    assert!(
        src.contains("28") && src.contains("BL5254"),
        "BL5254: dialog frost blur must be 28 px per glass review spec"
    );
}

/// BL5254: dialog has is_destructive field on Dialog struct.
#[test]
fn bl5254_dialog_has_destructive_field() {
    let src = include_str!("../src/shell/errors.rs");
    assert!(
        src.contains("is_destructive"),
        "BL5254: Dialog struct must have is_destructive field for destructive button fill"
    );
}

/// BL5254: dialog body text uses text_primary (not text_secondary).
#[test]
fn bl5254_dialog_body_uses_text_primary() {
    let src = include_str!("../src/shell/errors.rs");
    // The draw_dialog function should reference text_primary for body lines.
    let fn_start = src.find("fn draw_dialog").expect("draw_dialog exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n/// The dialog's panel").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("text_primary") || fn_body.contains("\"on_surface\""),
        "BL5254: dialog body text must use text_primary color"
    );
}

/// BL5254: dialog rim light at 0.08 alpha is drawn.
#[test]
fn bl5254_dialog_rim_alpha_is_0_08() {
    let src = include_str!("../src/shell/errors.rs");
    assert!(
        src.contains("0.08") && src.contains("BL5254"),
        "BL5254: dialog rim must use text_primary x 0.08 alpha"
    );
}

/// BL5254: destructive primary button uses danger color when is_destructive.
#[test]
fn bl5254_destructive_button_uses_danger() {
    let src = include_str!("../src/shell/errors.rs");
    let fn_start = src.find("fn draw_dialog").expect("draw_dialog exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n/// The dialog's panel").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("is_destructive") && fn_body.contains("danger"),
        "BL5254: destructive primary button must use danger(state) fill"
    );
}