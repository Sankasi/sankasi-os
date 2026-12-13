//! BL3177: Launcher pre-computes app grid layout at session start and uses
//! glass material with entry opacity animation. Tests verify cached tile
//! positions, opacity interpolation, and glass surface tinting.

use crate::{entry_opacity, ENTRY_ANIMATION_MS};
use std::time::{Duration, Instant};

/// BL3177: entry_opacity returns 1.0 when opened_at is None (no animation).
#[test]
fn bl3177_entry_opacity_none_is_full() {
    assert_eq!(entry_opacity(None), 1.0, "BL3177: None must return full opacity");
}

/// BL3177: entry_opacity returns 0.0 at the instant of opening.
#[test]
fn bl3177_entry_opacity_zero_at_open() {
    let now = Instant::now();
    let op = entry_opacity(Some(now));
    assert!(op < 0.01, "BL3177: opacity at open must be ~0: got {}", op);
}

/// BL3177: entry_opacity returns 1.0 after ENTRY_ANIMATION_MS has elapsed.
#[test]
fn bl3177_entry_opacity_full_after_animation() {
    let past = Instant::now() - Duration::from_millis(ENTRY_ANIMATION_MS as u64 + 10);
    let op = entry_opacity(Some(past));
    assert_eq!(op, 1.0, "BL3177: opacity must be 1.0 after animation completes");
}

/// BL3177: entry_opacity interpolates linearly during the animation window.
#[test]
fn bl3177_entry_opacity_interpolates_during_animation() {
    let half = Instant::now() - Duration::from_millis((ENTRY_ANIMATION_MS / 2) as u64);
    let op = entry_opacity(Some(half));
    assert!(op > 0.3 && op < 0.7, "BL3177: halfway opacity must be ~0.5: got {}", op);
}

/// BL3177: ENTRY_ANIMATION_MS matches the `fast` token (140 ms).
#[test]
fn bl3177_entry_animation_ms_is_140() {
    assert_eq!(ENTRY_ANIMATION_MS, 140, "BL3177: must match look-and-feel fast token");
}

/// BL3177: the launcher the user runs uses the entry opacity: its first frame is drawn faded and the loop draws every frame until 140 ms.
#[test]
fn bl3177_the_main_loop_draws_with_the_entry_opacity() {
    let src = include_str!("main.rs");
    let main = &src[src.find("fn main()").unwrap()..src.find("/// Keys the launcher acts on besides typing.").unwrap()];
    assert!(main.contains("entry_opacity(opened_at)"), "main reads the entry opacity");
    assert!(main.contains("draw_frame_with_opacity("), "main draws with it");
    assert!(main.contains("let entering"), "and keeps drawing every frame while it is entering");
    assert!(!src.contains("fn precompute_grid"), "the unused grid pre-computation is gone (the tile origin function is the one path)");
}

/// BL3177: a frame at opacity 0 is the background and at 1 the whole card: the fade really changes what is drawn.
#[test]
fn bl3177_the_card_fades_with_the_opacity() {
    use sankasi_toolkit::render::Renderer;
    let theme = sankasi_toolkit::theme::Theme::dark();
    let uses = std::collections::HashMap::new();
    let frame = |op: f32| {
        let mut r = Renderer::new(400, 500);
        crate::draw_frame_with_opacity(&mut r, &theme, &[], "", 0, crate::FocusRegion::Results, crate::CategoryFilter::All, op, &uses, false);
        r.pixels().to_vec()
    };
    let (faded, whole) = (frame(0.0), frame(1.0));
    assert_ne!(faded, whole);
    let mid = |p: &Vec<u32>| p[(250 * 400 + 200) as usize];
    assert_ne!(mid(&faded), mid(&whole), "the card's own surface shows only when it has faded in");
}
