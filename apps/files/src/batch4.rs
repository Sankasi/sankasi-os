//! BL2047, BL2071 to BL2080 (Files batch 4): the Overview scope label, the context menu's predicates, the application menu,
//! the Trash restore guide, the This computer group, work profiles, raw metadata and explicit cross-pane transfers. New visuals
//! use existing tokens and stay design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::capabilities::{detect, CapabilitySet, ProviderKind};
use crate::commands::Id;
use crate::model::FileModel;
use std::path::{Path, PathBuf};

// ---- BL2047: the search scope label ------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeLabel {
    pub label: &'static str,
    pub tooltip: Option<String>,
}

impl FileModel {
    /// BL2391: On Overview there is no current folder, so the scope reads "All files"; in a folder
    /// it reads "This folder" with the folder's name as its tooltip.
    pub fn search_scope(&self) -> ScopeLabel {
        let here = self.current_path_str();
        if here == crate::home::PATH || here.starts_with("sankasi://") {
            return ScopeLabel { label: "All files", tooltip: None };
        }
        let name = Path::new(here).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
        ScopeLabel { label: "This folder", tooltip: Some(name) }
    }
}

// ---- BL2071: what the context menu offers ------------------------------------------------------------------------------

use crate::view::ContextAction as A;

/// Whether `action` is offered at all for this selection and place; unsupported single-purpose actions are absent.
pub fn offered(action: A, is_dir: bool, count: usize, path: &Path, _caps: &CapabilitySet) -> bool {
    let kind = detect(path);
    let remote = matches!(kind, ProviderKind::Smb | ProviderKind::Sftp);
    match action {
        A::OpenTerminalHere => is_dir && count == 1 && !remote,
        A::BrowseAsRoot | A::FindSimilarImages | A::AddQuickAccess => is_dir && count == 1,
        A::Extract | A::OpenWith => !is_dir && count == 1,
        _ => true,
    }
}

// ---- BL2072: the application menu ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: &'static str,
    pub command: Id,
    /// The shortcut as the shortcut table has it now; none for an item without a binding.
    pub shortcut: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGroup {
    pub title: &'static str,
    pub items: Vec<MenuItem>,
}

/// The one menu the active Files window gives the top bar: File, Edit, View and Tools.
pub fn app_menu() -> Vec<MenuGroup> {
    let item = |label: &'static str, command: Id| MenuItem { label, command, shortcut: command.chord().map(|c| c.text()) };
    vec![
        MenuGroup { title: "File", items: vec![item("New Folder", Id::NewFolder), item("New Tab", Id::NewTab), item("Open", Id::Open), item("Rename", Id::Rename), item("Properties", Id::Properties), item("New Terminal at Folder", Id::OpenTerminal), item("Compress", Id::Compress), item("Extract", Id::Extract), item("Preferences", Id::Preferences)] },
        MenuGroup { title: "Edit", items: vec![item("Undo", Id::Undo), item("Cut", Id::Cut), item("Copy", Id::Copy), item("Paste", Id::Paste), item("Select All", Id::SelectAll), item("Move to Trash", Id::MoveToTrash), item("Delete Permanently", Id::DeletePermanently), item("Copy Path", Id::CopyPath)] },
        // BL9621: Refresh row added to View menu for discoverable directory reload.
        MenuGroup { title: "View", items: vec![item("Toggle View", Id::ViewToggle), item("Change View", Id::ViewCycle), item("Sort", Id::SortCycle), item("Show Hidden Files", Id::ShowHidden), item("Inspector", Id::Inspector), item("Quick Preview", Id::QuickPreview), item("Split View", Id::SplitView), item("Back", Id::Back), item("Forward", Id::Forward), item("Up", Id::Up), item("Refresh", Id::Refresh)] },
        // BL2106: Workflows group appended to the Tools menu.
        MenuGroup { title: "Tools", items: vec![item("Search", Id::Search), item("Location Bar", Id::LocationBar), item("Find Large Files", Id::LargeFiles), item("Find Duplicates", Id::FindDuplicates), item("Disk Usage", Id::DiskUsage), item("Compare", Id::Compare), item("Make Link", Id::MakeLink), item("Ask Sankasi", Id::AskSankasi), item("Compress, encrypt and send", Id::CompressEncryptSend), item("Back up folders", Id::BackupFolders), item("Open encrypted archive", Id::OpenEncryptedArchive)] },
        // BL9841 (design-gap/files-finder-hierarchy): the utility destinations leave the
        // sidebar's everyday places and live in the app menu's Go group, as Finder keeps
        // utilities out of the location sidebar. Each row is a real navigation command
        // (GoOverview, GoRules, GoDuplicates) wired through shortcuts::run.
        MenuGroup { title: "Go", items: vec![item("Overview", Id::GoOverview), item("Automation", Id::GoRules), item("Duplicates", Id::GoDuplicates)] },
    ]
}

