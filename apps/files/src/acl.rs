//! BL1605: POSIX ACL view and edit through a typed adapter over libacl.
//!
//! Named users, named groups, the owning user/group, the mask and other entries are read via
//! `acl_get_file` / `acl_get_fd` equivalents and edited via `acl_set_file`. Default ACLs on
//! directories are handled through `ACL_TYPE_DEFAULT`. Filesystems that do not support ACLs
//! return [`AclError::Unsupported`] so callers can show a clear message instead of a raw errno.
//!
//! The public surface is structured data — no shell strings, no parsing of `getfacl` output.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::ffi::{CStr, CString};
use std::fmt;
use std::os::raw::{c_int, c_void};
use std::path::Path;

// ---------------------------------------------------------------------------
// libacl FFI — only the symbols we need, kept private.
// ---------------------------------------------------------------------------

/// Opaque ACL handle returned by libacl.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct AclT(*mut c_void);

/// Opaque ACL entry handle (iterator cursor inside an ACL).
#[repr(transparent)]
#[derive(Clone, Copy)]
struct AclEntryT(*mut c_void);

/// Opaque permission set inside an entry.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct AclPermsetT(*mut c_void);

const ACL_TYPE_ACCESS: c_int = 0x8000;
const ACL_TYPE_DEFAULT: c_int = 0x4000;

const ACL_USER_OBJ: c_int = 0x01;
const ACL_USER: c_int = 0x02;
const ACL_GROUP_OBJ: c_int = 0x04;
const ACL_GROUP: c_int = 0x08;
const ACL_MASK: c_int = 0x10;
const ACL_OTHER: c_int = 0x20;

const ACL_READ: c_int = 0x04;
const ACL_WRITE: c_int = 0x02;
const ACL_EXECUTE: c_int = 0x01;

const ACL_FIRST_ENTRY: c_int = 0;
const ACL_NEXT_ENTRY: c_int = 1;

// libacl is opened at run time (dlopen of libacl.so.1), not linked: a machine without the library (or without its libacl1-dev
// link name, as the build host has) still builds and runs, and the ACL view says that ACLs are unavailable.

fn acl_lib() -> Option<*mut c_void> {
    use std::sync::OnceLock;
    struct Handle(*mut c_void);
    // SAFETY: a dlopen handle is process-wide and never closed.
    unsafe impl Send for Handle {}
    unsafe impl Sync for Handle {}
    static LIB: OnceLock<Option<Handle>> = OnceLock::new();
    LIB.get_or_init(|| {
        for name in [&b"libacl.so.1\0"[..], &b"libacl.so\0"[..]] {
            // SAFETY: `name` is NUL-terminated.
            let h = unsafe { libc::dlopen(name.as_ptr() as *const libc::c_char, libc::RTLD_NOW | libc::RTLD_LOCAL) };
            if !h.is_null() {
                return Some(Handle(h));
            }
        }
        None
    })
    .as_ref()
    .map(|h| h.0)
}

/// Whether libacl could be loaded.
pub fn available() -> bool {
    acl_lib().is_some()
}

/// A libacl function resolved on first use: its body calls the library, or, when it is not there, sets `errno` to `ENOSYS` and returns
/// `$fail` (what the library itself returns on an error).
macro_rules! acl_fn {
    ($name:ident($($arg:ident : $ty:ty),*) -> $ret:ty, $fail:expr) => {
        unsafe fn $name($($arg: $ty),*) -> $ret {
            type F = unsafe extern "C" fn($($ty),*) -> $ret;
            static SYM: std::sync::OnceLock<Option<F>> = std::sync::OnceLock::new();
            let f = SYM.get_or_init(|| {
                let h = acl_lib()?;
                let p = libc::dlsym(h, concat!(stringify!($name), "\0").as_ptr() as *const libc::c_char);
                if p.is_null() { None } else { Some(std::mem::transmute::<*mut c_void, F>(p)) }
            });
            match f {
                Some(f) => f($($arg),*),
                None => {
                    *libc::__errno_location() = libc::ENOSYS;
                    $fail
                }
            }
        }
    };
}

