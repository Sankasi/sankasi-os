//! BL1769: data classification labels (files-browser-ux.txt p.24): Public, Internal, Confidential, Restricted. The
//! label is read from the extended attribute `user.sankasi.classification` on the file or, failing that, from a folder
//! default (`user.sankasi.classification.default` on the nearest folder above it). It shows as a text-plus-icon badge
//! (never colour alone) in the list, grid, Inspector and conflict dialog, and can be changed from Properties by
//! someone who may write the file; every change is written to the audit log. The badge's final look is design-pending:
//! it uses existing icons and the accent/danger/muted tokens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::icons::{blit_icon, IconCache};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const XATTR: &str = "user.sankasi.classification";
pub const XATTR_DEFAULT: &str = "user.sankasi.classification.default";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Label {
    Public,
    Internal,
    Confidential,
    Restricted,
}

impl Label {
    pub const ALL: [Label; 4] = [Label::Public, Label::Internal, Label::Confidential, Label::Restricted];
    pub fn text(self) -> &'static str {
        match self {
            Label::Public => "Public",
            Label::Internal => "Internal",
            Label::Confidential => "Confidential",
            Label::Restricted => "Restricted",
        }
    }
    pub fn parse(s: &str) -> Option<Label> {
        Label::ALL.into_iter().find(|l| l.text().eq_ignore_ascii_case(s.trim()))
    }
    /// An existing icon that carries the level next to the text (design-pending: final glyphs).
    pub fn icon(self) -> &'static str {
        match self {
            Label::Public => "globe",
            Label::Internal => "home",
            Label::Confidential => "lock",
            Label::Restricted => "shield",
        }
    }
    /// Restricted reads in the danger token, Confidential in the accent, the rest muted.
    pub fn colour(self, theme: &Theme) -> [u8; 3] {
        match self {
            Label::Restricted => theme.token("danger").unwrap_or(theme.danger),
            Label::Confidential => theme.token("accent").unwrap_or(theme.accent),
            _ => theme.token("mut").unwrap_or(theme.mut_),
        }
    }
}

fn get_xattr(path: &Path, name: &str) -> Option<String> {
    let (p, n) = (CString::new(path.as_os_str().as_bytes()).ok()?, CString::new(name).ok()?);
    let mut buf = vec![0u8; 256];
    let r = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    (r >= 0).then(|| String::from_utf8_lossy(&buf[..r as usize]).into_owned())
}

fn set_xattr(path: &Path, name: &str, value: Option<&str>) -> std::io::Result<()> {
    let (p, n) = (CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?, CString::new(name).map_err(std::io::Error::other)?);
    let r = match value {
        Some(v) => unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), v.as_ptr().cast(), v.len(), 0) },
        None => unsafe { libc::removexattr(p.as_ptr(), n.as_ptr()) },
    };
    if r < 0 {
        let e = std::io::Error::last_os_error();
        if value.is_none() && e.raw_os_error() == Some(libc::ENODATA) {
            return Ok(());
        }
        return Err(e);
    }
    Ok(())
}

/// The file's own label, else its nearest folder default.
pub fn label_of(path: &Path) -> Option<Label> {
    if let Some(l) = get_xattr(path, XATTR).and_then(|v| Label::parse(&v)) {
        return Some(l);
    }
    let mut dir = path.parent();
    while let Some(d) = dir {
        if let Some(l) = get_xattr(d, XATTR_DEFAULT).and_then(|v| Label::parse(&v)) {
            return Some(l);
        }
        dir = d.parent();
    }
    None
}

/// Whether the current user may change this file's label (they can write the file's attributes).
pub fn may_change(path: &Path) -> bool {
    let Ok(p) = CString::new(path.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(p.as_ptr(), libc::W_OK) == 0 }
}

/// Change (or with `None` clear) a file's label and record it in the audit log.
pub fn set_label(path: &Path, label: Option<Label>) -> Result<(), String> {
    if !may_change(path) {
        return Err("You do not have the right to change this label.".into());
    }
    let before = label_of(path);
    set_xattr(path, XATTR, label.map(Label::text)).map_err(|e| format!("The label could not be saved: {e}"))?;
    crate::provenance::audit("Files", &format!("classification {} -> {}", before.map(Label::text).unwrap_or("none"), label.map(Label::text).unwrap_or("none")), path);
    Ok(())
}

