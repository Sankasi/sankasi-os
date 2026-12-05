//! Pin the native bar's actual highlight animator and button-state painter to §4.
use sankasi_top_bar_native::{glyphs, motion};
use std::time::{Duration, Instant};

fn painted_hover(amount: f64) -> Vec<u8> {
    let mut image = tiny_skia::Pixmap::new(64, 32).unwrap();
    glyphs::draw_button_states(
        &mut image,
        8.0,
        2.0,
        28.0,
        28.0,
        motion::button_state(amount, 0.0, false),
        [30, 80, 120],
        [120, 50, 80],
        [20, 100, 200],
        1.0,
    );
    image.data().to_vec()
}

#[test]
fn bl1287_native_hover_fill_reaches_its_exact_endpoint_at_140ms() {
    let start = Instant::now();
    let mut fade = motion::HighlightTransition::settled(false, start);
    fade.retarget(true, start, false);
    let idle = painted_hover(0.0);
    let full = painted_hover(1.0);
    assert_ne!(idle, full, "the production painter must paint a hover fill");
    assert_eq!(painted_hover(fade.frame_value(start, false)), idle);
    for ms in [35, 70, 105] {
        let now = start + Duration::from_millis(ms);
        let value = fade.frame_value(now, false);
        let expected = motion::standard_ease(ms as f64 / 140.0);
        assert!(
            (value - expected).abs() < 1e-9,
            "140ms standard curve at {ms}ms"
        );
        let image = painted_hover(value);
        assert_ne!(image, idle);
        assert_ne!(image, full);
        let centre_alpha = image[((16 * 64 + 22) * 4 + 3) as usize];
        assert!((centre_alpha as f64 - expected * 255.0).abs() <= 1.0);
    }
    assert!(fade.active(start + Duration::from_millis(139), false));
    let end = start + Duration::from_millis(140);
    assert!(!fade.active(end, false), "200ms must not delay completion");
    assert_eq!(fade.frame_value(end, false), 1.0);
    assert_eq!(painted_hover(fade.value(end, false)), full);
    assert!(
        !fade.needs_frame(end, false),
        "idle after painting the endpoint"
    );
    assert_eq!(
        painted_hover(fade.frame_value(start + Duration::from_millis(200), false)),
        full
    );

    fade.retarget(false, end, false);
    let leaving = end + Duration::from_millis(70);
    assert_eq!(
        painted_hover(fade.value(leaving, false)),
        painted_hover(1.0 - motion::standard_ease(0.5))
    );
    let gone = end + Duration::from_millis(140);
    assert_eq!(fade.frame_value(gone, false), 0.0);
    assert_eq!(painted_hover(fade.value(gone, false)), idle);
    assert!(!fade.needs_frame(gone, false));
}

#[test]
fn bl1287_reversal_gets_140ms_and_reduced_motion_paints_immediately() {
    let start = Instant::now();
    let mut fade = motion::HighlightTransition::settled(false, start);
    fade.retarget(true, start, false);
    let reverse = start + Duration::from_millis(45);
    let before = fade.frame_value(reverse, false);
    fade.retarget(false, reverse, false);
    assert_eq!(
        painted_hover(fade.frame_value(reverse, false)),
        painted_hover(before)
    );
    let halfway = reverse + Duration::from_millis(70);
    assert!(
        (fade.value(halfway, false) - before * (1.0 - motion::standard_ease(0.5))).abs() < 1e-9
    );
    assert!(fade.active(reverse + Duration::from_millis(139), false));
    let end = reverse + Duration::from_millis(140);
    assert_eq!(
        painted_hover(fade.frame_value(end, false)),
        painted_hover(0.0)
    );
    assert!(!fade.needs_frame(end, false));
    for target in [true, false] {
        fade.retarget(target, end, true);
        assert_eq!(
            painted_hover(fade.frame_value(end, true)),
            painted_hover(target as u8 as f64)
        );
        assert!(!fade.needs_frame(end, true));
    }
}
