//! BL9927: the bar's draws were slow (about 300 ms in a debug build) because each made two text renderers and each renderer read every
//! font of the system again (BL9791), so the microphone indicator cleared 650 ms after its stream closed.
use super::*;

#[test]
fn bl9927_the_systems_fonts_are_read_once() {
    let (mut a, mut b) = (TextRenderer::new(13.0), TextRenderer::new(14.0));
    assert!(a.measure_width("Files") > 0.0 && b.measure_width("Files") > a.measure_width("Files"));
    assert_eq!(FONT_READS.load(std::sync::atomic::Ordering::SeqCst), 1, "however many renderers there are");
}

#[test]
fn bl9927_a_kept_renderer_measures_as_a_new_one_does() {
    for size in [13.0_f32, 16.0, 13.0] {
        for text in ["Files", "Tue 15 Dec 04:58", "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"] {
            assert_eq!(measuring(size, |t| t.measure_headline(text)), TextRenderer::new(size).measure_headline(text), "{text} at {size}");
        }
        assert_eq!(measuring(size, |t| t.measure_line("04:58")), TextRenderer::new(size).measure_line("04:58"));
    }
}
