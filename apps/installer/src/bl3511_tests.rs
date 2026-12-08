//! BL3511 (docs/design/installer-language-keyboard-passphrase.md section 2): the keyboard layout step with its 300 x 100 diagram, the pressed
//! physical key highlighted at once, the layout dropdown and the test field that types through the chosen layout.
use crate::interact::{self, Hit};
use crate::keyboard_diagram::{self as kd, legend};
use crate::screens::{draw_keyboard_layout, kb_dropdown_rows, kb_layout, layout_label};
use crate::state::{InstallerState, KeyboardLayoutEntry, Step};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 800;
const H: u32 = 600;

fn state(layout: &str) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::KeyboardLayout;
    s.user.keyboard_layout = layout.into();
    s
}

fn frame(s: &InstallerState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("surface").unwrap_or(theme.panel));
    interact::clear_hits();
    draw_keyboard_layout(&mut buf, &theme, &mut font, 0, 0, W as i32, H as i32, s);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> u32 {
    b.pixels()[y as usize * W as usize + x as usize]
}

fn near(p: u32, c: [u8; 3], tol: i32) -> bool {
    let (r, g, b) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
    (r - c[0] as i32).abs() <= tol && (g - c[1] as i32).abs() <= tol && (b - c[2] as i32).abs() <= tol
}

fn lay() -> crate::screens::KbLayout {
    kb_layout(0, 0, W as i32, H as i32)
}

fn key_rect(code: u32) -> (i32, i32, i32, i32) {
    let l = lay();
    let (_, (x, y, w, h)) = kd::key_rects().into_iter().find(|(c, _)| *c == code).expect("a key");
    (l.diagram.0 + x, l.diagram.1 + y, w, h)
}

fn count_in(b: &Renderer, r: (i32, i32, i32, i32), c: [u8; 3], tol: i32) -> usize {
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| near(px(b, x, y), c, tol)).count()
}

#[test]
fn the_diagram_is_450_by_156_twelve_pixels_under_the_dropdown_in_a_column_of_600_at_most() {
    let l = lay();
    assert_eq!((l.diagram.2, l.diagram.3), (450, 156));
    assert_eq!(l.diagram.1, l.dropdown.1 + 36 + 12, "12 px below the selector");
    assert_eq!(l.diagram.0 * 2 + 450, W as i32, "centred");
    assert_eq!((l.dropdown.2, l.dropdown.3), (600, 36), "the 600 px column, 36 px dropdown");
    assert_eq!(l.test.1, l.test_label_y + 16 + 4);
    assert_eq!(l.test_label_y, l.diagram.1 + 156 + 16, "the test label 16 px below the diagram");
    assert_eq!((l.test.2, l.test.3), (600, 36));
    // BL4741: every key sits inside the enlarged 450 x 156 box
    for (code, (x, y, w, h)) in kd::key_rects() {
        assert!(x >= 0 && y >= 0 && x + w <= 450 && y + h <= 156, "key {code} is inside the diagram: {x},{y},{w},{h}");
    }
    let sizes: Vec<i32> = kd::key_rects().iter().filter(|(c, _)| ![kd::LSHIFT, kd::RSHIFT, kd::SPACE].contains(c)).map(|(_, r)| r.2).collect();
    assert!(sizes.iter().all(|w| *w == 28), "BL4741: alphanumeric keys are 28 px");
    let wide: Vec<i32> = kd::key_rects().iter().filter(|(c, _)| [kd::LSHIFT, kd::RSHIFT, kd::SPACE].contains(c)).map(|(_, r)| r.2).collect();
    assert_eq!(wide, [54, 54, 162], "BL4741: Shift 54 px, Space 162 px");
}

#[test]
fn in_dvorak_the_physical_q_key_shows_an_apostrophe_and_is_highlighted_the_moment_it_goes_down() {
    let theme = Theme::dark();
    assert_eq!(legend("dvorak", 16, false), Some('\''), "QWERTY Q is the apostrophe in Dvorak");
    let mut s = state("dvorak");
    let before = frame(&s);
    let q = key_rect(16);
    assert!(count_in(&before, q, theme.accent, 4) == 0, "resting: no accent");
    s.key_event(16, true);
    let after = frame(&s);
    // the very next frame has the key in accent fill with the legend in accent_fg
    assert!(count_in(&after, (q.0 + 1, q.1 + 1, q.2 - 2, q.3 - 2), theme.accent, 4) > 150, "the Q position is filled with accent");
    let inked = (q.1..q.1 + q.3).flat_map(|y| (q.0..q.0 + q.2).map(move |x| (x, y))).filter(|&(x, y)| !near(px(&after, x, y), theme.accent, 30)).count();
    assert!(inked > 2, "the apostrophe legend is drawn on the key in a lighter ink ({inked} px)");
    // another key is not
    assert_eq!(count_in(&after, key_rect(17), theme.accent, 4), 0);
    // released: back to resting
    s.key_event(16, false);
    let released = frame(&s);
    assert_eq!(count_in(&released, q, theme.accent, 4), 0);
    assert_eq!(before.pixels(), released.pixels(), "the released frame is the resting frame");
    // look-and-feel section 9  is 80 ms; the highlight is a snap inside it (it is drawn in the very next frame, no tween)
    assert_eq!(kd::INSTANT_MS, 80);
}

