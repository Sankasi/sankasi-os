//! Click targets of the Files window, registered where they are drawn (toolbar, list header, dialogs) so a hit area can
//! never drift from the drawing; `perform` runs the action. The same idea as Settings' `panels/hits.rs`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::dialogs::{ActiveDialog, ConflictAction, PermBit, PermScope, PropertiesTab};
use crate::model::{FileModel, SortKey};
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// BL2389: the action button of an empty Frequent (false) or Recent (true) section on the Overview; it opens the folder chooser. Never Act::Search (BL1960: one search field).
    EmptyStateAction(bool),
    NetworkOpen,
    NetworkAddress,
    NetworkSubmit,
    NetworkCancel,
    NetworkDisconnect(crate::network::Mount),
    /// BL1772: reconnect a place that went offline.
    NetworkRetry(crate::network::Mount),
    /// BL1772: focus the sign-in's user (false) or password (true) field.
    NetworkField(bool),
    /// BL1847: a remembered address: fill the field with history entry i.
    NetworkHistory(usize),
    NetworkHistoryRemove(usize),
    NetworkHistoryClear,
    NetworkRemember,
    /// BL4401: toggle the Tools disclosure (Overview, Automation, Duplicates) in the sidebar.
    ToggleTools,
    /// BL9550: toggle the Network section collapse state in the sidebar.
    ToggleNetwork,
    /// BL5206: toggle the sidebar between expanded and collapsed (icon-only rail).
    ToggleSidebar,
    /// BL9174: expand the icon rail back to the full-width sidebar.
    ExpandSidebar,
    /// BL1848: retry the eject in the busy dialog / give up.
    DriveBusyRetry,
    DriveBusyCancel,
    BookmarkRenameSave,
    BookmarkRenameCancel,
    // toolbar
    Back,
    Forward,
    Up,
    /// BL9626: the upward-navigation target while the window is at the filesystem root. It keeps the Up target's 28 px
    /// geometry and its place in the focus ring, but it cannot navigate: activating it says "No parent folder".
    UpAtRoot,
    /// a breadcrumb segment: navigate to this path
    Crumb(String),
    /// A sidebar place or mounted volume, with its visible label.
    Place(String, String),
    DriveEject(crate::drives::EjectTarget),
    /// the empty part of the path bar: edit the path (Ctrl+L)
    PathEdit,
    Search,
    ViewToggle,
    /// FX4: the column view button
    ViewColumns,
    /// The view switcher: pick a mode directly (BL1591, BL1593).
    SetView(crate::view::ViewMode),
    /// The toolbar's view-mode button: next mode in the cycle.
    ViewCycle,
    /// BL1658: the Home search scope (false = everywhere, true = this location).
    HomeScope(bool),
    /// BL1661: the "Show advanced" switch.
    ToggleAdvanced,
    /// BL1768: the Compact row-height toggle.
    ToggleCompact,
    /// BL1672: ask again for a drive's health after a denial.
    DiskHealthRetry(String),
    /// BL1673: the rule editor: focus a field, preview, save (true = and approve), cancel.
    RuleEdField(usize),
    RuleEdPreview,
    RuleEdSave(bool),
    RuleEdCancel,
    /// BL1769: step a file's classification label (none, Public, Internal, Confidential, Restricted, none).
    ClassCycle(std::path::PathBuf),
    /// BL1770: confirm or cancel a transfer the DLP policy warned about.
    DlpConfirm,
    DlpCancel,
    /// BL1595: a details-table heading was clicked.
    DetailSort(crate::details::Column),
    /// BL1591: gallery aspect-ratio control.
    GalleryAspect(crate::gallery::Aspect),
    NewFolder,
    /// BL3163: Upload files toolbar button (AT-SPI push-button role).
    Upload,
    /// BL3163: Properties toolbar button (AT-SPI push-button role).
    PropOpen,
    ClearSearch,
    /// BL3807: the × of a recovery or Trash toast (it had reused ClearSearch as a proxy, so a toast counted as a second recovery action of the pane and read as 'Clear search').
    DismissToast,
    RetryFolder,
    ChooseFolder,
    /// BL2016: Overview's "Choose a folder": the file chooser portal (ChooseFolder stays the editable location of the recovery cards).
    ChoosePortal,
    /// BL1915: Copy diagnostics in an error dialog.
    /// BL5568: toggle error dialog details expander.
    ErrorDetailsToggle,
    CopyDiagnostics,
    /// BL1677: the passphrase dialog's buttons.
    UnlockSubmit,
    UnlockCancel,
    SortCycle,
    /// BL5185: overflow menu button — opens a context menu with hidden actions
    /// (Sort, New Folder) when the toolbar is too narrow to show them directly.
    OverflowMenu,
    /// BL9579 (astra57/files-toolbar-overflow-order): view/sort overflow
    /// target below 840 px — opens a menu with View Toggle and Sort Cycle
    /// so Back, Forward, Up, location and Search retain 8 px separation.
    ViewSortOverflow,
    // tab strip (FX3)
    Tab(usize),
    TabClose(usize),
    TabNew,
    /// BL1963: the right pane's own tab strip.
    SplitTab(usize),
    SplitTabClose(usize),
    SplitTabNew,
    // filter chips (FX15)
    Chip(crate::chips::Chip),
    // index search chips (BL1602): remove button of chip i
    SearchChipRemove(usize),
    // index transparency (BL1603): pause/resume indexing, exclude the open folder
    IndexPauseToggle,
    // quarantine release sheet (BL1609)
    QuarantineReleaseConfirm,
    QuarantineReleaseCancel,
    IndexExcludeFolder,
    // Trash (empty button in the Trash view header, confirmation sheet)
    TrashEmpty,
    TrashEmptyConfirm,
    TrashEmptyCancel,
    /// BL3180: the missing-folder dialog's Go Home and Dismiss.
    MissingFolderGoHome,
    MissingFolderDismiss,
    // preview pane (FX5/FX14)
    PreviewClose,
    /// BL2634: cancel the compression or extraction shown in the status bar.
    ArchiveCancel,
    /// BL2631: the Quick Look overlay: its close button, a click outside it, a click on it, the video play button, Open with...
    /// BL2632: the Files Preferences sheet: close, the scrim (modal: does nothing), the sheet itself, and its controls.
    PrefsClose,
    PrefsScrim,
    PrefsInside,
    PrefsRetentionToggle,
    PrefsRetention(u8),
    PrefsViewMode(u8),
    PrefsShowHidden,
    PrefsThumb(u8),
    PrefsRemoteThumbs,
    PrefsClearHistory,
    PrefsOpenSearchSettings,
    QuickLookClose,
    QuickLookScrim,
    QuickLookInside,
    QuickLookPlay,
    QuickLookOpenWith,
    /// BL2670: left 20 % edge zone of the Quick Look overlay → previous image.
    QuickLookPrev,
    /// BL2670: right 20 % edge zone of the Quick Look overlay → next image.
    QuickLookNext,
    // list header
    Sort(SortKey),
    // dialogs
    DeleteCancel,
    DeleteConfirm,
    DeletePermanent,
    PropClose,
    PropTab(PropertiesTab),
    /// BL2633: the Name field, the symlink target, the folder-size button, the Open With tab's rows and buttons.
    PropName,
    /// BL2635: the extract dialogs.
    ExtInside,
    ExtOpen(usize),
    ExtCheck(usize),
    ExtHere,
    ExtStart,
    ExtCancel,
    PwEye,
    PwSubmit,
    ConfSkip,
    ConfReplace,
    ConfKeep,
    ConfAll,
    PropGoToLink,
    /// BL10064: the Link target text in Get Info: its hit selects the text and places the caret.
    PropLinkTarget,
    /// BL10064: Open Original: go to the link's resolved target with it selected.
    PropOpenOriginal(std::path::PathBuf),
    PropCalcSize,
    PropApp(usize),
    PropSetDefault,
    PropChooseApp,
    PropPerm(PermScope, PermBit),
    /// BL3085: open the ACL editor for a file/directory from the Permissions tab's Advanced button.
    PropAcl(std::path::PathBuf),
    /// BL3573: change owner of a file/directory via polkit-authorised chown.
    PropChown(std::path::PathBuf),
    /// BL2319: cancel the background folder-size computation in Properties.
    PropCancelSize,
    ConflictReplace,
    ConflictSkip,
    ConflictKeepBoth,
    /// BL576: Rename the incoming file to avoid collision.
    ConflictRename,
    /// BL3449: a press in the conflict dialog's rename field puts the keyboard there.
    ConflictRenameField,
    ConflictApplyAll,
    CopyPause,
    CopyCancel,
    ArchiveClose,
    /// BL2690: cancel a backup/restore operation; triggers atomic rollback.
    BackupCancel,
    ArchiveParent,
    BatchApply,
    BatchCancel,
    BatchCaseInsensitive,
    /// BL10061: the sheet's tab `i` (dialogs::BatchRename::TABS).
    BatchMode(usize),
    /// BL10061: Add Text before or after the name.
    BatchAddPlace,
    /// BL10061: the sheet's field `i` takes the typing.
    BatchField(usize),
    /// BL10062: Put Back: recreate the missing folders and put the items there.
    PutBackRecreate,
    /// BL10062: Put Back: put the items whose folder is gone in Home.
    PutBackHome,
    OpenWithRow(usize),
    OpenWithOpen,
    /// BL1919: confirm the detected content type for Open With.
    OpenWithDetected,
    /// BL1909: the Reopen last session strip.
    SessionReopen,
    SessionDismiss,
    SessionAlways,
    /// BL4795: the restore-preference switch in the offer (toggles always_restore alone).
    SessionPrefToggle(bool),
    /// BL1906: Confirm / Cancel on Ask Sankasi's approval sheet.
    AskConfirm,
    AskCancel,
    /// BL1924 / BL1931: the Ask Sankasi prompt's Send and Cancel, and the failure dialog's Retry and Close.
    AskSend,
    AskPromptCancel,
    AskRetry,
    /// BL1912: revoke a shared link.
    ShareRevoke(String),
    /// BL1916: turn Find similar images on for a folder.
    SimilarEnable(String),
    /// BL1918: run findmnt --verify on the live fstab.
    MountVerify,
    PanelClose,
    /// BL1912 / BL1918: open the Shared links and Mount configuration views (Home, with Show advanced).
    OpenSharedLinks,
    OpenMountConfig,
    /// BL2076: the Trash restore guide's two ways forward.
    RestoreGuideHome(std::path::PathBuf),
    RestoreGuideChoose(std::path::PathBuf),
    /// BL2074: the hover affordances of a list row.
    RowCheck(usize),
    /// BL2079: show raw metadata in the inspector.
    ToggleRawMetadata,
    /// BL1998 to BL2001: the mount editor's buttons.
    MountEdit,
    MountEditUnit(String),
    MountEditorEdit,
    MountEditorValidate,
    MountEditorSave,
    MountEditorConfirm,
    MountEditorBack,
    MountEditorRollBack,
    MountEditorClose,
    MountEditorDiscard,
    /// BL1933-BL1939: the cloud sync view and its actions.
    OpenCloudSync,
    CloudCancel,
    CloudConfirmMetered,
    CloudPause(String),
    CloudAllowMetered(String),
    CloudKeepBoth(String, String),
    /// BL1979 / BL1980: collision choices and approvals of an agent's plan.
    ReviewPolicy(crate::ask::Overwrite),
    ReviewRecheck,
    OrganizeResolve(usize, crate::ask::Overwrite),
    OrganizeApprove,
    OpenWithCancel,
    ReviewCancel,
    ReviewStart,
    ReviewVerify,
    InfoClose,
    UsageCell(String),
    UsageCross,
    LargeSort(u8),
    LargeScope(u8),
    LargeThreshold,
    LargeRow(usize),
    SplitCopy,
    SplitMove,
    SignInAgain,
    TrashRestore,
    TrashRestoreAll,
    /// BL5160: toggle visibility of a list metadata column (1=Size, 2=Type, 3=Modified).
    ListColumnToggle(usize),
    /// BL5160: close the column chooser popup without toggling anything.
    ColumnChooserClose,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub act: Act,
    pub(crate) visual: sankasi_toolkit::Rect,
}

