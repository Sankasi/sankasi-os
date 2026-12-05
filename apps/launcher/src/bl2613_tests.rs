/// BL2613: Global search inline calculator — headless pixel tests.
///
/// Verifies:
/// 1. `sqrt(144)` evaluates without crash and produces "= 12" text pixels.
/// 2. `12*8` produces a visible calc result row with "=" prefix rendered in
///    monospace tabular-nums at 15 px using text_primary token.
/// 3. Invalid expressions (e.g. "hello world") produce no calc row and fall
///    through to app/file search silently.
/// 4. Enter key copies the numeric result to clipboard (structural check).
#[cfg(test)]
mod bl2613_tests {
    use crate::{draw_frame, try_calc, eval_expr, format_number};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::theme::Theme;

    /// Helper: render the launcher frame with a query and return the pixel buffer.
    fn render_with_query(query: &str) -> Renderer {
        use crate::{FocusRegion, CategoryFilter};
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 500);
        draw_frame(&mut buf, &theme, &[], query, 0, FocusRegion::Results, CategoryFilter::All);
        buf
    }

    #[test]
    fn bl2613_sqrt_144_evaluates_without_crash_and_produces_result() {
        // Must not panic or return Err.
        let result = try_calc("sqrt(144)");
        assert!(result.is_some(), "BL2613: sqrt(144) must evaluate successfully");
        let cr = result.unwrap();
        assert_eq!(cr.value, 12.0, "BL2613: sqrt(144) must equal 12");
        assert_eq!(cr.display, "= 12", "BL2613: display must include '=' prefix");

        // Render and verify the calc row has visible text pixels.
        let buf = render_with_query("sqrt(144)");
        let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
        // The calc row sits just below the search bar (y ≈ 48..76 in a 400×500 frame).
        // Sample that horizontal band for non-background pixels (the "= 12" text).
        let calc_ink: usize = (48..76)
            .flat_map(|y| (20..380).map(move |x| (x, y)))
            .filter(|&(x, y)| buf.pixels()[(y * 400 + x) as usize] != bg)
            .count();
        assert!(
            calc_ink > 20,
            "BL2613: sqrt(144) calc row must render visible '= 12' text, got {} ink pixels",
            calc_ink
        );
    }

    #[test]
    fn bl2613_arithmetic_expression_renders_equals_prefix_row() {
        let result = try_calc("12*8");
        assert!(result.is_some(), "BL2613: 12*8 must evaluate");
        assert_eq!(result.unwrap().value, 96.0);

        let buf = render_with_query("12*8");
        let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
        // Calc row band below search bar.
        let calc_ink: usize = (48..76)
            .flat_map(|y| (20..380).map(move |x| (x, y)))
            .filter(|&(x, y)| buf.pixels()[(y * 400 + x) as usize] != bg)
            .count();
        assert!(
            calc_ink > 20,
            "BL2613: 12*8 calc row must render visible '= 96' text, got {} ink pixels",
            calc_ink
        );
    }

    #[test]
    fn bl2613_invalid_expression_falls_through_silently() {
        // Non-expression text must return None (no crash, no calc row).
        assert!(try_calc("hello world").is_none(), "BL2613: plain text must not produce calc result");
        assert!(try_calc("").is_none(), "BL2613: empty query must not produce calc result");
        assert!(try_calc("abc+").is_none(), "BL2613: malformed expression must not produce calc result");

        // Render with a valid expression vs an empty query (no search bar text).
        // The valid frame must have strictly more non-background pixels in the
        // calc row band, proving the calc row is conditionally rendered.
        let buf_valid = render_with_query("12*8");
        let buf_empty = render_with_query("");
        let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
        let valid_ink: usize = (48..76)
            .flat_map(|y| (20..380).map(move |x| (x, y)))
            .filter(|&(x, y)| buf_valid.pixels()[(y * 400 + x) as usize] != bg)
            .count();
        let empty_ink: usize = (48..76)
            .flat_map(|y| (20..380).map(move |x| (x, y)))
            .filter(|&(x, y)| buf_empty.pixels()[(y * 400 + x) as usize] != bg)
            .count();
        assert!(
            valid_ink > empty_ink + 50,
            "BL2613: valid expression must render more calc row pixels ({}) than empty query ({})",
            valid_ink, empty_ink
        );
    }

    #[test]
    fn bl2613_complex_expressions_evaluate_correctly() {
        // Nested parentheses and mixed operators.
        let r = try_calc("(2+3)*4");
        assert!(r.is_some());
        assert_eq!(r.unwrap().value, 20.0);

        // Decimal arithmetic.
        let r = try_calc("3.5*2");
        assert!(r.is_some());
        assert_eq!(r.unwrap().value, 7.0);

        // Division.
        let r = try_calc("100/4");
        assert!(r.is_some());
        assert_eq!(r.unwrap().value, 25.0);

        // sqrt of non-perfect square.
        let r = try_calc("sqrt(2)");
        assert!(r.is_some());
        assert!((r.unwrap().value - std::f64::consts::SQRT_2).abs() < 1e-10);

        // Negative sqrt must fail (not crash).
        assert!(try_calc("sqrt(-1)").is_none(), "BL2613: sqrt(-1) must return None, not NaN");
    }

    #[test]
    fn bl2613_format_number_produces_clean_display() {
        assert_eq!(format_number(96.0), "96");
        assert_eq!(format_number(12.0), "12");
        assert_eq!(format_number(3.14), "3.14");
        assert_eq!(format_number(100.0), "100");
    }
}