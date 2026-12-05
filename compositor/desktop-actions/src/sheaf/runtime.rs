//! The sheaf runtime the compositor shell drives: persistence, one-at-a-time exclusivity,
//! presentation choice, arc layout with the browser fallback, and failure events, over
//! the pure models in this module's siblings. Holds no pixels.

use super::arc::{layout_with_occupied, ArcLayout, ArcOutcome, Point, Rect};
use super::cap::{plan, OpenFolderRequest};
use super::failure::{FolderEvent, OpenError, SheafModel, TileKind};
use super::persist::SheafConfig;
use super::present::{Form, Panel, Presentation};
use super::state::Intent;

/// What the shell should do after a toggle.
#[derive(Clone, Debug, PartialEq)]
pub enum UnfurlAction {
    /// Draw the arc.
    Arc(ArcLayout),
    /// Show a Grid or List panel.
    Panel(Panel),
    /// Open the folder in a browser window (arc cannot fit, section 12).
    OpenInBrowser(OpenFolderRequest),
    /// The sheaf is gathering again.
    Gather,
    /// Opening failed with a named reason, or the tile is not a sheaf.
    Refused(OpenError),
}

pub struct SheafEntry {
    pub folder: String,
    pub model: SheafModel,
}

pub struct SheafRuntime {
    pub config: SheafConfig,
    pub entries: Vec<SheafEntry>,
}

impl SheafRuntime {
    /// Login: every configured folder is a gathered sheaf (never unfurled).
    pub fn login(config: SheafConfig, count_of: impl Fn(&str) -> usize) -> SheafRuntime {
        let entries = config
            .gathered
            .iter()
            .map(|f| SheafEntry { folder: f.clone(), model: SheafModel::new(count_of(f)) })
            .collect();
        SheafRuntime { config, entries }
    }

    pub fn entry(&self, folder: &str) -> Option<&SheafEntry> {
        self.entries.iter().find(|e| e.folder == folder)
    }

    /// The persisted config for the current set of sheaves (disbanded ones drop out).
    pub fn snapshot(&self) -> SheafConfig {
        SheafConfig {
            gathered: self
                .entries
                .iter()
                .filter(|e| e.model.tile == TileKind::Sheaf)
                .map(|e| e.folder.clone())
                .collect(),
            presentation: self.config.presentation,
            sort_key: self.config.sort_key.clone(),
        }
    }

    pub fn set_presentation(&mut self, p: Presentation) {
        self.config.presentation = p;
    }

