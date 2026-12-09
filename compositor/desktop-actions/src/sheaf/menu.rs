//! The desktop context-menu matrix (desktop-sheaf.md section 14). Pure: a selection in, the menu items out.
//!
//! ```text
//! Sort By        Name, Date Added, Date Modified, Date Created, Kind
//! Present As     Folder, Sheaf
//! Content        Arc, Grid, List, Adaptive
//! Options        ...
//! Open "<name>"
//! ```
//!
//! Three rules: verbs are predicates over the selection (a file has no `Present As` or `Content` item at all), disabled
//! is not hidden (a mixed selection shows `Present As` disabled), and `Content` is disabled while `Present As` is Folder.

use super::desktop::{SheafDesktop, SheafId};
#[cfg(test)]
use super::state::SheafState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    DateAdded,
    DateModified,
    DateCreated,
    Kind,
}

impl SortKey {
    pub const ALL: [SortKey; 5] = [SortKey::Name, SortKey::DateAdded, SortKey::DateModified, SortKey::DateCreated, SortKey::Kind];
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::DateAdded => "Date Added",
            SortKey::DateModified => "Date Modified",
            SortKey::DateCreated => "Date Created",
            SortKey::Kind => "Kind",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PresentAs {
    #[default]
    Folder,
    Sheaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Content {
    #[default]
    Arc,
    Grid,
    List,
    Adaptive,
}

impl Content {
    pub const ALL: [Content; 4] = [Content::Arc, Content::Grid, Content::List, Content::Adaptive];
    pub fn label(self) -> &'static str {
        match self {
            Content::Arc => "Arc",
            Content::Grid => "Grid",
            Content::List => "List",
            Content::Adaptive => "Adaptive",
        }
    }
}

/// What the right-click landed on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Folder { id: SheafId, name: String },
    File { name: String },
}

impl Entry {
    fn name(&self) -> &str {
        match self {
            Entry::Folder { name, .. } | Entry::File { name } => name,
        }
    }
}

/// The verb of a menu row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    SortBy,
    PresentAs,
    Content,
    Options,
    Open,
}

/// One row of the menu; a submenu row carries its choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub verb: Verb,
    pub label: String,
    pub enabled: bool,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub action: Action,
    pub label: String,
    pub checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Sort(SortKey),
    Present(PresentAs),
    SetContent(Content),
    /// BL4928: the Edit Widgets row's choice; the desktop toggles the widget kind itself.
    WidgetToggle,
    /// BL4949: the automatic compact arrangement of the desktop widgets.
    WidgetCompact,
}

/// The per-tile state the menu reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TileState {
    pub present_as: PresentAs,
    pub content: Content,
}

/// Build the menu for `selection` (empty: the desktop itself). `sort` is the desktop's current sort key; `tile` the state
/// of the selected folder (the first folder of a mixed selection).
pub fn desktop_menu(selection: &[Entry], sort: SortKey, tile: TileState) -> Vec<MenuItem> {
    let folders = selection.iter().filter(|e| matches!(e, Entry::Folder { .. })).count();
    let files = selection.len() - folders;
    let mut items = vec![MenuItem {
        verb: Verb::SortBy,
        label: "Sort By".into(),
        enabled: true,
        choices: SortKey::ALL.iter().map(|&k| Choice { action: Action::Sort(k), label: k.label().into(), checked: k == sort }).collect(),
    }];
    if folders > 0 {
        let mixed = files > 0;
        items.push(MenuItem {
            verb: Verb::PresentAs,
            label: "Present As".into(),
            enabled: !mixed,
            choices: [(PresentAs::Folder, "Folder"), (PresentAs::Sheaf, "Sheaf")]
                .iter()
                .map(|&(p, l)| Choice { action: Action::Present(p), label: l.into(), checked: p == tile.present_as })
                .collect(),
        });
        items.push(MenuItem {
            verb: Verb::Content,
            label: "Content".into(),
            enabled: !mixed && tile.present_as == PresentAs::Sheaf,
            choices: Content::ALL.iter().map(|&c| Choice { action: Action::SetContent(c), label: c.label().into(), checked: c == tile.content }).collect(),
        });
    }
    items.push(MenuItem { verb: Verb::Options, label: "Options".into(), enabled: true, choices: vec![] });
    if !selection.is_empty() {
        let label = match selection {
            [one] => format!("Open \"{}\"", one.name()),
            many => format!("Open {} Items", many.len()),
        };
        items.push(MenuItem { verb: Verb::Open, label, enabled: true, choices: vec![] });
    }
    items
}

/// The desktop's tiles as the menu changes them: the presentation of each folder tile, and the sheaves they become.
#[derive(Clone, Debug, Default)]
pub struct DesktopTiles {
    tiles: Vec<(SheafId, TileState)>,
    pub sort: Option<SortKey>,
    pub sheaves: SheafDesktop,
}

