//! The compositor draws the pointer from the Sankasi cursor theme: the GPU layer image, the CPU frame and the damage box agree,
//! the size (24 / 48) and the output scale apply live, the busy and client shapes are the theme's, and the vector arrow is
//! still there when the theme is off.

use super::*;

/// Skip, saying why, when the cursor theme is not installed on this machine.
macro_rules! skip_without_theme {
    () => {
        if crate::seat::themed::theme_missing() {
            eprintln!("skipped: the Sankasi cursor theme is not installed here (its cursors/ come from tools/icons/gen_cursors.py or the deb)");
            return;
        }
    };
}
use crate::seat::themed::{self, Shape};

fn on() -> std::sync::MutexGuard<'static, ()> {
    let g = themed::test_guard();
    themed::reset_for_test();
    themed::set_enabled(true);
    g
}

fn solid(img: &[u8]) -> usize {
    img.chunks_exact(4).filter(|p| p[3] > 128).count()
}

#[test]
fn the_gpu_image_is_the_themed_arrow_at_24_and_48_and_the_tip_stays_put() {
    skip_without_theme!();
    let _g = on();
    let (at24, img24, w24, h24) = cursor_image_sized((200.0, 100.0), 1, false, 24);
    let (at48, img48, w48, h48) = cursor_image_sized((200.0, 100.0), 1, false, 48);
    assert_eq!((w24, h24), (24, 24));
    assert_eq!((w48, h48), (48, 48));
    assert!(solid(&img48) > 3 * solid(&img24), "twice the size has about four times the ink: {} vs {}", solid(&img24), solid(&img48));
    // the tip (hot spot) is at the same screen point at both sizes
    for (size, at) in [(24u32, at24), (48, at48)] {
        let sp = themed::current_sprite(size, 1.0, false).unwrap();
        assert_eq!((at.0 + sp.xhot, at.1 + sp.yhot), (200, 100), "tip of the {size} px arrow");
    }
}

#[test]
fn scale_two_draws_the_pointer_at_double_the_pixels() {
    skip_without_theme!();
    let _g = on();
    let (_, _, w1, _) = cursor_image_sized((10.0, 10.0), 1, false, 24);
    let (_, _, w2, _) = cursor_image_sized((10.0, 10.0), 2, false, 24);
    assert_eq!((w1, w2), (24, 48));
}

#[test]
fn the_cpu_frame_and_the_damage_box_agree_with_the_gpu_image() {
    let _g = on();
    crate::seat::cursor::set_current_size(48);
    let (w, h) = (300u32, 200u32);
    let mut frame = vec![0u8; (w * h * 4) as usize];
    draw_cursor_vector(&mut frame, w, h, 100.0, 60.0, 1.0);
    let (at, img, iw, ih) = cursor_image_sized((100.0, 60.0), 1, false, 48);
    // the same pixels as the layer image, laid over the frame
    let mut expect = vec![0u8; (w * h * 4) as usize];
    themed::blit_over(&mut expect, w, h, at, &img, iw, ih);
    assert_eq!(frame, expect);
    // everything it touched is inside the damage box
    let r = cursor_rect(100.0, 60.0, 1, w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            if frame[((y * w + x) * 4 + 3) as usize] != 0 {
                assert!(
                    (x as i32) >= r.x && (x as i32) < r.x + r.width as i32 && (y as i32) >= r.y && (y as i32) < r.y + r.height as i32,
                    "pixel {x},{y} outside {r:?}"
                );
            }
        }
    }
    crate::seat::cursor::set_current_size(24);
}

#[test]
fn startup_feedback_shows_the_progress_pointer_and_a_client_shape_its_own() {
    skip_without_theme!();
    let _g = on();
    let (_, arrow, _, _) = cursor_image_sized((50.0, 50.0), 1, false, 32);
    let (_, busy, _, _) = cursor_image_sized((50.0, 50.0), 1, true, 32);
    assert_ne!(arrow, busy, "progress is not the arrow");
    themed::set_client_shape(Shape::Named("text".into()));
    let (_, text, _, _) = cursor_image_sized((50.0, 50.0), 1, false, 32);
    assert_ne!(arrow, text, "the I-beam is not the arrow");
    themed::set_client_shape(Shape::Hidden);
    let (_, hidden, hw, hh) = cursor_image_sized((50.0, 50.0), 1, false, 32);
    assert_eq!((hw, hh, solid(&hidden)), (1, 1, 0), "a hidden pointer is one empty pixel");
    let mut frame = vec![0u8; 40 * 40 * 4];
    draw_cursor_vector(&mut frame, 40, 40, 10.0, 10.0, 1.0);
    assert!(frame.iter().all(|&b| b == 0), "nothing drawn on the CPU frame either");
}

