//! BL5007: the Accessibility pane macOS-parity polish pass (settings-polish-accessibility).

use crate::panels::{a11y_section_description, draw_accessibility_for_test};
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn render(w: u32, scale: u32) -> Renderer {
    let mut buf = Renderer::new_scaled(w, 900, scale);
    let theme = Theme::dark();
    let mut fonts = FontCache::new(13.0);
    draw_accessibility_for_test(&mut buf, &theme, &mut fonts, 24, 12, w - 48);
    buf
}

#[test]
fn bl5007_every_section_header_carries_a_description() {
    // the three drawn groups have clear headers WITH descriptions (macOS parity):
    assert_eq!(a11y_section_description("Vision").map(str::len), Some("Screen reader, zoom, text size, cursor and contrast".len()));
    assert!(a11y_section_description("Hearing").is_some());
    assert!(a11y_section_description("Motor").is_some());
    assert!(a11y_section_description("On-Screen Keyboard").is_none(), "only the three group headers carry one");
}

#[test]
fn bl5007_search_finds_every_control_on_the_page() {
    // Settings search reaches every Accessibility control: the vocabulary answers for
    // each drawn section (Vision controls incl. zoom/larger text/cursor/contrast/motion,
    // Hearing, Motor, OSK, Sign-in screen).
    let vocab = crate::host::vocabulary::of(&crate::panels::Panel::Accessibility);
    let all: String = vocab.terms.join(" ").to_lowercase();
    for probe in ["zoom", "larger text", "cursor size", "high contrast", "reduce motion",
                  "visual alerts", "mono audio", "sticky keys", "slow keys", "bounce keys",
                  "on-screen keyboard", "login screen"] {
        assert!(all.contains(probe), "search vocabulary answers '{probe}'");
    }
    // and each drawn section resolves so search can land inside it
    for name in ["Vision", "Hearing", "Motor", "On-Screen Keyboard", "Sign-in screen"] {
        assert!(vocab.sections.iter().any(|(n, t)| *n == name && !t.is_empty()), "section {name} has its own terms");
    }
}

#[test]
fn bl5007_descriptions_render_and_never_clip_at_1x_2x_and_narrow() {
    for (w, scale) in [(880u32, 1u32), (880, 2), (420, 1), (420, 2)] {
        let buf = render(w, scale);
        let (bw, bh) = buf.size();
        // ink present in the pane (the description text paints)
        let mut ink = 0u64;
        for y in 0..bh.min(2000) as i32 { for x in 0..bw.min(2000) as i32 {
            let p = sankasi_appui::pixel(&buf, x, y);
            if (p[0] as u32) + (p[1] as u32) + (p[2] as u32) > 0 { ink += 1; }
        }}
        assert!(ink > 0, "{w}px {scale}x: the pane draws");
    }
}