acl_fn!(acl_get_file(path_p: *const libc::c_char, type_: c_int) -> AclT, AclT(std::ptr::null_mut()));
acl_fn!(acl_set_file(path_p: *const libc::c_char, type_: c_int, acl: AclT) -> c_int, -1);
acl_fn!(acl_free(obj: *mut c_void) -> c_int, -1);
acl_fn!(acl_get_entry(acl: AclT, entry_id: c_int, entry_p: *mut AclEntryT) -> c_int, -1);
acl_fn!(acl_get_tag_type(entry: AclEntryT, tag_type_p: *mut c_int) -> c_int, -1);
acl_fn!(acl_get_qualifier(entry: AclEntryT) -> *mut c_void, std::ptr::null_mut());
acl_fn!(acl_get_permset(entry: AclEntryT, permset_p: *mut AclPermsetT) -> c_int, -1);
acl_fn!(acl_get_perm(permset: AclPermsetT, perm: c_int) -> c_int, -1);
acl_fn!(acl_to_text(acl: AclT, len_p: *mut libc::ssize_t) -> *mut libc::c_char, std::ptr::null_mut());
acl_fn!(acl_from_text(buf_p: *const libc::c_char) -> AclT, AclT(std::ptr::null_mut()));
acl_fn!(acl_valid(acl: AclT) -> c_int, -1);
acl_fn!(acl_init(count: c_int) -> AclT, AclT(std::ptr::null_mut()));
acl_fn!(acl_create_entry(acl_p: *mut AclT, entry_p: *mut AclEntryT) -> c_int, -1);
acl_fn!(acl_set_tag_type(entry: AclEntryT, tag_type: c_int) -> c_int, -1);
acl_fn!(acl_set_qualifier(entry: AclEntryT, qualifier_p: *const c_void) -> c_int, -1);
acl_fn!(acl_add_perm(permset: AclPermsetT, perm: c_int) -> c_int, -1);
acl_fn!(acl_clear_perms(permset: AclPermsetT) -> c_int, -1);
acl_fn!(acl_calc_mask(acl_p: *mut AclT) -> c_int, -1);

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// What went wrong when working with ACLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AclError {
    /// The filesystem does not support POSIX ACLs (`ENOTSUP`, `EOPNOTSUPP`).
    Unsupported,
    /// Permission denied reading or writing the ACL.
    PermissionDenied,
    /// The path does not exist.
    NotFound,
    /// libacl returned an error we map to a string.
    Other(String),
}

impl fmt::Display for AclError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AclError::Unsupported => write!(f, "this filesystem does not support ACLs"),
            AclError::PermissionDenied => write!(f, "permission denied"),
            AclError::NotFound => write!(f, "path not found"),
            AclError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for AclError {}

fn last_acl_error() -> AclError {
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ENOTSUP) => AclError::Unsupported, // ENOTSUP == EOPNOTSUPP on Linux
        Some(libc::EPERM) | Some(libc::EACCES) => AclError::PermissionDenied,
        Some(libc::ENOENT) => AclError::NotFound,
        Some(libc::ENOSYS) => AclError::Other("ACLs are unavailable (libacl.so.1 is not installed)".into()),
        _ => AclError::Other(e.to_string()),
    }
}

/// One permission bit inside an ACL entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perm {
    Read,
    Write,
    Execute,
}

/// The kind of principal an ACL entry applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag {
    /// The file's owning user.
    UserObj,
    /// A named user (uid).
    User(u32),
    /// The file's owning group.
    GroupObj,
    /// A named group (gid).
    Group(u32),
    /// The ACL mask — limits effective rights for named users, named groups and the owning group.
    Mask,
    /// Everyone else.
    Other,
}

impl Tag {
    fn from_raw(tag: c_int, qualifier: Option<u32>) -> Option<Self> {
        match tag {
            ACL_USER_OBJ => Some(Tag::UserObj),
            ACL_USER => qualifier.map(Tag::User),
            ACL_GROUP_OBJ => Some(Tag::GroupObj),
            ACL_GROUP => qualifier.map(Tag::Group),
            ACL_MASK => Some(Tag::Mask),
            ACL_OTHER => Some(Tag::Other),
            _ => None,
        }
    }

    fn to_raw(&self) -> (c_int, Option<u32>) {
        match *self {
            Tag::UserObj => (ACL_USER_OBJ, None),
            Tag::User(id) => (ACL_USER, Some(id)),
            Tag::GroupObj => (ACL_GROUP_OBJ, None),
            Tag::Group(id) => (ACL_GROUP, Some(id)),
            Tag::Mask => (ACL_MASK, None),
            Tag::Other => (ACL_OTHER, None),
        }
    }

    /// Human-readable label for UI rows.
    pub fn label(&self) -> String {
        match self {
            Tag::UserObj => "Owner".into(),
            Tag::User(id) => format!("User #{id}"),
            Tag::GroupObj => "Owning group".into(),
            Tag::Group(id) => format!("Group #{id}"),
            Tag::Mask => "Mask".into(),
            Tag::Other => "Others".into(),
        }
    }
}

/// A single ACL entry: who it applies to and which bits are granted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub tag: Tag,
    pub perms: Vec<Perm>,
}

