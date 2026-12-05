//! BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control Files registers reacts to the pointer: with the pointer at the
//! centre of each visible registered control (the renderer's pointer, Reduce motion), its rectangle differs from the frame with the pointer away.
use super::*;
use sankasi_toolkit::window::WindowEvent;

#[test]
fn bl4410_every_visible_files_control_reacts_to_the_pointer() {
    let dir = std::env::temp_dir().join(format!("sk-bl4410f-{}", std::process::id()));
    for d in ["Documents", "Downloads", "dev"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for f in ["a1.out", "notes.md", "report.pdf"] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let (w, h) = (1280u32, 800u32);
    layout::reset_sidebar_w();
    let mut model = FileModel::new();
    model.navigate_to(dir.to_str().unwrap());
    let draw = |at: Option<(i32, i32)>| {
        sankasi_toolkit::hover::reset();
        let mut img = Renderer::new(w, h);
        if let Some((x, y)) = at {
            img.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        draw_frame(&mut img, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
        img
    };
    let rest = draw(None);
    let mut seen = std::collections::HashSet::new();
    let (mut total, mut dead) = (0, Vec::new());
    for hit in controls::all() {
        let (x, y, hw, hh) = (hit.x, hit.y, hit.w as i32, hit.h as i32);
        if hw <= 0 || hh <= 0 || x < 0 || y < 0 || x + hw > w as i32 || y + hh > h as i32 || !seen.insert((x, y, hw, hh)) {
            continue;
        }
        total += 1;
        let img = draw(Some((x + hw / 2, y + hh / 2)));
        let changed = (y..y + hh).any(|yy| (x..x + hw).any(|xx| {
            let k = (yy as u32 * w + xx as u32) as usize;
            img.pixels()[k] != rest.pixels()[k]
        }));
        if !changed {
            dead.push(format!("{:?}", hit.act));
        }
    }
    assert!(total > 20, "Files registered its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} visible controls show no hover: {:?}", dead.len(), &dead[..dead.len().min(12)]);
}
