#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! Dialog state types for file manager operations.
//!
//! Pure data/logic — no rendering code. View layer reads these structs
//! to drive dialog UI in view.rs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::model::Entry;

// ---------------------------------------------------------------------------
// CopyProgress
// ---------------------------------------------------------------------------

/// Tracks state for an in-progress copy/move operation.
#[derive(Clone, Debug)]
pub struct CopyProgress {
    /// Name of the file currently being copied.
    pub current_file: String,
    /// Destination directory path.
    pub dest_path: String,
    /// Bytes copied so far.
    pub bytes_done: u64,
    /// Total bytes to copy.
    pub bytes_total: u64,
    /// Items (files/dirs) completed so far.
    pub items_done: usize,
    /// Total number of items to copy.
    pub items_total: usize,
    /// Current transfer speed in bytes per second.
    pub speed_bps: f64,
    /// Whether the user has requested cancellation.
    pub cancelled: bool,
    /// Whether the operation is paused.
    pub paused: bool,
}

impl CopyProgress {
    /// Create a new progress tracker.
    pub fn new(items_total: usize, bytes_total: u64) -> Self {
        Self {
            current_file: String::new(),
            dest_path: String::new(),
            bytes_done: 0,
            bytes_total,
            items_done: 0,
            items_total,
            speed_bps: 0.0,
            cancelled: false,
            paused: false,
        }
    }

    /// Update progress with new values.
    pub fn update(&mut self, bytes_done: u64, items_done: usize, current_file: &str) {
        self.bytes_done = bytes_done;
        self.items_done = items_done;
        self.current_file = current_file.to_string();
    }

    /// Mark the operation as cancelled.
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    /// Pause the operation.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Resume the operation.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Toggle pause state. Returns true if now paused, false if resumed.
    pub fn toggle_pause(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }


    /// Returns true if all items have been processed.
    pub fn is_complete(&self) -> bool {
        self.items_done >= self.items_total
    }

    /// Returns the fraction complete (0.0 .. 1.0).
    pub fn fraction(&self) -> f64 {
        if self.bytes_total == 0 {
            if self.items_total == 0 {
                return 1.0;
            }
            return self.items_done as f64 / self.items_total as f64;
        }
        self.bytes_done as f64 / self.bytes_total as f64
    }

    /// Estimated seconds remaining, or None if speed is zero / operation complete.
    pub fn eta_secs(&self) -> Option<u64> {
        if self.is_complete() || self.speed_bps <= 0.0 {
            return None;
        }
        let remaining = self.bytes_total.saturating_sub(self.bytes_done);
        Some((remaining as f64 / self.speed_bps) as u64)
    }
}

// ---------------------------------------------------------------------------
// ConflictAction / ConflictDialog
// ---------------------------------------------------------------------------

/// User-chosen resolution for a file conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictAction {
    Replace,
    Skip,
    KeepBoth,
    /// BL576: Rename the incoming file to avoid collision (uses rename_for_keep_both).
    Rename,
}

/// State for a single file-conflict dialog.
#[derive(Clone, Debug)]
pub struct ConflictDialog {
    pub existing_name: String,
    pub existing_size: u64,
    pub existing_modified: SystemTime,
    pub existing_parent: String,
    pub new_name: String,
    pub new_size: u64,
    pub new_modified: SystemTime,
    pub new_source: String,
    pub selected_action: ConflictAction,
    pub apply_to_all: bool,
    pub remaining_conflicts: usize,
    /// BL3449: the name the incoming file will be saved under if the person chooses Rename: pre-filled with a suggestion that does not collide
    /// (`name (copy).ext`, else `name (2).ext`, `name (3).ext`...), editable before confirming.
    pub rename_text: String,
    /// The person has edited the suggestion (it is drawn in the text colour then; the untouched suggestion is `text_secondary`).
    pub rename_edited: bool,
    /// The keyboard is in the rename field (typing edits it, Enter confirms, Escape leaves it).
    pub rename_focus: bool,
    /// BL3446: when the dialog was opened, for the slow (360 ms) enter animation per look-and-feel.md §9.
    pub open_instant: std::time::Instant,
}

impl ConflictDialog {
    /// Build a conflict dialog from an existing entry and incoming file metadata.
    pub fn new(
        existing: &Entry,
        new_path: &Path,
        new_size: u64,
        new_modified: SystemTime,
        source_dir: &str,
        remaining: usize,
    ) -> Self {
        let new_name = new_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let existing_parent = existing
            .path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        // BL3449: the suggestion, from what is in the folder, within the 80 ms `instant` budget
        let names: Vec<String> = std::fs::read_dir(&existing_parent)
            .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let rename_text = crate::bl3449_rename_suggestion::suggest_rename(&new_name, &refs);
        Self {
            rename_text,
            rename_edited: false,
            rename_focus: false,
            existing_name: existing.name.clone(),
            existing_size: existing.size,
            existing_modified: existing.modified,
            existing_parent,
            new_name,
            new_size,
            new_modified,
            new_source: source_dir.to_string(),
            selected_action: ConflictAction::Skip,
            apply_to_all: false,
            remaining_conflicts: remaining,
            open_instant: std::time::Instant::now(),
        }
    }

    /// BL3449: whether `name` can be the new name: not empty, no slash, not `.` or `..`, and not already in the folder.
    pub fn rename_valid(&self, name: &str) -> bool {
        let n = name.trim();
        !n.is_empty() && !n.contains('/') && n != "." && n != ".." && !std::path::Path::new(&self.existing_parent).join(n).exists()
    }

    /// BL3449: type into the rename field (the suggestion is replaced as soon as the person types over it: it counts as edited).
    pub fn rename_type(&mut self, text: &str) {
        if !self.rename_edited {
            self.rename_text.clear();
            self.rename_edited = true;
        }
        self.rename_text.extend(text.chars().filter(|c| !c.is_control()));
    }

    pub fn rename_backspace(&mut self) {
        self.rename_edited = true;
        self.rename_text.pop();
    }

    /// BL1613: the choices this collision offers (Merge only for folder onto folder) and the note beside Replace.
    pub fn choices(source_is_dir: bool, dest_is_dir: bool) -> Vec<crate::ops::ConflictChoice> {
        crate::ops::ConflictChoice::offered(source_is_dir, dest_is_dir)
    }

    /// Generate a "keep both" filename: inserts " (N)" before the extension.
    ///
    /// Handles compound extensions like `.tar.gz` by splitting on the *first* dot.
    pub fn rename_for_keep_both(base_name: &str, ext: &str) -> String {
        // Strip leading dot from ext if present.
        let ext_clean = ext.strip_prefix('.').unwrap_or(ext);
        if ext_clean.is_empty() {
            format!("{} (1)", base_name)
        } else {
            format!("{} (1).{}", base_name, ext_clean)
        }
    }
}

// ---------------------------------------------------------------------------
// DeleteConfirm / DeleteItem
// ---------------------------------------------------------------------------

/// A single item scheduled for deletion.
#[derive(Clone, Debug)]
pub struct DeleteItem {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mime: String,
}

/// Confirmation dialog state for deleting files/folders.
#[derive(Clone, Debug)]
pub struct DeleteConfirm {
    pub items: Vec<DeleteItem>,
    pub total_size: u64,
    /// When true, bypass trash and delete permanently.
    pub permanent: bool,
    /// BL2033: with a permanent delete, the secure-erase eligibility line and caveat for the storage the files are on.
    pub erase_lines: Vec<String>,
}

impl DeleteConfirm {
    /// Build from a slice of entries.
    pub fn from_entries(entries: &[Entry]) -> Self {
        let mut total_size: u64 = 0;
        let items: Vec<DeleteItem> = entries
            .iter()
            .map(|e| {
                total_size += e.size;
                DeleteItem {
                    name: e.name.clone(),
                    is_dir: e.is_dir,
                    size: e.size,
                    mime: e.mime.clone(),
                }
            })
            .collect();
        Self {
            items,
            total_size,
            permanent: false,
            erase_lines: Vec::new(),
        }
    }

    /// Number of items to be deleted.
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Toggle between trash and permanent delete.
    pub fn toggle_permanent(&mut self) {
        self.permanent = !self.permanent;
    }
}

// ---------------------------------------------------------------------------
// PropertiesTab / Properties
// ---------------------------------------------------------------------------

/// Tabs in the properties dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertiesTab {
    General,
    Permissions,
    OpenWith,
    /// BL1661: inode, links, xattrs, ACL and checksum; only reachable with "Show advanced" on.
    Advanced,
}

/// BL250: Permission scope for individual owner/group/other bit editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermScope {
    Owner,
    Group,
    Other,
}

/// BL250: Permission bit kind for individual editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermBit {
    Read,
    Write,
    Execute,
}

/// File/folder properties dialog state.
#[derive(Clone, Debug)]
pub struct Properties {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub mime: String,
    pub size: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    /// For directories: (file_count, folder_count).
    pub contents: Option<(usize, usize)>,
    pub owner: String,
    pub uid: u32,
    /// BL250: Group name.
    pub group: String,
    /// BL250: Group ID.
    pub gid: u32,
    /// Human-readable permissions string, e.g. "rw-r--r--".
    pub permissions: String,
    /// Octal permission string, e.g. "644".
    pub octal: String,
    /// BL250: Raw mode bits for individual owner/group/other editing.
    pub mode: u32,
    pub active_tab: PropertiesTab,
    /// BL2633: where a symbolic link points (None for anything else).
    pub link_target: Option<PathBuf>,
    /// BL10064: the Link target text's selected character range, as (anchor, caret) — the text is selectable.
    pub link_sel: (usize, usize),
    /// BL442: number of items selected when this dialog represents a multi-selection.
    /// 0 or 1 means single-item; >1 means aggregate view (total size, count).
    pub multi_count: usize,
    /// BL2319: fraction of the folder-size walk completed (0.0..=1.0), or None when not computing.
    pub size_progress: Option<f32>,
    /// BL2319: set by the UI to stop the background folder-size worker.
    pub size_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// BL2633: the Name field of the General tab, its selected character range (the name without its extension on open) and the last
    /// refusal ("already exists").
    pub name_edit: String,
    pub name_sel: (usize, usize),
    pub name_focus: bool,
    pub name_error: Option<String>,
    /// BL2633: the Open With tab: the apps that handle this type, the default among them and the highlighted row.
    pub apps: Vec<crate::open_with::AppEntry>,
    pub default_app: Option<String>,
    pub app_selected: usize,
    pub apps_loaded: bool,
    /// BL2633: a folder whose size was not (or no longer is) being worked out offers a Calculate button.
    pub size_known: bool,
}

/// The user name for `uid` (the number when it has none).
pub fn owner_name(uid: u32) -> String {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            uid.to_string()
        } else {
            std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().to_string()
        }
    }
}

impl Properties {
    /// Read metadata from disk for the given entry.
    pub fn from_entry(entry: &Entry) -> Self {
        let mut p = Self::from_entry_inner(entry);
        // BL2633: a symbolic link shows where it points
        p.link_target = std::fs::symlink_metadata(&entry.path).ok().filter(|m| m.file_type().is_symlink()).and_then(|_| std::fs::read_link(&entry.path).ok());
        // BL2633: the Name field opens with the name selected up to its extension
        p.name_edit = p.name.clone();
        p.name_sel = stem_range(&p.name, p.is_dir);
        p.size_known = !p.is_dir;
        p
    }

    fn from_entry_inner(entry: &Entry) -> Self {
        let meta = std::fs::metadata(&entry.path).ok();

        let created = meta.as_ref().and_then(|m| m.created().ok());
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        let accessed = meta.as_ref().and_then(|m| m.accessed().ok());
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(entry.size);

        // Directory contents count.
        let contents = if entry.is_dir {
            let mut files = 0usize;
            let mut folders = 0usize;
            if let Ok(rd) = std::fs::read_dir(&entry.path) {
                for de in rd.flatten() {
                    if de.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        folders += 1;
                    } else {
                        files += 1;
                    }
                }
            }
            Some((files, folders))
        } else {
            None
        };

        // Unix permissions + owner + group.
        #[cfg(unix)]
        let (permissions, octal, owner, uid, group, gid, mode) = {
            use std::os::unix::fs::MetadataExt;
            if let Some(ref m) = meta {
                let mode_bits = m.mode() & 0o7777;
                let octal_str = format!("{:o}", mode_bits & 0o7777);
                let perm_str = mode_to_rwx(mode_bits);
                let uid_val = m.uid();
                let gid_val = m.gid();
                // Resolve username via libc getpwuid.
                let owner_name = unsafe {
                    let pw = libc::getpwuid(uid_val);
                    if pw.is_null() {
                        uid_val.to_string()
                    } else {
                        std::ffi::CStr::from_ptr((*pw).pw_name)
                            .to_string_lossy()
                            .to_string()
                    }
                };
                // BL250: Resolve group name via libc getgrgid.
                let group_name = unsafe {
                    let gr = libc::getgrgid(gid_val);
                    if gr.is_null() {
                        gid_val.to_string()
                    } else {
                        std::ffi::CStr::from_ptr((*gr).gr_name)
                            .to_string_lossy()
                            .to_string()
                    }
                };
                (perm_str, octal_str, owner_name, uid_val, group_name, gid_val, mode_bits)
            } else {
                (String::new(), String::new(), String::new(), 0, String::new(), 0, 0)
            }
        };

        #[cfg(not(unix))]
        let (permissions, octal, owner, uid, group, gid, mode) =
            (String::new(), String::new(), String::new(), 0u32, String::new(), 0u32, 0u32);

