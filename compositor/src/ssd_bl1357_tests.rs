use super::*;

#[test]
fn bl1357_real_titlebar_image_and_dispatch_have_three_distinct_28px_targets() {
    let previous = TEST_LEFT.with(|v| v.get());
    for left in [true, false] {
        TEST_LEFT.with(|v| v.set(Some(left)));
        for dark in [true, false] {
            let (mut state, id) = tests::test_state_with_window(true);
            let ws = state.windows.get_mut(&id).unwrap();
            ws.unified_title = Some(96);
            let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), dark);
            for scale in [1, 2] {
                let (zone, pixels, width, height) =
                    crate::shell::unified_controls_image(ws, scale, &look).unwrap();
                assert!(!pixels.is_empty());
                let row = 14 * scale;
                // Find the three visible discs in the real frame and use their measured centres
                // to scan the compositor's actual pointer dispatch, not the rectangle constants.
                let mut spans = Vec::new();
                let mut start = None;
                for x in 0..=width {
                    let ink = x < width && pixels[((row * width + x) * 4 + 3) as usize] > 16;
                    match (start, ink) {
                        (None, true) => start = Some(x),
                        (Some(a), false) => {
                            spans.push((a, x));
                            start = None;
                        }
                        _ => {}
                    }
                }
                assert_eq!(spans.len(), 3);
                if left {
                    assert_eq!(spans[0].0, 8 * scale, "visible left padding is preserved");
                }
                for (a, b) in spans {
                    assert_eq!(b - a, 12 * scale, "visible disc size is preserved");
                    let cx = zone.x + ((a + b) / 2 / scale) as i32;
                    let cy = zone.y + 14;
                    let action = hit_test_button(ws, cx, cy).unwrap();
                    let xs = (zone.x..zone.x + width as i32 / scale as i32)
                        .filter(|x| hit_test_button(ws, *x, cy) == Some(action))
                        .count();
                    let ys = (zone.y..zone.y + height as i32 / scale as i32)
                        .filter(|y| hit_test_button(ws, cx, *y) == Some(action))
                        .count();
                    assert!(
                        xs >= 28 && ys >= 28,
                        "left={left} scale={scale}: painted control dispatches over only {xs}x{ys}"
                    );
                }
            }
        }
    }
    TEST_LEFT.with(|v| v.set(previous));
}
