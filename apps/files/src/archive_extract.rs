//! BL1676/BL1722: extraction of zip, tar, tar.gz, tar.xz, tar.bz2 and bare xz and bz2 archives into a folder, with the protections of the preview sandbox
//! (BL1617) enforced while writing: entries with absolute paths or ".." components and links that point outside
//! the destination are skipped and reported in plain language, the running total is capped at 100x the archive
//! size or 4 GB (whichever is lower, unless the person confirmed), and the entry count is capped at 100000.
//! The caller has already run `sandbox::gate_archive`; this is the second line of defence for lying headers.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::sandbox::{is_unsafe_path, link_escapes, size_cap};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub files: usize,
    pub folders: usize,
    pub links: usize,
    pub bytes: u64,
    /// Plain-language reasons for every entry that was not extracted.
    pub skipped: Vec<String>,
}

impl Report {
    /// One sentence for the status line.
    pub fn summary(&self) -> String {
        let mut s = format!("Extracted {} file{}", self.files, if self.files == 1 { "" } else { "s" });
        if !self.skipped.is_empty() {
            let shown: Vec<&str> = self.skipped.iter().take(3).map(|x| x.as_str()).collect();
            s.push_str(&format!(". Skipped {} unsafe entr{}: {}", self.skipped.len(), if self.skipped.len() == 1 { "y" } else { "ies" }, shown.join("; ")));
            if self.skipped.len() > 3 {
                s.push_str(&format!("; and {} more", self.skipped.len() - 3));
            }
        }
        s
    }
}

enum Kind {
    File,
    Dir,
    Symlink(String),
    Hardlink(String),
}

struct Sink<'a> {
    dest: &'a Path,
    /// BL1763: the destination folder, opened once; everything is written below it one name at a time.
    root: crate::safefs::Dir,
    cap: u64,
    report: Report,
    entries: usize,
    created: Vec<PathBuf>,
    /// BL2635: set to stop the extraction at the next entry (what was written is removed again).
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
}