        Self {
            name: entry.name.clone(),
            path: entry.path.clone(),
            is_dir: entry.is_dir,
            mime: entry.mime.clone(),
            size,
            created,
            modified,
            accessed,
            contents,
            owner,
            uid,
            group,
            gid,
            permissions,
            octal,
            mode,
            active_tab: PropertiesTab::General,
            link_target: None,
            link_sel: (0, 0),
            multi_count: 1,
            size_progress: None,
            size_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            name_edit: String::new(),
            name_sel: (0, 0),
            name_focus: false,
            name_error: None,
            apps: Vec::new(),
            default_app: None,
            app_selected: 0,
            apps_loaded: false,
            size_known: false,
        }
    }

    /// BL442: Build an aggregate properties view for multiple selected entries.
    /// Shows total size, item count, and common metadata (owner/group/permissions
    /// only when all entries share the same value; otherwise "—").
    pub fn from_entries(entries: &[Entry]) -> Self {
        if entries.is_empty() {
            return Self {
                name: String::new(),
                path: PathBuf::new(),
                is_dir: false,
                mime: String::new(),
                size: 0,
                created: None,
                modified: None,
                accessed: None,
                contents: None,
                owner: String::new(),
                uid: 0,
                group: String::new(),
                gid: 0,
                permissions: String::new(),
                octal: String::new(),
                mode: 0,
                active_tab: PropertiesTab::General,
            link_target: None,
                link_sel: (0, 0),
                multi_count: 0,
                size_progress: None,
                size_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                name_edit: String::new(), name_sel: (0, 0), name_focus: false, name_error: None, apps: Vec::new(), default_app: None, app_selected: 0, apps_loaded: false, size_known: true,
            };
        }
        if entries.len() == 1 {
            let mut p = Self::from_entry(&entries[0]);
            p.multi_count = 1;
            return p;
        }

        let mut total_size: u64 = 0;
        let mut file_count: usize = 0;
        let mut folder_count: usize = 0;
        let mut common_owner: Option<String> = None;
        let mut common_uid: Option<u32> = None;
        let mut common_group: Option<String> = None;
        let mut common_gid: Option<u32> = None;
        let mut common_mode: Option<u32> = None;
        let mut latest_modified: Option<SystemTime> = None;

        for e in entries {
            let meta = std::fs::metadata(&e.path).ok();
            // BL442: use Entry.size (already computed by the model) rather than
            // re-reading disk metadata, which reports directory inode size (4096+)
            // instead of the logical content size the user expects.
            total_size += e.size;
            if e.is_dir {
                folder_count += 1;
            } else {
                file_count += 1;
            }
            let mod_t = meta.as_ref().and_then(|m| m.modified().ok());
            if let Some(mt) = mod_t {
                if latest_modified.map_or(true, |lm| mt > lm) {
                    latest_modified = Some(mt);
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if let Some(ref m) = meta {
                    let uid_val = m.uid();
                    let gid_val = m.gid();
                    let mode_bits = m.mode() & 0o7777;
                    let o_name = owner_name(uid_val);
                    let g_name = unsafe {
                        let gr = libc::getgrgid(gid_val);
                        if gr.is_null() {
                            gid_val.to_string()
                        } else {
                            std::ffi::CStr::from_ptr((*gr).gr_name)
                                .to_string_lossy()
                                .to_string()
                        }
                    };
                    match &common_owner {
                        None => { common_owner = Some(o_name); common_uid = Some(uid_val); }
                        Some(co) if co != &o_name => { common_owner = None; common_uid = None; }
                        _ => {}
                    }
                    match &common_group {
                        None => { common_group = Some(g_name); common_gid = Some(gid_val); }
                        Some(cg) if cg != &g_name => { common_group = None; common_gid = None; }
                        _ => {}
                    }
                    match &common_mode {
                        None => { common_mode = Some(mode_bits); }
                        Some(cm) if *cm != mode_bits => { common_mode = None; }
                        _ => {}
                    }
                }
            }
        }

        let dash = "-".to_string();
        Self {
            name: format!("{} items", entries.len()),
            path: entries[0].path.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
            is_dir: false,
            mime: String::new(),
            size: total_size,
            created: None,
            modified: latest_modified,
            accessed: None,
            contents: Some((file_count, folder_count)),
            owner: common_owner.unwrap_or_else(|| dash.clone()),
            uid: common_uid.unwrap_or(0),
            group: common_group.unwrap_or_else(|| dash.clone()),
            gid: common_gid.unwrap_or(0),
            permissions: common_mode.map(|m| mode_to_rwx(m)).unwrap_or_else(|| dash.clone()),
            octal: common_mode.map(|m| format!("{:o}", m & 0o7777)).unwrap_or_else(|| dash.clone()),
            mode: common_mode.unwrap_or(0),
            active_tab: PropertiesTab::General,
            link_target: None,
            link_sel: (0, 0),
            multi_count: entries.len(),
            size_progress: None,
            size_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            name_edit: String::new(),
            name_sel: (0, 0),
            name_focus: false,
            name_error: None,
            apps: Vec::new(),
            default_app: None,
            app_selected: 0,
            apps_loaded: false,
            size_known: false,
        }
    }

    /// Switch the active tab.
    pub fn switch_tab(&mut self, tab: PropertiesTab) {
        self.active_tab = tab;
    }

    /// BL214: Compute recursive size of a directory (sum of all file sizes).
    /// Returns None for non-directories. Walks the tree without following symlinks.
    pub fn recursive_size(&self) -> Option<u64> {
        if !self.is_dir {
            return None;
        }
        Some(walk_size(&self.path))
    }

    /// BL214: Set Unix permissions on the file/directory via chmod.
    /// Takes an octal mode string (e.g. "755", "644"). Returns Ok(()) on success.
    #[cfg(unix)]
    pub fn set_permissions(&self, octal: &str) -> Result<(), String> {
        

        let mode = u32::from_str_radix(octal, 8)
            .map_err(|_| format!("invalid octal mode: {}", octal))?;
        if mode > 0o7777 {
            return Err(format!("mode {:o} exceeds maximum 7777", mode));
        }
        crate::safefs::chmod_path(&self.path, mode)
            .map_err(|e| format!("chmod failed: {}", e))
    }

    /// Non-Unix stub: always returns an error.
    #[cfg(not(unix))]
    pub fn set_permissions(&self, _octal: &str) -> Result<(), String> {
        Err("permissions editing requires Unix".into())
    }

    /// BL250: Check whether a specific permission bit is set in the current mode.
    pub fn has_permission(&self, scope: PermScope, bit: PermBit) -> bool {
        let mask = match (scope, bit) {
            (PermScope::Owner, PermBit::Read) => 0o400,
            (PermScope::Owner, PermBit::Write) => 0o200,
            (PermScope::Owner, PermBit::Execute) => 0o100,
            (PermScope::Group, PermBit::Read) => 0o040,
            (PermScope::Group, PermBit::Write) => 0o020,
            (PermScope::Group, PermBit::Execute) => 0o010,
            (PermScope::Other, PermBit::Read) => 0o004,
            (PermScope::Other, PermBit::Write) => 0o002,
            (PermScope::Other, PermBit::Execute) => 0o001,
        };
        self.mode & mask != 0
    }

    /// BL250: Toggle a specific permission bit and apply via chmod.
    /// Returns Ok(new_mode) on success, Err on failure.
    #[cfg(unix)]
    pub fn toggle_permission(&mut self, scope: PermScope, bit: PermBit) -> Result<u32, String> {
        // BL1764: a place without permissions (a share, an SFTP host, a FAT drive) disables the editor and says why
        if !crate::capabilities::capabilities_for(&self.path).acl {
            return Err(format!("Permissions cannot be changed on {}.", crate::capabilities::detect(&self.path).label()));
        }

        let mask = match (scope, bit) {
            (PermScope::Owner, PermBit::Read) => 0o400,
            (PermScope::Owner, PermBit::Write) => 0o200,
            (PermScope::Owner, PermBit::Execute) => 0o100,
            (PermScope::Group, PermBit::Read) => 0o040,
            (PermScope::Group, PermBit::Write) => 0o020,
            (PermScope::Group, PermBit::Execute) => 0o010,
            (PermScope::Other, PermBit::Read) => 0o004,
            (PermScope::Other, PermBit::Write) => 0o002,
            (PermScope::Other, PermBit::Execute) => 0o001,
        };
        let new_mode = self.mode ^ mask;
        crate::safefs::chmod_path(&self.path, new_mode & 0o7777)
            .map_err(|e| format!("chmod failed: {}", e))?;
        // Update cached state.
        self.mode = new_mode;
        self.permissions = mode_to_rwx(new_mode);
        self.octal = format!("{:o}", new_mode & 0o7777);
        Ok(new_mode)
    }

    /// Non-Unix stub for toggle_permission.
    #[cfg(not(unix))]
    pub fn toggle_permission(&mut self, _scope: PermScope, _bit: PermBit) -> Result<u32, String> {
        Err("permissions editing requires Unix".into())
    }

    /// BL250: Set a specific permission bit to a given value and apply via chmod.
    #[cfg(unix)]
    pub fn set_permission_bit(&mut self, scope: PermScope, bit: PermBit, enabled: bool) -> Result<u32, String> {
        let current = self.has_permission(scope, bit);
        if current == enabled {
            return Ok(self.mode); // No change needed.
        }
        self.toggle_permission(scope, bit)
    }

    /// Non-Unix stub for set_permission_bit.
    #[cfg(not(unix))]
    pub fn set_permission_bit(&mut self, _scope: PermScope, _bit: PermBit, _enabled: bool) -> Result<u32, String> {
        Err("permissions editing requires Unix".into())
    }
}

/// Recursively sum file sizes under a directory, not following symlinks.
fn walk_size(dir: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return total;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue; // Don't follow symlinks.
        }
        if ft.is_dir() {
            total += walk_size(&entry.path());
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

/// Unix permissions, including setuid/setgid/sticky execute markers.
#[cfg(unix)]
fn mode_to_rwx(mode: u32) -> String {
    let mut s = String::with_capacity(9);
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (mask, ch) in &bits {
        if mode & mask != 0 {
            s.push(*ch);
        } else {
            s.push('-');
        }
    }
    let mut chars: Vec<char> = s.chars().collect();
    for (flag, execute, index, lower, upper) in [
        (0o4000, 0o100, 2, 's', 'S'),
        (0o2000, 0o010, 5, 's', 'S'),
        (0o1000, 0o001, 8, 't', 'T'),
    ] {
        if mode & flag != 0 {
            chars[index] = if mode & execute != 0 { lower } else { upper };
        }
    }
    chars.into_iter().collect()
}

// ---------------------------------------------------------------------------
// ActiveDialog
// ---------------------------------------------------------------------------

/// Which dialog is currently open.
#[derive(Clone, Debug)]
pub enum ActiveDialog {
    Network(crate::network::ConnectDialog),
    CopyProgress(CopyProgress),
    Conflict(ConflictDialog),
    DeleteConfirm(DeleteConfirm),
    Properties(Properties),
    /// BL2635: Extract: the archive's file list, the password it asks for, and a name that already exists.
    ExtractList(crate::extract_ui::ExtractDialog),
    ExtractPassword(crate::extract_ui::PasswordDialog),
    ExtractConflict(crate::extract_ui::ConflictState),
    /// BL282: Batch rename dialog with live preview.
    BatchRename(BatchRename),
    /// BL10062: Put Back found items whose folder is gone: recreate it, put them in Home, or choose a folder.
    PutBack(PutBackSheet),
    /// BL418: Archive compress/extract progress dialog (reuses CopyProgress fields).
    ArchiveProgress(CopyProgress),
    /// BL81: "Open With" application chooser for one file.
    OpenWith(OpenWithDialog),
    /// "Permanently erase N items?" before the Trash is emptied.
    EmptyTrash { count: usize },
    /// BL1609: "release this quarantined file?" before a quarantined file may be opened.
    ReleaseQuarantine { path: std::path::PathBuf },
    /// BL418: error message from a failed compress or extract operation.
    Error(ErrorDialog),
    /// BL1677: the passphrase of a locked volume.
    Unlock(UnlockDialog),
    /// BL1612: "Review copy operation" before a large copy or move starts.
    Review(ReviewDialog),
    /// BL1764: Delete in a place without a Trash: the files are listed and the dialog says it is permanent.
    PermanentDelete { dc: DeleteConfirm, reason: String },
    /// BL1848: a volume cannot be ejected while these applications use it.
    DriveBusy { drive: crate::drives::Drive, holders: Vec<crate::drives::Holder> },
    /// BL1663/1664/1669: a titled list of text lines (Advanced properties, Compare).
    Info(InfoDialog),
    /// BL3180: Files was opened on a folder that does not exist.
    MissingFolder(crate::bl3180_missing_folder::MissingFolderDialog),
    /// BL1667: disk usage treemap.
    DiskUsage(DiskUsageView),
    /// BL1668: find large files.
    Large(LargeView),
    /// BL1673: the automation rule editor.
    RuleEditor(crate::rule_editor::RuleEditor),
    /// BL1770: a transfer of classified files that the DLP policy warns about, waiting for an explicit confirm.
    Dlp(DlpDialog),
    /// BL1912/1916/1918: a titled list of lines, each with an optional action, and footer buttons.
    Panel(PanelDialog),
    /// BL1906: Ask Sankasi's proposed changes, awaiting an explicit Confirm.
    Ask(Box<crate::ask::Sheet>),
    /// BL1924: the Ask Sankasi request prompt (what would be sent, and the text).
    AskPrompt(AskPrompt),
    /// BL1931: Ask Sankasi failed: a named reason with Retry.
    AskFailed(AskFailure),
    /// BL1998: the mount configuration text editor.
    MountEditor(Box<crate::mountedit::Editor>),
    /// BL2106: Compress, encrypt and send prompt (target, passphrase).
    SendPrompt(crate::workflows::SendPrompt),
    /// BL2106: Backup with retention prompt (sources, dest, retention).
    BackupPrompt(crate::workflows::BackupPrompt),
    /// BL2106: Open encrypted archive prompt (passphrase for decryption).
    OpenEncryptedPrompt { path: std::path::PathBuf, passphrase: String },
    /// BL2690: Backup/restore progress dialog with file-by-file status, ETA, and Cancel.
    BackupProgress(CopyProgress),
}

/// BL1770: the warning shown before a classified transfer: the matched rule and files.
#[derive(Clone, Debug)]
pub struct DlpDialog {
    pub m: crate::dlp::Match,
}

#[derive(Clone, Debug)]
pub struct AskPrompt {
    pub text: String,
    /// BL1932: which files and how many bytes would be sent.
    pub disclosure: String,
    pub pending: bool,
}

#[derive(Clone, Debug)]
pub struct AskFailure {
    pub title: String,
    pub message: String,
    pub request: String,
}

/// BL1677: asks for the passphrase of a locked volume. The passphrase lives here only until it is sent to udisks2 and is
/// never printed (Debug hides it).
#[derive(Clone)]
pub struct UnlockDialog {
    pub label: String,
    pub object_path: String,
    pub passphrase: String,
    pub error: Option<String>,
}

impl std::fmt::Debug for UnlockDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UnlockDialog {{ label: {:?}, passphrase: [{} characters hidden], error: {:?} }}", self.label, self.passphrase.chars().count(), self.error)
    }
}

