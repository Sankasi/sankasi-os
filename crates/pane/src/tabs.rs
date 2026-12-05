// SPDX-License-Identifier: Apache-2.0
//! Tab groups: windows of one app (or any windows the person puts together) shown as tabs in one window frame. Pane owns who is in a
//! group and which tab is shown; the compositor shows the active member and hides the others, and draws the strip the chrome row
//! asks for ([`crate::chrome`]).
//!
//! A group has at least two windows: a group that falls to one dissolves. Exactly one member is active.

use serde::{Deserialize, Serialize};

use crate::model::{Rect, WindowId};

/// One group: its members in tab order and the one shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabGroup {
    pub members: Vec<WindowId>,
    pub active: WindowId,
}

/// Every tab group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabGroups {
    groups: Vec<TabGroup>,
}

/// What a tab strip looks like for a group: one slot per member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabSlot {
    pub id: WindowId,
    /// The whole tab.
    pub rect: Rect,
    /// The close mark inside it.
    pub close: Rect,
    pub active: bool,
}

/// What a click on a strip hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabHit {
    Select(WindowId),
    Close(WindowId),
    /// Clicked the '+' new-tab button (not a tab slot).
    NewTab,
}

/// The narrowest and the widest a tab is, logical pixels.
pub const TAB_MIN_W: u32 = 180;
pub const TAB_MAX_W: u32 = 200;
/// The close mark's hit box.
pub const TAB_CLOSE: u32 = 28;

impl TabGroups {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn groups(&self) -> &[TabGroup] {
        &self.groups
    }

    pub fn group_of(&self, id: WindowId) -> Option<&TabGroup> {
        self.groups.iter().find(|g| g.members.contains(&id))
    }

    /// Whether a window is hidden because another member of its group is the shown one.
    pub fn is_hidden(&self, id: WindowId) -> bool {
        self.group_of(id).is_some_and(|g| g.active != id)
    }

    /// Takes a window out of whatever group it is in; a group left with one window is dissolved. True when something changed.
    pub fn remove(&mut self, id: WindowId) -> bool {
        let Some(i) = self.groups.iter().position(|g| g.members.contains(&id)) else {
            return false;
        };
        let g = &mut self.groups[i];
        let at = g.members.iter().position(|m| *m == id).unwrap_or(0);
        g.members.retain(|m| *m != id);
        if g.active == id {
            // the neighbour to the left takes over, or the first
            g.active = g.members[at.saturating_sub(1).min(g.members.len().saturating_sub(1))];
        }
        if self.groups[i].members.len() < 2 {
            self.groups.remove(i);
        }
        true
    }

    /// Puts `dragged` into the group of `target` (made if `target` has none), as the shown tab, after `target`. A window in another
    /// group leaves it first. True when something changed.
    pub fn merge(&mut self, target: WindowId, dragged: WindowId) -> bool {
        if target == dragged {
            return false;
        }
        if self
            .group_of(target)
            .is_some_and(|g| g.members.contains(&dragged))
        {
            return self.activate(dragged);
        }
        self.remove(dragged);
        match self.groups.iter_mut().find(|g| g.members.contains(&target)) {
            Some(g) => {
                let at = g
                    .members
                    .iter()
                    .position(|m| *m == target)
                    .map_or(g.members.len(), |p| p + 1);
                g.members.insert(at, dragged);
                g.active = dragged;
            }
            None => self.groups.push(TabGroup {
                members: vec![target, dragged],
                active: dragged,
            }),
        }
        true
    }

    /// Shows this tab of its group. False when it is in no group or is shown already.
    pub fn activate(&mut self, id: WindowId) -> bool {
        match self.groups.iter_mut().find(|g| g.members.contains(&id)) {
            Some(g) if g.active != id => {
                g.active = id;
                true
            }
            _ => false,
        }
    }

    /// Moves a tab to `index` among its group's tabs (clamped). False when nothing moved.
    pub fn reorder(&mut self, id: WindowId, index: usize) -> bool {
        let Some(g) = self.groups.iter_mut().find(|g| g.members.contains(&id)) else {
            return false;
        };
        let from = g.members.iter().position(|m| *m == id).unwrap_or(0);
        let to = index.min(g.members.len() - 1);
        if from == to {
            return false;
        }
        let m = g.members.remove(from);
        g.members.insert(to, m);
        true
    }

    /// The next tab after the shown one of `id`'s group (`back`: the one before), wrapping round; None without a group.
    pub fn cycle(&self, id: WindowId, back: bool) -> Option<WindowId> {
        let g = self.group_of(id)?;
        let at = g.members.iter().position(|m| *m == g.active)?;
        let n = g.members.len();
        Some(g.members[if back { (at + n - 1) % n } else { (at + 1) % n }])
    }
}

/// The strip of a group in a bar `width` wide: tabs share the width equally between [`TAB_MIN_W`] and [`TAB_MAX_W`], filling from
/// `x`; tabs that do not fit at the minimum are cut off at the right (the strip scrolls in the compositor). `bar` is the row's
/// rectangle; each tab is as tall as it.
pub fn layout_strip(group: &TabGroup, bar: Rect, available_w: u32) -> Vec<TabSlot> {
    let n = group.members.len().max(1) as u32;
    let w = (available_w / n).clamp(TAB_MIN_W, TAB_MAX_W);
    let mut out = Vec::new();
    let mut x = bar.x;
    for &id in &group.members {
        if x + w as i32 > bar.x + available_w as i32 {
            break;
        }
        let rect = Rect {
            x,
            y: bar.y,
            width: w,
            height: bar.height,
        };
        let close = Rect {
            x: x + w as i32 - TAB_CLOSE as i32,
            y: bar.y + (bar.height.saturating_sub(TAB_CLOSE) / 2) as i32,
            width: TAB_CLOSE,
            height: TAB_CLOSE,
        };
        out.push(TabSlot {
            id,
            rect,
            close,
            active: id == group.active,
        });
        x += w as i32;
    }
    out
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.width as i32 && y < r.y + r.height as i32
}

/// What a point on the strip hits: a tab's close mark, or the tab.
pub fn hit_strip(slots: &[TabSlot], x: i32, y: i32) -> Option<TabHit> {
    let s = slots.iter().find(|s| inside(s.rect, x, y))?;
    Some(if inside(s.close, x, y) {
        TabHit::Close(s.id)
    } else {
        TabHit::Select(s.id)
    })
}