fn clean(name: &str) -> Option<PathBuf> {
    if is_unsafe_path(name) {
        return None;
    }
    let mut out = PathBuf::new();
    for c in Path::new(&name.replace('\\', "/")).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

impl<'a> Sink<'a> {
    fn new(dest: &'a Path, cap: u64) -> std::io::Result<Self> {
        Ok(Self { dest, root: crate::safefs::Dir::open_path(dest)?, cap, report: Report::default(), entries: 0, created: vec![], cancel: None })
    }

    fn skip(&mut self, name: &str, why: &str) {
        self.report.skipped.push(format!("\u{201c}{name}\u{201d} ({why})"));
    }

    /// The folder holding `comps`, below the destination, creating missing folders when asked. Each step opens one name
    /// without following links: a link (or a name swapped for one) gives Ok(None) and the entry is skipped.
    fn walk(&self, comps: &[std::ffi::OsString], create: bool) -> Result<Option<crate::safefs::Dir>, String> {
        let mut cur = self.root.try_clone().map_err(|e| e.to_string())?;
        for c in comps {
            if create && !cur.exists(c) {
                cur.mkdir(c, 0o755).map_err(|e| e.to_string())?;
            }
            cur = match cur.open_dir(c) {
                Ok(d) => d,
                Err(e) if crate::safefs::is_redirect(&e) || e.raw_os_error() == Some(libc::ENOTDIR) => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
        }
        Ok(Some(cur))
    }

    /// Place one entry. `data` supplies the content of a file entry.
    fn place(&mut self, name: &str, kind: Kind, mode: u32, data: &mut dyn Read) -> Result<(), String> {
        if self.cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err("cancelled".into());
        }
        self.entries += 1;
        if self.entries > MAX_ENTRIES {
            return Err(format!("Archive stopped: it holds more than {MAX_ENTRIES} items (possible zip bomb)"));
        }
        let Some(rel) = clean(name) else {
            self.skip(name, "its path would leave the destination folder");
            return Ok(());
        };
        let comps: Vec<std::ffi::OsString> = rel.components().map(|c| c.as_os_str().to_os_string()).collect();
        let (leaf, parent_comps) = comps.split_last().expect("clean() never returns an empty path");
        let target = self.dest.join(&rel);
        const OUTSIDE: &str = "it would be written through a link outside the destination folder";
        match kind {
            Kind::Dir => {
                if self.walk(&comps, true)?.is_none() {
                    self.skip(name, OUTSIDE);
                    return Ok(());
                }
                self.report.folders += 1;
            }
            Kind::File => {
                let Some(parent) = self.walk(parent_comps, true)? else {
                    self.skip(name, OUTSIDE);
                    return Ok(());
                };
                if parent.stat(leaf).is_ok_and(|s| !crate::safefs::is_dir(&s)) {
                    let _ = parent.unlink(leaf);
                }
                let mut out = parent.create_file(leaf, 0o600).map_err(|e| e.to_string())?;
                self.created.push(target.clone());
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = data.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    self.report.bytes += n as u64;
                    if self.report.bytes > self.cap {
                        return Err(format!("Archive stopped: it expands past {} MB (100 times its size, at most 4 GB), possible zip bomb", self.cap >> 20));
                    }
                    out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                }
                unsafe { libc::fchmod(std::os::fd::AsRawFd::as_raw_fd(&out), (if mode == 0 { 0o644 } else { mode & 0o777 }) as libc::mode_t) };
                self.report.files += 1;
            }
            Kind::Symlink(to) => {
                if link_escapes(name, &to) {
                    self.skip(name, &format!("the link points outside the destination folder, to {to}"));
                    return Ok(());
                }
                let Some(parent) = self.walk(parent_comps, true)? else {
                    self.skip(name, OUTSIDE);
                    return Ok(());
                };
                if parent.stat(leaf).is_ok_and(|s| !crate::safefs::is_dir(&s)) {
                    let _ = parent.unlink(leaf);
                }
                parent.symlink(std::ffi::OsStr::new(&to), leaf).map_err(|e| e.to_string())?;
                self.created.push(target);
                self.report.links += 1;
            }
            Kind::Hardlink(to) => {
                let Some(src_rel) = clean(&to) else {
                    self.skip(name, &format!("the link points outside the destination folder, to {to}"));
                    return Ok(());
                };
                let src_comps: Vec<std::ffi::OsString> = src_rel.components().map(|c| c.as_os_str().to_os_string()).collect();
                let (src_leaf, src_parent_comps) = src_comps.split_last().expect("clean() never returns an empty path");
                let src_parent = self.walk(src_parent_comps, false)?;
                let is_file = src_parent.as_ref().and_then(|d| d.stat(src_leaf).ok()).is_some_and(|s| s.st_mode & libc::S_IFMT == libc::S_IFREG);
                let (Some(src_parent), true) = (src_parent, is_file) else {
                    self.skip(name, "the link points at a file that is not in the archive");
                    return Ok(());
                };
                let Some(parent) = self.walk(parent_comps, true)? else {
                    self.skip(name, OUTSIDE);
                    return Ok(());
                };
                if parent.stat(leaf).is_ok_and(|s| !crate::safefs::is_dir(&s)) {
                    let _ = parent.unlink(leaf);
                }
                crate::safefs::copy_tree(&src_parent, src_leaf, &parent, leaf, &mut |_, _| Ok(())).map_err(|e| e.to_string())?;
                self.created.push(target);
                self.report.files += 1;
            }
        }
        Ok(())
    }

    /// Undo a stopped extraction: remove what this run wrote.
    fn rollback(&mut self) {
        for p in self.created.drain(..).rev() {
            let _ = crate::safefs::remove_path(&p);
        }
    }
}

fn octal(field: &[u8]) -> u64 {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        return field.iter().skip(1).fold(0u64, |a, b| a.saturating_mul(256).saturating_add(*b as u64));
    }
    field.iter().take_while(|b| **b != 0 && **b != b' ').fold(0u64, |a, b| a.saturating_mul(8).saturating_add(b.wrapping_sub(b'0') as u64))
}

fn cstr(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned()
}

