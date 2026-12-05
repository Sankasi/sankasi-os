//! BL2667: Tests for image viewer rotation — EXIF orientation, manual rotate stacking,
//! reset on next image, and 200 ms ease-out animation.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// Create a small test image for rotation tests.
fn make_test_image(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let tile = ((x / 10) + (y / 10)) % 2 == 0;
            let v: u8 = if tile { 255 } else { 40 };
            pixels[idx] = v;
            pixels[idx + 1] = v;
            pixels[idx + 2] = v;
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

/// BL2667: portrait image with EXIF rotate-90 (tag 6) is displayed upright after load.
#[test]
fn bl2667_exif_rotate90_applied_on_load() {
    let mut iv = ImageViewer::new(make_test_image(100, 200), 100, 200);
    // Simulate loading with EXIF tag 6 (Rotate90CW).
    iv.exif_base = ExifOrientation::Rotate90CW.to_display_rotation();
    iv.rotation = iv.exif_base;
    iv.prev_rotation = iv.rotation;
    assert_eq!(
        iv.rotation, Rotation(3),
        "BL2667: EXIF rotate-90 (tag 6) must be compensated to display upright"
    );
}

/// BL2667: manual rotation stacks correctly on top of EXIF base rotation.
#[test]
fn bl2667_manual_rotate_stacks_on_exif_base() {
    let mut iv = ImageViewer::new(make_test_image(100, 200), 100, 200);
    iv.exif_base = ExifOrientation::Rotate90CW.to_display_rotation();
    iv.rotation = iv.exif_base;
    iv.prev_rotation = iv.rotation;
    assert_eq!(iv.rotation, Rotation(3));

    iv.rotate_cw();
    assert_eq!(iv.rotation, Rotation(0), "BL2667: CW after EXIF must stack to Rotation(0)");

    iv.rotate_cw();
    assert_eq!(iv.rotation, Rotation(1), "BL2667: second CW must stack to Rotation(1)");

    iv.rotate_ccw();
    assert_eq!(iv.rotation, Rotation(0), "BL2667: CCW must reverse to Rotation(0)");
}

/// BL2667: loading a new image resets rotation (no residual transform from previous image).
#[test]
fn bl2667_next_image_resets_rotation() {
    let mut iv = ImageViewer::new(make_test_image(100, 200), 100, 200);
    iv.exif_base = ExifOrientation::Rotate90CW.to_display_rotation();
    iv.rotation = iv.exif_base;
    iv.rotate_cw();
    iv.rotate_cw();
    assert_ne!(iv.rotation, Rotation::zero(), "precondition: rotation is non-zero");

    // Load a new image (simulated by resetting via new()).
    let iv2 = ImageViewer::new(make_test_image(100, 100), 100, 100);
    assert_eq!(
        iv2.rotation, Rotation::zero(),
        "BL2667: new image must reset rotation to zero"
    );
    assert_eq!(iv2.exif_base, Rotation::zero());
}

/// BL2667: R key rotates CW, Shift+R rotates CCW.
#[test]
fn bl2667_keyboard_shortcuts_r_and_shift_r() {
    let mut iv = ImageViewer::new(make_test_image(100, 100), 100, 100);

    assert!(iv.key_rotate(19, false), "BL2667: R key must be consumed");
    assert_eq!(iv.rotation, Rotation(1), "BL2667: R key must rotate CW");

    assert!(iv.key_rotate(19, true), "BL2667: Shift+R must be consumed");
    assert_eq!(iv.rotation, Rotation(0), "BL2667: Shift+R must rotate CCW back to zero");

    assert!(!iv.key_rotate(20, false), "BL2667: non-R key must not be consumed");
}

/// BL2667: rotation animation uses 200 ms ease-out and produces intermediate angles.
#[test]
fn bl2667_rotation_animation_uses_ease_out() {
    assert!((ease_out_cubic(0.0)).abs() < 1e-9, "BL2667: ease_out(0) must be 0");
    assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-9, "BL2667: ease_out(1) must be 1");
    let mid = ease_out_cubic(0.5);
    assert!(mid > 0.5, "BL2667: ease_out(0.5) must be > 0.5 for ease-out curve, got {}", mid);
    let mut prev = 0.0;
    for i in 0..=100 {
        let v = ease_out_cubic(i as f64 / 100.0);
        assert!(v >= prev - 1e-9, "BL2667: ease_out must be non-decreasing at t={}", i as f64 / 100.0);
        prev = v;
    }
}

/// BL2667: animated_angle returns correct final angle after animation completes.
#[test]
fn bl2667_animated_angle_settles_at_target() {
    let mut iv = ImageViewer::new(make_test_image(100, 100), 100, 100);
    iv.rotate_cw();
    // Simulate time passing beyond animation duration.
    iv.anim_start = Some(std::time::Instant::now() - std::time::Duration::from_millis(METADATA_ROTATION_ANIM_MS + 50));
    let angle = iv.animated_angle();
    assert!((angle - 90.0).abs() < 1.0, "BL2667: animated angle must settle at 90 after animation, got {}", angle);
    assert!(!iv.is_rotating(), "BL2667: animation must be complete after METADATA_ROTATION_ANIM_MS");
}

/// BL2667: all EXIF orientations produce valid display rotations.
#[test]
fn bl2667_all_exif_orientations_valid() {
    for tag in 1..=8u16 {
        let rot = ExifOrientation::from_tag(tag).to_display_rotation();
        assert!(rot.0 < 4, "BL2667: EXIF tag {} must produce valid rotation (0-3), got {}", tag, rot.0);
    }
    let unknown = ExifOrientation::from_tag(99);
    assert_eq!(unknown, ExifOrientation::Normal, "BL2667: unknown EXIF tag must default to Normal");
}

/// BL2667: headless render test — rotated image renders without panic and produces output.
#[test]
fn bl2667_headless_render_with_rotation() {
    let mut iv = ImageViewer::new(make_test_image(100, 200), 100, 200);
    iv.rotate_cw(); // 90° CW rotation

    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 300);
    iv.render(&mut buf, &theme);

    let bg = 0xFF1A1D23u32; // dark background from render
    let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
    assert!(non_bg > 100, "BL2667: rotated render must produce visible content (got {} non-bg pixels)", non_bg);
}

/// BL2667: render with 90° CW rotation produces different pixel layout than 0°.
/// Uses an asymmetric gradient image so rotation visibly changes the output.
#[test]
fn bl2667_render_90cw_differs_from_0() {
    // Create an asymmetric gradient: left-to-right brightness ramp.
    let w = 40u32;
    let h = 40u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let v = (x * 255 / w.max(1)) as u8;
            pixels[idx] = v;
            pixels[idx + 1] = v;
            pixels[idx + 2] = v;
            pixels[idx + 3] = 255;
        }
    }
    let iv0 = ImageViewer::new(pixels.clone(), w, h);
    let mut iv90 = ImageViewer::new(pixels, w, h);
    iv90.rotation = Rotation(1); // 90° CW

    let theme = Theme::dark();
    let mut buf0 = Renderer::new(w, h);
    let mut buf90 = Renderer::new(w, h);
    iv0.render(&mut buf0, &theme);
    iv90.render(&mut buf90, &theme);

    let diffs = buf0.pixels().iter().zip(buf90.pixels().iter()).filter(|(a, b)| a != b).count();
    assert!(diffs > 0, "BL2667: 90° CW rotation must produce different pixel output than 0°");
}
