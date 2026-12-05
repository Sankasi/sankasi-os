//! BL1679: the live loader for pane bodies (docs/design/settings-host.md section 10, rows 3 and 7), on the BL1587 primitives.
//!
//! Every pane switch starts a `failure::PaneSession`: the header is the declaration's and is real at once, the body is
//! `Loading` until the pane's prepare step returns (off the UI thread, so the sidebar and search stay interactive), and a
//! panic in it becomes that pane's failure. `prepare` is where a pane with a slow load step (a listing, a scan) hooks in; the
//! built-in panes have none that blocks, so theirs return at once.

use super::failure::{Header, PaneSession};
use super::declaration::PaneSet;
use std::cell::RefCell;
use std::sync::Arc;

/// A pane's load step, given the pane's index in the sidebar order.
pub type Prepare = Arc<dyn Fn(usize) + Send + Sync>;

thread_local! {
    static PREPARE: RefCell<Option<Prepare>> = const { RefCell::new(None) };
}

/// Install a load step for panes on this UI thread (None: panes are ready at once).
pub fn set_prepare(p: Option<Prepare>) {
    PREPARE.with(|c| *c.borrow_mut() = p);
}

/// Begin loading pane `index`, whose declared header comes from the built-in declarations.
#[cfg(feature = "panes")]
pub fn begin(index: usize) -> PaneSession<()> {
    let panel = crate::state::PANELS[index];
    begin_pane(index, super::declaration::id_of(panel), panel.label())
}

/// Begin loading the pane `id` titled `title` at sidebar position `index`: the header is the declaration's and is real at once.
pub fn begin_pane(index: usize, id: &str, title: &str) -> PaneSession<()> {
    let symbol = PaneSet::builtin().get(id).map(|d| d.symbol.clone()).unwrap_or_default();
    let header = Header { title: title.to_string(), symbol };
    // The built-in panes have no load step that blocks: with none installed the pane is ready at once. (Starting a worker
    // for nothing made the first frame after a pane switch a "Loading" frame that raced the worker.)
    let Some(prepare) = PREPARE.with(|c| c.borrow().clone()) else {
        return PaneSession::ready(id, header, ());
    };
    PaneSession::begin(id, header, move || prepare(index))
}