/// BL5568: extract a tar archive using the `tar` crate for proper GNU and
/// PAX extended header support (long paths, long names, sparse files, etc.).
/// The previous manual parser failed on modern archives like VS Code's
/// official .tar.gz releases that use PAX headers. Safety checks (path
/// traversal, symlink escape, size/entry caps) are still enforced via Sink.
fn extract_tar<R: Read>(r: R, sink: &mut Sink) -> Result<(), String> {
    let mut archive = tar::Archive::new(r);
    archive.set_overwrite(false);
    archive.set_preserve_permissions(false);
    let entries = archive.entries().map_err(|e| format!("The archive is damaged and was not extracted ({e})"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("The archive is damaged and was not extracted ({e})"))?;
        let path = entry.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
        let header = entry.header();
        let mode = header.mode().unwrap_or(0o644);
        match header.entry_type() {
            tar::EntryType::Regular | tar::EntryType::GNUSparse => {
                // Read file contents through the entry (which implements Read).
                // The tar crate auto-drains unconsumed bytes at end of iteration.
                sink.place(&path, Kind::File, mode, &mut entry)?;
            }
            tar::EntryType::Directory => {
                sink.place(&path, Kind::Dir, mode, &mut std::io::empty())?;
            }
            tar::EntryType::Symlink => {
                let link = header.link_name().map_err(|e| e.to_string())?
                    .map(|l| l.to_string_lossy().to_string())
                    .unwrap_or_default();
                sink.place(&path, Kind::Symlink(link), mode, &mut std::io::empty())?;
            }
            tar::EntryType::Link => {
                let link = header.link_name().map_err(|e| e.to_string())?
                    .map(|l| l.to_string_lossy().to_string())
                    .unwrap_or_default();
                sink.place(&path, Kind::Hardlink(link), mode, &mut std::io::empty())?;
            }
            _ => {
                sink.skip(&path, "this kind of entry is not extracted");
            }
        }
    }
    Ok(())
}

fn extract_zip(file: std::fs::File, sink: &mut Sink) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().to_string();
        let mode = f.unix_mode().unwrap_or(0);
        if mode & 0o170000 == 0o120000 {
            let mut t = String::new();
            (&mut f).take(4096).read_to_string(&mut t).map_err(|e| e.to_string())?;
            sink.place(&name, Kind::Symlink(t), mode, &mut std::io::empty())?;
        } else if f.is_dir() {
            sink.place(&name, Kind::Dir, mode, &mut std::io::empty())?;
        } else {
            sink.place(&name, Kind::File, mode, &mut f)?;
        }
    }
    Ok(())
}

/// BL1722: a bare .xz or .bz2 becomes one file named without the suffix; the sink stops it at the size cap.
fn extract_single<R: Read>(mut r: R, name: &str, suffix: &str, sink: &mut Sink) -> Result<(), String> {
    let stem = name.strip_suffix(suffix).unwrap_or(name).to_string();
    sink.place(&stem, Kind::File, 0o644, &mut r)
}

/// Extract `archive` (zip, tar, tar.gz/tgz, tar.xz/txz, tar.bz2/tbz2, xz, bz2) into `dest`. `allow_large` lifts the size cap after confirmation.
/// On a stopped extraction (size or entry cap) everything written by this call is removed again.
pub fn extract(archive: &Path, dest: &Path, allow_large: bool) -> Result<Report, String> {
    extract_cancellable(archive, dest, allow_large, None)
}

/// `extract` that stops at the next entry when `cancel` is set (the error is "cancelled" and what was written is removed).
pub fn extract_cancellable<'a>(archive: &Path, dest: &'a Path, allow_large: bool, cancel: Option<&'a std::sync::atomic::AtomicBool>) -> Result<Report, String> {
    let name = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let compressed = file.metadata().map(|m| m.len()).unwrap_or(0);
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let cap = if allow_large { 4 << 30 } else { size_cap(compressed) };
    let mut sink = Sink::new(dest, cap).map_err(|e| e.to_string())?;
    sink.cancel = cancel;
    let res = if name.ends_with(".zip") {
        extract_zip(file, &mut sink)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        extract_tar(flate2::read::GzDecoder::new(file), &mut sink)
    } else if name.ends_with(".tar") {
        extract_tar(file, &mut sink)
    } else if crate::sandbox::is_xz_tar(&name) {
        extract_tar(xz2::read::XzDecoder::new_multi_decoder(file), &mut sink)
    } else if crate::sandbox::is_bz2_tar(&name) {
        extract_tar(bzip2::read::MultiBzDecoder::new(file), &mut sink)
    } else if name.ends_with(".xz") {
        extract_single(xz2::read::XzDecoder::new_multi_decoder(file), &name, ".xz", &mut sink)
    } else if name.ends_with(".bz2") {
        extract_single(bzip2::read::MultiBzDecoder::new(file), &name, ".bz2", &mut sink)
    } else {
        return Err("this archive type is extracted by the system tool".into());
    };
    match res {
        Ok(()) => Ok(sink.report),
        Err(e) => {
            sink.rollback();
            Err(e)
        }
    }
}

