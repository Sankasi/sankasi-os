//! BL1616: the default shortcut table (docs/design/files-browser-ux.txt p.11). Every command has an id and a
//! default chord; `~/.config/sankasi/files-shortcuts.conf` rebinds them (`split-view = Ctrl+F3`). Keys are
//! evdev codes, as everywhere else in Files.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Open,
    QuickPreview,
    NewTab,
    SplitView,
    Search,
    /// BL3713: search the folder and every folder under it, best matches first
    SearchSubfolders,
    LocationBar,
    ShowHidden,
    Rename,
    MoveToTrash,
    DeletePermanently,
    Undo,
    Inspector,
    OpenTerminal,
    AdvancedProperties,
    /// BL2633: Ctrl+I opens the Properties dialog.
    Properties,
    /// BL2632: Ctrl+, opens the Files Preferences sheet.
    Preferences,
    // BL1766: the rest of the registry's commands that have a chord
    Copy,
    Cut,
    Paste,
    SelectAll,
    NewFolder,
    Compare,
    MakeLink,
    AdvancedInfo,
    DiskUsage,
    LargeFiles,
    FindDuplicates,
    AskSankasi,
    Extract,
    Back,
    Forward,
    Up,
    /// BL9621: refresh the current directory listing, preserving selection by file ID.
    Refresh,
    /// BL9841: the app menu's Go group navigates to the utility destinations
    /// (Overview, Automation, Duplicates) so the sidebar keeps everyday places only.
    GoOverview,
    GoRules,
    GoDuplicates,
}

impl Command {
    pub const ALL: [Command; 37] = [
        Command::Open, Command::QuickPreview, Command::NewTab, Command::SplitView, Command::Search, Command::SearchSubfolders, Command::LocationBar,
        Command::ShowHidden, Command::Rename, Command::MoveToTrash, Command::DeletePermanently, Command::Undo,
        Command::Inspector, Command::OpenTerminal, Command::AdvancedProperties, Command::Properties, Command::Preferences, Command::Copy, Command::Cut, Command::Paste,
        Command::SelectAll, Command::NewFolder, Command::Compare, Command::MakeLink, Command::AdvancedInfo, Command::DiskUsage,
        Command::LargeFiles, Command::FindDuplicates, Command::AskSankasi, Command::Extract, Command::Back, Command::Forward, Command::Up,
        Command::Refresh,
        // BL9841: the Go group's navigation commands.
        Command::GoOverview, Command::GoRules, Command::GoDuplicates,
    ];

