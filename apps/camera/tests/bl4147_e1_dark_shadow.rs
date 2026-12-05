//! BL4147: Camera thumbnail e1 dark-shadow — contact (1/2/0.18) + ambient (4/12/0.16)
//! per dark-elevation addendum 2. Source assertions verifying the shipped
//! implementation replaces the old [0,0,0] 0.2 single-layer shadow.

/// BL4147: draw_thumb has BL4147 comment documenting e1 dark-shadow replacement.
#[test]
fn bl4147_comment_present() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("BL4147") && src.contains("e1") && src.contains("dark-shadow"),
        "draw_thumb must have BL4147 comment about e1 dark-shadow"
    );
}

/// BL4147: shadow uses theme token via tok(theme, "shadow"), not hardcoded [0,0,0].
#[test]
fn bl4147_uses_shadow_token() {
    let src = include_str!("../src/ui.rs");
    // Find the BL4147 block
    let pos = src.find("BL4147").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("tok(theme, \"shadow\")") || block.contains("tok(theme,\"shadow\")"),
        "BL4147: shadow must use tok(theme, \"shadow\"), not hardcoded [0,0,0]"
    );
}

/// BL4147: old [0,0,0] 0.2 single-layer shadow is removed from draw_thumb.
#[test]
fn bl4147_old_hardcoded_shadow_removed() {
    let src = include_str!("../src/ui.rs");
    // Find the draw_thumb function
    let fn_start = src.find("fn draw_thumb(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n    }").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The old pattern was: rrect_a(buf, ..., [0, 0, 0], 0.2)
    // After BL4147, no [0,0,0] shadow should remain in draw_thumb
    assert!(
        !fn_body.contains("[0, 0, 0], 0.2") && !fn_body.contains("[0,0,0], 0.2"),
        "BL4147: old [0,0,0] 0.2 shadow must be removed from draw_thumb"
    );
}

/// BL4147: contact layer uses α 0.18 per dark-elevation addendum 2.
#[test]
fn bl4147_contact_alpha_is_0_18() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4147").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("0.18"),
        "BL4147: contact shadow layer must use α 0.18"
    );
}

/// BL4147: ambient layer uses y+4 offset per dark-elevation addendum 2.
#[test]
fn bl4147_ambient_y_offset_is_4() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4147").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(800)];
    // Ambient layer has y+4 offset (r.1 + 4)
    assert!(
        block.contains("+ 4") || block.contains("y+4"),
        "BL4147: ambient shadow layer must have y+4 offset"
    );
}

/// BL4147: two-layer shadow (contact + ambient) is rendered.
#[test]
fn bl4147_two_layers_of_shadow() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4147").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(800)];
    // Should have both "Contact" and "Ambient" comments or two rrect_a calls with shadow
    let rrect_count = block.matches("rrect_a").count();
    assert!(
        rrect_count >= 2 || (block.contains("Contact") && block.contains("Ambient")),
        "BL4147: must render two shadow layers (contact + ambient)"
    );
}

/// BL4147: ux-audit-apps-2dec.md documents the camera shadow requirement.
#[test]
fn bl4147_spec_documents_requirement() {
    let spec = include_str!("../../../docs/design/ux-audit-apps-2dec.md");
    assert!(
        spec.contains("BL4147") || (spec.contains("camera") && spec.contains("628") && spec.contains("shadow")),
        "ux-audit-apps-2dec.md must document camera shadow requirement at line 628"
    );
}

/// BL4147: dark-elevation addendum 2 specifies e1 contact 1/2/0.18 and ambient 4/12/0.16.
#[test]
fn bl4147_dark_elevation_spec_values() {
    let spec = include_str!("../../../docs/design/dark-elevation.md");
    assert!(
        spec.contains("1 / 2 / 0.18") && spec.contains("4 / 12 / 0.16"),
        "dark-elevation.md must specify e1 contact 1/2/0.18 and ambient 4/12/0.16"
    );
}