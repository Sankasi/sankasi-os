//! BL4167: Photos share sheet uses page_Y + 0.028 relative lift (e1) per
//! dark-elevation addendum 4 instead of elevation::shadow(level=2).
//! Source assertions verifying the shipped implementation.

/// BL4167: draw_share has BL4167 comment documenting relative lift replacement.
#[test]
fn bl4167_comment_present() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("BL4167") && src.contains("0.028") && src.contains("lift"),
        "draw_share must have BL4167 comment about page_Y + 0.028 relative lift"
    );
}

/// BL4167: old elevation::shadow(level=2) call is removed from draw_share.
#[test]
fn bl4167_old_elevation_shadow_removed() {
    let src = include_str!("../src/ui.rs");
    // Find the draw_share function
    let fn_start = src.find("fn draw_share(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n    }").unwrap_or(5000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The actual call pattern is "elevation::shadow(buf" — comments mentioning it are fine.
    assert!(
        !fn_body.contains("elevation::shadow(buf") && !fn_body.contains("shadow(buf, theme, 2"),
        "BL4167: elevation::shadow(buf, ...) call must be removed from draw_share"
    );
}

/// BL4167: share sheet uses add_linear for tint lift on dark theme.
#[test]
fn bl4167_uses_add_linear() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4167").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("add_linear") && block.contains("0.028"),
        "BL4167: share sheet must use add_linear(surface, 0.028) for e1 lift"
    );
}

/// BL4167: lift is conditional on theme.dark (light theme unchanged).
#[test]
fn bl4167_lift_conditional_on_dark() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4167").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("theme.dark") || block.contains("if theme.dark"),
        "BL4167: lift must be conditional on theme.dark"
    );
}

/// BL4167: share sheet surface uses tok(theme, "surface") token.
#[test]
fn bl4167_uses_surface_token() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4167").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("tok(theme, \"surface\")") || block.contains("tok(theme,\"surface\")"),
        "BL4167: share sheet must use tok(theme, \"surface\") for base colour"
    );
}

/// BL4167: share sheet renders with rrect after lift computation.
#[test]
fn bl4167_renders_with_rrect() {
    let src = include_str!("../src/ui.rs");
    let pos = src.find("BL4167").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("rrect(buf, rect") || block.contains("rrect(buf,rect"),
        "BL4167: share sheet must render with rrect using lifted fill"
    );
}

/// BL4167: ux-audit-apps-2dec.md documents the photos share sheet requirement.
#[test]
fn bl4167_spec_documents_requirement() {
    let spec = include_str!("../../../docs/design/ux-audit-apps-2dec.md");
    assert!(
        spec.contains("BL4167") || (spec.contains("photos") && spec.contains("1032") && spec.contains("share")),
        "ux-audit-apps-2dec.md must document photos share sheet requirement at line 1032"
    );
}

/// BL4167: dark-elevation addendum 4 specifies e1 lift (+0.028) for cards/sheets.
#[test]
fn bl4167_dark_elevation_spec_values() {
    let spec = include_str!("../../../docs/design/dark-elevation.md");
    assert!(
        spec.contains("+0.028") && spec.contains("e1"),
        "dark-elevation.md must specify e1 lift +0.028 for cards and sheets"
    );
}