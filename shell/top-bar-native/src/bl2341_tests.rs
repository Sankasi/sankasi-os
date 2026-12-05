//! BL2341: typing in the launcher's search one character at a time against a fixed app set: the search field does not move, the
//! selected row stays selected for as long as it is in the results, a row that stays is the same row (its identity), and the panel's height changes
//! only when the number of rows does (one step per keystroke, never twice). The keystrokes go through the same functions the
//! bar's key handler uses (`type_key_shift`, `build_rows`, `reselect`, `panel_height`).
use super::*;
use sankasi_app_discovery::DiscoveredApp;

fn app(id: &str, name: &str) -> DiscoveredApp {
    DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: format!("{id} %U"), actions: vec![], categories: vec![] }
}

#[test]
fn bl2341_typing_keeps_the_field_the_selection_and_changes_the_height_once_per_result_count() {
    let apps = vec![
        app("files", "Files"), app("firefox", "Firefox"), app("fonts", "Font Manager"), app("filezilla", "FileZilla"), app("calc", "Calculator"),
        app("terminal", "Terminal"), app("fish", "Fish Shell"), app("figma", "Figma"), app("notes", "Notes"), app("fileroller", "File Roller"),
    ];
    let w = crate::popup::PopupKind::Launcher.width() as f32;
    let max_h = crate::popup::PopupKind::Launcher.height() as f32;
    let field0 = crate::launcher_grid::search_field_rect(w);

    // evdev codes for f, i, l, e, s
    let keys = [33u32, 23, 38, 18, 31];
    let (mut query, mut selected) = (String::new(), 0i32);
    let (mut prev_rows, mut prev_height): (Vec<Row>, Option<f32>) = (vec![], None);
    let mut kept_id: Option<String> = None;
    let mut height_changes = 0;
    for (n, key) in keys.iter().enumerate() {
        let before = if query.trim().is_empty() { None } else { Some((build_rows(&apps, &query, &[], &[], &[], 0), selected)) };
        assert!(crate::launcher_grid::type_key_shift(&mut query, &mut selected, *key, false));
        let rows = build_rows(&apps, &query, &[], &[], &[], 0);
        if let Some((prev, sel)) = before {
            selected = reselect(&prev, sel, &rows);
        }
        let (height, scrolls) = panel_height(&rows, max_h);
        assert!(!scrolls, "'{query}': a short list does not scroll");
        // the field is the same rectangle on every keystroke
        assert_eq!(crate::launcher_grid::search_field_rect(w), field0, "'{query}': the field did not move");
        // the panel's height follows the number of rows, one step per keystroke
        let count = rows.len();
        if let Some(h) = prev_height {
            if count == prev_rows.len() {
                assert_eq!(height, h, "'{query}': same number of rows, same height");
            } else {
                height_changes += 1;
            }
        }
        // (the list is capped and ranked by match quality, so what is listed can change as the query narrows; a row's identity does not)
        // after the second character the person arrows to Files; from then on that row stays selected while it is listed
        if n == 1 {
            let files = rows.iter().find(|r| r.id == "app:files").and_then(|r| r.item).expect("Files is listed for 'fi'") as i32;
            selected = files;
            kept_id = Some("app:files".into());
        } else if n > 1 {
            let now_id = rows.iter().find(|r| r.item == usize::try_from(selected).ok()).map(|r| r.id.clone());
            assert_eq!(now_id, kept_id, "'{query}': the selection stayed on Files");
        }
        prev_rows = rows;
        prev_height = Some(height);
    }
    assert_eq!(query, "files");
    assert!(height_changes >= 1, "the list did get shorter as the query narrowed");
    // erasing narrows the other way: the selection stays on Files all the way back
    for _ in 0..3 {
        let prev = build_rows(&apps, &query, &[], &[], &[], 0);
        let sel = selected;
        assert!(crate::launcher_grid::type_key_shift(&mut query, &mut selected, 14, false));
        let rows = build_rows(&apps, &query, &[], &[], &[], 0);
        selected = reselect(&prev, sel, &rows);
        assert_eq!(rows.iter().find(|r| r.item == usize::try_from(selected).ok()).map(|r| r.id.as_str()), Some("app:files"), "'{query}'");
        assert_eq!(crate::launcher_grid::search_field_rect(w), field0);
    }
}
