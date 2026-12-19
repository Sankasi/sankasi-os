//! BL1766: one command registry. Every action Files can do (menu items, shortcuts, the context menu, toolbar buttons) is a
//! command here with a stable id, a title, a shortcut, an enabled predicate over the selection and, for operations, an undo
//! plan. The menus, the toolbar and the key dispatcher all read this table, so they cannot disagree: whether Copy is
//! available is decided in one place, and the same chord that the table lists is the one that runs it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::controls::Act;
use crate::model::FileModel;
use crate::shortcuts::{Chord, Command as Bound};
use crate::view::ContextAction;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Open,
    OpenWith,
    Copy,
    Cut,
    Paste,
    Rename,
    MoveToTrash,
    DeletePermanently,
    Properties,
    /// BL2632: the Files Preferences sheet.
    Preferences,
    NewFolder,
    SelectAll,
    Undo,
    Compress,
    Extract,
    ToggleStar,
    CopyPath,
    OpenTerminal,
    EmptyTrash,
    RenameBookmark,
    RemoveBookmark,
    Compare,
    MakeLink,
    AdvancedInfo,
    DiskUsage,
    LargeFiles,
    FindDuplicates,
    AskSankasi,
    MakeOffline,
    FreeUpSpace,
    ExtensionAction,
    Back,
    Forward,
    Up,
    Search,
    LocationBar,
    ViewToggle,
    ViewColumns,
    ViewCycle,
    SortCycle,
    NewTab,
    SplitView,
    ShowHidden,
    Inspector,
    QuickPreview,
    /// BL1908: pin a folder to the sidebar's Quick access group, or unpin it.
    AddQuickAccess,
    RemoveQuickAccess,
    /// BL1916 / BL1917: Find similar images in a folder; browse a folder as administrator.
    FindSimilarImages,
    BrowseAsRoot,
    /// BL2106: open the Compress-Encrypt-Send prompt (target, passphrase).
    CompressEncryptSend,
    /// BL2106: open the Backup-with-Retention prompt (sources, dest, retention).
    BackupFolders,
    /// BL2106: open an encrypted archive for decryption.
    OpenEncryptedArchive,
    /// BL9319: upload files via overflow menu at narrow widths.
    Upload,
    /// BL9621: refresh the current directory listing, preserving selection by file ID.
    Refresh,
    /// BL9841: the app menu's Go group: navigate to the utility destinations.
    GoOverview,
    GoRules,
    GoDuplicates,
    /// BL10061: Rename N Items... (the batch rename sheet for the selection).
    RenameItems,
    /// BL10062: Put Back (the Trash's selection goes back where it came from).
    PutBack,
}

impl Id {
    pub const ALL: [Id; 59] = [
        Id::Open, Id::OpenWith, Id::Copy, Id::Cut, Id::Paste, Id::Rename, Id::MoveToTrash, Id::DeletePermanently, Id::Properties, Id::Preferences,
        Id::NewFolder, Id::SelectAll, Id::Undo, Id::Compress, Id::Extract, Id::ToggleStar, Id::CopyPath, Id::OpenTerminal,
        Id::EmptyTrash, Id::RenameBookmark, Id::RemoveBookmark, Id::Compare, Id::MakeLink, Id::AdvancedInfo, Id::DiskUsage,
        Id::LargeFiles, Id::FindDuplicates, Id::AskSankasi, Id::MakeOffline, Id::FreeUpSpace, Id::ExtensionAction, Id::Back, Id::Forward, Id::Up, Id::Search, Id::LocationBar, Id::ViewToggle, Id::ViewColumns, Id::ViewCycle,
        Id::SortCycle, Id::NewTab, Id::SplitView, Id::ShowHidden, Id::Inspector, Id::QuickPreview, Id::AddQuickAccess,
        Id::RemoveQuickAccess, Id::FindSimilarImages, Id::BrowseAsRoot, Id::Refresh,
        // BL2106: workflow commands in the Tools menu.
        Id::CompressEncryptSend, Id::BackupFolders, Id::OpenEncryptedArchive,
        // BL5290: the overflow menu's Upload command is part of the registry too; leaving it out
        // made Id::ALL miss a variant and its id() unreachable from the context-menu path.
        Id::Upload,
        // BL9841: the Go group's navigation commands.
        Id::GoOverview, Id::GoRules, Id::GoDuplicates,
        // BL10061, BL10062
        Id::RenameItems, Id::PutBack,
    ];

