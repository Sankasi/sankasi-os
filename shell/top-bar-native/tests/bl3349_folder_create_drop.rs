//! BL3349: App folder creation via drag-and-drop: dropping one app icon onto another creates a
//! folder containing both; folder animates scale 0.96→1.0 over slow token (360 ms) per
//! look-and-feel.md §9; default name is "Folder" made editable immediately via inline text
//! field with focus_ring 2 px per look-and-feel.md §4.

/// BL3349: FOLDER_ZOOM_MS is 360 ms (slow motion token per look-and-feel.md §9).
#[test]
fn bl3349_folder_zoom_ms_is_360() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("pub const FOLDER_ZOOM_MS: f32 = 360.0"),
        "BL3349: FOLDER_ZOOM_MS must be 360.0 (slow token)"
    );
}

/// BL3349: folder_zoom starts at scale 0.96 (not 0.82).
#[test]
fn bl3349_folder_zoom_starts_at_096() {
    let src = include_str!("../src/launcher_grid.rs");
    let fn_start = src.find("pub fn folder_zoom").expect("folder_zoom must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("0.96 + 0.04 * e"),
        "BL3349: folder_zoom must start at scale 0.96 and grow by 0.04"
    );
}

/// BL3349: folder_zoom uses ease-out curve (cubic).
#[test]
fn bl3349_folder_zoom_uses_ease_out() {
    let src = include_str!("../src/launcher_grid.rs");
    let fn_start = src.find("pub fn folder_zoom").expect("folder_zoom must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("(1.0 - t).powi(3)"),
        "BL3349: folder_zoom must use cubic ease-out"
    );
}

/// BL3349: folder_zoom returns opacity alongside scale.
#[test]
fn bl3349_folder_zoom_returns_opacity() {
    let src = include_str!("../src/launcher_grid.rs");
    let fn_start = src.find("pub fn folder_zoom").expect("folder_zoom must exist");
    let fn_end = src[fn_start..].find("\n}").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("(0.96 + 0.04 * e, e)"),
        "BL3349: folder_zoom must return (scale, opacity) tuple"
    );
}

/// BL3349: inline rename field uses 2 px focus_ring stroke in draw.rs.
#[test]
fn bl3349_rename_field_uses_2px_focus_ring() {
    let src = include_str!("../src/draw.rs");
    // The rename field stroke must use 2.0 width and ctx.sel.focus_ring colour
    assert!(
        src.contains("7.0, 2.0, ctx.sel.focus_ring, scale)"),
        "BL3349: rename field must use 2 px focus_ring stroke"
    );
}

/// BL3349: FolderView has rename field for inline editing.
#[test]
fn bl3349_folder_view_has_rename_field() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("pub rename: Option<String>"),
        "BL3349: FolderView must have rename: Option<String> field"
    );
}

/// BL3349: drop_on creates folder with default name "Folder".
#[test]
fn bl3349_drop_on_creates_folder_with_default_name() {
    let src = include_str!("../src/launcher_layout.rs");
    assert!(
        src.contains("unique_name(layout, \"Folder\")"),
        "BL3349: drop_on must create folder with default name 'Folder'"
    );
}

/// BL3349: drop_on returns NewFolder variant when two apps are dropped together.
#[test]
fn bl3349_drop_on_returns_new_folder_variant() {
    let src = include_str!("../src/launcher_layout.rs");
    assert!(
        src.contains("Dropped::NewFolder(layout.folders.len() - 1)"),
        "BL3349: drop_on must return Dropped::NewFolder when creating a folder"
    );
}

/// BL3349: launcher_grid documents BL3349 in FOLDER_ZOOM_MS comment.
#[test]
fn bl3349_folder_zoom_ms_documented() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("BL3349") && src.contains("360 ms"),
        "BL3349: FOLDER_ZOOM_MS must be documented with BL3349 and slow token reference"
    );
}

/// BL3349: draw.rs documents BL3349 in rename field focus_ring comment.
#[test]
fn bl3349_rename_focus_ring_documented() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3349") && src.contains("focus_ring"),
        "BL3349: rename field drawing must be documented with BL3349 reference"
    );
}