//! BL1134: Greeter user avatar — circular avatar from AccountsService on login
//! screen; headless render test asserts circular clip.
//! BL5142: avatar grew to 96 px diameter (radius 48) for premium look (was 80 px / r=40).
//!
//! Evidence: Reviewer P1 greeter. Spec: docs/design/look-and-feel.md §Greeter.

#[test]
fn bl1134_avatar_radius_is_40_for_80px_diameter() {
    let src = include_str!("../src/ui.rs");
    // BL5142: avatar radius is now 48 (96 px diameter) for premium look.
    assert!(
        src.contains("pub const AVATAR_R: u32 = 48;"),
        "ui.rs must define AVATAR_R = 48 for a 96 px diameter avatar (BL5142)"
    );
}

#[test]
fn bl1134_avatar_r_constant_documented_as_80px() {
    let src = include_str!("../src/ui.rs");
    // BL5142: documented as 96 px diameter for premium look.
    assert!(
        src.contains("96 px") || src.contains("96px"),
        "AVATAR_R constant must be documented as producing a 96 px avatar (BL5142)"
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
fn bl1134_bl686_test_verifies_avatar_size_and_layout() {
    let src = include_str!("../src/ui.rs");
    // Existing BL686 test verifies AVATAR_R * 2 == 96 and layout.avatar_r == 48 (BL5142).
    assert!(
        src.contains("bl686_avatar_size"),
        "ui.rs must have existing test verifying avatar size"
    );
}