//! BL1763: descriptor-relative file operations. A `Dir` is an opened directory; everything below it is reached by one name
//! at a time through `openat2` with `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS` (or `*at` calls that never follow a symlink),
//! so a folder swapped for a link between a check and its use cannot send a write, a delete or a rename somewhere else:
//! the open fails with ELOOP and the operation stops with a named error. Only the root the person chose is resolved by
//! path, once.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::ffi::{CStr, CString, OsStr, OsString};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const RESOLVE_NO_MAGICLINKS: u64 = 0x02;
const RESOLVE_NO_SYMLINKS: u64 = 0x04;
const RESOLVE_BENEATH: u64 = 0x08;

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

#[cfg(test)]
pub static BEFORE_OPEN: std::sync::Mutex<Option<Box<dyn Fn(&Path) + Send>>> = std::sync::Mutex::new(None);

fn cstr(name: &OsStr) -> io::Result<CString> {
    CString::new(name.as_bytes()).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))
}

/// A single path component: never empty, never `.` or `..`, never contains a slash.
fn check_name(name: &OsStr) -> io::Result<()> {
    let b = name.as_bytes();
    if b.is_empty() || b == b"." || b == b".." || b.contains(&b'/') || b.contains(&0) {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    Ok(())
}

fn openat2(dirfd: RawFd, name: &CStr, flags: i32, mode: u32) -> io::Result<OwnedFd> {
    let how = OpenHow { flags: flags as u64 | libc::O_CLOEXEC as u64, mode: mode as u64, resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS };
    let r = unsafe { libc::syscall(libc::SYS_openat2, dirfd, name.as_ptr(), &how as *const OpenHow, std::mem::size_of::<OpenHow>()) };
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedFd::from_raw_fd(r as RawFd) })
    }
}

/// The error for a name that turned out to be a link (or to lead outside): the operation stops, nothing is followed.
pub fn is_redirect(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::ELOOP) | Some(libc::EXDEV) | Some(libc::EMLINK))
}

#[derive(Debug)]
pub struct Dir {
    fd: OwnedFd,
    pub path: PathBuf,
}