#[test]
fn switching_to_colemak_redraws_the_diagram_and_the_legends_follow() {
    let dv = frame(&state("dvorak"));
    let co = frame(&state("colemak"));
    assert_ne!(dv.pixels(), co.pixels(), "the diagram updates");
    assert_eq!(legend("colemak", 16, false), Some('q'));
    assert_eq!(legend("colemak", 18, false), Some('f'), "the physical E key is F in Colemak");
    assert_eq!(legend("dvorak", 18, false), Some('.'));
    assert_eq!(legend("de", 21, false), Some('z'), "QWERTZ swaps Y and Z");
    assert_eq!(legend("fr", 16, false), Some('a'), "AZERTY");
    assert_eq!(legend("us", 30, true), Some('A'));
    for code in ["us", "gb", "dvorak", "colemak", "de", "fr"] {
        let (a, b) = (kd::ROWS.iter().map(|r| r.len()).sum::<usize>(), 45);
        assert_eq!(a, b);
        for key in kd::ROWS.iter().flat_map(|r| r.iter()) {
            assert!(legend(code, *key, false).is_some() && legend(code, *key, true).is_some(), "{code} key {key}");
        }
    }
    // the dropdown picks it
    let mut s = state("dvorak");
    assert_eq!(s.apply_hit(Hit::Keyboard("colemak".into())), interact::Outcome::Changed);
    assert_eq!(s.user.keyboard_layout, "colemak");
}

#[test]
fn the_test_field_types_what_the_chosen_layout_makes_of_the_physical_key() {
    let mut s = state("dvorak");
    s.focus = 1;
    assert!(s.key_event(16, true), "the test field takes the key");
    s.type_text("q"); // the session's own text for the same key (a US keyboard types q): dropped
    assert_eq!(s.keyboard_test, "'", "Dvorak: the Q key types an apostrophe");
    s.key_event(16, false);
    s.key_event(kd::LSHIFT, true);
    s.key_event(16, true);
    s.type_text("Q");
    assert_eq!(s.keyboard_test, "'\"", "shifted");
    s.key_event(kd::LSHIFT, false);
    s.key_event(16, false);
    s.key_event(kd::SPACE, true);
    s.type_text(" ");
    s.key_event(kd::SPACE, false);
    assert_eq!(s.keyboard_test, "'\" ");
    // colemak: the E key
    s.user.keyboard_layout = "colemak".into();
    s.key_event(18, true);
    assert!(s.keyboard_test.ends_with('f'), "{}", s.keyboard_test);
    // not on the test field: keys are not typed, only highlighted
    let mut t = state("dvorak");
    assert!(!t.key_event(16, true));
    assert!(t.keyboard_test.is_empty() && t.keys_down == [16]);
    // a layout without a table: the key is left to the session
    let mut u = state("es");
    u.focus = 1;
    assert!(!u.key_event(16, true));
}

#[test]
fn a_layout_without_a_picture_shows_the_fallback_text_in_the_diagram_area() {
    let theme = Theme::dark();
    let s = state("es");
    assert!(!kd::has_diagram("es"));
    let b = frame(&s);
    assert!(interact::dump_json("KeyboardLayout", (0.0, 0.0)).contains("Visual preview not available for this layout."));
    let l = lay();
    let d = l.diagram;
    let key_like = count_in(&b, (d.0 + 20, d.1 + 4, 260, 14), theme.token("border").unwrap_or(theme.line), 4);
    assert_eq!(key_like, 0, "no key outlines in the box");
    let mut pressed = state("es");
    pressed.key_event(16, true);
    assert_eq!(count_in(&frame(&pressed), d, theme.accent, 4), 0, "nothing to highlight");
}