/// BL10008 (VERIFY FAIL of BL9953): over a window's resize rim the pointer the compositor draws — the GPU layer image
/// (`cursor_image_sized`) and the CPU frame (`draw_cursor_vector`) — is the rim's double arrow even when the client
/// (Xwayland) set a bitmap pointer: the client's leftover arrow is gone from every edge and corner.
#[test]
fn bl10008_over_the_rim_the_drawn_pointer_is_the_resize_arrow_not_the_clients_bitmap() {
    skip_without_theme!();
    let _g = on();
    crate::seat::cursor::set_current_size(24);
    // the client's bitmap pointer, as Xwayland always sets one
    themed::set_client_shape(Shape::Surface(
        Arc::new(themed::Sprite { rgba: vec![255, 0, 0, 255].repeat(16 * 32), w: 16, h: 32, xhot: 0, yhot: 0, delay_ms: 0 }),
        1,
    ));
    // outside the rim: the client's bitmap, its own size
    themed::set_rim_shape(None);
    let (at_b, img_b, wb, hb) = cursor_image_sized((200.0, 100.0), 1, false, 24);
    assert_eq!((wb, hb), (16, 32), "the client's bitmap at its own size");
    assert_eq!((at_b.0, at_b.1), (200, 100), "its tip on the pointer");
    // over the rim: the resize double arrow (the input handler's answer for a left/right edge)
    themed::set_rim_shape(Some("ew-resize"));
    let (at, img, w, h) = cursor_image_sized((200.0, 100.0), 1, false, 24);
    assert_eq!((w, h), (24, 24), "the themed pointer, not the client's 16x32 bitmap");
    let s = themed::current_sprite(24, 1.0, false).unwrap();
    assert_eq!((at.0 + s.xhot, at.1 + s.yhot), (200, 100), "the arrow's tip on the pointer");
    assert_ne!(img, img_b, "not the leftover client bitmap");
    assert!(solid(&img) > 0);
    // the CPU frame and the damage box agree with the GPU layer image
    let (fw, fh) = (300u32, 200u32);
    let mut frame = vec![0u8; (fw * fh * 4) as usize];
    draw_cursor_vector(&mut frame, fw, fh, 100.0, 60.0, 1.0);
    let (at2, img2, w2, h2) = cursor_image_sized((100.0, 60.0), 1, false, 24);
    let mut expect = vec![0u8; (fw * fh * 4) as usize];
    themed::blit_over(&mut expect, fw, fh, at2, &img2, w2, h2);
    assert_eq!(frame, expect, "the CPU frame draws the rim arrow too");
    assert_eq!(img.len(), img2.len());
    assert_eq!(img, img2, "the layer image and the CPU frame draw the same pointer");
    // leaving the rim: the client's bitmap again
    themed::set_rim_shape(None);
    let (_, back, _, _) = cursor_image_sized((200.0, 100.0), 1, false, 24);
    assert_eq!(back, img_b);
    themed::set_client_shape(Shape::Default);
    crate::seat::cursor::set_current_size(24);
}

#[test]
fn the_vector_arrow_is_still_there_when_the_theme_is_off() {
    let _g = on();
    themed::set_enabled(false);
    let (_, vec_img, w, h) = cursor_image_sized((50.0, 50.0), 1, false, 24);
    assert_eq!((w, h), (14 * 1 + 5, 21 * 1 + 5), "the old vector box");
    assert!(solid(&vec_img) > 20);
}

#[test]
fn the_pointer_follows_the_appearance_live() {
    skip_without_theme!();
    let _g = on();
    themed::set_appearance_dark(false);
    let (_, light, _, _) = cursor_image_sized((50.0, 50.0), 1, false, 48);
    themed::set_appearance_dark(true);
    let (_, dark, _, _) = cursor_image_sized((50.0, 50.0), 1, false, 48);
    assert_ne!(light, dark, "Sankasi for light, Sankasi-Dark for dark");
}
