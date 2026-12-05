//! BL482: real layout computation, text rasterization and desktop.json writes.
use crate::{
    bar::{BarLayout, ClockFormat, Element},
    dbus::{self, SystemStatus},
    draw,
    text::TextRenderer,
};
use std::{cell::RefCell, fs};

fn configured(json: &str) -> SystemStatus {
    let (keyboard_layout, keyboard_layouts) = dbus::parse_desktop_layouts(json).unwrap();
    SystemStatus {
        keyboard_layout,
        keyboard_layouts,
        ..Default::default()
    }
}

fn indicator(s: &SystemStatus, scale: u32) -> Option<(String, Vec<u8>)> {
    let text = RefCell::new(TextRenderer::new(13.0 * scale as f32));
    let mut layout = BarLayout::new();
    layout.compute(
        1920.0,
        28.0,
        &[],
        "",
        &|t| text.borrow_mut().measure_width(t) / scale as f32,
        0,
        &s.keyboard_layout,
        &s.keyboard_layouts,
        ClockFormat::default(),
    );
    let (e, x, y, w) = layout
        .elements
        .iter()
        .find(|(e, _, _, _)| matches!(e, Element::KeyboardLayout(_)))?;
    let Element::KeyboardLayout(label) = e else {
        unreachable!()
    };
    // The computed hit target is actually reachable and has usable size.
    assert!(*w >= 28.0);
    let hit = layout
        .elements
        .iter()
        .find(|(_, ex, ey, ew)| {
            x + w / 2.0 >= *ex && x + w / 2.0 <= ex + ew && y + 14.0 >= *ey && y + 14.0 <= ey + 28.0
        })
        .unwrap();
    assert!(matches!(hit.0, Element::KeyboardLayout(_)));
    let mut pm = tiny_skia::Pixmap::new(w.ceil() as u32 * scale, 28 * scale).unwrap();
    draw::draw_text_centred_tr(
        &mut text.borrow_mut(),
        &mut pm,
        0.0,
        0.0,
        *w,
        28.0,
        label,
        sankasi_ui::theme::Theme::dark().fg,
        scale as f32,
    );
    assert!(
        pm.pixels().iter().filter(|p| p.alpha() > 0).count() > 10,
        "the actual indicator text must contain visible glyphs"
    );
    Some((label.clone(), pm.data().to_vec()))
}

#[test]
fn bl482_single_unique_layout_hides_indicator_and_never_calls_setter() {
    for json in [
        r#"{}"#,
        r#"{"keyboard_layout":"de"}"#,
        r#"{"keyboard_layout":"us","keyboard_layouts":["us","", " us ","us"]}"#,
    ] {
        let mut s = configured(json);
        assert!(indicator(&s, 1).is_none());
        assert!(!s
            .cycle_layout_with(|_| panic!("one layout cannot cycle"))
            .unwrap());
    }
}

#[test]
fn bl482_click_cycle_persists_and_rerenders_each_layout_then_wraps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sankasi/desktop.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let json = r#"{"keyboard_layout":"us","keyboard_layouts":["us","de","fr"],"night_light":true}"#;
    fs::write(&path, json).unwrap();
    let mut s = configured(json);
    for scale in [1, 2] {
        let mut previous = indicator(&s, scale).unwrap();
        for expected in ["DE", "FR", "US"] {
            assert!(s
                .cycle_layout_with(|next| dbus::write_active_layout_at(&path, next))
                .unwrap());
            let current = indicator(&s, scale).unwrap();
            assert_eq!(current.0, expected);
            assert_ne!(
                current.1, previous.1,
                "new layout must change actual label pixels"
            );
            let saved: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(saved["keyboard_layout"], expected.to_lowercase());
            assert_eq!(saved["night_light"], true);
            assert_eq!(
                saved["keyboard_layouts"],
                serde_json::json!(["us", "de", "fr"])
            );
            // Restart uses the same active layout the indicator just showed.
            let restarted = configured(&fs::read_to_string(&path).unwrap());
            assert_eq!(indicator(&restarted, scale).unwrap(), current);
            previous = current;
        }
    }
}

#[test]
fn bl482_failed_settings_write_keeps_current_layout_and_rendered_label() {
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("not-a-directory");
    fs::write(&blocked, "occupied").unwrap();
    let path = blocked.join("desktop.json");
    let mut s = configured(r#"{"keyboard_layout":"us","keyboard_layouts":["us","de"]}"#);
    let before = indicator(&s, 1).unwrap();
    assert!(s
        .cycle_layout_with(|next| dbus::write_active_layout_at(&path, next))
        .is_err());
    assert_eq!(s.keyboard_layout, "us");
    assert_eq!(indicator(&s, 1).unwrap(), before);
    assert_eq!(fs::read_to_string(blocked).unwrap(), "occupied");
}
