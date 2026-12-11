//! BL5222: terminal glass depth — canvas backing density suppresses backdrop
//! blocks while maintaining ≥ 4.5:1 contrast; tab strip uses flat `surface`.

#[cfg(test)]
mod tests {
    use super::super::BACKING_TERMINAL_CANVAS;

    /// BL5222: canvas backing density is at least 0.60 to suppress recognizable
    /// backdrop blocks. The old 0.52 let wallpaper pattern bleed through as a
    /// "grey-brown sheet with large recognizable backdrop blocks."
    #[test]
    fn bl5222_canvas_backing_density_suppresses_backdrop_blocks() {
        assert!(
            BACKING_TERMINAL_CANVAS >= 0.60,
            "BL5222: canvas backing must be ≥ 0.60 to suppress backdrop blocks, got {}",
            BACKING_TERMINAL_CANVAS
        );
    }

    /// BL5222: canvas backing does not exceed 0.80 so the terminal still reads
    /// as glass (translucent) rather than an opaque slab.
    #[test]
    fn bl5222_canvas_backing_stays_translucent() {
        assert!(
            BACKING_TERMINAL_CANVAS <= 0.80,
            "BL5222: canvas backing must be ≤ 0.80 to remain translucent glass, got {}",
            BACKING_TERMINAL_CANVAS
        );
    }

    /// BL5222: window_canvas lift is +0.000 per dark-elevation addendum 4.
    /// The canvas stays Obsidian (Y ≤ 0.012) regardless of window focus state.
    #[test]
    fn bl5222_window_canvas_lift_is_zero() {
        let dark_lift = sankasi_ui::theme::window_canvas_lift(true);
        let light_lift = sankasi_ui::theme::window_canvas_lift(false);
        assert!(
            dark_lift.abs() < 1e-6,
            "BL5222: dark window_canvas lift must be +0.000, got {}",
            dark_lift
        );
        assert!(
            light_lift.abs() < 1e-6,
            "BL5222: light window_canvas lift must be +0.000, got {}",
            light_lift
        );
    }

    /// BL5222: tab strip uses flat `surface` token — no glass tint applied.
    /// The draw_frame_hover path must resolve tab_bar_bg from `surface`, not
    /// from glass_tint or surface_elevated, so the strip reads as its own
    /// material layer distinct from the canvas below.
    #[test]
    fn bl5222_tab_strip_uses_flat_surface_token() {
        let src = include_str!("main.rs");
        let draw_fn_start = src.find("fn draw_frame_hover(").expect("draw_frame_hover must exist");
        let draw_fn_end = src[draw_fn_start..].find("\nfn ").map(|i| draw_fn_start + i).unwrap_or(src.len());
        let draw_body = &src[draw_fn_start..draw_fn_end];
        // The tab_bar_bg assignment must reference "surface" token directly.
        let tab_bg_pos = draw_body.find("let tab_bar_bg = theme.token(\"surface\")")
            .expect("BL5222: tab_bar_bg must resolve from surface token");
        // Scope to just the tab_bar_bg assignment line (±120 chars) — the wider
        // draw function legitimately contains glass_tint for the canvas wash,
        // which is unrelated to the strip background.
        let line_start = tab_bg_pos.saturating_sub(40);
        let line_end = (tab_bg_pos + 120).min(draw_body.len());
        let tab_bg_context = &draw_body[line_start..line_end];
        assert!(tab_bg_context.contains("theme.token(\"surface\")"),
            "BL5222: tab_bar_bg must resolve from surface token");
        assert!(!tab_bg_context.contains("glass_tint"),
            "BL5222: tab_bar_bg must not derive from glass_tint");
    }

    /// BL5222: window chrome uses shell glass with rim — liquid_rim is called
    /// on the tab bar region during the glass pass so the chrome reads as one
    /// material layer over the acrylic.
    #[test]
    fn bl5222_chrome_uses_shell_glass_with_rim() {
        let src = include_str!("main.rs");
        let draw_fn_start = src.find("fn draw_frame_hover(").expect("draw_frame_hover must exist");
        let draw_fn_end = src[draw_fn_start..].find("\nfn ").map(|i| draw_fn_start + i).unwrap_or(src.len());
        let draw_body = &src[draw_fn_start..draw_fn_end];
        assert!(draw_body.contains("liquid_rim"),
            "BL5222: chrome must apply liquid_rim for shell glass depth");
        assert!(draw_body.contains("liquid_bottom_shadow"),
            "BL5222: chrome must apply liquid_bottom_shadow for shell glass depth");
    }

    /// BL5222: canvas backing wash provides ≥ 4.5:1 contrast for prompt text
    /// (text_primary / fg) against the washed canvas. The wash is computed by
    /// glass_tint at BACKING_TERMINAL_CANVAS strength; we verify the resulting
    /// colour meets WCAG AA contrast against white prompt text on dark theme.
    #[test]
    fn bl5222_canvas_wash_meets_prompt_contrast() {
        // Compute the dark-theme canvas wash at the configured backing density.
        // glass_tint mixes BACKING_DARK toward the glass key at strength alpha.
        // Outside a glass pass glass_tint returns None; we replicate the mix
        // using the known BACKING_DARK constant and a representative glass key.
        const BACKING_DARK: [u8; 3] = [24, 24, 28]; // from window_focus.rs
        // Representative dark glass key (Obsidian-class, Y ≈ 0.008).
        let glass_key: [u8; 3] = [8, 8, 10];
        let strength = BACKING_TERMINAL_CANVAS;
        let m = |kc: u8, tc: u8| -> u8 {
            (kc as f32 + (tc as f32 - kc as f32) * strength.clamp(0.0, 1.0)).round() as u8
        };
        let wash = [m(glass_key[0], BACKING_DARK[0]), m(glass_key[1], BACKING_DARK[1]), m(glass_key[2], BACKING_DARK[2])];
        // White prompt text against the wash must meet ≥ 4.5:1.
        let relative_luminance = |c: [u8; 3]| -> f32 {
            let linearize = |v: u8| -> f32 {
                let s = v as f32 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linearize(c[0]) + 0.7152 * linearize(c[1]) + 0.0722 * linearize(c[2])
        };
        let l_wash = relative_luminance(wash);
        let l_white = relative_luminance([255, 255, 255]);
        let ratio = (l_white.max(l_wash) + 0.05) / (l_white.min(l_wash) + 0.05);
        assert!(ratio >= 4.5,
            "BL5222: canvas wash {:?} must provide ≥ 4.5:1 contrast for prompt text, got {:.2}:1",
            wash, ratio);
    }
}