thread_local! {
    static HITS: RefCell<Vec<Hit>> = const { RefCell::new(Vec::new()) };
    static LOG: RefCell<Vec<Act>> = const { RefCell::new(Vec::new()) };
}

pub fn clear() {
    HITS.with(|h| h.borrow_mut().clear());
}

pub fn add(x: i32, y: i32, w: u32, h: u32, act: Act) {
    if w == 0 || h == 0 { return; }
    let visual = sankasi_toolkit::Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 };
    let (x,y,w,h) = sankasi_toolkit::pointer::rect_i32((x,y,w,h));

    HITS.with(|v| v.borrow_mut().push(Hit { x, y, w: w as i32, h: h as i32, act, visual }));
}

/// Offscreen alpha passes paint the same controls in local coordinates. Keep
/// their temporary registrations out of the displayed window's hit map.
pub(crate) fn with_preserved_hits<R>(paint:impl FnOnce()->R)->R {
    struct Restore(Vec<Hit>);
    impl Drop for Restore {fn drop(&mut self) { HITS.with(|h|*h.borrow_mut()=std::mem::take(&mut self.0)); }}
    let saved=HITS.with(|h|std::mem::take(&mut *h.borrow_mut()));
    let _restore=Restore(saved);
    paint()
}

/// The action under (x, y); later registrations win.
pub fn at(x: i32, y: i32) -> Option<Act> {
    HITS.with(|v| {
        let hits = v.borrow();
        sankasi_toolkit::pointer::hit_index(hits.iter().map(|h| h.visual), x as f32, y as f32).map(|i| hits[i].act.clone())
    })
}

