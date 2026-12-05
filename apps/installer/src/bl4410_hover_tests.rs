//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): on every installer step each control (buttons, cards, rows, switches,
//! links; not the text fields, the map or the language rows, which have their own feedback) shows a hover with the pointer over it
//! (Reduce motion: at once), and the pointer away restores the frame.
use crate::interact;
use crate::state::{InstallerState, Step};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::WindowEvent;
use sankasi_ui::theme::Theme;

#[test]
fn bl4410_every_installer_control_shows_a_hover_on_every_step() {
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let (w, h) = (1024u32, 768u32);
    let steps = [
        Step::Intro, Step::Welcome, Step::DiskSelect, Step::PartitionMode, Step::ConfirmErase, Step::InstallAlongside, Step::LuksPassphrase,
        Step::ManualPartition, Step::UserSetup, Step::Privacy, Step::KeyboardLayout, Step::Timezone, Step::Network, Step::Summary, Step::Done,
    ];
    let mut font = FontCache::new(13.0);
    let (mut total, mut dead) = (0, Vec::new());
    for step in steps {
        let mut state = InstallerState::new(true);
        state.step = step;
        let draw = |font: &mut FontCache, at: Option<(i32, i32)>| {
            sankasi_toolkit::hover::reset();
            let mut buf = Renderer::new(w, h);
            if let Some((x, y)) = at {
                buf.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
            }
            crate::draw_frame(&mut buf, &theme, font, &state);
            buf
        };
        let rest = draw(&mut font, None);
        let rects = interact::hover_rects();
        let holds = |o: &(i32, i32, i32, i32), i: &(i32, i32, i32, i32)| o != i && i.0 >= o.0 && i.1 >= o.1 && i.0 + i.2 <= o.0 + o.2 && i.1 + i.3 <= o.1 + o.3;
        for r in rects.iter().filter(|r| (r.2 as i64) * (r.3 as i64) <= sankasi_toolkit::hover::CONTROL_MAX_AREA && !rects.iter().any(|i| holds(r, i))) {
            let &(x, y, rw, rh) = r;
            if rw <= 0 || rh <= 0 || x < 0 || y < 0 || x + rw > w as i32 || y + rh > h as i32 {
                continue;
            }
            total += 1;
            let img = draw(&mut font, Some((x + rw / 2, y + rh / 2)));
            let changed = (y..y + rh).any(|yy| (x..x + rw).any(|xx| img.pixels()[(yy as u32 * w + xx as u32) as usize] != rest.pixels()[(yy as u32 * w + xx as u32) as usize]));
            if !changed {
                dead.push((format!("{step:?}"), *r));
            }
        }
        // the pointer away restores the frame exactly
        let again = draw(&mut font, None);
        assert!(again.pixels() == rest.pixels(), "{step:?}: the pointer leaving restores the frame");
    }
    eprintln!("BL4410 installer: total={total} dead={dead:?}");
    assert!(total >= 20, "the installer steps drew their controls: {total}");
    assert!(dead.is_empty(), "{} of {total} installer controls show no hover: {dead:?}", dead.len());
}