    pub fn event(&mut self, folder: &str, ev: FolderEvent) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.folder == folder) {
            e.model.apply(ev);
        }
    }

    pub fn tick(&mut self, dt_ms: u32) {
        for e in self.entries.iter_mut() {
            e.model.tick(dt_ms);
        }
    }

    /// BL2062: gather every unfurled or unfurling sheaf immediately. Called when
    /// the output holding an open arc is removed so the sheaf persists as a
    /// gathered tile on the remaining output rather than vanishing with the
    /// disconnected head. Returns the folder paths that were gathered.
    pub fn gather_all_unfurled(&mut self) -> Vec<String> {
        let mut gathered = Vec::new();
        for e in self.entries.iter_mut() {
            if e.model.machine.effective_target() == Intent::Unfurl {
                e.model.machine.request(Intent::Gather);
                gathered.push(e.folder.clone());
            }
        }
        gathered
    }

    /// Toggle a sheaf at `tile` (its centre) on `desktop`, `occupied` being the other tiles.
    /// Unfurling gathers any other sheaf in the same call.
    pub fn toggle(
        &mut self,
        folder: &str,
        tile: Point,
        desktop: Rect,
        pitch: f64,
        occupied: &[Rect],
    ) -> UnfurlAction {
        let Some(idx) = self.entries.iter().position(|e| e.folder == folder) else {
            return UnfurlAction::Refused(OpenError::NotASheaf);
        };
        if let Err(e) = self.entries[idx].model.toggle() {
            return UnfurlAction::Refused(e);
        }
        if self.entries[idx].model.machine.effective_target() == Intent::Gather {
            return UnfurlAction::Gather;
        }
        for (i, e) in self.entries.iter_mut().enumerate() {
            if i != idx && e.model.machine.effective_target() == Intent::Unfurl {
                e.model.machine.request(Intent::Gather);
            }
        }
        let count = self.entries[idx].model.count;
        let form = self.config.presentation.resolve(count);
        let open_folder = || OpenFolderRequest { app: "apps/files", folder: folder.to_string(), browser_window: true };
        match form {
            Form::Arc => {
                let n = plan(count).map(|p| p.card_count()).unwrap_or(0);
                match layout_with_occupied(tile, desktop, pitch, n, occupied) {
                    ArcOutcome::Arc(l) => UnfurlAction::Arc(l),
                    ArcOutcome::OpenInBrowser => {
                        // Do not unfurl: put the machine back and open the folder instead.
                        let m = &mut self.entries[idx].model.machine;
                        m.request(Intent::Gather);
                        UnfurlAction::OpenInBrowser(open_folder())
                    }
                }
            }
            f => {
                let bis = super::arc::bisector(tile, desktop, pitch, occupied);
                UnfurlAction::Panel(Panel::open(f, count, bis).expect("panel form"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheaf::state::{SheafState, UNFURL_MS};

    fn desk() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }
    fn centre() -> Point {
        Point { x: 960.0, y: 540.0 }
    }
    fn cfg(p: Presentation) -> SheafConfig {
        SheafConfig { gathered: vec!["/a".into(), "/b".into()], presentation: p, sort_key: "name".into() }
    }
    fn rt(p: Presentation, n: usize) -> SheafRuntime {
        SheafRuntime::login(cfg(p), move |_| n)
    }

    #[test]
    fn login_gathers_everything_and_arc_unfurls_with_cap() {
        let mut r = rt(Presentation::Arc, 172);
        assert!(r.entries.iter().all(|e| e.model.machine.state() == SheafState::Gathered));
        match r.toggle("/a", centre(), desk(), 96.0, &[]) {
            UnfurlAction::Arc(l) => assert_eq!(l.cards.len(), 12),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn unfurling_second_sheaf_gathers_the_first() {
        let mut r = rt(Presentation::Arc, 5);
        r.toggle("/a", centre(), desk(), 96.0, &[]);
        r.tick(UNFURL_MS);
        r.toggle("/b", centre(), desk(), 96.0, &[]);
        assert_eq!(r.entry("/a").unwrap().model.machine.state(), SheafState::Gathering);
        assert_eq!(r.entry("/b").unwrap().model.machine.state(), SheafState::Unfurling);
    }

    #[test]
    fn adaptive_and_list_give_panels() {
        let mut r = rt(Presentation::Adaptive, 100);
        match r.toggle("/a", centre(), desk(), 96.0, &[]) {
            UnfurlAction::Panel(p) => assert_eq!(p.visible_rows, 64),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn tiny_desktop_opens_the_folder_in_a_browser_instead_of_unfurling() {
        let mut r = rt(Presentation::Arc, 8);
        let d = Rect::new(0.0, 0.0, 300.0, 200.0);
        match r.toggle("/a", d.centre(), d, 96.0, &[]) {
            UnfurlAction::OpenInBrowser(req) => {
                assert_eq!(req.folder, "/a");
                assert_eq!(req.app, "apps/files");
            }
            o => panic!("{o:?}"),
        }
        assert_ne!(r.entry("/a").unwrap().model.machine.effective_target(), Intent::Unfurl);
    }

    #[test]
    fn unreachable_folder_refuses_with_named_reason_and_snapshot_drops_disbanded() {
        let mut r = rt(Presentation::Arc, 8);
        r.event("/a", FolderEvent::ProviderUnreachable { reason: "offline".into() });
        assert_eq!(
            r.toggle("/a", centre(), desk(), 96.0, &[]),
            UnfurlAction::Refused(OpenError::Unreachable("offline".into()))
        );
        r.event("/b", FolderEvent::Emptied);
        assert_eq!(r.snapshot().gathered, vec!["/a".to_string()]);
    }

    /// BL2062: when an output holding an unfurled sheaf is removed, the
    /// compositor calls `gather_all_unfurled` so every open arc gathers
    /// immediately and persists as a tile on the remaining output rather
    /// than vanishing with the disconnected head. Already-gathered sheaves
    /// are untouched; only unfurled or unfurling ones transition.
    #[test]
    fn bl2062_gather_all_unfurled_gathers_open_arcs_and_leaves_gathered_ones() {
        let mut r = rt(Presentation::Arc, 12);
        // Unfurl /a so it is in the Unfurling state.
        match r.toggle("/a", centre(), desk(), 96.0, &[]) {
            UnfurlAction::Arc(_) => {}
            o => panic!("expected Arc, got {o:?}"),
        }
        assert_eq!(
            r.entry("/a").unwrap().model.machine.effective_target(),
            Intent::Unfurl,
            "/a must be unfurled before gather_all_unfurled"
        );
        // /b is still gathered (never toggled).
        assert_eq!(
            r.entry("/b").unwrap().model.machine.state(),
            SheafState::Gathered,
            "/b must start gathered"
        );

        let gathered = r.gather_all_unfurled();
        assert_eq!(gathered, vec!["/a".to_string()], "only /a was unfurled");
        assert_eq!(
            r.entry("/a").unwrap().model.machine.effective_target(),
            Intent::Gather,
            "/a must now be gathering after gather_all_unfurled"
        );
        assert_eq!(
            r.entry("/b").unwrap().model.machine.state(),
            SheafState::Gathered,
            "/b must remain gathered (untouched)"
        );

        // Calling again when nothing is unfurled returns empty.
        let second = r.gather_all_unfurled();
        assert!(second.is_empty(), "no unfurled sheaves remain: {second:?}");
    }
}
