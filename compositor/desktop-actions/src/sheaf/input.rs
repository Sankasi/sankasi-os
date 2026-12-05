//! Sheaf gestures (desktop-sheaf.md 7.2). Pure model: a pointer stream in, desktop actions out.
//!
//! | Gesture | Action |
//! |---|---|
//! | click a card | `OpenItem` |
//! | click the contracted tablet | `Gather` |
//! | click any other desktop point | `Gather` |
//! | click another sheaf's tile | `Gather` this, `Unfurl` that (same instant: one sheaf at a time) |
//! | drag a card | `BeginItemDrag`: a normal item drag with the sheaf as its origin; no tear-out gesture; the count updates on drop |
//! | drag the contracted tablet | `MoveSheaf`, as any tile |
//! | double-click the tablet | `OpenFolderInBrowser` |
//!
//! Clicking a *gathered* tablet unfurls it (section 7.4: Space on the tablet unfurls; the pointer does the same).
//! The overflow card (the twelfth of a folder with more than twelve items) opens the folder in a browser window.

use super::arc::{Point, Rect};
use super::hit::{SheafHit, Target};
use super::keys::{self, Focus, Key, KeyIntent};
use super::state::{Intent, SheafState};
use std::path::PathBuf;

pub use super::desktop::SheafId;

/// Cards a sheaf shows: 11 plus the overflow card above 12 items (section 4.4).
pub const MAX_CARDS: usize = 12;
/// Pointer travel before a press becomes a drag, points.
pub const DRAG_SLOP: f64 = 4.0;
/// Two clicks on the tablet within this many milliseconds (and `DRAG_SLOP`) are a double-click.
pub const DOUBLE_CLICK_MS: u64 = 400;

/// The MIME type of an item drag, the one apps/files offers (`window.start_drag(&["text/uri-list"], ..)`).
pub const DRAG_MIME: &str = "text/uri-list";

/// What a drag carries: the same bytes a drag from an apps/files window carries
/// (`Model::drag_uri_list_payload`: a `file://` URI, CRLF terminated per RFC 2483).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDragPayload {
    pub mime_types: Vec<String>,
    pub bytes: Vec<u8>,
}

impl ItemDragPayload {
    pub fn for_path(path: &std::path::Path) -> Option<Self> {
        let uri = url::Url::from_file_path(path).ok()?.to_string();
        Some(ItemDragPayload { mime_types: vec![DRAG_MIME.to_string()], bytes: format!("{}\r\n", uri).into_bytes() })
    }
}

/// How an item drag ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOutcome {
    /// The item left the folder: the count goes down.
    Moved,
    /// A copy, or a drop back where it came from: the count is unchanged.
    Copied,
    Cancelled,
}

/// A pointer event of the synthetic (or real) pointer, in desktop points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Down(Point),
    Move(Point),
    Up(Point),
}

/// What the desktop must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenItem { sheaf: SheafId, index: usize, path: PathBuf },
    OpenFolderInBrowser { sheaf: SheafId },
    Unfurl { sheaf: SheafId },
    Gather { sheaf: SheafId },
    /// A card drag began: a normal item drag, the sheaf is only its origin.
    BeginItemDrag { sheaf: SheafId, index: usize, payload: ItemDragPayload },
    /// The tablet is being dragged: the sheaf's tile is now `tile`.
    MoveSheaf { sheaf: SheafId, tile: Rect },
    /// The item count changed after a drop.
    CountChanged { sheaf: SheafId, count: usize },
}

struct Entry {
    id: SheafId,
    hit: SheafHit,
    items: Vec<PathBuf>,
    desktop: Rect,
    pitch: f64,
    focus: Focus,
}

#[derive(Clone, Copy, Debug)]
enum Press {
    Card { sheaf: usize, card: usize },
    Tablet { sheaf: usize, grab: Point },
    Empty,
}

struct ActiveDrag {
    sheaf: usize,
    card: usize,
}

/// All the sheaves of a desktop with the pointer gestures between them.
#[derive(Default)]
pub struct SheafSet {
    entries: Vec<Entry>,
    press: Option<(Press, Point, bool)>, // (target, down position, dragging)
    last_click: Option<(usize, u64, Point)>,
    item_drag: Option<ActiveDrag>,
}

