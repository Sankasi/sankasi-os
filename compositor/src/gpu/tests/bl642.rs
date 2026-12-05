use super::*;
use std::time::Duration;

#[test]
#[serial_test::serial(gpu)]
fn bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration_body();
}

/// BL4415 / BL4429: the same with the window acrylic on (the shipped default): the GPU and the CPU frame agree.
#[test]
#[serial_test::serial(gpu)]
fn bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl642_gpu_hover_repaints_each_pose_without_rebuilding_the_decoration_body() {
    let _home = crate::home_guard();
    let mut s = state(1280, 720);
    s.display_modes.reduced_motion = false;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (-100.0, -100.0);
    add_window(&mut s, 7, (120, 80), (260, 160), true);
    let id = crate::state::WindowId(7);
    let clock = crate::windows::motion::freeze_clock();
    let button = crate::ssd::button_rects(&s.windows[&id])[2];
    crate::windows::update_hover(&mut s, button.x + 10, button.y + 10);
    assert_eq!(s.windows[&id].hover_ms, 140);
    let mut g = gpu(1280, 720).expect("BL642 needs real headless EGL");
    g.frame(&s, true, 0).unwrap();
    let buttons = crate::ssd::button_rects(&s.windows[&id]);
    let x0 = buttons.iter().map(|r| r.x).min().unwrap() * 2;
    let y0 = buttons[0].y * 2;
    let x1 = buttons.iter().map(|r| r.x + r.width as i32).max().unwrap() * 2;
    let y1 = y0 + 40;
    let patch = |frame: &[u8]| {
        let mut pixels = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y as u32 * 1280 + x as u32) * 4) as usize;
                pixels.extend_from_slice(&frame[i..i + 3]);
            }
        }
        pixels
    };
    let first = patch(&g.read_offscreen().unwrap());
    let base = g.decos;
    let uploads = g.deco_bands;
    clock.advance(Duration::from_millis(35));
    g.frame(&s, true, 0).unwrap();
    let middle = patch(&g.read_offscreen().unwrap());
    assert_ne!(
        first, middle,
        "a stationary pointer still animates the actual GPU title-bar pixels"
    );
    assert_eq!(g.decos, base, "only the title-bar band should change");
    assert_eq!(g.deco_bands, uploads + 1);
    let cpu = patch(&capture_screenshot(&s).unwrap());
    let mismatches = middle
        .iter()
        .zip(cpu)
        .filter(|(a, b)| a.abs_diff(*b) > 3)
        .count();
    assert_eq!(
        mismatches, 0,
        "GPU hover pixels must track the CPU sample at 35 ms"
    );
    clock.advance(Duration::from_millis(105));
    g.frame(&s, true, 0).unwrap();
    let end = patch(&g.read_offscreen().unwrap());
    assert_ne!(middle, end);
    clock.advance(Duration::from_millis(60));
    g.frame(&s, true, 0).unwrap();
    assert_eq!(
        patch(&g.read_offscreen().unwrap()),
        end,
        "final cached hover image must remain stable"
    );
}
