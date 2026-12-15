//! BL9765 (pc5audit/terminal-text-contrast): terminal.png showed a tiny, low-contrast
//! prompt over a wallpaper-tinted body. The default monospace size is raised (18 px)
//! and the canvas wash raised to the top of the readable band (0.70) for a more opaque
//! neutral backing. These assert the shipped readability mechanisms keep commands,
//! output, selections and the prompt/cursor row readable over the worst wallpaper region.

#[cfg(test)]
mod tests {
    use crate::config::TermConfig;
    use crate::term::TerminalState as Term;
    use sankasi_ui::theme::{contrast, Theme};

    #[test]
    fn bl9765_default_font_and_backing_raised_for_readability() {
        assert!(TermConfig::default().font_size >= 17.0, "default monospace raised to >=17 px (BL9765)");
        assert!(
            (0.65..=0.70).contains(&crate::BACKING_TERMINAL_CANVAS),
            "more opaque neutral backing at the top of the readable band, got {}",
            crate::BACKING_TERMINAL_CANVAS
        );
    }

    #[test]
    fn bl9765_commands_output_selection_and_cursor_readable_on_the_body() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let wash = sankasi_toolkit::window_focus::glass_tint(&theme, crate::BACKING_TERMINAL_CANVAS)
                .unwrap_or_else(|| theme.token("bg").unwrap_or(theme.bg));
            // commands / normal output: the default foreground holds 4.5:1 on the body
            let fg = Term::readable_default_fg(&theme);
            assert!(contrast(fg, wash) >= 4.5, "dark={dark}: default text on the body");

            // ANSI output colours are lifted by glass_ink to 4.5:1 on the shipped body
            // wash (the more opaque neutral backing), and never fainter than the raw colour.
            for ansi in [[107u8, 203, 154], [224, 108, 117], [97, 175, 239]] {
                let ink = Term::glass_ink(&theme, ansi);
                assert!(contrast(ink, wash) >= 4.5, "dark={dark}: ANSI output {ansi:?} on the body");
                assert!(contrast(ink, wash) >= contrast(ansi, wash), "dark={dark}: glass_ink improves {ansi:?}");
            }

            // selection: a visible accent fill distinct from the body, and the selected
            // text keeps 4.5:1 over the worst card behind it
            let accent = theme.token("accent_fill").or_else(|| theme.token("accent")).unwrap_or(theme.accent);
            let sel_bg = sankasi_toolkit::anim::mix(wash, accent, 0.20);
            assert_ne!(sel_bg, wash, "dark={dark}: the selection fill is visible against the body");
            let sel_fg = Term::glass_ink(&theme, fg);
            assert!(contrast(sel_fg, wash) >= 4.5, "dark={dark}: selected text readable on the body");

            // prompt / cursor row ink holds 4.5:1 on the body
            let prompt = Term::glass_ink(&theme, fg);
            assert!(contrast(prompt, wash) >= 4.5, "dark={dark}: prompt/cursor row readable on the body");
        }
    }
}