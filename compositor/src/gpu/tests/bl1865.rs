//! BL1865: the shadow of an elevation token is built once into a cached profile texture and reused every frame; it is built again only
//! when the token or the size changes.
use super::*;

#[test]
#[serial_test::serial(gpu)]
fn bl1865_a_stationary_shadow_is_built_once_and_only_a_token_or_size_change_builds_again() {
    let (w, h) = (960u32, 700u32);
    let mut g = gpu(w, h).expect("BL1865 needs surfaceless EGL");
    let tint = [0u8, 0, 0];
    let popover = Rect { x: 300, y: 100, width: 320, height: 400 };
    let part = Rect { x: 0, y: 0, width: w, height: h };
    let e2 = crate::shell::elevation_layers_for(2, true);
    let e3 = crate::shell::elevation_layers_for(3, true);
    let mut draw = |g: &mut GpuCompositor, frame: Rect, layers: &[(f64, f64, f64)]| {
        let gl = &g.ctx.gl;
        g.scene.draw_shadow_part(gl, frame, 12.0, layers, tint, 1, part, (w, h), 1.0).unwrap();
    };
    for _ in 0..120 {
        draw(&mut g, popover, e2);
    }
    assert_eq!(g.scene.shadow_builds, (1, e2.len() as u64), "120 frames of a stationary popover: one build, one per shadow layer");
    draw(&mut g, popover, e3);
    assert_eq!(g.scene.shadow_builds.0, 2, "a new elevation token builds once more");
    for _ in 0..30 {
        draw(&mut g, popover, e3);
    }
    assert_eq!(g.scene.shadow_builds.0, 2);
    // BL1984: a size inside the same size class (400 to 464 px, both in the 512 class) shares the texture; a size past the class boundary
    // builds once more (this assertion said "a new size" built once more before the profile became the size-independent edge term)
    draw(&mut g, Rect { width: popover.width + 64, ..popover }, e3);
    assert_eq!(g.scene.shadow_builds.0, 2, "a size inside the class builds nothing");
    draw(&mut g, Rect { width: popover.width + 200, height: popover.height + 200, ..popover }, e3);
    assert_eq!(g.scene.shadow_builds.0, 3, "a new size class builds once more");
}
