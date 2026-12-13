//! Measure real capture overlay pixels, not registry constants.
use super::capture_ui::{draw_pick_overlay, draw_thumb, draw_toolbar};
use crate::{
    capture::{Bar, CaptureMode, Thumb},
    state::{CompositorState, OutputConfig},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn state(scale: u32, reduced: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (960 * scale, 540 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.display_modes.reduced_motion = reduced;
    s.active_theme.motion.reduce_motion = false;
    s.display_modes.reduced_transparency = true;
    // BL1791/BL5308: initialize user_count to match what reset() sets via system_roster(),
    // so lock_switch::visible() returns the same value before and after reset.
    s.lock_prompt.user_count = crate::session::user_picker::system_roster().len();
    s.capture.toolbar = true;
    s.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    s
}
fn background(w: u32, h: u32) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| [40 + (i % 97) as u8, 70, 120, 255])
        .collect()
}
pub(super) fn save(name: &str, w: u32, h: u32, px: &[u8]) {
    let Ok(root) = std::env::var("SANKASI_BL1368_EVIDENCE_DIR") else {
        return;
    };
    std::fs::create_dir_all(&root).unwrap();
    image::save_buffer(
        std::path::Path::new(&root).join(name),
        px,
        w,
        h,
        image::ColorType::Rgba8,
    )
    .unwrap();
}
#[test]
fn bl1368_capture_toolbar_and_picker_first_pixels_equal_settled_with_reduced_motion() {
    for scale in [1, 2] {
        for reduced in [false, true] {
            let mut s = state(scale, reduced);
            let (w, h) = s.output.physical_size;
            for picker in [false, true] {
                let now = Instant::now();
                let make = |s: &mut CompositorState, fresh: bool| {
                    let mut pixels = background(w, h);
                    let at = if fresh {
                        Instant::now() + Duration::from_secs(5)
                    } else {
                        now - Duration::from_secs(2)
                    };
                    s.capture.toolbar_at = Some(at);
                    s.capture.bar = Some(if picker {
                        Bar::Pick {
                            mode: CaptureMode::Region,
                            at,
                        }
                    } else {
                        Bar::Ask {
                            delay: 0,
                            at,
                            record: None,
                        }
                    });
                    assert!(if picker {
                        draw_pick_overlay(&mut pixels, w, h, scale, s)
                    } else {
                        draw_toolbar(&mut pixels, w, h, scale, s)
                    });
                    pixels
                };
                let early = make(&mut s, true);
                let final_frame = make(&mut s, false);
                assert!(
                    final_frame != background(w, h),
                    "must actually draw an overlay"
                );
                if reduced {
                    assert!(early == final_frame, "first rendered frame must already be final: scale={scale}, picker={picker}");
                } else {
                    assert!(early != final_frame, "normal path must still animate");
                }
                save(
                    &format!(
                        "capture-{}-{scale}x-first-reduced-{reduced}.png",
                        if picker { "picker" } else { "toolbar" }
                    ),
                    w,
                    h,
                    &early,
                );
                save(
                    &format!(
                        "capture-{}-{scale}x-final-reduced-{reduced}.png",
                        if picker { "picker" } else { "toolbar" }
                    ),
                    w,
                    h,
                    &final_frame,
                );
            }
        }
    }
}
#[test]
fn bl1368_capture_thumbnail_reduced_entrance_and_dismissal_are_rendered_endpoints() {
    let mut s = state(1, true);
    s.capture.bar = None;
    s.capture.thumb = Some(Thumb {
        path: "/tmp/bl1368.png".into(),
        name: "Capture.png".into(),
        size: (24, 16),
        preview: Arc::new(vec![180; 24 * 16 * 4]),
        pw: 24,
        ph: 16,
        at: Instant::now() + Duration::from_secs(5),
        hover_at: None,
        closing: None,
        copied_at: None,
        video: false,
        full: None,
    });
    let (w, h) = s.output.physical_size;
    let render = |s: &CompositorState| {
        let mut px = background(w, h);
        assert!(draw_thumb(&mut px, w, h, 1, s));
        px
    };
    let first = render(&s);
    s.capture.thumb.as_mut().unwrap().at = Instant::now() - Duration::from_secs(2);
    let settled = render(&s);
    assert!(
        first == settled,
        "reduced thumbnail must not fade into view"
    );
    assert!(first != background(w, h));
    s.capture.thumb.as_mut().unwrap().closing = Some(Instant::now());
    let closed = render(&s);
    assert!(
        closed == background(w, h),
        "dismiss must leave no fading thumbnail on its first frame"
    );
    save("thumbnail-reduced-first.png", w, h, &first);
    save("thumbnail-reduced-dismissed.png", w, h, &closed);
}

