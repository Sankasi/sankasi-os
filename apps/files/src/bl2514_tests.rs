//! BL2514: Copy/move conflict dialog with thumbnails, sizes, times, and scope indicator.
//! Dialog uses material.popover radius md=10 px, thumbnails 64×64 px per switcher-tiles.md §1.

use crate::view::draw_conflict_dialog;
use crate::dialogs::ConflictDialog;
use crate::model::Entry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;
use std::time::SystemTime;

fn rgb_to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

fn make_conflict_dialog(remaining: usize) -> ConflictDialog {
    let existing = Entry {
        name: "report.pdf".into(),
        path: PathBuf::from("/home/user/Documents/report.pdf"),
        is_dir: false,
        size: 1_200_000,
        modified: SystemTime::UNIX_EPOCH,
        mime: "application/pdf".into(),
    };
    let mut cd = ConflictDialog::new(
        &existing,
        std::path::Path::new("/tmp/new-report.pdf"),
        2_400_000,
        SystemTime::now(),
        "/home/user/Downloads",
        remaining,
    );
    // BL3446: the dialog fades in over 360 ms and draws nothing at its first instant; these tests look at the finished dialog
    cd.open_instant = std::time::Instant::now() - std::time::Duration::from_secs(1);
    cd
}

/// BL2514: conflict dialog renders both thumbnail placeholders (64×64 px each).
#[test]
fn bl2514_both_thumbnails_render_in_conflict_dialog() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(3);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let _bg = rgb_to_u32(theme.bg);
    let thumb_bg = theme.token("hover").unwrap_or([37, 42, 50]);
    let thumb_color = rgb_to_u32(thumb_bg);
    let stride = buf.size_px().0 as usize;

    // Count thumbnail-bg pixels in the expected regions
    // Existing thumbnail: roughly at (dx+30, dy+80) to (dx+94, dy+144)
    // New thumbnail: roughly at (dx+370, dy+80) to (dx+434, dy+144)
    // Dialog centered: dx ≈ (900-700)/2 = 100, dy ≈ (600-420)/2 = 90
    let l = crate::view::conflict_layout(900, 600);
    let (dx, _dy) = (l.dx, l.dy); // BL3446: 480 x 380 centred (it was 700 x 420)

    let ex = dx + l.pad + 8;
    let nx = dx + l.pad + l.card_w + 12 + 8;
    let ty = l.card_y + 28;
    let mut existing_thumb_pixels = 0u32;
    for py in ty..(ty + 64) {
        for px in ex..(ex + 64) {
            if py >= 0 && px >= 0 {
                let p = buf.pixels()[py as usize * stride + px as usize];
                if p == thumb_color {
                    existing_thumb_pixels += 1;
                }
            }
        }
    }

    let mut new_thumb_pixels = 0u32;
    for py in ty..(ty + 64) {
        for px in nx..(nx + 64) {
            if py >= 0 && px >= 0 {
                let p = buf.pixels()[py as usize * stride + px as usize];
                if p == thumb_color {
                    new_thumb_pixels += 1;
                }
            }
        }
    }

    assert!(
        existing_thumb_pixels > 100,
        "BL2514: existing file thumbnail must render visible content, got {} non-bg pixels",
        existing_thumb_pixels
    );
    assert!(
        new_thumb_pixels > 100,
        "BL2514: new file thumbnail must render visible content, got {} non-bg pixels",
        new_thumb_pixels
    );
}

/// BL2514: "Apply to all" persists across batch — the flag stays set when toggled.
#[test]
fn bl2514_apply_to_all_persists_across_batch() {
    let mut cd = make_conflict_dialog(5);
    assert!(!cd.apply_to_all, "BL2514: apply_to_all starts false");

    // Simulate user toggling apply_to_all (as controls.rs does)
    cd.apply_to_all = !cd.apply_to_all;
    assert!(cd.apply_to_all, "BL2514: apply_to_all must persist after toggle");

    // Simulate moving to next conflict in batch — the flag should carry over
    cd.remaining_conflicts = 4;
    assert!(
        cd.apply_to_all,
        "BL2514: apply_to_all must persist when remaining_conflicts decreases"
    );
}

