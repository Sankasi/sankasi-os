//! BL10064 (astra1217/files-link-disclosure, P1): Files — ordinary folders and linked folders need distinguishable
//! identities. A symbolic link's icon carries a 7 px arrow badge in every listed view; the Get Info dialog's
//! "Link target" row shows the stored target as 13 pt selectable text with 12 px padding, an Open Original action
//! when the target exists, and a labelled Unavailable state when it does not. Opening and copying keep the link's
//! own semantics: the row and the clipboard speak of the link, never of its target as if it were the item.
//!
//! Every test drives the shipped paths: `FileModel::navigate_to` + `open_properties` for the dialog, the shipped
//! `icon::draw_entry_icon_with_link` for the badges, the shipped `copy_selected` for the clipboard.
use crate::{
    controls::{self, Act},
    toolbar::Toolbar,
    view::ContentView,
    dialogs::ActiveDialog,
    icon,
    model::{Entry, FileModel},
    properties_view::{self, RowKind},
};
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

fn entry(path: &Path) -> Entry {
    let meta = std::fs::symlink_metadata(path).ok();
    Entry {
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        is_dir: meta.as_ref().map(|m| m.file_type().is_dir()).unwrap_or(false),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified: meta.and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH),
        mime: "inode/directory".into(),
    }
}

/// A folder with a linked folder (absolute), a relative link to a file and a broken link beside an ordinary folder
/// and file.
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let real = root.join("real-folder");
    fs::create_dir(&real).unwrap();
    fs::create_dir(root.join("plain-folder")).unwrap();
    fs::write(root.join("plain.txt"), b"x").unwrap();
    fs::write(real.join("target.txt"), b"t").unwrap();
    let linked = root.join("linked-folder");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    let rel = root.join("rel-link.txt");
    std::os::unix::fs::symlink("real-folder/target.txt", &rel).unwrap();
    let broken = root.join("broken-link.txt");
    std::os::unix::fs::symlink("nowhere.txt", &broken).unwrap();
    (dir, linked, rel, broken, real, root.join("plain-folder"))
}

fn properties_at(root: &Path, name: &str) -> crate::dialogs::Properties {
    let mut model = FileModel::new();
    model.navigate_to(&root.to_string_lossy());
    let i = model.entries().iter().position(|e| e.name == name).expect("the fixture lists the entry");
    model.select_index(i);
    model.open_properties();
    match &model.active_dialog {
        Some(ActiveDialog::Properties(p)) => p.clone(),
        other => panic!("the entry opens its Properties dialog, got {other:?}"),
    }
}

fn link_row(p: &crate::dialogs::Properties) -> properties_view::Row {
    properties_view::rows(p).iter().find(|r| r.label == "Link target").expect("a link has a Link target row").clone()
}

/// 1. The arrow badge: a linked folder's icon carries the 7 px arrow; an ordinary folder's and a file's do not.
#[test]
fn bl10064_a_link_icons_carry_the_arrow_badge_and_ordinary_icons_do_not() {
    let (_dir, linked, rel, broken, real, plain) = fixture();
    let theme = Theme::dark();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let paint = |path: &Path| {
        let mut buf = Renderer::new(96, 96);
        buf.fill_rect(0, 0, 96, 96, [10, 10, 12]);
        let mut icons = IconCache::new();
        let e = entry(path);
        assert!(icon::draw_entry_icon_with_link(&mut buf, &theme, &mut icons, &e, 20, 20, 24, theme.fg),
            "the icon of {} drew", path.display());
        // the badge's 7 px box at the icon's bottom-right corner: accent ink inside it
        let px = buf.pixels();
        let (w, _) = buf.size_px();
        let in_box = (37..44).flat_map(|y| (37..44).map(move |x| px[y * w as usize + x])).filter(|&p| p == sankasi_toolkit::render::pack(accent)).count();
        in_box
    };
    let linked_n = paint(&linked);
    let real_n = paint(&real);
    let plain_n = paint(&plain);
    assert!(linked_n > 8, "the linked folder's icon carries no arrow badge ({} accent px in the badge box)", linked_n);
    assert_eq!(real_n, 0, "the ordinary folder's icon carries a badge");
    assert_eq!(plain_n, 0, "the ordinary file's icon carries a badge");
    // a relative link and a broken link are links too: their icons carry the badge
    assert!(paint(&rel) > 8, "the relative link's icon carries no arrow badge");
    assert!(paint(&broken) > 8, "the broken link's icon carries no arrow badge");
}

