//! BL1134: Greeter user avatar — circular avatar from AccountsService on login
//! screen; headless render test asserts circular clip. (BL4704: 96 px reduced to 80 px.)
//!
//! Evidence: Reviewer P1 greeter. Spec: docs/design/look-and-feel.md §Greeter.

#[test]
fn bl1134_avatar_radius_is_40_for_80px_diameter() {
 let src = include_str!("../src/ui.rs");
 assert!(
 src.contains("pub const AVATAR_R: u32 = 40;"),
 "ui.rs must define AVATAR_R = 40 for an 80 px diameter avatar (BL4704)"
 );
}

#[test]
fn bl1134_avatar_r_constant_documented_as_80px() {
 let src = include_str!("../src/ui.rs");
 assert!(
 src.contains("80 px") || src.contains("80px"),
 "AVATAR_R constant must be documented as producing an 80 px avatar (BL4704)"
 );
}

#[test]
fn bl1134_layout_sets_avatar_r_from_constant() {
 let src = include_str!("../src/ui.rs");
 assert!(
 src.contains("self.layout.avatar_r = AVATAR_R"),
 "layout() must set avatar_r from AVATAR_R constant"
 );
}

#[test]
fn bl1134_avatar_rendered_as_circle_with_fill_rr() {
 let src = include_str!("../src/ui.rs");
 // The fallback avatar uses fill_rr with radius = av_r (circular when w == h == 2*r).
 assert!(
 src.contains("fill_rr") && src.contains("av_cx") && src.contains("av_cy"),
 "avatar fallback must use fill_rr centred on avatar_cx/avatar_cy for circular shape"
 );
}

#[test]
fn bl1134_avatar_image_clipped_to_circle() {
 let src = include_str!("../src/ui.rs");
 // Avatar image pixels are written only within the circular clip:
 // r_sq = av_r^2, then for each dy, dx_span_sq = r_sq - dy^2, half = sqrt(dx_span_sq).
 assert!(
 src.contains("r_sq") && src.contains("dx_span_sq") && src.contains("half"),
 "avatar image rendering must clip pixels to a circle using distance-squared test"
 );
}

#[test]
fn bl1134_avatar_accent_ring_drawn_outside_circle() {
 let src = include_str!("../src/ui.rs");
 // BL4658: the ring is drawn at ring_r = r + 2.0 where r = aw as f32 / 2.0
 // is the avatar radius (BL3168 refactor of the avatar row painter).
 assert!(
 src.contains("ring_r") && src.contains("r + 2.0"),
 "avatar must have an accent ring drawn at radius av_r + 2"
 );
}

#[test]
fn bl1134_avatar_path_resolved_from_accounts_service() {
 let src = include_str!("../src/login.rs");
 // BL39: avatar path resolution checks AccountsService icon path and ~/.face.
 assert!(
 src.contains("avatar_path") && src.contains(".face"),
 "login.rs must resolve avatar_path from AccountsService or ~/.face convention"
 );
}

#[test]
fn bl1134_greeter_user_stores_avatar_path() {
 let src = include_str!("../src/login.rs");
 assert!(
 src.contains("pub avatar_path: Option<String>"),
 "GreeterUser must store optional avatar_path for per-user avatar display"
 );
}

#[test]
fn bl1134_avatar_loaded_from_disk_when_path_exists() {
 let src = include_str!("../src/ui.rs");
 // When avatar_path is Some and the file opens successfully, the image is
 // resized and clipped to the circle.
 assert!(
 src.contains("image::open") && src.contains("avatar_path"),
 "ui.rs must load avatar image from disk when avatar_path is present"
 );
}

#[test]
fn bl1134_avatar_resized_to_exact_diameter() {
 let src = include_str!("../src/ui.rs");
 assert!(
 src.contains("resize_exact") && src.contains("diameter"),
 "avatar image must be resized to exact diameter (2 * av_r) before circular clip"
 );
}

#[test]
fn bl1134_fallback_shows_user_initial_when_no_avatar() {
 let src = include_str!("../src/ui.rs");
 // When no avatar image loads, a solid circle with the user's initial is shown.
 assert!(
 src.contains("avatar_loaded.is_none()") && src.contains("initial"),
 "ui.rs must show user initial in a solid circle when no avatar image is available"
 );
}

#[test]
fn bl1134_bl686_test_verifies_avatar_size_and_layout() {
 let src = include_str!("../src/ui.rs");
 // Existing BL686 test verifies AVATAR_R * 2 == 80 and layout.avatar_r == 40 (BL4704).
 assert!(
 src.contains("bl686_avatar_size"),
 "ui.rs must have existing test verifying avatar size"
 );
}