impl Dir {
    /// Open the folder the person chose. This is the only step that resolves a path (links in it are followed).
    pub fn open_path(p: &Path) -> io::Result<Dir> {
        let c = cstr(p.as_os_str())?;
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Dir { fd: unsafe { OwnedFd::from_raw_fd(fd) }, path: p.to_path_buf() })
    }

    /// The folder holding `p` and the final name: how an operation on `p` is anchored.
    pub fn parent_of(p: &Path) -> io::Result<(Dir, OsString)> {
        let name = p.file_name().ok_or_else(|| io::Error::from_raw_os_error(libc::EINVAL))?.to_os_string();
        let parent = match p.parent() {
            Some(x) if !x.as_os_str().is_empty() => x.to_path_buf(),
            _ => PathBuf::from("."),
        };
        Ok((Dir::open_path(&parent)?, name))
    }

    pub fn try_clone(&self) -> io::Result<Dir> {
        let fd = unsafe { libc::fcntl(self.raw(), libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Dir { fd: unsafe { OwnedFd::from_raw_fd(fd) }, path: self.path.clone() })
    }

    fn raw(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    pub fn open_dir(&self, name: &OsStr) -> io::Result<Dir> {
        check_name(name)?;
        #[cfg(test)]
        if let Some(h) = BEFORE_OPEN.lock().unwrap().as_ref() {
            h(&self.path.join(name));
        }
        let fd = openat2(self.raw(), &cstr(name)?, libc::O_RDONLY | libc::O_DIRECTORY, 0)?;
        Ok(Dir { fd, path: self.path.join(name) })
    }

    pub fn open_read(&self, name: &OsStr) -> io::Result<std::fs::File> {
        check_name(name)?;
        Ok(std::fs::File::from(openat2(self.raw(), &cstr(name)?, libc::O_RDONLY, 0)?))
    }

    /// A new file that must not exist yet.
    pub fn create_file(&self, name: &OsStr, mode: u32) -> io::Result<std::fs::File> {
        check_name(name)?;
        Ok(std::fs::File::from(openat2(self.raw(), &cstr(name)?, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, mode)?))
    }

    pub fn mkdir(&self, name: &OsStr, mode: u32) -> io::Result<()> {
        check_name(name)?;
        let r = unsafe { libc::mkdirat(self.raw(), cstr(name)?.as_ptr(), mode as libc::mode_t) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// `lstat` of a name in this folder (never follows).
    pub fn stat(&self, name: &OsStr) -> io::Result<libc::stat> {
        check_name(name)?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::fstatat(self.raw(), cstr(name)?.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) };
        if r == 0 { Ok(st) } else { Err(io::Error::last_os_error()) }
    }

    pub fn exists(&self, name: &OsStr) -> bool {
        self.stat(name).is_ok()
    }

    pub fn read_link(&self, name: &OsStr) -> io::Result<OsString> {
        check_name(name)?;
        let mut buf = vec![0u8; 4096];
        let n = unsafe { libc::readlinkat(self.raw(), cstr(name)?.as_ptr(), buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        buf.truncate(n as usize);
        Ok(OsString::from_vec(buf))
    }

    pub fn symlink(&self, target: &OsStr, name: &OsStr) -> io::Result<()> {
        check_name(name)?;
        let r = unsafe { libc::symlinkat(cstr(target)?.as_ptr(), self.raw(), cstr(name)?.as_ptr()) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn hard_link(&self, existing: &OsStr, dst: &Dir, name: &OsStr) -> io::Result<()> {
        check_name(existing)?;
        check_name(name)?;
        let r = unsafe { libc::linkat(self.raw(), cstr(existing)?.as_ptr(), dst.raw(), cstr(name)?.as_ptr(), 0) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn unlink(&self, name: &OsStr) -> io::Result<()> {
        check_name(name)?;
        let r = unsafe { libc::unlinkat(self.raw(), cstr(name)?.as_ptr(), 0) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn rmdir(&self, name: &OsStr) -> io::Result<()> {
        check_name(name)?;
        let r = unsafe { libc::unlinkat(self.raw(), cstr(name)?.as_ptr(), libc::AT_REMOVEDIR) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// Rename `name` here to `new` in `dst`, failing instead of replacing anything already there.
    pub fn rename_noreplace(&self, name: &OsStr, dst: &Dir, new: &OsStr) -> io::Result<()> {
        check_name(name)?;
        check_name(new)?;
        let r = unsafe { libc::renameat2(self.raw(), cstr(name)?.as_ptr(), dst.raw(), cstr(new)?.as_ptr(), libc::RENAME_NOREPLACE) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// Change the permission bits of the entry `name` (a link itself is never followed: its target is not touched).
    pub fn chmod(&self, name: &OsStr, mode: u32) -> io::Result<()> {
        check_name(name)?;
        let fd = openat2(self.raw(), &cstr(name)?, libc::O_PATH, 0)?;
        // chmod through the descriptor (a /proc/self/fd path names exactly that open file, not whatever the name is now)
        let proc = CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap();
        let r = unsafe { libc::chmod(proc.as_ptr(), mode as libc::mode_t) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// Change owner and/or group (`None` keeps it); a link itself is never followed.
    pub fn chown(&self, name: &OsStr, uid: Option<u32>, gid: Option<u32>) -> io::Result<()> {
        check_name(name)?;
        let r = unsafe { libc::fchownat(self.raw(), cstr(name)?.as_ptr(), uid.unwrap_or(u32::MAX), gid.unwrap_or(u32::MAX), libc::AT_SYMLINK_NOFOLLOW) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn fchmod(&self, mode: u32) -> io::Result<()> {
        let r = unsafe { libc::fchmod(self.raw(), mode as libc::mode_t) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// The names in this folder, sorted.
    pub fn names(&self) -> io::Result<Vec<OsString>> {
        let dup = unsafe { libc::dup(self.raw()) };
        if dup < 0 {
            return Err(io::Error::last_os_error());
        }
        let d = unsafe { libc::fdopendir(dup) };
        if d.is_null() {
            let e = io::Error::last_os_error();
            unsafe { libc::close(dup) };
            return Err(e);
        }
        unsafe { libc::rewinddir(d) };
        let mut out = Vec::new();
        loop {
            let e = unsafe { libc::readdir(d) };
            if e.is_null() {
                break;
            }
            let name = unsafe { CStr::from_ptr((*e).d_name.as_ptr()) }.to_bytes().to_vec();
            if name != b"." && name != b".." {
                out.push(OsString::from_vec(name));
            }
        }
        unsafe { libc::closedir(d) };
        out.sort();
        Ok(out)
    }
}

fn mode_of(st: &libc::stat) -> u32 {
    st.st_mode & 0o7777
}

fn kind_of(st: &libc::stat) -> u32 {
    st.st_mode & libc::S_IFMT
}

pub fn is_dir(st: &libc::stat) -> bool {
    kind_of(st) == libc::S_IFDIR
}

pub fn is_symlink(st: &libc::stat) -> bool {
    kind_of(st) == libc::S_IFLNK
}

/// Copy `src_name` (in `src_parent`) to `dst_name` (in `dst_parent`), folders recursively, links as links. Every step is
/// relative to an opened folder. `tick` is called with the bytes of each chunk written and may stop the copy by returning
/// an error. Nothing is overwritten.
pub fn copy_tree(src_parent: &Dir, src_name: &OsStr, dst_parent: &Dir, dst_name: &OsStr, tick: &mut dyn FnMut(&OsStr, u64) -> io::Result<()>) -> io::Result<()> {
    let st = src_parent.stat(src_name)?;
    if is_dir(&st) {
        dst_parent.mkdir(dst_name, 0o700)?;
        let (sd, dd) = (src_parent.open_dir(src_name)?, dst_parent.open_dir(dst_name)?);
        for n in sd.names()? {
            copy_tree(&sd, &n, &dd, &n, tick)?;
        }
        dd.fchmod(mode_of(&st))?;
    } else if is_symlink(&st) {
        dst_parent.symlink(&src_parent.read_link(src_name)?, dst_name)?;
    } else if kind_of(&st) == libc::S_IFREG {
        let mut input = src_parent.open_read(src_name)?;
        let mut output = dst_parent.create_file(dst_name, 0o600)?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n])?;
            tick(src_name, n as u64)?;
        }
        output.flush()?;
        let r = unsafe { libc::fchmod(output.as_raw_fd(), mode_of(&st) as libc::mode_t) };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
    } else {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "Only regular files, folders and symbolic links can be copied"));
    }
    Ok(())
}

/// Remove `name` and everything below it. A link is removed itself, never followed.
pub fn remove_tree(parent: &Dir, name: &OsStr) -> io::Result<()> {
    let st = match parent.stat(name) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if is_dir(&st) {
        let d = parent.open_dir(name)?;
        for n in d.names()? {
            remove_tree(&d, &n)?;
        }
        drop(d);
        parent.rmdir(name)
    } else {
        parent.unlink(name)
    }
}

/// Path-level conveniences: anchor on the parent folder, then act on the final name.
pub fn copy_path(src: &Path, dst: &Path, tick: &mut dyn FnMut(&OsStr, u64) -> io::Result<()>) -> io::Result<()> {
    let ((sp, sn), (dp, dn)) = (Dir::parent_of(src)?, Dir::parent_of(dst)?);
    copy_tree(&sp, &sn, &dp, &dn, tick)
}

/// Like `remove_path`, but a name that is not there is an error (what a delete the person asked for must report).
pub fn remove_path_strict(p: &Path) -> io::Result<()> {
    let (d, n) = Dir::parent_of(p)?;
    d.stat(&n)?;
    remove_tree(&d, &n)
}

pub fn remove_path(p: &Path) -> io::Result<()> {
    match Dir::parent_of(p) {
        Ok((d, n)) => remove_tree(&d, &n),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn rename_noreplace_path(src: &Path, dst: &Path) -> io::Result<()> {
    let ((sp, sn), (dp, dn)) = (Dir::parent_of(src)?, Dir::parent_of(dst)?);
    sp.rename_noreplace(&sn, &dp, &dn)
}

pub fn chmod_path(p: &Path, mode: u32) -> io::Result<()> {
    let (d, n) = Dir::parent_of(p)?;
    d.chmod(&n, mode)
}

pub fn chown_path(p: &Path, uid: Option<u32>, gid: Option<u32>) -> io::Result<()> {
    let (d, n) = Dir::parent_of(p)?;
    d.chown(&n, uid, gid)
}
