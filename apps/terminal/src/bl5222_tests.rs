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
}