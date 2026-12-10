//! BL1598: tags (files-browser-ux.txt p.03 Organize: Tags, p.19 xattr: user tags). Tags are stored as the
//! `user.sankasi.tags` extended attribute (newline separated), so they follow a rename and travel with the file on
//! filesystems that keep xattrs. On volumes without user xattr support a local index (`tags-index.json`, keyed by path)
//! is used instead; `limitation` states what that costs. Tag colours are "design spec (pending)": the accent is used.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Entry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const XATTR: &str = "user.sankasi.tags";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Xattr,
    Index,
}

/// The stated limitation of the index fallback, shown wherever tags are edited on such a volume.
pub fn limitation(b: Backend) -> Option<&'static str> {
    match b {
        Backend::Xattr => None,
        Backend::Index => Some("This volume does not keep extended attributes: tags are kept in a local index and will not follow the file to another computer or if another program moves it."),
    }
}

/// Trim, drop empties and separators, de-duplicate (case-insensitively, first spelling wins).
pub fn normalise(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.replace(['\n', '\r', ','], " ").trim().to_string();
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    out
}

fn cpath(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path has a NUL"))
}

fn get_xattr(path: &Path) -> Option<Vec<String>> {
    let (p, n) = (cpath(path).ok()?, CString::new(XATTR).ok()?);
    let mut buf = vec![0u8; 4096];
    let r = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    if r < 0 {
        return None;
    }
    buf.truncate(r as usize);
    Some(String::from_utf8_lossy(&buf).split('\n').filter(|s| !s.is_empty()).map(String::from).collect())
}

fn set_xattr(path: &Path, tags: &[String]) -> io::Result<()> {
    let (p, n) = (cpath(path)?, CString::new(XATTR).unwrap());
    let r = if tags.is_empty() {
        unsafe { libc::removexattr(p.as_ptr(), n.as_ptr()) }
    } else {
        let v = tags.join("\n");
        unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), v.as_ptr().cast(), v.len(), 0) }
    };
    if r < 0 {
        let e = io::Error::last_os_error();
        // removing a tag set that was never there is fine
        if tags.is_empty() && e.raw_os_error() == Some(libc::ENODATA) {
            return Ok(());
        }
        return Err(e);
    }
    Ok(())
}

pub struct TagStore {
    index_path: PathBuf,
    /// Skip xattrs entirely (tests, and volumes known not to support them).
    force_index: bool,
}

impl TagStore {
    pub fn new() -> Self {
        let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
        });
        Self { index_path: cfg.join("sankasi/files/tags-index.json"), force_index: false }
    }

    pub fn with_index(index_path: PathBuf, force_index: bool) -> Self {
        Self { index_path, force_index }
    }

    fn load_index(&self) -> BTreeMap<String, Vec<String>> {
        std::fs::read_to_string(&self.index_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save_index(&self, idx: &BTreeMap<String, Vec<String>>) -> io::Result<()> {
        if let Some(d) = self.index_path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&self.index_path, serde_json::to_string_pretty(idx).map_err(io::Error::other)?)
    }

    /// Set the tags of `path` (empty clears them). Returns the backend that holds them.
    pub fn set_tags(&self, path: &Path, tags: &[String]) -> io::Result<Backend> {
        let tags = normalise(tags);
        let key = path.to_string_lossy().to_string();
        if !self.force_index && set_xattr(path, &tags).is_ok() {
            let mut idx = self.load_index();
            if idx.remove(&key).is_some() {
                self.save_index(&idx)?;
            }
            return Ok(Backend::Xattr);
        }
        let mut idx = self.load_index();
        if tags.is_empty() {
            idx.remove(&key);
        } else {
            idx.insert(key, tags);
        }
        self.save_index(&idx)?;
        Ok(Backend::Index)
    }

    pub fn tags(&self, path: &Path) -> Vec<String> {
        if !self.force_index {
            if let Some(t) = get_xattr(path) {
                return t;
            }
        }
        self.load_index().get(path.to_string_lossy().as_ref()).cloned().unwrap_or_default()
    }

    /// Which backend `tags` would come from for `path` right now (Index when it has no xattr).
    pub fn backend_of(&self, path: &Path) -> Backend {
        if !self.force_index && get_xattr(path).is_some() { Backend::Xattr } else { Backend::Index }
    }

    /// A file moved or was renamed: xattr tags travel with the inode; index entries are re-keyed.
    pub fn renamed(&self, from: &Path, to: &Path) {
        if !self.index_path.exists() {
            return;
        }
        let mut idx = self.load_index();
        let (f, t) = (from.to_string_lossy().to_string(), to.to_string_lossy().to_string());
        // a renamed folder carries every indexed path below it
        let moved: Vec<String> = idx.keys().filter(|k| **k == f || k.starts_with(&format!("{f}/"))).cloned().collect();
        if moved.is_empty() {
            return;
        }
        for k in moved {
            let v = idx.remove(&k).unwrap();
            idx.insert(format!("{t}{}", &k[f.len()..]), v);
        }
        let _ = self.save_index(&idx);
    }
}