/// The menu as the top bar's model (`sankasi-appmenu`): an item is enabled when the window can run its command and, with a window
/// state in hand, when the registry says it can run now (nothing selected: Cut, Copy, Rename are disabled).
pub fn app_menu_model(model: Option<&FileModel>) -> sankasi_appmenu::Model {
    use sankasi_appmenu::{Group, Item};
    let mut groups: Vec<Group> = app_menu()
        .into_iter()
        .map(|g| Group {
            title: g.title.to_string(),
            items: g
                .items
                .into_iter()
                .map(|i| {
                    let runnable = crate::shortcuts::Command::from_id(i.command.id()).is_some();
                    let allowed = model.map(|m| m.command_enabled(i.command).is_ok()).unwrap_or(true);
                    Item { label: i.label.to_string(), command: i.command.id().to_string(), shortcut: i.shortcut, separator: false, enabled: runnable && allowed }
                })
                .collect(),
        })
        .collect();
    // BL3310: inject up to 10 undo entries into the Edit group after the static "Undo" item.
    if let Some(m) = model {
        let entries = m.undo_entries(10);
        if !entries.is_empty() {
            if let Some(edit) = groups.iter_mut().find(|g| g.title == "Edit") {
                // Insert a separator and the undo stack entries right after the first item ("Undo").
                let insert_at = 1;
                edit.items.insert(insert_at, Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false });
                for (idx, label) in entries {
                    edit.items.insert(insert_at + 1 + idx, Item {
                        label,
                        command: format!("undo-at-{}", idx),
                        shortcut: None,
                        separator: false,
                        enabled: true,
                    });
                }
            }
        }
    }
    sankasi_appmenu::Model { groups }
}

/// Hand the menu to the top bar: one file in the runtime folder, written again when it changes.
pub fn publish_app_menu(runtime_dir: &Path) -> std::io::Result<PathBuf> {
    sankasi_appmenu::publish(runtime_dir, "sankasi-files", &app_menu_model(None))
}

/// BL2965: run the commands the top bar's menu sent (one id per line in the pipe) as their shortcuts would; how many ran.
pub fn run_menu_commands(inbox: &mut sankasi_appmenu::Inbox, model: &mut FileModel, content: &mut crate::view::ContentView, toolbar: &mut crate::toolbar::Toolbar) -> usize {
    let mut ran = 0;
    for id in inbox.drain() {
        match crate::shortcuts::Command::from_id(&id) {
            Some(cmd) => {
                crate::shortcuts::run(cmd, model, content, toolbar);
                ran += 1;
            }
            None if id.starts_with("undo-at-") => {
                // BL3310: indexed undo from the Edit menu's stack entries.
                if let Ok(idx) = id.strip_prefix("undo-at-").unwrap_or("").parse::<usize>() {
                    model.undo_at(idx);
                    ran += 1;
                } else {
                    eprintln!("sankasi-files: bad undo index in command: {id}");
                }
            }
            None => eprintln!("sankasi-files: no such menu command: {id}"),
        }
    }
    ran
}

/// Publish again when what is enabled changed with the selection (the top bar re-reads the file when its time changes).
pub fn republish_app_menu(runtime_dir: &Path, model: &FileModel, last: &mut Vec<bool>) {
    let m = app_menu_model(Some(model));
    let flags: Vec<bool> = m.groups.iter().flat_map(|g| g.items.iter().map(|i| i.enabled)).collect();
    if flags != *last {
        *last = flags;
        let _ = sankasi_appmenu::publish(runtime_dir, "sankasi-files", &m);
    }
}

// ---- BL2076: the Trash restore guide ------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreIssue {
    /// The folder the item came from is gone.
    ParentMissing(PathBuf),
    /// The folder is there but cannot be written.
    ParentReadOnly(PathBuf),
    /// Something with the same name is already there.
    NameTaken(PathBuf),
}

impl RestoreIssue {
    pub fn explanation(&self, name: &str) -> String {
        match self {
            RestoreIssue::ParentMissing(p) => format!("\u{201c}{name}\u{201d} cannot go back where it was: the folder {} no longer exists.", p.display()),
            RestoreIssue::ParentReadOnly(p) => format!("\u{201c}{name}\u{201d} cannot go back where it was: you cannot write to {}.", p.display()),
            RestoreIssue::NameTaken(p) => format!("\u{201c}{name}\u{201d} cannot go back where it was: {} already exists.", p.display()),
        }
    }
}