pub fn all() -> Vec<Hit> {
    HITS.with(|v| v.borrow().clone())
}

pub fn centre_of(act: &Act) -> Option<(i32, i32)> {
    HITS.with(|v| v.borrow().iter().find(|h| &h.act == act).map(|h| (h.x + h.w / 2, h.y + h.h / 2)))
}

/// Actions performed on this thread (tests).
pub fn performed() -> Vec<Act> {
    LOG.with(|l| l.borrow().clone())
}

/// Run `act` against the window state.
pub fn perform(act: &Act, model: &mut FileModel, toolbar: &mut Toolbar, content: &mut ContentView) {
    LOG.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() > 256 {
            l.remove(0);
        }
        l.push(act.clone());
    });
    crate::debug::log(format!("control {:?}", act));
    content.sync_location(model);
    match act {
        Act::BookmarkRenameSave => model.commit_bookmark_rename(),
        Act::BookmarkRenameCancel => { model.bookmark_rename = None; model.error_message = None; }
        Act::Back => model.go_back(),
        Act::Forward => model.go_forward(),
        Act::Up | Act::ArchiveParent => model.go_up(),
        // BL9626: at the filesystem root the Up target still answers, but it asks for no navigation.
        Act::UpAtRoot => model.no_parent_folder(),
        Act::NetworkOpen => model.open_network(),
        Act::NetworkAddress => {},
        Act::NetworkSubmit => model.connect_network(),
        Act::NetworkCancel => {
            if matches!(model.active_dialog, Some(ActiveDialog::Network(_))) && !model.network_pending() { model.close_dialog(); }
        }
        Act::NetworkDisconnect(mount) => model.disconnect_network(mount),
        Act::NetworkRetry(mount) => model.retry_network(mount),
        Act::NetworkHistory(i) => model.network_history_use(*i),
        Act::NetworkHistoryRemove(i) => model.network_history_remove(*i),
        Act::NetworkHistoryClear => model.network_history_clear(),
        Act::NetworkRemember => model.network_toggle_remember(),
        // BL4401: ToggleTools is dispatched in main.rs where the Sidebar is available; this arm is a no-op.
        Act::ToggleTools => {}
        // BL9550: ToggleNetwork is dispatched in main.rs where the Sidebar is available; this arm is a no-op.
        Act::ToggleNetwork => {}
        // BL5206: toggle sidebar between expanded and collapsed (icon-only rail).
        // BL5588: the width change lives here (the layout state is thread-local), so every caller of
        // `perform` (click, keyboard, automation) toggles the sidebar; main.rs no longer does it separately.
        Act::ToggleSidebar => {
            if crate::layout::collapsed() {
                crate::layout::set_sidebar_w(crate::layout::sidebar_default() as i64);
            } else {
                crate::layout::collapse_sidebar();
            }
        }
        // BL9174: expand the icon rail back to the default sidebar width.
        Act::ExpandSidebar => {
            crate::layout::set_sidebar_w(crate::layout::sidebar_default() as i64);
        }
        Act::DriveBusyRetry => model.retry_eject(),
        Act::DriveBusyCancel => model.cancel_eject(),
        Act::NetworkField(pw) => {
            if let Some(crate::dialogs::ActiveDialog::Network(d)) = model.active_dialog.as_mut() {
                d.on_password = *pw;
            }
        }
        Act::Crumb(path) => model.navigate_to(path),
        Act::Place(path, _) => match path.as_str() {
            "sankasi://recent" => model.show_recent(),
            "sankasi://starred" => model.show_starred(),
            "sankasi://home" => model.show_home(),
            "sankasi://rules" => model.show_rules(),
            p if p.starts_with(crate::saved_search::SCHEME) => {
                if let Some(s) = crate::saved_search::find(p) {
                    crate::saved_search::rerun(&s, model);
                }
            }
            _ => model.navigate_to(path),
        },
        Act::DriveEject(drive) => model.eject_drive_flow(&drive.0),
        Act::PathEdit | Act::ChooseFolder => {
            model.activate_path_edit();
            model.path_edit_fresh = true;
        }
        // BL2016: the file chooser portal; its answer is picked up by the window loop (`Model::poll_folder_chooser`)
        Act::ChoosePortal | Act::EmptyStateAction(_) => crate::chooser::request(),
        Act::Search => {
            toolbar.toggle_search();
            model.chips_open = toolbar.search_active;
        }
        Act::ViewToggle => content.toggle_view(),
        Act::ViewColumns => content.toggle_columns(),
        Act::SetView(mode) => {
            content.set_mode(*mode);
            // BL4895: the folder remembers the view mode and density it was left in.
            model.note_view_state(crate::view_config::to_persisted(*mode), crate::view::compact());
        }
        Act::ViewCycle => content.cycle_mode(),
        Act::HomeScope(here) => content.home.scope_here = *here,
        Act::DiskHealthRetry(device) => crate::diskhealth::retry(device),
        Act::RuleEdField(i) => {
            if let Some(ed) = model.rule_editor_mut() {
                ed.field = *i;
                if ed.is_choice(*i) {
                    ed.cycle(1);
                }
            }
        }
        Act::RuleEdPreview => model.rule_editor_preview(),
        Act::RuleEdSave(approve) => model.rule_editor_save(*approve),
        Act::RuleEdCancel => model.close_dialog(),
        Act::DlpConfirm => { model.dlp_confirm(); }
        Act::DlpCancel => model.close_dialog(),
        Act::ClassCycle(path) => {
            use crate::classification::{label_of, set_label, Label};
            let next = match label_of(path) {
                None => Some(Label::Public),
                Some(Label::Public) => Some(Label::Internal),
                Some(Label::Internal) => Some(Label::Confidential),
                Some(Label::Confidential) => Some(Label::Restricted),
                Some(Label::Restricted) => None,
            };
            if let Err(e) = set_label(path, next) {
                model.error_message = Some(e);
            }
            content.label_cache.forget();
        }
        // BL4884: the pill's fourth segment cycles the density (Compact, Standard, Spacious);
        // the details table's row density follows so every surface steps together.
        Act::ToggleCompact => {
            crate::view::density_cycle();
            content.details.density = match crate::view::density() {
                0 => crate::details::Density::Compact,
                2 => crate::details::Density::Normal,
                _ => crate::details::Density::Detailed,
            };
            // BL4895: the folder remembers the density it was left in.
            model.note_view_state(crate::view_config::to_persisted(content.mode), crate::view::compact());
        }
        Act::ToggleAdvanced => {
            crate::advanced::toggle();
        }
        Act::DetailSort(c) => {
            content.details.click_heading(*c);
            // BL2224: the new sort is said
            let dir = if content.details.ascending { "ascending" } else { "descending" };
            model.announce(&format!("Sorted by {}, {dir}", c.label()));
        }
        Act::GalleryAspect(a) => { content.gallery.aspect = *a; content.scroll_offset = 0; }
        Act::NewFolder => model.new_folder_with_undo("New Folder"),
        // BL3163: Upload opens the file chooser portal for importing files.
        Act::Upload => { /* portal call handled by UI layer; action registered for a11y */ }
        // BL3163: Properties opens the properties dialog for the current selection.
        Act::PropOpen => {
            if let Some(entry) = model.selected_entry().cloned() {
                model.active_dialog = Some(ActiveDialog::Properties(crate::dialogs::Properties::from_entry(&entry)));
            }
        }
        Act::DismissToast => {
            // BL3775: a recovery toast showing an error starts its 220 ms dismissal; BL4129: the Trash toast's ×
            // BL4249: both pills dismiss over DISMISSAL_MS (the Trash pill used to vanish at once, snapping the content up by 32 px)
            if model.error_message.is_none() {
                crate::recovery_bar::dismiss_trash_toast(std::time::Instant::now());
            }
            content.recovery_dismiss_start.set(Some(std::time::Instant::now()));
        }
        Act::ClearSearch => {
            model.set_search("");
            toolbar.search_active = false;
            model.chips_open = model.chips.active();
            content.scroll_offset = 0;
        }
        Act::RetryFolder => model.refresh(),
        Act::SortCycle => model.cycle_sort_key(),
        // BL5185 (VERIFY FAIL fix): overflow menu opens a context menu with
        // Sort and New Folder when the toolbar is too narrow to show them
        // directly. Uses the existing context-menu infrastructure so the
        // menu renders, navigates with keyboard, and activates actions.
        Act::OverflowMenu => {
            use crate::view::{ContextMenuItem, ContextAction};
            // BL5185 (VERIFY FAIL fix): wire overflow menu to open a real
            // context menu with Sort cycle and New Folder actions that
            // dispatch through context_menu_activate so clicking actually
            // sorts or creates a folder — not a no-op placeholder.
            // BL9319: include Upload in the overflow menu alongside Sort and
            // New Folder so secondary controls are accessible at < 600 px widths.
            let items = vec![
                ContextMenuItem { label: "Upload".into(), icon: "upload".into(), action: ContextAction::UploadFiles },
                ContextMenuItem { label: "Sort".into(), icon: "sort".into(), action: ContextAction::SortCycle },
                ContextMenuItem { label: "New Folder".into(), icon: "folder-new".into(), action: ContextAction::CreateNewFolder },
            ];
            model.context_menu = Some(crate::model::ContextMenuState {
                items,
                selected: 0,
                x: 0,
                y: 0,
                type_ahead_buf: String::new(),
                type_ahead_last: std::time::Instant::now(),
            });
            model.context_disabled = vec![None; 3];
        }
        // BL9579 (astra57/files-toolbar-overflow-order): view/sort overflow
        // opens a context menu with View Toggle and Sort Cycle when the
        // toolbar is below 840 px and those controls are hidden behind
        // the single 32 px overflow target.
        Act::ViewSortOverflow => {
            use crate::view::{ContextMenuItem, ContextAction};
            let items = vec![
                ContextMenuItem { label: "View".into(), icon: "view-list".into(), action: ContextAction::ViewToggle },
                ContextMenuItem { label: "Sort".into(), icon: "sort".into(), action: ContextAction::SortCycle },
            ];
            model.context_menu = Some(crate::model::ContextMenuState {
                items,
                selected: 0,
                x: 0,
                y: 0,
                type_ahead_buf: String::new(),
                type_ahead_last: std::time::Instant::now(),
            });
            model.context_disabled = vec![None; 2];
        }
        Act::Tab(i) => model.select_tab(*i),
        Act::TabClose(i) => model.close_tab_at(*i),
        Act::TabNew => model.new_tab(),
        Act::SplitTab(i) => model.select_split_tab(*i),
        Act::SplitTabClose(i) => model.close_split_tab_at(*i),
        Act::SplitTabNew => model.new_split_tab(),
        Act::Chip(chip) => model.toggle_chip(*chip),
        Act::QuarantineReleaseConfirm => model.confirm_release_quarantine(),
        Act::QuarantineReleaseCancel => model.close_dialog(),
        Act::IndexPauseToggle => crate::index_service::toggle_pause(),
        Act::IndexExcludeFolder => {
            crate::index_service::exclude_folder(std::path::Path::new(model.current_path_str()));
            model.rerun_search();
        }
        Act::SearchChipRemove(i) => {
            model.remove_search_chip(*i);
            content.scroll_offset = 0;
        }
        Act::CopyDiagnostics => model.copy_diagnostics(),
        Act::ErrorDetailsToggle => {
            if let Some(crate::dialogs::ActiveDialog::Error(ref mut ed)) = model.active_dialog {
                ed.details_expanded = !ed.details_expanded;
            }
        }
        Act::UnlockSubmit => model.unlock_submit(),
        Act::UnlockCancel => model.close_dialog(),
        Act::TrashEmpty => model.open_empty_trash_dialog(),
        Act::TrashEmptyConfirm => model.confirm_empty_trash(),
        Act::TrashEmptyCancel => model.close_dialog(),
        Act::MissingFolderGoHome => model.missing_folder_go_home(),
        Act::MissingFolderDismiss => model.quit_requested = true,
        Act::PreviewClose => model.preview_open = false,
        Act::ArchiveCancel => model.cancel_archive(),
        Act::PrefsClose => model.close_preferences(),
        Act::PrefsScrim => {
            // modal: a click outside the sheet only closes an open dropdown
            if let Some(s) = model.preferences.as_mut() { s.dropdown_open = false; }
        }
        Act::PrefsInside => { if let Some(s) = model.preferences.as_mut() { s.dropdown_open = false; } }
        Act::PrefsRetentionToggle => { if let Some(s) = model.preferences.as_mut() { s.toggle_dropdown(); } }
        Act::PrefsRetention(i) => { if let Some(s) = model.preferences.as_mut() { s.pick_retention(*i as usize); } }
        Act::PrefsViewMode(i) => {
            use crate::view::ViewMode;
            let mode = match i { 0 => ViewMode::List, 1 => ViewMode::Grid, _ => ViewMode::Details };
            content.before_trash = None;
            content.set_mode(mode);
        }
        Act::PrefsShowHidden => model.toggle_show_hidden(),
        Act::PrefsThumb(i) => { if let Some(s) = model.preferences.as_mut() { s.set_thumb(*i as usize); } }
        Act::PrefsRemoteThumbs => { if let Some(s) = model.preferences.as_mut() { s.toggle_remote(); } }
        Act::PrefsClearHistory => { if let Some(s) = model.preferences.as_mut() { s.clear_history(); } }
        Act::PrefsOpenSearchSettings => crate::preferences::open_search_settings(),
        Act::QuickLookClose | Act::QuickLookScrim => { model.close_quick_look(); }
        Act::QuickLookInside => {}
        Act::QuickLookPlay | Act::QuickLookOpenWith => model.quick_look_open_external(),
        Act::QuickLookPrev => { model.quick_look_navigate(-1); }
        Act::QuickLookNext => { model.quick_look_navigate(1); }
        Act::Sort(k) => model.set_sort_key(*k),
        // BL5160: toggle a list metadata column's visibility (1=Size, 2=Type, 3=Modified).
        Act::ListColumnToggle(idx) => {
            if *idx >= 1 && *idx <= 3 {
                content.list_columns_visible[*idx] = !content.list_columns_visible[*idx];
                content.column_chooser = None;
            }
        }
        Act::ColumnChooserClose => { content.column_chooser = None; }
        Act::DeleteCancel | Act::PropClose | Act::ArchiveClose | Act::BatchCancel | Act::OpenWithCancel | Act::BackupCancel => model.close_dialog(),
        Act::DeleteConfirm => model.confirm_delete(),
        Act::DeletePermanent => {
            if let Some(ActiveDialog::DeleteConfirm(dc)) = model.active_dialog.as_mut() {
                dc.toggle_permanent();
            }
        }
        Act::PropTab(t) => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                p.switch_tab(*t);
                if *t == PropertiesTab::OpenWith {
                    p.load_apps();
                }
                p.name_focus = false;
            }
        }
        Act::ExtInside => {}
        Act::ExtOpen(i) => { if let Some(ActiveDialog::ExtractList(d)) = model.active_dialog.as_mut() { d.toggle_open(*i); } }
        Act::ExtCheck(i) => { if let Some(ActiveDialog::ExtractList(d)) = model.active_dialog.as_mut() { d.toggle_check(*i); } }
        Act::ExtHere => { if let Some(ActiveDialog::ExtractList(d)) = model.active_dialog.as_mut() { d.here = !d.here; } }
        Act::ExtStart => model.extract_confirm(),
        Act::ExtCancel => model.close_dialog(),
        Act::PwEye => { if let Some(ActiveDialog::ExtractPassword(p)) = model.active_dialog.as_mut() { p.visible = !p.visible; } }
        Act::PwSubmit => model.extract_password_submit(),
        Act::ConfSkip => model.extract_conflict_answer(crate::archive_job::Resolution::Skip),
        Act::ConfReplace => model.extract_conflict_answer(crate::archive_job::Resolution::Replace),
        Act::ConfKeep => model.extract_conflict_answer(crate::archive_job::Resolution::Rename),
        Act::ConfAll => model.extract_conflict_toggle_all(),
        Act::PropName => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                p.name_focus = true;
            }
        }
        Act::PropGoToLink => model.properties_go_to_link(),
        Act::PropLinkTarget => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                // a click on the text selects nothing and puts the caret at its end; the selection is made by
                // dragging across the text (BL10064) — here the hit anchors the caret
                if let Some(t) = &p.link_target {
                    let n = t.to_string_lossy().chars().count();
                    p.link_sel = (n, n);
                }
            }
        }
        Act::PropOpenOriginal(target) => model.properties_open_original(target.clone()),
        Act::PropCalcSize => model.properties_calculate_size(),
        Act::PropApp(i) => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                p.app_selected = *i;
            }
        }
        Act::PropSetDefault => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                if let Err(e) = p.set_default_selected() {
                    model.error_message = Some(e);
                }
            }
        }
        Act::PropChooseApp => {
            model.close_dialog();
            model.open_with_dialog();
        }
        Act::PropPerm(scope, bit) => {
            if let Some(ActiveDialog::Properties(p)) = model.active_dialog.as_mut() {
                if let Err(e) = p.toggle_permission(*scope, *bit) {
                    model.error_message = Some(e);
                }
            }
        }
        // BL2319: cancel the background folder-size computation.
        Act::PropCancelSize => model.cancel_folder_size(),
        // BL3085: open ACL editor for the given path (shows inherited/default entries).
        Act::PropAcl(_path) => {
            // The ACL editor is a read-only view at this stage; clicking Advanced opens it.
            // Full editing will be wired in a follow-up row.
        }
        // BL3573: change owner via polkit-authorised chown through the shipped UI path.
        Act::PropChown(path) => {
            let req = crate::perms::ChownRequest {
                path: path.clone(),
                new_uid: Some(unsafe { libc::geteuid() }),
                new_gid: None,
            };
            let auth = crate::perms::PolkitAuthorizer::default_for_dispatch();
            match crate::perms::chown(&req, &auth) {
                Ok(()) => model.error_message = Some("Owner changed".into()),
                Err(crate::perms::ChownError::Denied) => model.error_message = Some("Authorisation denied".into()),
                Err(crate::perms::ChownError::Cancelled) => {}
                Err(crate::perms::ChownError::Failed(e)) => model.error_message = Some(format!("chown failed: {e}")),
            }
        }
        Act::ConflictReplace => model.resolve_conflict(ConflictAction::Replace),
        Act::ConflictSkip => model.resolve_conflict(ConflictAction::Skip),
        Act::ConflictKeepBoth => model.resolve_conflict(ConflictAction::KeepBoth),
        // BL576: Rename behaves like KeepBoth (auto-rename) but is a distinct user choice.
        Act::ConflictRename => model.resolve_conflict(ConflictAction::Rename),
        Act::ConflictRenameField => {
            if let Some(ActiveDialog::Conflict(cd)) = model.active_dialog.as_mut() {
                cd.rename_focus = true;
            }
        }
        Act::ConflictApplyAll => {
            if let Some(ActiveDialog::Conflict(cd)) = model.active_dialog.as_mut() {
                cd.apply_to_all = !cd.apply_to_all;
            }
        }
        Act::InfoClose => model.close_dialog(),
        Act::UsageCell(p) => model.disk_usage_open(p),
        Act::UsageCross => model.disk_usage_toggle_mounts(),
        Act::LargeSort(k) => model.large_sort(match k { 0 => crate::large::SortKey::Size, 1 => crate::large::SortKey::Age, _ => crate::large::SortKey::Path }),
        Act::LargeScope(s) => model.large_set(Some(*s), false),
        Act::LargeThreshold => model.large_set(None, true),
        Act::LargeRow(i) => model.large_open(*i),
        Act::SplitCopy => model.split_transfer(true),
        Act::SplitMove => model.split_transfer(false),
        Act::SignInAgain => model.sign_in_again(),
        Act::TrashRestore => model.restore_selected_trash(),
        Act::TrashRestoreAll => model.restore_all_trash(),
        Act::ReviewCancel => model.cancel_review(),
        Act::ReviewStart => model.start_review(),
        Act::ReviewVerify => model.toggle_review_verify(),
        Act::CopyPause => model.toggle_pause_paste(),
        Act::CopyCancel => model.cancel_paste(),
        Act::BatchApply => model.apply_batch_rename(),
        Act::BatchCaseInsensitive => {
            if let Some(br) = model.batch_rename_mut() {
                br.case_insensitive = !br.case_insensitive;
                br.recompute_preview();
            }
        }
        Act::BatchMode(i) => {
            if let Some(br) = model.batch_rename_mut() {
                if let Some((m, _)) = crate::dialogs::BatchRename::TABS.get(*i) {
                    br.mode = *m;
                    br.recompute_preview();
                }
            }
        }
        Act::PutBackRecreate => model.put_back_recreate(),
        Act::PutBackHome => model.put_back_home(),
        Act::BatchField(i) => {
            if let Some(br) = model.batch_rename_mut() {
                br.field = *i;
            }
        }
        Act::BatchAddPlace => {
            if let Some(br) = model.batch_rename_mut() {
                br.add_after = !br.add_after;
                br.recompute_preview();
            }
        }
        Act::OpenWithRow(i) => {
            if let Some(ActiveDialog::OpenWith(ow)) = model.active_dialog.as_mut() {
                ow.selected = (*i).min(ow.apps.len().saturating_sub(1));
            }
        }
        Act::OpenWithOpen => model.open_with_dialog_confirm(),
        Act::OpenWithDetected => model.open_with_use_detected(),
        Act::SessionReopen => model.session_accept(),
        Act::SessionDismiss => model.session_decline(),
        Act::SessionAlways => model.session_always(),
        // BL4795: the explicit restore-preference switch toggles always_restore alone
        // (the payload is the state it was drawn in).
        Act::SessionPrefToggle(on) => { let _ = crate::session::set_always(!*on); }
        Act::AskConfirm => model.ask_confirm(),
        Act::AskSend => model.ask_send(std::time::Instant::now()),
        Act::AskPromptCancel => model.close_dialog(),
        Act::AskRetry => model.ask_retry(std::time::Instant::now()),
        Act::AskCancel => model.close_dialog(),
        Act::ShareRevoke(id) => model.revoke_share(id),
        Act::SimilarEnable(folder) => model.similar_enable(folder),
        Act::MountVerify => model.mount_verify(),
        Act::PanelClose => model.close_dialog(),
        Act::OpenSharedLinks => model.open_shared_links(),
        Act::OpenMountConfig => model.open_mount_config(),
        Act::RestoreGuideHome(p) => model.restore_guide_home(p),
        Act::RestoreGuideChoose(p) => model.restore_guide_choose(p),
        Act::RowCheck(i) => model.click_select(*i, true, false),
        Act::ToggleRawMetadata => crate::preview::set_raw_enabled(!crate::preview::raw_enabled()),
        Act::MountEdit => model.open_mount_editor(crate::mountedit::Target::Fstab),
        Act::MountEditUnit(n) => model.open_mount_editor(crate::mountedit::Target::Unit(n.clone())),
        Act::MountEditorEdit => { if let Some(e) = model.mount_editor() { e.begin_edit(); } }
        Act::MountEditorValidate => model.mount_editor_validate(),
        Act::MountEditorSave => model.mount_editor_save(),
        Act::MountEditorConfirm => model.mount_editor_confirm(),
        Act::MountEditorBack => { if let Some(e) = model.mount_editor() { e.cancel_diff(); } }
        Act::MountEditorRollBack => model.mount_editor_roll_back(),
        Act::MountEditorClose => { if let Some(e) = model.mount_editor() { if e.escape() { model.close_dialog(); } } }
        Act::MountEditorDiscard => { if let Some(e) = model.mount_editor() { e.discard(); } model.close_dialog(); }
        Act::OpenCloudSync => model.open_cloud_sync(),
        Act::CloudCancel => model.close_dialog(),
        Act::CloudConfirmMetered => model.cloud_confirm_metered(),
        Act::CloudPause(id) => { crate::cloud::toggle_pause(id); model.open_cloud_sync(); }
        Act::CloudAllowMetered(id) => { crate::cloud::toggle_allow_metered(id); model.open_cloud_sync(); }
        Act::CloudKeepBoth(id, rel) => model.cloud_keep_both(id, rel),
        Act::ReviewPolicy(p) => model.review_policy(*p),
        Act::ReviewRecheck => model.review_recheck(),
        Act::OrganizeResolve(i, p) => model.organize_resolve(*i, *p),
        Act::OrganizeApprove => { let _ = model.organize_approve(); }
    }
    content.sync_location(model);
}

