//! BL456: actual GTK bookmarks, rendered sidebar targets and window input paths.
use super::*;

#[test]
fn bl456_shared_gtk_bookmark_is_a_rendered_navigable_sidebar_target() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("工程 Documents");
    std::fs::create_dir(&folder).unwrap();
    bookmarks::add_bookmark(&folder, "Engineering").unwrap();
    let mut model = FileModel::new();
    let mut sidebar = Sidebar::new();
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    let mut buf = Renderer::new(1200, 1000);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
        &model, &sidebar, &toolbar, &content);
    let target = controls::all().into_iter().find(|h| matches!(&h.act, controls::Act::Place(path, label) if path == &folder.to_string_lossy() && label == "Engineering"))
        .expect("shared GTK bookmark is actually drawn and registered");
    assert!(dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content,
        target.x + target.w / 2, target.y + target.h / 2, (1200, 1000), false));
    assert_eq!(model.current_path_str(), folder.to_str().unwrap());
}

#[test]
fn bl456_sidebar_drop_rename_remove_use_real_shared_file_and_preserve_folder() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("工程 projects");
    let shown = dir.path().join("shown");
    std::fs::create_dir(&source).unwrap();
    std::fs::create_dir(&shown).unwrap();
    std::fs::write(source.join("keep.txt"), "original contents").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(shown.to_str().unwrap());
    let mut sidebar = Sidebar::new();
    let mut content = ContentView::new();
    let mut toolbar = Toolbar::new();
    let mut drag = Some(DndHover::default());
    drag_over(&mut drag, &mut model, &mut content, 80, 100, 1200);
    complete_file_drop(&mut model, &mut sidebar, &mut content, &mut drag, &[source.clone()], (1200, 1000));
    assert!(drag.is_none());
    assert!(!shown.join("工程 projects").exists(), "sidebar drops must not copy into the open directory");
    let shared = std::path::PathBuf::from(tenv::var("HOME").unwrap()).join(".config/gtk-3.0/bookmarks");
    let document = std::fs::read_to_string(&shared).unwrap();
    assert!(document.contains("%E5%B7%A5%E7%A8%8B%20projects"), "GTK URI encodes the real Unicode path");
    assert_eq!(bookmarks::load_bookmarks()[0].path, source);
    let mut buf = Renderer::new(1200, 1000);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    let hit = controls::all().into_iter().find(|hit| matches!(&hit.act, controls::Act::Place(path, _) if path == &source.to_string_lossy())).unwrap();
    let (path, _label) = sidebar.bookmark_at(hit.y + hit.h / 2 - 28).expect("right-click geometry matches the painted bookmark row");
    model.open_bookmark_menu(path, hit.x, hit.y);
    assert!(model.context_menu.as_ref().unwrap().x >= layout::sidebar_w() as i32, "menu is clear of the composited sidebar");
    handle_key(&mut model, &mut content, &mut toolbar, 28, false, false, false);
    assert!(model.bookmark_rename.is_some());
    handle_text(&mut model, "研究 workspace");
    draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    assert_ne!(buf.pixels()[200 * 1200 + 1000], 0, "the dimmed directory stays visible behind the editor");
    let path = std::env::temp_dir().join(format!("sankasi-bl456-{}.png", std::process::id()));
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 1200, 1000);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = buf.pixels().iter().flat_map(|&pixel| [((pixel >> 16) & 255) as u8, ((pixel >> 8) & 255) as u8, (pixel & 255) as u8]).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    eprintln!("BL456 review {}", path.display());
    let save = controls::centre_of(&controls::Act::BookmarkRenameSave).unwrap();
    assert_eq!(controls::all().len(), 2, "rename is modal and registers only its buttons");
    assert!(dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, save.0, save.1, (1200, 1000), false));
    assert!(model.bookmark_rename.is_none());
    assert_eq!(bookmarks::load_bookmarks()[0].label, "研究 workspace");
    assert_eq!(bookmarks::load_bookmarks()[0].path, source, "renaming changes the label, not the folder");
    sidebar.refresh_bookmarks();
    model.open_bookmark_menu(source.clone(), hit.x, hit.y);
    handle_key(&mut model, &mut content, &mut toolbar, 108, false, false, false);
    handle_key(&mut model, &mut content, &mut toolbar, 28, false, false, false);
    assert!(bookmarks::load_bookmarks().is_empty());
    assert_eq!(std::fs::read_to_string(source.join("keep.txt")).unwrap(), "original contents");
    sidebar.refresh_bookmarks();
    draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    assert!(!controls::all().iter().any(|hit| matches!(&hit.act, controls::Act::Place(path, _) if path == &source.to_string_lossy())));
}

