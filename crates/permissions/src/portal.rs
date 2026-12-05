//! F12, F05: the file portal. An app never holds a path or a file descriptor. It holds handles the person gave it, one
//! per thing they chose, and asks the portal to read or write through them.
//!
//! - **Scoped:** each operation opens beneath the chosen folder with `openat2`: no `..`, no symlink, no other mount. A
//!   handle belongs to one app; another app holding its number gets the same answer as for a number that never existed.
//! - **Revocable:** nothing long-lived reaches the app, so a revoked handle stops at the next operation, including
//!   operations already queued. This is why there is no file descriptor passing: a descriptor outlives any revocation.
//! - **Consent first:** the choice is recorded by the consent service as a decision on an object of its own
//!   (`files.h<n>`), and every operation checks it. A no on `files` covers every handle.
//! - **Nothing to enumerate:** an app lists only inside what it was given. It is never given the home folder, a hidden
//!   folder or a credential store unless it runs outside the sandbox, and credential stores never.
//! - **Classified data:** marked by the `user.sankasi.class` attribute. A sandboxed app cannot be given a classified
//!   folder, cannot see or open a classified file inside a folder it was given, and has a limit on how many files it
//!   can go through per minute, so a folder cannot be carried off in bulk. The person can still hand it one classified
//!   file (not a secret one) by choosing that file. Files marked secret stay out of reach of a sandboxed app.
//! - **Content counts too (B11):** a file nobody marked that holds a government ID or a card number
//!   (`transfer::label_of_text`) reads as classified: a sandboxed app going through a folder does not get it, whichever
//!   part of the file it asks for. The person can still choose that one file.
use crate::consent::{Answer, HowLong, Query, State, Who, PLATFORM_SIGNER};
use crate::transfer::{label_of_text, Label, Trust};
use crate::{Access, Grant};
use sankasi_caller_identity::{CallerIdentity, HandleError, Handles, Holder};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::ffi::CString;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The attribute that marks a file or folder: `public`, `classified` or `secret`.
pub const CLASS_ATTR: &str = "user.sankasi.class";
/// Different files per minute a sandboxed app may go through on one handle.
pub const BULK_LIMIT: usize = 120;
/// Bytes in one read or write.
pub const MAX_CHUNK: usize = 1 << 20;

/// Places under home that hold keys and passwords. No app is given these through the portal, whoever asks.
const CREDENTIAL_PATHS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".pki",
    ".password-store",
    ".aws",
    ".kube",
    ".netrc",
    ".git-credentials",
    ".config/sankasi",
    ".local/share/sankasi",
    ".local/share/keyrings",
    ".mozilla",
    ".thunderbird",
    ".config/chromium",
    ".config/gcloud",
    ".docker",
    ".azure",
    ".vault-token",
    ".npmrc",
    ".pypirc",
    ".config/gh",
    ".config/rclone",
    ".config/google-chrome",
    ".config/BraveSoftware",
    ".config/Signal",
];

/// Why this path may not be given to an app of this trust, or `None`. `rel` is relative to the person's home; the
/// same table is in `sankasi_agent/consent.py`, with the cases in `tests/portal_vectors.json`.
pub fn path_refusal(rel: &str, trust: Trust) -> Option<&'static str> {
    let parts: Vec<&str> = rel
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.contains(&"..") {
        return Some("that path leaves your home folder");
    }
    let joined = parts.join("/");
    for c in CREDENTIAL_PATHS {
        if joined == *c || (joined.starts_with(c) && joined.as_bytes().get(c.len()) == Some(&b'/'))
        {
            return Some("apps are not given where your keys and passwords are kept");
        }
    }
    if trust == Trust::Sandboxed {
        if parts.is_empty() {
            return Some("a sandboxed app is not given your whole home folder");
        }
        if parts.iter().any(|p| p.starts_with('.')) {
            return Some("a sandboxed app is not given hidden folders");
        }
    }
    None
}

/// Is this answer a refusal of the app's, as opposed to something simply not being there?
fn is_refusal(error: &str) -> bool {
    const WORDS: &[&str] = &[
        "marked",
        "classified",
        "not given",
        "withdrawn",
        "too many files",
        "leaves",
        "only files and folders in your home",
        "personal data",
    ];
    WORDS.iter().any(|w| error.contains(w))
}

