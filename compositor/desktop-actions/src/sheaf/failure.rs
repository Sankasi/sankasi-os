//! Sheaf failure states (desktop-sheaf.md 11.1 and 12). Pure model: failure is scoped to
//! the item or the folder, never to the desktop plane.

use super::arc::Point;
use super::state::{Intent, SheafMachine, SheafState};

/// A deleted card fades out over this long (section 12).
pub const CARD_FADE_MS: u32 = 120;

/// What the desktop shows for this tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileKind {
    Sheaf,
    /// An ordinary tile; the sheaf is gone but the tile keeps its position.
    OrdinaryTile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderEvent {
    /// The folder became empty.
    Emptied,
    /// The folder holds one item.
    SingleItem,
    /// The folder changed (file added, removed, renamed): refresh in place.
    Changed { count: usize },
    /// A card's item was deleted while the arc is open.
    ItemDeleted { index: usize },
    /// The display arrangement changed.
    DisplayChanged,
    /// The folder's provider is unreachable (named reason), or reachable again.
    ProviderUnreachable { reason: String },
    ProviderReachable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// Opening failed with a named reason.
    Unreachable(String),
    /// There is no sheaf any more (ordinary tile).
    NotASheaf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheafModel {
    pub tile: TileKind,
    pub count: usize,
    pub machine: SheafMachine,
    /// The tablet and cards carry a stale mark; the reason is named.
    pub stale_reason: Option<String>,
    /// Cards fading out: (card index, elapsed ms).
    pub fading: Vec<(usize, u32)>,
    /// Number of times the arc was re-laid out (count changes while open).
    pub relayouts: u32,
    /// After a display change the sheaf gathers, then must be restored at the nearest free tile.
    pub restore_pending: bool,
}

impl SheafModel {
    pub fn new(count: usize) -> Self {
        let tile = if count >= 2 { TileKind::Sheaf } else { TileKind::OrdinaryTile };
        SheafModel {
            tile,
            count,
            machine: SheafMachine::new(),
            stale_reason: None,
            fading: Vec::new(),
            relayouts: 0,
            restore_pending: false,
        }
    }

    pub fn is_stale(&self) -> bool {
        self.stale_reason.is_some()
    }

    /// Toggle (open/close). Opening an unreachable folder fails with the named reason.
    pub fn toggle(&mut self) -> Result<(), OpenError> {
        if self.tile != TileKind::Sheaf {
            return Err(OpenError::NotASheaf);
        }
        if self.machine.effective_target() == Intent::Gather {
            if let Some(r) = &self.stale_reason {
                return Err(OpenError::Unreachable(r.clone()));
            }
        }
        self.machine.toggle();
        Ok(())
    }

    fn disband(&mut self) {
        self.tile = TileKind::OrdinaryTile;
        self.machine = SheafMachine::new();
        self.fading.clear();
    }

    pub fn apply(&mut self, ev: FolderEvent) {
        if self.tile != TileKind::Sheaf {
            return;
        }
        match ev {
            FolderEvent::Emptied => {
                self.count = 0;
                self.disband();
            }
            FolderEvent::SingleItem => {
                self.count = 1;
                self.disband();
            }
            FolderEvent::Changed { count } => {
                self.count = count;
                if count == 0 || count == 1 {
                    self.disband();
                } else {
                    // Refreshed in place: the arc re-lays out at the new count, the sheaf stays open.
                    self.relayouts += 1;
                }
            }
            FolderEvent::ItemDeleted { index } => {
                if !self.fading.iter().any(|(i, _)| *i == index) {
                    self.fading.push((index, 0));
                }
            }
            FolderEvent::DisplayChanged => {
                if self.machine.target() == Intent::Unfurl || self.machine.effective_target() == Intent::Unfurl {
                    self.machine.request(Intent::Gather);
                }
                self.restore_pending = true;
            }
            FolderEvent::ProviderUnreachable { reason } => self.stale_reason = Some(reason),
            FolderEvent::ProviderReachable => self.stale_reason = None,
        }
    }

    /// Advance time: finishes fades (the count drops and the arc re-lays out) and the machine.
    pub fn tick(&mut self, dt_ms: u32) {
        self.machine.tick(dt_ms);
        let mut done = 0u32;
        for f in self.fading.iter_mut() {
            f.1 += dt_ms;
        }
        self.fading.retain(|f| {
            if f.1 >= CARD_FADE_MS {
                done += 1;
                false
            } else {
                true
            }
        });
        if done > 0 {
            self.count = self.count.saturating_sub(done as usize);
            if self.count < 2 {
                self.disband();
            } else {
                self.relayouts += 1;
            }
        }
    }

    /// Opacity of a fading card, 1.0 -> 0.0 across `CARD_FADE_MS`.
    pub fn card_opacity(&self, index: usize) -> f32 {
        self.fading
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, e)| 1.0 - (*e as f32 / CARD_FADE_MS as f32).min(1.0))
            .unwrap_or(1.0)
    }

    /// Once the sheaf is gathered after a display change, the nearest free tile to restore at.
    pub fn take_restore(&mut self, origin: Point, free_tiles: &[Point]) -> Option<Point> {
        if !self.restore_pending || self.machine.state() != SheafState::Gathered {
            return None;
        }
        self.restore_pending = false;
        nearest_free_tile(origin, free_tiles)
    }
}

