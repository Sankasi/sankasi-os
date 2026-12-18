//! BL5290 (defect/10-files, loop #41): the maximized Home list scored 1/5 because
//! (a) the toolbar's List/Grid/Details/Compact segments painted their label FIRST
//! and then covered it with the focus-ring and interior fills, leaving four blank
//! capsules; (b) udisks2 snap/app-image mounts (squashfs on loop devices) were
//! listed as removable drives, flooding the sidebar DRIVES section with loop0..N
//! "0 B free" rows; (c) the Name/Size/Type/Modified block hugged the left edge of a
//! maximized pane beside a large blank area, and the row icons did not follow the
//! centred Name column. These tests exercise the shipped draw / enumeration paths.
use crate::controls::{self, Act};
use crate::drives::udisks::{is_image_loop, Objects, Properties};
use crate::toolbar::Toolbar;
use crate::view;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

fn value<T: Into<Value<'static>>>(v: T) -> OwnedValue {
    OwnedValue::try_from(v.into()).unwrap()
}
fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p).unwrap()
}
fn nul(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

/// (a) Every modes-pill segment must show its label: the label ink survives on top
/// of the ring/interior fills instead of being erased by them.
#[test]
fn bl5290_modes_pill_labels_are_visible_not_erased() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let width = 1600u32;
    let mut buf = Renderer::new(width, 64);
    buf.clear(theme.bg);
    controls::clear();
    Toolbar::new().draw(&mut buf, &theme, &mut font, 0, 0, width, "/home", "");
    let hits = controls::all();
    let segs: Vec<_> = hits
        .iter()
        .filter(|h| matches!(h.act, Act::SetView(view::ViewMode::List) | Act::SetView(view::ViewMode::Grid) | Act::SetView(view::ViewMode::Details) | Act::ToggleCompact))
        .collect();
    assert_eq!(segs.len(), 4, "the four modes segments register hits");
    // BL10029: the pill is the shared macOS segmented control (controls::draw_macos_segmented),
    // which paints theme-driven inks, not the old hand-drawn white-capsule treatment: the selected
    // segment its contrast-checked selected foreground, the others body_text_color over the trough.
    // The test asks for the very inks the widget paints, so it still proves loop #41's defect is
    // gone — the label ink SURVIVES the trough and selection fills instead of being erased by them.
    let trough = theme.token("input").or_else(|| theme.token("border")).unwrap_or([33, 38, 46]);
    let active_ink = sankasi_toolkit::controls::selected_row_solid_fg(&theme);
    let idle_ink = sankasi_toolkit::text::body_text_color(theme.fg, trough);
    let (bw, _) = buf.size_px();
    for (i, h) in segs.iter().enumerate() {
        // List (index 0) is the active segment; the others carry the idle ink on the trough.
        let want = if i == 0 { active_ink } else { idle_ink };
        let mut ink = 0u32;
        for y in (h.y + 6)..(h.y + h.h as i32 - 6) {
            for x in (h.x + 6)..(h.x + h.w as i32 - 6) {
                let p = buf.pixels()[(y as u32 * bw + x as u32) as usize];
                let c = sankasi_toolkit::render::u32_to_rgb(p);
                if (0..3).all(|k| (c[k] as i32 - want[k] as i32).abs() <= 30) {
                    ink += 1;
                }
            }
        }
        assert!(ink >= 6, "BL5290: modes segment {i} must paint its label ink (got {ink} pixels of {want:?})");
    }
}

/// (b) A loop-backed squashfs/iso9660 image is not a user drive; a loop-backed
/// real filesystem (or a non-loop image) is not filtered by this predicate.
#[test]
fn bl5290_snap_image_loop_mounts_are_not_drives() {
    let block = |dev: &[u8], id_type: &str| -> HashMap<String, Properties> {
        HashMap::from([
            ("org.freedesktop.UDisks2.Block".into(), HashMap::from([
                ("Device".into(), value(nul(dev))),
                ("IdType".into(), value(id_type.to_string())),
                ("Size".into(), value(33_000_000u64)),
            ])),
            ("org.freedesktop.UDisks2.Filesystem".into(), HashMap::from([
                ("MountPoints".into(), value(vec![nul(b"/snap/x/1")])),
            ])),
            ("org.freedesktop.UDisks2.Loop".into(), HashMap::new()),
        ])
    };
    let mut objects: Objects = HashMap::new();
    let squash = path("/org/freedesktop/UDisks2/block_devices/loop0");
    objects.insert(squash.clone(), block(b"/dev/loop0", "squashfs"));
    let iso = path("/org/freedesktop/UDisks2/block_devices/loop1");
    objects.insert(iso.clone(), block(b"/dev/loop1", "iso9660"));
    let vfat = path("/org/freedesktop/UDisks2/block_devices/loop2");
    objects.insert(vfat.clone(), block(b"/dev/loop2", "vfat"));
    // A squashfs on a real (non-loop) block device is not a loop image either.
    let real = path("/org/freedesktop/UDisks2/block_devices/sr0");
    let mut real_ifaces = block(b"/dev/sr0", "squashfs");
    real_ifaces.remove("org.freedesktop.UDisks2.Loop");
    objects.insert(real.clone(), real_ifaces);

    let ifaces = |p: &OwnedObjectPath| objects.get(p).unwrap().clone();
    assert!(is_image_loop(&objects, &squash, &ifaces(&squash)), "squashfs on loop must be filtered");
    assert!(is_image_loop(&objects, &iso, &ifaces(&iso)), "iso9660 on loop must be filtered");
    assert!(!is_image_loop(&objects, &vfat, &ifaces(&vfat)), "a real fs on loop stays a drive");
    assert!(!is_image_loop(&objects, &real, &ifaces(&real)), "non-loop image is not a loop image");
}
