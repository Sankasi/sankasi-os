//! BL3153: Alarm edit sheet allows label, repeat days (Mon–Sun toggles), and ringtone selection;
//! changes save on dismiss with geometry.standard transition (fluid.md Appendix B); invalid time
//! rejected with inline error caption 12 px text_error.

/// BL3153: Editor struct has error field for inline validation messages.
#[test]
fn bl3153_editor_has_error_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub error: Option<String>"),
        "BL3153: Editor struct must have error: Option<String> field for inline validation"
    );
}

/// BL3153: ed:save handler validates hour <= 23 and minute <= 59 before saving.
#[test]
fn bl3153_save_validates_time_bounds() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("e.hour > 23 || e.minute > 59"),
        "BL3153: ed:save must validate hour <= 23 and minute <= 59"
    );
}

/// BL3153: invalid time sets error message and keeps editor open instead of saving.
#[test]
fn bl3153_invalid_time_sets_error_and_keeps_editor() {
    let src = include_str!("../src/ui.rs");
    // Find the save handler and verify it sets error and returns without dismissing
    let save_start = src.find("\"save\" =>").expect("save handler must exist");
    let save_end = src[save_start..].find("_ => return false").unwrap_or(src.len() - save_start);
    let save_body = &src[save_start..save_start + save_end];
    assert!(
        save_body.contains("e.error = Some(") && save_body.contains("self.editor = Some(e)"),
        "BL3153: invalid time must set error message and keep editor open"
    );
}

/// BL3153: draw_editor renders error caption using text_error token when error is set.
#[test]
fn bl3153_draw_editor_renders_error_caption() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("text_error") && src.contains("e.error"),
        "BL3153: draw_editor must render error caption using text_error token"
    );
}

/// BL3153: error caption uses caption font role (12 px) per specification.
#[test]
fn bl3153_error_caption_uses_caption_font() {
    let src = include_str!("../src/ui.rs");
    // Find the error rendering block and verify it uses fonts.caption
    let err_start = src.find("BL3153: inline error caption").expect("error caption block must exist");
    let err_end = src[err_start..].find("let save =").unwrap_or(src.len() - err_start);
    let err_body = &src[err_start..err_start + err_end];
    assert!(
        err_body.contains("fonts.caption"),
        "BL3153: error caption must use caption font role (12 px)"
    );
}

/// BL3153: Editor construction sites initialize error to None.
#[test]
fn bl3153_editor_construction_initializes_error_none() {
    let src = include_str!("../src/ui.rs");
    // Count Editor constructions with error: None
    let count = src.matches("error: None").count();
    assert!(
        count >= 2,
        "BL3153: both Editor construction sites must initialize error: None (found {count})"
    );
}

/// BL3153: fluid.md defines geometry.standard with response 0.35 and damping 0.86.
#[test]
fn bl3153_fluid_defines_geometry_standard() {
    let fluid = include_str!("../../../docs/design/fluid.md");
    assert!(
        fluid.contains("geometry.standard") && fluid.contains("0.35") && fluid.contains("0.86"),
        "BL3153: fluid.md must define geometry.standard with response 0.35, damping 0.86"
    );
}

/// BL3153: alarm editor already has label field, repeat days toggles, and ringtone selection.
#[test]
fn bl3153_editor_has_label_days_tone_fields() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub label: String") && src.contains("pub days: [bool; 7]") && src.contains("pub tone: usize"),
        "BL3153: Editor must have label, days, and tone fields"
    );
}

/// BL3153: draw_editor renders day toggles (Mon–Sun) as clickable hit targets.
#[test]
fn bl3153_draw_editor_renders_day_toggles() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("ed:day:") && src.contains("days[i]"),
        "BL3153: draw_editor must render day toggles with ed:day:N hit targets"
    );
}

/// BL3153: draw_editor renders ringtone dropdown with TONES list.
#[test]
fn bl3153_draw_editor_renders_ringtone_selection() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("ed:tone") && src.contains("TONES[tone"),
        "BL3153: draw_editor must render ringtone selection dropdown"
    );
}