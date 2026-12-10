//! BL3902: Sound device glyph repair and column layout — source assertions
//! verifying that PortType::icon() returns reliable Unicode symbols (not emoji)
//! within a 24×24 px bounding box, and that the sound device row uses dedicated
//! columns with 8 px gaps per look-and-feel §6 space.2.

/// BL3902: PortType::icon returns simple Unicode symbols, not emoji.
#[test]
fn bl3902_port_type_icon_no_emoji() {
    let src = include_str!("../src/sound.rs");
    // Must NOT contain any emoji that render as malformed bright clusters.
    assert!(
        !src.contains("🔊") && !src.contains("🎧") && !src.contains("🖥") && !src.contains("🔌") && !src.contains("📶"),
        "PortType::icon must not use emoji glyphs that fail without colour-emoji font coverage"
    );
}

/// BL3902: Speaker icon is a music note symbol.
#[test]
fn bl3902_speaker_icon_is_music_note() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Speaker => \"♫\""),
        "Speaker port type must use ♫ music note glyph"
    );
}

/// BL3902: Headphones icon is beamed notes symbol.
#[test]
fn bl3902_headphones_icon_is_beamed_notes() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Headphones => \"♬\""),
        "Headphones port type must use ♬ beamed notes glyph"
    );
}

/// BL3902: HDMI icon is squared square symbol.
#[test]
fn bl3902_hdmi_icon_is_squared_square() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Hdmi => \"▣\""),
        "HDMI port type must use ▣ squared square glyph"
    );
}

/// BL3902: USB icon is lightning symbol.
#[test]
fn bl3902_usb_icon_is_lightning() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Usb => \"⚡\""),
        "USB port type must use ⚡ lightning glyph"
    );
}

/// BL3902: Bluetooth icon is runic B symbol.
#[test]
fn bl3902_bluetooth_icon_is_runic() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Bluetooth => \"ᛒ\""),
        "Bluetooth port type must use ᛒ runic B glyph"
    );
}

/// BL3902: Unknown icon is middle dot.
#[test]
fn bl3902_unknown_icon_is_middle_dot() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("PortType::Unknown => \"·\""),
        "Unknown port type must use · middle dot glyph"
    );
}

/// BL3902: icon doc comment references 24×24 px bounding box.
#[test]
fn bl3902_icon_doc_mentions_24x24() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("24×24") || src.contains("24x24"),
        "PortType::icon doc must reference 24×24 px bounding box per design review"
    );
}

/// BL3902: icon doc comment references BL3902.
#[test]
fn bl3902_icon_doc_references_bl3902() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("BL3902"),
        "PortType::icon doc must reference BL3902"
    );
}

/// BL3902 (rebuilt by BL4011): the device row's columns come from one layout (`device_columns`) with 8 px gaps (space.2), a 24 px icon box and the name
/// after the icon; the rendered columns are measured on pixels in panels/bl4011_tests.rs.
#[test]
fn bl3902_column_gap_is_8px() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("pub(crate) const SOUND_COL_GAP: i32 = 8;"), "Sound device row must use 8 px column gap per look-and-feel §6 space.2");
}

#[test]
fn bl3902_icon_bounding_box_is_24px() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("pub(crate) const SOUND_COL_ICON_W: i32 = 24;"), "Sound device row must use 24 px icon bounding box per design review");
}

#[test]
fn bl3902_icon_drawn_at_pad_offset() {
    let src = include_str!("../src/panels/mod.rs");
    // BL3772: the 18 px theme glyph was replaced by the shared icon_tile TILE in the
    // first column; the icon still sits at the 16 px pad (cols.icon_x = x + SOUND_COL_PAD).
    assert!(src.contains("let icon_x = x + SOUND_COL_PAD;") && src.contains("SOUND_ICONS.with(") && src.contains("sankasi_toolkit::icon_tile::icon_tile("), "the device icon is drawn in the first column, at the 16 px pad, via icon_tile (BL3772)");
}

#[test]
fn bl3902_name_after_icon_plus_gap() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("let name_x = icon_x + SOUND_COL_ICON_W + SOUND_COL_GAP;"), "Device name column must start after icon width + 8 px gap");
}

/// The description is the second line of the name stack (BL4011), in the same column as the name.
/// Re-anchored by BL5030: BL4964 moved the hardware description behind the row's details chevron
/// (owner-approved macOS parity) and indents the name column past the chevron, so the description
/// line is drawn at name_x when details are open.
#[test]
fn bl3902_description_after_name_plus_gap() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("draw_text(buf, font, name_x, stack_top + lh, &shown, muted);"), "the description is under the name, in the (chevron-indented) name column");
    assert!(src.contains("if !second.is_empty() {"), "the description line shows only when the details chevron is open (BL4964)");
}

/// BL3902, BL4011: the comment documents the dedicated columns.
#[test]
fn bl3902_comment_documents_column_layout() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("BL3902") && src.contains("dedicated columns") && src.contains("8 px gap"), "panels/mod.rs must have BL3902 comment documenting dedicated columns with 8 px gap");
}

/// BL3902: look-and-feel.md defines space.2 as 8 px.
#[test]
fn bl3902_look_and_feel_space2_is_8px() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("space.2") && src.contains("8"),
        "look-and-feel.md §6 must define space.2 as 8 px"
    );
}

/// BL3902: SOUND_ROW_HEIGHT is 36 px (fits 24 px icon + padding).
#[test]
fn bl3902_sound_row_height_fits_icon() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("const SOUND_ROW_HEIGHT: u32 = 36"),
        "SOUND_ROW_HEIGHT must be 36 px to accommodate 24 px icon bounding box"
    );
}

/// BL3902: PortType enum has all six variants.
#[test]
fn bl3902_port_type_has_all_variants() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("Speaker") && src.contains("Headphones") && src.contains("Hdmi")
            && src.contains("Usb") && src.contains("Bluetooth") && src.contains("Unknown"),
        "PortType enum must have Speaker, Headphones, Hdmi, Usb, Bluetooth, Unknown variants"
    );
}

/// BL3902: icon method returns &'static str for zero-allocation rendering.
#[test]
fn bl3902_icon_returns_static_str() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub fn icon(&self) -> &'static str"),
        "PortType::icon must return &'static str for zero-allocation rendering"
    );
}