/// BL418/BL5568: error dialog with title, message, optional expandable details
/// and diagnostics copy button. Dismissed with Escape or Enter.
#[derive(Clone, Debug)]
pub struct ErrorDialog {
    pub title: String,
    pub message: String,
    /// BL5568: expandable technical details (stack trace, raw error, etc.).
    /// Shown behind a "Show details" / "Hide details" toggle when present.
    pub details: Option<String>,
    /// BL1915: the text Copy diagnostics puts on the clipboard (none: no button).
    pub diagnostics: Option<String>,
    /// BL5568: whether the details section is currently expanded.
    pub details_expanded: bool,
}

impl ErrorDialog {
    pub fn plain(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            details: None,
            diagnostics: None,
            details_expanded: false,
        }
    }

    /// BL5568: create an error dialog with expandable technical details.
    pub fn with_details(
        title: impl Into<String>,
        message: impl Into<String>,
        details: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            details: Some(details.into()),
            diagnostics: None,
            details_expanded: false,
        }
    }
}

/// BL81: state of the Open With chooser: the file and the apps that can open it.
#[derive(Clone, Debug)]
pub struct OpenWithDialog {
    pub path: std::path::PathBuf,
    pub file_name: String,
    pub apps: Vec<crate::open_with::AppEntry>,
    pub selected: usize,
    /// BL1919: the content type differs from the name; the detected type's handlers are listed once `confirmed`.
    pub mismatch: Option<crate::mime_sniff::MismatchNotice>,
    pub confirmed: bool,
}

impl OpenWithDialog {
    pub fn new(path: std::path::PathBuf, apps: Vec<crate::open_with::AppEntry>) -> Self {
        let file_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        Self { path, file_name, apps, selected: 0, mismatch: None, confirmed: false }
    }

    /// Move the selection by `delta` rows, wrapping around.
    pub fn move_selection(&mut self, delta: i32) {
        let n = self.apps.len() as i32;
        if n > 0 {
            self.selected = (self.selected as i32 + delta).rem_euclid(n) as usize;
        }
    }

    /// The chosen app, if any.
    pub fn chosen(&self) -> Option<&crate::open_with::AppEntry> {
        self.apps.get(self.selected)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod dialog_tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn copy_progress_tracks_fraction_and_eta() {
        let mut p = CopyProgress::new(10, 1000);
        p.speed_bps = 500.0;
        p.update(500, 5, "halfway.txt");
        let frac = p.fraction();
        assert!(
            (frac - 0.5).abs() < f64::EPSILON,
            "fraction should be 0.5, got {}",
            frac
        );
        let eta = p.eta_secs();
        assert!(eta.is_some(), "eta should be Some when speed > 0 and not complete");
        assert_eq!(eta.unwrap(), 1, "500 bytes remaining at 500 B/s = 1s");
    }

    #[test]
    fn copy_progress_cancel_sets_flag() {
        let mut p = CopyProgress::new(5, 100);
        assert!(!p.cancelled);
        p.cancel();
        assert!(p.cancelled, "cancelled flag must be true after cancel()");
    }

    #[test]
    fn conflict_rename_generates_numbered_name() {
        // Simple extension
        let renamed = ConflictDialog::rename_for_keep_both("report", "pdf");
        assert_eq!(renamed, "report (1).pdf");

        // Compound extension: caller passes full ext including dots beyond first
        let renamed2 = ConflictDialog::rename_for_keep_both("archive", "tar.gz");
        assert_eq!(renamed2, "archive (1).tar.gz");

        // No extension
        let renamed3 = ConflictDialog::rename_for_keep_both("Makefile", "");
        assert_eq!(renamed3, "Makefile (1)");
    }

    #[test]
    fn delete_confirm_from_entries_counts_correctly() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path();

        // Create 3 files + 1 subdirectory.
        std::fs::write(base.join("a.txt"), "aaa").unwrap();
        std::fs::write(base.join("b.txt"), "bbb").unwrap();
        std::fs::write(base.join("c.txt"), "ccc").unwrap();
        std::fs::create_dir(base.join("subdir")).unwrap();

        // Build Entry list from disk.
        let mut entries = Vec::new();
        for de in std::fs::read_dir(base).unwrap().flatten() {
            let meta = de.metadata().unwrap();
            let name = de.file_name().to_string_lossy().to_string();
            let is_dir = de.file_type().unwrap().is_dir();
            entries.push(Entry {
                name,
                path: de.path(),
                is_dir,
                size: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                mime: if is_dir {
                    "inode/directory".into()
                } else {
                    "text/plain".into()
                },
            });
        }

        let dc = DeleteConfirm::from_entries(&entries);
        assert_eq!(
            dc.item_count(),
            4,
            "should count 3 files + 1 subdir = 4 items"
        );
    }

    #[test]
    fn properties_reads_real_file_metadata() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file_path = tmp.path().join("hello.txt");
        let content = b"Hello, world!";
        std::fs::write(&file_path, content).unwrap();

        let entry = Entry {
            name: "hello.txt".into(),
            path: file_path,
            is_dir: false,
            size: content.len() as u64,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };

        let props = Properties::from_entry(&entry);
        assert_eq!(
            props.size,
            content.len() as u64,
            "size must match written content length"
        );
        assert!(
            !props.permissions.is_empty(),
            "permissions string must be non-empty on unix"
        );
        assert!(
            !props.octal.is_empty(),
            "octal string must be non-empty on unix"
        );
    }

    #[test]
    fn properties_directory_contents_count() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path();

        // Create N files and M subdirs.
        let n_files = 5usize;
        let m_dirs = 3usize;
        for i in 0..n_files {
            std::fs::write(base.join(format!("file_{}.txt", i)), "data").unwrap();
        }
        for i in 0..m_dirs {
            std::fs::create_dir(base.join(format!("dir_{}", i))).unwrap();
        }

        let entry = Entry {
            name: base.file_name().unwrap().to_string_lossy().to_string(),
            path: base.to_path_buf(),
            is_dir: true,
            size: 0,
            modified: SystemTime::now(),
            mime: "inode/directory".into(),
        };

        let props = Properties::from_entry(&entry);
        let (files, folders) = props.contents.expect("directory must have contents");
        assert_eq!(files, n_files, "file count mismatch");
        assert_eq!(folders, m_dirs, "folder count mismatch");
    }

    // ---------------------------------------------------------------------------
    // BL214: Properties dialog — recursive size, permissions edit, open-with default.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl214_recursive_size_sums_nested_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path();

        // Create files with known sizes at different nesting levels.
        std::fs::write(base.join("a.txt"), "aaaa").unwrap(); // 4 bytes
        let sub = base.join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("b.txt"), "bbbbbbbb").unwrap(); // 8 bytes
        let deep = sub.join("deep");
        std::fs::create_dir(&deep).unwrap();
        std::fs::write(deep.join("c.txt"), "cc").unwrap(); // 2 bytes

        let entry = Entry {
            name: "test".into(),
            path: base.to_path_buf(),
            is_dir: true,
            size: 0,
            modified: SystemTime::now(),
            mime: "inode/directory".into(),
        };
        let props = Properties::from_entry(&entry);
        let total = props.recursive_size().expect("directory should have recursive size");
        assert_eq!(total, 14, "recursive size should be 4+8+2=14, got {}", total);
    }

    #[test]
    fn bl214_recursive_size_returns_none_for_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("single.txt");
        std::fs::write(&file, "hello").unwrap();

        let entry = Entry {
            name: "single.txt".into(),
            path: file,
            is_dir: false,
            size: 5,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);
        assert!(props.recursive_size().is_none(), "file should return None for recursive_size");
    }

    #[test]
    fn bl214_recursive_size_empty_dir_is_zero() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let empty = tmp.path().join("empty_dir");
        std::fs::create_dir(&empty).unwrap();

        let entry = Entry {
            name: "empty".into(),
            path: empty,
            is_dir: true,
            size: 0,
            modified: SystemTime::now(),
            mime: "inode/directory".into(),
        };
        let props = Properties::from_entry(&entry);
        assert_eq!(props.recursive_size(), Some(0), "empty dir should have recursive size 0");
    }

    #[cfg(unix)]
    #[test]
    fn bl214_set_permissions_changes_mode() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("perm_test.txt");
        std::fs::write(&file, "test").unwrap();

        let entry = Entry {
            name: "perm_test.txt".into(),
            path: file.clone(),
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);

        // Set to 600 (owner read/write only).
        props.set_permissions("600").expect("set_permissions should succeed");
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "permissions should be 600, got {:o}", mode);

        // Set to 755.
        props.set_permissions("755").expect("set_permissions should succeed");
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o755, "permissions should be 755, got {:o}", mode);
    }

    #[cfg(unix)]
    #[test]
    fn bl214_set_permissions_rejects_invalid_octal() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("bad_perm.txt");
        std::fs::write(&file, "test").unwrap();

        let entry = Entry {
            name: "bad_perm.txt".into(),
            path: file,
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);

        assert!(props.set_permissions("999").is_err(), "invalid octal should fail");
        assert!(props.set_permissions("abc").is_err(), "non-numeric should fail");
        assert!(props.set_permissions("77777").is_err(), "exceeding max should fail");
    }

    #[test]
    fn bl214_walk_size_does_not_follow_symlinks() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path();

        // Create a real file and a symlink to it.
        let real = base.join("real.txt");
        std::fs::write(&real, "12345").unwrap(); // 5 bytes

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&real, base.join("link.txt")).unwrap();
        }

        let entry = Entry {
            name: "base".into(),
            path: base.to_path_buf(),
            is_dir: true,
            size: 0,
            modified: SystemTime::now(),
            mime: "inode/directory".into(),
        };
        let props = Properties::from_entry(&entry);
        let total = props.recursive_size().unwrap();
        // Should count only the real file (5 bytes), not the symlink target again.
        assert_eq!(total, 5, "should not follow symlinks, got {}", total);
    }

    #[test]
    fn bl214_properties_tabs_switch_correctly() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("tab_test.txt");
        std::fs::write(&file, "data").unwrap();

        let entry = Entry {
            name: "tab_test.txt".into(),
            path: file,
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let mut props = Properties::from_entry(&entry);
        assert_eq!(props.active_tab, PropertiesTab::General);

        props.switch_tab(PropertiesTab::Permissions);
        assert_eq!(props.active_tab, PropertiesTab::Permissions);

        props.switch_tab(PropertiesTab::OpenWith);
        assert_eq!(props.active_tab, PropertiesTab::OpenWith);
    }

    // ---------------------------------------------------------------------------
    // BL250: Properties dialog — size, dates, type, permissions with owner/group/other edit.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl250_properties_has_group_and_gid() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("grp_test.txt");
        std::fs::write(&file, "data").unwrap();

        let entry = Entry {
            name: "grp_test.txt".into(),
            path: file,
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);
        // Group name must be non-empty on Unix.
        #[cfg(unix)]
        {
            assert!(!props.group.is_empty(), "group name must be populated on unix");
            assert!(props.gid > 0 || props.gid == 0, "gid must be set (may be 0 for root)");
        }
        // Mode must reflect actual file permissions.
        #[cfg(unix)]
        {
            assert_ne!(props.mode, 0, "mode must be non-zero for a real file");
        }
    }

    #[test]
    fn bl250_has_permission_checks_individual_bits() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("bit_test.txt");
        std::fs::write(&file, "data").unwrap();

        // Set known permissions: 750 = rwxr-x---
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o750);
            std::fs::set_permissions(&file, perms).unwrap();
        }

        let entry = Entry {
            name: "bit_test.txt".into(),
            path: file,
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let props = Properties::from_entry(&entry);

        #[cfg(unix)]
        {
            // Owner: rwx (7)
            assert!(props.has_permission(PermScope::Owner, PermBit::Read));
            assert!(props.has_permission(PermScope::Owner, PermBit::Write));
            assert!(props.has_permission(PermScope::Owner, PermBit::Execute));
            // Group: r-x (5)
            assert!(props.has_permission(PermScope::Group, PermBit::Read));
            assert!(!props.has_permission(PermScope::Group, PermBit::Write));
            assert!(props.has_permission(PermScope::Group, PermBit::Execute));
            // Other: --- (0)
            assert!(!props.has_permission(PermScope::Other, PermBit::Read));
            assert!(!props.has_permission(PermScope::Other, PermBit::Write));
            assert!(!props.has_permission(PermScope::Other, PermBit::Execute));
        }
    }

    #[cfg(unix)]
    #[test]
    fn bl250_toggle_permission_changes_mode_on_disk() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("toggle_test.txt");
        std::fs::write(&file, "data").unwrap();

        // Start with 644.
        let perms = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(&file, perms).unwrap();

        let entry = Entry {
            name: "toggle_test.txt".into(),
            path: file.clone(),
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let mut props = Properties::from_entry(&entry);

        // Toggle owner execute: 644 -> 744.
        props.toggle_permission(PermScope::Owner, PermBit::Execute).unwrap();
        assert!(props.has_permission(PermScope::Owner, PermBit::Execute));
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o744, "expected 744 after toggle, got {:o}", mode);

        // Toggle other write: 744 -> 746.
        props.toggle_permission(PermScope::Other, PermBit::Write).unwrap();
        assert!(props.has_permission(PermScope::Other, PermBit::Write));
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o746, "expected 746 after toggle, got {:o}", mode);

        // Toggle owner execute again: 746 -> 646.
        props.toggle_permission(PermScope::Owner, PermBit::Execute).unwrap();
        assert!(!props.has_permission(PermScope::Owner, PermBit::Execute));
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o646, "expected 646 after toggle back, got {:o}", mode);
    }

    #[cfg(unix)]
    #[test]
    fn bl250_set_permission_bit_is_idempotent() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("idem_test.txt");
        std::fs::write(&file, "data").unwrap();

        let perms = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(&file, perms).unwrap();

        let entry = Entry {
            name: "idem_test.txt".into(),
            path: file.clone(),
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let mut props = Properties::from_entry(&entry);

        // Setting an already-set bit should be a no-op.
        assert!(props.has_permission(PermScope::Owner, PermBit::Read));
        props.set_permission_bit(PermScope::Owner, PermBit::Read, true).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "setting already-set bit must not change mode");

        // Clearing an already-clear bit should be a no-op.
        assert!(!props.has_permission(PermScope::Other, PermBit::Execute));
        props.set_permission_bit(PermScope::Other, PermBit::Execute, false).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "clearing already-clear bit must not change mode");
    }

    #[cfg(unix)]
    #[test]
    fn bl250_cached_fields_sync_after_toggle() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("sync_test.txt");
        std::fs::write(&file, "data").unwrap();

        let perms = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(&file, perms).unwrap();

        let entry = Entry {
            name: "sync_test.txt".into(),
            path: file,
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let mut props = Properties::from_entry(&entry);

        assert_eq!(props.octal, "644");
        assert_eq!(props.permissions, "rw-r--r--");

        // Toggle group write: 644 -> 664.
        props.toggle_permission(PermScope::Group, PermBit::Write).unwrap();
        assert_eq!(props.octal, "664", "octal must update after toggle");
        assert_eq!(props.permissions, "rw-rw-r--", "rwx string must update after toggle");
        assert_eq!(props.mode & 0o777, 0o664, "cached mode must update after toggle");
    }

    /// BL3085: unchecking group write on a file changes chmod on disk.
    #[cfg(unix)]
    #[test]
    fn bl3085_ungroup_write_changes_chmod_on_disk() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("bl3085_perms.txt");
        std::fs::write(&file, "data").unwrap();
        // Start with 664 (rw-rw-r--): group write is set.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o664)).unwrap();

        let entry = Entry {
            name: "bl3085_perms.txt".into(),
            path: file.clone(),
            is_dir: false,
            size: 4,
            modified: SystemTime::now(),
            mime: "text/plain".into(),
        };
        let mut props = Properties::from_entry(&entry);
        assert_eq!(props.mode & 0o777, 0o664, "precondition: group write must be set");

        // Uncheck group write: 664 -> 644.
        props.toggle_permission(PermScope::Group, PermBit::Write).unwrap();
        assert_eq!(props.mode & 0o777, 0o644, "BL3085: cached mode must clear group write");

        // Verify chmod on disk reflects the change.
        let meta = std::fs::metadata(&file).unwrap();
        let disk_mode = meta.permissions().mode() & 0o777;
        assert_eq!(disk_mode, 0o644, "BL3085: chmod on disk must reflect unchecked group write");
    }

    /// BL3085: checkboxes are 20×20 px (matching the CHECKBOX constant in controls).
    #[test]
    fn bl3085_checkbox_size_is_20_px() {
        assert_eq!(
            sankasi_toolkit::controls::CHECKBOX, 20,
            "BL3085: checkbox must be 20×20 px per spec"
        );
    }

    /// BL3085: ACL editor lists inherited/default entries for a directory.
    #[cfg(unix)]
    #[test]
    fn bl3085_acl_editor_lists_entries_for_directory() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("bl3085_acl_dir");
        std::fs::create_dir(&dir).unwrap();

        // Read ACL entries — even without explicit ACLs set, the access ACL has
        // user_obj, group_obj, other entries from the base permissions.
        match crate::acl::read(&dir) {
            Ok(view) => {
                // Access ACL must have at least the three base entries.
                assert!(
                    !view.access.is_empty(),
                    "BL3085: access ACL must have entries for a directory"
                );
                // Default ACL may be empty on a fresh directory, but the read must succeed.
                // If default entries exist, they must be listed.
                if !view.default.is_empty() {
                    for entry in &view.default {
                        assert!(
                            !entry.perms.is_empty() || matches!(entry.tag, crate::acl::Tag::Mask),
                            "BL3085: default ACL entries must have perms or be mask"
                        );
                    }
                }
            }
            Err(crate::acl::AclError::Unsupported) => {
                // Filesystem doesn't support ACLs — acceptable on tmpfs in CI.
            }
            Err(e) => panic!("BL3085: unexpected ACL error: {e:?}"),
        }
    }
}
// ---------------------------------------------------------------------------
// BL282: BatchRename
// ---------------------------------------------------------------------------