/// A predicate for `FileModel::set_entry_filter`: entries carrying `tag` (case-insensitive) pass.
pub fn tag_filter(store: std::rc::Rc<TagStore>, tag: &str) -> Box<dyn Fn(&Entry) -> bool> {
    let tag = tag.to_lowercase();
    Box::new(move |e| store.tags(&e.path).iter().any(|t| t.to_lowercase() == tag))
}

/// Filter the model to one tag (`None` clears the filter).
pub fn apply_filter(model: &mut crate::model::FileModel, store: std::rc::Rc<TagStore>, tag: Option<&str>) {
    model.set_entry_filter(tag.map(|t| tag_filter(store, t)), crate::model::FilterMode::Hide);
}

/// The tags column text for the details table.
pub fn column_text(tags: &[String]) -> String {
    tags.join(", ")
}

/// Per-path tag lookups for painting, refreshed every couple of seconds so a repaint does not hit the disk per row.
pub struct TagCache {
    store: TagStore,
    seen: std::cell::RefCell<HashMap<PathBuf, (Instant, Vec<String>)>>,
}

impl Default for TagCache {
    fn default() -> Self {
        Self { store: TagStore::new(), seen: Default::default() }
    }
}

impl TagCache {
    pub fn with_store(store: TagStore) -> Self {
        Self { store, seen: Default::default() }
    }
    pub fn get(&self, path: &Path) -> Vec<String> {
        let mut m = self.seen.borrow_mut();
        if let Some((t, v)) = m.get(path) {
            if t.elapsed() < Duration::from_secs(2) {
                return v.clone();
            }
        }
        let v = self.store.tags(path);
        m.insert(path.to_path_buf(), (Instant::now(), v.clone()));
        v
    }
}