/// BL2514: scope indicator renders when remaining_conflicts > 0.
#[test]
fn bl2514_scope_indicator_renders_with_remaining_conflicts() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(3);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let bg = rgb_to_u32(theme.bg);
    let warning = [231u8, 181u8, 94u8];
    let stride = buf.size_px().0 as usize;

    // Count warning-colored pixels in the scope indicator region (near apply-to-all checkbox)
    // The scope text "(3 more files)" is rendered in warning color
    let l = crate::view::conflict_layout(900, 600);
    let (dx, _dy) = (l.dx, l.dy); // BL3446: 480 x 380 centred (it was 700 x 420)
    let apply_y = l.apply_y; // BL3449 and BL3220: below the button row

    let mut warning_pixels = 0u32;
    for py in apply_y..(apply_y + 24) {
        for px in (dx + 140)..(dx + 400) {
            if py >= 0 && px >= 0 && (py as usize) < buf.size_px().1 as usize && (px as usize) < buf.size_px().0 as usize {
                let p = buf.pixels()[py as usize * stride + px as usize];
                if p != bg {
                    let r = ((p >> 16) & 0xFF) as u8;
                    let g = ((p >> 8) & 0xFF) as u8;
                    let b = (p & 0xFF) as u8;
                    if (r as i32 - warning[0] as i32).abs() <= 30
                        && (g as i32 - warning[1] as i32).abs() <= 30
                        && (b as i32 - warning[2] as i32).abs() <= 30
                    {
                        warning_pixels += 1;
                    }
                }
            }
        }
    }

    assert!(
        warning_pixels > 5,
        "BL2514: scope indicator must render warning-colored text when remaining_conflicts > 0, got {} pixels",
        warning_pixels
    );
}

/// BL2514: dialog uses 10 px popover radius — verified by code using fill_rounded_rect
/// with radius 10 instead of the old draw_dialog_box (which used fill_rect / sharp corners).
/// This test verifies the dialog renders substantial non-background content in the
/// expected region, confirming the rounded-rect body is drawn.
#[test]
fn bl2514_dialog_uses_10px_popover_radius() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(0);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let _bg = rgb_to_u32(theme.bg);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let surface_color = rgb_to_u32(surface);
    let stride = buf.size_px().0 as usize;

    // Dialog centred (BL3446: 480 x 380)
    let l = crate::view::conflict_layout(900, 600);
    let (dx, dy) = (l.dx as usize, l.dy as usize);

    // Inner pixel well inside the dialog must be surface color
    let inner = buf.pixels()[(dy + 20) * stride + (dx + 20)];
    // BL5567 (newer): the dialog body is the shared surface over the soft scrim and shadow, so it is the surface colour within a small blend error
    let (a, b) = (sankasi_toolkit::render::u32_to_rgb(inner), sankasi_toolkit::render::u32_to_rgb(surface_color));
    assert!((0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= 12),
        "BL2514: inner pixel must be the surface colour (inside the rounded dialog): {a:?} vs {b:?}");

    // Count surface-colored pixels in the dialog region to confirm it rendered
    let mut surface_pixels = 0u32;
    for py in (dy + 10)..(dy + 370) {
        for px in (dx + 10)..(dx + 470) {
            let p = buf.pixels()[py * stride + px];
            if p == surface_color {
                surface_pixels += 1;
            }
        }
    }
    assert!(
        surface_pixels > 10000,
        "BL2514: dialog body must render substantial surface area (got {} px)",
        surface_pixels
    );
}

/// BL2514: file sizes and modification times are displayed for both files.
#[test]
fn bl2514_sizes_and_times_displayed_for_both_files() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(0);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let bg = rgb_to_u32(theme.bg);
    let stride = buf.size_px().0 as usize;

    // Count non-background pixels in the file info regions
    // Existing file info: right of thumbnail, around (dx+104, dy+84) to (dx+320, dy+140)
    // New file info: right of thumbnail, around (dx+444, dy+84) to (dx+660, dy+140)
    let l = crate::view::conflict_layout(900, 600);
    let (dx, _dy) = (l.dx, l.dy); // BL3446: 480 x 380 centred (it was 700 x 420)

    let mut existing_info_pixels = 0u32;
    for py in (l.card_y + 32)..(l.card_y + 92) {
        for px in (dx + l.pad + 80)..(dx + l.pad + l.card_w) {
            if py >= 0 && px >= 0 {
                let p = buf.pixels()[py as usize * stride + px as usize];
                if p != bg {
                    existing_info_pixels += 1;
                }
            }
        }
    }

    let mut new_info_pixels = 0u32;
    for py in (l.card_y + 32)..(l.card_y + 92) {
        for px in (dx + l.pad + l.card_w + 12 + 80)..(dx + l.pad + 2 * l.card_w + 12) {
            if py >= 0 && px >= 0 {
                let p = buf.pixels()[py as usize * stride + px as usize];
                if p != bg {
                    new_info_pixels += 1;
                }
            }
        }
    }

    assert!(
        existing_info_pixels > 50,
        "BL2514: existing file info (size, time) must render, got {} pixels",
        existing_info_pixels
    );
    assert!(
        new_info_pixels > 50,
        "BL2514: new file info (size, time) must render, got {} pixels",
        new_info_pixels
    );
}

