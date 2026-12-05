//! BL1638, docs/design/fluid.md 12.2: window collection behaviours, a typed bit set of sixteen options named for the shell.
//!
//! A window carries a set of [`CollectionBehavior`] bits (kept in `CompositorState::window_collection`, so no `WindowState`
//! literal changes). Shell clients set them over the launch socket (`window-behavior <id> set|clear <name>`, read back with
//! `window-behavior <id>`) and an app's rule in `window-rules.toml` can set them when the window opens (`collection = [...]`).
//! A conflicting pair (tilingAllowed with tilingDisallowed, ...) is refused with a logged error and the set is left unchanged.
//! `default` lets the shell infer the rest (`effective`).
use crate::state::{CompositorState, WindowId};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// A set of collection behaviours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CollectionBehavior(u32);

macro_rules! behaviours {
    ($($konst:ident = $bit:expr, $name:expr;)*) => {
        impl CollectionBehavior {
            $(pub const $konst: CollectionBehavior = CollectionBehavior(1 << $bit);)*
        }
        /// Every behaviour with its name (the names of fluid.md 12.2).
        pub const BEHAVIORS: &[(&str, CollectionBehavior)] = &[$(($name, CollectionBehavior::$konst),)*];
    };
}

behaviours! {
    ALL_WORKSPACES = 0, "allWorkspaces";
    MOVE_TO_ACTIVE_WORKSPACE = 1, "moveToActiveWorkspace";
    FULLSCREEN_PRIMARY = 2, "fullscreenPrimary";
    FULLSCREEN_AUXILIARY = 3, "fullscreenAuxiliary";
    FULLSCREEN_DISABLED = 4, "fullscreenDisabled";
    TILING_ALLOWED = 5, "tilingAllowed";
    TILING_DISALLOWED = 6, "tilingDisallowed";
    TRANSIENT = 7, "transient";
    STATIONARY = 8, "stationary";
    IGNORED_BY_CYCLING = 9, "ignoredByCycling";
    MANAGED_BY_SHELL = 10, "managedByShell";
    PRIMARY = 11, "primary";
    AUXILIARY = 12, "auxiliary";
    CAN_JOIN_ALL_APPLICATIONS = 13, "canJoinAllApplications";
    PARTICIPATES_IN_CYCLE = 14, "participatesInCycle";
    DEFAULT = 15, "default";
}

/// Pairs that cannot hold together.
const CONFLICTS: &[(CollectionBehavior, CollectionBehavior)] = &[
    (CollectionBehavior::TILING_ALLOWED, CollectionBehavior::TILING_DISALLOWED),
    (CollectionBehavior::FULLSCREEN_DISABLED, CollectionBehavior::FULLSCREEN_PRIMARY),
    (CollectionBehavior::FULLSCREEN_DISABLED, CollectionBehavior::FULLSCREEN_AUXILIARY),
    (CollectionBehavior::IGNORED_BY_CYCLING, CollectionBehavior::PARTICIPATES_IN_CYCLE),
    (CollectionBehavior::PRIMARY, CollectionBehavior::AUXILIARY),
];

impl CollectionBehavior {
    pub const NONE: CollectionBehavior = CollectionBehavior(0);

    pub fn bits(self) -> u32 {
        self.0
    }
    pub fn contains(self, other: CollectionBehavior) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }
    pub fn with(self, other: CollectionBehavior) -> CollectionBehavior {
        CollectionBehavior(self.0 | other.0)
    }
    pub fn without(self, other: CollectionBehavior) -> CollectionBehavior {
        CollectionBehavior(self.0 & !other.0)
    }
    pub fn from_name(name: &str) -> Option<CollectionBehavior> {
        BEHAVIORS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
    }
    /// The names of the behaviours in the set, in the order of the table.
    pub fn names(self) -> Vec<&'static str> {
        BEHAVIORS.iter().filter(|(_, b)| self.contains(*b)).map(|(n, _)| *n).collect()
    }
    /// The first conflicting pair in the set, by name.
    pub fn conflict(self) -> Option<(&'static str, &'static str)> {
        let name = |b: CollectionBehavior| BEHAVIORS.iter().find(|(_, x)| *x == b).map(|(n, _)| *n).unwrap_or("?");
        CONFLICTS.iter().find(|(a, b)| self.contains(*a) && self.contains(*b)).map(|(a, b)| (name(*a), name(*b)))
    }
}