impl FileModel {
    /// BL10062: the full path `trash_path` was deleted from, from its .trashinfo (home Trash or a volume's).
    pub fn trash_original(trash_path: &Path) -> Option<PathBuf> {
        let base = crate::volume_trash::base_of(trash_path).or_else(|| crate::model::trash_files_dir().parent().map(Path::to_path_buf))?;
        let info = base.join("info").join(format!("{}.trashinfo", trash_path.file_name()?.to_string_lossy()));
        crate::model::parse_trashinfo_original_path(&info)
    }

    /// What stands in the way of restoring `trash_path` to where it was deleted from.
    pub fn restore_issue(&self, trash_path: &Path) -> Option<RestoreIssue> {
        let original = Self::trash_original(trash_path)?;
        let parent = original.parent()?.to_path_buf();
        if !parent.is_dir() {
            return Some(RestoreIssue::ParentMissing(parent));
        }
        if !crate::ops::validate(&[], &parent, 0, false).is_ok() {
            return Some(RestoreIssue::ParentReadOnly(parent));
        }
        if original.symlink_metadata().is_ok() {
            return Some(RestoreIssue::NameTaken(original));
        }
        None
    }

    /// Restore `trash_path` into `dest_dir` (Home, or a folder the person chose). The trash entry goes only after success.
    pub fn restore_to(&mut self, trash_path: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
        let name = trash_path.file_name().ok_or("that item has no name")?.to_os_string();
        if !dest_dir.is_dir() {
            return Err(format!("{} is not a folder", dest_dir.display()));
        }
        let mut target = dest_dir.join(&name);
        if target.symlink_metadata().is_ok() {
            target = crate::ops::keep_both_path(&target, &|c| c.symlink_metadata().is_ok());
        }
        crate::safefs::rename_noreplace_path(trash_path, &target).or_else(|_| {
            // another filesystem: copy, check, then remove the trash copy
            crate::safefs::copy_path(trash_path, &target, &mut |_, _| Ok(()))?;
            if !crate::ops::same_content(trash_path, &target).unwrap_or(false) {
                let _ = crate::safefs::remove_path(&target);
                return Err(std::io::Error::other("the copy did not match"));
            }
            crate::safefs::remove_path(trash_path)
        }).map_err(|e| crate::ops::OpError::from_io(&e, &target).human_message())?;
        // the info file goes with it, after the item is safely back
        if let Some(base) = crate::volume_trash::base_of(trash_path).or_else(|| crate::model::trash_files_dir().parent().map(Path::to_path_buf)) {
            let _ = std::fs::remove_file(base.join("info").join(format!("{}.trashinfo", name.to_string_lossy())));
        }
        self.refresh();
        Ok(target)
    }