/// Set a folder's default label for files inside it.
pub fn set_folder_default(dir: &Path, label: Option<Label>) -> Result<(), String> {
    if !may_change(dir) {
        return Err("You do not have the right to change this label.".into());
    }
    set_xattr(dir, XATTR_DEFAULT, label.map(Label::text)).map_err(|e| format!("The default label could not be saved: {e}"))?;
    crate::provenance::audit("Files", &format!("classification default -> {}", label.map(Label::text).unwrap_or("none")), dir);
    Ok(())
}

/// Per-path lookups for painting, refreshed every couple of seconds.
#[derive(Default)]
pub struct LabelCache {
    seen: std::cell::RefCell<HashMap<PathBuf, (Instant, Option<Label>)>>,
}

impl LabelCache {
    pub fn get(&self, path: &Path) -> Option<Label> {
        let mut m = self.seen.borrow_mut();
        if let Some((t, v)) = m.get(path) {
            if t.elapsed() < Duration::from_secs(2) {
                return *v;
            }
        }
        let v = label_of(path);
        m.insert(path.to_path_buf(), (Instant::now(), v));
        v
    }
    pub fn forget(&self) {
        self.seen.borrow_mut().clear();
    }
}

/// Width a badge for `label` would take at the current font.
pub fn badge_width(font: &FontCache, label: Label) -> i32 {
    font.measure(label.text()).ceil() as i32 + 8 + 16 + 6
}

