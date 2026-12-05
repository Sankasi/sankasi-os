//! BL4150 (docs/design/ux-audit-apps-2dec.md): clock stopwatch lap rows use hover-only
//! highlighting — no alternating row fill. The shipped code at ui.rs:560-563 adds a hit
//! target per row and draws the hover token only when the pointer is over that row.

/// BL4150: odd-indexed lap rows do NOT have an alternating background fill.
/// Before the fix, every odd row (ci % 2 == 1) got a semi-transparent hover-coloured
/// rounded rect regardless of pointer position. After the fix, only hovered rows are
/// highlighted. This test verifies the source code change directly.
#[test]
fn bl4150_no_alternating_row_fill_in_source() {
    let src = include_str!("ui.rs");
    // The old alternating fill pattern was: if ci % 2 == 1 { rrect_a(..., "hover", 0.5); }
    assert!(
        !src.contains("ci % 2 == 1"),
        "BL4150: alternating row fill (ci % 2 == 1) must be removed from ui.rs"
    );
}

/// BL4150: hit targets exist for each lap row with hover-only conditional drawing.
#[test]
fn bl4150_lap_rows_have_hit_targets_and_hover_check() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("sw:lap:"),
        "BL4150: ui.rs must add hit targets with 'sw:lap:' prefix for each lap row"
    );
    assert!(
        src.contains("self.hover.as_deref()"),
        "BL4150: ui.rs must check hover state before drawing row highlight"
    );
    // Verify the hover check is specifically for the row_id, not a generic hover
    assert!(
        src.contains("Some(&row_id)") || src.contains("Some(row_id)"),
        "BL4150: hover check must compare against the specific row_id"
    );
}

/// BL4150: the hover highlight uses full opacity (1.0), not the old 0.5 alpha.
#[test]
fn bl4150_hover_highlight_uses_full_opacity() {
    let src = include_str!("ui.rs");
    // Find the hover drawing line for lap rows - it should use 1.0 alpha, not 0.5
    // The old code was: rrect_a(buf, ..., tok(theme, "hover"), 0.5);
    // The new code should be: rrect_a(buf, ..., tok(theme, "hover"), 1.0);
    let lines: Vec<&str> = src.lines().collect();
    let mut found_hover_draw = false;
    for (i, line) in lines.iter().enumerate() {
        if line.contains("sw:lap:") && i + 5 < lines.len() {
            // Check the next few lines for the hover drawing call
            for j in i..(i + 8).min(lines.len()) {
                if lines[j].contains("rrect_a") && lines[j].contains("hover") {
                    assert!(
                        lines[j].contains("1.0") || lines[j].contains(", 1)"),
                        "BL4150: hover highlight must use full opacity (1.0), found: {}",
                        lines[j].trim()
                    );
                    found_hover_draw = true;
                }
            }
        }
    }
    assert!(found_hover_draw, "BL4150: could not find hover drawing call near sw:lap: hit target");
}