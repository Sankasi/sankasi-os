//! BL4964: which Sound device rows have their hardware details expanded
//! (raw description, latency, sample rate) behind the row's details chevron.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::RefCell;
use std::collections::HashSet;

thread_local! {
    static OPEN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Fold or expand a device row's hardware details; returns whether the row is now expanded.
pub(crate) fn toggle(id: &str) -> bool {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        if o.remove(id) {
            false
        } else {
            o.insert(id.to_string());
            true
        }
    })
}

/// Whether the device row's hardware details are expanded.
pub(crate) fn is_open(id: &str) -> bool {
    OPEN.with(|o| o.borrow().contains(id))
}

#[cfg(test)]
pub(crate) fn reset() {
    OPEN.with(|o| o.borrow_mut().clear());
}
