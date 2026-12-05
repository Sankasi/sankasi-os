//! BL2135: the Trash across volumes, on a real second filesystem. The home Trash is in a temporary directory on /tmp (a tmpfs); the
//! other volume is /dev/shm (another tmpfs, so another device and its own mount point), which the live mount table reports as it is.
//! A volume without Trash support is a mount table that says its filesystem is vfat. (No loop mount here: that needs root; the
//! root-only test at the end does it and says SKIPPED when it cannot.)
use crate::batch2_harness::*;
use crate::dialogs::ActiveDialog;
use crate::model::{set_test_trash_base, trash_files_dir, FileModel};
use crate::mountinfo::Mounts;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const SHM: &str = "/dev/shm";

/// A folder on the second volume, removed when dropped (with the Trash items the test made of it).
struct Vol {
    dir: PathBuf,
    /// what this test's file names carry, so a test cleans up only its own Trash items (the tests of this file run side by side)
    key: String,
}

impl Vol {
    fn new(tag: &str) -> Vol {
        let dir = Path::new(SHM).join(format!("bl2135-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("/dev/shm is writable");
        Vol { dir, key: format!("-{tag}-{}", std::process::id()) }
    }
}

impl Drop for Vol {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        // what this run left in the volume's Trash (names carry the process id), so a failed run leaves nothing for the next
        let pid = self.key.clone();
        for sub in ["files", "info"] {
            if let Ok(rd) = fs::read_dir(volume_trash_of_shm().join(sub)) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().contains(&pid) {
                        let p = e.path();
                        let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
                    }
                }
            }
        }
    }
}

fn volume_trash_of_shm() -> PathBuf {
    Path::new(SHM).join(format!(".Trash-{}", crate::volume_trash::uid()))
}

fn setup(tag: &str) -> (tempfile::TempDir, Vol) {
    let t = tempfile::tempdir().unwrap();
    assert_ne!(
        fs::metadata(t.path()).unwrap().dev(),
        fs::metadata(SHM).unwrap().dev(),
        "the home Trash directory and {SHM} must be different filesystems for this test"
    );
    set_test_trash_base(t.path().join("Trash"));
    fs::create_dir_all(t.path().join("Trash/files")).unwrap(); // the home Trash folder exists (the Trash view opens it)
    fs::create_dir_all(t.path().join("Trash/info")).unwrap();
    crate::volume_trash::set_test_mounts(Some(Mounts::live()));
    (t, Vol::new(tag))
}

fn teardown() {
    crate::volume_trash::set_test_mounts(None);
    crate::model::clear_test_trash_base();
}

#[test]
fn a_delete_on_another_volume_lands_in_that_volumes_trash_lists_and_restores() {
    let (t, vol) = setup("ext");
    let name_s = format!("report{}.txt", vol.key);
    let name = name_s.as_str();
    let original = vol.dir.join(name);
    fs::write(&original, "on the other volume").unwrap();
    let mut w = Win::new(&vol.dir);
    w.select(name);
    w.key(111, false, false, false); // Delete: to the Trash

    // it went to the volume's own Trash (a .Trash-<uid> at the volume's top), not to the home Trash, and left no copy behind
    let base = volume_trash_of_shm();
    assert!(!original.exists(), "the file is gone from where it was");
    let trashed = base.join("files").join(name);
    assert_eq!(fs::read_to_string(&trashed).unwrap(), "on the other volume", "it is in {}", base.display());
    assert!(!t.path().join("Trash/files").join(name).exists(), "the home Trash did not get it");
    let mode = fs::metadata(&base).unwrap().mode() & 0o777;
    assert_eq!(mode, 0o700, "the volume Trash is owner-only");
    // its .trashinfo records the path relative to the volume's top directory
    let info = fs::read_to_string(base.join("info").join(format!("{name}.trashinfo"))).unwrap();
    assert!(info.starts_with("[Trash Info]\n"), "{info}");
    let rel = original.strip_prefix(SHM).unwrap().to_string_lossy().to_string();
    assert!(info.lines().any(|l| l == format!("Path={rel}")), "relative Path= {rel}: {info}");
    assert!(info.lines().any(|l| l.starts_with("DeletionDate=")), "{info}");

    // the Trash view lists it, with the sidebar count
    let path = trash_files_dir().to_string_lossy().to_string();
    assert!(w.click(&crate::controls::Act::Place(path, "Trash".into())));
    assert!(w.model.in_trash());
    assert!(w.model.entries().iter().any(|e| e.path == trashed), "the volume's item is in the Trash view: entries {:?}, volume trash dirs {:?}, current {:?}", w.model.entries().iter().map(|e| e.path.clone()).collect::<Vec<_>>(), crate::volume_trash::volume_files_dirs(), w.model.current_path_str());
    assert!(FileModel::trash_item_count() >= 1);

    // restore puts it back at the original path, and the info file goes
    let (back, renamed) = w.model.restore_trashed_to(&trashed).expect("restore works");
    assert_eq!(back, original);
    assert!(!renamed);
    assert_eq!(fs::read_to_string(&original).unwrap(), "on the other volume");
    assert!(!trashed.exists());
    assert!(!base.join("info").join(format!("{name}.trashinfo")).exists());
    teardown();
}