/// What a window was set to (the raw set; `default` and an empty set both leave the rest to the shell).
pub fn get(state: &CompositorState, id: WindowId) -> CollectionBehavior {
    state.window_collection.get(&id).copied().unwrap_or_default()
}

/// Add `add` to a window's set. A conflicting result is refused: the error is logged and the set stays as it was.
pub fn set_bits(state: &mut CompositorState, id: WindowId, add: CollectionBehavior) -> Result<CollectionBehavior, String> {
    if !state.windows.contains_key(&id) {
        return Err(format!("unknown window {}", id.0));
    }
    let new = get(state, id).with(add);
    if let Some((a, b)) = new.conflict() {
        tracing::error!(window = id.0, first = a, second = b, "BL1638: conflicting collection behaviors refused");
        return Err(format!("conflicting behaviors {a} and {b}"));
    }
    state.window_collection.insert(id, new);
    state.wayland_dirty = true;
    Ok(new)
}

/// Remove `remove` from a window's set.
pub fn clear_bits(state: &mut CompositorState, id: WindowId, remove: CollectionBehavior) -> Result<CollectionBehavior, String> {
    if !state.windows.contains_key(&id) {
        return Err(format!("unknown window {}", id.0));
    }
    let new = get(state, id).without(remove);
    state.window_collection.insert(id, new);
    state.wayland_dirty = true;
    Ok(new)
}

/// The behaviours the shell acts on: the window's own set, and, when it carries `default`, what the shell infers for the
/// rest: every window is managed by the shell, may tile, may go full screen and takes part in cycling, except that a sheet or dialog
/// of another window (a portal sheet) is transient. Inference never contradicts a behaviour the window set itself.
pub fn effective(state: &CompositorState, id: WindowId) -> CollectionBehavior {
    use CollectionBehavior as B;
    let raw = get(state, id);
    if !raw.contains(B::DEFAULT) {
        return raw;
    }
    let mut e = raw;
    let mut infer = |b: B, opposite: &[B]| {
        if !opposite.iter().any(|o| e.contains(*o)) {
            e = e.with(b);
        }
    };
    infer(B::MANAGED_BY_SHELL, &[]);
    infer(B::TILING_ALLOWED, &[B::TILING_DISALLOWED]);
    infer(B::FULLSCREEN_PRIMARY, &[B::FULLSCREEN_DISABLED, B::FULLSCREEN_AUXILIARY]);
    if state.portal_sheets.contains_key(&id) {
        infer(B::TRANSIENT, &[]);
        infer(B::IGNORED_BY_CYCLING, &[B::PARTICIPATES_IN_CYCLE]);
    } else {
        infer(B::PARTICIPATES_IN_CYCLE, &[B::IGNORED_BY_CYCLING]);
    }
    e
}

// ---- enforcement (BL1639, docs/design/fluid.md 12.2) ------------------------------------------------------------------------

/// `allWorkspaces`: the window is present in every workspace.
pub fn in_every_workspace(state: &CompositorState, id: WindowId) -> bool {
    effective(state, id).contains(CollectionBehavior::ALL_WORKSPACES)
}

/// Whether Alt+Tab and the overview list the window: `transient` and `ignoredByCycling` windows are not shown in the switcher or the
/// overview.
pub fn listed_in_switcher(state: &CompositorState, id: WindowId) -> bool {
    let e = effective(state, id);
    !(e.contains(CollectionBehavior::TRANSIENT) || e.contains(CollectionBehavior::IGNORED_BY_CYCLING))
}

/// `fullscreenDisabled` windows refuse full screen.
pub fn may_fullscreen(state: &CompositorState, id: WindowId) -> bool {
    !effective(state, id).contains(CollectionBehavior::FULLSCREEN_DISABLED)
}

/// `tilingDisallowed` windows float in a tiled layout.
pub fn may_tile(state: &CompositorState, id: WindowId) -> bool {
    !effective(state, id).contains(CollectionBehavior::TILING_DISALLOWED)
}

/// The frames (x, y, w, h in output pixels) of the visible `stationary` windows: they do not move during a workspace transition.
pub fn stationary_frames(state: &CompositorState) -> Vec<(i32, i32, u32, u32)> {
    let (pw, _) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let k = if lw > 0 { pw as f64 / lw as f64 } else { 1.0 };
    state
        .windows
        .iter()
        .filter(|(id, w)| !w.minimized && effective(state, **id).contains(CollectionBehavior::STATIONARY) && crate::windows::is_window_visible(state, **id))
        .map(|(_, w)| {
            let f = crate::windows::motion::frame_of(w);
            ((f.x as f64 * k).round() as i32, (f.y as f64 * k).round() as i32, (f.width as f64 * k).round() as u32, (f.height as f64 * k).round() as u32)
        })
        .collect()
}

