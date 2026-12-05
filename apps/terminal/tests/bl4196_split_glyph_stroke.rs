//! BL4196: Terminal split-pane action glyphs use 1.5 px stroke weight at 1x,
//! matching other toolbar glyphs (pointer-toggle, view-mode). Source assertions
//! verifying the shipped SVG assets have the correct stroke-width.

/// BL4196: split-horizontal.svg has stroke-width="1.5" per design review.
#[test]
fn bl4196_split_horizontal_stroke_is_1_5() {
    let svg = include_str!("../../../design/icons/shell/split-horizontal.svg");
    assert!(
        svg.contains(r#"stroke-width="1.5""#),
        "BL4196: split-horizontal.svg must have stroke-width=\"1.5\", not 2"
    );
}

/// BL4196: split-vertical.svg has stroke-width="1.5" per design review.
#[test]
fn bl4196_split_vertical_stroke_is_1_5() {
    let svg = include_str!("../../../design/icons/shell/split-vertical.svg");
    assert!(
        svg.contains(r#"stroke-width="1.5""#),
        "BL4196: split-vertical.svg must have stroke-width=\"1.5\", not 2"
    );
}

/// BL4196: old stroke-width="2" is removed from split-horizontal.svg.
#[test]
fn bl4196_split_horizontal_old_stroke_removed() {
    let svg = include_str!("../../../design/icons/shell/split-horizontal.svg");
    assert!(
        !svg.contains(r#"stroke-width="2""#),
        "BL4196: split-horizontal.svg must not have stroke-width=\"2\""
    );
}

/// BL4196: old stroke-width="2" is removed from split-vertical.svg.
#[test]
fn bl4196_split_vertical_old_stroke_removed() {
    let svg = include_str!("../../../design/icons/shell/split-vertical.svg");
    assert!(
        !svg.contains(r#"stroke-width="2""#),
        "BL4196: split-vertical.svg must not have stroke-width=\"2\""
    );
}

/// BL4196: split-horizontal.svg retains its 16×16 viewBox.
#[test]
fn bl4196_split_horizontal_viewbox_is_16() {
    let svg = include_str!("../../../design/icons/shell/split-horizontal.svg");
    assert!(
        svg.contains(r#"viewBox="0 0 16 16""#),
        "BL4196: split-horizontal.svg must have viewBox=\"0 0 16 16\""
    );
}

/// BL4196: split-vertical.svg retains its 16×16 viewBox.
#[test]
fn bl4196_split_vertical_viewbox_is_16() {
    let svg = include_str!("../../../design/icons/shell/split-vertical.svg");
    assert!(
        svg.contains(r#"viewBox="0 0 16 16""#),
        "BL4196: split-vertical.svg must have viewBox=\"0 0 16 16\""
    );
}

/// BL4196: main.rs embeds split-horizontal.svg via include_str!.
#[test]
fn bl4196_main_embeds_split_horizontal_svg() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SPLIT_HORIZONTAL_SVG") && src.contains("split-horizontal.svg"),
        "BL4196: main.rs must embed split-horizontal.svg via include_str!"
    );
}

/// BL4196: main.rs embeds split-vertical.svg via include_str!.
#[test]
fn bl4196_main_embeds_split_vertical_svg() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SPLIT_VERTICAL_SVG") && src.contains("split-vertical.svg"),
        "BL4196: main.rs must embed split-vertical.svg via include_str!"
    );
}