#[test]
fn bl1368_ai_pointer_moves_to_its_real_endpoint_without_ripple_or_fade() {
    let now_ns = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    };
    let mut s = state(1, true);
    let (w, h) = s.output.physical_size;
    s.capture.toolbar = false;
    s.capture.bar = None;
    s.ai_pointer = Some((20, 20));
    s.ai_pointer_target = Some((320, 240));
    s.ai_pointer_anim_start_ns = Some(now_ns());
    s.ai_last_action_ns = Some(now_ns());
    s.tick_ai_pointer_animation();
    assert_eq!(
        s.ai_pointer,
        Some((320, 240)),
        "the first real tick must finish the glide"
    );
    assert!(s.ai_pointer_target.is_none());
    let render = |s: &CompositorState| {
        let mut px = background(w, h);
        super::draw_ai_pointer_overlay_pub(&mut px, w, h, 1., s);
        px
    };
    let steady = render(&s);
    save("ai-pointer-reduced-endpoint.png", w, h, &steady);
    assert!(steady != background(w, h), "must really draw the pointer");
    s.ai_click_ripple = Some((320, 240, now_ns() - 200_000_000));
    assert!(
        render(&s) == steady,
        "reduced output must not expand a click ripple"
    );
    s.display_modes.reduced_motion = false;
    assert!(
        render(&s) != steady,
        "normal click feedback still draws its ring"
    );
    s.display_modes.reduced_motion = true;
    s.ai_last_action_ns = Some(now_ns() - 3_100_000_000);
    assert!(
        render(&s) == background(w, h),
        "hold expiry removes the overlay instead of fading for another second"
    );
    s.tick_ai_pointer_animation();
    s.display_modes.reduced_motion = false;
    assert!(
        s.ai_pointer.is_none(),
        "expired reduced output cannot replay its old fade"
    );
}

#[test]
fn bl1368_lock_card_first_reduced_frame_matches_the_finished_card() {
    // BL9023: the wallpaper and the account picture come from HOME, which other tests rewrite in parallel: hold it for both frames
    let _home = crate::home_guard();
    let mut s = state(1, true);
    let (w, h) = s.output.physical_size;
    let settled = super::lock_frame(&s, w, h, 1);
    s.lock_prompt.reset();
    let first = super::lock_frame(&s, w, h, 1);
    // Ignore the wall clock outside the card. The actual credential card's
    // first painted pixels must be exactly its settled pixels.
    for y in h / 2 - 62..h.min(h / 2 + 262) {
        let a = ((y * w + w / 2 - 170) * 4) as usize;
        let b = a + 340 * 4;
        let dx = first[a..b].iter().zip(&settled[a..b]).position(|(p, q)| p != q);
        assert!(
            dx.is_none(),
            "lock card must not fade or yield NaN coverage at time zero (row {y}, col {:?}, {}x{})", dx.map(|d| d / 4), w, h
        );
    }
    assert!(first.iter().any(|v| *v != 0));
    save("lock-card-reduced-first.png", w, h, &first);
    s.lock_prompt.set_shaking(true);
    s.lock_prompt.settle_motion();
    assert!(s.lock_prompt.entering_ms().is_none());
    assert!(s.lock_prompt.shake_elapsed_ms().is_none());
    s.display_modes.reduced_motion = false;
    let toggled = super::lock_frame(&s, w, h, 1);
    for y in h / 2 - 62..h.min(h / 2 + 262) {
        let a = ((y * w + w / 2 - 170) * 4) as usize;
        let diff = (0..340 * 4).find(|i| toggled[a + i] != first[a + i]);
        assert!(diff.is_none(),
            "disabling Reduce Motion must not replay the entrance or shake (row {y}, x {:?}, {:?} vs {:?})",
            diff.map(|i| (w / 2 - 170) as usize + i / 4), diff.map(|i| first[a + i]), diff.map(|i| toggled[a + i]));
    }
}