    /// The guide: why it cannot go back, and the two ways forward.
    pub fn open_restore_guide(&mut self, trash_path: &Path, issue: RestoreIssue) {
        use crate::dialogs::{ActiveDialog, PanelDialog, PanelLine, Tone};
        let name = trash_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_default());
        self.active_dialog = Some(ActiveDialog::Panel(PanelDialog {
            title: "Restore guide".into(),
            lines: vec![
                PanelLine { text: issue.explanation(&name), tone: Tone::Warn, action: None },
                PanelLine { text: "Choose where it should go instead.".into(), tone: Tone::Muted, action: None },
            ],
            footer: vec![
                ("Restore to Home".into(), crate::controls::Act::RestoreGuideHome(trash_path.to_path_buf())),
                ("Choose a folder\u{2026}".into(), crate::controls::Act::RestoreGuideChoose(trash_path.to_path_buf())),
            ],
        }));
        let _ = home;
    }

    /// Restore with the guide: an item that cannot go back is explained instead of failing.
    /// BL10062 (Put Back): what can go back goes back at once (a taken name comes back as "name (2)"); items whose folder is gone
    /// wait in the Put Back sheet (recreate the folder, Home, or a chosen folder); a read-only folder still opens the guide. Nothing of
    /// the selection is dropped (the guide used to stop the whole batch at its first problem).
    pub fn restore_guided(&mut self, items: Vec<PathBuf>) {
        let (mut fine, mut missing, mut read_only) = (Vec::new(), Vec::new(), None);
        for p in items {
            match self.restore_issue(&p) {
                Some(RestoreIssue::ParentMissing(_)) => {
                    let original = Self::trash_original(&p).unwrap_or_default();
                    missing.push((p, original));
                }
                Some(issue @ RestoreIssue::ParentReadOnly(_)) => {
                    if read_only.is_none() {
                        read_only = Some((p, issue));
                    }
                }
                _ => fine.push(p),
            }
        }
        let done = fine.len();
        if done > 0 || (missing.is_empty() && read_only.is_none()) {
            self.restore_many(fine);
        }
        if !missing.is_empty() {
            self.active_dialog = Some(crate::dialogs::ActiveDialog::PutBack(crate::dialogs::PutBackSheet { missing, done }));
        } else if let Some((p, issue)) = read_only {
            self.open_restore_guide(&p, issue);
        }
    }

    /// BL10062: the sheet's Recreate Folder: the missing folders are made again and each item goes back to its own path.
    pub fn put_back_recreate(&mut self) {
        let Some(crate::dialogs::ActiveDialog::PutBack(sheet)) = self.active_dialog.take() else { return };
        for f in sheet.folders() {
            if let Err(e) = std::fs::create_dir_all(&f) {
                self.error_message = Some(format!("Could not recreate {}: {e}", f.display()));
                self.active_dialog = Some(crate::dialogs::ActiveDialog::PutBack(sheet));
                return;
            }
        }
        self.restore_many(sheet.missing.into_iter().map(|(p, _)| p).collect());
    }

    /// BL10062: the sheet's Put Back in Home: the items whose folder is gone go to the home folder instead.
    pub fn put_back_home(&mut self) {
        let Some(crate::dialogs::ActiveDialog::PutBack(sheet)) = self.active_dialog.take() else { return };
        let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_default());
        let (mut ok, mut failed) = (0usize, Vec::new());
        for (p, _) in &sheet.missing {
            match self.restore_to(p, &home) {
                Ok(_) => ok += 1,
                Err(e) => failed.push(e),
            }
        }
        if failed.is_empty() {
            self.op_notice = Some(format!("Put {ok} item{} back in your home folder.", if ok == 1 { "" } else { "s" }));
        } else {
            self.error_message = Some(format!("{} could not be put back: {}", failed.len(), failed[0]));
        }
    }

    pub fn restore_guide_home(&mut self, trash_path: &Path) {
        let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_default());
        match self.restore_to(trash_path, &home) {
            Ok(p) => {
                self.active_dialog = None;
                self.op_notice = Some(format!("Restored to {}.", p.display()));
            }
            Err(e) => self.error_message = Some(e),
        }
    }

    /// "Choose a folder": the path field opens for the folder; Enter on it restores there.
    pub fn restore_guide_choose(&mut self, trash_path: &Path) {
        self.restore_pending = Some(trash_path.to_path_buf());
        self.active_dialog = None;
        self.activate_path_edit();
        self.op_notice = Some("Type the folder to restore into and press Enter.".into());
    }

    /// Enter in the path field while a restore waits for its folder.
    pub fn finish_restore_choice(&mut self, folder: &Path) -> bool {
        let Some(item) = self.restore_pending.take() else { return false };
        match self.restore_to(&item, folder) {
            Ok(p) => self.op_notice = Some(format!("Restored to {}.", p.display())),
            Err(e) => {
                self.error_message = Some(e);
                self.restore_pending = Some(item);
            }
        }
        true
    }
}

// ---- BL2077: This computer ----------------------------------------------------------------------------------------------

/// The `This computer` group: the system volume first, then internal drives and devices, as (label, mount point).
pub fn this_computer(drives: &[crate::drives::Drive]) -> Vec<(String, PathBuf)> {
    let mut v = vec![("System".to_string(), PathBuf::from("/"))];
    v.extend(drives.iter().filter(|d| d.mount_point != Path::new("/")).map(|d| (d.label.clone(), d.mount_point.clone())));
    v
}

// ---- BL2078: work profiles ----------------------------------------------------------------------------------------------