    /// The stable id (the shortcut config file and assistive tech use it).
    pub fn id(self) -> &'static str {
        if let Some(b) = self.bound() {
            return b.id();
        }
        match self {
            Id::OpenWith => "open-with",
            Id::RenameItems => "rename-items",
            Id::PutBack => "put-back",
            Id::Compress => "compress",
            Id::ToggleStar => "toggle-star",
            Id::CopyPath => "copy-path",
            Id::EmptyTrash => "empty-trash",
            Id::RenameBookmark => "rename-bookmark",
            Id::RemoveBookmark => "remove-bookmark",
            Id::ViewToggle => "view-toggle",
            Id::ViewColumns => "view-columns",
            Id::ViewCycle => "view-cycle",
            Id::SortCycle => "sort-cycle",
            Id::AddQuickAccess => "add-quick-access",
            Id::RemoveQuickAccess => "remove-quick-access",
            Id::ExtensionAction => "extension-action",
            Id::MakeOffline => "make-offline",
            Id::FreeUpSpace => "free-up-space",
            Id::FindSimilarImages => "find-similar-images",
            Id::BrowseAsRoot => "browse-as-root",
            // BL5290: Upload has no chord (overflow menu only), so it needs its own id arm;
            // without it the context-menu path reached unreachable!() and killed the process.
            Id::Upload => "upload",
            // BL9841: Go group navigation ids.
            Id::GoOverview => "go-overview",
            Id::GoRules => "go-rules",
            Id::GoDuplicates => "go-duplicates",
            // BL2106: workflow command ids.
            Id::CompressEncryptSend => "compress-encrypt-send",
            Id::BackupFolders => "backup-folders",
            Id::OpenEncryptedArchive => "open-encrypted-archive",
            _ => unreachable!("bound commands returned above"),
        }
    }

    /// The command of the shortcut table that carries this command's chord, if it has one.
    pub fn bound(self) -> Option<Bound> {
        Some(match self {
            Id::Open => Bound::Open,
            Id::Copy => Bound::Copy,
            Id::Cut => Bound::Cut,
            Id::Paste => Bound::Paste,
            Id::Rename => Bound::Rename,
            Id::MoveToTrash => Bound::MoveToTrash,
            Id::DeletePermanently => Bound::DeletePermanently,
            Id::Properties => Bound::AdvancedProperties,
            Id::Preferences => Bound::Preferences,
            Id::NewFolder => Bound::NewFolder,
            Id::SelectAll => Bound::SelectAll,
            Id::Undo => Bound::Undo,
            Id::Extract => Bound::Extract,
            Id::OpenTerminal => Bound::OpenTerminal,
            Id::Compare => Bound::Compare,
            Id::MakeLink => Bound::MakeLink,
            Id::AdvancedInfo => Bound::AdvancedInfo,
            Id::DiskUsage => Bound::DiskUsage,
            Id::LargeFiles => Bound::LargeFiles,
            Id::FindDuplicates => Bound::FindDuplicates,
            Id::AskSankasi => Bound::AskSankasi,
            Id::Back => Bound::Back,
            Id::Forward => Bound::Forward,
            Id::Up => Bound::Up,
            Id::Search => Bound::Search,
            Id::LocationBar => Bound::LocationBar,
            Id::NewTab => Bound::NewTab,
            Id::SplitView => Bound::SplitView,
            Id::ShowHidden => Bound::ShowHidden,
            Id::Inspector => Bound::Inspector,
            Id::QuickPreview => Bound::QuickPreview,
            // BL5290: BL9621 wired Refresh (F5) into the shortcut table but not into bound(), so
            // Id::Refresh had neither a chord nor an id() arm: publishing the app menu at startup
            // (batch4::publish_app_menu -> Id::id()) hit unreachable!() and the window never mapped.
            Id::Refresh => Bound::Refresh,
            // BL9841: the Go group's navigation commands are bound in the shortcut table.
            Id::GoOverview => Bound::GoOverview,
            Id::GoRules => Bound::GoRules,
            Id::GoDuplicates => Bound::GoDuplicates,
            _ => return None,
        })
    }

    pub fn from_bound(b: Bound) -> Id {
        // BL2633: Ctrl+I is a second chord of the Properties command (Alt+Enter is the first)
        if b == Bound::Properties {
            return Id::Properties;
        }
        Id::ALL.into_iter().find(|i| i.bound() == Some(b)).expect("every bound command is in the registry")
    }

    pub fn title(self) -> &'static str {
        match self {
            Id::Open => "Open",
            Id::OpenWith => "Open With\u{2026}",
            Id::Copy => "Copy",
            Id::Cut => "Cut",
            Id::Paste => "Paste",
            Id::Rename => "Rename",
            Id::RenameItems => "Rename Items\u{2026}",
            Id::PutBack => "Put Back",
            Id::MoveToTrash => "Move to Trash",
            Id::DeletePermanently => "Delete Permanently",
            Id::Properties => "Properties",
            Id::Preferences => "Preferences\u{2026}",
            Id::NewFolder => "New Folder",
            Id::SelectAll => "Select All",
            Id::Undo => "Undo",
            Id::Compress => "Compress",
            Id::Extract => "Extract",
            Id::ToggleStar => "Add to Starred",
            Id::CopyPath => "Copy Path",
            Id::OpenTerminal => "New Terminal at Folder",
            Id::EmptyTrash => "Empty Trash",
            Id::RenameBookmark => "Rename Bookmark",
            Id::RemoveBookmark => "Remove Bookmark",
            Id::Compare => "Compare",
            Id::MakeLink => "Make Link",
            Id::AdvancedInfo => "Advanced Properties",
            Id::DiskUsage => "Disk Usage",
            Id::LargeFiles => "Find Large Files",
            Id::FindDuplicates => "Find Duplicates",
            Id::AskSankasi => "Ask Sankasi",
            Id::ExtensionAction => "Extension Action",
            Id::MakeOffline => "Make Available Offline",
            Id::FreeUpSpace => "Free Up Space",
            Id::Back => "Back",
            Id::Forward => "Forward",
            Id::Up => "Up",
            Id::Search => "Search",
            Id::LocationBar => "Location Bar",
            Id::ViewToggle => "Toggle View",
            Id::ViewColumns => "Column View",
            Id::ViewCycle => "Change View",
            Id::SortCycle => "Sort",
            Id::NewTab => "New Tab",
            Id::SplitView => "Split View",
            Id::ShowHidden => "Show Hidden Files",
            Id::Inspector => "Inspector",
            Id::QuickPreview => "Quick Preview",
            Id::AddQuickAccess => "Add to Quick access",
            Id::RemoveQuickAccess => "Remove from Quick access",
            Id::FindSimilarImages => "Find similar images\u{2026}",
            Id::BrowseAsRoot => "Browse as administrator\u{2026}",
            // BL2106: workflow commands in the Tools menu.
            Id::CompressEncryptSend => "Compress, encrypt and send\u{2026}",
            Id::BackupFolders => "Back up folders\u{2026}",
            Id::OpenEncryptedArchive => "Open encrypted archive\u{2026}",
            Id::Upload => "Upload files",
            // BL9841: Go group titles.
            Id::GoOverview => "Overview",
            Id::GoRules => "Automation",
            Id::GoDuplicates => "Duplicates",
            // BL9621: refresh the current directory listing.
            Id::Refresh => "Refresh",
        }
    }

    /// The chord in effect (defaults plus the person's own bindings), if the command has one.
    pub fn chord(self) -> Option<Chord> {
        crate::shortcuts::table().chord_of(self.bound()?)
    }

    /// Whether the command can run now, over `f`; Err is the reason.
    pub fn enabled(self, f: &Facts) -> Result<(), &'static str> {
        const SELECT: &str = "Select an item first";
        const ONE: &str = "Select exactly one item";
        let need = |ok: bool, why: &'static str| if ok { Ok(()) } else { Err(why) };
        match self {
            Id::RenameItems => need(f.count >= 2, "Select two or more items to rename together"),
            Id::PutBack => need(f.count >= 1, "Select the items in the Trash to put back"),
            Id::Open | Id::Rename | Id::AdvancedInfo => need(f.count == 1, if f.count == 0 { SELECT } else { ONE }),
            Id::OpenWith => need(f.count == 1 && f.dirs == 0, if f.count == 0 { SELECT } else { "Open With needs one file" }),
            Id::Copy | Id::Cut | Id::MoveToTrash | Id::DeletePermanently | Id::Properties | Id::Compress | Id::ToggleStar | Id::MakeLink | Id::MakeOffline | Id::FreeUpSpace | Id::ExtensionAction => need(f.count >= 1, SELECT),
            Id::Paste => need(f.clipboard, "Nothing to paste: copy or cut something first"),
            Id::SelectAll => need(f.entries > 0, "This folder is empty"),
            Id::Undo => need(f.can_undo, "Nothing to undo"),
            // a non-archive is told so by the extractor itself (an error dialog), as before
            Id::Extract => need(f.count == 1, if f.count == 0 { SELECT } else { ONE }),
            Id::FindSimilarImages | Id::BrowseAsRoot => need(f.count == 1 && f.dirs == 1, "Select one folder"),
            // BL9623: Quick Preview previews one file's content; with no file (or a folder) selected there is nothing to
            // show, so the View menu's item is greyed instead of doing nothing when chosen.
            Id::QuickPreview => need(f.count >= 1 && f.dirs == 0, "Select one file to preview"),
            Id::AddQuickAccess => need(f.count == 1 && f.dirs == 1, "Select one folder to add to Quick access"),
            Id::Compare => need(f.count == 2 && f.dirs == 0, "Select two files, then choose Compare"),
            // BL2106: workflow enable rules.
            Id::CompressEncryptSend => need(f.count >= 1, SELECT),
            Id::BackupFolders => need(f.count >= 1 && f.dirs >= 1, "Select at least one folder to back up"),
            Id::OpenEncryptedArchive => need(f.count == 1 && f.dirs == 0, "Select one encrypted archive file"),
            _ => Ok(()),
        }
    }
}