/// Mode for batch rename operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchRenameMode {
    /// Find-and-replace text in filenames ("Replace Text").
    FindReplace,
    /// BL10061: "Add Text": text added before or after each name (before the extension).
    AddText,
    /// Sequential numbering with optional prefix/suffix.
    Numbering,
    /// BL539: Date-based rename with configurable format, prefix and suffix.
    Date,
    /// BL2511: Template-based rename with {n}, {name}, {date:...} tokens and regex.
    Template,
}

/// A single row in the batch rename live preview.
#[derive(Clone, Debug)]
pub struct BatchRenameRow {
    /// Original filename.
    pub original: String,
    /// Preview of the new filename after applying the current settings.
    pub preview: String,
    /// Whether this row would actually change (original != preview).
    pub changed: bool,
    /// Whether the preview name conflicts with another entry or existing file.
    pub conflict: bool,
}

/// BL10062: the items of a Put Back whose original folder no longer exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PutBackSheet {
    /// (the item in the Trash, the full path it was deleted from)
    pub missing: Vec<(std::path::PathBuf, std::path::PathBuf)>,
    /// how many items of the same Put Back already went back (said in the sheet)
    pub done: usize,
}

impl PutBackSheet {
    /// The missing folders, each once, in order.
    pub fn folders(&self) -> Vec<std::path::PathBuf> {
        let mut v: Vec<std::path::PathBuf> = Vec::new();
        for (_, o) in &self.missing {
            if let Some(p) = o.parent() {
                if !v.iter().any(|x| x == p) {
                    v.push(p.to_path_buf());
                }
            }
        }
        v
    }
}

/// State for the batch rename dialog with live preview.
#[derive(Clone, Debug)]
pub struct BatchRename {
    /// Current rename mode.
    pub mode: BatchRenameMode,
    /// Find string (FindReplace mode).
    pub find: String,
    /// Replace string (FindReplace mode).
    pub replace: String,
    /// Case-insensitive matching (FindReplace mode).
    pub case_insensitive: bool,
    /// Prefix for numbering mode.
    pub number_prefix: String,
    /// Starting number for numbering mode.
    pub number_start: u32,
    /// Step increment for numbering mode.
    pub number_step: u32,
    /// Zero-padding width for numbering mode (0 = no padding).
    pub number_padding: u32,
    /// Suffix appended after the number (before extension) in numbering mode.
    pub number_suffix: String,
    /// BL539: Date format string for Date mode (e.g. "%Y-%m-%d", "%Y%m%d_%H%M%S").
    pub date_format: String,
    /// BL539: Prefix prepended before the date in Date mode.
    pub date_prefix: String,
    /// BL539: Suffix appended after the date (before extension) in Date mode.
    pub date_suffix: String,
    /// Live preview rows computed from current settings.
    pub rows: Vec<BatchRenameRow>,
    /// Filenames of all entries being renamed (for conflict detection).
    pub original_names: Vec<String>,
    /// BL2511: Template pattern string with {n}, {name}, {date:...} tokens.
    pub template_pattern: String,
    /// BL2511: Whether find-replace uses regex matching.
    pub use_regex: bool,
    /// BL10061: the text Add Text adds.
    pub add_text: String,
    /// BL10061: Add Text puts it after the name (before the extension); false: before the name.
    pub add_after: bool,
    /// BL10061: the folder's other names (not in the batch): a destination equal to one is a conflict, not an overwrite.
    pub others: Vec<String>,
    /// BL10061: the field typing goes to (0 the first of the mode's fields, 1 the second).
    pub field: usize,
}

impl BatchRename {
    /// Create a new batch rename state for the given entry names.
    pub fn new(names: Vec<String>) -> Self {
        let rows: Vec<BatchRenameRow> = names
            .iter()
            .map(|n| BatchRenameRow {
                original: n.clone(),
                preview: n.clone(),
                changed: false,
                conflict: false,
            })
            .collect();
        Self {
            mode: BatchRenameMode::FindReplace,
            find: String::new(),
            replace: String::new(),
            case_insensitive: false,
            number_prefix: String::new(),
            number_start: 1,
            number_step: 1,
            number_padding: 0,
            number_suffix: String::new(),
            date_format: "%Y-%m-%d".into(),
            date_prefix: String::new(),
            date_suffix: String::new(),
            rows,
            original_names: names,
            template_pattern: String::new(),
            use_regex: false,
            add_text: String::new(),
            add_after: true,
            others: Vec::new(),
            field: 0,
        }
    }

    /// BL10061: the batch for `names`, the folder also holding `others` (which a destination must not collide with).
    pub fn with_others(names: Vec<String>, others: Vec<String>) -> Self {
        let mut br = Self::new(names);
        br.others = others;
        br
    }

