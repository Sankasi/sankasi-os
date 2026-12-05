//! BL1609: provenance and quarantine. Files that arrive from outside (downloads, received attachments)
//! carry their origin as extended attributes; launchable ones are quarantined until the user releases them
//! with an explicit confirmation, and every touch is written to an audit log.
//!
//! Attributes: `user.xdg.origin.url` (freedesktop standard), `user.sankasi.origin.app`,
//! `user.sankasi.origin.time` (unix seconds) and `user.sankasi.quarantine` (`1` while quarantined).
use std::ffi::CString;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const X_URL: &str = "user.xdg.origin.url";
const X_REFERRER: &str = "user.xdg.referrer.url";
const X_APP: &str = "user.sankasi.origin.app";
const X_TIME: &str = "user.sankasi.origin.time";
const X_QUARANTINE: &str = "user.sankasi.quarantine";

/// Counts launches the app asked for (tests suppress the real launch).
#[cfg(test)]
pub static LAUNCHES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn cpath(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))
}

pub(crate) fn set_xattr(path: &Path, name: &str, value: &[u8]) -> io::Result<()> {
    let (p, n) = (cpath(path)?, CString::new(name).unwrap());
    // SAFETY: valid NUL-terminated strings and a value buffer of the given length.
    let rc = unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), value.as_ptr() as *const _, value.len(), 0) };
    if rc == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn get_xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
    let (p, n) = (cpath(path).ok()?, CString::new(name).ok()?);
    let mut buf = vec![0u8; 4096];
    // SAFETY: buf is writable for buf.len() bytes.
    let rc = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), buf.as_mut_ptr() as *mut _, buf.len()) };
    if rc < 0 {
        return None;
    }
    buf.truncate(rc as usize);
    Some(buf)
}

fn remove_xattr(path: &Path, name: &str) -> io::Result<()> {
    let (p, n) = (cpath(path)?, CString::new(name).unwrap());
    // SAFETY: valid NUL-terminated strings.
    let rc = unsafe { libc::removexattr(p.as_ptr(), n.as_ptr()) };
    if rc == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The app that put the file here (e.g. a browser).
    pub app: String,
    pub url: Option<String>,
    /// Unix seconds.
    pub time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    Unsigned,
    /// A detached signature file sits beside it. Presence only: nothing here verifies it.
    DetachedPresent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub origin: Option<Origin>,
    pub quarantined: bool,
    pub signature: Signature,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether `path` could run code when opened: executable bit, ELF/shebang header, or a launcher extension.
pub fn is_launchable(path: &Path) -> bool {
    if std::fs::metadata(path).map(|m| m.permissions().mode() & 0o111 != 0 && m.is_file()).unwrap_or(false) {
        return true;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if matches!(ext.as_str(), "sh" | "run" | "appimage" | "desktop" | "bin" | "exe" | "msi" | "bat" | "jar" | "py" | "pl" | "deb" | "rpm" | "cpkg" | "scr") {
        return true;
    }
    let mut head = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).map(|n| n >= 2 && (head.starts_with(b"\x7fELF") || head.starts_with(b"#!"))).unwrap_or(false)
}

/// Record where `path` came from. Called by whatever puts a file here from outside (a download client, a
/// received attachment). Launchable files are quarantined. Writes an audit entry for `app`.
pub fn receive_download(path: &Path, app: &str, url: Option<&str>) -> io::Result<Provenance> {
    set_xattr(path, X_APP, app.as_bytes())?;
    set_xattr(path, X_TIME, now().to_string().as_bytes())?;
    if let Some(u) = url {
        set_xattr(path, X_URL, u.as_bytes())?;
    }
    let quarantine = is_launchable(path);
    if quarantine {
        set_xattr(path, X_QUARANTINE, b"1")?;
    }
    audit(app, if quarantine { "received+quarantined" } else { "received" }, path);
    Ok(read(path))
}

pub fn read(path: &Path) -> Provenance {
    let text = |n: &str| get_xattr(path, n).and_then(|v| String::from_utf8(v).ok());
    let origin = text(X_APP).map(|app| Origin { app, url: text(X_URL), time: text(X_TIME).and_then(|t| t.parse().ok()).unwrap_or(0) }).or_else(|| browser_origin(path));
    let quarantined = get_xattr(path, X_QUARANTINE).as_deref() == Some(b"1");
    let sig = ["sig", "asc", "minisig"].iter().any(|e| {
        let mut s = path.as_os_str().to_owned();
        s.push(format!(".{e}"));
        PathBuf::from(s).exists()
    });
    Provenance { origin, quarantined, signature: if sig { Signature::DetachedPresent } else { Signature::Unsigned } }
}

/// The standard xattrs browsers (Firefox, Chromium) already set on downloads: where the file came from.
fn browser_origin(path: &Path) -> Option<Origin> {
    let text = |n: &str| get_xattr(path, n).and_then(|v| String::from_utf8(v).ok()).filter(|s| !s.is_empty());
    let url = text(X_URL).or_else(|| text(X_REFERRER))?;
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Some(Origin { app: "Web browser".into(), url: Some(url), time })
}

/// Names browsers and download tools use while a download is still in progress.
pub fn is_partial_download(path: &Path) -> bool {
    let n = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    n.starts_with('.') && n.ends_with(".tmp") || [".part", ".crdownload", ".download", ".tmp", ".opdownload"].iter().any(|e| n.ends_with(e))
}

/// A file that just appeared in the Downloads folder: keep the browser's origin as ours and quarantine it
/// when it could run. Files that already carry our provenance are left alone.
pub fn adopt_download(path: &Path) {
    if is_partial_download(path) || get_xattr(path, X_APP).is_some() || !path.is_file() {
        return;
    }
    let url = get_xattr(path, X_URL).or_else(|| get_xattr(path, X_REFERRER)).and_then(|v| String::from_utf8(v).ok()).filter(|s| !s.is_empty());
    let app = if url.is_some() { "Web browser" } else { "Downloads folder" };
    let _ = receive_download(path, app, url.as_deref());
}

/// Whether `path` is on a remote location (SFTP/SMB/NFS/cloud mount, or Files' own sshfs mounts).
pub fn remote_label(path: &Path) -> Option<String> {
    if let Some(label) = crate::sshfs::managed_label(path) {
        return Some(format!("SFTP {label}"));
    }
    let s = path.to_string_lossy();
    for (needle, name) in [("/gvfs/sftp:", "SFTP"), ("/gvfs/smb-share:", "SMB"), ("/gvfs/ftp:", "FTP"), ("/gvfs/dav", "WebDAV")] {
        if s.contains(needle) {
            return Some(name.to_string());
        }
    }
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    crate::index_status::parse_remote_mounts(&mounts).into_iter().find(|m| path.starts_with(&m.mount_point)).map(|m| m.label.to_string())
}

/// A file copied here from a remote location by Files: its origin is that location.
pub fn adopt_remote_copy(dest: &Path, source: &Path, remote: &str) {
    if get_xattr(dest, X_APP).is_some() || !dest.is_file() {
        return;
    }
    let url = match crate::sshfs::managed_label(source) {
        Some(label) => {
            let rel = source.strip_prefix(crate::sshfs::base_dir().join(&label)).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
            format!("sftp://{label}/{rel}")
        }
        None => format!("{}:{}", remote.split(' ').next().unwrap_or("remote").to_lowercase(), source.display()),
    };
    let _ = receive_download(dest, &format!("Files (copied from {remote})"), Some(&url));
}

pub fn is_quarantined(path: &Path) -> bool {
    get_xattr(path, X_QUARANTINE).as_deref() == Some(b"1")
}

/// The user confirmed: lift the quarantine and record it.
pub fn release(path: &Path) -> io::Result<()> {
    match remove_xattr(path, X_QUARANTINE) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(libc::ENODATA) => {}
        Err(e) => return Err(e),
    }
    audit("sankasi-files", "release-quarantine", path);
    Ok(())
}

