//! BL1764: what a place can do. Every provider adapter (local disk, SMB share, SFTP host, removable drive) states a typed
//! `CapabilitySet`; the Delete dialog, the move planner and the menus ask it instead of assuming every place is a local
//! disk. A move to a place without an atomic move is copy, verify, delete, with the plan shown first; Delete on a place
//! without a Trash says "Permanently delete"; an action the place cannot do is disabled with the reason.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::cell::RefCell;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapabilitySet {
    pub read: bool,
    pub write: bool,
    pub rename: bool,
    pub atomic_move: bool,
    pub trash: bool,
    pub versions: bool,
    pub acl: bool,
    pub checksum: bool,
    pub offline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Local,
    Smb,
    Sftp,
    Removable,
    /// BL1933: a cloud account (WebDAV) with an offline cache.
    Cloud,
}

impl ProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Local => "this computer",
            ProviderKind::Smb => "this network share",
            ProviderKind::Sftp => "this SFTP location",
            ProviderKind::Removable => "this removable drive",
            ProviderKind::Cloud => "this cloud account",
        }
    }

    pub fn capabilities(self) -> CapabilitySet {
        match self {
            ProviderKind::Local => CapabilitySet { read: true, write: true, rename: true, atomic_move: true, trash: true, versions: false, acl: true, checksum: true, offline: false },
            // a share or an SFTP host: no Trash folder, no POSIX permissions to edit, and a move between places is not atomic
            ProviderKind::Smb => CapabilitySet { read: true, write: true, rename: true, atomic_move: false, trash: false, versions: false, acl: false, checksum: false, offline: false },
            ProviderKind::Sftp => CapabilitySet { read: true, write: true, rename: true, atomic_move: false, trash: false, versions: false, acl: false, checksum: false, offline: false },
            ProviderKind::Removable => CapabilitySet { read: true, write: true, rename: true, atomic_move: true, trash: true, versions: false, acl: false, checksum: true, offline: false },
            // a WebDAV account: no Trash, no atomic move, files can be kept offline (versions: the server keeps its own)
            ProviderKind::Cloud => CapabilitySet { read: true, write: true, rename: true, atomic_move: false, trash: false, versions: false, acl: false, checksum: false, offline: true },
        }
    }
}

/// The adapter every place is reached through.
pub trait Provider {
    fn kind(&self) -> ProviderKind;
    fn capabilities(&self) -> CapabilitySet {
        self.kind().capabilities()
    }
}

pub struct LocalProvider;
pub struct SmbProvider;
pub struct SftpProvider;
pub struct RemovableProvider;
pub struct CloudKind;
impl Provider for CloudKind {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Cloud
    }
}

impl Provider for LocalProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Local
    }
}
impl Provider for SmbProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Smb
    }
}
impl Provider for SftpProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Sftp
    }
}
impl Provider for RemovableProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Removable
    }
}

pub fn provider_of(kind: ProviderKind) -> Box<dyn Provider> {
    match kind {
        ProviderKind::Local => Box::new(LocalProvider),
        ProviderKind::Smb => Box::new(SmbProvider),
        ProviderKind::Sftp => Box::new(SftpProvider),
        ProviderKind::Removable => Box::new(RemovableProvider),
        ProviderKind::Cloud => Box::new(CloudKind),
    }
}

/// BL1915: the provider's name for diagnostics: "SMB", "SFTP", "FTP", "WebDAV", "Removable" or "Local".
pub fn provider_name(path: &Path) -> &'static str {
    let s = path.to_string_lossy().to_ascii_lowercase();
    for (prefix, name) in [("smb://", "SMB"), ("sftp://", "SFTP"), ("ssh://", "SFTP"), ("ftp://", "FTP"), ("dav://", "WebDAV"), ("davs://", "WebDAV"), ("https://", "WebDAV"), ("http://", "WebDAV")] {
        if s.starts_with(prefix) {
            return name;
        }
    }
    if s.contains("/gvfs/ftp:") {
        return "FTP";
    }
    match detect(path) {
        ProviderKind::Local => "Local",
        ProviderKind::Smb => "SMB",
        ProviderKind::Sftp => "SFTP",
        ProviderKind::Removable => "Removable",
        ProviderKind::Cloud => "WebDAV",
    }
}

