//! BL1919: when the detected content type differs from the name, Properties, Preview and Open with say so, and Open with lists
//! the detected type's handlers only after the person confirms.
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("contract.txt"), b"%PDF-1.7\n1 0 obj\n").unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&[0u8; 32]);
    std::fs::write(d.path().join("holiday.jpg"), &png).unwrap();
    std::fs::write(d.path().join("notes.txt"), "just text\n").unwrap();
    let data = tempfile::tempdir().unwrap();
    let a = data.path().join("applications");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::write(a.join("editor.desktop"), "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\nMimeType=text/plain;\n").unwrap();
    std::fs::write(a.join("viewer.desktop"), "[Desktop Entry]\nType=Application\nName=Viewer\nExec=viewer %f\nMimeType=image/png;image/jpeg;\n").unwrap();
    std::fs::write(a.join("pdfapp.desktop"), "[Desktop Entry]\nType=Application\nName=PDF Reader\nExec=pdf %f\nMimeType=application/pdf;\n").unwrap();
    crate::tenv::set_var("XDG_DATA_HOME", data.path());
    crate::tenv::set_var("XDG_DATA_DIRS", data.path());
    (d, data)
}

fn select(m: &mut FileModel, name: &str) {
    let i = m.entries().iter().position(|e| e.name == name).unwrap();
    m.select_index(i);
}

#[test]
fn bl1919_the_notice_names_the_detected_type_and_a_matching_file_has_none() {
    let (d, _data) = fixture();
    let n = crate::mime_sniff::mismatch_notice(&d.path().join("contract.txt")).expect("PDF bytes named .txt");
    assert_eq!(n.detected, "application/pdf");
    assert!(n.text.starts_with("Type differs from name") && n.text.contains("PDF document") && n.text.contains("application/pdf"), "{}", n.text);
    let n = crate::mime_sniff::mismatch_notice(&d.path().join("holiday.jpg")).expect("PNG bytes named .jpg");
    assert_eq!(n.detected, "image/png");
    assert!(n.text.contains("PNG image"));
    assert!(crate::mime_sniff::mismatch_notice(&d.path().join("notes.txt")).is_none());

    // Properties shows the line
    let mut m = FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    for (file, want) in [("contract.txt", Some("application/pdf")), ("holiday.jpg", Some("image/png")), ("notes.txt", None)] {
        select(&mut m, file);
        m.open_properties();
        let ActiveDialog::Properties(p) = m.active_dialog.as_ref().unwrap() else { panic!() };
        let rows = crate::view::properties_general_fields(p);
        let notice = rows.iter().find(|r| r.0 == "NOTICE").map(|r| r.1.clone());
        match want {
            Some(t) => assert!(notice.as_deref().is_some_and(|x| x.starts_with("Type differs from name") && x.contains(t)), "{file}: {notice:?}"),
            None => assert!(notice.is_none(), "a matching file shows no notice"),
        }
        m.close_dialog();
    }
}

#[test]
fn bl1919_preview_shows_the_line_for_a_mismatched_file_only() {
    let (d, _data) = fixture();
    let mut m = FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    let theme = Theme::dark();
    let warn = sankasi_toolkit::render::rgb_to_u32(theme.token("warn").unwrap_or(theme.warn));
    let ink = |name: &str| {
        let e = m.entries().iter().find(|e| e.name == name).unwrap().clone();
        let mut buf = Renderer::new(420, 520);
        buf.clear(theme.bg);
        controls::clear();
        crate::preview::draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, 420, 520, Some(&e));
        buf.pixels().iter().filter(|p| **p == warn).count()
    };
    let e = m.entries().iter().find(|e| e.name == "contract.txt").unwrap().clone();
    assert!(crate::preview::notice_for(&e).unwrap().starts_with("Type differs from name"));
    assert!(ink("contract.txt") > 20, "the notice is painted in the warning colour");
    assert_eq!(ink("notes.txt"), 0, "a matching file paints no notice");
}

#[test]
fn bl1919_open_with_offers_the_detected_handlers_only_after_confirmation() {
    let (d, _data) = fixture();
    let mut m = FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    let names = |m: &FileModel| -> Vec<String> {
        let Some(ActiveDialog::OpenWith(ow)) = m.active_dialog.as_ref() else { panic!("open with") };
        ow.apps.iter().map(|a| a.name.clone()).collect()
    };
    let theme = Theme::dark();
    let paint = |m: &FileModel| {
        controls::clear();
        let mut buf = Renderer::new(900, 700);
        buf.clear(theme.bg);
        crate::view::draw_active_dialog(&mut buf, &theme, &mut FontCache::new(13.0), m.active_dialog.as_ref().unwrap(), 900, 700);
    };
    select(&mut m, "contract.txt");
    m.open_with_dialog();
    assert_eq!(names(&m), ["Editor"], "before confirming: the name's handlers only, no PDF handler");
    paint(&m);
    assert!(controls::all().iter().any(|h| h.act == Act::OpenWithDetected), "the confirmation is offered");
    let mut tb = crate::toolbar::Toolbar::new();
    let mut view = crate::view::ContentView::new();
    controls::perform(&Act::OpenWithDetected, &mut m, &mut tb, &mut view);
    assert_eq!(names(&m), ["PDF Reader"], "after confirming: the detected type's handlers");
    paint(&m);
    assert!(!controls::all().iter().any(|h| h.act == Act::OpenWithDetected), "nothing left to confirm");
    m.close_dialog();
    // a matching file: no confirmation, its own handlers
    select(&mut m, "notes.txt");
    m.open_with_dialog();
    assert_eq!(names(&m), ["Editor"]);
    paint(&m);
    assert!(!controls::all().iter().any(|h| h.act == Act::OpenWithDetected));
}