// ---- the launch socket path --------------------------------------------------------------------------------------------------

enum Op {
    Set(CollectionBehavior),
    Clear(CollectionBehavior),
}

static REQUESTS: Mutex<Vec<(u64, Op)>> = Mutex::new(Vec::new());
/// What each window's set was at the last tick, for `window-behavior <id>` reads.
static VIEW: LazyLock<Mutex<HashMap<u64, CollectionBehavior>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// One launch-socket request: `window-behavior <id>` (read), `window-behavior <id> set <name>` or `... clear <name>`.
/// A set that would make a conflicting pair, an unknown name or an unknown window is refused at once, with a logged error.
pub fn command(line: &str) -> String {
    let words: Vec<_> = line.split_whitespace().collect();
    match words.as_slice() {
        ["window-behavior", id] => {
            let Ok(id) = id.parse::<u64>() else { return "error invalid window".into() };
            match VIEW.lock().unwrap().get(&id) {
                Some(set) => format!("ok {}", set.names().join(",")),
                None => "error unknown window".into(),
            }
        }
        ["window-behavior", id, verb @ ("set" | "clear"), name] => {
            let Ok(id) = id.parse::<u64>() else { return "error invalid window".into() };
            let Some(bit) = CollectionBehavior::from_name(name) else {
                tracing::error!(name, "BL1638: unknown collection behavior");
                return format!("error unknown behavior {name}");
            };
            let current = match VIEW.lock().unwrap().get(&id) {
                Some(c) => *c,
                None => return "error unknown window".into(),
            };
            if *verb == "set" {
                // pending sets count too, so two requests in one tick cannot make a pair between them
                let pending = REQUESTS.lock().unwrap().iter().filter(|(w, _)| *w == id).fold(current, |c, (_, op)| match op {
                    Op::Set(b) => c.with(*b),
                    Op::Clear(b) => c.without(*b),
                });
                if let Some((a, b)) = pending.with(bit).conflict() {
                    tracing::error!(window = id, first = a, second = b, "BL1638: conflicting collection behaviors refused");
                    return format!("error conflicting behaviors {a} and {b}");
                }
                REQUESTS.lock().unwrap().push((id, Op::Set(bit)));
            } else {
                REQUESTS.lock().unwrap().push((id, Op::Clear(bit)));
            }
            "ok".into()
        }
        _ => "error malformed window-behavior request".into(),
    }
}

/// The main loop's tick: apply the accepted requests, then publish every window's set for reads.
pub fn tick(state: &mut CompositorState) {
    for (id, op) in std::mem::take(&mut *REQUESTS.lock().unwrap()) {
        let id = WindowId(id);
        let _ = match op {
            Op::Set(b) => set_bits(state, id, b),
            Op::Clear(b) => clear_bits(state, id, b),
        };
    }
    state.window_collection.retain(|id, _| state.windows.contains_key(id));
    *VIEW.lock().unwrap() = state.windows.keys().map(|id| (id.0, get(state, *id))).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_sixteen_named_bits_and_names_round_trip() {
        assert_eq!(BEHAVIORS.len(), 16);
        let mut all = 0u32;
        for (name, b) in BEHAVIORS {
            assert_eq!(b.bits().count_ones(), 1, "{name} is one bit");
            assert_eq!(all & b.bits(), 0, "{name} has its own bit");
            all |= b.bits();
            assert_eq!(CollectionBehavior::from_name(name), Some(*b));
            assert_eq!(b.names(), vec![*name]);
        }
        assert_eq!(all, 0xFFFF);
        assert_eq!(CollectionBehavior::from_name("nope"), None);
    }

    #[test]
    fn conflicting_pairs_are_found() {
        use CollectionBehavior as B;
        assert_eq!(B::TILING_ALLOWED.with(B::TILING_DISALLOWED).conflict(), Some(("tilingAllowed", "tilingDisallowed")));
        assert_eq!(B::FULLSCREEN_DISABLED.with(B::FULLSCREEN_PRIMARY).conflict(), Some(("fullscreenDisabled", "fullscreenPrimary")));
        assert!(B::TILING_ALLOWED.with(B::STATIONARY).conflict().is_none());
    }
}