/// Draw tag chips starting at `x`, vertically centred in the row at `row_y`, never past `max_x`. Returns the end x.
#[allow(clippy::too_many_arguments)]
pub fn draw_chips(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, tags: &[String], x: i32, row_y: i32, row_h: i32, max_x: i32) -> i32 {
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let fill = sankasi_toolkit::anim::mix(theme.bg, accent, 0.22);
    let h = 18;
    let mut cx = x;
    for t in tags {
        let label = crate::view::fit_cell_text(font, t, 96);
        let w = font.measure(&label).ceil() as i32 + 12;
        if cx + w > max_x {
            break;
        }
        buf.fill_rounded_rect(cx, row_y + (row_h - h) / 2, w as u32, h as u32, 9, fill);
        let base = sankasi_toolkit::text::baseline_for_row(font, row_y + (row_h - h) / 2, h as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx + 6, base, &label, accent);
        cx += w + 4;
    }
    cx
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::icons::IconCache;

    /// A temp dir on a filesystem that keeps user xattrs (the test needs a real one).
    fn xattr_dir() -> tempfile::TempDir {
        for base in [std::env::temp_dir(), PathBuf::from("/var/tmp"), PathBuf::from("/dev/shm"), PathBuf::from("/data")] {
            if let Ok(d) = tempfile::tempdir_in(&base) {
                let probe = d.path().join("probe");
                std::fs::write(&probe, "x").unwrap();
                if set_xattr(&probe, &["p".into()]).is_ok() {
                    return d;
                }
            }
        }
        panic!("no writable filesystem with user xattr support found for the tags test");
    }

    fn raw_getxattr(path: &Path) -> Option<String> {
        let (p, n) = (cpath(path).unwrap(), CString::new(XATTR).unwrap());
        let mut buf = [0u8; 256];
        let r = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
        (r >= 0).then(|| String::from_utf8_lossy(&buf[..r as usize]).to_string())
    }

    #[test]
    fn xattr_tag_round_trips_through_getxattr_and_follows_a_rename() {
        let d = xattr_dir();
        let idx = d.path().join("idx.json");
        let store = TagStore::with_index(idx.clone(), false);
        let f = d.path().join("report.txt");
        std::fs::write(&f, "x").unwrap();
        assert_eq!(store.set_tags(&f, &["Work".into(), "urgent".into(), "work".into()]).unwrap(), Backend::Xattr);
        assert_eq!(raw_getxattr(&f).as_deref(), Some("Work\nurgent"), "stored as a user.* xattr, de-duplicated");
        assert_eq!(store.tags(&f), ["Work", "urgent"]);
        let g = d.path().join("renamed.txt");
        std::fs::rename(&f, &g).unwrap();
        store.renamed(&f, &g);
        assert_eq!(store.tags(&g), ["Work", "urgent"], "the tag follows the rename");
        assert!(!idx.exists(), "no index needed when xattrs work");
        store.set_tags(&g, &[]).unwrap();
        assert!(store.tags(&g).is_empty() && raw_getxattr(&g).is_none(), "clearing removes the attribute");
    }

    #[test]
    fn no_xattr_volume_uses_the_index_fallback_states_its_limitation_and_survives_rename() {
        let d = tempfile::tempdir().unwrap();
        let idx = d.path().join("idx.json");
        let store = TagStore::with_index(idx.clone(), true);
        let f = d.path().join("a.txt");
        std::fs::write(&f, "x").unwrap();
        let b = store.set_tags(&f, &["trip".into()]).unwrap();
        assert_eq!(b, Backend::Index);
        assert!(limitation(b).unwrap().contains("will not follow the file"), "limitation is stated");
        assert!(limitation(Backend::Xattr).is_none());
        assert_eq!(store.backend_of(&f), Backend::Index);
        // a fresh store instance reads the persisted index
        assert_eq!(TagStore::with_index(idx.clone(), true).tags(&f), ["trip"]);
        let g = d.path().join("b.txt");
        std::fs::rename(&f, &g).unwrap();
        store.renamed(&f, &g);
        assert_eq!(store.tags(&g), ["trip"], "index entry re-keyed on rename");
        assert!(store.tags(&f).is_empty());
        store.set_tags(&g, &[]).unwrap();
        assert!(store.tags(&g).is_empty());
    }

    #[test]
    fn a_real_unsupported_target_falls_back_to_the_index() {
        // /proc files reject xattrs: the same code path as a volume without them
        let d = tempfile::tempdir().unwrap();
        let store = TagStore::with_index(d.path().join("i.json"), false);
        let p = Path::new("/proc/self/status");
        if set_xattr(p, &["x".into()]).is_err() {
            assert_eq!(store.set_tags(p, &["x".into()]).unwrap(), Backend::Index);
            assert_eq!(store.tags(p), ["x"]);
        }
    }

    #[test]
    fn filter_by_tag_hides_other_files_in_the_model() {
        let d = tempfile::tempdir().unwrap();
        let idx_dir = tempfile::tempdir().unwrap();
        let store = std::rc::Rc::new(TagStore::with_index(idx_dir.path().join("i.json"), true));
        for n in ["one.txt", "two.txt", "three.txt"] {
            std::fs::write(d.path().join(n), "x").unwrap();
        }
        store.set_tags(&d.path().join("two.txt"), &["Keep".into()]).unwrap();
        let mut m = crate::model::FileModel::new();
        m.navigate_to(d.path().to_str().unwrap());
        assert_eq!(m.entries().len(), 3);
        apply_filter(&mut m, store.clone(), Some("keep"));
        assert_eq!(m.entries().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["two.txt"]);
        apply_filter(&mut m, store, None);
        assert_eq!(m.entries().len(), 3);
        assert_eq!(column_text(&["a".into(), "b".into()]), "a, b");
    }

    #[test]
    fn headless_chips_are_drawn_on_the_row() {
        let theme = Theme::dark();
        let draw = |tags: &[String]| {
            let mut f = Renderer::new_scaled_f(400, 40, 1.0);
            f.clear(theme.bg);
            let end = draw_chips(&mut f, &theme, &mut FontCache::new(13.0), tags, 10, 0, 26, 390);
            let _ = IconCache::new();
            (f.pixels().to_vec(), end)
        };
        let (none, e0) = draw(&[]);
        let (some, e1) = draw(&["Work".into(), "Home".into()]);
        assert_eq!(e0, 10);
        assert!(e1 > 10 + 40, "two chips take room");
        assert_ne!(none, some);
        let (clipped, e2) = draw(&["Work".into(), "Home".into()]);
        assert_eq!(clipped, some);
        assert_eq!(e2, e1);
    }
}
