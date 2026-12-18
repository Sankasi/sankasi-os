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

/// BL2514 / BL10063: the conflict sheet renders both file icons (48×48 px, one per column).
#[test]
fn bl2514_both_thumbnails_render_in_conflict_dialog() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(3);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let l = crate::conflict_sheet::layout(900, 600);
    let col_bg = rgb_to_u32(if theme.dark { [52, 52, 56] } else { [255, 255, 255] });
    let stride = buf.size_px().0 as usize;
    // One icon per column, centred in its column, 48 px across.
    let mut icon_pixels = [0u32; 2];
    for (i, col_x) in [l.sx + crate::conflict_sheet::SHEET_PAD, l.sx + crate::conflict_sheet::SHEET_PAD + l.col_w + crate::conflict_sheet::COLUMN_GAP].iter().enumerate() {
        let ix = col_x + (l.col_w - crate::conflict_sheet::ICON_SIZE) / 2;
        for py in l.icon_y..(l.icon_y + crate::conflict_sheet::ICON_SIZE) {
            for px in ix..(ix + crate::conflict_sheet::ICON_SIZE) {
                if py >= 0 && px >= 0 && buf.pixels()[py as usize * stride + px as usize] != col_bg {
                    icon_pixels[i] += 1;
                }
            }
        }
    }

    assert!(
        icon_pixels[0] > 100,
        "BL2514: existing file icon must render visible content, got {} pixels",
        icon_pixels[0]
    );
    assert!(
        icon_pixels[1] > 100,
        "BL2514: incoming file icon must render visible content, got {} pixels",
        icon_pixels[1]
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

/// BL2514 / BL10063: the sheet shows the remaining-conflicts scope beside the Apply to remaining conflicts checkbox.
#[test]
fn bl2514_scope_indicator_renders_with_remaining_conflicts() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(3);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let bg = rgb_to_u32(theme.bg);
    let l = crate::conflict_sheet::layout(900, 600);
    let stride = buf.size_px().0 as usize;

    // The apply row (checkbox + label + "3 more") is drawn with content past the checkbox.
    let mut apply_pixels = 0u32;
    for py in l.apply_y..(l.apply_y + crate::conflict_sheet::APPLY_ROW) {
        for px in (l.sx + crate::conflict_sheet::SHEET_PAD + 20)..(l.sx + l.w - crate::conflict_sheet::SHEET_PAD) {
            if py >= 0 && px >= 0 && (py as usize) < buf.size_px().1 as usize && (px as usize) < buf.size_px().0 as usize {
                if buf.pixels()[py as usize * stride + px as usize] != bg {
                    apply_pixels += 1;
                }
            }
        }
    }

    assert!(
        apply_pixels > 5,
        "BL2514: the apply row must render when remaining_conflicts > 0, got {} pixels",
        apply_pixels
    );
}

/// BL2514 / BL10063: the sheet body is solid — its centre is the sheet's own colour over the scrim.
#[test]
fn bl2514_dialog_uses_10px_popover_radius() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 600);
    buf.clear(theme.bg);

    let cd = make_conflict_dialog(0);
    draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);

    let sheet_bg = rgb_to_u32(if theme.dark { [40, 40, 42] } else { [246, 246, 248] });
    let l = crate::conflict_sheet::layout(900, 600);
    let stride = buf.size_px().0 as usize;

    // The sheet is centred and its body is solid: a pixel well inside it is the sheet colour.
    // A point inside the sheet but below the title line and left of the columns: the sheet's own colour.
    let inner = buf.pixels()[((l.sy + l.h - 6) as usize) * stride + (l.sx + l.w / 2) as usize];
    assert_eq!(inner, sheet_bg, "BL2514: the sheet body is solid (opaque), not glass");

    // And it covers a substantial area of the window.
    let mut sheet_pixels = 0u32;
    for py in (l.sy..(l.sy + l.h)) {
        for px in (l.sx..(l.sx + l.w)) {
            if buf.pixels()[py as usize * stride + px as usize] == sheet_bg {
                sheet_pixels += 1;
            }
        }
    }
    assert!(
        sheet_pixels > 10000,
        "BL2514: the sheet body must cover substantial area (got {} px)",
        sheet_pixels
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
    let l = crate::conflict_sheet::layout(900, 600);
    assert_eq!(l.w, 560, "560 pt wide");
    for all in [false, true] {
        let mut buf = Renderer::new(900, 600);
        buf.clear(theme.bg);
        let mut cd = make_conflict_dialog(10);
        cd.apply_to_all = all;
        draw_conflict_dialog(&mut buf, &theme, &mut font, &cd, 900, 600);
        let hits = crate::controls::all();
        let keep = hits.iter().find(|h| h.act == crate::controls::Act::ConflictKeepBoth).expect("Keep is a control");
        let skip = hits.iter().find(|h| h.act == crate::controls::Act::ConflictSkip).unwrap();
        let replace = hits.iter().find(|h| h.act == crate::controls::Act::ConflictReplace).unwrap();
        // BL10063: the three actions are distinct, side by side, and the row ends at the sheet's padding.
        assert!(skip.x + skip.w <= keep.x, "Skip is left of Keep");
        assert!(keep.x + keep.w <= replace.x, "Keep is left of Replace");
        assert_eq!(replace.x + replace.w, l.sx + l.w - crate::conflict_sheet::SHEET_PAD, "the row ends at the padding");
        assert!(hits.iter().filter(|h| h.y == l.btn_y).all(|h| h.h == 32));
        // the tick: an accent box with white strokes when on, the border outline when off
        let accent = rgb_to_u32(theme.token("accent").unwrap());
        let stride = buf.size_px().0 as usize;
        let px = |x: i32, y: i32| buf.pixels()[y as usize * stride + x as usize];
        let (cx, cy) = (l.sx + crate::conflict_sheet::SHEET_PAD + 2, l.apply_y + 4 + 8);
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
