//! BL2616 (first-boot/welcome-screen, P1): First-boot welcome screen specification.
//!
//! First-boot welcome screen displays after login on initial install only (flag file
//! /var/lib/sankasi/.welcomed absent); centred card 640 × 480 px with Sankasi wordmark,
//! "Welcome to Sankasi OS" headline (24 px weight 600), body text 15 px, and "Get Started"
//! primary button (accent fill, 40 px height, radius md); card uses material.popover
//! elevation e3 per look-and-feel.md §2.
//!
//! Test: verify card dimensions, typography sizes, button styling, flag file path,
//! and first-boot launch decision logic.

use super::{
    FIRST_BOOT_BODY_SIZE, FIRST_BOOT_BTN_H, FIRST_BOOT_BUTTON_LABEL, FIRST_BOOT_CARD_H,
    FIRST_BOOT_CARD_W, FIRST_BOOT_FLAG_FILE, FIRST_BOOT_HEADLINE, FIRST_BOOT_HEADLINE_SIZE,
    RADIUS_MD,
};

/// BL2616: first-boot card is exactly 640 × 480 px.
#[test]
fn bl2616_card_dimensions_are_640x480() {
    assert_eq!(FIRST_BOOT_CARD_W, 640, "BL2616: first-boot card width must be 640 px");
    assert_eq!(FIRST_BOOT_CARD_H, 480, "BL2616: first-boot card height must be 480 px");
}

/// BL2616: headline is "Welcome to Sankasi OS" at 24 px weight 600.
#[test]
fn bl2616_headline_text_and_size() {
    assert_eq!(FIRST_BOOT_HEADLINE, "Welcome to Sankasi OS", "BL2616: headline must be 'Welcome to Sankasi OS'");
    assert!((FIRST_BOOT_HEADLINE_SIZE - 24.0).abs() < f32::EPSILON, "BL2616: headline size must be 24 px, got {}", FIRST_BOOT_HEADLINE_SIZE);
}

/// BL2616: body text is 15 px per look-and-feel.md §0.
#[test]
fn bl2616_body_text_size_is_15px() {
    assert!((FIRST_BOOT_BODY_SIZE - 15.0).abs() < f32::EPSILON, "BL2616: body text size must be 15 px, got {}", FIRST_BOOT_BODY_SIZE);
}

/// BL2616: primary button is "Get Started" with accent fill, 40 px height, radius md.
#[test]
fn bl2616_button_label_height_and_radius() {
    assert_eq!(FIRST_BOOT_BUTTON_LABEL, "Get Started", "BL2616: button label must be 'Get Started'");
    assert_eq!(FIRST_BOOT_BTN_H, 40, "BL2616: button height must be 40 px");
    assert_eq!(RADIUS_MD, 10, "BL2616: button radius must use md token (10 px)");
}

/// BL2616: flag file path is /var/lib/sankasi/.welcomed.
#[test]
fn bl2616_flag_file_path() {
    assert_eq!(FIRST_BOOT_FLAG_FILE, "/var/lib/sankasi/.welcomed", "BL2616: flag file must be /var/lib/sankasi/.welcomed");
}

/// BL2616: first-boot welcome launches when pending marker exists and completion flags are absent.
#[test]
fn bl2616_should_launch_when_flag_absent() {
    let root = std::env::temp_dir().join(format!("bl2616-policy-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let user = root.join("user");
    let pending = root.join("pending");
    let completed = root.join("completed");

    // Pending marker exists (installed system), no completion flags → should launch.
    std::fs::write(&pending, b"").unwrap();
    assert!(
        sankasi_ui::first_boot::should_launch_with(&user, &pending, &completed),
        "BL2616: welcome must launch on first boot (pending exists, no completion)"
    );

    // Create the user completion marker → should NOT launch.
    std::fs::write(&user, b"").unwrap();
    assert!(
        !sankasi_ui::first_boot::should_launch_with(&user, &pending, &completed),
        "BL2616: welcome must not launch when user flag exists"
    );

    // Remove user flag, create system completed flag → should NOT launch.
    std::fs::remove_file(&user).unwrap();
    std::fs::write(&completed, b"done\n").unwrap();
    assert!(
        !sankasi_ui::first_boot::should_launch_with(&user, &pending, &completed),
        "BL2616: welcome must not launch when system completed flag exists"
    );

    // Clean up.
    let _ = std::fs::remove_dir_all(&root);
}

/// BL2616: card fits within a standard 1920×1080 output with room for wordmark above.
#[test]
fn bl2616_card_fits_in_standard_output() {
    let output_w: u32 = 1920;
    let output_h: u32 = 1080;

    assert!(FIRST_BOOT_CARD_W <= output_w, "BL2616: card width {} must fit in {} px output", FIRST_BOOT_CARD_W, output_w);
    assert!(FIRST_BOOT_CARD_H <= output_h, "BL2616: card height {} must fit in {} px output", FIRST_BOOT_CARD_H, output_h);

    // Card must be centred: verify symmetric margins.
    let margin_x = (output_w - FIRST_BOOT_CARD_W) / 2;
    assert!(margin_x > 0, "BL2616: card must have horizontal margin for centring, got {}", margin_x);

    // Wordmark sits above the card; ensure there's room.
    let wordmark_space = 64u32;
    let total_h = wordmark_space + FIRST_BOOT_CARD_H;
    assert!(total_h <= output_h, "BL2616: wordmark + card ({}) must fit in {} px output height", total_h, output_h);
}

/// BL2616: card aspect ratio is 4:3 (640:480).
#[test]
fn bl2616_card_aspect_ratio_is_4_to_3() {
    let ratio = FIRST_BOOT_CARD_W as f64 / FIRST_BOOT_CARD_H as f64;
    assert!((ratio - 4.0 / 3.0).abs() < 0.01, "BL2616: card aspect ratio must be 4:3, got {:.4}", ratio);
}

/// BL2616: headline size is larger than body size (visual hierarchy).
#[test]
fn bl2616_headline_larger_than_body() {
    assert!(FIRST_BOOT_HEADLINE_SIZE > FIRST_BOOT_BODY_SIZE, "BL2616: headline ({}) must be larger than body ({})", FIRST_BOOT_HEADLINE_SIZE, FIRST_BOOT_BODY_SIZE);
}

/// BL2616: button height matches the existing BTN_H constant for consistency.
#[test]
fn bl2616_button_height_matches_existing_btn_h() {
    assert_eq!(FIRST_BOOT_BTN_H, super::BTN_H, "BL2616: first-boot button height must match existing BTN_H");
}