/// B11: what a sandboxed app going through a folder cannot read.
const HOLDS_PERSONAL_DATA: &str =
    "this holds personal data and cannot go to a sandboxed app; choose the file itself";

/// How the person chose: their click or drop is the consent, so only the host that drew it can say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Picker,
    Drop,
    OpenWith,
    /// BL2843: the person answered a files permission prompt for a folder scope.
    Prompt,
}

impl Gesture {
    pub fn name(self) -> &'static str {
        match self {
            Gesture::Picker => "picker",
            Gesture::Drop => "drop",
            Gesture::OpenWith => "open-with",
            Gesture::Prompt => "prompt",
        }
    }

    pub fn from_name(s: &str) -> Option<Gesture> {
        match s {
            "picker" => Some(Gesture::Picker),
            "drop" => Some(Gesture::Drop),
            "open-with" => Some(Gesture::OpenWith),
            "prompt" => Some(Gesture::Prompt),
            _ => None,
        }
    }
}

/// What the portal needs of the consent service.
pub trait Consent: Send + Sync {
    /// B10: the portal refused something, for the person and the records.
    fn refused(&self, _who: &Who, _what: &str, _reason: &str) {}
    fn check(&self, q: &Query) -> Answer;
    fn allow_gesture(
        &self,
        who: &Who,
        what: &Grant,
        how_long: HowLong,
        by: &str,
    ) -> Result<u64, String>;
}

struct Handle {
    who: Who,
    object: String,
    access: Access,
    root: OwnedFd,
    root_rel: String,
    is_dir: bool,
    name: String,
    trust: Trust,
    window: Instant,
    seen: HashSet<String>,
}

pub struct Portal {
    home: PathBuf,
    user: u32,
    session: String,
    consent: Arc<dyn Consent>,
    /// S1: a handle belongs to the app's own process, named when the grant is made (from the runtime's caller-to-app
    /// record), and to no other: not another process of the same app or user, and not that one after it exits.
    handles: Mutex<Handles<Handle>>,
}

/// The trust of an app, from its proven signer. A caller does not get to choose it. Platform-signed apps are `Host`
/// until the launch gate proves they run sandboxed too; everything else counts as sandboxed from day one.
pub fn trust_of(who: &Who) -> Trust {
    if who.signer == PLATFORM_SIGNER {
        Trust::Host
    } else {
        Trust::Sandboxed
    }
}

/// A handle's id on the wire.
fn hex_id(id: u64) -> String {
    format!("{id:016x}")
}

fn parse_id(s: &str) -> Option<u64> {
    (s.len() == 16)
        .then(|| u64::from_str_radix(s, 16).ok())
        .flatten()
}

fn random_id() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|e| e.to_string())?;
    Ok(crate::consent::hex(&b))
}

/// The mark of a directory entry, by name: `path` is a folder's /proc link plus the name, and the name itself is not
/// followed.
fn class_at(path: &Path) -> Label {
    class_with(path, libc::lgetxattr)
}

/// The mark of a file by its path, for a service that sends files the person chose (Sankasi Beam).
pub fn file_class(path: &Path) -> Label {
    class_at(path)
}

/// The mark of something we hold open. Its /proc link has to be followed, as the file is what it points to.
fn class_of(fd: &OwnedFd) -> Label {
    class_with(&fd_path(fd), libc::getxattr)
}

type GetXattr = unsafe extern "C" fn(
    *const libc::c_char,
    *const libc::c_char,
    *mut libc::c_void,
    libc::size_t,
) -> libc::ssize_t;

