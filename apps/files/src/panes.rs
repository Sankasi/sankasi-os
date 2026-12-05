//! BL1666: split view target awareness. Each pane says whether its location is read-only, how much room is left and what
//! filesystem it is; the footer says what is selected and offers Copy > and Move > from the active pane to the other.
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneInfo {
    pub path: PathBuf,
    /// The mount is read-only, or the person cannot write there.
    pub read_only: bool,
    /// Why it is read-only, in words.
    pub read_only_reason: Option<String>,
    pub free: Option<u64>,
    pub fs_type: String,
}

fn statfs(path: &Path) -> Option<libc::statfs> {
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statfs(c.as_ptr(), &mut st) } == 0).then_some(st)
}

pub fn fs_name(magic: i64) -> String {
    match magic as u32 as i64 {
        0xEF53 => "ext4".into(),
        0x9123683E => "btrfs".into(),
        0x58465342 => "xfs".into(),
        0x01021994 => "tmpfs".into(),
        0x6969 => "nfs".into(),
        0x4d44 => "vfat".into(),
        0x5346544e => "ntfs".into(),
        0x2011BAB0 => "exfat".into(),
        0xF2F52010 => "f2fs".into(),
        0x65735546 => "fuse".into(),
        0xFF534D42 => "cifs".into(),
        0x2FC12FC1 => "zfs".into(),
        0x73717368 => "squashfs".into(),
        0x9660 => "iso9660".into(),
        m => format!("fs 0x{m:x}"),
    }
}

impl PaneInfo {
    pub fn probe(path: &Path) -> PaneInfo {
        let st = statfs(path);
        let mount_ro = {
            let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
            std::ffi::CString::new(path.as_os_str().as_bytes()).map(|c| unsafe { libc::statvfs(c.as_ptr(), &mut v) == 0 && (v.f_flag as u64) & (libc::ST_RDONLY as u64) != 0 }).unwrap_or(false)
        };
        let writable = std::ffi::CString::new(path.as_os_str().as_bytes()).map(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0).unwrap_or(false);
        let free = st.as_ref().map(|s| s.f_bavail as u64 * s.f_bsize as u64);
        Self::from_parts(path, mount_ro, writable, free, st.map(|s| fs_name(s.f_type as i64)).unwrap_or_else(|| "unknown".into()))
    }

    pub fn from_parts(path: &Path, mount_read_only: bool, writable: bool, free: Option<u64>, fs_type: String) -> PaneInfo {
        let (read_only, read_only_reason) = if mount_read_only {
            (true, Some("this drive is mounted read-only".to_string()))
        } else if !writable {
            (true, Some("you do not have permission to write here".to_string()))
        } else {
            (false, None)
        };
        PaneInfo { path: path.to_path_buf(), read_only, read_only_reason, free, fs_type }
    }

    /// The header text: "Read-only | 12.3 GB free | ext4".
    pub fn badges(&self) -> String {
        let mut v = Vec::new();
        if self.read_only {
            v.push("\u{1F512} Read-only".to_string());
        }
        if let Some(f) = self.free {
            v.push(format!("{} free", crate::view::format_size(f)));
        }
        v.push(self.fs_type.clone());
        v.join(" | ")
    }
}

/// What is selected in the active pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionSummary {
    pub count: usize,
    pub bytes: u64,
    /// Files only: a checksum can be calculated for them.
    pub checksum_available: bool,
}

impl SelectionSummary {
    pub fn of(entries: &[(PathBuf, bool, u64)]) -> Self {
        Self { count: entries.len(), bytes: entries.iter().map(|e| e.2).sum(), checksum_available: !entries.is_empty() && entries.iter().all(|e| !e.1) }
    }
    /// "Selected: 3 items | 2.4 MB | SHA-256 available"
    pub fn text(&self) -> String {
        if self.count == 0 {
            return "Nothing selected".to_string();
        }
        let mut s = format!("Selected: {} item{} | {}", self.count, if self.count == 1 { "" } else { "s" }, crate::view::format_size(self.bytes));
        if self.checksum_available {
            s.push_str(" | SHA-256 available");
        }
        s
    }
}

/// Can the selection go to `target`? Err carries the reason shown next to the disabled button.
pub fn action_state(sel: &SelectionSummary, target: &PaneInfo) -> Result<(), String> {
    if sel.count == 0 {
        return Err("Select something in the active pane first".to_string());
    }
    if target.read_only {
        return Err(format!("The other pane is read-only ({})", target.read_only_reason.as_deref().unwrap_or("it cannot be written")));
    }
    if let Some(f) = target.free {
        if sel.bytes > f {
            return Err(format!("The other pane has only {} free", crate::view::format_size(f)));
        }
    }
    Ok(())
}