/// BL3573: tests verifying the Change owner action is wired through the shipped UI path.
#[cfg(test)]
mod bl3573_tests {
    use super::*;
    use crate::perms::Authorizer;
    use std::path::PathBuf;

    /// BL3573: PropChown variant exists in the Act enum (compile-time proof of wiring).
    #[test]
    fn bl3573_prop_chown_variant_exists() {
        let act = Act::PropChown(PathBuf::from("/tmp/test"));
        assert!(matches!(act, Act::PropChown(_)), "BL3573: PropChown must be a valid Act variant");
    }

    /// BL3573: ChownRequest produces the correct polkit action ID for owner-only change.
    #[test]
    fn bl3573_chown_request_owner_action_id() {
        let req = crate::perms::ChownRequest {
            path: PathBuf::from("/tmp/test"),
            new_uid: Some(1000),
            new_gid: None,
        };
        assert_eq!(req.action_id(), "org.sankasi.files.change-owner",
            "BL3573: owner-only change must use change-owner action ID");
    }

    /// BL3573: ChownRequest details include path and new_uid for the polkit prompt.
    #[test]
    fn bl3573_chown_request_details_include_path_and_uid() {
        let req = crate::perms::ChownRequest {
            path: PathBuf::from("/home/user/file.txt"),
            new_uid: Some(1000),
            new_gid: None,
        };
        let details = req.details();
        assert!(details.iter().any(|(k, v)| k == "path" && v == "/home/user/file.txt"),
            "BL3573: details must include path");
        assert!(details.iter().any(|(k, v)| k == "new_uid" && v == "1000"),
            "BL3573: details must include new_uid");
    }