    /// Stable command id (used in the config file and by assistive tech).
    pub fn id(self) -> &'static str {
        match self {
            Command::Open => "open",
            Command::QuickPreview => "quick-preview",
            Command::NewTab => "new-tab",
            Command::SplitView => "split-view",
            Command::Search => "search",
            Command::SearchSubfolders => "search-subfolders",
            Command::LocationBar => "location-bar",
            Command::ShowHidden => "show-hidden",
            Command::Rename => "rename",
            Command::MoveToTrash => "move-to-trash",
            Command::DeletePermanently => "delete-permanently",
            Command::Undo => "undo",
            Command::Inspector => "inspector",
            Command::OpenTerminal => "open-terminal",
            Command::AdvancedProperties => "advanced-properties",
            Command::Properties => "properties",
            Command::Preferences => "preferences",
            Command::Copy => "copy",
            Command::Cut => "cut",
            Command::Paste => "paste",
            Command::SelectAll => "select-all",
            Command::NewFolder => "new-folder",
            Command::Compare => "compare",
            Command::MakeLink => "make-link",
            Command::AdvancedInfo => "advanced-info",
            Command::DiskUsage => "disk-usage",
            Command::LargeFiles => "large-files",
            Command::FindDuplicates => "find-duplicates",
            Command::AskSankasi => "ask-sankasi",
            Command::Extract => "extract",
            Command::Back => "back",
            Command::Forward => "forward",
            Command::Up => "up",
            // BL9621: refresh the current directory listing.
            Command::Refresh => "refresh",
            // BL9841: Go group navigation ids.
            Command::GoOverview => "go-overview",
            Command::GoRules => "go-rules",
            Command::GoDuplicates => "go-duplicates",
        }
    }

    pub fn from_id(id: &str) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.id() == id)
    }

    pub fn default_chord(self) -> Chord {
        let c = |s: &str| Chord::parse(s).expect("default chord");
        c(match self {
            Command::Open => "Enter",
            Command::QuickPreview => "Space",
            Command::NewTab => "Ctrl+T",
            Command::SplitView => "F3",
            Command::Search => "Ctrl+F",
            Command::SearchSubfolders => "Ctrl+Shift+F",
            Command::LocationBar => "Ctrl+L",
            Command::ShowHidden => "Ctrl+H",
            Command::Rename => "F2",
            Command::MoveToTrash => "Delete",
            Command::DeletePermanently => "Shift+Delete",
            Command::Undo => "Ctrl+Z",
            Command::Inspector => "Alt+I",
            Command::OpenTerminal => "Alt+T",
            Command::AdvancedProperties => "Alt+Enter",
            Command::Properties => "Ctrl+I",
            Command::Preferences => "Ctrl+,",
            Command::Copy => "Ctrl+C",
            Command::Cut => "Ctrl+X",
            Command::Paste => "Ctrl+V",
            Command::SelectAll => "Ctrl+A",
            Command::NewFolder => "Ctrl+Shift+N",
            Command::Compare => "Ctrl+Alt+C",
            Command::MakeLink => "Ctrl+Shift+M",
            Command::AdvancedInfo => "Ctrl+Alt+I",
            Command::DiskUsage => "Ctrl+Alt+U",
            Command::LargeFiles => "Ctrl+Alt+L",
            Command::FindDuplicates => "Ctrl+Alt+D",
            Command::AskSankasi => "Ctrl+Alt+A",
            Command::Extract => "Ctrl+Shift+X",
            Command::Back => "Alt+Left",
            Command::Forward => "Alt+Right",
            Command::Up => "Alt+Up",
            // BL9621: F5 is the standard refresh shortcut across file managers.
            Command::Refresh => "F5",
            // BL9841: the Go group's navigation chords (unused Ctrl+Alt combos, distinct
            // per command so the chord-to-command table stays unambiguous).
            Command::GoOverview => "Ctrl+Alt+O",
            Command::GoRules => "Ctrl+Alt+R",
            Command::GoDuplicates => "Ctrl+Alt+P",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub key: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

const NAMED: [(&str, u32); 14] = [("comma", 51), (",", 51), ("enter", 28), ("space", 57), ("delete", 111), ("escape", 1), ("tab", 15), ("backspace", 14), ("f1", 59), ("f5", 63), ("left", 105), ("right", 106), ("up", 103), ("down", 108)];
/// evdev codes of the letter keys a..z.
const LETTERS: [u32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];

impl Chord {
    /// The chord as written in a menu: `Ctrl+Shift+N`, `Alt+Enter`, `F3`, `Delete`.
    pub fn text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl { parts.push("Ctrl".into()); }
        if self.alt { parts.push("Alt".into()); }
        if self.shift { parts.push("Shift".into()); }
        let key = if let Some(n) = (1..=10u32).find(|n| 58 + n == self.key) {
            format!("F{n}")
        } else if self.key == 51 {
            ",".to_string()
        } else if let Some((name, _)) = NAMED.iter().find(|(_, k)| *k == self.key) {
            let mut c = name.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        } else if let Some(i) = LETTERS.iter().position(|k| *k == self.key) {
            ((b'A' + i as u8) as char).to_string()
        } else {
            format!("#{}", self.key)
        };
        parts.push(key);
        parts.join("+")
    }

    /// `Ctrl+Shift+T`, `Alt+Enter`, `F3`, `Delete` ...
    pub fn parse(text: &str) -> Option<Chord> {
        let mut c = Chord { key: 0, ctrl: false, alt: false, shift: false };
        for part in text.split('+').map(|p| p.trim().to_lowercase()) {
            match part.as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                p if c.key == 0 => {
                    c.key = if let Some(n) = p.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=10).contains(n)) {
                        58 + n
                    } else if let Some((_, k)) = NAMED.iter().find(|(n, _)| *n == p) {
                        *k
                    } else if p.len() == 1 && p.as_bytes()[0].is_ascii_lowercase() {
                        LETTERS[(p.as_bytes()[0] - b'a') as usize]
                    } else {
                        return None;
                    };
                }
                _ => return None,
            }
        }
        (c.key != 0).then_some(c)
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    bindings: Vec<(Command, Chord)>,
}

impl Table {
    pub fn defaults() -> Table {
        Table { bindings: Command::ALL.iter().map(|c| (*c, c.default_chord())).collect() }
    }