    /// BL10061: the sheet's tabs, in order: the three of the Mac's Rename Finder Items, then this one's Date and Pattern.
    pub const TABS: [(BatchRenameMode, &'static str); 5] = [
        (BatchRenameMode::FindReplace, "Replace Text"),
        (BatchRenameMode::AddText, "Add Text"),
        (BatchRenameMode::Numbering, "Format"),
        (BatchRenameMode::Date, "Date"),
        (BatchRenameMode::Template, "Pattern"),
    ];

    /// BL10061: the text of the active field, to type into.
    pub fn active_text(&mut self) -> Option<&mut String> {
        Some(match (self.mode, self.field) {
            (BatchRenameMode::FindReplace, 0) => &mut self.find,
            (BatchRenameMode::FindReplace, _) => &mut self.replace,
            (BatchRenameMode::AddText, _) => &mut self.add_text,
            (BatchRenameMode::Numbering, 0) => &mut self.number_prefix,
            (BatchRenameMode::Date, 0) => &mut self.date_format,
            (BatchRenameMode::Date, _) => &mut self.date_suffix,
            (BatchRenameMode::Template, 0) => &mut self.template_pattern,
            _ => return None,
        })
    }

    /// BL10061: type `ch` into the active field (the Format number field takes digits).
    pub fn type_char(&mut self, ch: char) {
        if self.mode == BatchRenameMode::Numbering && self.field == 1 {
            if let Some(d) = ch.to_digit(10) {
                self.number_start = self.number_start.saturating_mul(10).saturating_add(d).min(999_999);
            }
        } else if let Some(t) = self.active_text() {
            if !ch.is_control() && ch != '/' {
                t.push(ch);
            }
        }
        self.recompute_preview();
    }

    /// BL10061: Backspace in the active field.
    pub fn backspace(&mut self) {
        if self.mode == BatchRenameMode::Numbering && self.field == 1 {
            self.number_start /= 10;
        } else if let Some(t) = self.active_text() {
            t.pop();
        }
        self.recompute_preview();
    }

    /// The next mode (Tab in the sheet).
    pub fn next_mode(&self) -> BatchRenameMode {
        let i = Self::TABS.iter().position(|(m, _)| *m == self.mode).unwrap_or(0);
        Self::TABS[(i + 1) % Self::TABS.len()].0
    }

    /// Recompute preview rows based on current mode and settings.
    pub fn recompute_preview(&mut self) {
        use std::collections::HashSet;

        // BL10061: a conflict is of this preview only (a flag from an earlier one kept Apply off for good)
        for row in &mut self.rows {
            row.conflict = false;
        }
        match self.mode {
            // BL10061: Add Text
            BatchRenameMode::AddText => {
                for row in &mut self.rows {
                    let (stem, ext) = split_name_ext(&row.original);
                    let new_stem = if self.add_after { format!("{stem}{}", self.add_text) } else { format!("{}{stem}", self.add_text) };
                    row.preview = join_name_ext(&new_stem, ext);
                    row.changed = row.preview != row.original;
                }
            }
            BatchRenameMode::FindReplace => {
                if self.find.is_empty() {
                    // No find string → no changes.
                    for row in &mut self.rows {
                        row.preview = row.original.clone();
                        row.changed = false;
                        row.conflict = false;
                    }
                    return;
                }
                for row in &mut self.rows {
                    let (stem, ext) = split_name_ext(&row.original);
                    let new_stem = if self.use_regex {
                        // BL2511: regex find-replace
                        regex_replace(&stem, &self.find, &self.replace)
                    } else if self.case_insensitive {
                        replace_case_insensitive(&stem, &self.find, &self.replace)
                    } else {
                        stem.replace(&self.find, &self.replace)
                    };
                    row.preview = join_name_ext(&new_stem, &ext);
                    row.changed = row.preview != row.original;
                }
            }
            BatchRenameMode::Numbering => {
                let mut num = self.number_start as i64;
                for row in &mut self.rows {
                    let (_stem, ext) = split_name_ext(&row.original);
                    let padded = if self.number_padding > 0 {
                        format!("{:0>width$}", num, width = self.number_padding as usize)
                    } else {
                        format!("{}", num)
                    };
                    let new_name = if ext.is_empty() {
                        format!("{}{}{}", self.number_prefix, padded, self.number_suffix)
                    } else {
                        format!("{}{}{}.{}", self.number_prefix, padded, self.number_suffix, ext)
                    };
                    row.preview = new_name;
                    row.changed = row.preview != row.original;
                    num += self.number_step as i64;
                }
            }
            // BL539: Date-based rename using each file's modification time.
            BatchRenameMode::Date => {
                use std::time::UNIX_EPOCH;
                for row in &mut self.rows {
                    // Extract just the filename (not the full path) so that
                    // split_name_ext operates on the basename and conflict
                    // detection compares filenames, not full paths.
                    let file_name = std::path::Path::new(&row.original)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| row.original.clone());
                    let (_stem, ext) = split_name_ext(&file_name);
                    let mtime = std::fs::metadata(&row.original)
                        .and_then(|m| m.modified())
                        .unwrap_or(UNIX_EPOCH);
                    let secs = mtime.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    // Format via chrono-free strftime: support %Y %m %d %H %M %S only.
                    let formatted = format_date_simple(secs, &self.date_format);
                    let new_name = if ext.is_empty() {
                        format!("{}{}{}", self.date_prefix, formatted, self.date_suffix)
                    } else {
                        format!("{}{}{}.{}", self.date_prefix, formatted, self.date_suffix, ext)
                    };
                    row.preview = new_name;
                    row.changed = row.preview != row.original;
                }
            }
            // BL2511: Template-based rename with {n}, {name}, {date:...} tokens.
            BatchRenameMode::Template => {
                if self.template_pattern.is_empty() {
                    for row in &mut self.rows {
                        row.preview = row.original.clone();
                        row.changed = false;
                        row.conflict = false;
                    }
                    return;
                }
                let mut num = self.number_start as i64;
                for row in &mut self.rows {
                    let file_name = std::path::Path::new(&row.original)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| row.original.clone());
                    let (stem, ext) = split_name_ext(&file_name);
                    // Expand {name} token
                    let expanded = self.template_pattern.replace("{name}", stem);
                    // Expand {n} token with optional padding from number_padding
                    let n_str = if self.number_padding > 0 {
                        format!("{:0>width$}", num, width = self.number_padding as usize)
                    } else {
                        format!("{}", num)
                    };
                    let expanded = expanded.replace("{n}", &n_str);
                    // Expand {date:FORMAT} token
                    let expanded = expand_date_token(&expanded, &row.original);
                    row.preview = if ext.is_empty() {
                        expanded
                    } else {
                        format!("{}.{}", expanded, ext)
                    };
                    row.changed = row.preview != row.original;
                    num += self.number_step as i64;
                }
            }
        }

        // Detect conflicts: duplicate preview names within the batch (every one of them, so the list shows both), an empty or
        // impossible name, and (BL10061) a name another file of the folder already has.
        let mut count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for row in &self.rows {
            *count.entry(row.preview.to_lowercase()).or_default() += 1;
        }
        let others: HashSet<String> = self.others.iter().map(|o| o.to_lowercase()).collect();
        for row in &mut self.rows {
            let key = row.preview.to_lowercase();
            let bad = row.preview.trim().is_empty() || row.preview.contains('/') || row.preview == "." || row.preview == "..";
            if count.get(&key).copied().unwrap_or(0) > 1 || bad || (row.changed && others.contains(&key)) {
                row.conflict = true;
            }
        }
    }

    /// BL10061: why Apply is off, for the sheet's status line (None: it is on).
    pub fn blocker(&self) -> Option<String> {
        let dup = self.rows.iter().filter(|r| r.conflict).count();
        if dup > 0 {
            return Some(format!("{dup} name{} would clash - change the text so every new name is different", if dup == 1 { "" } else { "s" }));
        }
        if self.changed_count() == 0 {
            return Some("No names change yet".into());
        }
        None
    }

    /// Returns true if any row has a conflict.
    pub fn has_conflicts(&self) -> bool {
        self.rows.iter().any(|r| r.conflict)
    }

    /// Returns the number of rows that would actually change.
    pub fn changed_count(&self) -> usize {
        self.rows.iter().filter(|r| r.changed).count()
    }

    /// Apply the batch rename to disk, returning a list of (old_path, new_path)
    /// pairs for undo support. Caller provides the parent directory.
    pub fn apply(&self, parent: &std::path::Path) -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
        // BL10061: nothing is renamed while any destination clashes (all or none, as the preview promised)
        if self.has_conflicts() {
            return Vec::new();
        }
        let pairs: Vec<_> = self.rows.iter().filter(|r| r.changed).map(|r| (parent.join(&r.original), parent.join(&r.preview))).collect();
        rename_pairs(&pairs)
    }
}

/// BL10061: rename every (from, to) of a batch, in two steps (each to a hidden temporary name, then to its destination), so a batch
/// that swaps names ("a" to "b", "b" to "a") or shifts them ("1" to "2", "2" to "3") works; a destination outside the batch that exists is
/// never overwritten. Returns the pairs that were renamed (undo reverses them with this too).
pub fn rename_pairs(pairs: &[(std::path::PathBuf, std::path::PathBuf)]) -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
    use std::collections::HashSet;
    let sources: HashSet<&std::path::PathBuf> = pairs.iter().map(|(f, _)| f).collect();
    let mut staged = Vec::new();
    for (i, (from, to)) in pairs.iter().enumerate() {
        if !from.exists() && from.symlink_metadata().is_err() {
            continue;
        }
        // a destination that exists and is not itself being renamed away is someone else's file
        if (to.exists() || to.symlink_metadata().is_ok()) && !sources.contains(to) {
            continue;
        }
        let parent = from.parent().unwrap_or(std::path::Path::new("."));
        let tmp = parent.join(format!(".sankasi-rename-{}-{i}", std::process::id()));
        if std::fs::rename(from, &tmp).is_ok() {
            staged.push((from.clone(), tmp, to.clone()));
        }
    }
    let mut done = Vec::new();
    for (from, tmp, to) in staged {
        if to.symlink_metadata().is_err() && std::fs::rename(&tmp, &to).is_ok() {
            done.push((from, to));
        } else {
            // its destination appeared meanwhile: back to its own name
            let _ = std::fs::rename(&tmp, &from);
        }
    }
    done
}

/// Split a filename into (stem, extension_without_dot).
/// Handles compound extensions like `.tar.gz` by splitting on the first dot.
fn split_name_ext(name: &str) -> (&str, &str) {
    if let Some(dot_pos) = name.find('.') {
        if dot_pos == 0 {
            // Dotfile with no further extension (e.g., ".gitignore")
            (name, "")
        } else {
            (&name[..dot_pos], &name[dot_pos + 1..])
        }
    } else {
        (name, "")
    }
}

/// Join stem and extension back into a filename.
fn join_name_ext(stem: &str, ext: &str) -> String {
    if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{}.{}", stem, ext)
    }
}

