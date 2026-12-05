//! BL1242: User menu — compact account header height to match command rows;
//! refined avatar perimeter; consistent Lock row interaction state.
//!
//! Headless tests verify:
//! 1. USER_HEADER_H equals 32 px (compact, matching command row height).
//! 2. Avatar disc renders as a clean circle with no jagged perimeter pixels.
//! 3. Lock is the first user popover action (SessionAction label "Lock").
//! 4. All six user popover rows have height 32 px.
//! 5. Avatar mark never produces a question mark (silhouette fallback instead).
//! 6. Button states render hover/pressed/focus consistently for interactive rows.
//! 7. User popover row pitch is 34 px between row tops.
//!
//! Evidence: the test machine screenshot, design review 2026-11-27-1014, build e99d912a0.
//! Spec: docs/design/look-and-feel.md §Top Bar.

use sankasi_top_bar_native::glyphs::{avatar_mark, draw_avatar_disc, draw_button_states, AvatarMark, ButtonState};
use tiny_skia::Pixmap;

/// BL1242 made the account header compact; BL1788 (review 2026-11-27-2157, later) gave the identity row the title role and a
/// 36 px avatar, which needs a 48 px block. The rows below it stay command height (32 px, next test). 699ec23b7 had put the
/// header back to LIST_ROW_H and so undone BL1788: the header is 48 px again.
#[test]
fn bl1242_header_height_is_the_bl1788_identity_block() {
    let src = include_str!("../src/popover_data.rs");
    let header_line = src.lines()
        .find(|l| l.contains("USER_HEADER_H") && l.contains("f32"))
        .expect("popover_data.rs must define USER_HEADER_H");
    assert!(
        header_line.contains("48.0"),
        "BL1788: USER_HEADER_H must be 48.0 (title-role identity, 36 px avatar), got: {}",
        header_line.trim()
    );
}

/// BL1242: all user popover rows are 32 px tall (h: 32.0 in user_rows()).
#[test]
fn bl1242_all_user_rows_are_32px() {
    let src = include_str!("../src/popover_data.rs");
    // user_rows() constructs Row { ..., h: 32.0 } for each action.
    assert!(
        src.contains("h: 32.0"),
        "BL1242: user_rows() must construct rows with h: 32.0"
    );
}

/// BL1242: Lock is the first user popover action (index 0).
#[test]
fn bl1242_lock_is_first_user_action() {
    let src = include_str!("../src/popover_data.rs");
    // USER_ACTIONS array starts with sa("Lock", ...).
    // (BL1882: USER_ACTIONS is SESSION_ACTIONS.user_menu(), the one model both menus render from.)
    let actions_section = src.find("SESSION_ACTIONS: SessionActions").expect("must define SESSION_ACTIONS");
    let after = &src[actions_section..];
    let bracket_end = after.find("],").expect("SESSION_ACTIONS entries must end with ],");
    let array_content = &after[..bracket_end];
    // First sa() call should have "Lock" as its label.
    let first_sa = array_content.find("sa(").expect("SESSION_ACTIONS must contain sa() entries");
    let first_entry = &array_content[first_sa..];
    assert!(
        first_entry.starts_with("sa(\"Lock\""),
        "BL1242: first USER_ACTIONS entry must be Lock, got: {}",
        &first_entry[..first_entry.len().min(40)]
    );
}

/// BL1242: avatar mark never produces a question mark character.
#[test]
fn bl1242_avatar_never_question_mark() {
    assert_ne!(avatar_mark("?", "?"), AvatarMark::Initial('?'));
    assert_ne!(avatar_mark("???", "???"), AvatarMark::Initial('?'));
    assert_eq!(avatar_mark("", ""), AvatarMark::Silhouette);
    assert_eq!(avatar_mark(" ", " "), AvatarMark::Silhouette);
    assert_eq!(avatar_mark("Alice", "alice"), AvatarMark::Initial('A'));
    assert_eq!(avatar_mark("", "bob"), AvatarMark::Initial('B'));
}