impl Entry {
    /// Effective permissions after applying the mask. For `Tag::Mask`, `Tag::UserObj` and
    /// `Tag::Other` the mask does not apply, so the returned set equals `self.perms`.
    pub fn effective(&self, mask: Option<&[Perm]>) -> Vec<Perm> {
        match self.tag {
            Tag::UserObj | Tag::Mask | Tag::Other => self.perms.clone(),
            _ => match mask {
                Some(m) => self.perms.iter().copied().filter(|p| m.contains(p)).collect(),
                None => self.perms.clone(),
            },
        }
    }

    /// `"rwx"` style triple for this entry.
    pub fn bits_string(&self) -> String {
        let mut s = String::with_capacity(3);
        s.push(if self.perms.contains(&Perm::Read) { 'r' } else { '-' });
        s.push(if self.perms.contains(&Perm::Write) { 'w' } else { '-' });
        s.push(if self.perms.contains(&Perm::Execute) { 'x' } else { '-' });
        s
    }

    /// `"rw-"` style triple after the mask is applied.
    pub fn effective_bits_string(&self, mask: Option<&[Perm]>) -> String {
        let eff = self.effective(mask);
        let mut s = String::with_capacity(3);
        s.push(if eff.contains(&Perm::Read) { 'r' } else { '-' });
        s.push(if eff.contains(&Perm::Write) { 'w' } else { '-' });
        s.push(if eff.contains(&Perm::Execute) { 'x' } else { '-' });
        s
    }
}

/// The full ACL view for one file or directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AclView {
    /// Access ACL entries.
    pub access: Vec<Entry>,
    /// Default ACL entries (only meaningful on directories; empty otherwise).
    pub default: Vec<Entry>,
}

impl AclView {
    /// The mask entry from the access ACL, if present.
    pub fn mask(&self) -> Option<&Entry> {
        self.access.iter().find(|e| e.tag == Tag::Mask)
    }

    /// The mask's permission set, for passing to [`Entry::effective`].
    pub fn mask_perms(&self) -> Option<Vec<Perm>> {
        self.mask().map(|e| e.perms.clone())
    }