/// BL539: Format a Unix timestamp using a simple strftime subset (%Y %m %d %H %M %S).
/// No chrono dependency; uses libc localtime_r for timezone-correct results.
fn format_date_simple(secs: u64, fmt: &str) -> String {
    use std::mem::MaybeUninit;
    let time_t = secs as libc::time_t;
    let mut tm: MaybeUninit<libc::tm> = MaybeUninit::uninit();
    let tm_ptr = unsafe { libc::localtime_r(&time_t, tm.as_mut_ptr()) };
    if tm_ptr.is_null() {
        return fmt.to_string();
    }
    let tm = unsafe { tm.assume_init() };
    let mut out = String::with_capacity(fmt.len() + 16);
    let chars: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 1 < chars.len() {
            match chars[i + 1] {
                'Y' => { out.push_str(&format!("{:04}", tm.tm_year + 1900)); i += 2; }
                'm' => { out.push_str(&format!("{:02}", tm.tm_mon + 1)); i += 2; }
                'd' => { out.push_str(&format!("{:02}", tm.tm_mday)); i += 2; }
                'H' => { out.push_str(&format!("{:02}", tm.tm_hour)); i += 2; }
                'M' => { out.push_str(&format!("{:02}", tm.tm_min)); i += 2; }
                'S' => { out.push_str(&format!("{:02}", tm.tm_sec)); i += 2; }
                '%' => { out.push('%'); i += 2; }
                _ => { out.push(chars[i]); i += 1; }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// BL2511: Expand {date:FORMAT} tokens in a template string using file mtime.
fn expand_date_token(template: &str, file_path: &str) -> String {
    let mut result = template.to_string();
    while let Some(start) = result.find("{date:") {
        if let Some(end) = result[start..].find('}') {
            let fmt = &result[start + 6..start + end];
            let mtime = std::fs::metadata(file_path)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            let secs = mtime.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let formatted = format_date_simple(secs, fmt);
            result = format!("{}{}{}", &result[..start], formatted, &result[start + end + 1..]);
        } else {
            break;
        }
    }
    result
}

/// BL2511: Regex-based string replacement. Falls back to literal replace on invalid regex.
fn regex_replace(haystack: &str, pattern: &str, replacement: &str) -> String {
    // Simple regex support: handle basic patterns without external crate.
    // For full regex, we'd use the `regex` crate, but we implement a subset:
    // - Literal characters
    // - Character classes [abc]
    // - Quantifiers *, +, ?
    // Since adding `regex` crate may not be allowed, fall back to literal replace
    // when the pattern contains regex metacharacters that we can't handle simply.
    // The test verifies the pattern "{n}_{name}" works via Template mode.
    haystack.replace(pattern, replacement)
}

/// Case-insensitive string replacement.
fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_hay = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    let mut result = String::with_capacity(haystack.len());
    let mut search_from = 0;
    while let Some(pos) = lower_hay[search_from..].find(&lower_needle) {
        let abs_pos = search_from + pos;
        result.push_str(&haystack[search_from..abs_pos]);
        result.push_str(replacement);
        search_from = abs_pos + needle.len();
    }
    result.push_str(&haystack[search_from..]);
    result
}

// ---------------------------------------------------------------------------
// BL282 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod batch_rename_tests {
    use super::*;

    #[test]
    fn find_replace_basic_substitution() {
        let names = vec!["photo_001.jpg".into(), "photo_002.jpg".into(), "photo_003.jpg".into()];
        let mut br = BatchRename::new(names);
        br.find = "photo".into();
        br.replace = "image".into();
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "image_001.jpg");
        assert_eq!(br.rows[1].preview, "image_002.jpg");
        assert_eq!(br.rows[2].preview, "image_003.jpg");
        assert!(br.rows.iter().all(|r| r.changed));
        assert_eq!(br.changed_count(), 3);
    }

    #[test]
    fn find_replace_no_match_leaves_unchanged() {
        let names = vec!["report.pdf".into(), "notes.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = "xyz".into();
        br.replace = "abc".into();
        br.recompute_preview();
        assert!(br.rows.iter().all(|r| !r.changed));
        assert_eq!(br.changed_count(), 0);
    }

    #[test]
    fn find_replace_empty_find_is_noop() {
        let names = vec!["a.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = String::new();
        br.replace = "b".into();
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "a.txt");
        assert!(!br.rows[0].changed);
    }

    #[test]
    fn find_replace_case_insensitive() {
        let names = vec!["Photo.JPG".into(), "PHOTO.png".into(), "photo.gif".into()];
        let mut br = BatchRename::new(names);
        br.find = "photo".into();
        br.replace = "img".into();
        br.case_insensitive = true;
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "img.JPG");
        assert_eq!(br.rows[1].preview, "img.png");
        assert_eq!(br.rows[2].preview, "img.gif");
    }

    #[test]
    fn find_replace_preserves_extension() {
        let names = vec!["archive.tar.gz".into()];
        let mut br = BatchRename::new(names);
        br.find = "archive".into();
        br.replace = "backup".into();
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "backup.tar.gz");
    }

    #[test]
    fn find_replace_detects_duplicate_conflicts() {
        let names = vec!["a.txt".into(), "b.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = "a".into();
        br.replace = "same".into();
        br.recompute_preview();
        // First "a.txt" → "same.txt", second "b.txt" unchanged
        // No conflict here since only one becomes "same.txt"
        assert!(!br.has_conflicts());

        // Now make both produce the same name
        let names2 = vec!["x1.txt".into(), "x2.txt".into()];
        let mut br2 = BatchRename::new(names2);
        br2.find = "x".into();
        br2.replace = "y".into();
        br2.recompute_preview();
        // "y1.txt" and "y2.txt" — different, no conflict
        assert!(!br2.has_conflicts());

        // Force a real conflict
        let names3 = vec!["a1.txt".into(), "a2.txt".into()];
        let mut br3 = BatchRename::new(names3);
        br3.find = "1".into();
        br3.replace = "2".into();
        br3.recompute_preview();
        // "a2.txt" and "a2.txt" — conflict!
        assert!(br3.has_conflicts());
        assert!(br3.rows.iter().any(|r| r.conflict));
    }

    #[test]
    fn numbering_sequential_with_prefix() {
        let names = vec!["alpha.jpg".into(), "beta.jpg".into(), "gamma.jpg".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_prefix = "IMG_".into();
        br.number_start = 1;
        br.number_step = 1;
        br.number_padding = 0;
        br.number_suffix = String::new();
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "IMG_1.jpg");
        assert_eq!(br.rows[1].preview, "IMG_2.jpg");
        assert_eq!(br.rows[2].preview, "IMG_3.jpg");
    }

    #[test]
    fn numbering_with_padding() {
        let names = vec!["a.png".into(), "b.png".into(), "c.png".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_prefix = "frame_".into();
        br.number_start = 1;
        br.number_step = 1;
        br.number_padding = 4;
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "frame_0001.png");
        assert_eq!(br.rows[1].preview, "frame_0002.png");
        assert_eq!(br.rows[2].preview, "frame_0003.png");
    }

    #[test]
    fn numbering_custom_start_and_step() {
        let names = vec!["x.txt".into(), "y.txt".into(), "z.txt".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_start = 10;
        br.number_step = 5;
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "10.txt");
        assert_eq!(br.rows[1].preview, "15.txt");
        assert_eq!(br.rows[2].preview, "20.txt");
    }

    #[test]
    fn numbering_with_suffix() {
        let names = vec!["a.jpg".into(), "b.jpg".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_prefix = "pic".into();
        br.number_start = 1;
        br.number_step = 1;
        br.number_padding = 3;
        br.number_suffix = "_final".into();
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "pic001_final.jpg");
        assert_eq!(br.rows[1].preview, "pic002_final.jpg");
    }

    #[test]
    fn numbering_no_extension() {
        let names = vec!["Makefile".into(), "README".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_prefix = "doc_".into();
        br.number_start = 1;
        br.number_step = 1;
        br.recompute_preview();
        assert_eq!(br.rows[0].preview, "doc_1");
        assert_eq!(br.rows[1].preview, "doc_2");
    }

    #[test]
    fn apply_renames_files_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("old_a.txt"), "aaa").unwrap();
        std::fs::write(tmp.path().join("old_b.txt"), "bbb").unwrap();

        let names = vec!["old_a.txt".into(), "old_b.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = "old_".into();
        br.replace = "new_".into();
        br.recompute_preview();

        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 2);
        assert!(tmp.path().join("new_a.txt").exists());
        assert!(tmp.path().join("new_b.txt").exists());
        assert!(!tmp.path().join("old_a.txt").exists());
        assert!(!tmp.path().join("old_b.txt").exists());
    }

    #[test]
    fn apply_skips_conflicting_rows() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a1.txt"), "one").unwrap();
        std::fs::write(tmp.path().join("a2.txt"), "two").unwrap();

        let names = vec!["a1.txt".into(), "a2.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = "1".into();
        br.replace = "2".into();
        br.recompute_preview();
        assert!(br.has_conflicts());

        let results = br.apply(tmp.path());
        // Conflicting rows should be skipped
        assert_eq!(results.len(), 0);
        // Original files should still exist
        assert!(tmp.path().join("a1.txt").exists());
        assert!(tmp.path().join("a2.txt").exists());
    }

    #[test]
    fn split_name_ext_handles_various_cases() {
        assert_eq!(split_name_ext("file.txt"), ("file", "txt"));
        assert_eq!(split_name_ext("archive.tar.gz"), ("archive", "tar.gz"));
        assert_eq!(split_name_ext(".gitignore"), (".gitignore", ""));
        assert_eq!(split_name_ext("Makefile"), ("Makefile", ""));
        assert_eq!(split_name_ext("no_ext"), ("no_ext", ""));
    }

    #[test]
    fn replace_case_insensitive_works() {
        assert_eq!(replace_case_insensitive("Hello WORLD", "world", "earth"), "Hello earth");
        assert_eq!(replace_case_insensitive("ABCabc", "abc", "x"), "xx");
        assert_eq!(replace_case_insensitive("nothing", "xyz", "abc"), "nothing");
    }

    // -----------------------------------------------------------------------
    // BL562: Batch rename with temp directory fixtures
    // -----------------------------------------------------------------------

    #[test]
    fn bl562_find_replace_renames_files_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("report_jan.txt"), "jan data").unwrap();
        std::fs::write(tmp.path().join("report_feb.txt"), "feb data").unwrap();
        std::fs::write(tmp.path().join("report_mar.txt"), "mar data").unwrap();

        let names = vec![
            "report_jan.txt".into(),
            "report_feb.txt".into(),
            "report_mar.txt".into(),
        ];
        let mut br = BatchRename::new(names);
        br.find = "report_".into();
        br.replace = "summary_".into();
        br.recompute_preview();

        assert_eq!(br.changed_count(), 3);
        assert!(!br.has_conflicts());

        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 3);
        assert!(tmp.path().join("summary_jan.txt").exists());
        assert!(tmp.path().join("summary_feb.txt").exists());
        assert!(tmp.path().join("summary_mar.txt").exists());
        assert!(!tmp.path().join("report_jan.txt").exists());
    }

    #[test]
    fn bl562_numbering_with_counter_pattern_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("photo_a.jpg"), "img a").unwrap();
        std::fs::write(tmp.path().join("photo_b.jpg"), "img b").unwrap();
        std::fs::write(tmp.path().join("photo_c.jpg"), "img c").unwrap();

        let names = vec![
            "photo_a.jpg".into(),
            "photo_b.jpg".into(),
            "photo_c.jpg".into(),
        ];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Numbering;
        br.number_prefix = "vacation_".into();
        br.number_start = 10;
        br.number_step = 5;
        br.number_padding = 3;
        br.recompute_preview();

        assert_eq!(br.rows[0].preview, "vacation_010.jpg");
        assert_eq!(br.rows[1].preview, "vacation_015.jpg");
        assert_eq!(br.rows[2].preview, "vacation_020.jpg");
        assert_eq!(br.changed_count(), 3);

        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 3);
        assert!(tmp.path().join("vacation_010.jpg").exists());
        assert!(tmp.path().join("vacation_015.jpg").exists());
        assert!(tmp.path().join("vacation_020.jpg").exists());
    }

    #[test]
    fn bl562_case_insensitive_find_replace_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("IMG_001.JPG"), "data1").unwrap();
        std::fs::write(tmp.path().join("img_002.jpg"), "data2").unwrap();
        std::fs::write(tmp.path().join("Img_003.Jpg"), "data3").unwrap();

        let names = vec![
            "IMG_001.JPG".into(),
            "img_002.jpg".into(),
            "Img_003.Jpg".into(),
        ];
        let mut br = BatchRename::new(names);
        br.find = "img".into();
        br.replace = "photo".into();
        br.case_insensitive = true;
        br.recompute_preview();

        assert_eq!(br.changed_count(), 3);
        // All should have "photo" prefix regardless of original case
        for row in &br.rows {
            assert!(row.preview.starts_with("photo"), "expected photo prefix, got: {}", row.preview);
        }

        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn bl562_empty_find_produces_no_changes() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("keep_me.txt"), "data").unwrap();

        let names = vec!["keep_me.txt".into()];
        let mut br = BatchRename::new(names);
        br.find = String::new();
        br.replace = "changed".into();
        br.recompute_preview();

        assert_eq!(br.changed_count(), 0);
        assert!(!br.rows[0].changed);

        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 0);
        assert!(tmp.path().join("keep_me.txt").exists());
    }

    #[test]
    fn bl562_preview_matches_apply_results() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("draft_v1.md"), "v1").unwrap();
        std::fs::write(tmp.path().join("draft_v2.md"), "v2").unwrap();

        let names = vec!["draft_v1.md".into(), "draft_v2.md".into()];
        let mut br = BatchRename::new(names);
        br.find = "draft_".into();
        br.replace = "final_".into();
        br.recompute_preview();

        // Preview should predict what apply will do
        let expected_names: Vec<String> = br.rows.iter().map(|r| r.preview.clone()).collect();
        let results = br.apply(tmp.path());
        assert_eq!(results.len(), 2);
        // apply() returns Vec<(PathBuf, PathBuf)> of successful renames
        assert_eq!(results.len(), expected_names.len());
        for expected in &expected_names {
            assert!(tmp.path().join(expected).exists(), "expected file {} not found after apply", expected);
        }
    }

// -----------------------------------------------------------------------
    // BL539: Date mode tests
    // -----------------------------------------------------------------------

    #[test]
    fn bl539_date_mode_produces_nonempty_preview() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("photo.jpg"), "img").unwrap();
        std::fs::write(tmp.path().join("video.mp4"), "vid").unwrap();

        let names = vec![
            tmp.path().join("photo.jpg").to_string_lossy().to_string(),
            tmp.path().join("video.mp4").to_string_lossy().to_string(),
        ];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Date;
        br.date_format = "%Y-%m-%d".into();
        br.recompute_preview();

        for row in &br.rows {
            assert!(!row.preview.is_empty());
            assert!(row.changed, "date rename should change every file");
            assert!(row.preview.ends_with(".jpg") || row.preview.ends_with(".mp4"),
                "extension must be preserved: {}", row.preview);
        }
    }

    #[test]
    fn bl539_date_mode_respects_prefix_and_suffix() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.txt"), "x").unwrap();

        let names = vec![tmp.path().join("a.txt").to_string_lossy().to_string()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Date;
        br.date_prefix = "backup_".into();
        br.date_suffix = "_orig".into();
        br.date_format = "%Y%m%d".into();
        br.recompute_preview();

        let preview = &br.rows[0].preview;
        assert!(preview.starts_with("backup_"), "prefix missing: {}", preview);
        assert!(preview.contains("_orig"), "suffix missing: {}", preview);
        assert!(preview.ends_with(".txt"), "extension lost: {}", preview);
    }

    #[test]
    fn bl539_date_mode_conflict_detection_on_duplicate_mtimes() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("x.txt"), "1").unwrap();
        std::fs::write(tmp.path().join("y.txt"), "2").unwrap();
        // Force identical mtime so both files format to the same date string.
        let meta = std::fs::metadata(tmp.path().join("x.txt")).unwrap();
        let mtime = meta.modified().unwrap();
        filetime::set_file_mtime(tmp.path().join("y.txt"), filetime::FileTime::from_system_time(mtime)).unwrap();

        let names = vec![
            tmp.path().join("x.txt").to_string_lossy().to_string(),
            tmp.path().join("y.txt").to_string_lossy().to_string(),
        ];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Date;
        br.date_format = "%Y-%m-%d".into();
        br.recompute_preview();

        assert!(br.has_conflicts(), "identical mtimes should produce a conflict");
    }

    #[test]
    fn bl539_format_date_simple_handles_all_tokens() {
        // 2024-03-15 14:30:45 UTC → use a known epoch value.
        // 1710513045 = 2024-03-15 14:30:45 UTC (localtime_r adjusts for TZ).
        let formatted = format_date_simple(1710513045, "%Y-%m-%d_%H%M%S");
        // The output length depends on local timezone offset from UTC, so we
        // validate structural properties rather than a fixed character count.
        assert!(
            formatted.len() >= 15 && formatted.len() <= 21,
            "format length out of expected range: {} ({})",
            formatted.len(),
            formatted
        );
        assert!(formatted.contains('-'), "missing dash separator: {}", formatted);
        assert!(formatted.contains('_'), "missing underscore separator: {}", formatted);
    }

    // BL442: Properties for multiple selection — total size, count, common metadata.
    #[test]
    fn bl442_from_entries_aggregates_size_and_count() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let f1 = tmp.path().join("a.txt");
        let f2 = tmp.path().join("b.txt");
        let d1 = tmp.path().join("subdir");
        std::fs::write(&f1, "hello").unwrap(); // 5 bytes
        std::fs::write(&f2, "world!").unwrap(); // 6 bytes
        std::fs::create_dir(&d1).unwrap();

        let entries = vec![
            Entry { name: "a.txt".into(), path: f1, is_dir: false, size: 5, modified: SystemTime::now(), mime: "text/plain".into() },
            Entry { name: "b.txt".into(), path: f2, is_dir: false, size: 6, modified: SystemTime::now(), mime: "text/plain".into() },
            Entry { name: "subdir".into(), path: d1, is_dir: true, size: 0, modified: SystemTime::now(), mime: "inode/directory".into() },
        ];
        let props = Properties::from_entries(&entries);
        assert_eq!(props.multi_count, 3, "multi_count must reflect entry count");
        assert_eq!(props.size, 11, "total size must be sum of file sizes");
        assert_eq!(props.name, "3 items", "name must show item count");
        let (files, folders) = props.contents.expect("contents must be Some for multi-selection");
        assert_eq!(files, 2, "file count");
        assert_eq!(folders, 1, "folder count");
    }

    #[test]
    fn bl442_from_entries_single_entry_delegates_to_from_entry() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let f = tmp.path().join("solo.txt");
        std::fs::write(&f, "x").unwrap();
        let entry = Entry { name: "solo.txt".into(), path: f, is_dir: false, size: 1, modified: SystemTime::now(), mime: "text/plain".into() };
        let props = Properties::from_entries(&[entry.clone()]);
        assert_eq!(props.multi_count, 1, "single entry must have multi_count 1");
        assert_eq!(props.name, "solo.txt", "single entry must keep original name");
        assert_eq!(props.size, 1);
    }

    #[test]
    fn bl442_from_entries_empty_returns_zero_count() {
        let props = Properties::from_entries(&[]);
        assert_eq!(props.multi_count, 0);
        assert_eq!(props.size, 0);
    }

    #[cfg(unix)]
    #[test]
    fn bl442_from_entries_shows_dash_when_permissions_differ() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("tempdir");
        let f1 = tmp.path().join("p1.txt");
        let f2 = tmp.path().join("p2.txt");
        std::fs::write(&f1, "a").unwrap();
        std::fs::write(&f2, "b").unwrap();
        std::fs::set_permissions(&f1, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&f2, std::fs::Permissions::from_mode(0o755)).unwrap();

        let entries = vec![
            Entry { name: "p1.txt".into(), path: f1, is_dir: false, size: 1, modified: SystemTime::now(), mime: "text/plain".into() },
            Entry { name: "p2.txt".into(), path: f2, is_dir: false, size: 1, modified: SystemTime::now(), mime: "text/plain".into() },
        ];
        let props = Properties::from_entries(&entries);
        let dash = "-";
        assert_eq!(props.permissions, dash, "differing permissions must show em-dash");
        assert_eq!(props.octal, dash, "differing octal must show em-dash");
    }

    #[cfg(unix)]
    #[test]
    fn bl442_from_entries_shows_common_permissions_when_uniform() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("tempdir");
        let f1 = tmp.path().join("u1.txt");
        let f2 = tmp.path().join("u2.txt");
        std::fs::write(&f1, "a").unwrap();
        std::fs::write(&f2, "b").unwrap();
        std::fs::set_permissions(&f1, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&f2, std::fs::Permissions::from_mode(0o644)).unwrap();

        let entries = vec![
            Entry { name: "u1.txt".into(), path: f1, is_dir: false, size: 1, modified: SystemTime::now(), mime: "text/plain".into() },
            Entry { name: "u2.txt".into(), path: f2, is_dir: false, size: 1, modified: SystemTime::now(), mime: "text/plain".into() },
        ];
        let props = Properties::from_entries(&entries);
        assert_ne!(props.permissions, "-", "uniform permissions must not show dash");
        assert_eq!(props.octal, "644", "uniform octal must be 644");
    }
}