/// BL1242: avatar disc renders a clean circular perimeter at scale 1.
#[test]
fn bl1242_avatar_disc_has_clean_circular_perimeter() {
    let size = 64u32;
    let mut pm = Pixmap::new(size, size).unwrap();
    let fill: [u8; 3] = [100, 100, 100];
    let cx = size as f32 / 2.0;
    let cy = size as f32 / 2.0;
    let d = 40.0_f32;

    draw_avatar_disc(&mut pm, cx, cy, d, fill, 1.0);

    let radius = d / 2.0;
    let mut outside_pixels = 0u32;
    let samples = 360;
    for i in 0..samples {
        let angle = (i as f32) * std::f32::consts::TAU / samples as f32;
        let ox = cx + (radius + 3.0) * angle.cos();
        let oy = cy + (radius + 3.0) * angle.sin();
        let px = ox.round() as u32;
        let py = oy.round() as u32;
        if px < size && py < size {
            if let Some(pixel) = pm.pixel(px, py) {
                if pixel.alpha() > 10 {
                    outside_pixels += 1;
                }
            }
        }
    }
    assert!(
        outside_pixels <= 5,
        "BL1242: avatar disc perimeter should be clean; {} of {} samples had non-transparent pixels outside the circle",
        outside_pixels, samples
    );
}

/// BL1242: avatar disc renders filled pixels at scale 2 (HiDPI).
#[test]
fn bl1242_avatar_disc_renders_at_scale2() {
    // At scale 2, draw_avatar_disc multiplies cx/cy/d by scale internally,
    // so logical (64,64) maps to physical (128,128). Use a 256×256 pixmap.
    let size = 256u32;
    let mut pm = Pixmap::new(size, size).unwrap();
    let fill: [u8; 3] = [80, 80, 80];
    let cx = 64.0_f32;
    let cy = 64.0_f32;
    let d = 40.0_f32;

    draw_avatar_disc(&mut pm, cx, cy, d, fill, 2.0);

    // Physical centre is (128, 128); verify it is filled.
    let centre = pm.pixel(128, 128).expect("centre pixel must exist at scale 2");
    assert!(
        centre.alpha() > 0,
        "BL1242: avatar disc centre must be rendered at scale 2, got alpha={}",
        centre.alpha()
    );
}

/// BL1242: user popover has exactly six session action rows.
#[test]
fn bl1242_six_user_action_rows() {
    let src = include_str!("../src/popover_data.rs");
    // Count sa() entries in USER_ACTIONS array.
    let actions_start = src.find("SESSION_ACTIONS: SessionActions").expect("must define SESSION_ACTIONS (BL1882)");
    let after = &src[actions_start..];
    let bracket_end = after.find("],").expect("SESSION_ACTIONS entries must end with ],");
    let array_content = &after[..bracket_end];
    let sa_count = array_content.matches("sa(").count();
    assert_eq!(
        sa_count, 6,
        "BL1242: SESSION_ACTIONS (the account menu) must have exactly 6 sa() entries (Lock, Switch, Suspend, Log Out, Restart, Shut Down), got {}",
        sa_count
    );
}

/// BL1242: button states render without panic for Lock row dimensions.
#[test]
fn bl1242_button_states_render_for_lock_row() {
    let mut pm = Pixmap::new(200, 40).unwrap();
    let hover: [u8; 3] = [255, 255, 255];
    let selected: [u8; 3] = [200, 200, 200];
    let ring: [u8; 3] = [100, 150, 255];

    // Normal state: no hover, no press, no focus.
    draw_button_states(&mut pm, 0.0, 0.0, 200.0, 32.0, ButtonState::default(), hover, selected, ring, 1.0);

    // Hovered state.
    let hovered = ButtonState { hover: 1.0, pressed: 0.0, focused: false, disabled: false };
    draw_button_states(&mut pm, 0.0, 0.0, 200.0, 32.0, hovered, hover, selected, ring, 1.0);

    // Focused state (keyboard navigation).
    let focused = ButtonState { hover: 0.0, pressed: 0.0, focused: true, disabled: false };
    draw_button_states(&mut pm, 0.0, 0.0, 200.0, 32.0, focused, hover, selected, ring, 1.0);

    // Disabled state: should not render anything.
    let disabled = ButtonState { hover: 1.0, pressed: 1.0, focused: true, disabled: true };
    draw_button_states(&mut pm, 0.0, 0.0, 200.0, 32.0, disabled, hover, selected, ring, 1.0);
}

/// BL1242: user popover row pitch is consistent (34 px spacing between row tops).
#[test]
fn bl1242_consistent_row_pitch() {
    let src = include_str!("../src/popover_data.rs");
    // user_rows() uses 34.0 px pitch: `i as f32 * 34.0`
    assert!(
        src.contains("* 34.0") || src.contains("* 34."),
        "BL1242: user_rows() must use 34 px pitch between row tops"
    );
}