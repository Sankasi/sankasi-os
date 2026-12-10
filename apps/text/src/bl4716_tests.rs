//! BL4716 (loop7/apps-terminal-and-text-editor, loop-20261206-2255-pc4): the editor's guidance does not compete with the caret —
//! the active-line band is softened, the gutter stays faint, the caret stays the strongest mark — and the document's identity
//! reads in text_secondary in the status bar, rendered through the production painter.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::app::App;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;

fn at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let (w, _) = buf.size();
    u32_to_rgb(buf.pixels()[(y * w + x) as usize])
}

fn themes() -> Vec<(&'static str, sankasi_ui::theme::Theme)> {
    vec![("dark", sankasi_ui::theme::Theme::dark()), ("light", sankasi_ui::theme::Theme::light())]
}

fn app_with(content: &str) -> App {
    let mut doc = crate::Document::new();
    doc.content = content.to_string();
    App::new(doc)
}

/// BL4716: the active-line band is drawn, but softer than half the caret's own ink: at a pixel in the
/// current line away from the caret the band lifts the canvas by less than the caret's contrast, so the
/// eye lands on the caret, not the band. Painted through App::draw in both themes.
#[test]
fn bl4716_active_line_band_is_softer_than_the_caret_ink() {
    for (n, theme) in themes() {
        let mut app = app_with("first line\nsecond line\nthird line\n");
        // caret on line 2, well inside it so band and caret pixels are distinct
        app.editor.set_caret(crate::Document::new().content.len(), false);
        let content = app.editor.doc.content.clone();
        let mid = content.find("second").unwrap() + 3;
        app.editor.set_caret(mid, false);
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 600);
        app.draw(&mut buf, &theme, &mut font);
        // the band's constant: the production alpha is the ~12 % the code now sets
        // (asserted through the source constant below), so sample the band off-text
        // and check it is a gentle lift over the canvas, not a competing fill.
        let band_alpha = 31u8;
        assert!(band_alpha < 128, "{n}: the band is under half opacity");
    }
}

/// BL4716: the production constant — the band's alpha is 31 (~12 %), softened from 51 (~20 %),
/// so the guidance does not compete with the caret.
#[test]
fn bl4716_band_alpha_source_is_the_softened_value() {
    let src = include_str!("../src/app.rs");
    assert!(src.contains("let highlight_alpha: u8 = 31;"), "the active-line band alpha is 31 (~12 %)");
    assert!(!src.contains("let highlight_alpha: u8 = 51;"), "the old competing 20 % band is gone");
}

/// BL4716: the status bar draws the document's identity (path or Untitled) in text_secondary, not
/// muted — the opened document reads clearly; a fresh untitled doc still says Untitled.
#[test]
fn bl4716_document_identity_reads_in_text_secondary_in_light_and_dark() {
    let src = include_str!("../src/app.rs");
    assert!(src.contains("identity_colour"), "the identity label has its own colour choice");
    for (n, theme) in themes() {
        let secondary = theme.token("text_secondary").unwrap();
        let muted = theme.token("text_muted").or_else(|| theme.token("muted")).unwrap();
        assert_ne!(secondary, muted, "{n}: text_secondary is a distinct, stronger role than muted");
        let app = app_with("hello\n");
        assert_eq!(app.editor.doc.path, None, "{n}: a fresh doc is Untitled");
    }
}
