//! BL1281: actual archive opening, empty-state pixels and recovery input.
use super::*;
use crate::{
    controls::{self, Act},
    focusnav::{FilesFocus, Outcome},
    model::FileModel,
    toolbar::Toolbar,
    view::{ContentView, ViewMode},
};
use sankasi_toolkit::{
    focus::{KEY_ENTER, KEY_TAB},
    icons::IconCache,
    render::{rgb_to_u32, u32_to_rgb},
    text::FontCache,
};

fn empty_zip(path: &std::path::Path, comment: &[u8]) {
    let mut bytes = b"PK\x05\x06".to_vec();
    bytes.extend_from_slice(&[0; 16]);
    bytes.extend_from_slice(&(comment.len() as u16).to_le_bytes());
    bytes.extend_from_slice(comment);
    std::fs::write(path, bytes).unwrap();
}
fn open(path: &std::path::Path) -> FileModel {
    let mut model = FileModel::new();
    model.navigate_to(path.parent().unwrap().to_str().unwrap());
    let idx = model.entries().iter().position(|e| e.path == path).unwrap();
    model.select_index(idx);
    model.open_archive().unwrap();
    assert_eq!(std::path::Path::new(model.current_path_str()), path);
    assert!(model.entries().is_empty());
    assert!(model.directory_error.is_none());
    model
}
fn render(
    model: &FileModel,
    theme: &Theme,
    scale: f32,
    mode: ViewMode,
    query: &str,
    error: Option<&str>,
) -> Renderer {
    controls::clear();
    let mut frame = Renderer::new_scaled_f(640, 440, scale);
    frame.clear(theme.bg);
    let mut view = ContentView::new();
    view.mode = mode;
    view.draw(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        16,
        20,
        608,
        400,
        model.entries(),
        query,
        model.current_path_str(),
        None,
        error,
    );
    frame
}
fn roi(frame: &Renderer, x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
    let (pw, _) = frame.size_px();
    (frame.px(y)..frame.px(y + h))
        .flat_map(|row| {
            frame.pixels()[row as usize * pw as usize + frame.px(x) as usize
                ..row as usize * pw as usize + frame.px(x + w) as usize]
                .iter()
                .copied()
        })
        .collect()
}
#[test]
fn bl1281_real_empty_zip_renders_package_one_sentence_and_one_live_action() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("empty.zip");
    empty_zip(&archive, b"A valid empty archive");
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            for mode in [ViewMode::List, ViewMode::Grid, ViewMode::Column] {
                let mut model = open(&archive);
                let frame = render(&model, &theme, scale, mode, "", None);
                let hits = controls::all();
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].act, Act::ArchiveParent);
                let (cx, cy) = (320, 220);
                let icon = roi(&frame, cx - 24, cy - 50, 48, 48);
                assert!(
                    icon.iter()
                        .filter(|p| **p == rgb_to_u32(theme.accent))
                        .count()
                        > 30,
                    "real zipper ink is visible"
                );
                assert!(
                    icon.iter().filter(|p| **p != rgb_to_u32(theme.bg)).count() > 200,
                    "real package outline is visible"
                );
                // Independent text-only reference also requires the second copy
                // line to remain empty: this state has exactly one sentence.
                let mut reference = Renderer::new_scaled_f(640, 440, scale);
                reference.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                let sentence = "This archive is empty.";
                let x = cx - font.measure(sentence).ceil() as i32 / 2;
                let baseline = cy + 10 + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(
                    &mut reference,
                    &mut font,
                    x,
                    baseline,
                    sentence,
                    theme.fg,
                );
                assert!(
                    roi(&frame, 16, cy + 10, 608, 40) == roi(&reference, 16, cy + 10, 608, 40),
                    "painted copy must be one body sentence, scale={scale} mode={mode:?}"
                );
                let hit = &hits[0];
                assert_eq!(
                    controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2),
                    Some(Act::ArchiveParent)
                );
                let button = roi(&frame, hit.x, hit.y, hit.w, hit.h);
                assert!(
                    button
                        .iter()
                        .any(|p| *p == rgb_to_u32(theme.token("selected").unwrap_or(theme.panel))),
                    "button fill is painted"
                );
                assert!(
                    button.iter().any(|p| *p != rgb_to_u32(theme.bg)),
                    "action has ink"
                );
                let mut focus = FilesFocus::new();
                focus.sync();
                assert_eq!(
                    crate::focusnav::describe(&Act::ArchiveParent).1,
                    "Open containing folder"
                );
                assert!(matches!(
                    focus.key(KEY_TAB, &Default::default()),
                    Outcome::Redraw
                ));
                let Outcome::Activate(action) = focus.key(KEY_ENTER, &Default::default()) else {
                    panic!("Enter activates empty-state recovery")
                };
                assert_eq!(action, Act::ArchiveParent);
                controls::perform(
                    &action,
                    &mut model,
                    &mut Toolbar::new(),
                    &mut ContentView::new(),
                );
                assert_eq!(std::path::Path::new(model.current_path_str()), dir.path());
                assert!(model.entries().iter().any(|e| e.path == archive));
                assert!(model.error_message.is_none());
                if let Ok(out) = std::env::var("BL1281_EVIDENCE_DIR") {
                    std::fs::create_dir_all(&out).unwrap();
                    let (w, h) = frame.size_px();
                    let rgb: Vec<u8> = frame.pixels().iter().flat_map(|p| u32_to_rgb(*p)).collect();
                    image::save_buffer(
                        format!("{out}/empty-{}-{scale}-{mode:?}.png", theme.dark),
                        &rgb,
                        w,
                        h,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                }
            }
        }
    }
}
#[test]
fn bl1281_real_empty_tar_and_zip_comments_open_but_corruption_is_not_empty() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("empty-list");
    std::fs::write(&list, b"").unwrap();
    let tar = dir.path().join("empty.tar");
    assert!(std::process::Command::new("tar")
        .arg("cf")
        .arg(&tar)
        .arg("-T")
        .arg(&list)
        .status()
        .unwrap()
        .success());
    let model = open(&tar);
    render(&model, &Theme::dark(), 1.0, ViewMode::List, "", None);
    let (x, y) = controls::centre_of(&Act::ArchiveParent).unwrap();
    let mut model = model;
    let action = controls::at(x, y).unwrap();
    controls::perform(
        &action,
        &mut model,
        &mut Toolbar::new(),
        &mut ContentView::new(),
    );
    assert_eq!(std::path::Path::new(model.current_path_str()), dir.path());
    for comment in [b"".as_slice(), b"comment PK\x05\x06".as_slice()] {
        let zip = dir.path().join("comment.zip");
        empty_zip(&zip, comment);
        open(&zip);
    }
    let corrupt = dir.path().join("broken.zip");
    std::fs::write(&corrupt, b"not a zip").unwrap();
    assert!(FileModel::list_archive_contents(&corrupt).is_err());
    empty_zip(&corrupt, b"long comment");
    let mut bytes = std::fs::read(&corrupt).unwrap();
    bytes.pop();
    std::fs::write(&corrupt, bytes).unwrap();
    assert!(
        FileModel::list_archive_contents(&corrupt).is_err(),
        "a truncated comment is not a valid empty ZIP"
    );
}
#[test]
fn bl1281_folders_search_and_errors_keep_their_own_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder.zip");
    std::fs::create_dir(&folder).unwrap();
    let mut model = FileModel::new();
    model.navigate_to(folder.to_str().unwrap());
    render(&model, &Theme::dark(), 1.0, ViewMode::List, "", None);
    assert_eq!(
        controls::all()[0].act,
        Act::NewFolder,
        "a directory named .zip is still a folder"
    );
    let zip = dir.path().join("empty.zip");
    empty_zip(&zip, b"");
    let model = open(&zip);
    render(&model, &Theme::dark(), 1.0, ViewMode::List, "missing", None);
    assert_eq!(controls::all()[0].act, Act::ClearSearch);
    render(
        &model,
        &Theme::dark(),
        1.0,
        ViewMode::List,
        "",
        Some("Permission denied"),
    );
    assert_eq!(controls::all()[0].act, Act::ChooseFolder);
}