    /// Whether the underlying filesystem supports ACLs at all. Callers should check this before
    /// offering edit controls.
    pub fn has_entries(&self) -> bool {
        !self.access.is_empty() || !self.default.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Read the access and (for directories) default ACLs of `path`. Returns
/// `Err(AclError::Unsupported)` when the filesystem does not implement POSIX ACLs.
pub fn read(path: &Path) -> Result<AclView, AclError> {
    let c_path = path_to_cstr(path)?;
    let access = read_acl_type(c_path.as_ptr(), ACL_TYPE_ACCESS)?;
    let default = if path.is_dir() {
        read_acl_type(c_path.as_ptr(), ACL_TYPE_DEFAULT).unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(AclView { access, default })
}

fn path_to_cstr(path: &Path) -> Result<CString, AclError> {
    use std::os::unix::ffi::OsStrExt;
    CString::new(path.as_os_str().as_bytes()).map_err(|_| AclError::Other("path contains NUL".into()))
}

unsafe fn free_acl(acl: AclT) {
    if !acl.0.is_null() {
        acl_free(acl.0);
    }
}

fn read_acl_type(path_ptr: *const libc::c_char, type_: c_int) -> Result<Vec<Entry>, AclError> {
    unsafe {
        let acl = acl_get_file(path_ptr, type_);
        if acl.0.is_null() {
            return Err(last_acl_error());
        }
        let entries = collect_entries(acl);
        free_acl(acl);
        Ok(entries)
    }
}

unsafe fn collect_entries(acl: AclT) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut entry: AclEntryT = AclEntryT(std::ptr::null_mut());
    let mut first = true;
    loop {
        let id = if first { ACL_FIRST_ENTRY } else { ACL_NEXT_ENTRY };
        first = false;
        let rc = acl_get_entry(acl, id, &mut entry);
        if rc != 1 || entry.0.is_null() {
            break;
        }
        if let Some(e) = entry_to_rust(entry) {
            out.push(e);
        }
    }
    out
}

unsafe fn entry_to_rust(entry: AclEntryT) -> Option<Entry> {
    let mut tag: c_int = 0;
    if acl_get_tag_type(entry, &mut tag) != 0 {
        return None;
    }
    let qualifier = match tag {
        ACL_USER | ACL_GROUP => {
            let q = acl_get_qualifier(entry);
            if q.is_null() {
                return None;
            }
            let id = *(q as *const u32);
            acl_free(q);
            Some(id)
        }
        _ => None,
    };
    let tag = Tag::from_raw(tag, qualifier)?;
    let mut permset: AclPermsetT = AclPermsetT(std::ptr::null_mut());
    if acl_get_permset(entry, &mut permset) != 0 {
        return None;
    }
    let mut perms = Vec::new();
    if acl_get_perm(permset, ACL_READ) == 1 {
        perms.push(Perm::Read);
    }
    if acl_get_perm(permset, ACL_WRITE) == 1 {
        perms.push(Perm::Write);
    }
    if acl_get_perm(permset, ACL_EXECUTE) == 1 {
        perms.push(Perm::Execute);
    }
    Some(Entry { tag, perms })
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Apply an access ACL to `path`. The mask is recomputed automatically so that effective rights
/// reflect the union of named-user, named-group and owning-group permissions.
pub fn set_access(path: &Path, entries: &[Entry]) -> Result<(), AclError> {
    let c_path = path_to_cstr(path)?;
    let acl = entries_to_acl(entries)?;
    unsafe {
        // Recompute the mask so effective rights are consistent.
        let mut acl_mut = acl;
        if acl_calc_mask(&mut acl_mut) != 0 {
            free_acl(acl_mut);
            return Err(AclError::Other("acl_calc_mask failed".into()));
        }
        if acl_valid(acl_mut) != 0 {
            free_acl(acl_mut);
            return Err(AclError::Other("resulting ACL is invalid".into()));
        }
        let rc = acl_set_file(c_path.as_ptr(), ACL_TYPE_ACCESS, acl_mut);
        free_acl(acl_mut);
        if rc != 0 {
            return Err(last_acl_error());
        }
    }
    Ok(())
}

/// Apply a default ACL to a directory. Only meaningful on directories; calling this on a regular
/// file returns `AclError::Other`.
pub fn set_default(path: &Path, entries: &[Entry]) -> Result<(), AclError> {
    if !path.is_dir() {
        return Err(AclError::Other("default ACLs require a directory".into()));
    }
    let c_path = path_to_cstr(path)?;
    let acl = entries_to_acl(entries)?;
    unsafe {
        let mut acl_mut = acl;
        if acl_calc_mask(&mut acl_mut) != 0 {
            free_acl(acl_mut);
            return Err(AclError::Other("acl_calc_mask failed".into()));
        }
        if acl_valid(acl_mut) != 0 {
            free_acl(acl_mut);
            return Err(AclError::Other("resulting default ACL is invalid".into()));
        }
        let rc = acl_set_file(c_path.as_ptr(), ACL_TYPE_DEFAULT, acl_mut);
        free_acl(acl_mut);
        if rc != 0 {
            return Err(last_acl_error());
        }
    }
    Ok(())
}

fn entries_to_acl(entries: &[Entry]) -> Result<AclT, AclError> {
    unsafe {
        let acl = acl_init(entries.len() as c_int);
        if acl.0.is_null() {
            return Err(AclError::Other("acl_init failed".into()));
        }
        for e in entries {
            let mut entry: AclEntryT = AclEntryT(std::ptr::null_mut());
            if acl_create_entry(&mut { acl }, &mut entry) != 0 {
                free_acl(acl);
                return Err(AclError::Other("acl_create_entry failed".into()));
            }
            let (tag_raw, qualifier) = e.tag.to_raw();
            if acl_set_tag_type(entry, tag_raw) != 0 {
                free_acl(acl);
                return Err(AclError::Other("acl_set_tag_type failed".into()));
            }
            if let Some(id) = qualifier {
                let id_ptr = &id as *const u32 as *const c_void;
                if acl_set_qualifier(entry, id_ptr) != 0 {
                    free_acl(acl);
                    return Err(AclError::Other("acl_set_qualifier failed".into()));
                }
            }
            let mut permset: AclPermsetT = AclPermsetT(std::ptr::null_mut());
            if acl_get_permset(entry, &mut permset) != 0 {
                free_acl(acl);
                return Err(AclError::Other("acl_get_permset failed".into()));
            }
            acl_clear_perms(permset);
            for p in &e.perms {
                let bit = match p {
                    Perm::Read => ACL_READ,
                    Perm::Write => ACL_WRITE,
                    Perm::Execute => ACL_EXECUTE,
                };
                acl_add_perm(permset, bit);
            }
        }
        Ok(acl)
    }
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

/// Render the access ACL as the text `getfacl` would produce, for debugging and tests. Returns
/// `None` when the ACL cannot be rendered (should not happen for valid ACLs).
pub fn to_text(view: &AclView) -> Option<String> {
    // Rebuild an acl_t from our entries just to call acl_to_text. For diagnostics only.
    let acl = entries_to_acl(&view.access).ok()?;
    unsafe {
        let mut len: libc::ssize_t = 0;
        let txt = acl_to_text(acl, &mut len);
        let s = if txt.is_null() {
            None
        } else {
            let cs = CStr::from_ptr(txt);
            let owned = cs.to_string_lossy().into_owned();
            acl_free(txt as *mut c_void);
            Some(owned)
        };
        free_acl(acl);
        s
    }
}