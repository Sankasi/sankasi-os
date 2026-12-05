//! BL2501: opening what the file chooser granted. A grant is writable or read-only (the `writable` result of the FileChooser portal); a
//! read-only grant yields an `O_RDONLY` descriptor, so the app cannot write through it even when the file itself is writable.
use std::fs::{File, OpenOptions};
use std::path::Path;

/// Open `path` for a grant: `O_RDWR` when `writable`, else `O_RDONLY`.
pub fn open_granted(path: &Path, writable: bool) -> std::io::Result<File> {
    OpenOptions::new().read(true).write(writable).open(path)
}

/// The same from a `file://` URI the chooser returned.
pub fn open_granted_uri(uri: &str, writable: bool) -> std::io::Result<File> {
    let Some(rest) = uri.strip_prefix("file://") else {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "only file URIs are granted"));
    };
    open_granted(Path::new(&crate::filechooser::percent_decode(rest)), writable)
}

/// The access mode of an open descriptor (`libc::O_RDONLY`, `O_WRONLY` or `O_RDWR`).
pub fn access_mode(f: &File) -> i32 {
    use std::os::fd::AsRawFd;
    unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETFL) & libc::O_ACCMODE }
}