#[test]
fn an_undo_after_a_delete_on_another_volume_puts_it_back() {
    let (_t, vol) = setup("undo");
    let uname = format!("undo{}.txt", vol.key);
    let original = vol.dir.join(&uname);
    fs::write(&original, "again").unwrap();
    let mut w = Win::new(&vol.dir);
    w.select(&uname);
    w.key(111, false, false, false);
    assert!(!original.exists());
    assert!(w.model.undo());
    assert_eq!(fs::read_to_string(&original).unwrap(), "again");
    teardown();
}

#[test]
fn a_shared_dot_trash_directory_is_used_when_it_is_a_real_sticky_directory() {
    let vol = Vol::new("shared");
    let top = vol.dir.join("top");
    fs::create_dir_all(&top).unwrap();
    // no .Trash: the per-user one
    let a = crate::volume_trash::ensure_volume_trash(&top, 4242).unwrap();
    assert_eq!(a, top.join(".Trash-4242"));
    assert!(a.join("files").is_dir() && a.join("info").is_dir());
    // a symlinked .Trash, or one without the sticky bit, is not trusted
    let top2 = vol.dir.join("top2");
    fs::create_dir_all(top2.join(".Trash")).unwrap();
    let b = crate::volume_trash::ensure_volume_trash(&top2, 4242).unwrap();
    assert_eq!(b, top2.join(".Trash-4242"), "not sticky: not used");
    // a sticky one is
    let top3 = vol.dir.join("top3");
    fs::create_dir_all(top3.join(".Trash")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(top3.join(".Trash"), fs::Permissions::from_mode(0o1777)).unwrap();
    let c = crate::volume_trash::ensure_volume_trash(&top3, 4242).unwrap();
    assert_eq!(c, top3.join(".Trash").join("4242"));
    assert_eq!(crate::volume_trash::topdir_of_base(&c), Some(top3.clone()));
    assert_eq!(crate::volume_trash::topdir_of_base(&a), Some(top));
    assert_eq!(crate::volume_trash::topdir_of_base(Path::new("/home/x/.local/share/Trash")), None);
}

/// A mount table that says /dev/shm is a FAT volume (as a USB stick formatted FAT would be).
fn vfat_table() -> Mounts {
    let live = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
    let mut lines: Vec<String> = live.lines().filter(|l| !l.contains(" /dev/shm ")).map(String::from).collect();
    lines.push("901 20 0:99 / /dev/shm rw,nosuid,nodev shared:5 - vfat /dev/sdb1 rw,fmask=0022,dmask=0022".to_string());
    Mounts::from_text(&lines.join("\n"), PathBuf::from("/sys"))
}

#[test]
fn a_volume_without_trash_support_offers_a_permanent_delete_with_a_warning_and_moves_nothing() {
    let (t, vol) = setup("vfat");
    crate::volume_trash::set_test_mounts(Some(vfat_table()));
    let sname = format!("stick{}.txt", vol.key);
    let original = vol.dir.join(&sname);
    fs::write(&original, "on a FAT stick").unwrap();
    let mut w = Win::new(&vol.dir);
    w.select(&sname);
    w.key(111, false, false, false); // Delete
    match &w.model.active_dialog {
        Some(ActiveDialog::PermanentDelete { reason, dc }) => {
            assert!(reason.contains("vfat") && reason.contains("no Trash"), "the warning names the volume: {reason}");
            assert!(dc.permanent, "it says permanent");
        }
        other => panic!("a permanent-delete warning was expected, got {}", if other.is_some() { "another dialog" } else { "nothing" }),
    }
    assert_eq!(fs::read_to_string(&original).unwrap(), "on a FAT stick", "nothing was moved or deleted before the person agrees");
    assert!(!volume_trash_of_shm().join("files").join(&sname).exists(), "no Trash directory was made on the unsupported volume");
    assert!(!t.path().join("Trash/files").join(&sname).exists(), "and nothing went to the home Trash by copy");
    // the model-level refusal is the same
    let err = crate::model::trash_item(&original).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
    assert!(err.to_string().contains("vfat"), "{err}");
    teardown();
}

/// The real thing, when the machine lets a test mount: a loop-mounted ext4 image (its own .Trash-<uid>, trashinfo, restore) and a vfat
/// image (the permanent-delete refusal). Needs root; without it the test says so and returns (a run without root proves nothing here).
#[test]
fn bl2135_loop_mounted_ext4_and_vfat_images_root_only() {
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("SKIPPED (not root): bl2135 loop-mounted ext4 and vfat images need root to mount");
        return;
    }
    use std::process::Command;
    let run = |prog: &str, args: &[&str]| Command::new(prog).args(args).status().map(|s| s.success()).unwrap_or(false);
    let t = tempfile::tempdir().unwrap();
    set_test_trash_base(t.path().join("Trash"));
    let mut mounted: Vec<PathBuf> = vec![];
    for (fs_name, mkfs) in [("ext4", "mkfs.ext4"), ("vfat", "mkfs.vfat")] {
        let img = t.path().join(format!("{fs_name}.img"));
        let mnt = t.path().join(format!("mnt-{fs_name}"));
        fs::create_dir_all(&mnt).unwrap();
        assert!(run("truncate", &["-s", "16M", img.to_str().unwrap()]));
        assert!(run(mkfs, &[img.to_str().unwrap()]), "{mkfs} works");
        assert!(run("mount", &["-o", "loop", img.to_str().unwrap(), mnt.to_str().unwrap()]), "the {fs_name} image mounts");
        mounted.push(mnt.clone());
        let file = mnt.join("loop.txt");
        fs::write(&file, "loop").unwrap();
        crate::volume_trash::set_test_mounts(Some(Mounts::live()));
        if fs_name == "ext4" {
            let trashed = crate::model::trash_item(&file).expect("ext4 has a Trash");
            let base = mnt.join(format!(".Trash-{}", crate::volume_trash::uid()));
            assert_eq!(trashed, base.join("files/loop.txt"));
            let info = fs::read_to_string(base.join("info/loop.txt.trashinfo")).unwrap();
            assert!(info.contains("Path=loop.txt"), "{info}");
            let mut m = FileModel::new();
            let (back, _) = m.restore_trashed_to(&trashed).unwrap();
            assert_eq!(back, file);
        } else {
            let err = crate::model::trash_item(&file).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::Unsupported, "vfat has no Trash: {err}");
            assert!(file.exists());
        }
    }
    crate::volume_trash::set_test_mounts(None);
    crate::model::clear_test_trash_base();
    for mnt in mounted {
        let _ = run("umount", &[mnt.to_str().unwrap()]);
    }
}