/// The free tile centre nearest `origin`.
pub fn nearest_free_tile(origin: Point, free_tiles: &[Point]) -> Option<Point> {
    free_tiles
        .iter()
        .copied()
        .min_by(|a, b| {
            let da = (a.x - origin.x).powi(2) + (a.y - origin.y).powi(2);
            let db = (b.x - origin.x).powi(2) + (b.y - origin.y).powi(2);
            da.partial_cmp(&db).unwrap()
        })
}

#[cfg(test)]
mod tests {
    use super::super::state::UNFURL_MS;
    use super::*;

    fn open_sheaf(count: usize) -> SheafModel {
        let mut m = SheafModel::new(count);
        m.toggle().unwrap();
        m.tick(UNFURL_MS);
        assert_eq!(m.machine.state(), SheafState::Unfurled);
        m
    }

    #[test]
    fn empty_folder_reverts_to_ordinary_tile() {
        let mut m = SheafModel::new(5);
        m.apply(FolderEvent::Emptied);
        assert_eq!(m.tile, TileKind::OrdinaryTile);
        assert_eq!(m.count, 0);
        assert_eq!(m.toggle(), Err(OpenError::NotASheaf));
    }

    #[test]
    fn single_item_folder_disbands() {
        let mut m = SheafModel::new(4);
        m.apply(FolderEvent::SingleItem);
        assert_eq!(m.tile, TileKind::OrdinaryTile);
        assert_eq!(SheafModel::new(1).tile, TileKind::OrdinaryTile);
    }

    #[test]
    fn file_added_refreshes_in_place_and_does_not_close_the_sheaf() {
        let mut m = open_sheaf(6);
        m.apply(FolderEvent::Changed { count: 7 });
        assert_eq!(m.count, 7);
        assert_eq!(m.relayouts, 1);
        assert_eq!(m.tile, TileKind::Sheaf);
        assert_eq!(m.machine.state(), SheafState::Unfurled);
        assert_eq!(m.machine.queued(), None);
    }

    #[test]
    fn deleted_card_fades_over_120ms_then_arc_relays_out_with_new_count() {
        let mut m = open_sheaf(6);
        m.apply(FolderEvent::ItemDeleted { index: 2 });
        assert_eq!(m.count, 6);
        assert_eq!(m.card_opacity(2), 1.0);
        m.tick(60);
        assert!((m.card_opacity(2) - 0.5).abs() < 1e-6);
        assert_eq!(m.count, 6);
        m.tick(CARD_FADE_MS - 60);
        assert_eq!(CARD_FADE_MS, 120);
        assert_eq!(m.count, 5);
        assert_eq!(m.relayouts, 1);
        assert!(m.fading.is_empty());
        assert_eq!(m.machine.state(), SheafState::Unfurled);
    }

    #[test]
    fn display_change_gathers_then_restores_at_nearest_free_tile() {
        let mut m = open_sheaf(6);
        m.apply(FolderEvent::DisplayChanged);
        assert_eq!(m.machine.state(), SheafState::Gathering);
        let free = [Point { x: 500.0, y: 500.0 }, Point { x: 110.0, y: 90.0 }];
        // Not yet gathered: nothing to restore.
        assert_eq!(m.take_restore(Point { x: 100.0, y: 100.0 }, &free), None);
        m.tick(190);
        assert_eq!(m.machine.state(), SheafState::Gathered);
        assert_eq!(m.take_restore(Point { x: 100.0, y: 100.0 }, &free), Some(Point { x: 110.0, y: 90.0 }));
        assert_eq!(m.take_restore(Point { x: 100.0, y: 100.0 }, &free), None);
    }

    #[test]
    fn unreachable_provider_marks_stale_and_opening_names_the_reason() {
        let mut m = SheafModel::new(6);
        m.apply(FolderEvent::ProviderUnreachable { reason: "smb://nas is offline".into() });
        assert!(m.is_stale());
        assert_eq!(m.toggle(), Err(OpenError::Unreachable("smb://nas is offline".into())));
        assert_eq!(m.machine.state(), SheafState::Gathered);
        m.apply(FolderEvent::ProviderReachable);
        assert!(!m.is_stale());
        assert!(m.toggle().is_ok());
    }

    #[test]
    fn changed_to_one_item_disbands_even_when_open() {
        let mut m = open_sheaf(3);
        m.apply(FolderEvent::Changed { count: 1 });
        assert_eq!(m.tile, TileKind::OrdinaryTile);
    }
}