    /// Defaults with `id = Chord` lines applied. A chord given to one command is taken from any other.
    pub fn with_overrides(text: &str) -> Table {
        let mut t = Table::defaults();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let Some((id, chord)) = line.split_once('=') else { continue };
            let (Some(cmd), Some(chord)) = (Command::from_id(id.trim()), Chord::parse(chord.trim())) else { continue };
            t.bindings.retain(|(c, ch)| *c != cmd && *ch != chord);
            t.bindings.push((cmd, chord));
        }
        t
    }

    /// The chord a command has in this table.
    pub fn chord_of(&self, cmd: Command) -> Option<Chord> {
        self.bindings.iter().find(|(c, _)| *c == cmd).map(|(_, ch)| *ch)
    }

    pub fn lookup(&self, key: u32, ctrl: bool, alt: bool, shift: bool) -> Option<Command> {
        let want = Chord { key, ctrl, alt, shift };
        self.bindings.iter().find(|(_, c)| *c == want).map(|(cmd, _)| *cmd)
    }
}

fn config_path() -> Option<PathBuf> {
    let home = crate::tenv::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config").join("sankasi").join("files-shortcuts.conf"))
}

/// The table in effect: defaults plus the user's config file.
pub fn table() -> Table {
    match config_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(text) => Table::with_overrides(&text),
        None => Table::defaults(),
    }
}

/// Run `cmd`. Returns false when the key is left to the view-specific handlers that already own it
/// (Enter and Space depend on column/tree mode and type-ahead).
pub fn run(cmd: Command, model: &mut FileModel, _content: &mut ContentView, toolbar: &mut Toolbar) -> bool {
    // BL1766: the registry decides whether the command can run; the same answer the menus give
    if !matches!(cmd, Command::Open | Command::QuickPreview) {
        if let Err(why) = model.command_enabled(crate::commands::Id::from_bound(cmd)) {
            model.error_message = Some(why.to_string());
            return true;
        }
    }
    match cmd {
        Command::Open => return false,
        // BL9623 (astra58/files-quick-preview-entry): the View menu's "Quick Preview" and the context menu's "Quick Look"
        // both reach here as this command and used to return false, so choosing either from a menu did nothing at all —
        // only the bare Space chord worked, and only because the key handler below re-did it. It now runs the same
        // overlay Space opens (quicklook::Preview through FileModel::toggle_quick_look), so the menu route is a real
        // route. A Space that belongs to a type-ahead word is left to the type-ahead: returning false hands the key back
        // to the view handlers exactly as before.
        Command::QuickPreview => {
            if model.type_ahead_active() {
                return false;
            }
            model.toggle_quick_look();
        }
        Command::Copy => model.copy_selected(),
        Command::Cut => model.cut_selected(),
        Command::Paste => model.paste(),
        Command::SelectAll => model.select_all(),
        Command::NewFolder => model.new_folder_with_undo("New Folder"),
        Command::Compare => model.compare_selected(),
        Command::MakeLink => model.make_link_to_selected(),
        Command::AdvancedInfo => model.open_advanced_info(),
        Command::DiskUsage => model.open_disk_usage(),
        Command::LargeFiles => model.open_large_files(),
        Command::FindDuplicates => model.open_duplicates(),
        Command::AskSankasi => model.open_ask_prompt(),
        Command::Extract => model.begin_extract(false),
        Command::Back => model.go_back(),
        Command::Forward => model.go_forward(),
        Command::Up => model.go_up(),
        // BL9621: refresh the current directory listing, preserving selection by file ID.
        Command::Refresh => model.refresh(),
        // BL9841: the Go group navigates to the utility destinations — the real shipped
        // paths the sidebar rows already take.
        Command::GoOverview => model.go_overview(),
        Command::GoRules => model.go_automation(),
        Command::GoDuplicates => model.go_duplicates(),
        Command::NewTab => model.new_tab(),
        Command::SplitView => model.toggle_split(),
        Command::Search => toolbar.toggle_search(),
        // BL3713: the search field opens (it stays open if it already is) and what is typed walks the subfolders, best matches first
        Command::SearchSubfolders => toolbar.open_search(),
        Command::LocationBar => {
            model.activate_path_edit();
            model.path_edit_fresh = true;
        }
        Command::ShowHidden => model.toggle_show_hidden(),
        Command::Rename => model.begin_inline_rename(),
        Command::MoveToTrash => model.trash_selected(),
        Command::DeletePermanently => model.open_permanent_delete(),
        Command::Undo => {
            model.undo();
        }
        Command::Inspector => {
            model.toggle_preview();
        }
        Command::OpenTerminal => model.open_terminal_command(),
        Command::AdvancedProperties | Command::Properties => model.open_properties(),
        Command::Preferences => model.open_preferences(),
    }
    true
}

/// True when the open dialog is the permanent-delete warning.
pub fn is_permanent_delete_dialog(model: &FileModel) -> bool {
    matches!(&model.active_dialog, Some(ActiveDialog::DeleteConfirm(dc)) if dc.permanent)
}
