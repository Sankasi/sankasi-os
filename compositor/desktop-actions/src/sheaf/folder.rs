//! A sheaf's folder model (desktop-sheaf.md section 11.1): the metadata of the visible items from the folder's last
//! enumeration, kept so that unfurling does not read the folder, and refreshed in place when the folder changes.
//!
//! [`FolderModel::open`] enumerates once. Every later read goes through [`FolderModel::refresh_if_changed`], which only
//! reads the directory after an inotify event on it; [`FolderModel::reads`] counts the enumerations, so a test can show
//! that unfurling is not one of them. The inotify descriptor is exposed for the desktop client poll loop.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The arc shows at most this many cards (11 items and an overflow card), section 4.4.
pub const VISIBLE_CARD_CAP: usize = 12;

/// What an item is, for its kind glyph (section 11.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Image,
    Document,
    Audio,
    Video,
    Archive,
    Other,
}

impl Kind {
    pub fn of(path: &Path, is_dir: bool) -> Kind {
        if is_dir {
            return Kind::Folder;
        }
        match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp") => Kind::Image,
            Some("pdf" | "txt" | "md" | "doc" | "docx" | "odt" | "rtf") => Kind::Document,
            Some("mp3" | "flac" | "ogg" | "wav" | "m4a") => Kind::Audio,
            Some("mp4" | "mkv" | "webm" | "mov" | "avi") => Kind::Video,
            Some("zip" | "tar" | "gz" | "xz" | "7z" | "zst") => Kind::Archive,
            _ => Kind::Other,
        }
    }
}

/// The metadata one item keeps from the last enumeration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemMeta {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub modified: Option<SystemTime>,
}

/// A non-blocking inotify watch on one directory.
struct Watch {
    fd: OwnedFd,
}