fn cards_for(items: usize) -> usize {
    items.min(MAX_CARDS)
}

impl SheafSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, id: SheafId, tile: Rect, desktop: Rect, pitch: f64, items: Vec<PathBuf>) {
        let hit = SheafHit::new(tile, desktop, pitch, cards_for(items.len()));
        self.entries.push(Entry { id, hit, items, desktop, pitch, focus: Focus::Tablet });
    }

    fn index(&self, id: SheafId) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    /// Stop presenting `id` as a sheaf (Present As Folder). A press in progress on it is dropped.
    pub fn remove(&mut self, id: SheafId) {
        if let Some(i) = self.index(id) {
            self.entries.remove(i);
            self.press = None;
            self.last_click = None;
            self.item_drag = None;
        }
    }

    pub fn contains(&self, id: SheafId) -> bool {
        self.index(id).is_some()
    }

    /// Ids of the sheaves, in the order they were added.
    pub fn ids(&self) -> Vec<SheafId> {
        self.entries.iter().map(|e| e.id).collect()
    }

    /// The sheaf that is unfurled or unfurling, if any (at most one at rest: section 8.3).
    pub fn open_sheaf(&self) -> Option<SheafId> {
        self.entries
            .iter()
            .find(|e| e.hit.machine().effective_target() == Intent::Unfurl || e.hit.state() != SheafState::Gathered)
            .map(|e| e.id)
    }

    /// Does a card or a tablet of any sheaf lie under `p`?
    pub fn hits(&self, p: Point) -> bool {
        self.target_at(p).is_some()
    }

    /// The sheaf tile moved to `tile` (a drop on the grid): the arc follows.
    pub fn move_sheaf(&mut self, id: SheafId, tile: Rect) {
        if let Some(i) = self.index(id) {
            let e = &mut self.entries[i];
            e.hit.move_to(tile, e.desktop, e.pitch);
        }
    }

    /// The folder's contents changed on disk: the items and the card count follow, the state stays.
    pub fn set_items(&mut self, id: SheafId, items: Vec<PathBuf>) {
        if let Some(i) = self.index(id) {
            let e = &mut self.entries[i];
            e.hit.set_card_count(cards_for(items.len()), e.desktop, e.pitch);
            e.items = items;
        }
    }

    /// The desktop was resized: every arc is laid out against the new bounds.
    pub fn set_desktop(&mut self, desktop: Rect) {
        for e in &mut self.entries {
            e.desktop = desktop;
            let tile = e.hit.tile();
            e.hit.move_to(tile, desktop, e.pitch);
        }
    }

    pub fn items(&self, id: SheafId) -> Option<&[PathBuf]> {
        self.index(id).map(|i| self.entries[i].items.as_slice())
    }

    /// Gather every sheaf that is open (Escape, click-away); the actions are the gathers issued.
    pub fn gather_all(&mut self) -> Vec<Action> {
        let mut out = vec![];
        for e in &mut self.entries {
            if e.hit.machine().effective_target() == Intent::Unfurl {
                e.hit.request(Intent::Gather);
                out.push(Action::Gather { sheaf: e.id });
            }
        }
        out
    }

    pub fn state(&self, id: SheafId) -> Option<SheafState> {
        self.index(id).map(|i| self.entries[i].hit.state())
    }
    pub fn hit_model(&self, id: SheafId) -> Option<&SheafHit> {
        self.index(id).map(|i| &self.entries[i].hit)
    }
    /// Where keyboard focus is in sheaf `id`; a sheaf that is not unfurled holds it on the tablet.
    pub fn focus(&self, id: SheafId) -> Option<Focus> {
        let e = &self.entries[self.index(id)?];
        Some(if matches!(e.hit.state(), SheafState::Unfurled | SheafState::Unfurling) { e.focus } else { Focus::Tablet })
    }

    /// A key press in sheaf `id` (section 7.4): moves focus along the arc and/or asks for an action.
    pub fn key(&mut self, id: SheafId, key: Key) -> Vec<Action> {
        let Some(i) = self.index(id) else { return vec![] };
        let e = &self.entries[i];
        let overflow = e.items.len() > MAX_CARDS;
        let (focus, intent) = keys::on_key(e.focus, key, e.hit.state(), e.hit.n_cards(), overflow);
        self.entries[i].focus = focus;
        match intent {
            None => vec![],
            Some(KeyIntent::OpenFolder) => vec![Action::OpenFolderInBrowser { sheaf: id }],
            Some(KeyIntent::OpenItem(n)) => self.entries[i].items.get(n).map(|path| Action::OpenItem { sheaf: id, index: n, path: path.clone() }).into_iter().collect(),
            Some(KeyIntent::Unfurl) => self.toggle(i),
            Some(KeyIntent::Gather) => {
                // BL2060: Escape during an active item drag cancels the drag and restores
                // the card; the sheaf stays open and does not gather. Only when there is no
                // drag in progress does Escape gather as before.
                if self.item_drag.is_some() {
                    self.item_drag = None;
                    vec![]
                } else {
                    self.entries[i].hit.request(Intent::Gather);
                    vec![Action::Gather { sheaf: id }]
                }
            }
        }
    }

    pub fn item_count(&self, id: SheafId) -> Option<usize> {
        self.index(id).map(|i| self.entries[i].items.len())
    }
    pub fn tick(&mut self, dt_ms: u32) {
        for e in &mut self.entries {
            e.hit.tick(dt_ms);
        }
    }
    /// Sheaves heading for (or at) unfurled.
    fn unfurling(&self) -> Vec<usize> {
        (0..self.entries.len()).filter(|&i| self.entries[i].hit.machine().effective_target() == Intent::Unfurl).collect()
    }

    /// Toggle sheaf `i`; unfurling it gathers every other unfurled sheaf in the same call (section 8.3).
    /// Returns the actions that describes: a gather for each sheaf that was heading unfurled and now heads gathered,
    /// an unfurl for each that now heads unfurled.
    fn toggle(&mut self, i: usize) -> Vec<Action> {
        let before: Vec<Intent> = self.entries.iter().map(|e| e.hit.machine().effective_target()).collect();
        self.entries[i].hit.toggle();
        if self.entries[i].hit.machine().effective_target() == Intent::Unfurl {
            for j in 0..self.entries.len() {
                if j != i && self.entries[j].hit.machine().effective_target() == Intent::Unfurl {
                    self.entries[j].hit.request(Intent::Gather);
                }
            }
        }
        let mut out = vec![];
        for (j, e) in self.entries.iter().enumerate() {
            let now = e.hit.machine().effective_target();
            if now != before[j] {
                out.push(if now == Intent::Unfurl { Action::Unfurl { sheaf: e.id } } else { Action::Gather { sheaf: e.id } });
            }
        }
        // gathers first: the outgoing sheaf is reported before the incoming one
        out.sort_by_key(|a| matches!(a, Action::Unfurl { .. }));
        out
    }

    /// What is under `p`: an unfurled sheaf's cards beat every tablet; then the tablets.
    fn target_at(&self, p: Point) -> Option<(usize, Target)> {
        for (i, e) in self.entries.iter().enumerate() {
            if let Some(Target::Card(c)) = e.hit.hit(p) {
                return Some((i, Target::Card(c)));
            }
        }
        self.entries.iter().enumerate().find_map(|(i, e)| (e.hit.hit(p) == Some(Target::Tablet)).then_some((i, Target::Tablet)))
    }

    pub fn pointer(&mut self, ev: Pointer, now_ms: u64) -> Vec<Action> {
        match ev {
            Pointer::Down(p) => {
                let press = match self.target_at(p) {
                    Some((sheaf, Target::Card(card))) => Press::Card { sheaf, card },
                    Some((sheaf, Target::Tablet)) => {
                        let t = self.entries[sheaf].hit.tile();
                        Press::Tablet { sheaf, grab: Point { x: p.x - t.x, y: p.y - t.y } }
                    }
                    None => Press::Empty,
                };
                self.press = Some((press, p, false));
                vec![]
            }
            Pointer::Move(p) => {
                let Some((press, down, dragging)) = self.press else { return vec![] };
                let moved = ((p.x - down.x).powi(2) + (p.y - down.y).powi(2)).sqrt();
                match press {
                    Press::Card { sheaf, card } if !dragging && moved >= DRAG_SLOP => {
                        self.press = Some((press, down, true));
                        let e = &self.entries[sheaf];
                        // The overflow card is not an item: it cannot be dragged.
                        if e.items.len() > MAX_CARDS && card == MAX_CARDS - 1 {
                            return vec![];
                        }
                        let Some(payload) = e.items.get(card).and_then(|path| ItemDragPayload::for_path(path)) else { return vec![] };
                        self.item_drag = Some(ActiveDrag { sheaf, card });
                        vec![Action::BeginItemDrag { sheaf: e.id, index: card, payload }]
                    }
                    Press::Tablet { sheaf, grab } if dragging || moved >= DRAG_SLOP => {
                        self.press = Some((press, down, true));
                        let e = &mut self.entries[sheaf];
                        let t = e.hit.tile();
                        let tile = Rect::new(p.x - grab.x, p.y - grab.y, t.w, t.h);
                        e.hit.move_to(tile, e.desktop, e.pitch);
                        vec![Action::MoveSheaf { sheaf: e.id, tile }]
                    }
                    _ => vec![],
                }
            }
            Pointer::Up(p) => {
                let Some((press, _, dragging)) = self.press.take() else { return vec![] };
                if dragging {
                    return vec![];
                }
                match press {
                    Press::Card { sheaf, card } => {
                        let e = &self.entries[sheaf];
                        if e.items.len() > MAX_CARDS && card == MAX_CARDS - 1 {
                            vec![Action::OpenFolderInBrowser { sheaf: e.id }]
                        } else {
                            e.items.get(card).map(|path| Action::OpenItem { sheaf: e.id, index: card, path: path.clone() }).into_iter().collect()
                        }
                    }
                    Press::Tablet { sheaf, .. } => {
                        // A second click on the same tablet inside the double-click window opens the folder; the first
                        // click's toggle is undone so the sheaf ends as it was.
                        if let Some((prev, at, pp)) = self.last_click.take() {
                            if prev == sheaf && now_ms.saturating_sub(at) <= DOUBLE_CLICK_MS && ((p.x - pp.x).powi(2) + (p.y - pp.y).powi(2)).sqrt() <= DRAG_SLOP {
                                let mut out = self.toggle(sheaf);
                                out.push(Action::OpenFolderInBrowser { sheaf: self.entries[sheaf].id });
                                return out;
                            }
                        }
                        self.last_click = Some((sheaf, now_ms, p));
                        self.toggle(sheaf)
                    }
                    Press::Empty => {
                        self.last_click = None;
                        let mut out = vec![];
                        for i in self.unfurling() {
                            self.entries[i].hit.request(Intent::Gather);
                            out.push(Action::Gather { sheaf: self.entries[i].id });
                        }
                        out
                    }
                }
            }
        }
    }

    /// The card drag ended. A move out of the folder drops the item from the sheaf and the count follows.
    pub fn on_drop(&mut self, outcome: DropOutcome) -> Vec<Action> {
        let Some(d) = self.item_drag.take() else { return vec![] };
        if outcome != DropOutcome::Moved {
            return vec![];
        }
        let e = &mut self.entries[d.sheaf];
        if d.card < e.items.len() {
            e.items.remove(d.card);
        }
        e.hit.set_card_count(cards_for(e.items.len()), e.desktop, e.pitch);
        vec![Action::CountChanged { sheaf: e.id, count: e.items.len() }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // a whole transition at the stagger cap (section 5.1): the base duration plus 70 ms (unfurl) or 50 ms (gather)
    const UNFURL_MS: u32 = crate::sheaf::state::UNFURL_MS + 70;
    const GATHER_MS: u32 = crate::sheaf::state::GATHER_MS + 50;

    const PITCH: f64 = 96.0;
    fn desk() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }
    fn items(n: usize) -> Vec<PathBuf> {
        (0..n).map(|i| PathBuf::from(format!("/home/u/Documents/My Folder/file {i} \u{e9}.txt"))).collect()
    }
    /// sheaf 1 at (900, 600), sheaf 2 well away at (300, 300).
    fn set() -> SheafSet {
        let mut s = SheafSet::new();
        s.add(1, Rect::new(900.0, 600.0, 88.0, 88.0), desk(), PITCH, items(5));
        s.add(2, Rect::new(300.0, 300.0, 88.0, 88.0), desk(), PITCH, items(3));
        s
    }
    fn click(s: &mut SheafSet, p: Point, t: u64) -> Vec<Action> {
        let mut out = s.pointer(Pointer::Down(p), t);
        out.extend(s.pointer(Pointer::Up(p), t));
        out
    }
    fn unfurl_1(s: &mut SheafSet) {
        let c = s.hit_model(1).unwrap().tile().centre();
        assert_eq!(click(s, c, 0), vec![Action::Unfurl { sheaf: 1 }]);
        s.tick(UNFURL_MS);
        assert_eq!(s.state(1), Some(SheafState::Unfurled));
    }
    fn card_centre(s: &SheafSet, sheaf: SheafId, i: usize) -> Point {
        s.hit_model(sheaf).unwrap().arc_frames()[i].centre
    }

    /// A point on card `i` that no card above it covers: its centre pushed along the arc towards the open end (past the
    /// last card there is nothing). Dense arcs (12 cards) overlap their neighbours, as the spec accepts.
    fn exposed(s: &SheafSet, sheaf: SheafId, i: usize) -> Point {
        let f = s.hit_model(sheaf).unwrap().arc_frames()[i];
        let a = f.angle_deg.to_radians();
        Point { x: f.centre.x + a.cos() * 30.0, y: f.centre.y + a.sin() * 30.0 }
    }

    #[test]
    fn gesture_1_click_a_card_opens_the_item() {
        let mut s = set();
        unfurl_1(&mut s);
        let p = card_centre(&s, 1, 2);
        let out = click(&mut s, p, 1000);
        assert_eq!(out, vec![Action::OpenItem { sheaf: 1, index: 2, path: items(5)[2].clone() }]);
        assert_eq!(s.state(1), Some(SheafState::Unfurled), "opening an item leaves the arc as it is");
    }

    #[test]
    fn gesture_2_click_the_contracted_tablet_gathers() {
        let mut s = set();
        unfurl_1(&mut s);
        let c = s.hit_model(1).unwrap().tile().centre();
        assert_eq!(click(&mut s, c, 1000), vec![Action::Gather { sheaf: 1 }]);
        s.tick(GATHER_MS);
        assert_eq!(s.state(1), Some(SheafState::Gathered));
    }

    #[test]
    fn gesture_3_click_any_other_desktop_point_gathers() {
        let mut s = set();
        unfurl_1(&mut s);
        assert_eq!(click(&mut s, Point { x: 1700.0, y: 900.0 }, 1000), vec![Action::Gather { sheaf: 1 }]);
        s.tick(GATHER_MS);
        assert_eq!(s.state(1), Some(SheafState::Gathered));
        // with nothing unfurled an empty click does nothing
        assert_eq!(click(&mut s, Point { x: 1700.0, y: 900.0 }, 2000), vec![]);
    }

    #[test]
    fn gesture_4_click_another_sheafs_tile_gathers_this_one_and_unfurls_that_one() {
        let mut s = set();
        unfurl_1(&mut s);
        let other = s.hit_model(2).unwrap().tile().centre();
        let out = click(&mut s, other, 1000);
        assert_eq!(out, vec![Action::Gather { sheaf: 1 }, Action::Unfurl { sheaf: 2 }]);
        assert_eq!(s.state(1), Some(SheafState::Gathering));
        assert_eq!(s.state(2), Some(SheafState::Unfurling), "both start in the same call");
        for _ in 0..30 {
            s.tick(10);
            let unfurled = [1, 2].iter().filter(|&&i| s.state(i) == Some(SheafState::Unfurled)).count();
            assert!(unfurled <= 1);
        }
        assert_eq!((s.state(1), s.state(2)), (Some(SheafState::Gathered), Some(SheafState::Unfurled)));
    }

    #[test]
    fn gesture_5_dragging_a_card_is_a_normal_item_drag_and_the_count_updates_on_drop() {
        let mut s = set();
        unfurl_1(&mut s);
        let from = card_centre(&s, 1, 1);
        assert_eq!(s.pointer(Pointer::Down(from), 1000), vec![]);
        assert_eq!(s.pointer(Pointer::Move(Point { x: from.x + 2.0, y: from.y }), 1010), vec![], "under the slop it is still a click");
        let out = s.pointer(Pointer::Move(Point { x: from.x + 30.0, y: from.y + 10.0 }), 1020);
        let expected = ItemDragPayload::for_path(&items(5)[1]).unwrap();
        assert_eq!(out, vec![Action::BeginItemDrag { sheaf: 1, index: 1, payload: expected.clone() }]);
        // no tear-out: the sheaf is untouched until the drop decides
        assert_eq!(s.item_count(1), Some(5));
        assert_eq!(s.state(1), Some(SheafState::Unfurled));
        assert_eq!(s.pointer(Pointer::Up(Point { x: from.x + 30.0, y: from.y + 10.0 }), 1100), vec![], "releasing a drag opens nothing");
        assert_eq!(s.on_drop(DropOutcome::Moved), vec![Action::CountChanged { sheaf: 1, count: 4 }]);
        assert_eq!(s.item_count(1), Some(4));
        assert_eq!(s.hit_model(1).unwrap().n_cards(), 4);
        // a cancelled or copied drag leaves the count alone
        let from = card_centre(&s, 1, 0);
        s.pointer(Pointer::Down(from), 2000);
        s.pointer(Pointer::Move(Point { x: from.x + 40.0, y: from.y }), 2010);
        s.pointer(Pointer::Up(from), 2020);
        assert_eq!(s.on_drop(DropOutcome::Cancelled), vec![]);
        assert_eq!(s.item_count(1), Some(4));
    }


    /// BL2060: dragging card 3 out of an unfurled arc is a normal item drag;
    /// the sheaf stays open, the count drops on drop, and the arc re-lays out.
    /// Escape during the drag cancels it and restores the card without gathering.
    #[test]
    fn bl2060_drag_card_3_out_of_arc_updates_count_and_escape_restores() {
        let mut s = set();
        unfurl_1(&mut s);
        // Record card 3 position before drag for re-layout assertion
        let card3_before = s.hit_model(1).unwrap().arc_frames()[3].centre;
        let from = card_centre(&s, 1, 3);
        assert_eq!(s.pointer(Pointer::Down(from), 1000), vec![]);
        let out = s.pointer(Pointer::Move(Point { x: from.x + 40.0, y: from.y + 20.0 }), 1020);
        assert!(out.iter().any(|a| matches!(a, Action::BeginItemDrag { index: 3, .. })), "BL2060: must begin drag of card 3, got {out:?}");
        // Arc stays open during drag
        assert_eq!(s.state(1), Some(SheafState::Unfurled), "BL2060: arc must stay open during drag");
        assert_eq!(s.item_count(1), Some(5), "BL2060: count unchanged until drop");
        // Drop: count drops by one, arc re-lays out (card positions change)
        assert_eq!(s.on_drop(DropOutcome::Moved), vec![Action::CountChanged { sheaf: 1, count: 4 }]);
        assert_eq!(s.item_count(1), Some(4), "BL2060: count must drop by one after move");
        assert_eq!(s.hit_model(1).unwrap().n_cards(), 4, "BL2060: hit model must reflect new count");
        assert_eq!(s.state(1), Some(SheafState::Unfurled), "BL2060: arc must still be open after drop");
        // Re-layout: remaining cards shift; card 2 (now the outermost) is not where card 3 was
        let card2_after = s.hit_model(1).unwrap().arc_frames()[2].centre;
        assert!((card2_after.x - card3_before.x).abs() > 1.0 || (card2_after.y - card3_before.y).abs() > 1.0,
            "BL2060: arc must re-lay out after card removal");
        // Escape during active drag cancels and restores the card
        let from2 = card_centre(&s, 1, 1);
        s.pointer(Pointer::Down(from2), 2000);
        s.pointer(Pointer::Move(Point { x: from2.x + 40.0, y: from2.y }), 2010);
        assert_eq!(s.key(1, Key::Escape), vec![], "BL2060: Escape during drag must cancel without gathering");
        assert_eq!(s.state(1), Some(SheafState::Unfurled), "BL2060: arc must stay open after Escape-cancelled drag");
        assert_eq!(s.item_count(1), Some(4), "BL2060: count unchanged after cancelled drag");
    }
    #[test]
    fn a_card_drag_payload_is_what_a_files_window_drag_carries() {
        // apps/files: window.start_drag(&["text/uri-list"], ..) with Model::drag_uri_list_payload():
        // `url::Url::from_file_path(path)` + "\r\n"
        let path = std::path::Path::new("/home/u/Documents/My Folder/file 0 \u{e9}.txt");
        let p = ItemDragPayload::for_path(path).unwrap();
        assert_eq!(p.mime_types, vec!["text/uri-list".to_string()]);
        assert_eq!(p.bytes, b"file:///home/u/Documents/My%20Folder/file%200%20%C3%A9.txt\r\n".to_vec());
    }

    #[test]
    fn gesture_6_dragging_the_contracted_tablet_moves_the_sheaf() {
        let mut s = set();
        unfurl_1(&mut s);
        let c = s.hit_model(1).unwrap().tile().centre();
        s.pointer(Pointer::Down(c), 1000);
        let to = Point { x: c.x - 200.0, y: c.y - 150.0 };
        let out = s.pointer(Pointer::Move(to), 1020);
        let tile = s.hit_model(1).unwrap().tile();
        assert_eq!(out, vec![Action::MoveSheaf { sheaf: 1, tile }]);
        assert!((tile.centre().x - to.x).abs() < 1e-9 && (tile.centre().y - to.y).abs() < 1e-9, "the tile follows the pointer by the grab offset");
        assert_eq!(s.pointer(Pointer::Up(to), 1100), vec![], "letting go of a drag toggles nothing");
        assert_eq!(s.state(1), Some(SheafState::Unfurled));
        // the arc moved with it: its first card is hittable at the new place
        let p = card_centre(&s, 1, 0);
        assert_eq!(click(&mut s, p, 2000), vec![Action::OpenItem { sheaf: 1, index: 0, path: items(5)[0].clone() }]);
    }

    #[test]
    fn gesture_7_double_click_the_tablet_opens_the_folder_in_a_browser_window() {
        let mut s = set();
        let c = s.hit_model(1).unwrap().tile().centre();
        assert_eq!(click(&mut s, c, 1000), vec![Action::Unfurl { sheaf: 1 }]);
        let out = click(&mut s, c, 1200);
        assert!(out.contains(&Action::OpenFolderInBrowser { sheaf: 1 }), "{out:?}");
        // the first click's unfurl is undone: the sheaf ends as it started
        s.tick(UNFURL_MS + GATHER_MS + 10);
        assert_eq!(s.state(1), Some(SheafState::Gathered));
        // two slow clicks are two toggles, not a double-click
        let out = click(&mut s, c, 5000);
        assert_eq!(out, vec![Action::Unfurl { sheaf: 1 }]);
        s.tick(UNFURL_MS);
        let out = click(&mut s, c, 5000 + DOUBLE_CLICK_MS + 100);
        assert_eq!(out, vec![Action::Gather { sheaf: 1 }]);
    }

    #[test]
    fn keyboard_drives_the_same_sheaf_as_the_pointer() {
        let mut s = set();
        // Space on the tablet unfurls; Right enters at the innermost card and walks the arc in index order
        assert_eq!(s.key(1, Key::Space), vec![Action::Unfurl { sheaf: 1 }]);
        s.tick(UNFURL_MS);
        assert_eq!(s.focus(1), Some(Focus::Tablet));
        let mut seen = vec![];
        for _ in 0..5 {
            s.key(1, Key::Right);
            if let Some(Focus::Card(c)) = s.focus(1) {
                seen.push(c);
            }
        }
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
        assert_eq!(s.key(1, Key::Return), vec![Action::OpenItem { sheaf: 1, index: 4, path: items(5)[4].clone() }]);
        for _ in 0..4 {
            s.key(1, Key::Left);
        }
        assert_eq!(s.focus(1), Some(Focus::Card(0)));
        s.key(1, Key::Left);
        assert_eq!(s.focus(1), Some(Focus::Tablet));
        assert_eq!(s.key(1, Key::Return), vec![Action::OpenFolderInBrowser { sheaf: 1 }]);
        // Escape gathers and focus is back on the tablet
        s.key(1, Key::Right);
        s.key(1, Key::Right);
        assert_eq!(s.key(1, Key::Escape), vec![Action::Gather { sheaf: 1 }]);
        assert_eq!(s.focus(1), Some(Focus::Tablet));
        s.tick(GATHER_MS);
        assert_eq!(s.state(1), Some(SheafState::Gathered));
        // Space on a tablet while another sheaf is unfurled gathers that one (one at a time)
        s.key(1, Key::Space);
        s.tick(UNFURL_MS);
        assert_eq!(s.key(2, Key::Space), vec![Action::Gather { sheaf: 1 }, Action::Unfurl { sheaf: 2 }]);
    }

    #[test]
    fn the_overflow_card_opens_the_folder_and_cannot_be_dragged() {
        let mut s = SheafSet::new();
        s.add(1, Rect::new(900.0, 600.0, 88.0, 88.0), desk(), PITCH, items(172));
        let c = s.hit_model(1).unwrap().tile().centre();
        click(&mut s, c, 0);
        s.tick(UNFURL_MS);
        assert_eq!(s.hit_model(1).unwrap().n_cards(), 12);
        let p = exposed(&s, 1, 11);
        assert_eq!(click(&mut s, p, 1000), vec![Action::OpenFolderInBrowser { sheaf: 1 }]);
        s.pointer(Pointer::Down(p), 2000);
        assert_eq!(s.pointer(Pointer::Move(Point { x: p.x + 30.0, y: p.y }), 2010), vec![], "the overflow card is not an item");
    }

 /// BL2060: Real drag out of an arc — dragging card 3 into a Files window
 /// through the real drag-and-drop path performs an ordinary item drag with
 /// the sheaf as origin, the sheaf's count updates on drop without gathering,
 /// the arc stays open and re-lays out with one fewer card.
 #[test]
 fn bl2060_drag_card_out_of_arc_updates_count_and_relays_out() {
 let mut s = set();
 unfurl_1(&mut s);
 // Card 3 (index 3) is the fourth card in the arc.
 let from = exposed(&s, 1, 3);
 assert_eq!(s.item_count(1), Some(5), "BL2060: must start with 5 items");
 assert_eq!(s.state(1), Some(SheafState::Unfurled), "BL2060: sheaf must be unfurled before drag");
 // Press down on card 3.
 assert_eq!(s.pointer(Pointer::Down(from), 5000), vec![], "BL2060: press alone produces no action");
 // Drag past the slop threshold to begin an item drag.
 let drag_to = Point { x: from.x + 40.0, y: from.y + 20.0 };
 let out = s.pointer(Pointer::Move(drag_to), 5020);
 assert_eq!(out.len(), 1, "BL2060: drag past slop must produce exactly one action");
 match &out[0] {
 Action::BeginItemDrag { sheaf, index, payload } => {
 assert_eq!(*sheaf, 1, "BL2060: drag must originate from sheaf 1");
 assert_eq!(*index, 3, "BL2060: drag must carry card index 3");
 assert!(!payload.mime_types.is_empty(), "BL2060: drag payload must have MIME types");
 }
 other => panic!("BL2060: expected BeginItemDrag, got {:?}", other),
 }
 // The sheaf is untouched during the drag (no tear-out).
 assert_eq!(s.item_count(1), Some(5), "BL2060: count must not change during drag");
 assert_eq!(s.state(1), Some(SheafState::Unfurled), "BL2060: sheaf must stay unfurled during drag");
 // Release the pointer (simulating drop onto a Files window).
 assert_eq!(
 s.pointer(Pointer::Up(drag_to), 5100), vec![],
 "BL2060: releasing a drag opens nothing"
 );
 // The drop outcome is Moved (the file arrived in the target folder).
 let drop_actions = s.on_drop(DropOutcome::Moved);
 assert_eq!(
 drop_actions, vec![Action::CountChanged { sheaf: 1, count: 4 }],
 "BL2060: drop must emit CountChanged with count 4"
 );
 // The source count dropped by one.
 assert_eq!(s.item_count(1), Some(4), "BL2060: source count must be 4 after drop");
 // The arc stays open (did not gather).
 assert_eq!(
 s.state(1), Some(SheafState::Unfurled),
 "BL2060: arc must stay open after drop (no gathering)"
 );
 // The arc re-lays out with one fewer card.
 assert_eq!(
 s.hit_model(1).unwrap().n_cards(), 4,
 "BL2060: arc must re-lay out with 4 cards after drop"
 );
 }
}
