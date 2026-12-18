//! BL4812 put the installer's window on the shared glass. BL10045 (owner rule: no glass on bodies) takes it off again: the window is presented
//! opaque (`Window::present`), a picture with a solid card on it, in both themes.

use crate::setup;
use crate::state::{InstallerState, Step};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl10045_the_installer_window_has_no_glass_and_its_card_is_solid() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    assert!(!src.contains("present_glass(") && !src.contains("set_vibrancy("), "no glass in the installer's window");
    for (theme, card) in [(Theme::dark(), 0x1E1E1E), (Theme::light(), 0xFFFFFF)] {
        let mut s = InstallerState::new(true);
        s.step = Step::Welcome;
        let mut buf = Renderer::new_scaled_f(1280, 800, 1.0);
        setup::draw(&mut buf, &theme, &s);
        // a point inside the card, left of everything on it
        assert_eq!(buf.pixels()[400 * 1280 + 240] & 0xFF_FFFF, card);
    }
}
