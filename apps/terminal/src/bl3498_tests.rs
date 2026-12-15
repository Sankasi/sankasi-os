//! BL3498: Preferences > Profiles > Import and Export. A profile file is checked against sankasi-terminal-profile.schema.json before it is
//! applied; a bad file shows the inline danger caption under the path field and changes nothing; the list updates at once (80 ms fade).
use crate::config::{ProfileStore, TermConfig};
use crate::prefs_dialog::{draw, profiles_geometry, PrefsDialog, PrefsTab, ProfileFocus};
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) static ENV: Mutex<()> = Mutex::new(());

/// A private config dir and a scratch dir for profile files, with profile storage pointed at it.
pub(crate) struct Sandbox {
    dir: std::path::PathBuf,
    old: Option<std::ffi::OsString>,
    _g: std::sync::MutexGuard<'static, ()>,
}

impl Sandbox {
    pub(crate) fn new(tag: &str) -> Self {
        let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bl3498-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
        Sandbox { dir, old, _g: g }
    }
    fn file(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        match &self.old {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn profiles_dialog() -> PrefsDialog {
    let mut d = PrefsDialog::default();
    d.open(&TermConfig::default());
    d.tab = PrefsTab::Profiles;
    d
}

fn type_path(d: &mut PrefsDialog, path: &str) {
    d.profile_focus = ProfileFocus::Path;
    d.profile_path.clear();
    assert!(d.text_input(path));
}

#[test]
fn bl3498_export_default_modify_font_size_reimport_updates_the_profile() {
    let sb = Sandbox::new("roundtrip");
    let mut d = profiles_dialog();
    let path = sb.file("default.json");
    type_path(&mut d, &path);
    d.export_profile();
    assert!(d.profile_error.is_empty(), "export works: {}", d.profile_error);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(crate::profile_io::validate(&text).is_ok(), "the export conforms to the schema");

    let before = ProfileStore::load().profiles[0].font_size;
    // BL9696: default font size increased from 13→15 px.
    assert_eq!(before, 16.0);
    let edited = text.replace("\"font_size\": 16.0", "\"font_size\": 18.0");
    assert_ne!(edited, text, "BL9696: the exported file holds font_size 15");
    std::fs::write(&path, edited).unwrap();

    d.import_profile();
    assert!(d.profile_error.is_empty(), "{}", d.profile_error);
    let store = ProfileStore::load();
    assert_eq!(store.profiles.len(), 1, "same name replaces, it does not add");
    assert_eq!(store.profiles[0].font_size, 18.0, "the reimported profile is updated");
    assert_eq!(d.profile_status, "Updated Default");
}

#[test]
fn bl3498_invalid_json_shows_the_error_under_the_field_and_changes_nothing() {
    let sb = Sandbox::new("invalid");
    let mut store = ProfileStore::default();
    store.profiles[0].font_size = 16.0;
    store.save().unwrap();
    let saved_before = std::fs::read_to_string(sb.dir.join("cfg/sankasi-terminal/profiles.toml")).unwrap();

    let bad = sb.file("bad.json");
    std::fs::write(&bad, "{ this is not json").unwrap();
    let mut d = profiles_dialog();
    type_path(&mut d, &bad);
    d.import_profile();
    assert_eq!(d.profile_error, "Not a valid JSON file");

    let saved_after = std::fs::read_to_string(sb.dir.join("cfg/sankasi-terminal/profiles.toml")).unwrap();
    assert_eq!(saved_before, saved_after, "the original profiles file is unchanged");
    assert_eq!(ProfileStore::load().profiles[0].font_size, 16.0, "the original profile is unchanged");

    // Rendered: a danger caption and its 12x12 icon sit below the path field, and nothing in danger colour is drawn without the error.
    let theme = Theme::dark();
    let danger = rgb_to_u32(theme.danger);
    let g = profiles_geometry((900, 700), 1);
    let count = |d: &PrefsDialog| {
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 700);
        buf.clear(theme.bg);
        draw(d, &mut buf, &theme, &mut font);
        let w = buf.size().0 as usize;
        let px = buf.pixels();
        let (mut below, mut elsewhere) = (0, 0);
        for (i, &p) in px.iter().enumerate() {
            if p != danger {
                continue;
            }
            let y = (i / w) as i32;
            if y >= g.error_y && y < g.error_y + 18 {
                below += 1;
            } else {
                elsewhere += 1;
            }
        }
        (below, elsewhere)
    };
    let mut settled = profiles_dialog();
    settled.profile_error = d.profile_error.clone();
    settled.profile_error_at = Some(Instant::now() - Duration::from_millis(500));
    let (below, elsewhere) = count(&settled);
    assert!(below > 100, "the danger caption and icon are drawn under the field ({below} px)");
    assert_eq!(elsewhere, 0, "danger colour appears only in the error line");
    assert_eq!(count(&profiles_dialog()).0, 0, "no error line without an error");

    // Valid input clears it.
    assert!(d.text_input("x"));
    assert!(d.profile_error.is_empty(), "editing the path clears the error");
}

#[test]
fn bl3498_the_error_fades_in_over_80_ms_and_reduce_motion_shows_it_at_once() {
    let mut d = profiles_dialog();
    let t0 = Instant::now();
    d.profile_error = "x".into();
    d.profile_error_at = Some(t0);
    assert_eq!(d.profile_error_alpha(t0, false), 0.0);
    let half = d.profile_error_alpha(t0 + Duration::from_millis(40), false);
    assert!((half - 0.5).abs() < 0.01, "half way at 40 ms: {half}");
    assert_eq!(d.profile_error_alpha(t0 + Duration::from_millis(80), false), 1.0);
    assert!(d.profile_animating(t0 + Duration::from_millis(10), false));
    assert!(!d.profile_animating(t0 + Duration::from_millis(100), false));
    assert_eq!(d.profile_error_alpha(t0, true), 1.0, "Reduce Motion: no fade");
    assert!(!d.profile_animating(t0, true));
}

#[test]
fn bl3498_a_new_profile_is_added_selected_and_the_list_updates_at_once() {
    let sb = Sandbox::new("add");
    let path = sb.file("work.json");
    std::fs::write(&path, r#"{"name":"Work","font_size":16,"cursor_style":"bar","color_palette":"nord"}"#).unwrap();
    let mut d = profiles_dialog();
    type_path(&mut d, &path);
    d.import_profile();
    assert!(d.profile_error.is_empty(), "{}", d.profile_error);
    let store = ProfileStore::load();
    assert_eq!(store.names(), vec!["Default", "Work"]);
    assert_eq!(store.profiles[1].font_size, 16.0);
    assert_eq!(d.profile_selected, 1, "the imported profile is selected");
    assert_eq!(d.profile_status, "Imported Work");
    // the new row is in the next frame, fading in over 80 ms
    let t = d.profile_flash.as_ref().unwrap().1;
    assert!(d.profile_flash_alpha(t + Duration::from_millis(80), false) >= 1.0);
    assert!(d.profile_flash_alpha(t, false) < 0.1);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 700);
    buf.clear(theme.bg);
    d.profile_flash = Some(("Work".into(), Instant::now() - Duration::from_millis(500)));
    draw(&d, &mut buf, &theme, &mut font);
    let fg = rgb_to_u32(theme.fg);
    let g = profiles_geometry((900, 700), 2);
    let w = buf.size().0 as usize;
    let row = |i: i32| {
        let y0 = g.list_y + i * crate::prefs_dialog::ROW_H as i32;
        (y0..y0 + crate::prefs_dialog::ROW_H as i32)
            .flat_map(|y| (g.px..g.px + g.pw as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| buf.pixels()[y as usize * w + x as usize] == fg)
            .count()
    };
    assert!(row(1) > 20, "the Work row is drawn in the list");
}

#[test]
fn bl3498_files_that_break_the_schema_are_refused_with_the_reason() {
    let _sb = Sandbox::new("schema");
    let cases = [
        (r#"{"name":"A","font_size":99}"#, "font_size must be at most 32"),
        (r#"{"name":"A","font_size":"big"}"#, "font_size must be a number, not a string"),
        (r#"{"name":"A","cursor_style":"star"}"#, "cursor_style must be one of: block, bar, underline"),
        (r#"{"font_size":12}"#, "name is missing"),
        (r#"{"name":""}"#, "name must not be empty"),
        (r#"{"name":"A","colour":"red"}"#, "colour is not a profile setting"),
        (r#"[1,2]"#, "profile must be an object, not a list"),
        (r#"{"name":"A","custom_palette":{"foreground":[1,2,300]}}"#, "custom_palette.foreground[2] must be at most 255"),
    ];
    for (text, reason) in cases {
        let mut store = ProfileStore::default();
        let err = crate::profile_io::import_text(&mut store, text).unwrap_err();
        assert_eq!(err, format!("Not a valid profile: {reason}"), "{text}");
        assert_eq!(store.profiles.len(), 1, "{text}: nothing applied");
    }
}

#[test]
fn bl3498_the_sixteen_profile_limit_refuses_a_new_name_but_replacing_still_works() {
    let _sb = Sandbox::new("limit");
    let mut store = ProfileStore::default();
    for i in 1..crate::config::MAX_PROFILES {
        assert!(store.add(crate::config::TerminalProfile::new(format!("P{i}"))));
    }
    let err = crate::profile_io::import_text(&mut store, r#"{"name":"Extra"}"#).unwrap_err();
    assert!(err.starts_with("Profile limit reached"), "{err}");
    assert_eq!(store.profiles.len(), 16);
    let done = crate::profile_io::import_text(&mut store, r#"{"name":"P3","font_size":20}"#).unwrap();
    assert_eq!(done, crate::profile_io::Imported::Replaced("P3".into()));
    assert_eq!(store.profiles.iter().find(|p| p.name == "P3").unwrap().font_size, 20.0);
}

#[test]
fn bl3498_a_missing_file_and_an_empty_path_are_reported_inline() {
    let sb = Sandbox::new("missing");
    let mut d = profiles_dialog();
    d.import_profile();
    assert_eq!(d.profile_error, "Enter the path of a profile file");
    type_path(&mut d, &sb.file("nope.json"));
    d.import_profile();
    assert!(d.profile_error.starts_with("Cannot read "), "{}", d.profile_error);
    assert_eq!(ProfileStore::load().profiles.len(), 1);
}

#[test]
fn bl3498_keyboard_tab_reaches_the_field_and_buttons_and_backspace_edits_the_path() {
    let sb = Sandbox::new("keys");
    let mut d = profiles_dialog();
    assert_eq!(d.profile_focus, ProfileFocus::List);
    d.key(15, false, false, false);
    assert_eq!(d.profile_focus, ProfileFocus::Path);
    assert!(d.text_input("/tmp/a"));
    d.key(14, false, false, false);
    assert_eq!(d.profile_path, "/tmp/", "Backspace edits the path; it does not remove a profile");
    d.key(15, false, false, false);
    assert_eq!(d.profile_focus, ProfileFocus::Import);
    d.key(15, false, false, false);
    assert_eq!(d.profile_focus, ProfileFocus::Export);
    d.key(15, false, true, false);
    assert_eq!(d.profile_focus, ProfileFocus::Import);
    assert!(!d.text_input("z"), "typing only goes to the path field");
    // Enter on Export writes the file
    d.profile_path = sb.file("out.json");
    d.profile_focus = ProfileFocus::Export;
    d.key(28, false, false, false);
    assert!(std::path::Path::new(&sb.file("out.json")).exists());
    // Enter in the path field imports it
    d.profile_focus = ProfileFocus::Path;
    d.key(28, false, false, false);
    assert_eq!(d.profile_status, "Updated Default");
}

#[test]
fn bl3498_clicking_the_buttons_and_the_field_works() {
    let sb = Sandbox::new("click");
    let mut d = profiles_dialog();
    d.profile_path = sb.file("c.json");
    let g = profiles_geometry((900, 700), 1);
    d.click(g.field.0 + 5, g.field.1 + 5, (900, 700));
    assert_eq!(d.profile_focus, ProfileFocus::Path);
    d.click(g.export.0 + 5, g.export.1 + 5, (900, 700));
    assert_eq!(d.profile_focus, ProfileFocus::Export);
    assert!(std::path::Path::new(&sb.file("c.json")).exists(), "the Export button wrote the file");
    d.click(g.import.0 + 5, g.import.1 + 5, (900, 700));
    assert_eq!(d.profile_status, "Updated Default", "the Import button read it back");
}