/// Rows for the inspector: origin, signature and quarantine state, in plain words.
pub fn inspector_rows(path: &Path) -> Vec<(String, String)> {
    let p = read(path);
    let mut rows = vec![];
    if let Some(o) = &p.origin {
        let when = crate::view::format_modified(UNIX_EPOCH + std::time::Duration::from_secs(o.time));
        let from = o.url.as_deref().map(|u| format!("{} ({u})", o.app)).unwrap_or_else(|| o.app.clone());
        rows.push(("Origin".to_string(), format!("{from}, {when}")));
    }
    if p.origin.is_some() || p.quarantined || p.signature == Signature::DetachedPresent {
        rows.push((
            "Signature".to_string(),
            match p.signature {
                Signature::Unsigned => "Not signed".to_string(),
                Signature::DetachedPresent => "Detached signature present (not verified)".to_string(),
            },
        ));
    }
    if p.quarantined {
        rows.push(("Quarantine".to_string(), "Quarantined: it will not open until you release it".to_string()));
    } else if p.origin.is_some() {
        rows.push(("Quarantine".to_string(), "Not quarantined".to_string()));
    }
    rows
}

/// Where the audit log lives: `SANKASI_FILES_AUDIT_LOG`, else the user's data directory.
thread_local! {
    /// Worker threads of a service started by a test inherit the starting thread's audit path (BL1728).
    static AUDIT_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Make `p` this thread's audit path (a worker thread adopting the path its starter resolved).
pub fn set_thread_audit_path(p: PathBuf) {
    AUDIT_PATH.with(|a| *a.borrow_mut() = Some(p));
}

pub fn audit_path() -> PathBuf {
    if let Some(p) = AUDIT_PATH.with(|a| a.borrow().clone()) {
        return p;
    }
    crate::tenv::var("SANKASI_FILES_AUDIT_LOG")
        .ok()
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|d| d.join("sankasi").join("files-audit.log")))
        .unwrap_or_else(|| PathBuf::from("files-audit.log"))
}

/// BL1912: one audit line of a kind with named fields (who did what), e.g. a revoked share link.
pub fn audit_fields(kind: &str, fields: &[(&str, &str)]) {
    let mut v = serde_json::json!({"time": now(), "kind": kind});
    for (k, val) in fields {
        v[*k] = serde_json::Value::String((*val).to_string());
    }
    let log = audit_path();
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        let _ = f.write_all(format!("{v}\n").as_bytes());
    }
}

/// Append one JSON line: which app did what to which file, and when.
pub fn audit(app: &str, action: &str, path: &Path) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let line = format!("{{\"time\":{},\"app\":\"{}\",\"action\":\"{}\",\"path\":\"{}\"}}\n", now(), esc(app), esc(action), esc(&path.to_string_lossy()));
    let log = audit_path();
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        let _ = f.write_all(line.as_bytes());
    }
}