// Which adapter serves `path`: GVFS mount names, the filesystem type, and the usual removable mount points.
#[cfg(test)]
thread_local! {
    static KIND_OVERRIDE: RefCell<Option<Box<dyn Fn(&Path) -> Option<ProviderKind>>>> = const { RefCell::new(None) };
}

/// Tests: stand a provider kind in for a folder (a removable stick, say) that a temp directory cannot be.
#[cfg(test)]
pub fn set_kind_override(f: Option<Box<dyn Fn(&Path) -> Option<ProviderKind>>>) {
    KIND_OVERRIDE.with(|o| *o.borrow_mut() = f);
}

pub fn detect(path: &Path) -> ProviderKind {
    #[cfg(test)]
    if let Some(k) = KIND_OVERRIDE.with(|o| o.borrow().as_ref().and_then(|f| f(path))) {
        return k;
    }
    if crate::cloud::covers(path) {
        return ProviderKind::Cloud;
    }
    let s = path.to_string_lossy();
    if s.contains("/gvfs/sftp:") || s.contains("/gvfs/ssh:") || s.contains("/gvfs/ftp:") {
        return ProviderKind::Sftp;
    }
    if s.contains("/gvfs/smb-share:") {
        return ProviderKind::Smb;
    }
    if let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut st) } == 0 {
            match st.f_type as u32 {
                0xFF534D42 | 0xFE534D42 => return ProviderKind::Smb,
                0x4d44 | 0x2011BAB0 | 0x5346544e => return ProviderKind::Removable,
                _ => {}
            }
        }
    }
    if s.starts_with("/media/") || s.starts_with("/run/media/") || s.starts_with("/mnt/") {
        return ProviderKind::Removable;
    }
    ProviderKind::Local
}

type Override = Box<dyn Fn(&Path) -> Option<CapabilitySet>>;

thread_local! {
    /// Tests stand in a fake provider for a folder.
    static OVERRIDE: RefCell<Option<Override>> = const { RefCell::new(None) };
}

pub fn set_override(f: Option<Override>) {
    OVERRIDE.with(|o| *o.borrow_mut() = f);
}

/// The capabilities of the place `path` is on.
pub fn capabilities_for(path: &Path) -> CapabilitySet {
    if let Some(c) = OVERRIDE.with(|o| o.borrow().as_ref().and_then(|f| f(path))) {
        return c;
    }
    let mut caps = provider_of(detect(path)).capabilities();
    // BL2135: a volume that cannot keep a Trash (FAT, exFAT, NTFS, optical, or read-only) has none, whatever kind of place it is
    if caps.trash && crate::volume_trash::unsupported_reason_live(path).is_some() {
        caps.trash = false;
    }
    caps
}

/// Why Move to Trash is not offered, in words.
pub fn no_trash_reason(path: &Path) -> String {
    if let Some(reason) = crate::volume_trash::unsupported_reason_live(path) {
        return reason;
    }
    let who = match detect(path) {
        ProviderKind::Local => "This location",
        k => k.label(),
    };
    format!("{} has no Trash, so deleted items cannot be recovered.", capitalise(who))
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The reason an action cannot run in this place, or None when it can.
pub fn disabled_reason(action: crate::view::ContextAction, caps: &CapabilitySet, path: &Path) -> Option<String> {
    use crate::view::ContextAction as A;
    let place = match detect(path) {
        ProviderKind::Local => "this location",
        k => k.label(),
    };
    match action {
        A::Rename if !caps.rename => Some(format!("Renaming is not supported on {place}.")),
        A::MakeAvailableOffline | A::FreeUpSpace if !caps.offline => Some(format!("Keeping files offline is not supported on {place}.")),
        A::MoveToTrash | A::DeletePermanently if !caps.write => Some(format!("{place} is read-only.")),
        A::Cut | A::Compress | A::Extract if !caps.write => Some(format!("{place} is read-only.")),
        _ => None,
    }
}

/// The steps a move will take, shown before it starts. A place that cannot move atomically gets copy, verify, delete.
pub fn move_plan(count: usize, target_name: &str, target: &CapabilitySet) -> Vec<String> {
    let items = if count == 1 { "1 item".to_string() } else { format!("{count} items") };
    if target.atomic_move {
        vec![format!("Move {items} to {target_name}")]
    } else {
        vec![format!("Copy {items} to {target_name}"), "Verify the copies".to_string(), "Delete the originals only after every copy is verified".to_string()]
    }
}
