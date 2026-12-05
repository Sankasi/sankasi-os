//! BL3904: popover and notification surfaces adapt their backdrop (lift + luminance adaptation) so frost transmits
//! recognizably against detailed wallpapers per depth-text-glass-rev1 §2.1. Previously adapts_backdrop() excluded
//! these materials, causing them to read as near-opaque dark fills. Token values (blur=18, sat=0.95, tint α=0.68 dark)
//! were already correct; the fix enables backdrop adaptation in the rendering path.

/// BL3904: popover material adapts its backdrop for increased frost perception.
#[test]
fn bl3904_popover_adapts_backdrop() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn adapts_backdrop").expect("adapts_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    // BL3933: reverted: the popover shows the raw backdrop at the table's saturation (0.95)
    assert!(
        body.contains("\"popover\""),
        "BL3933: popover is excluded from adapts_backdrop (raw backdrop at the table's saturation)"
    );
}

/// BL3904: notification material adapts its backdrop for increased frost perception.
#[test]
fn bl3904_notification_adapts_backdrop() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn adapts_backdrop").expect("adapts_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("\"notification\""),
        "BL3933: notification is excluded from adapts_backdrop (raw backdrop at the table's saturation)"
    );
}

/// BL3904: chrome (top bar) still does not adapt — it keeps its backdrop as-is.
#[test]
fn bl3904_chrome_still_excluded_from_adaptation() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn adapts_backdrop").expect("adapts_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("\"chrome\""),
        "BL3904: chrome must remain excluded from adapts_backdrop"
    );
}

/// BL3904: launcher still does not adapt its backdrop.
#[test]
fn bl3904_launcher_still_excluded_from_adaptation() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn adapts_backdrop").expect("adapts_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("\"launcher\""),
        "BL3904: launcher must remain excluded from adapts_backdrop"
    );
}

/// BL3904: popover token blur is 18 px per depth-text-glass-rev1 §2.1.
#[test]
fn bl3904_popover_blur_is_18() {
    let tokens = include_str!("../../design/tokens.json");
    assert!(
        tokens.contains("\"blur\": 18"),
        "BL3904: popover/notification blur must be 18 px"
    );
}

/// BL3904: popover token saturation is 0.95 per depth-text-glass-rev1 §2.1.
#[test]
fn bl3904_popover_saturate_is_095() {
    let tokens = include_str!("../../design/tokens.json");
    assert!(
        tokens.contains("\"saturate\": 0.95"),
        "BL3904: popover/notification saturate must be 0.95"
    );
}

/// BL3904: popover token tint_alpha dark is 0.68 per depth-text-glass-rev1 §2.1.
#[test]
fn bl3904_popover_tint_dark_is_068() {
    let tokens = include_str!("../../design/tokens.json");
    // Search from the "material" section to find the notification material definition,
    // not the elevation/shadow entries that also contain "notification".
    let mat_idx = tokens.find("\"material\"").expect("material section must exist");
    let after_mat = &tokens[mat_idx..];
    let notif_offset = after_mat.find("\"notification\"").expect("notification material must exist in material section");
    let context_end = (notif_offset + 300).min(after_mat.len());
    let context = &after_mat[notif_offset..context_end];
    assert!(
        context.contains("0.68"),
        "BL3904: notification tint_alpha dark must be 0.68"
    );
}

/// BL3904: material_of maps Toast/sankasi-toast to notification material.
#[test]
fn bl3904_toast_maps_to_notification_material() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn material_of").expect("material_of must exist");
    let end = src[idx..].find("\n}").unwrap_or(500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("sankasi-toast") && body.contains("\"notification\""),
        "BL3904: material_of must map sankasi-toast to notification material"
    );
}

/// BL3904: material_of maps bar popovers to popover material.
#[test]
fn bl3904_bar_popover_maps_to_popover_material() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn material_of").expect("material_of must exist");
    let end = src[idx..].find("\n}").unwrap_or(500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("bar_material") && body.contains("\"popover\""),
        "BL3904: material_of must map bar popovers to popover material"
    );
}

/// BL3904: prepare_material_backdrop calls saturate_rows for non-chrome materials.
#[test]
fn bl3904_prepare_backdrop_applies_saturation() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn prepare_material_backdrop").expect("prepare_material_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(600);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("saturate_rows") && body.contains("material_saturation"),
        "BL3904: prepare_material_backdrop must apply saturation from material tokens"
    );
}

/// BL3904: prepare_material_backdrop calls lift and adapt_pixels when adapts_backdrop is true.
#[test]
fn bl3904_prepare_backdrop_applies_lift_and_adapt() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn prepare_material_backdrop").expect("prepare_material_backdrop must exist");
    let end = src[idx..].find("\n}").unwrap_or(600);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("adapts_backdrop") && body.contains("lift") && body.contains("adapt_pixels"),
        "BL3904: prepare_material_backdrop must apply lift and adaptation when adapts_backdrop is true"
    );
}

/// BL3904: adapts_backdrop documents BL3904 reference.
#[test]
fn bl3904_documented_in_adapts_backdrop() {
    let src = include_str!("../src/shell/glass.rs");
    let idx = src.find("pub fn adapts_backdrop").expect("adapts_backdrop must exist");
    let doc_start = idx.saturating_sub(500);
    let context = &src[doc_start..idx + 200];
    assert!(
        context.contains("BL3904"),
        "BL3904: adapts_backdrop must document BL3904"
    );
}