impl DesktopTiles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_folder(&mut self, id: SheafId) {
        if !self.tiles.iter().any(|(i, _)| *i == id) {
            self.tiles.push((id, TileState::default()));
        }
    }

    pub fn tile(&self, id: SheafId) -> Option<TileState> {
        self.tiles.iter().find(|(i, _)| *i == id).map(|(_, t)| *t)
    }

    /// The tile `id` is drawn as a gathered sheaf (a tablet), not a plain folder.
    pub fn is_sheaf(&self, id: SheafId) -> bool {
        self.sheaves.state(id).is_some()
    }

    /// Apply a chosen menu entry to the selected folder `id`. Present As Sheaf registers a gathered sheaf; Present As
    /// Folder removes it. Content changes only apply while the tile is a sheaf (the menu disables them otherwise).
    pub fn apply(&mut self, id: SheafId, action: Action) -> bool {
        match action {
            Action::Sort(k) => {
                self.sort = Some(k);
                true
            }
            Action::Present(p) => {
                let Some((_, t)) = self.tiles.iter_mut().find(|(i, _)| *i == id) else { return false };
                t.present_as = p;
                match p {
                    PresentAs::Sheaf => self.sheaves.add(id),
                    PresentAs::Folder => self.sheaves.remove(id),
                }
                true
            }
            Action::SetContent(c) => {
                let Some((_, t)) = self.tiles.iter_mut().find(|(i, _)| *i == id) else { return false };
                if t.present_as != PresentAs::Sheaf {
                    return false;
                }
                t.content = c;
                true
            }
            // BL4928: the Edit Widgets choice is handled by the desktop's own model, not the tiles.
            Action::WidgetToggle | Action::WidgetCompact => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> Entry {
        Entry::Folder { id: 7, name: "Projects".into() }
    }
    fn file() -> Entry {
        Entry::File { name: "notes.txt".into() }
    }
    fn verbs(m: &[MenuItem]) -> Vec<Verb> {
        m.iter().map(|i| i.verb).collect()
    }
    fn item(m: &[MenuItem], v: Verb) -> &MenuItem {
        m.iter().find(|i| i.verb == v).unwrap()
    }

    #[test]
    fn bl1657_folder_selection_shows_every_item_content_disabled_while_folder() {
        let m = desktop_menu(&[folder()], SortKey::Name, TileState::default());
        assert_eq!(verbs(&m), [Verb::SortBy, Verb::PresentAs, Verb::Content, Verb::Options, Verb::Open]);
        assert!(m.iter().all(|i| i.verb == Verb::Content || i.enabled));
        assert!(!item(&m, Verb::Content).enabled, "Content is disabled when Present As is Folder");
        assert_eq!(item(&m, Verb::Open).label, "Open \"Projects\"");
        let sort: Vec<_> = item(&m, Verb::SortBy).choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(sort, ["Name", "Date Added", "Date Modified", "Date Created", "Kind"]);
        let present: Vec<_> = item(&m, Verb::PresentAs).choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(present, ["Folder", "Sheaf"]);
        let content: Vec<_> = item(&m, Verb::Content).choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(content, ["Arc", "Grid", "List", "Adaptive"]);
        assert!(item(&m, Verb::SortBy).choices[0].checked && item(&m, Verb::PresentAs).choices[0].checked);
        // as a sheaf, Content enables
        let s = desktop_menu(&[folder()], SortKey::Kind, TileState { present_as: PresentAs::Sheaf, content: Content::Adaptive });
        assert!(item(&s, Verb::Content).enabled);
        assert!(item(&s, Verb::Content).choices[3].checked);
        assert!(item(&s, Verb::SortBy).choices[4].checked);
    }

    #[test]
    fn bl1657_file_selection_has_no_present_as_or_content_item_at_all() {
        let m = desktop_menu(&[file()], SortKey::Name, TileState::default());
        assert_eq!(verbs(&m), [Verb::SortBy, Verb::Options, Verb::Open]);
        assert_eq!(item(&m, Verb::Open).label, "Open \"notes.txt\"");
    }

    #[test]
    fn bl1657_mixed_selection_shows_present_as_disabled_not_hidden() {
        let m = desktop_menu(&[folder(), file()], SortKey::Name, TileState::default());
        assert_eq!(verbs(&m), [Verb::SortBy, Verb::PresentAs, Verb::Content, Verb::Options, Verb::Open]);
        assert!(!item(&m, Verb::PresentAs).enabled, "present and disabled");
        assert!(!item(&m, Verb::Content).enabled);
        assert!(item(&m, Verb::SortBy).enabled && item(&m, Verb::Options).enabled);
        assert_eq!(item(&m, Verb::Open).label, "Open 2 Items");
    }

    #[test]
    fn bl1657_empty_selection_is_the_desktop_menu_without_verbs_that_need_an_item() {
        let m = desktop_menu(&[], SortKey::Name, TileState::default());
        assert_eq!(verbs(&m), [Verb::SortBy, Verb::Options]);
    }

    #[test]
    fn bl1657_choosing_present_as_sheaf_changes_the_tile_state() {
        let mut d = DesktopTiles::new();
        d.add_folder(7);
        assert_eq!(d.tile(7).unwrap().present_as, PresentAs::Folder);
        assert_eq!(d.sheaves.state(7), None, "a plain folder tile has no sheaf");
        let m = desktop_menu(&[folder()], SortKey::Name, d.tile(7).unwrap());
        let sheaf = item(&m, Verb::PresentAs).choices.iter().find(|c| c.label == "Sheaf").unwrap().action;
        assert!(d.apply(7, sheaf));
        assert_eq!(d.tile(7).unwrap().present_as, PresentAs::Sheaf);
        assert_eq!(d.sheaves.state(7), Some(SheafState::Gathered), "it is now a gathered sheaf (a tablet)");
        // Content now applies
        assert!(item(&desktop_menu(&[folder()], SortKey::Name, d.tile(7).unwrap()), Verb::Content).enabled);
        assert!(d.apply(7, Action::SetContent(Content::List)));
        assert_eq!(d.tile(7).unwrap().content, Content::List);
        // back to Folder removes the sheaf and Content stops applying
        assert!(d.apply(7, Action::Present(PresentAs::Folder)));
        assert_eq!(d.sheaves.state(7), None);
        assert!(!d.apply(7, Action::SetContent(Content::Grid)), "Content does not apply to a plain folder");
    }
}