impl Watch {
    fn new(dir: &Path) -> io::Result<Watch> {
        use std::os::unix::ffi::OsStrExt;
        // SAFETY: plain syscalls; the descriptor is wrapped in an OwnedFd at once.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut path = dir.as_os_str().as_bytes().to_vec();
        path.push(0);
        let mask = libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;
        let wd = unsafe { libc::inotify_add_watch(fd.as_raw_fd(), path.as_ptr() as *const libc::c_char, mask) };
        if wd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Watch { fd })
    }

    /// Drain the pending events; true when there were any.
    fn drain(&self) -> bool {
        let mut any = false;
        let mut buf = [0u8; 4096];
        loop {
            // SAFETY: reading into a local buffer of the length given.
            let n = unsafe { libc::read(self.fd.as_raw_fd(), buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n <= 0 {
                return any;
            }
            any = true;
        }
    }
}

/// One folder as a sheaf sees it.
pub struct FolderModel {
    dir: PathBuf,
    items: Vec<ItemMeta>,
    reads: u32,
    watch: Option<Watch>,
}

impl FolderModel {
    /// Enumerate `dir` once and start watching it. The watch failing (no inotify) leaves the model working without
    /// live refresh.
    pub fn open(dir: &Path) -> io::Result<FolderModel> {
        let watch = Watch::new(dir).ok();
        let mut m = FolderModel { dir: dir.to_path_buf(), items: Vec::new(), reads: 0, watch };
        m.enumerate()?;
        Ok(m)
    }

    fn enumerate(&mut self) -> io::Result<()> {
        self.reads += 1;
        let mut items = Vec::new();
        for e in std::fs::read_dir(&self.dir)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let md = e.metadata().ok();
            let is_dir = md.as_ref().map_or(false, |m| m.is_dir());
            let path = e.path();
            items.push(ItemMeta { kind: Kind::of(&path, is_dir), modified: md.and_then(|m| m.modified().ok()), name, path });
        }
        items.sort_by_key(|i| i.name.to_lowercase());
        self.items = items;
        Ok(())
    }

    /// How many times the directory has been read: 1 after `open`, and one more per refresh that found a change.
    pub fn reads(&self) -> u32 {
        self.reads
    }

    /// The metadata from the last enumeration. Unfurling uses this and reads nothing.
    pub fn items(&self) -> &[ItemMeta] {
        &self.items
    }

    /// The count the tablet chip shows.
    pub fn badge_count(&self) -> usize {
        self.items.len()
    }

    /// The cards the arc shows for this many items: all of them up to the cap, which counts the overflow card.
    pub fn visible_cards(&self) -> usize {
        self.items.len().min(VISIBLE_CARD_CAP)
    }

    /// The inotify descriptor, for the desktop client poll loop.
    pub fn watch_fd(&self) -> Option<RawFd> {
        self.watch.as_ref().map(|w| w.fd.as_raw_fd())
    }

    /// If the directory changed since the last enumeration, read it again in place and return the new item count.
    /// Nothing is read when nothing changed.
    pub fn refresh_if_changed(&mut self) -> Option<usize> {
        let changed = self.watch.as_ref().map_or(false, |w| w.drain());
        if !changed {
            return None;
        }
        self.enumerate().ok()?;
        Some(self.items.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheaf::arc::Rect;
    use crate::sheaf::hit::SheafHit;
    use crate::sheaf::state::SheafState;
    use std::time::{Duration, Instant};

    fn wait_for_change(m: &mut FolderModel) -> Option<usize> {
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            if let Some(n) = m.refresh_if_changed() {
                return Some(n);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn bl1656_unfurl_reads_nothing_and_a_new_file_refreshes_the_open_sheaf_in_place() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            std::fs::write(dir.path().join(format!("f{i}.txt")), b"x").unwrap();
        }
        let mut folder = FolderModel::open(dir.path()).unwrap();
        assert_eq!((folder.reads(), folder.badge_count()), (1, 5));

        let desk = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let mut hit = SheafHit::new(Rect::new(900.0, 600.0, 88.0, 88.0), desk, 96.0, folder.visible_cards());
        hit.toggle();
        for _ in 0..40 {
            hit.tick(16);
        }
        assert_eq!(hit.state(), SheafState::Unfurled);
        assert_eq!(folder.reads(), 1, "unfurling did not read the folder");
        assert_eq!(hit.n_cards(), 5);

        // a file appears from outside
        std::fs::write(dir.path().join("new.txt"), b"x").unwrap();
        let n = wait_for_change(&mut folder).expect("one inotify cycle reports the change");
        assert_eq!(n, 6);
        hit.set_card_count(folder.visible_cards(), desk, 96.0);

        assert_eq!(hit.n_cards(), 6, "the card count becomes n + 1");
        assert_eq!(hit.state(), SheafState::Unfurled, "the sheaf did not close");
        assert!(!hit.machine().is_transitioning(), "and did not re-run a transition (no flicker)");
        assert_eq!(folder.badge_count(), 6, "the tablet count chip updates");
        assert_eq!(hit.arc_frames().len(), 6, "the arc is laid out at the new count");
        assert_eq!(folder.reads(), 2, "exactly one re-read, caused by the change");
        assert!(folder.items().iter().any(|i| i.name == "new.txt"));
    }

    #[test]
    fn bl1656_no_change_means_no_read_and_deleting_also_refreshes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), b"x").unwrap();
        std::fs::write(dir.path().join("b.zip"), b"x").unwrap();
        let mut folder = FolderModel::open(dir.path()).unwrap();
        for _ in 0..20 {
            assert_eq!(folder.refresh_if_changed(), None);
        }
        assert_eq!(folder.reads(), 1, "polling an unchanged folder reads nothing");
        std::fs::remove_file(dir.path().join("a.png")).unwrap();
        assert_eq!(wait_for_change(&mut folder), Some(1));
        assert_eq!(folder.items()[0].kind, Kind::Archive);
    }

    #[test]
    fn bl1656_the_arc_cap_counts_the_overflow_card() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..30 {
            std::fs::write(dir.path().join(format!("f{i:02}")), b"x").unwrap();
        }
        let f = FolderModel::open(dir.path()).unwrap();
        assert_eq!((f.badge_count(), f.visible_cards()), (30, VISIBLE_CARD_CAP));
    }

    /// BL2059: live folder change while unfurled — adding three files and
    /// deleting one through the real filesystem refreshes the open arc in
    /// place via inotify. The sheaf stays unfurled (no close/reopen), the
    /// count chip and arc size follow the new count, and the deleted card
    /// enters the 120 ms fade pipeline.
    #[test]
    fn bl2059_live_add_and_delete_while_unfurled_refreshes_in_place() {
        use super::super::failure::{FolderEvent, SheafModel, TileKind};
        use super::super::hit::SheafHit;
        use super::super::state::SheafState;
        use crate::sheaf::arc::Rect;

        // Start with two files so the folder is a sheaf (≥ 2 items).
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("base-0.txt"), b"x").unwrap();
        std::fs::write(dir.path().join("base-1.txt"), b"x").unwrap();
        let mut folder = FolderModel::open(dir.path()).unwrap();
        assert_eq!(folder.badge_count(), 2);

        // Unfurl the sheaf.
        let desk = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let mut hit = SheafHit::new(
            Rect::new(900.0, 600.0, 88.0, 88.0),
            desk,
            96.0,
            folder.visible_cards(),
        );
        hit.toggle();
        for _ in 0..40 {
            hit.tick(16);
        }
        assert_eq!(hit.state(), SheafState::Unfurled);
        assert_eq!(hit.n_cards(), 2);
        assert_eq!(folder.reads(), 1, "unfurl did not re-read");

        // Add three files through the real filesystem.
        for i in 0..3 {
            std::fs::write(dir.path().join(format!("added-{i}.txt")), b"x").unwrap();
        }
        let n = wait_for_change(&mut folder).expect("inotify reports the additions");
        assert_eq!(n, 5, "2 base + 3 added = 5");
        hit.set_card_count(folder.visible_cards(), desk, 96.0);

        // The sheaf stays unfurled; count and arc follow.
        assert_eq!(
            hit.state(),
            SheafState::Unfurled,
            "BL2059: sheaf must stay unfurled after file additions"
        );
        assert_eq!(hit.n_cards(), 5, "BL2059: arc card count must update to 5");
        assert_eq!(
            folder.badge_count(),
            5,
            "BL2059: count chip must update to 5"
        );
        assert_eq!(
            hit.arc_frames().len(),
            5,
            "BL2059: arc must re-lay out at new count"
        );
        assert!(
            !hit.machine().is_transitioning(),
            "BL2059: no re-transition (no flicker)"
        );

        // Delete one file through the real filesystem.
        std::fs::remove_file(dir.path().join("added-1.txt")).unwrap();
        let n = wait_for_change(&mut folder).expect("inotify reports the deletion");
        assert_eq!(n, 4, "5 - 1 deleted = 4");

        // Drive the FolderEvent::ItemDeleted through the model to verify
        // the 120 ms fade pipeline is entered.
        let mut model = SheafModel::new(5);
        model.machine.toggle(); // unfurl
        for _ in 0..40 {
            model.tick(16);
        }
        model.apply(FolderEvent::Changed { count: 4 });
        model.apply(FolderEvent::ItemDeleted { index: 2 });

        assert_eq!(
            model.tile,
            TileKind::Sheaf,
            "BL2059: sheaf must remain a sheaf after deletion"
        );
        assert_eq!(
            model.count, 4,
            "BL2059: model count must update after deletion"
        );
        assert!(
            !model.fading.is_empty(),
            "BL2059: deleted card must enter the fade pipeline"
        );
        assert_eq!(
            model.fading[0].1, 0,
            "BL2059: fade must start at elapsed 0 ms"
        );

        // Tick past CARD_FADE_MS (120 ms) — the fade completes.
        for _ in 0..8 {
            model.tick(16);
        }
        assert!(
            model.fading.is_empty(),
            "BL2059: fade must complete within 120 ms (8 × 16 = 128 ms)"
        );

        // Verify the folder model also reflects the deletion.
        hit.set_card_count(folder.visible_cards(), desk, 96.0);
        assert_eq!(
            hit.state(),
            SheafState::Unfurled,
            "BL2059: sheaf must stay unfurled after deletion"
        );
        assert_eq!(
            hit.n_cards(),
            4,
            "BL2059: arc card count must update to 4 after deletion"
        );
        assert_eq!(
            folder.badge_count(),
            4,
            "BL2059: count chip must update to 4 after deletion"
        );
        assert_eq!(
            folder.reads(),
            3,
            "BL2059: exactly 3 reads total (open + add-refresh + delete-refresh)"
        );
    }
}