pub mod profiles {
    use crate::model::{FileModel, SortKey};
    use serde::{Deserialize, Serialize};
    use std::path::{Path, PathBuf};

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct ProfileTab {
        pub path: PathBuf,
        pub sort: String,
        pub reversed: bool,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Profile {
        pub name: String,
        pub tabs: Vec<ProfileTab>,
        pub active: usize,
        /// The pinned places (Quick access) of this profile.
        pub pinned: Vec<PathBuf>,
    }

    fn file() -> PathBuf {
        let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
        base.join("sankasi/files/profiles.json")
    }

    pub fn load() -> Vec<Profile> {
        std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn store(p: &[Profile]) -> std::io::Result<()> {
        let f = file();
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(f, serde_json::to_string_pretty(p).unwrap_or_default())
    }

    fn key_name(k: SortKey) -> &'static str {
        match k { SortKey::Name => "name", SortKey::Date => "date", SortKey::Size => "size", SortKey::Type => "type" }
    }

    fn key_from(s: &str) -> SortKey {
        match s { "date" => SortKey::Date, "size" => SortKey::Size, "type" => SortKey::Type, _ => SortKey::Name }
    }

    impl FileModel {
        pub fn profile_names(&self) -> Vec<String> {
            load().into_iter().map(|p| p.name).collect()
        }

        /// Save the open tabs, their sort orders and the pinned places under `name` (replacing a profile of that name).
        pub fn save_profile(&mut self, name: &str) -> Result<(), String> {
            if name.trim().is_empty() {
                return Err("A profile needs a name.".into());
            }
            let tabs = self.tab_snapshot().into_iter().map(|(path, sort, reversed, _vm)| ProfileTab { path, sort: key_name(sort).into(), reversed }).collect();
            let p = Profile { name: name.trim().to_string(), tabs, active: self.active_tab_index(), pinned: crate::quick_access::load() };
            let mut all = load();
            all.retain(|x| x.name != p.name);
            all.push(p);
            store(&all).map_err(|e| e.to_string())
        }

        pub fn delete_profile(&mut self, name: &str) -> bool {
            let mut all = load();
            let before = all.len();
            all.retain(|p| p.name != name);
            let gone = all.len() != before;
            if gone {
                let _ = store(&all);
            }
            gone
        }

        /// Switch to a profile: its tabs, their sorts and its pinned places replace what is open. A folder that is no longer
        /// there opens as unavailable; nothing crashes.
        pub fn switch_profile(&mut self, name: &str) -> Result<(), String> {
            let p = load().into_iter().find(|p| p.name == name).ok_or_else(|| format!("There is no profile called {name}."))?;
            if p.tabs.is_empty() {
                return Err("That profile has no tabs.".into());
            }
            let tabs: Vec<(PathBuf, SortKey, bool, String)> = p.tabs.iter().map(|t| (t.path.clone(), key_from(&t.sort), t.reversed, "list".into())).collect();
            self.restore_tab_snapshots(&tabs, p.active);
            crate::quick_access::replace(&p.pinned);
            self.quick_dirty = true;
            Ok(())
        }
    }
}

// ---- BL2080: explicit cross-pane transfers ----------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    Copy,
    Move,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropPlan {
    pub action: DropAction,
    /// The visible hint beside the pointer.
    pub hint: String,
}

fn device_of(p: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| m.dev())
}

/// What a drag from one pane to the other does. Between different filesystems the default is Copy (a move there is copy and
/// delete, which must be asked for with the modifier); inside one filesystem the default stays Move.
pub fn cross_pane_drop(from_dir: &Path, to_dir: &Path, move_modifier: bool) -> DropPlan {
    let across = device_of(from_dir) != device_of(to_dir);
    let action = if across { if move_modifier { DropAction::Move } else { DropAction::Copy } } else if move_modifier { DropAction::Copy } else { DropAction::Move };
    let hint = match (across, action) {
        (true, DropAction::Copy) => "Copy \u{b7} hold Shift to move".to_string(),
        (true, DropAction::Move) => "Move (copy, then delete the original) \u{b7} release Shift to copy".to_string(),
        (false, DropAction::Move) => "Move \u{b7} hold Ctrl to copy".to_string(),
        (false, DropAction::Copy) => "Copy \u{b7} release Ctrl to move".to_string(),
    };
    DropPlan { action, hint }
}

impl FileModel {
    /// A drag released over the other pane: the plan above, then the same operation the Copy > and Move > buttons run.
    pub fn drop_on_other_pane(&mut self, move_modifier: bool) -> Result<(DropPlan, usize), String> {
        let (src, dst) = if self.focused_pane() == 0 { (self.current_path_str().to_string(), self.split_path().map(|p| p.to_path_buf())) } else { (self.split_path().map(|p| p.display().to_string()).unwrap_or_default(), Some(PathBuf::from(self.current_path_str()))) };
        let dst = dst.ok_or("Split view is not active")?;
        let plan = cross_pane_drop(Path::new(&src), &dst, move_modifier);
        let n = self.transfer_to_other_pane(plan.action == DropAction::Copy)?;
        Ok((plan, n))
    }
}
