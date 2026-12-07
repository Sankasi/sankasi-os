//! BL4094 (icons/colourful-everywhere, P2): file-type GLYPH renderer using §4 extension→hue map.
//! Source assertions verify the shipped rendering path in apps/files/src/icon.rs.

/// BL4094: the icon module exists and uses the shared BL4084 icon_glyph primitive.
#[test]
fn bl4094_icon_module_uses_shared_primitive() {
 let src = include_str!("../src/icon.rs");
 assert!(
 src.contains("use sankasi_toolkit::icon_tile::icon_glyph"),
 "BL4094: must import icon_glyph from the shared BL4084 primitive"
 );
 assert!(
 src.contains("icon_glyph(buf, theme, icons,"),
 "BL4094: draw_file_icon must call the shared icon_glyph primitive"
 );
}

/// BL3770 / BL4094: known extensions map to correct hue and existing icon theme glyphs.
#[test]
fn bl4094_known_extensions_map_to_correct_hue() {
 let src = include_str!("../src/icon.rs");
 // Documents → emerald / file-text, file-pdf
 assert!(src.contains(r#"hue: "emerald", glyph: "file-text""#));
 assert!(src.contains(r#"hue: "emerald", glyph: "file-pdf""#));
 // Pictures → rose / file-image
 assert!(src.contains(r#"hue: "rose", glyph: "file-image""#));
 // Music → tangerine / file-audio
 assert!(src.contains(r#"hue: "tangerine", glyph: "file-audio""#));
 // Videos → rose / file-video
 assert!(src.contains(r#"hue: "rose", glyph: "file-video""#));
 // Archives → blue / file-zip
 assert!(src.contains(r#"hue: "blue", glyph: "file-zip""#));
 // Code → cyan / file-code
 assert!(src.contains(r#"hue: "cyan", glyph: "file-code""#));
}

/// BL3770 / BL4094: unknown extensions fall back to generic-folder blue.
#[test]
fn bl4094_unknown_extension_falls_back_to_blue_folder() {
 let src = include_str!("../src/icon.rs");
 assert!(
 src.contains("const FALLBACK: FileType = FileType { hue: \"blue\", glyph: \"folder\" }"),
 "BL3770: fallback must be generic-folder blue with folder glyph"
 );
}

/// BL3770 / BL4094: no hard-coded colour literals — all colours come through theme.icon_hue().
#[test]
fn bl4094_no_hardcoded_colours() {
 let src = include_str!("../src/icon.rs");
 // BL3770: exclude comment lines AND the unit-test function in icon.rs that
 // contains the literal string "[0x" in its own assertion (false positive).
 let mut in_test_fn = false;
 let code_lines: Vec<&str> = src.lines()
 .filter(|l| {
 let trimmed = l.trim_start();
 if trimmed.starts_with("//") || trimmed.starts_with("//!") { return false; }
 if trimmed.starts_with("fn bl4094_no_hardcoded_colours") { in_test_fn = true; }
 if in_test_fn { return false; }
 true
 })
 .collect();
 let code = code_lines.join("\n");
 assert!(
 !code.contains("[0x") && !code.contains("[0X"),
 "BL4094: no hard-coded hex colour arrays in code"
 );
}

/// BL4094: the icon module is wired into columns.rs list view.
/// BL4648: the shipped call is now `draw_entry_icon` (BL4425), which resolves the
/// entry's type from name + is_dir and delegates to the same icon_glyph path as
/// `draw_file_icon`; the wiring assertion follows the shipped function.
#[test]
fn bl4094_wired_into_columns_view() {
 let src = include_str!("../src/columns.rs");
 assert!(
 src.contains("crate::icon::draw_entry_icon"),
 "BL4094: columns.rs must call crate::icon::draw_entry_icon (BL4425 wiring of the BL4094 file-type glyph)"
 );
}

/// BL4094: the icon module is wired into view.rs list and grid views.
#[test]
fn bl4094_wired_into_list_and_grid_views() {
 let src = include_str!("../src/view.rs");
 assert!(
 src.contains("crate::icon::draw_entry_icon"),
 "BL4094: view.rs must call crate::icon::draw_entry_icon"
 );
}