#[test]
fn bl456_mutations_keep_other_gtk_entries_and_reject_label_injection() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    tenv::set_var("XDG_CONFIG_HOME", &config);
    let shared = config.join("gtk-3.0/bookmarks");
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    let original = "# another application's entries\nsmb://server/team Shared Team\nfile:///mnt/other Other\n";
    std::fs::write(&shared, original).unwrap();
    let source = dir.path().join("Résumé");
    std::fs::create_dir(&source).unwrap();
    bookmarks::add_bookmark(&source, "Références").unwrap();
    bookmarks::add_bookmark(&source, "duplicate").unwrap();
    assert_eq!(bookmarks::load_bookmarks().len(), 2, "duplicate folders are ignored and remote URIs stay out of local paths");
    assert_eq!(bookmarks::load_bookmarks()[1].label, "Références");
    let before = std::fs::read_to_string(&shared).unwrap();
    assert!(bookmarks::rename_bookmark(&source, "name\nfile:///tmp/injected Injected").is_err());
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), before);
    assert!(bookmarks::rename_bookmark(&source, "Renamed").unwrap());
    assert!(bookmarks::remove_bookmark(&source).unwrap());
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), original, "unrelated GTK lines remain byte-for-byte intact");
    tenv::remove_var("XDG_CONFIG_HOME");
}

#[test]
fn bl456_nonfolders_are_not_bookmarked_and_storage_errors_reach_the_ui() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file.txt");
    std::fs::write(&file, "file").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let mut sidebar = Sidebar::new();
    let mut content = ContentView::new();
    let mut drag = Some(DndHover::default());
    drag_over(&mut drag, &mut model, &mut content, 80, 100, 1200);
    complete_file_drop(&mut model, &mut sidebar, &mut content, &mut drag, &[file.clone()], (1200, 1000));
    assert!(bookmarks::load_bookmarks().is_empty());
    tenv::set_var("XDG_CONFIG_HOME", &file); // A file cannot be a configuration directory.
    let mut drag = Some(DndHover::default());
    drag_over(&mut drag, &mut model, &mut content, 80, 100, 1200);
    complete_file_drop(&mut model, &mut sidebar, &mut content, &mut drag, &[dir.path().to_path_buf()], (1200, 1000));
    assert!(model.error_message.as_deref().unwrap().contains("Could not add bookmark"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "file");
    tenv::remove_var("XDG_CONFIG_HOME");
}

#[test]
fn bl456_rename_cancellation_and_validation_leave_shared_bookmark_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    bookmarks::add_bookmark(dir.path(), "Original").unwrap();
    let mut model = FileModel::new();
    let mut content = ContentView::new();
    let mut toolbar = Toolbar::new();
    model.open_bookmark_menu(dir.path().into(), 20, 400);
    handle_key(&mut model, &mut content, &mut toolbar, 28, false, false, false);
    handle_key(&mut model, &mut content, &mut toolbar, 14, false, false, false);
    assert_eq!(model.bookmark_rename.as_ref().unwrap().text, "");
    handle_key(&mut model, &mut content, &mut toolbar, 28, false, false, false);
    assert!(model.bookmark_rename.is_some(), "failed validation keeps the editor open");
    assert!(model.error_message.as_ref().unwrap().contains("one line"));
    assert_eq!(bookmarks::load_bookmarks()[0].label, "Original");
    handle_text(&mut model, "Different");
    handle_key(&mut model, &mut content, &mut toolbar, 1, false, false, false);
    assert!(model.bookmark_rename.is_none());
    assert!(model.error_message.is_none());
    assert_eq!(bookmarks::load_bookmarks()[0].label, "Original");
}


#[cfg(unix)]
#[test]
fn bl456_sidebar_drop_keeps_non_utf8_folder_bytes_in_the_shared_gtk_uri() {
    use std::os::unix::ffi::OsStringExt;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join(std::ffi::OsString::from_vec(b"project-\xff #100%".to_vec()));
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("keep.txt"), b"original contents").unwrap();
    let mut model = FileModel::new();
    let mut sidebar = Sidebar::new();
    let mut content = ContentView::new();
    let mut drag = Some(DndHover::default());
    drag_over(&mut drag, &mut model, &mut content, 80, 100, 1200);
    complete_file_drop(&mut model, &mut sidebar, &mut content, &mut drag, &[source.clone()], (1200, 1000));
    let entries = bookmarks::load_bookmarks();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, source, "bookmark persistence must not replace raw filename bytes with Unicode replacement characters");
    assert!(entries[0].path.is_dir(), "the stored GTK URI must still address the dropped folder");
    bookmarks::add_bookmark(&source, "Duplicate").unwrap();
    assert_eq!(bookmarks::load_bookmarks().len(), 1, "raw-byte folders are deduplicated too");
    assert!(bookmarks::rename_bookmark(&source, "Renamed folder").unwrap());
    assert_eq!(bookmarks::load_bookmarks()[0].label, "Renamed folder");
    let saved = dir.path().join("saved-bookmarks");
    bookmarks::save_bookmarks_to(&saved, &bookmarks::load_bookmarks()).unwrap();
    assert_eq!(bookmarks::load_bookmarks_from(&saved)[0].path, source, "bulk save must preserve the same URI bytes");
    assert!(bookmarks::remove_bookmark(&source).unwrap());
    assert!(bookmarks::load_bookmarks().is_empty());
    assert_eq!(std::fs::read(source.join("keep.txt")).unwrap(), b"original contents");
}
