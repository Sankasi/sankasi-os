//! Content presentations (desktop-sheaf.md section 6).

use super::arc::Compass;
use serde::{Deserialize, Serialize};

/// The presentation chosen per desktop. Arc is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presentation {
    #[default]
    Arc,
    Grid,
    List,
    Adaptive,
}

/// Item counts at which Adaptive changes form (section 6.1).
pub const ARC_MAX_ITEMS: usize = 12;
pub const GRID_MAX_ITEMS: usize = 64;
/// A panel shows at most this many rows, then scrolls (section 6.2).
pub const PANEL_MAX_ROWS: usize = 64;

/// What is actually drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Arc,
    Grid,
    List,
}

impl Presentation {
    /// Resolve to a drawn form for `count` items. Adaptive: 2-12 Arc, 13-64 Grid, 65+ List.
    pub fn resolve(self, count: usize) -> Form {
        match self {
            Presentation::Arc => Form::Arc,
            Presentation::Grid => Form::Grid,
            Presentation::List => Form::List,
            Presentation::Adaptive => {
                if count <= ARC_MAX_ITEMS {
                    Form::Arc
                } else if count <= GRID_MAX_ITEMS {
                    Form::Grid
                } else {
                    Form::List
                }
            }
        }
    }
}

/// A Grid or List panel: anchored beside the tile on the side the bisector points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub form: Form,
    pub side: Compass,
    pub total: usize,
    /// Rows visible before scrolling: at most 64.
    pub visible_rows: usize,
    pub scrolls: bool,
    pub open: bool,
}

/// Ways a panel (or the arc) is dismissed (section 6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dismiss {
    Escape,
    OutsideClick,
    TabletClick,
    /// A click inside the panel: not a dismissal.
    InsideClick,
}

impl Panel {
    /// `None` for the arc, which is not a panel.
    pub fn open(form: Form, total: usize, bisector: Compass) -> Option<Panel> {
        if form == Form::Arc {
            return None;
        }
        Some(Panel {
            form,
            side: bisector,
            total,
            visible_rows: total.min(PANEL_MAX_ROWS),
            scrolls: total > PANEL_MAX_ROWS,
            open: true,
        })
    }

    /// Returns true when this event closed the panel.
    pub fn dismiss(&mut self, ev: Dismiss) -> bool {
        match ev {
            Dismiss::Escape | Dismiss::OutsideClick | Dismiss::TabletClick if self.open => {
                self.open = false;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_chooses_arc_grid_list_at_12_13_64_65() {
        assert_eq!(Presentation::Adaptive.resolve(12), Form::Arc);
        assert_eq!(Presentation::Adaptive.resolve(13), Form::Grid);
        assert_eq!(Presentation::Adaptive.resolve(64), Form::Grid);
        assert_eq!(Presentation::Adaptive.resolve(65), Form::List);
        assert_eq!(Presentation::Adaptive.resolve(2), Form::Arc);
    }

    #[test]
    fn explicit_presentations_ignore_count_and_arc_is_default() {
        assert_eq!(Presentation::default(), Presentation::Arc);
        assert_eq!(Presentation::Arc.resolve(500), Form::Arc);
        assert_eq!(Presentation::Grid.resolve(2), Form::Grid);
        assert_eq!(Presentation::List.resolve(2), Form::List);
    }

    #[test]
    fn hundred_item_list_panel_shows_64_rows_and_scrolls() {
        let p = Panel::open(Presentation::List.resolve(100), 100, Compass::NE).unwrap();
        assert_eq!(p.visible_rows, 64);
        assert!(p.scrolls);
        let small = Panel::open(Form::Grid, 30, Compass::NE).unwrap();
        assert_eq!(small.visible_rows, 30);
        assert!(!small.scrolls);
    }

    #[test]
    fn panel_anchors_on_the_bisector_side() {
        assert_eq!(Panel::open(Form::Grid, 20, Compass::NW).unwrap().side, Compass::NW);
        assert_eq!(Panel::open(Form::Arc, 5, Compass::N), None);
    }

    #[test]
    fn escape_outside_click_and_tablet_click_each_dismiss() {
        for ev in [Dismiss::Escape, Dismiss::OutsideClick, Dismiss::TabletClick] {
            let mut p = Panel::open(Form::List, 100, Compass::N).unwrap();
            assert!(!p.dismiss(Dismiss::InsideClick));
            assert!(p.open);
            assert!(p.dismiss(ev), "{ev:?}");
            assert!(!p.open);
        }
    }
}