/// Draw the badge (icon and text, never colour alone) with its left edge at `x`, 18 px tall, centred in a row of height
/// `row_h` starting at `y`. Returns the x after the badge.
#[allow(clippy::too_many_arguments)]
pub fn draw_badge(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, label: Label, x: i32, y: i32, row_h: i32) -> i32 {
    let (h, w) = (18, badge_width(font, label));
    let by = y + (row_h - h) / 2;
    let c = label.colour(theme);
    buf.fill_rounded_rect(x, by, w as u32, h as u32, 9, sankasi_toolkit::anim::mix(theme.bg, c, 0.18));
    if let Some(bmp) = icons.get(label.icon(), 12, c) {
        blit_icon(buf, &bmp, x + 5, by + 3);
    }
    let base = sankasi_toolkit::text::baseline_for_row(font, by, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 5 + 12 + 4, base, label.text(), c);
    x + w + 4
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A temp dir on a filesystem with user xattrs.
    pub(crate) fn xdir() -> tempfile::TempDir {
        for base in [std::env::temp_dir(), PathBuf::from("/var/tmp"), PathBuf::from("/dev/shm"), PathBuf::from("/data")] {
            if let Ok(d) = tempfile::tempdir_in(&base) {
                let probe = d.path().join("p");
                std::fs::write(&probe, "x").unwrap();
                if set_xattr(&probe, XATTR, Some("Public")).is_ok() {
                    return d;
                }
            }
        }
        panic!("no filesystem with user xattrs");
    }

    #[test]
    fn labels_come_from_the_xattr_or_the_folder_default_and_unlabelled_files_have_none() {
        let d = xdir();
        crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", d.path().join("audit.log"));
        for (i, l) in Label::ALL.iter().enumerate() {
            let p = d.path().join(format!("f{i}.txt"));
            std::fs::write(&p, "x").unwrap();
            set_xattr(&p, XATTR, Some(l.text())).unwrap();
            assert_eq!(label_of(&p), Some(*l));
        }
        let plain = d.path().join("plain.txt");
        std::fs::write(&plain, "x").unwrap();
        assert_eq!(label_of(&plain), None, "no badge for unlabelled files");
        let sub = d.path().join("hr");
        std::fs::create_dir_all(sub.join("deep")).unwrap();
        set_folder_default(&sub, Some(Label::Confidential)).unwrap();
        let inherited = sub.join("deep/contract.pdf");
        std::fs::write(&inherited, "x").unwrap();
        assert_eq!(label_of(&inherited), Some(Label::Confidential), "the folder default reaches nested files");
        set_xattr(&inherited, XATTR, Some("restricted")).unwrap();
        assert_eq!(label_of(&inherited), Some(Label::Restricted), "the file's own label wins; parsing ignores case");
    }

    #[test]
    fn changing_a_label_writes_the_xattr_records_an_audit_line_and_is_refused_without_the_right() {
        let d = xdir();
        let log = d.path().join("audit.log");
        crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", &log);
        let f = d.path().join("plan.txt");
        std::fs::write(&f, "x").unwrap();
        set_label(&f, Some(Label::Internal)).unwrap();
        assert_eq!(get_xattr(&f, XATTR).as_deref(), Some("Internal"), "stored in the xattr");
        set_label(&f, Some(Label::Restricted)).unwrap();
        assert_eq!(get_xattr(&f, XATTR).as_deref(), Some("Restricted"));
        set_label(&f, None).unwrap();
        assert_eq!(get_xattr(&f, XATTR), None);
        assert_eq!(label_of(&f), None);
        let audit = std::fs::read_to_string(&log).unwrap();
        assert!(audit.contains("classification none -> Internal") && audit.contains("classification Internal -> Restricted") && audit.contains("classification Restricted -> none") && audit.contains("plan.txt"), "{audit}");
        // a file the user cannot write: no right
        std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o444)).unwrap();
        if unsafe { libc::geteuid() } != 0 {
            assert!(!may_change(&f));
            let err = set_label(&f, Some(Label::Public)).unwrap_err();
            assert!(err.contains("do not have the right"), "{err}");
        }
    }

    #[test]
    fn badges_paint_icon_and_text_for_labelled_rows_only() {
        let theme = Theme::dark();
        let render = |label: Option<Label>| {
            let mut f = Renderer::new_scaled_f(300, 40, 1.0);
            f.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            if let Some(l) = label {
                let end = draw_badge(&mut f, &theme, &mut font, &mut IconCache::new(), l, 10, 0, 26);
                assert_eq!(end, 10 + badge_width(&font, l) + 4);
            }
            f.pixels().to_vec()
        };
        let none = render(None);
        let mut seen = vec![];
        for l in Label::ALL {
            let px = render(Some(l));
            assert_ne!(px, none, "{l:?} paints a badge");
            seen.push(px);
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 4, "each level looks different (text and icon, not colour alone)");
        assert!(Label::ALL.iter().all(|l| !l.text().is_empty() && !l.icon().is_empty()));
    }

    #[test]
    fn badges_appear_in_the_list_grid_inspector_properties_and_conflict_dialog_and_properties_changes_the_label() {
        use crate::controls::{perform, Act};
        let d = xdir();
        let log = d.path().join("audit.log");
        crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", &log);
        let secret = d.path().join("secret.txt");
        let plain = d.path().join("plain.txt");
        std::fs::write(&secret, "x").unwrap();
        std::fs::write(&plain, "x").unwrap();
        set_xattr(&secret, XATTR, Some("Restricted")).unwrap();
        let mut model = crate::model::FileModel::new();
        model.navigate_to(d.path().to_str().unwrap());
        let theme = Theme::dark();
        let entries = model.entries().to_vec();
        // list and grid: the labelled row paints more than the plain one at the same place
        for mode in [crate::view::ViewMode::List, crate::view::ViewMode::Grid] {
            let mut view = crate::view::ContentView::new();
            view.set_mode(mode);
            let mut f = Renderer::new_scaled_f(900, 400, 1.0);
            f.clear(theme.bg);
            view.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 900, 400, &entries, "", d.path().to_str().unwrap(), None, None);
            let with = f.pixels().to_vec();
            set_xattr(&secret, XATTR, None).unwrap();
            view.label_cache.forget();
            let mut g = Renderer::new_scaled_f(900, 400, 1.0);
            g.clear(theme.bg);
            view.draw(&mut g, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 900, 400, &entries, "", d.path().to_str().unwrap(), None, None);
            assert_ne!(with, g.pixels(), "{mode:?}: the Restricted badge is painted");
            set_xattr(&secret, XATTR, Some("Restricted")).unwrap();
            view.label_cache.forget();
        }
        // Inspector: the data carries the label as text, and the pane paints a badge for it
        let secret_entry = entries.iter().find(|e| e.name == "secret.txt").unwrap();
        let plain_entry = entries.iter().find(|e| e.name == "plain.txt").unwrap();
        let rows = crate::preview::get(secret_entry).rows.clone();
        assert!(rows.iter().any(|r| r.0 == "Classification" && r.1 == "Restricted"), "{rows:?}");
        assert!(!crate::preview::get(plain_entry).rows.iter().any(|r| r.0 == "Classification"), "no label row for unlabelled files");
        let pane = |e: &crate::model::Entry| {
            let mut f = Renderer::new_scaled_f(300, 700, 1.0);
            f.clear(theme.bg);
            crate::preview::draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 300, 700, Some(e));
            f.pixels().to_vec()
        };
        assert_ne!(pane(secret_entry), pane(plain_entry));
        // Properties: the General tab lists the label and offers "Change" to someone who may write the file
        model.select_index(model.entries().iter().position(|e| e.name == "secret.txt").unwrap());
        model.open_properties();
        let crate::dialogs::ActiveDialog::Properties(p) = model.active_dialog.as_ref().unwrap() else { panic!() };
        assert!(crate::view::properties_general_fields(p).iter().any(|r| r.0 == "CLASSIFICATION" && r.1 == "Restricted"));
        crate::controls::clear();
        let mut f = Renderer::new_scaled_f(900, 700, 1.0);
        f.clear(theme.bg);
        crate::view::draw_active_dialog(&mut f, &theme, &mut FontCache::new(13.0), model.active_dialog.as_ref().unwrap(), 900, 700);
        let change = crate::controls::all().into_iter().map(|h| h.act).find(|a| matches!(a, Act::ClassCycle(_))).expect("a Change control");
        let mut tb = crate::toolbar::Toolbar::new();
        let mut view = crate::view::ContentView::new();
        perform(&change, &mut model, &mut tb, &mut view); // Restricted -> none
        assert_eq!(get_xattr(&secret, XATTR), None);
        perform(&change, &mut model, &mut tb, &mut view); // none -> Public
        assert_eq!(get_xattr(&secret, XATTR).as_deref(), Some("Public"), "the change reaches the xattr");
        let audit = std::fs::read_to_string(&log).unwrap();
        assert!(audit.contains("Restricted -> none") && audit.contains("none -> Public"), "{audit}");
        // conflict dialog: a labelled file's card carries the badge
        let conflict = |name: &str| crate::dialogs::ConflictDialog {
            existing_name: name.into(),
            existing_size: 1,
            existing_modified: std::time::SystemTime::now(),
            existing_parent: d.path().to_string_lossy().into_owned(),
            new_name: "incoming.txt".into(),
            new_size: 1,
            new_modified: std::time::SystemTime::now(),
            new_source: d.path().join("nowhere").to_string_lossy().into_owned(),
            selected_action: crate::dialogs::ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: 0, rename_text: String::new(), rename_edited: false, rename_focus: false,
            // BL3446: the dialog is drawn once it has faded in
            open_instant: std::time::Instant::now() - std::time::Duration::from_secs(1),
        };
        set_xattr(&secret, XATTR, Some("Confidential")).unwrap();
        let dlg = |name: &str| {
            let mut f = Renderer::new_scaled_f(900, 500, 1.0);
            f.clear(theme.bg);
            crate::view::draw_conflict_dialog(&mut f, &theme, &mut FontCache::new(13.0), &conflict(name), 900, 500);
            f.pixels().to_vec()
        };
        assert_ne!(dlg("secret.txt"), dlg("plain.txt"), "the conflict dialog badges a labelled file");
    }
}
