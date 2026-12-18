use super::*;

/// BL1688: close/minimise/maximise disc centres are one centre step apart in the real painted frame at scale 1 and 2,
/// the cluster rectangle is exactly the three hit targets, and pointer drags never start inside it.
/// BL5292 (loop #99, review 2026-12-17-0226): BL9984 (owner, 16 Dec) moved the cluster to the macOS metrics —
/// 12 px discs, 8 px gap, MACOS_BTN_STEP = 20 px centre-to-centre — and look-and-feel.md §3.1 now documents that
/// treatment; this test followed the discs from 28 px to the step constant.
#[test]
fn bl1688_traffic_light_centres_are_one_step_apart_and_cluster_is_reserved() {
    let previous = TEST_LEFT.with(|v| v.get());
    for left in [true, false] {
        TEST_LEFT.with(|v| v.set(Some(left)));
        let (mut state, id) = tests::test_state_with_window(true);
        let ws = state.windows.get_mut(&id).unwrap();
        ws.unified_title = Some(96);
        let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), true);
        for scale in [1u32, 2] {
            let (_zone, pixels, width, _h) = crate::shell::unified_controls_image(ws, scale, &look).unwrap();
            let row = 14 * scale;
            let (mut spans, mut start) = (Vec::new(), None);
            for x in 0..=width {
                let ink = x < width && pixels[((row * width + x) * 4 + 3) as usize] > 16;
                match (start, ink) {
                    (None, true) => start = Some(x),
                    (Some(a), false) => { spans.push((a, x)); start = None; }
                    _ => {}
                }
            }
            assert_eq!(spans.len(), 3, "left={left} scale={scale}");
            let centres: Vec<u32> = spans.iter().map(|(a, b)| (a + b) / 2).collect();
            for w in centres.windows(2) {
                assert!((w[1] as i32 - w[0] as i32 - MACOS_BTN_STEP as i32 * scale as i32).abs() <= 1,
                    "left={left} scale={scale}: disc centres {centres:?} must be MACOS_BTN_STEP ({}) px apart", MACOS_BTN_STEP);
            }
        }
        let r = button_rects(ws);
        let c = button_cluster_rect(ws);
        assert_eq!(c.width, 3 * MACOS_BTN_HIT, "cluster = three hit targets, no gaps");
        assert_eq!(c.height, MACOS_BTN_HIT);
        for b in r.iter() { assert!(b.x >= c.x && b.x + b.width as i32 <= c.x + c.width as i32); }
        let mut xs: Vec<i32> = r.iter().map(|b| b.x + b.width as i32 / 2).collect();
        xs.sort();
        assert_eq!(xs[1] - xs[0], MACOS_BTN_STEP as i32);
        assert_eq!(xs[2] - xs[1], MACOS_BTN_STEP as i32);
        for x in c.x..c.x + c.width as i32 {
            assert!(!hit_test_titlebar(ws, x, c.y + 14), "left={left}: x={x} inside the cluster must not start a drag");
        }
    }
    TEST_LEFT.with(|v| v.set(previous));
}