fn class_with(path: &Path, get: GetXattr) -> Label {
    let Ok(p) = CString::new(path.as_os_str().as_encoded_bytes()) else {
        return Label::Secret;
    };
    let name = CString::new(CLASS_ATTR).expect("a fixed name");
    let mut buf = [0u8; 32];
    // SAFETY: both strings are NUL-terminated and the buffer's length is passed; the kernel writes at most that
    let n = unsafe {
        get(
            p.as_ptr(),
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if n < 0 {
        let e = std::io::Error::last_os_error().raw_os_error();
        // no mark means public; anything we could not read is treated as marked
        return if e == Some(libc::ENODATA) || e == Some(libc::ENOTSUP) {
            Label::Public
        } else {
            Label::Secret
        };
    }
    match std::str::from_utf8(&buf[..n as usize]).ok().map(str::trim) {
        Some("public") => Label::Public,
        Some("classified") => Label::Classified,
        // a mark we do not know is not "public"
        _ => Label::Secret,
    }
}

fn fd_path(fd: &OwnedFd) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()))
}

/// `openat2` beneath `dir`, with no way out and through no link.
fn open_beneath(dir: &OwnedFd, rel: &str, flags: i32, mode: u32) -> std::io::Result<OwnedFd> {
    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }
    const RESOLVE_NO_XDEV: u64 = 0x01;
    const RESOLVE_NO_MAGICLINKS: u64 = 0x02;
    const RESOLVE_NO_SYMLINKS: u64 = 0x04;
    const RESOLVE_BENEATH: u64 = 0x08;
    let how = OpenHow {
        // the kernel refuses other flags with O_PATH, and a mode without O_CREAT
        flags: (flags
            | libc::O_CLOEXEC
            | if flags & libc::O_PATH == 0 {
                libc::O_NOCTTY
            } else {
                0
            }) as u64,
        mode: if flags & libc::O_CREAT != 0 {
            mode as u64
        } else {
            0
        },
        resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV,
    };
    let path = CString::new(if rel.is_empty() { "." } else { rel })
        .map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?;
    // SAFETY: the path is NUL-terminated, `how` matches the kernel's struct open_how and its size is passed
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            dir.as_raw_fd(),
            path.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the kernel just returned this descriptor to us, and nothing else owns it
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

fn is_regular(fd: &OwnedFd) -> bool {
    // SAFETY: a zeroed stat is a valid out-parameter, and the descriptor is open
    unsafe {
        let mut st: libc::stat = std::mem::zeroed();
        libc::fstat(fd.as_raw_fd(), &mut st) == 0 && (st.st_mode & libc::S_IFMT) == libc::S_IFREG
    }
}

/// A relative path in a request: plain names only.
fn clean_rel(rel: &str) -> Result<String, String> {
    if rel.len() > 4096 || rel.contains('\0') {
        return Err("that path is not valid".into());
    }
    let mut parts = vec![];
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(n) => parts.push(n.to_str().ok_or("that path is not valid")?),
            Component::CurDir => {}
            _ => return Err("that path leaves what you were given".into()),
        }
    }
    Ok(parts.join("/"))
}

impl Portal {
    pub fn new(home: PathBuf, user: u32, session: String, consent: Arc<dyn Consent>) -> Portal {
        Portal {
            home,
            user,
            session,
            consent,
            handles: Mutex::new(Handles::new()),
        }
    }

    /// B10: a no from here goes to the consent service, to keep and to tell. A file that is not there is no refusal.
    fn note<T>(&self, who: &Who, what: &str, r: Result<T, String>) -> Result<T, String> {
        if let Err(e) = &r {
            if is_refusal(e) {
                self.consent.refused(who, what, e);
            }
        }
        r
    }

    /// The person chose `path` for this app. Called only from the host socket. Returns the handle, which belongs from
    /// now on to `holder`, the app's own process as the runtime knows it. Nobody claims it by being first.
    pub fn grant(
        &self,
        who: &Who,
        path: &Path,
        access: Access,
        gesture: Gesture,
        holder: Holder,
    ) -> Result<Value, String> {
        let r = self.grant_inner(who, path, access, gesture, holder);
        self.note(who, &format!("files.{}", access.as_str()), r)
    }

