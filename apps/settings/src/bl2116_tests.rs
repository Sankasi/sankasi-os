//! BL2116: Region & Language follows the shared Settings frame: the host's header geometry, an accessible name and a minimum hit
//! height for every control, and a format change that writes at once with the preview text updating.
use crate::bl1583_tests::{baseline_row, ink_bbox, paint};
use crate::host::header;
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};
use crate::panels::Panel;
use crate::region::{self, Field, Sample};
use sankasi_toolkit::render::rgb_to_u32;
use sankasi_ui::theme::Theme;

#[test]
fn bl2116_the_region_header_has_the_same_geometry_as_other_panes() {
    let theme = Theme::dark();
    let surf = rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    let mut marks = vec![];
    let mut baselines = vec![];
    for panel in [Panel::Display, Panel::Sound, Panel::RegionLanguage] {
        let r = paint(panel, &theme, 1000, 900);
        let row = crate::layout::ROW_H;
        marks.push(ink_bbox(&r, header::MARK_X - 2, header::TITLE_X - 2, 0, row, surf).expect("the mark is drawn"));
        let head = header::of(panel);
        assert!(!head.description.is_empty(), "{panel:?} has a description");
        let mut font = sankasi_toolkit::text::FontCache::with_weight(20.0, 600);
        let title_w = font.measure(&head.title).ceil() as i32;
        let desc_x = header::TITLE_X + title_w + header::DESCRIPTION_GAP;
        baselines.push(baseline_row(&r, desc_x, desc_x + 150, 0, row, surf));
    }
    assert!(marks.windows(2).all(|m| m[0] == m[1]), "the mark box is shared: {marks:?}");
    assert!(baselines.windows(2).all(|b| b[0] == b[1]) && baselines[0] > 0, "the header baseline is shared: {baselines:?}");
}

#[test]
fn bl2116_every_region_control_has_an_accessible_name_and_a_usable_hit_height() {
    let dir = std::env::temp_dir().join(format!("bl2116-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    let _s = open("Region & Language");
    let all = hits::all();
    let region_controls: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::RegionCycle(_))).collect();
    assert_eq!(region_controls.len(), 7, "language and the six formats each have a control");
    for h in &all {
        let (_, name) = crate::a11y_tree::describe(&h.act);
        assert!(!name.trim().is_empty(), "{:?} has no accessible name", h.act);
        assert!(h.h >= 28, "{:?} is only {} px high", h.act, h.h);
    }
    for h in region_controls {
        let (_, name) = crate::a11y_tree::describe(&h.act);
        assert!(!name.starts_with("Region cycle"), "{:?} is named from its code: {name}", h.act);
        assert!(name.contains(':'), "the name says the setting and its value: {name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl2116_changing_a_format_writes_at_once_and_the_preview_text_follows() {
    let dir = std::env::temp_dir().join(format!("bl2116-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    let mut s = open("Region & Language");
    const SAT: Sample = Sample { year: 2026, month: 11, day: 28, weekday: 6, hour: 15, minute: 4 };
    let preview = |label: &str| region::rows(SAT).into_iter().find(|r| r.0 == label).unwrap().2;
    let before = preview("Date format");
    assert_eq!(before, "11/28/2026  \u{b7}  Saturday, November 28, 2026");
    assert!(click(&mut s, &Act::RegionCycle(Field::Date)));
    let file = std::fs::read_to_string(dir.join("locale.conf")).unwrap();
    assert!(file.contains("LC_TIME=en_GB.UTF-8"), "written at once: {file}");
    assert_eq!(preview("Date format"), "28/11/2026  \u{b7}  Saturday 28 November 2026", "the preview follows the choice");
    redraw(&s);
    let (_, name) = crate::a11y_tree::describe(&Act::RegionCycle(Field::Date));
    assert!(name.contains("English (United Kingdom)"), "and so does the accessible name: {name}");
    let _ = std::fs::remove_dir_all(&dir);
}