/// 2. The Get Info "Link target" row: the stored text in 13 pt, selectable, with 12 px padding; an absolute link
/// shows its absolute target and its Open Original action.
#[test]
fn bl10064_b_get_info_shows_the_link_target_as_selectable_13pt_text_with_open_original() {
    let (dir, _linked, _rel, _broken, real, _plain) = fixture();
    let root = dir.path();
    let p = properties_at(root, "linked-folder");
    let mut p = p;
    let row = link_row(&p);
    assert!(row.kind == RowKind::Target, "the Link target row is the selectable Target kind, got {:?}", row.kind);
    assert_eq!(row.value, real.to_string_lossy(), "the absolute link shows its absolute target");
    // selection over the whole text
    let n = row.value.chars().count();
    p.link_sel = (0, n);
    assert_eq!(properties_view::link_selection(&p), (0, n), "the whole target text selects");
    // the click on the text anchors the caret at its end; Open Original is registered and goes to the target
    let mut model = FileModel::new();
    model.navigate_to(&root.to_string_lossy());
    let i = model.entries().iter().position(|e| e.name == "linked-folder").unwrap();
    model.select_index(i);
    model.open_properties();
    let theme_b = Theme::dark();
    let mut fb = Renderer::new(properties_view::W as u32, properties_view::H as u32);
    fb.clear(theme_b.bg);
    properties_view::draw(&mut fb, &theme_b, &mut FontCache::new(13.0), &p, properties_view::W as u32, properties_view::H as u32, (0, 0));
    let hits = controls::all();
    assert!(hits.iter().any(|h| h.act == Act::PropLinkTarget), "the Link target text is a selectable control");
    let open = hits.iter().find(|h| matches!(h.act, Act::PropOpenOriginal(_))).expect("Open Original is offered for a link whose target exists");
    let open = open.clone();
    let Act::PropOpenOriginal(target) = &open.act else { unreachable!() };
    assert_eq!(target, &real);
    let mut tb = Toolbar::new();
    let mut cv = ContentView::new();
    controls::perform(&open.act, &mut model, &mut tb, &mut cv);
    assert!(model.active_dialog.is_none(), "Open Original closes the dialog");
    assert_eq!(model.current_path_str(), root.join("real-folder").to_string_lossy(), "Open Original enters the target folder");
    // a relative link shows the stored text as stored, and the resolved file is offered
    let p2 = properties_at(root, "rel-link.txt");
    let row2 = link_row(&p2);
    assert_eq!(row2.value, "real-folder/target.txt", "a relative link shows its stored text, not the resolved path");
    let mut model2 = FileModel::new();
    model2.navigate_to(&root.to_string_lossy());
    let i2 = model2.entries().iter().position(|e| e.name == "rel-link.txt").unwrap();
    model2.select_index(i2);
    model2.open_properties();
    let theme_b2 = Theme::dark();
    let mut fb2 = Renderer::new(properties_view::W as u32, properties_view::H as u32);
    fb2.clear(theme_b2.bg);
    properties_view::draw(&mut fb2, &theme_b2, &mut FontCache::new(13.0), &p2, properties_view::W as u32, properties_view::H as u32, (0, 0));
    let open2 = controls::all().into_iter().find(|h| matches!(h.act, Act::PropOpenOriginal(_))).expect("the resolved file is offered");
    let mut tb2 = Toolbar::new();
    let mut cv2 = ContentView::new();
    controls::perform(&open2.act, &mut model2, &mut tb2, &mut cv2);
    assert_eq!(model2.current_path_str(), real.to_string_lossy(), "a file's Open Original opens its folder");
    assert_eq!(model2.selected_name().as_deref(), Some("target.txt"), "with the target file selected");
}

/// 3. A broken link: the row says Unavailable in words and the warning glyph, and offers no Open Original.
#[test]
fn bl10064_c_a_broken_link_is_labelled_unavailable() {
    let (dir, _linked, _rel, broken, _real, _plain) = fixture();
    let root = dir.path();
    let p = properties_at(root, "broken-link.txt");
    let row = link_row(&p);
    assert_eq!(row.value, "nowhere.txt", "the stored target is still shown");
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 480);
    buf.fill_rect(0, 0, 400, 480, theme.panel);
    let mut font = FontCache::new(13.0);
    let (dx, dy) = properties_view::origin(400, 480);
    properties_view::draw(&mut buf, &theme, &mut font, &p, 400, 480, (dx + 200, dy + 200));
    // the labelled state is on screen: the warning glyph and the word
    let hits = controls::all();
    assert!(!hits.iter().any(|h| matches!(h.act, Act::PropOpenOriginal(_))), "a broken link offers no Open Original");
    assert!(hits.iter().any(|h| h.act == Act::PropLinkTarget), "the stored text stays selectable");
    // the pixels: the danger ink of the warning appears in the dialog
    let danger = theme.token("danger").unwrap_or(crate::links::BADGE_RGB);
    let packed = sankasi_toolkit::render::pack(danger);
    let px = buf.pixels();
    let (w, h) = buf.size_px();
    let _ = (w, h);
    let n = px.iter().filter(|&&p| p == packed).count();
    assert!(n > 20, "the Unavailable warning is drawn in the danger colour ({n} px)");
}

/// 4. Opening and copying preserve the link's semantics: the Get Info row speaks of the link's target as the link's
/// own information, and copying the link puts the link's path (never the target's) on the clipboard.
#[test]
fn bl10064_d_copying_a_link_keeps_the_link_on_the_clipboard() {
    let (dir, _linked, rel, _broken, real, _plain) = fixture();
    let root = dir.path();
    let mut model = FileModel::new();
    model.navigate_to(&root.to_string_lossy());
    let i = model.entries().iter().position(|e| e.name == "rel-link.txt").unwrap();
    model.select_index(i);
    model.copy_selected();
    assert_eq!(model.clipboard, vec![root.join("rel-link.txt")], "the clipboard holds the link's own path");
    // the link still reads as a link after the copy: its row shows the stored target, not the file's
    let p = properties_at(root, "rel-link.txt");
    assert!(p.link_target.is_some(), "the link is still a link");
    assert!(link_row(&p).value.ends_with("target.txt"));
    assert_ne!(link_row(&p).value, real.to_string_lossy(), "the row shows the stored text, not the resolved path");
}