    fn grant_inner(
        &self,
        who: &Who,
        path: &Path,
        access: Access,
        gesture: Gesture,
        holder: Holder,
    ) -> Result<Value, String> {
        let trust = trust_of(who);
        let real = path
            .canonicalize()
            .map_err(|_| "that file or folder cannot be found".to_string())?;
        let home = self.home.canonicalize().map_err(|e| e.to_string())?;
        let rel = real
            .strip_prefix(&home)
            .map_err(|_| "only files and folders in your home folder can be shared".to_string())?
            .to_str()
            .ok_or("that path is not valid")?
            .to_string();
        if let Some(why) = path_refusal(&rel, trust) {
            return Err(why.into());
        }
        let cpath = CString::new(real.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: a NUL-terminated path; O_PATH touches no file contents, and O_NOFOLLOW stops a late-swapped link
        let raw = unsafe {
            libc::open(
                cpath.as_ptr(),
                libc::O_PATH | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            )
        };
        if raw < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: returned to us just now
        let root = unsafe { OwnedFd::from_raw_fd(raw) };
        let meta = std::fs::metadata(fd_path(&root)).map_err(|e| e.to_string())?;
        if !meta.is_dir() && !meta.is_file() {
            return Err("only files and folders can be shared".into());
        }
        let class = class_of(&root);
        if trust == Trust::Sandboxed {
            if class == Label::Secret {
                return Err("this is marked secret and cannot go to a sandboxed app".into());
            }
            if class == Label::Classified && meta.is_dir() {
                return Err(
                    "a classified folder cannot go to a sandboxed app; choose one file".into(),
                );
            }
        }
        let id = random_id()?;
        let object = format!("files.h{}", &id[..16]);
        let grant = Grant {
            object: object.clone(),
            access,
        };
        self.consent.allow_gesture(
            who,
            &grant,
            HowLong::Session(self.session.clone()),
            gesture.name(),
        )?;
        let name = real
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let (is_dir, access_name) = (meta.is_dir(), access.as_str());
        let hid = self.handles.lock().unwrap().issue_to(
            holder,
            Handle {
                who: who.clone(),
                object,
                access,
                root,
                root_rel: rel,
                is_dir,
                name: name.clone(),
                trust,
                window: Instant::now(),
                seen: HashSet::new(),
            },
        );
        // S1: the id the app is given; it is already bound to the app's own process
        let out =
            json!({"handle": hex_id(hid), "name": name, "folder": is_dir, "access": access_name});
        Ok(out)
    }

    /// BL2843: the person answered a files prompt for `scope`: the app gets handles scoped to that one folder, a read handle and,
    /// for read and write, a separate write handle (SEC2 keeps them apart). Only what the book allows right now is given, so a
    /// read-only answer yields no write handle. Called from the host socket, like `grant`.
    pub fn grant_scope(
        &self,
        who: &Who,
        scope: crate::first_use::FileScope,
        mode: crate::first_use::FileMode,
        holder: &dyn Fn() -> Holder,
    ) -> Result<Vec<Value>, String> {
        use crate::first_use::{FileMode, FileScope};
        let (object, dir) = match scope {
            FileScope::Documents => ("files.documents", "Documents"),
            FileScope::Pictures => ("files.pictures", "Pictures"),
            FileScope::All => ("files.all", ""),
        };
        let accesses: &[Access] = match mode {
            FileMode::ReadOnly => &[Access::Read],
            FileMode::ReadWrite => &[Access::Read, Access::Write],
        };
        let path = if dir.is_empty() { self.home.clone() } else { self.home.join(dir) };
        let mut out = vec![];
        for access in accesses {
            let q = Query { user: self.user, who: who.clone(), object: object.into(), access: *access, session: self.session.clone() };
            let a = self.consent.check(&q);
            if a.state != crate::consent::State::Allowed {
                return Err(format!("{} is not allowed for this app: {}", Grant { object: object.into(), access: *access }, a.reason));
            }
            out.push(self.grant(who, &path, *access, Gesture::Prompt, holder())?);
        }
        Ok(out)
    }

    /// The handles this app has that this process may use: names, never paths.
    pub fn handles_of(&self, caller: &CallerIdentity, who: &Who) -> Vec<Value> {
        let h = self.handles.lock().unwrap();
        h.iter()
            .filter(|(id, x)| x.who == *who && h.visible_to(caller, *id))
            .map(|(id, x)| json!({"handle": hex_id(id), "name": x.name, "folder": x.is_dir, "access": x.access.as_str()}))
            .collect()
    }

    /// The caller's own handle, then consent, then the path rule, for one operation. A handle consent no longer backs
    /// is gone for good. Another process's handle, one that never existed and one whose holder has gone all answer
    /// the same.
    fn live<'a>(
        &self,
        map: &'a mut Handles<Handle>,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
        access: Access,
    ) -> Result<&'a mut Handle, String> {
        const NONE: &str = "no such handle";
        let hid = parse_id(id).ok_or(NONE)?;
        let h = match map.get(caller, hid) {
            Ok(h) if h.who == *who => h,
            Ok(_) => return Err(NONE.into()),
            Err(HandleError::Unknown | HandleError::NotYours | HandleError::Stale) => {
                return Err(NONE.into())
            }
        };
        if access != h.access {
            return Err(format!("this handle is for {} only", h.access.as_str()));
        }
        let q = Query {
            user: self.user,
            who: who.clone(),
            object: h.object.clone(),
            access,
            session: self.session.clone(),
        };
        if self.consent.check(&q).state != State::Allowed {
            map.revoke(hid);
            return Err("access was withdrawn".into());
        }
        let h = map.get(caller, hid).map_err(|_| NONE)?;
        let full = if rel.is_empty() {
            h.root_rel.clone()
        } else {
            format!("{}/{}", h.root_rel, rel)
        };
        if let Some(why) = path_refusal(&full, h.trust) {
            return Err(why.into());
        }
        Ok(h)
    }

    /// Open the thing a handle and a relative path name, checking the class of every folder on the way.
    fn open(h: &Handle, rel: &str, flags: i32) -> Result<OwnedFd, String> {
        let bad = |e: std::io::Error| match e.raw_os_error() {
            Some(libc::ENOENT) => "that file cannot be found".to_string(),
            Some(libc::EXDEV | libc::ELOOP) => "that path leaves what you were given".to_string(),
            _ => e.to_string(),
        };
        if !h.is_dir {
            if !rel.is_empty() {
                return Err("this handle is one file".into());
            }
            let c = CString::new(fd_path(&h.root).as_os_str().as_encoded_bytes())
                .map_err(|e| e.to_string())?;
            // SAFETY: reopen our own O_PATH descriptor through /proc, with the access of this operation
            let raw = unsafe {
                libc::open(
                    c.as_ptr(),
                    flags & !libc::O_CREAT | libc::O_CLOEXEC | libc::O_NOCTTY,
                )
            };
            if raw < 0 {
                return Err(bad(std::io::Error::last_os_error()));
            }
            // SAFETY: returned to us just now
            return Ok(unsafe { OwnedFd::from_raw_fd(raw) });
        }
        if h.trust == Trust::Sandboxed && !rel.is_empty() {
            let parts: Vec<&str> = rel.split('/').collect();
            for i in 1..parts.len() {
                let dir = open_beneath(
                    &h.root,
                    &parts[..i].join("/"),
                    libc::O_PATH | libc::O_DIRECTORY,
                    0,
                )
                .map_err(bad)?;
                if class_of(&dir) != Label::Public {
                    return Err("this is marked classified and cannot go to a sandboxed app".into());
                }
            }
        }
        open_beneath(&h.root, rel, flags, 0o600).map_err(bad)
    }

    /// Sandboxed apps: refuse a marked file, and count it against the bulk limit.
    fn gate_file(h: &mut Handle, rel: &str, fd: &OwnedFd) -> Result<(), String> {
        if h.trust != Trust::Sandboxed {
            return Ok(());
        }
        let class = class_of(fd);
        // a one-file handle the person chose can hold a classified file, as `grant` allows
        if class == Label::Secret || (class == Label::Classified && h.is_dir) {
            return Err("this is marked classified and cannot go to a sandboxed app".into());
        }
        if h.window.elapsed() >= Duration::from_secs(60) {
            h.window = Instant::now();
            h.seen.clear();
        }
        if h.seen.len() >= BULK_LIMIT && !h.seen.contains(rel) {
            return Err("too many files at once: choose the files you need".into());
        }
        h.seen.insert(rel.to_string());
        Ok(())
    }

    pub fn list(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
    ) -> Result<Vec<Value>, String> {
        let r = self.list_inner(caller, who, id, rel);
        self.note(who, "files.read", r)
    }

    fn list_inner(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
    ) -> Result<Vec<Value>, String> {
        let rel = clean_rel(rel)?;
        let mut map = self.handles.lock().unwrap();
        let h = self.live(&mut map, caller, who, id, &rel, Access::Read)?;
        if !h.is_dir {
            return Err("this handle is one file".into());
        }
        let dir = Self::open(h, &rel, libc::O_PATH | libc::O_DIRECTORY)?;
        if h.trust == Trust::Sandboxed && class_of(&dir) != Label::Public {
            return Err("this is marked classified and cannot go to a sandboxed app".into());
        }
        let base = fd_path(&dir);
        let mut out = vec![];
        for e in std::fs::read_dir(&base)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let Some(name) = e.file_name().to_str().map(String::from) else {
                continue;
            };
            let Ok(t) = e.file_type() else { continue };
            if !(t.is_file() || t.is_dir()) {
                continue;
            }
            let full = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let whole = format!("{}/{}", h.root_rel, full);
            if path_refusal(&whole, h.trust).is_some() {
                continue;
            }
            if h.trust == Trust::Sandboxed && class_at(&base.join(&name)) != Label::Public {
                continue;
            }
            out.push(json!({"name": name, "folder": t.is_dir()}));
        }
        out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok(out)
    }

    pub fn read(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, String> {
        let r = self.read_inner(caller, who, id, rel, offset, len);
        self.note(who, "files.read", r)
    }

    fn read_inner(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, String> {
        let rel = clean_rel(rel)?;
        let mut map = self.handles.lock().unwrap();
        let h = self.live(&mut map, caller, who, id, &rel, Access::Read)?;
        // O_NONBLOCK so a FIFO swapped in cannot hang the portal; it is then refused as not regular
        let fd = Self::open(h, &rel, libc::O_RDONLY | libc::O_NONBLOCK)?;
        if !is_regular(&fd) {
            return Err("only files can be read".into());
        }
        Self::gate_file(h, &rel, &fd)?;
        let scan = h.trust == Trust::Sandboxed && h.is_dir;
        if scan {
            // from the start, as an ID early in the file marks all of it; and the part asked for, below
            let mut head = vec![0u8; MAX_CHUNK];
            // SAFETY: the buffer is valid for its length, and the descriptor is open
            let n = unsafe { libc::pread(fd.as_raw_fd(), head.as_mut_ptr().cast(), head.len(), 0) };
            if n > 0
                && label_of_text(&String::from_utf8_lossy(&head[..n as usize])) != Label::Public
            {
                return Err(HOLDS_PERSONAL_DATA.into());
            }
        }
        let mut buf = vec![0u8; len.min(MAX_CHUNK)];
        // SAFETY: the buffer is valid for its length, and the descriptor is open
        let n = unsafe {
            libc::pread(
                fd.as_raw_fd(),
                buf.as_mut_ptr().cast(),
                buf.len(),
                offset as libc::off_t,
            )
        };
        if n < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        buf.truncate(n as usize);
        if scan && label_of_text(&String::from_utf8_lossy(&buf)) != Label::Public {
            return Err(HOLDS_PERSONAL_DATA.into());
        }
        Ok(buf)
    }

    pub fn write(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
        offset: u64,
        data: &[u8],
    ) -> Result<usize, String> {
        let r = self.write_inner(caller, who, id, rel, offset, data);
        self.note(who, "files.write", r)
    }

    fn write_inner(
        &self,
        caller: &CallerIdentity,
        who: &Who,
        id: &str,
        rel: &str,
        offset: u64,
        data: &[u8],
    ) -> Result<usize, String> {
        let rel = clean_rel(rel)?;
        if data.len() > MAX_CHUNK {
            return Err("that is too much for one write".into());
        }
        let mut map = self.handles.lock().unwrap();
        let h = self.live(&mut map, caller, who, id, &rel, Access::Write)?;
        let fd = Self::open(h, &rel, libc::O_WRONLY | libc::O_CREAT | libc::O_NONBLOCK)?;
        if !is_regular(&fd) {
            return Err("only files can be written".into());
        }
        Self::gate_file(h, &rel, &fd)?;
        // SAFETY: the data is valid for its length, and the descriptor is open
        let n = unsafe {
            libc::pwrite(
                fd.as_raw_fd(),
                data.as_ptr().cast(),
                data.len(),
                offset as libc::off_t,
            )
        };
        if n < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(n as usize)
    }

    /// Forget every handle of an app (it quit, or the person withdrew it).
    pub fn drop_app(&self, who: &Who) {
        self.handles.lock().unwrap().retain(|h| h.who != *who);
    }

    /// One app's connection. The app is who the listener was made for: nothing it sends can change that.
    pub fn serve_app_conn(&self, who: &Who, s: UnixStream) {
        // S1: whose handles these are is the process on this connection, from the kernel
        let Ok(caller) = CallerIdentity::of(&s) else {
            return;
        };
        let _ = s.set_read_timeout(Some(Duration::from_secs(300)));
        let Ok(mut w) = s.try_clone() else { return };
        let mut r = BufReader::new(s.take(u64::MAX));
        let mut line = String::new();
        loop {
            line.clear();
            r.get_mut().set_limit(1 << 16);
            match r.read_line(&mut line) {
                Ok(n) if n > 0 && line.ends_with('\n') => {}
                _ => return,
            }
            let Ok(req) = serde_json::from_str::<Value>(&line) else {
                return;
            };
            let id = req["handle"].as_str().unwrap_or("");
            let rel = req["path"].as_str().unwrap_or("");
            let offset = req["offset"].as_u64().unwrap_or(0);
            let len = req["len"].as_u64().unwrap_or(0) as usize;
            let mut body: Vec<u8> = vec![];
            let reply = match req["method"].as_str() {
                Some("handles") => json!({"ok": true, "handles": self.handles_of(&caller, who)}),
                Some("list") => match self.list(&caller, who, id, rel) {
                    Ok(e) => json!({"ok": true, "entries": e}),
                    Err(e) => json!({"ok": false, "error": e}),
                },
                Some("read") => match self.read(&caller, who, id, rel, offset, len) {
                    Ok(d) => {
                        let reply = json!({"ok": true, "len": d.len()});
                        body = d;
                        reply
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                },
                Some("write") => {
                    if len > MAX_CHUNK {
                        return;
                    }
                    let mut data = vec![0u8; len];
                    r.get_mut().set_limit(len as u64);
                    if r.read_exact(&mut data).is_err() {
                        return;
                    }
                    match self.write(&caller, who, id, rel, offset, &data) {
                        Ok(n) => json!({"ok": true, "written": n}),
                        Err(e) => json!({"ok": false, "error": e}),
                    }
                }
                _ => json!({"ok": false, "error": "unknown method"}),
            };
            let mut out = reply.to_string().into_bytes();
            out.push(b'\n');
            out.extend_from_slice(&body);
            if w.write_all(&out).is_err() {
                return;
            }
        }
    }
}

/// Make the socket for one app, and serve it. The launcher binds this one socket into that app's sandbox.
pub fn listen_for_app(portal: Arc<Portal>, who: Who, path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::remove_file(path);
    let l = UnixListener::bind(path).map_err(|e| e.to_string())?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            // S1: no identity from the kernel, no service
            if sankasi_caller_identity::CallerIdentity::of(&s).is_err() {
                continue;
            }
            let (p, w) = (portal.clone(), who.clone());
            std::thread::spawn(move || p.serve_app_conn(&w, s));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consent::{Who, PLATFORM_SIGNER};

    #[test]
    fn gesture_clone_copy_debug_and_partial_eq() {
        for g in [Gesture::Picker, Gesture::Drop, Gesture::OpenWith] {
            let cloned = g.clone();
            let copied = g;
            assert_eq!(g, cloned);
            assert_eq!(g, copied);
            let debug = format!("{:?}", g);
            assert!(!debug.is_empty());
        }
        assert_ne!(Gesture::Picker, Gesture::Drop);
        assert_ne!(Gesture::Drop, Gesture::OpenWith);
    }

    #[test]
    fn gesture_name_all_variants() {
        assert_eq!(Gesture::Picker.name(), "picker");
        assert_eq!(Gesture::Drop.name(), "drop");
        assert_eq!(Gesture::OpenWith.name(), "open-with");
    }

    #[test]
    fn gesture_from_name_all_valid_and_unknown() {
        assert_eq!(Gesture::from_name("picker"), Some(Gesture::Picker));
        assert_eq!(Gesture::from_name("drop"), Some(Gesture::Drop));
        assert_eq!(Gesture::from_name("open-with"), Some(Gesture::OpenWith));
        assert_eq!(Gesture::from_name("unknown"), None);
        assert_eq!(Gesture::from_name(""), None);
        assert_eq!(Gesture::from_name("PICKER"), None);
    }

    #[test]
    fn trust_of_platform_signer_is_host() {
        let who = Who {
            app_id: "com.example.app".into(),
            signer: PLATFORM_SIGNER.into(),
        };
        assert_eq!(trust_of(&who), Trust::Host);
    }

    #[test]
    fn trust_of_non_platform_signer_is_sandboxed() {
        let who = Who {
            app_id: "com.example.app".into(),
            signer: "some-other-signer".into(),
        };
        assert_eq!(trust_of(&who), Trust::Sandboxed);
    }

    #[test]
    fn path_refusal_dotdot_is_rejected() {
        assert!(path_refusal("../etc/passwd", Trust::Host).is_some());
        assert!(path_refusal("foo/../bar", Trust::Platform).is_some());
    }

    #[test]
    fn path_refusal_credential_paths_are_rejected() {
        for trust in [Trust::Sandboxed, Trust::Host, Trust::Platform] {
            assert!(path_refusal(".ssh", trust).is_some());
            assert!(path_refusal(".ssh/id_rsa", trust).is_some());
            assert!(path_refusal(".gnupg", trust).is_some());
            assert!(path_refusal(".config/gh", trust).is_some());
        }
    }

    #[test]
    fn path_refusal_sandboxed_home_root_is_rejected() {
        assert!(path_refusal("", Trust::Sandboxed).is_some());
        assert!(path_refusal(".", Trust::Sandboxed).is_some());
    }

    #[test]
    fn path_refusal_sandboxed_hidden_folder_is_rejected() {
        assert!(path_refusal(".hidden/file", Trust::Sandboxed).is_some());
        assert!(path_refusal("foo/.bar", Trust::Sandboxed).is_some());
    }

    #[test]
    fn path_refusal_sandboxed_normal_path_is_allowed() {
        assert!(path_refusal("Documents/report.pdf", Trust::Sandboxed).is_none());
        assert!(path_refusal("Pictures/photo.jpg", Trust::Sandboxed).is_none());
    }

    #[test]
    fn path_refusal_host_normal_path_is_allowed() {
        assert!(path_refusal("Documents/report.pdf", Trust::Host).is_none());
        assert!(path_refusal(".hidden/file", Trust::Host).is_none());
    }

    #[test]
    fn path_refusal_platform_normal_path_is_allowed() {
        assert!(path_refusal("anything/at/all", Trust::Platform).is_none());
        assert!(path_refusal(".hidden/deep/path", Trust::Platform).is_none());
    }

    #[test]
    fn path_refusal_dots_in_path_are_stripped() {
        // "." segments are filtered out, so "./foo" becomes "foo"
        assert!(path_refusal("./Documents/file.txt", Trust::Sandboxed).is_none());
    }

    #[test]
    fn access_clone_copy_debug_and_partial_eq() {
        for a in [Access::Read, Access::Write] {
            let cloned = a.clone();
            let copied = a;
            assert_eq!(a, cloned);
            assert_eq!(a, copied);
            let debug = format!("{:?}", a);
            assert!(!debug.is_empty());
        }
        assert_ne!(Access::Read, Access::Write);
    }

    #[test]
    fn grant_clone_debug_display_and_partial_eq() {
        let g = Grant {
            object: "files".into(),
            access: Access::Read,
        };
        let cloned = g.clone();
        assert_eq!(g, cloned);
        assert_eq!(g.to_string(), "files.read");
        let debug = format!("{:?}", g);
        assert!(debug.contains("Grant"));
        let other = Grant {
            object: "files".into(),
            access: Access::Write,
        };
        assert_ne!(g, other);
    }
}