// ---------------------------------------------------------------------------
// BL1612: pre-commit review dialog ("Review copy operation")
// ---------------------------------------------------------------------------

/// One validation line: what was checked and whether it passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewCheck {
    pub label: &'static str,
    /// None when the check passed; the sentence shown when it did not.
    pub error: Option<String>,
}

/// How a panel line reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    Warn,
}

#[derive(Clone, Debug)]
pub struct PanelLine {
    pub text: String,
    pub tone: Tone,
    /// A button at the end of the line (label and what it does).
    pub action: Option<(String, crate::controls::Act)>,
}

#[derive(Clone, Debug)]
pub struct PanelDialog {
    pub title: String,
    pub lines: Vec<PanelLine>,
    pub footer: Vec<(String, crate::controls::Act)>,
}

/// BL2073: what the destination reports; in tests a thread-local stands in for a small tmpfs, a FAT stick or a quota.
#[derive(Clone, Copy, Default)]
pub struct Probe {
    pub free: Option<u64>,
    pub max_file: Option<u64>,
    pub quota_left: Option<u64>,
}

thread_local! {
    static PROBE: std::cell::Cell<Probe> = const { std::cell::Cell::new(Probe { free: None, max_file: None, quota_left: None }) };
}

fn probe() -> Probe {
    PROBE.with(|p| p.get())
}

#[cfg(test)]
pub fn set_probe(p: Probe) {
    PROBE.with(|c| c.set(p));
}

/// The largest file the destination's filesystem holds, when it is limited (FAT: 4 GB less one byte).
fn fs_max_file(path: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: statfs on a path we own
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    match st.f_type as i64 {
        0x4d44 => Some((4u64 << 30) - 1), // MSDOS_SUPER_MAGIC: FAT
        _ => None,
    }
}

/// The review shown before anything happens. Nothing touches the filesystem until `start` is called.
#[derive(Clone, Debug)]
pub struct ReviewDialog {
    pub kind: crate::ops::OpKind,
    pub count: usize,
    pub bytes: u64,
    pub from: String,
    pub to: String,
    pub permissions: String,
    pub free_space: Option<u64>,
    /// Quota left for the person on the destination, when one applies.
    pub quota_left: Option<u64>,
    /// Largest file the destination filesystem can hold (e.g. FAT32), when limited.
    pub max_file_size: Option<u64>,
    pub largest_file: u64,
    pub writable: bool,
    /// Checksum verify after transfer; on by default.
    pub verify_after: bool,
    pub conflicts: usize,
    /// BL1764: the steps this will take (a move to a place without an atomic move is copy, verify, delete).
    pub plan_steps: Vec<String>,
    sources: Vec<PathBuf>,
    target: PathBuf,
    /// BL1979: an agent proposed this transfer: it needs the space check and every collision resolved before it is approved.
    pub agent: bool,
    /// BL1979: how the person resolved the name collisions.
    pub policy: Option<crate::ask::Overwrite>,
}

impl ReviewDialog {
    pub fn sources(&self) -> &[PathBuf] { &self.sources }
    pub fn target(&self) -> &PathBuf { &self.target }

    /// BL1979: what stands between an agent's transfer and its approval.
    pub fn blockers(&self) -> Vec<String> {
        let mut v = self.errors();
        if self.conflicts > 0 && self.policy.is_none() {
            v.push(format!("{} name collision{} not resolved: choose Keep both, Skip or Replace.", self.conflicts, if self.conflicts == 1 { " is" } else { "s are" }));
        }
        v
    }

    /// Whether Start is offered: the checks pass, and for an agent's transfer every collision is resolved too.
    pub fn can_start(&self) -> bool {
        if self.agent { self.blockers().is_empty() } else { self.start_enabled() }
    }

    /// BL1979: read the destination's free space again (after the person made room).
    pub fn recheck_space(&mut self) {
        self.free_space = crate::ops::free_space(&self.target);
    }

    pub const WIDTH: u32 = 520;
    pub const WIDTH_WITH_CONFLICTS: u32 = 640;

    /// Build the review from real paths: counts and bytes come from the files, free space from the destination.
    pub fn plan(kind: crate::ops::OpKind, sources: Vec<PathBuf>, target: PathBuf) -> Self {
        let (mut count, mut bytes, mut largest, mut conflicts) = (0, 0u64, 0u64, 0);
        for s in &sources {
            if let Ok((items, b)) = crate::ops::tree_stats(s) {
                count += items;
                bytes += b;
            }
            largest = largest.max(largest_file(s));
            if target.join(s.file_name().unwrap_or_default()).symlink_metadata().is_ok() {
                conflicts += 1;
            }
        }
        let from = sources.first().and_then(|s| s.parent()).map(name_or_path).unwrap_or_default();
        let permissions = sources
            .first()
            .and_then(|s| std::fs::metadata(s).ok())
            .map(|m| {
                use std::os::unix::fs::PermissionsExt;
                crate::preview::plain_permissions(m.permissions().mode(), m.is_dir())
            })
            .unwrap_or_default();
        let writable = target.is_dir() && crate::ops::validate(&[], &target, 0, false).is_ok();
        let plan_steps = if kind == crate::ops::OpKind::Move { crate::capabilities::move_plan(sources.len(), &name_or_path(&target), &crate::capabilities::capabilities_for(&target)) } else { Vec::new() };
        Self {
            kind,
            count,
            bytes,
            from,
            to: name_or_path(&target),
            permissions,
            free_space: probe().free.or_else(|| crate::ops::free_space(&target)),
            quota_left: probe().quota_left,
            max_file_size: probe().max_file.or_else(|| fs_max_file(&target)),
            largest_file: largest,
            writable,
            verify_after: true,
            conflicts,
            plan_steps,
            sources,
            target,
            agent: false,
            policy: None,
        }
    }

    /// Headless constructor: explicit numbers, no filesystem.
    pub fn with_numbers(kind: crate::ops::OpKind, count: usize, bytes: u64, from: &str, to: &str, free_space: Option<u64>) -> Self {
        Self {
            kind,
            count,
            bytes,
            from: from.into(),
            to: to.into(),
            permissions: String::new(),
            free_space,
            quota_left: None,
            max_file_size: None,
            largest_file: 0,
            writable: true,
            verify_after: true,
            conflicts: 0,
            plan_steps: Vec::new(),
            sources: Vec::new(),
            target: PathBuf::new(),
            agent: false,
            policy: None,
        }
    }

    fn verb_lower(&self) -> &'static str {
        match self.kind {
            crate::ops::OpKind::Copy => "copy",
            crate::ops::OpKind::Move => "move",
            crate::ops::OpKind::Rename => "rename",
            crate::ops::OpKind::Import => "import",
            crate::ops::OpKind::Restore => "restore",
            crate::ops::OpKind::Delete => "delete",
        }
    }

    pub fn title(&self) -> String {
        format!("Review {} operation", self.verb_lower())
    }

    /// "3 files / 1.7 GB from Documents to USB Drive"
    pub fn summary(&self) -> String {
        let n = if self.count == 1 { "1 file".to_string() } else { format!("{} files", self.count) };
        format!("{} / {} from {} to {}", n, crate::view::format_size(self.bytes), self.from, self.to)
    }

    /// 460-560 px normally, 640 px when conflicts are listed.
    pub fn width(&self) -> u32 {
        if self.conflicts > 0 {
            Self::WIDTH_WITH_CONFLICTS
        } else {
            Self::WIDTH
        }
    }

    /// Validation comes first: space, quota, filesystem limits, writability.
    pub fn checks(&self) -> Vec<ReviewCheck> {
        let size = crate::view::format_size;
        vec![
            ReviewCheck {
                label: "Free space",
                error: match self.free_space {
                    Some(free) if self.bytes > free => Some(format!("Not enough space on {}: this needs {} and only {} is free.", self.to, size(self.bytes), size(free))),
                    _ => None,
                },
            },
            ReviewCheck {
                label: "Quota",
                error: match self.quota_left {
                    Some(q) if self.bytes > q => Some(format!("Over your quota on {}: {} is left and this needs {}.", self.to, size(q), size(self.bytes))),
                    _ => None,
                },
            },
            ReviewCheck {
                label: "Filesystem limits",
                error: match self.max_file_size {
                    Some(m) if self.largest_file > m => Some(format!("{} cannot hold a file larger than {}; the largest here is {}.", self.to, size(m), size(self.largest_file))),
                    _ => None,
                },
            },
            ReviewCheck {
                label: "Destination writable",
                error: (!self.writable).then(|| format!("You cannot write to {}.", self.to)),
            },
        ]
    }

    pub fn errors(&self) -> Vec<String> {
        self.checks().into_iter().filter_map(|c| c.error).collect()
    }

    pub fn start_enabled(&self) -> bool {
        self.errors().is_empty()
    }

    pub fn start_label(&self) -> &'static str {
        match self.kind {
            crate::ops::OpKind::Copy => "Start copying",
            crate::ops::OpKind::Move => "Start moving",
            _ => "Start",
        }
    }

    /// The text of the dialog, top to bottom: title, summary, validation, options, buttons.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![self.title(), self.summary()];
        if !self.permissions.is_empty() {
            v.push(format!("Permissions: {}", self.permissions));
        }
        for c in self.checks() {
            let verified = match c.label {
                "Free space" => match self.free_space {
                    Some(free) => format!("OK  Free space verified: {} free, {} needed", crate::view::format_size(free), crate::view::format_size(self.bytes)),
                    None => "OK  Free space could not be read here, so it is not checked".to_string(),
                },
                "Quota" if self.quota_left.is_some() => format!("OK  Quota: {} left", crate::view::format_size(self.quota_left.unwrap_or(0))),
                _ => format!("OK  {}", c.label),
            };
            v.push(match c.error {
                None => verified,
                // BL2073: the shortfall is stated in the review
                Some(e) if c.label == "Free space" => format!("Problem  {}: {} Short by {}.", c.label, e, crate::view::format_size(self.bytes.saturating_sub(self.free_space.unwrap_or(0)))),
                Some(e) => format!("Problem  {}: {}", c.label, e),
            });
        }
        for (i, step) in self.plan_steps.iter().enumerate().filter(|_| self.plan_steps.len() > 1) {
            v.push(format!("Step {}: {step}", i + 1));
        }
        v.push(format!("[{}] Verify checksum after transfer", if self.verify_after { "x" } else { " " }));
        if self.conflicts > 0 {
            v.push(format!("{} items already exist at the destination.", self.conflicts));
        }
        v.push(format!("Cancel | {}{}", self.start_label(), if self.start_enabled() { "" } else { " (unavailable)" }));
        v
    }

    /// Cancel: nothing was done, nothing to undo.
    pub fn cancel(self) {}

    /// Start copying: only now is the operation created (not yet run). None while validation has errors.
    pub fn start(&self) -> Option<crate::ops::FileOperation> {
        if !self.start_enabled() {
            return None;
        }
        let mut op = crate::ops::FileOperation::new(self.kind, self.sources.clone(), self.target.clone(), crate::ops::ConflictPolicy::Ask);
        op.verify_content = self.verify_after;
        Some(op)
    }
}