/// What the selection and the window look like, for the enabled predicates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub count: usize,
    pub dirs: usize,
    pub entries: usize,
    pub clipboard: bool,
    pub can_undo: bool,
    pub archive: bool,
}

impl Facts {
    pub fn of(model: &FileModel) -> Facts {
        let picked = model.selected_entries();
        Facts {
            count: picked.len(),
            dirs: picked.iter().filter(|e| e.is_dir).count(),
            entries: model.entries().len(),
            clipboard: !model.clipboard_paths().is_empty(),
            can_undo: model.can_undo(),
            archive: picked.len() == 1 && FileModel::archive_format(&picked[0].path).is_some(),
        }
    }
}

/// The command a context-menu action is.
pub fn for_context(a: ContextAction) -> Id {
    match a {
        ContextAction::RenameBookmark => Id::RenameBookmark,
        ContextAction::RemoveBookmark => Id::RemoveBookmark,
        ContextAction::Open => Id::Open,
        ContextAction::OpenWith => Id::OpenWith,
        ContextAction::Rename => Id::Rename,
        ContextAction::RenameItems => Id::RenameItems,
        ContextAction::PutBack => Id::PutBack,
        ContextAction::Copy => Id::Copy,
        ContextAction::Cut => Id::Cut,
        ContextAction::MoveToTrash => Id::MoveToTrash,
        ContextAction::DeletePermanently => Id::DeletePermanently,
        ContextAction::Extension(_) => Id::ExtensionAction,
        // BL9463 (astra53/files-favourite-reordering): move up/down map to the same
 // command as RemoveQuickAccess since they all operate on quick access rows.
 ContextAction::MoveQuickAccessUp | ContextAction::MoveQuickAccessDown => Id::RemoveBookmark,
 ContextAction::MakeAvailableOffline => Id::MakeOffline,
 ContextAction::FreeUpSpace => Id::FreeUpSpace,
        ContextAction::Compress => Id::Compress,
        ContextAction::Extract => Id::Extract,
        ContextAction::ToggleStar => Id::ToggleStar,
        ContextAction::Properties => Id::Properties,
        ContextAction::OpenTerminalHere => Id::OpenTerminal,
        ContextAction::CopyPath => Id::CopyPath,
        ContextAction::EmptyTrash => Id::EmptyTrash,
        ContextAction::AddQuickAccess => Id::AddQuickAccess,
        ContextAction::RemoveQuickAccess => Id::RemoveQuickAccess,
        ContextAction::FindSimilarImages => Id::FindSimilarImages,
        ContextAction::BrowseAsRoot => Id::BrowseAsRoot,
 ContextAction::OpenWithApp(_) => Id::OpenWith,
 ContextAction::SetDefaultApp(_) => Id::OpenWith,
 ContextAction::ChooseAnotherApp => Id::OpenWith,
 // BL5185: overflow menu actions map to their toolbar equivalents.
 ContextAction::SortCycle => Id::SortCycle,
 // BL9579 (astra57/files-toolbar-overflow-order): view/sort overflow
 // menu View item maps to the ViewToggle command.
 ContextAction::ViewToggle => Id::ViewToggle,
 ContextAction::CreateNewFolder => Id::NewFolder,
        // BL9319: overflow menu Upload item maps to Upload command.
        ContextAction::UploadFiles => Id::Upload,
        // BL9707 (pc5audit/files-directory-size): Calculate Size opens
        // Properties with the recursive size worker — same command as
        // Properties since the dispatch layer triggers the calculation.
        ContextAction::CalculateSize => Id::Properties,
        ContextAction::QuickLook => Id::QuickPreview,
    }
}