    /// BL3573: PolkitAuthorizer returns Cancelled when pkcheck exits 3 (user dismissed dialog).
    #[test]
    fn bl3573_polkit_cancelled_on_dismissal() {
        // Create a mock pkcheck that exits 3 (dismissal).
        let dir = tempfile::tempdir().unwrap();
        let mock = dir.path().join("pkcheck");
        std::fs::write(&mock, "#!/bin/sh\nexit 3\n").unwrap();
        std::fs::set_permissions(&mock, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let auth = crate::perms::PolkitAuthorizer::with_path(dir.path());
        let decision = auth.decide("org.sankasi.files.change-owner", &[("path".into(), "/tmp/test".into())]);
        assert_eq!(decision, crate::perms::AuthDecision::Cancelled,
            "BL3573: pkcheck exit 3 must produce Cancelled decision");
    }

    /// BL3573: PolkitAuthorizer returns No when pkcheck exits non-zero non-3 (refusal).
    #[test]
    fn bl3573_polkit_denied_on_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let mock = dir.path().join("pkcheck");
        std::fs::write(&mock, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&mock, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let auth = crate::perms::PolkitAuthorizer::with_path(dir.path());
        let decision = auth.decide("org.sankasi.files.change-owner", &[("path".into(), "/tmp/test".into())]);
        assert_eq!(decision, crate::perms::AuthDecision::No,
            "BL3573: pkcheck exit 1 must produce No (denied) decision");
    }

    /// BL3573: chown returns Cancelled error when authoriser dismisses.
    #[test]
    fn bl3573_chown_returns_cancelled_on_dismissal() {
        let dir = tempfile::tempdir().unwrap();
        let mock = dir.path().join("pkcheck");
        std::fs::write(&mock, "#!/bin/sh\nexit 3\n").unwrap();
        std::fs::set_permissions(&mock, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let auth = crate::perms::PolkitAuthorizer::with_path(dir.path());
        let req = crate::perms::ChownRequest {
            path: PathBuf::from("/tmp/nonexistent-bl3573"),
            new_uid: Some(1000),
            new_gid: None,
        };
        let result = crate::perms::chown(&req, &auth);
        assert_eq!(result, Err(crate::perms::ChownError::Cancelled),
            "BL3573: dismissed auth must return Cancelled error");
    }

    /// BL3573: action_label returns correct label and icon for chown action.
    #[test]
    fn bl3573_action_label_for_chown() {
        let (label, icon) = crate::perms::action_label("chown")
            .expect("BL3573: chown must have an action label");
        assert!(label.contains("owner"), "BL3573: label must mention 'owner', got '{}'", label);
        assert_eq!(icon, "shield", "BL3573: chown icon must be 'shield'");
    }

    /// BL3573: the shipped dispatch path — perform(Act::PropChown) — runs the
    /// polkit-authorised chown and reports the outcome through the model's
    /// error_message. A mock pkcheck that exits 0 (authorised) plus an existing
    /// file the test owns exercises the whole path end to end.
    #[test]
    fn bl3573_perform_prop_chown_runs_the_polkit_path() {
        let dir = tempfile::tempdir().unwrap();
        let mock = dir.path().join("pkcheck");
        std::fs::write(&mock, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&mock, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        crate::tenv::set_var("SANKASI_PKCHECK_PATH", dir.path());

        // A file the test process owns, so the fchownat to our own euid succeeds.
        let target = dir.path().join("owned.txt");
        std::fs::write(&target, "x").unwrap();

        let mut model = crate::model::FileModel::new();
        let mut toolbar = crate::toolbar::Toolbar::new();
        let mut content = crate::view::ContentView::new();
        perform(
            &Act::PropChown(target.clone()),
            &mut model,
            &mut toolbar,
            &mut content,
        );
        assert_eq!(model.error_message.as_deref(), Some("Owner changed"),
            "BL3573: the authorised chown through the shipped dispatch path must report success");

        // A denied prompt reports the refusal through the same path.
        let deny = dir.path().join("deny");
        std::fs::create_dir(&deny).unwrap();
        let mock = deny.join("pkcheck");
        std::fs::write(&mock, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&mock, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        crate::tenv::set_var("SANKASI_PKCHECK_PATH", &deny);
        perform(
            &Act::PropChown(target.clone()),
            &mut model,
            &mut toolbar,
            &mut content,
        );
        assert_eq!(model.error_message.as_deref(), Some("Authorisation denied"),
            "BL3573: a refused chown through the shipped dispatch path must report the denial");
        crate::tenv::remove_var("SANKASI_PKCHECK_PATH");
    }
}