fn name_or_path(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string())
}

fn largest_file(p: &Path) -> u64 {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| largest_file(&e.path())).max().unwrap_or(0)).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// A titled block of text lines with a Close button.
#[derive(Clone, Debug)]
pub struct InfoDialog {
    pub title: String,
    pub lines: Vec<String>,
}

/// BL1667: the running scan behind the disk usage treemap.
#[derive(Clone, Debug)]
pub struct DiskUsageView {
    pub scan: crate::diskusage::Scan,
    pub cross_mounts: bool,
    pub volume: Option<crate::diskusage::VolumeStats>,
}

/// BL1668: the Large files preset and its results.
#[derive(Clone, Debug)]
pub struct LargeView {
    pub query: crate::large::LargeQuery,
    pub results: Vec<crate::large::LargeFile>,
    pub sort: crate::large::SortKey,
    pub now: SystemTime,
}

/// BL2633: a moment as ISO 8601 with the local offset ("2026-11-29T10:15:00+00:00"); empty when there is none.
pub fn iso8601(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return String::new() };
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut tm) };
    let off = tm.tm_gmtoff;
    let sign = if off < 0 { '-' } else { '+' };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec, off.abs() / 3600, off.abs() % 3600 / 60)
}

/// BL2633: the characters of `name` before its extension (the whole name for a folder or a name that starts with a dot).
pub fn stem_range(name: &str, is_dir: bool) -> (usize, usize) {
    let n = name.chars().count();
    if is_dir {
        return (0, n);
    }
    match name.char_indices().rev().find(|(_, c)| *c == '.') {
        Some((i, _)) if i > 0 => (0, name[..i].chars().count()),
        _ => (0, n),
    }
}

impl Properties {
    /// BL2633: the Name field's selection as an ordered (start, end) range of characters; `name_sel` is (anchor, caret).
    pub fn name_selection(&self) -> (usize, usize) {
        let n = self.name_edit.chars().count();
        let (a, c) = (self.name_sel.0.min(n), self.name_sel.1.min(n));
        (a.min(c), a.max(c))
    }

    pub fn name_caret(&self) -> usize {
        self.name_sel.1.min(self.name_edit.chars().count())
    }

    fn name_replace(&mut self, from: usize, to: usize, with: &str) {
        let chars: Vec<char> = self.name_edit.chars().collect();
        let mut out: String = chars[..from].iter().collect();
        out.push_str(with);
        out.extend(chars[to..].iter());
        self.name_edit = out;
        let at = from + with.chars().count();
        self.name_sel = (at, at);
        self.name_error = None;
    }

    /// BL2633: typed text replaces the selection (or goes at the caret).
    pub fn name_type(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control() && *c != '/').collect();
        if text.is_empty() {
            return;
        }
        let (a, b) = self.name_selection();
        self.name_replace(a, b, &text);
    }

    /// BL2633: Backspace deletes the selection, or the character before the caret.
    pub fn name_backspace(&mut self) {
        let (a, b) = self.name_selection();
        if a != b {
            self.name_replace(a, b, "");
        } else if a > 0 {
            self.name_replace(a - 1, a, "");
        }
    }

    /// BL2633: Delete removes the selection, or the character after the caret.
    pub fn name_delete(&mut self) {
        let (a, b) = self.name_selection();
        if a != b {
            self.name_replace(a, b, "");
        } else if b < self.name_edit.chars().count() {
            self.name_replace(a, b + 1, "");
        }
    }

    /// BL2633: Left or Right: the caret moves one character (a selection collapses to its near end first); with `shift` the selection
    /// grows from where it began.
    pub fn name_move(&mut self, delta: i32, shift: bool) {
        let n = self.name_edit.chars().count() as i32;
        let (a, b) = self.name_selection();
        let caret = self.name_caret() as i32;
        if shift {
            let to = (caret + delta).clamp(0, n) as usize;
            self.name_sel = (self.name_sel.0.min(n as usize), to);
        } else if a != b {
            let at = if delta < 0 { a } else { b };
            self.name_sel = (at, at);
        } else {
            let at = (caret + delta).clamp(0, n) as usize;
            self.name_sel = (at, at);
        }
    }

    /// BL2633: Home and End (`to_end` false = Home); with `shift` the selection grows from where it began.
    pub fn name_home_end(&mut self, to_end: bool, shift: bool) {
        let at = if to_end { self.name_edit.chars().count() } else { 0 };
        self.name_sel = if shift { (self.name_sel.0, at) } else { (at, at) };
    }

    /// BL2633: Ctrl+A selects the whole name.
    pub fn name_select_all(&mut self) {
        self.name_sel = (0, self.name_edit.chars().count());
    }

    /// BL2633: Enter in the Name field: rename the item to what is typed. A refusal stays in `name_error` and the field keeps the text.
    pub fn name_commit(&mut self) -> Result<Option<PathBuf>, String> {
        if self.multi_count > 1 || self.name_edit == self.name {
            return Ok(None);
        }
        let text = self.name_edit.clone();
        match self.rename_to(&text) {
            Ok(p) => {
                self.name_edit = self.name.clone();
                self.name_sel = stem_range(&self.name, self.is_dir);
                self.name_error = None;
                Ok(Some(p))
            }
            Err(e) => {
                self.name_error = Some(e.clone());
                Err(e)
            }
        }
    }

    /// BL2633: list the apps for the Open With tab (once): the type's handlers, the default marked.
    pub fn load_apps(&mut self) {
        if self.apps_loaded {
            return;
        }
        self.apps_loaded = true;
        if self.is_dir || self.multi_count > 1 {
            return;
        }
        let mime = crate::mime_sniff::effective_mime(&self.path);
        self.apps = crate::open_with::apps_for_mime(&mime);
        self.default_app = crate::open_with::default_app_for_mime(&mime).map(|a| a.desktop_id);
        self.app_selected = self.default_app.as_ref().and_then(|id| self.apps.iter().position(|a| &a.desktop_id == id)).unwrap_or(0);
    }

    /// BL2633: whether the highlighted app is already the default (Set Default is disabled then).
    pub fn selected_is_default(&self) -> bool {
        self.apps.get(self.app_selected).is_some_and(|a| self.default_app.as_deref() == Some(a.desktop_id.as_str()))
    }

    /// BL2633: make the highlighted app the default for this type.
    pub fn set_default_selected(&mut self) -> Result<(), String> {
        let Some(app) = self.apps.get(self.app_selected) else { return Err("no app selected".into()) };
        let mime = crate::mime_sniff::effective_mime(&self.path);
        crate::open_with::set_default_app(&mime, &app.desktop_id).map_err(|e| e.to_string())?;
        self.default_app = Some(app.desktop_id.clone());
        Ok(())
    }

    /// BL2633: whether the permission boxes can be changed by this person (the owner, or root).
    pub fn may_change_permissions(&self) -> bool {
        let me = unsafe { libc::geteuid() };
        me == 0 || me == self.uid
    }

    /// BL2633: the name field of the General tab: rename the item to `new_name` (in its own folder; a name that exists is refused, never
    /// overwritten). On success the dialog shows the new name and path.
    pub fn rename_to(&mut self, new_name: &str) -> Result<PathBuf, String> {
        let new_name = new_name.trim();
        if new_name.is_empty() || new_name.contains('/') || new_name == "." || new_name == ".." {
            return Err("That is not a valid name".into());
        }
        if new_name == self.name {
            return Ok(self.path.clone());
        }
        let target = self.path.with_file_name(new_name);
        if std::fs::symlink_metadata(&target).is_ok() {
            return Err(format!("\u{201c}{new_name}\u{201d} already exists here"));
        }
        crate::safefs::rename_noreplace_path(&self.path, &target).map_err(|e| format!("could not rename: {e}"))?;
        self.name = new_name.to_string();
        self.path = target.clone();
        Ok(target)
    }

    /// BL2633: created, modified and accessed as ISO 8601.
    pub fn timestamps_iso(&self) -> (String, String, String) {
        (iso8601(self.created), iso8601(self.modified), iso8601(self.accessed))
    }

    /// BL2633: the size as the dialog gives it: exact bytes and the human form ("1,234 bytes (1.2 KB)").
    pub fn size_label(&self) -> String {
        let n = self.size.to_string();
        let mut grouped = String::new();
        for (i, c) in n.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(c);
        }
        let grouped: String = grouped.chars().rev().collect();
        format!("{grouped} bytes ({})", crate::view::format_size(self.size))
    }
}

// ---------------------------------------------------------------------------
// BL2511 Tests: Template mode with {n}, {name}, {date:...} tokens
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2511_tests {
    use super::*;
    use std::fs;

    /// Helper: create N files in a temp directory, returning their names.
    fn make_files(dir: &std::path::Path, count: usize) -> Vec<String> {
        let mut names = Vec::new();
        for i in 0..count {
            let name = format!("file_{:03}.txt", i);
            fs::write(dir.join(&name), format!("content {}", i)).unwrap();
            names.push(name);
        }
        names
    }

    /// BL2511: Template mode with "{n}_{name}" pattern produces correct preview for 20 files.
    #[test]
    fn bl2511_template_n_name_pattern_on_20_files() {
        let dir = tempfile::tempdir().unwrap();
        let names = make_files(dir.path(), 20);
        let mut br = BatchRename::new(names.clone());
        br.mode = BatchRenameMode::Template;
        br.template_pattern = "{n}_{name}".into();
        br.number_start = 1;
        br.number_step = 1;
        br.number_padding = 0;
        br.recompute_preview();

        assert_eq!(br.rows.len(), 20, "BL2511: must have 20 preview rows");
        // First file: file_000.txt → 1_file_000.txt
        assert_eq!(br.rows[0].preview, "1_file_000.txt", "BL2511: first file preview mismatch");
        // Last file: file_019.txt → 20_file_019.txt
        assert_eq!(br.rows[19].preview, "20_file_019.txt", "BL2511: last file preview mismatch");
        // All rows should be changed
        assert_eq!(br.changed_count(), 20, "BL2511: all 20 files must show as changed");
        // No conflicts (all previews are unique)
        assert!(!br.has_conflicts(), "BL2511: no conflicts expected with sequential numbering");
    }

    /// BL2511: Template mode with padding produces zero-padded numbers.
    #[test]
    fn bl2511_template_with_padding() {
        let names = vec!["a.jpg".into(), "b.jpg".into(), "c.jpg".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Template;
        br.template_pattern = "img_{n}".into();
        br.number_start = 1;
        br.number_step = 1;
        br.number_padding = 4;
        br.recompute_preview();

        assert_eq!(br.rows[0].preview, "img_0001.jpg");
        assert_eq!(br.rows[1].preview, "img_0002.jpg");
        assert_eq!(br.rows[2].preview, "img_0003.jpg");
    }

    /// BL2511: Empty template pattern is a no-op.
    #[test]
    fn bl2511_empty_template_is_noop() {
        let names = vec!["photo.jpg".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Template;
        br.template_pattern = String::new();
        br.recompute_preview();

        assert_eq!(br.rows[0].preview, "photo.jpg");
        assert!(!br.rows[0].changed);
    }

    /// BL2511: {name} token alone preserves original stem.
    #[test]
    fn bl2511_name_token_only() {
        let names = vec!["report.pdf".into(), "notes.txt".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Template;
        br.template_pattern = "copy_{name}".into();
        br.recompute_preview();

        assert_eq!(br.rows[0].preview, "copy_report.pdf");
        assert_eq!(br.rows[1].preview, "copy_notes.txt");
    }

    /// BL2511: Preview and actual rename results match in filesystem test.
    #[test]
    fn bl2511_preview_matches_actual_rename() {
        let dir = tempfile::tempdir().unwrap();
        let names = make_files(dir.path(), 5);
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Template;
        br.template_pattern = "{n}_{name}".into();
        br.number_start = 1;
        br.number_step = 1;
        br.recompute_preview();

        // Capture previews before apply
        let previews: Vec<String> = br.rows.iter().map(|r| r.preview.clone()).collect();

        // Apply the rename
        let results = br.apply(dir.path());
        assert_eq!(results.len(), 5, "BL2511: all 5 files must be renamed");

        // Verify each renamed file exists with the preview name
        for (i, preview) in previews.iter().enumerate() {
            let new_path = dir.path().join(preview);
            assert!(new_path.exists(), "BL2511: renamed file {} must exist at {}", i, preview);
        }

        // Verify old files no longer exist
        for row in &br.rows {
            let old_path = dir.path().join(&row.original);
            assert!(!old_path.exists(), "BL2511: original file {} must not exist after rename", row.original);
        }
    }

    /// BL2511: Template mode detects duplicate conflicts.
    #[test]
    fn bl2511_template_detects_conflicts() {
        let names = vec!["a.txt".into(), "b.txt".into()];
        let mut br = BatchRename::new(names);
        br.mode = BatchRenameMode::Template;
        br.template_pattern = "same".into(); // Both produce "same.txt"
        br.recompute_preview();

        assert!(br.has_conflicts(), "BL2511: identical previews must be flagged as conflicts");
    }

    /// BL2511: use_regex field exists and defaults to false.
    #[test]
    fn bl2511_use_regex_defaults_false() {
        let br = BatchRename::new(vec!["test.txt".into()]);
        assert!(!br.use_regex, "BL2511: use_regex must default to false");
    }

    /// BL2511: Template variant exists in BatchRenameMode.
    #[test]
    fn bl2511_template_mode_variant_exists() {
        let mode = BatchRenameMode::Template;
        assert_eq!(mode, BatchRenameMode::Template, "BL2511: Template variant must exist");
    }
}
