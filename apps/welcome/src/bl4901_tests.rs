//! BL4901: the Done step's summary card is one lifted surface — the shared
//! restrained ambient shadow (glass soft_shadow) sits under a single rounded
//! card with a border stroke, per the look-and-feel elevation rule.

use super::*;
use sankasi_toolkit::render::rgb_to_u32;

#[test]
fn bl4901_summary_card_lifts_with_shadow_and_border() {
    let theme = Theme::light();
    let border = theme.token("border").unwrap_or(theme.line);
    let input_bg = theme.token("input").unwrap_or(theme.panel);
    let mut r = Renderer::new(400, 300);
    sankasi_toolkit::glass::paint_backdrop(&mut r, &theme);
    let before = r.pixels()[(150 * 400 + 20) as usize];
    summary_card(&mut r, 60, 60, 280, 160, border, input_bg);
    // the card interior is the card fill, not the backdrop
    assert_eq!(r.pixels()[(140 * 400 + 200) as usize], rgb_to_u32(input_bg), "the summary card interior is the card fill");
    // beside the card the backdrop changed only through the ambient shadow,
    // which stays restrained (BL4722: no pixel darkened beyond its blend)
    let after = r.pixels()[(150 * 400 + 20) as usize];
    let d = (after as i32 - before as i32).abs();
    assert!(d < 45, "the ambient shadow beside the card is restrained: {d}");
}