/// BL1425: archive window empty state must have icon + one sentence + one action
/// button per UX rubric item 4. This test renders an empty archive and asserts
/// all three elements are present in the rendered output.
#[test]
fn bl1425_archive_empty_state_has_icon_sentence_and_button() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("empty.zip");
    empty_zip(&archive, b"BL1425 test archive");
    let model = open(&archive);
    let theme = Theme::dark();
    let frame = render(&model, &theme, 1.0, ViewMode::List, "", None);

    // 1. Button: exactly one control registered, and it is ArchiveParent.
    let hits = controls::all();
    assert_eq!(hits.len(), 1, "BL1425: empty archive must register exactly one action");
    assert_eq!(hits[0].act, Act::ArchiveParent, "BL1425: action must be ArchiveParent");

    // 2. Icon: package outline pixels exist above centre (the zipper region).
    let (cx, cy) = (320i32, 220i32);
    let icon_region = roi(&frame, cx - 24, cy - 60, 48, 48);
    let non_bg_icon = icon_region.iter().filter(|p| **p != rgb_to_u32(theme.bg)).count();
    assert!(
        non_bg_icon > 100,
        "BL1425: icon region must have visible ink (got {} non-bg pixels)",
        non_bg_icon
    );
    // Zipper accent pixels confirm the icon is the archive package, not generic.
    let accent_pixels = icon_region
        .iter()
        .filter(|p| **p == rgb_to_u32(theme.accent))
        .count();
    assert!(
        accent_pixels > 10,
        "BL1425: icon must show zipper accent pixels (got {})",
        accent_pixels
    );

    // 3. Sentence: "This archive is empty." rendered below icon.
    let text_region = roi(&frame, cx - 120, cy + 5, 240, 30);
    let non_bg_text = text_region.iter().filter(|p| **p != rgb_to_u32(theme.bg)).count();
    assert!(
        non_bg_text > 50,
        "BL1425: sentence region must have visible text ink (got {} non-bg pixels)",
        non_bg_text
    );

    // 4. Button has visible fill and label ink.
    let btn = &hits[0];
    let button_region = roi(&frame, btn.x, btn.y, btn.w, btn.h);
    let fill_colour = rgb_to_u32(theme.token("selected").unwrap_or(theme.panel));
    assert!(
        button_region.iter().any(|p| *p == fill_colour),
        "BL1425: button must have selected fill"
    );
    let non_fill = button_region.iter().filter(|p| **p != fill_colour && **p != rgb_to_u32(theme.bg)).count();
    assert!(
        non_fill > 10,
        "BL1425: button must have label ink beyond fill (got {} pixels)",
        non_fill
    );
}