/// Formats `extract` handles itself.
pub fn handles(archive: &Path) -> bool {
    let n = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    crate::sandbox::is_checked_archive(&n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FileModel;
    use std::time::Instant;

    fn zip_entries(path: &Path, items: &[(&str, &[u8], Option<&str>)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (n, data, link) in items {
            match link {
                Some(t) => z.add_symlink(*n, *t, o).unwrap(),
                None => {
                    z.start_file(*n, o).unwrap();
                    z.write_all(data).unwrap();
                }
            }
        }
        z.finish().unwrap();
    }

    fn tar_bytes(items: &[(&str, u8, &str, &[u8])]) -> Vec<u8> {
        let mut out = vec![];
        for (name, flag, link, data) in items {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[100..107].copy_from_slice(b"0000644");
            h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            h[156] = *flag;
            h[157..157 + link.len()].copy_from_slice(link.as_bytes());
            // BL2635: a real header checksum, so the system tar (which lists archives for the extract dialog) accepts the fixture too
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|b| *b as u32).sum();
            h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            out.extend_from_slice(&h);
            out.extend_from_slice(data);
            out.extend(std::iter::repeat(0u8).take((512 - data.len() % 512) % 512));
        }
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    fn gz(bytes: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    /// Files and links below `dir`, relative, sorted: what an extraction left behind.
    fn tree(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = walkdir::WalkDir::new(dir).min_depth(1).into_iter().flatten().map(|e| {
            let rel = e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned();
            if e.path_is_symlink() { format!("{rel} -> {}", std::fs::read_link(e.path()).unwrap().display()) } else { rel }
        }).collect();
        v.sort();
        v
    }

    fn select(model: &mut FileModel, name: &str) {
        model.navigate_to(model.current_path_str().to_string().as_str());
        let i = model.entries().iter().position(|e| e.name == name).unwrap();
        model.select_index(i);
    }

    fn model_in(dir: &Path) -> FileModel {
        let mut m = FileModel::new();
        m.navigate_to(dir.to_str().unwrap());
        m
    }

    #[test]
    fn traversal_and_absolute_entries_never_write_outside_and_are_reported() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        zip_entries(&root.join("evil.zip"), &[("ok.txt", b"fine", None), ("../escape.txt", b"x", None), ("/tmp/abs-bl1676.txt", b"x", None), ("a/../../b.txt", b"x", None)]);
        // the app's entry point refuses the whole archive in plain language and writes nothing
        let mut m = model_in(root);
        select(&mut m, "evil.zip");
        let err = m.extract_with_progress().unwrap_err();
        assert!(err.contains("unsafe path"), "{err}");
        assert_eq!(tree(root), ["evil.zip"], "no folder, nothing outside");
        // defence in depth: the extractor itself skips them and says so
        let dest = root.join("direct");
        let rep = extract(&root.join("evil.zip"), &dest, false).unwrap();
        assert_eq!(rep.files, 1);
        assert_eq!(rep.skipped.len(), 3);
        assert!(rep.summary().contains("Skipped 3 unsafe entries") && rep.summary().contains("leave the destination"), "{}", rep.summary());
        assert_eq!(tree(root), ["direct", "direct/ok.txt", "evil.zip"]);
        assert!(!Path::new("/tmp/abs-bl1676.txt").exists());
    }

    #[test]
    fn links_that_escape_the_destination_are_refused_in_zip_and_tar() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        zip_entries(&root.join("link.zip"), &[("ok.txt", b"1", None), ("out", b"", Some("../../etc/passwd")), ("abs", b"", Some("/etc/passwd"))]);
        std::fs::write(root.join("link.tar"), tar_bytes(&[("ok.txt", b'0', "", b"1"), ("out", b'2', "../../etc", b""), ("hard", b'1', "/etc/passwd", b"")])).unwrap();
        std::fs::write(root.join("link.tar.gz"), gz(&tar_bytes(&[("d/", b'5', "", b""), ("d/up", b'2', "../../x", b"")]))).unwrap();
        for name in ["link.zip", "link.tar", "link.tar.gz"] {
            let mut m = model_in(root);
            select(&mut m, name);
            let err = m.extract_with_progress().unwrap_err();
            assert!(err.contains("points outside the folder"), "{name}: {err}");
        }
        assert_eq!(tree(root), ["link.tar", "link.tar.gz", "link.zip"], "nothing was written anywhere");
        // the extractor on its own skips just the bad links
        let rep = extract(&root.join("link.zip"), &root.join("zdir"), false).unwrap();
        assert_eq!((rep.files, rep.links, rep.skipped.len()), (1, 0, 2));
        let rep = extract(&root.join("link.tar"), &root.join("tdir"), false).unwrap();
        assert_eq!((rep.files, rep.links, rep.skipped.len()), (1, 0, 2));
        assert_eq!(tree(&root.join("tdir")), ["ok.txt"]);
        // a link that stays inside is fine
        std::fs::write(root.join("fine.tar"), tar_bytes(&[("sub/a.txt", b'0', "", b"hi"), ("sub/l", b'2', "a.txt", b""), ("top", b'2', "sub/../sub", b"")])).unwrap();
        let rep = extract(&root.join("fine.tar"), &root.join("fdir"), false).unwrap();
        assert_eq!(rep.links, 2);
        assert!(tree(&root.join("fdir")).contains(&"sub/l -> a.txt".to_string()));
    }

    #[test]
    fn a_zip_bomb_is_stopped_fast_leaves_nothing_and_can_be_confirmed() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        // 24 MB of zeros deflates to ~24 KB: far past 100x its size
        zip_entries(&root.join("bomb.zip"), &[("zeros.bin", &vec![0u8; 24 << 20], None)]);
        let size = std::fs::metadata(root.join("bomb.zip")).unwrap().len();
        assert!(size * 100 < 24 << 20, "fixture is a bomb: {size}");
        let mut m = model_in(root);
        select(&mut m, "bomb.zip");
        let t = Instant::now();
        let err = m.extract_with_progress().unwrap_err();
        assert!(t.elapsed().as_millis() < 1000, "stopped in {:?}", t.elapsed());
        assert!(err.contains("possible zip bomb") && err.contains("Extract again to confirm"), "{err}");
        assert_eq!(tree(root), ["bomb.zip"], "no destination folder was left");
        // streaming enforcement even when the gate is skipped (lying central directory)
        let dest = root.join("direct");
        let t = Instant::now();
        let err = extract(&root.join("bomb.zip"), &dest, false).unwrap_err();
        assert!(t.elapsed().as_millis() < 1000 && err.contains("zip bomb"), "{err}");
        assert!(tree(&dest).is_empty(), "the partial file was rolled back: {:?}", tree(&dest));
        // explicit confirmation: the same action again extracts it
        let ok = m.extract_with_progress().expect("confirmed extraction");
        assert_eq!(std::fs::metadata(ok[0].join("zeros.bin")).unwrap().len(), 24 << 20);
        assert!(m.op_notice.as_deref().unwrap().starts_with("Extracted 1 file"));
    }

    #[test]
    fn a_bomb_nested_in_a_benign_archive_stays_packed() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        zip_entries(&root.join("inner.zip"), &[("zeros.bin", &vec![0u8; 8 << 20], None)]);
        let inner = std::fs::read(root.join("inner.zip")).unwrap();
        zip_entries(&root.join("outer.zip"), &[("readme.txt", b"hello", None), ("inner.zip", &inner, None)]);
        std::fs::remove_file(root.join("inner.zip")).unwrap();
        let mut m = model_in(root);
        select(&mut m, "outer.zip");
        let out = m.extract_with_progress().expect("outer is benign");
        assert_eq!(tree(&out[0]), ["inner.zip", "readme.txt"], "the inner archive is just a file, never expanded");
    }

    #[test]
    fn benign_archives_extract_identically_through_the_ctrl_shift_x_entry_point() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let items: &[(&str, &[u8])] = &[("docs/a.txt", b"alpha"), ("docs/deep/b.md", b"# b\n"), ("c.bin", &[0, 1, 2, 3, 255])];
        zip_entries(&root.join("pack.zip"), &items.iter().map(|(n, b)| (*n, *b, None)).collect::<Vec<_>>());
        let tar_items: Vec<(&str, u8, &str, &[u8])> = items.iter().map(|(n, b)| (*n, b'0', "", *b)).collect();
        std::fs::write(root.join("pack.tar"), tar_bytes(&tar_items)).unwrap();
        std::fs::write(root.join("pack.tar.gz"), gz(&tar_bytes(&tar_items))).unwrap();
        for name in ["pack.zip", "pack.tar", "pack.tar.gz"] {
            // the archives share a stem: start each from nothing (an existing folder would ask about conflicts, BL2635)
            let _ = std::fs::remove_dir_all(root.join(FileModel::archive_stem(name)));
            let mut m = model_in(root);
            select(&mut m, name);
            let mut view = crate::view::ContentView::new();
            let mut tb = crate::toolbar::Toolbar::new();
            // Ctrl+Shift+X is the live shortcut for Extract (BL2635: it opens the file list; Enter extracts)
            crate::handle_key(&mut m, &mut view, &mut tb, 45, false, true, true);
            crate::handle_key(&mut m, &mut view, &mut tb, 28, false, false, false);
            wait_for_extraction(&mut m);
            let dest = root.join(FileModel::archive_stem(name));
            assert!(dest.exists(), "{name}: error={:?} dialog={:?} sel={:?}", m.error_message, m.active_dialog.as_ref().map(|d| match d { crate::dialogs::ActiveDialog::Error(e) => format!("{}: {}", e.title, e.message), _ => "another".into() }), m.selected_name());
            for (n, b) in items {
                assert_eq!(std::fs::read(dest.join(n)).unwrap(), *b, "{name}: {n}");
            }
            assert_eq!(tree(&dest), ["c.bin", "docs", "docs/a.txt", "docs/deep", "docs/deep/b.md"], "{name}");
            assert!(m.op_notice.as_deref().unwrap_or("").starts_with("Extraction finished"), "{:?}", m.op_notice);
        }
    }

    /// BL2635: the extraction runs as a job (the status bar); wait for it and let the model collect it.
    fn wait_for_extraction(m: &mut FileModel) {
        for _ in 0..1000 {
            if !m.poll_archive() && m.archive_run.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the extraction did not finish");
    }

    #[test]
    fn size_cap_and_link_rules() {
        assert_eq!(size_cap(1_000_000), 100_000_000);
        assert_eq!(size_cap(100 << 20), 4 << 30, "capped at 4 GB");
        assert_eq!(size_cap(10), 1 << 20, "tiny archives keep a 1 MB allowance");
        assert!(link_escapes("a", "../x") && link_escapes("a/b", "../../x") && link_escapes("a", "/etc"));
        assert!(!link_escapes("a/b", "../c") && !link_escapes("a", "b/c") && !link_escapes("a/b/c", "../../d"));
    }

    // ---- BL1722: xz and bz2 go through the same checks as every other format ------------------------------------

    fn xz(bytes: &[u8], level: u32) -> Vec<u8> {
        let mut e = xz2::write::XzEncoder::new(vec![], level);
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    fn bz(bytes: &[u8]) -> Vec<u8> {
        let mut e = bzip2::write::BzEncoder::new(vec![], bzip2::Compression::fast());
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    /// Zeros in 1 MB pieces, compressed on the fly so a bomb never sits in memory.
    fn xz_zeros(path: &Path, mib: usize) {
        let mut e = xz2::write::XzEncoder::new(std::fs::File::create(path).unwrap(), 1);
        let chunk = vec![0u8; 1 << 20];
        for _ in 0..mib {
            e.write_all(&chunk).unwrap();
        }
        e.finish().unwrap();
    }

    fn bz_zeros(path: &Path, mib: usize) {
        let mut e = bzip2::write::BzEncoder::new(std::fs::File::create(path).unwrap(), bzip2::Compression::fast());
        let chunk = vec![0u8; 1 << 20];
        for _ in 0..mib {
            e.write_all(&chunk).unwrap();
        }
        e.finish().unwrap();
    }

    fn extract_live(root: &Path, name: &str) -> (FileModel, Result<Vec<PathBuf>, String>) {
        let mut m = model_in(root);
        select(&mut m, name);
        let r = m.extract_with_progress();
        (m, r)
    }

    #[test]
    fn xz_and_bz2_bombs_are_refused_by_the_live_extract_with_nothing_written() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        xz_zeros(&root.join("bomb.xz"), 200);
        bz_zeros(&root.join("bomb.bz2"), 150);
        // bombs inside a tar too: one 150 MB file in a tar.xz and a tar.bz2
        let big = tar_bytes(&[("zeros.bin", b'0', "", &vec![0u8; 150 << 20])]);
        std::fs::write(root.join("bomb.tar.xz"), xz(&big, 1)).unwrap();
        std::fs::write(root.join("bomb.tar.bz2"), bz(&big)).unwrap();
        drop(big);
        let before = tree(root);
        for name in ["bomb.xz", "bomb.bz2", "bomb.tar.xz", "bomb.tar.bz2"] {
            let size = std::fs::metadata(root.join(name)).unwrap().len();
            assert!(size < 2 << 20, "{name} is a small file ({size} bytes) that expands enormously");
            let t = Instant::now();
            let (m, r) = extract_live(root, name);
            let err = r.unwrap_err();
            assert!(err.contains("Archive withheld") && err.contains("zip bomb"), "{name}: {err}");
            assert!(t.elapsed().as_secs() < 20, "{name}: refused promptly ({:?})", t.elapsed());
            assert_eq!(tree(root), before, "{name}: nothing written");
            assert!(m.pending_large_archive.is_some(), "{name}: the size-only refusal can be confirmed");
        }
        // the extractor itself stops a lying archive too and leaves nothing behind
        let dest = root.join("direct");
        let err = extract(&root.join("bomb.xz"), &dest, false).unwrap_err();
        assert!(err.contains("possible zip bomb"), "{err}");
        assert!(tree(&dest).is_empty(), "the partial file was rolled back: {:?}", tree(&dest));
    }

    #[test]
    fn a_tar_xz_and_tar_bz2_with_escaping_paths_are_refused_and_write_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("work");
        std::fs::create_dir(&root).unwrap();
        let evil = tar_bytes(&[("ok.txt", b'0', "", b"fine"), ("../escape.txt", b'0', "", b"x"), ("/tmp/abs-bl1722.txt", b'0', "", b"x"), ("out", b'2', "../../etc/passwd", b"")]);
        std::fs::write(root.join("evil.tar.xz"), xz(&evil, 6)).unwrap();
        std::fs::write(root.join("evil.txz"), xz(&evil, 6)).unwrap();
        std::fs::write(root.join("evil.tar.bz2"), bz(&evil)).unwrap();
        std::fs::write(root.join("evil.tbz2"), bz(&evil)).unwrap();
        let before = tree(&root);
        for name in ["evil.tar.xz", "evil.txz", "evil.tar.bz2", "evil.tbz2"] {
            let (_m, r) = extract_live(&root, name);
            let err = r.unwrap_err();
            assert!(err.contains("unsafe path"), "{name}: {err}");
            assert_eq!(tree(&root), before, "{name}: no folder, nothing written");
        }
        assert!(!d.path().join("escape.txt").exists(), "nothing escaped the folder");
        assert!(!Path::new("/tmp/abs-bl1722.txt").exists());
        // only an escaping link: refused with the link wording
        let linky = tar_bytes(&[("ok.txt", b'0', "", b"1"), ("l", b'2', "../../x", b"")]);
        std::fs::write(root.join("link.tar.xz"), xz(&linky, 6)).unwrap();
        let (_m, r) = extract_live(&root, "link.tar.xz");
        assert!(r.unwrap_err().contains("points outside the folder"));
        // the extractor skips just the bad entries when called directly
        let rep = extract(&root.join("evil.tar.xz"), &root.join("direct"), false).unwrap();
        assert_eq!(rep.files, 1);
        assert_eq!(rep.skipped.len(), 3);
        assert_eq!(tree(&root.join("direct")), ["ok.txt"]);
    }

    #[test]
    fn benign_xz_and_bz2_archives_still_extract_through_ctrl_shift_x() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let items: &[(&str, &[u8])] = &[("docs/a.txt", b"alpha"), ("docs/deep/b.md", b"# b\n"), ("c.bin", &[0, 1, 2, 3, 255])];
        let tar_items: Vec<(&str, u8, &str, &[u8])> = items.iter().map(|(n, b)| (*n, b'0', "", *b)).collect();
        let t = tar_bytes(&tar_items);
        std::fs::write(root.join("pack.tar.xz"), xz(&t, 6)).unwrap();
        std::fs::write(root.join("pack.txz"), xz(&t, 6)).unwrap();
        std::fs::write(root.join("pack.tar.bz2"), bz(&t)).unwrap();
        std::fs::write(root.join("pack.tbz2"), bz(&t)).unwrap();
        for name in ["pack.tar.xz", "pack.txz", "pack.tar.bz2", "pack.tbz2"] {
            let _ = std::fs::remove_dir_all(root.join(FileModel::archive_stem(name)));
            let mut m = model_in(root);
            select(&mut m, name);
            let mut view = crate::view::ContentView::new();
            let mut tb = crate::toolbar::Toolbar::new();
            crate::handle_key(&mut m, &mut view, &mut tb, 45, false, true, true); // Ctrl+Shift+X: the file list
            crate::handle_key(&mut m, &mut view, &mut tb, 28, false, false, false); // Enter: extract
            wait_for_extraction(&mut m);
            let dest = root.join(FileModel::archive_stem(name));
            assert!(dest.exists(), "{name}: error={:?}", m.error_message);
            for (n, b) in items {
                assert_eq!(std::fs::read(dest.join(n)).unwrap(), *b, "{name}: {n}");
            }
            assert_eq!(tree(&dest), ["c.bin", "docs", "docs/a.txt", "docs/deep", "docs/deep/b.md"], "{name}");
            assert!(m.op_notice.as_deref().unwrap_or("").starts_with("Extraction finished"), "{:?}", m.op_notice);
        }
        // a bare .xz / .bz2 holds one file
        std::fs::write(root.join("note.txt.xz"), xz(b"just one file\n", 6)).unwrap();
        std::fs::write(root.join("memo.txt.bz2"), bz(b"another one\n")).unwrap();
        for (name, out, want) in [("note.txt.xz", "note.txt", "just one file\n"), ("memo.txt.bz2", "memo.txt", "another one\n")] {
            let (m, r) = extract_live(root, name);
            let dirs = r.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(std::fs::read_to_string(dirs[0].join(out)).unwrap(), want, "{name}");
            assert!(m.op_notice.as_deref().unwrap().starts_with("Extracted 1 file"));
        }
    }

    /// BL5568: extract_tar uses the `tar` crate which handles GNU and PAX
    /// extended headers (long paths, long names) that the previous manual
    /// parser could not. A tar.gz with a PAX long-name entry must extract
    /// successfully and produce the expected file.
    #[test]
    fn bl5568_tar_crate_handles_pax_long_names() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        // Build a tar.gz with a file whose name exceeds 100 bytes (triggers PAX header).
        let long_name = "a".repeat(120) + ".txt";
        let mut builder = tar::Builder::new(Vec::new());
        let data = b"BL5568 pax test content";
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, &long_name, &data[..]).unwrap();
        let tar_bytes = builder.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar_bytes).unwrap();
        let gz_bytes = gz.finish().unwrap();
        std::fs::write(root.join("pax-long.tar.gz"), &gz_bytes).unwrap();
        let dest = root.join("pax-out");
        std::fs::create_dir_all(&dest).unwrap();
        let report = extract(root.join("pax-long.tar.gz").as_path(), &dest, false)
            .expect("BL5568: tar crate must handle PAX long names in .tar.gz");
        assert!(report.files >= 1, "BL5568: at least one file must be extracted from PAX tar.gz");
        assert!(dest.join(&long_name).exists(), "BL5568: long-name file must exist after extraction");
    }

    #[test]
    fn a_corrupt_xz_is_refused_plainly_and_a_confirmed_large_one_extracts() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(root.join("broken.tar.xz"), b"\xfd7zXZ\x00 this is not really an xz stream").unwrap();
        let before = tree(root);
        let (_m, r) = extract_live(root, "broken.tar.xz");
        assert!(r.is_err());
        assert_eq!(tree(root), before);
        // 3 MB of zeros compresses to a few KB: over the 100x cap, so refused first, then extracted once confirmed
        let zeros = vec![0u8; 3 << 20];
        std::fs::write(root.join("zeros.xz"), xz(&zeros, 6)).unwrap();
        let mut m = model_in(root);
        select(&mut m, "zeros.xz");
        assert!(m.extract_with_progress().unwrap_err().contains("Extract again to confirm"));
        let ok = m.extract_with_progress().expect("confirmed extraction");
        assert_eq!(std::fs::metadata(ok[0].join("zeros")).unwrap().len(), 3 << 20);
    }
}