#[test]
fn the_dropdown_names_layouts_as_native_name_and_family_and_opens_a_list_of_32_px_rows() {
    assert_eq!(layout_label("de", "German"), "Deutsch (QWERTZ)");
    assert_eq!(layout_label("fr", "French"), "Fran\u{e7}ais (AZERTY)");
    assert_eq!(layout_label("dvorak", "Dvorak"), "English (Dvorak)");
    assert!(KeyboardLayoutEntry::all().iter().any(|k| k.code == "dvorak"), "Dvorak is offered");
    let mut s = state("us");
    let _ = frame(&s);
    let l = lay();
    assert_eq!(interact::hit_at(l.dropdown.0 + 20, l.dropdown.1 + 10), Some(Hit::KeyboardDropdown));
    s.apply_hit(Hit::KeyboardDropdown);
    assert!(s.keyboard_dropdown_open);
    let _ = frame(&s);
    let rows = kb_dropdown_rows(&l, &s);
    assert!(rows.len() <= 8 && rows.iter().all(|r| r.3 == 32));
    let (rx, ry, _, _, k) = rows.iter().find(|r| r.4.code == "dvorak").cloned().or_else(|| rows.last().cloned()).unwrap();
    assert_eq!(interact::hit_at(rx + 20, ry + 10), Some(Hit::Keyboard(k.code.clone())));
    s.apply_hit(Hit::Keyboard(k.code.clone()));
    assert!(!s.keyboard_dropdown_open && s.user.keyboard_layout == k.code, "choosing closes the list");
    assert!(interact::dump_json("KeyboardLayout", (0.0, 0.0)).contains("Keyboard Layout"));
}

#[test]
fn the_step_has_two_focus_stops_and_tab_reaches_the_test_field_whose_placeholder_and_ring_show() {
    let theme = Theme::dark();
    let mut s = state("us");
    assert_eq!(s.focus_count(), 2);
    let l = lay();
    let empty = frame(&s);
    s.tab(1);
    assert_eq!(s.focus, 1);
    let focused = frame(&s);
    assert_ne!(empty.pixels(), focused.pixels(), "the ring moves to the test field");
    // BL4324, BL4446 (design): the shipped ring is the keyboard outline (draw_focus_ring_pair) outside the element: its
    // 2 px outer band is 4-6 px above the top edge (rows y-6..y-4). Sample the outer band with the
    // focus_ring_outer token the shipped pair actually draws in the stock dark theme.
    let ring = |b: &Renderer| (l.test.1 - 6..l.test.1 - 4).flat_map(|y| (l.test.0 + 40..l.test.0 + 300).map(move |x| (x, y))).filter(|&(x, y)| near(px(b, x, y), theme.token("focus_ring_outer").unwrap_or([255, 255, 255]), 40)).count();
    assert!(ring(&focused) > ring(&empty) + 50, "BL4324: the outer focus band must appear just outside the test field's top edge");
    assert!(interact::dump_json("KeyboardLayout", (0.0, 0.0)).len() > 0);
    // typing into the dropdown's type-ahead still selects (focus 0)
    let mut t = state("us");
    t.type_text("deu");
    assert_eq!(t.keyboard_search, "deu");
}

#[test]
fn bl4815_test_field_shows_readable_confirmation_once_something_is_typed() {
    let mut s = state("us");
    s.focus = 1;
    let l = lay();
    let msg = "Characters appear as expected on the chosen layout.";
    // nothing typed yet: the ok colour paints no confirmation line under the field
    let before = frame(&s);
    let theme0 = Theme::dark();
    let ok0 = theme0.token("success").unwrap_or(theme0.ok);
    let base0 = l.test.1 + l.test.3 as i32 + 4;
    assert!(!(base0..base0 + 18).any(|y| (l.test.0..l.test.0 + 400).any(|x| near(px(&before, x, y), ok0, 6))), "no confirmation before anything is typed");
    // type through the chosen layout: the confirmation is drawn and recorded
    assert!(s.key_event(16, true));
    s.key_event(16, false);
    assert_eq!(s.keyboard_test, "q", "the test field types through the chosen layout");
    let after = frame(&s);
    let base = l.test.1 + l.test.3 as i32 + 4;
    // the ok-coloured confirmation line sits under the field
    let theme = Theme::dark();
    let ok = theme.token("success").unwrap_or(theme.ok);
    let found = (base..base + 18).any(|y| (l.test.0..l.test.0 + 400).any(|x| near(px(&after, x, y), ok, 6)));
    assert!(found, "BL4815: the confirmation line paints in the ok colour under the test field");
    let json = interact::dump_json("KeyboardLayout", (0.0, 0.0));
    assert!(json.contains(msg), "BL4815: the confirmation is readable in the a11y tree: {json}");
}