/// The command a toolbar or tab-strip control is, or None for a control that is a place rather than an action (a breadcrumb
/// segment, a sidebar place, a drive, a tab, a chip, a dialog button).
pub fn for_act(a: &Act) -> Option<Id> {
    Some(match a {
        Act::Back => Id::Back,
        Act::Forward => Id::Forward,
        Act::Up | Act::ArchiveParent => Id::Up,
        Act::PathEdit | Act::ChooseFolder => Id::LocationBar,
        Act::Search => Id::Search,
        Act::NewFolder => Id::NewFolder,
        Act::ViewToggle => Id::ViewToggle,
        Act::ViewColumns => Id::ViewColumns,
        Act::ViewCycle => Id::ViewCycle,
        Act::SortCycle => Id::SortCycle,
        Act::TabNew => Id::NewTab,
        _ => return None,
    })
}

impl FileModel {
    /// Whether `id` can run now.
    pub fn command_enabled(&self, id: Id) -> Result<(), &'static str> {
        id.enabled(&Facts::of(self))
    }
}

// ---- undo plans ---------------------------------------------------------------------------------------------------------

/// What undoing an operation does: each step moves or removes exactly what the operation put in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoStep {
    /// Put `from` (where it ended up) back at `to` (where it came from).
    MoveBack { from: PathBuf, to: PathBuf },
    /// A copy or a new item: remove what was created.
    Remove { path: PathBuf },
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct UndoPlan {
    pub steps: Vec<UndoStep>,
}

/// The undo plan of a finished operation.
pub fn undo_plan(op: &crate::ops::FileOperation) -> UndoPlan {
    use crate::ops::OpKind;
    let pairs = op.placed_pairs();
    let steps = pairs
        .into_iter()
        .rev()
        .map(|(source, dest)| match op.kind {
            OpKind::Move | OpKind::Rename | OpKind::Restore | OpKind::Delete => UndoStep::MoveBack { from: dest, to: source },
            OpKind::Copy | OpKind::Import => UndoStep::Remove { path: dest },
        })
        .collect();
    UndoPlan { steps }
}

impl UndoPlan {
    /// Run the plan. Nothing is overwritten: a step whose destination is taken fails and the rest still run.
    pub fn apply(&self) -> Result<(), Vec<String>> {
        let mut failures = Vec::new();
        for s in &self.steps {
            let r = match s {
                UndoStep::MoveBack { from, to } => crate::safefs::rename_noreplace_path(from, to),
                UndoStep::Remove { path } => crate::safefs::remove_path(path),
            };
            if let Err(e) = r {
                failures.push(format!("{}", e));
            }
        }
        if failures.is_empty() { Ok(()) } else { Err(failures) }
    }
}