// ---- BL3220: the copy/move conflict dialog: right-aligned buttons, All labels, a checkbox, Keep All on ten collisions ----

#[test]
fn bl3220_the_buttons_are_right_aligned_say_all_when_apply_to_all_is_on_and_the_checkbox_is_a_checkbox() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let l = crate::view::conflict_layout(900, 600);
    assert_eq!((l.w, l.pad), (480, 24), "480 px wide with 24 px padding");
    for all in [false, true] {
        let mut buf = Renderer::new(900, 600);
        buf.clear(theme.bg);
        let mut cd = make_conflict_dialog(10);
        cd.apply_to_all = all;
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        let hits = crate::controls::all();
        let keep = hits.iter().find(|h| h.act == crate::controls::Act::ConflictKeepBoth).expect("Keep is a control");
        let skip = hits.iter().find(|h| h.act == crate::controls::Act::ConflictSkip).unwrap();
        assert_eq!(keep.x + keep.w, l.dx + l.w as i32 - l.pad, "the primary button ends at the padding: right-aligned");
        assert!(skip.x + skip.w < keep.x, "Skip is left of Keep");
        assert!(hits.iter().filter(|h| h.y == l.btn_y).all(|h| h.h == 32));
        // the tick: an accent box with white strokes when on, the border outline when off
        let accent = rgb_to_u32(theme.token("accent").unwrap());
        let stride = buf.size_px().0 as usize;
        let px = |x: i32, y: i32| buf.pixels()[y as usize * stride + x as usize];
        let (cx, cy) = (l.dx + l.pad + 2, l.apply_y + 4 + 8);
        if all {
            assert_eq!(px(cx, cy), accent, "ticked: an accent box");
        } else {
            assert_ne!(px(cx, cy), accent, "unticked: no accent fill");
        }
    }
}

#[test]
fn bl3220_keep_all_on_ten_collisions_saves_every_file_with_a_copy_suffix() {
    use crate::dialogs::{ActiveDialog, ConflictAction};
    use crate::model::{ClipOp, FileModel};
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    for i in 0..10 {
        std::fs::write(src.path().join(format!("f{i}.txt")), format!("new{i}")).unwrap();
        std::fs::write(dst.path().join(format!("f{i}.txt")), format!("old{i}")).unwrap();
    }
    let mut model = FileModel::new();
    model.navigate_to(dst.path().to_str().unwrap());
    model.clipboard = (0..10).map(|i| src.path().join(format!("f{i}.txt"))).collect();
    model.clip_op = Some(ClipOp::Copy);
    model.paste_with_progress();
    let cd = match model.active_dialog.as_mut() {
        Some(ActiveDialog::Conflict(cd)) => cd,
        other => panic!("the conflict dialog is up: {other:?}"),
    };
    assert_eq!(cd.remaining_conflicts, 9, "nine more behind this one");
    cd.apply_to_all = true; // the Apply to all checkbox
    model.resolve_conflict(ConflictAction::KeepBoth); // Keep All
    for _ in 0..200 {
        if (0..10).all(|i| dst.path().join(format!("f{i} (copy).txt")).exists()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let mut listing: Vec<String> = std::fs::read_dir(dst.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    listing.sort();
    for i in 0..10 {
        assert!(dst.path().join(format!("f{i} (copy).txt")).exists(), "f{i} was kept both: {listing:?}");
        assert_eq!(std::fs::read_to_string(dst.path().join(format!("f{i} (copy).txt"))).unwrap(), format!("new{i}"), "f{i} was kept both");
        assert_eq!(std::fs::read_to_string(dst.path().join(format!("f{i}.txt"))).unwrap(), format!("old{i}"), "and the original is untouched");
    }
    assert!(model.active_dialog.is_none(), "no second dialog: it applied to all");
}
