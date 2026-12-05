//! Sheaf keyboard navigation (desktop-sheaf.md 7.4 and 10.2). Pure model.
//!
//! | Key | Result |
//! |---|---|
//! | `Return` on the tablet | opens the folder |
//! | `Space` on the tablet | unfurls |
//! | `Right` / `Down` | moves focus outward along the arc |
//! | `Left` / `Up` | moves focus inward (from the innermost card: back to the tablet) |
//! | `Return` on a card | opens the item (the overflow card opens the folder) |
//! | `Escape` | gathers; focus returns to the tablet |
//!
//! Focus enters the sheaf at its innermost card. Traversal follows **arc order, never spatial order**: the cards sit
//! on a curve, so "the card to the right" is not a meaningful question; index order is the only order there is, and
//! it is also the order a screen reader reads them in (section 10.2).

use super::state::SheafState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Return,
    Space,
    Right,
    Down,
    Left,
    Up,
    Escape,
}

/// Where keyboard focus is inside one sheaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Tablet,
    /// Card `i`, innermost first.
    Card(usize),
}

/// What a key asks the desktop to do (besides moving focus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyIntent {
    OpenFolder,
    OpenItem(usize),
    Unfurl,
    Gather,
}

/// One key press on a sheaf whose machine is in `state` and whose arc has `n_cards` cards, the last of which is the
/// overflow card when `has_overflow`. Returns the new focus and the intent, if any.
pub fn on_key(focus: Focus, key: Key, state: SheafState, n_cards: usize, has_overflow: bool) -> (Focus, Option<KeyIntent>) {
    let open = matches!(state, SheafState::Unfurled | SheafState::Unfurling);
    // A sheaf that is not (becoming) unfurled has no cards to hold focus.
    let focus = if open { focus } else { Focus::Tablet };
    match (focus, key) {
        (Focus::Tablet, Key::Return) => (Focus::Tablet, Some(KeyIntent::OpenFolder)),
        (Focus::Tablet, Key::Space) => (Focus::Tablet, (!open).then_some(KeyIntent::Unfurl)),
        // focus enters at the innermost card
        (Focus::Tablet, Key::Right | Key::Down) if open && n_cards > 0 => (Focus::Card(0), None),
        (Focus::Tablet, Key::Escape) if open => (Focus::Tablet, Some(KeyIntent::Gather)),
        (Focus::Card(i), Key::Right | Key::Down) => (Focus::Card((i + 1).min(n_cards.saturating_sub(1))), None),
        (Focus::Card(0), Key::Left | Key::Up) => (Focus::Tablet, None),
        (Focus::Card(i), Key::Left | Key::Up) => (Focus::Card(i - 1), None),
        (Focus::Card(i), Key::Return) => {
            if has_overflow && i + 1 == n_cards { (focus, Some(KeyIntent::OpenFolder)) } else { (focus, Some(KeyIntent::OpenItem(i))) }
        }
        (Focus::Card(_), Key::Escape) => (Focus::Tablet, Some(KeyIntent::Gather)),
        (f, _) => (f, None),
    }
}

/// Section 10.2: the unfurled container's label.
pub fn container_label(shown: usize, total: usize) -> String {
    format!("expanded, {shown} of {total} items")
}

/// Section 10.2: a card's label, "name, item i of k" (`i` is the 0-based arc index; the label counts from one).
pub fn card_label(name: &str, index: usize, k: usize) -> String {
    format!("{name}, item {} of {k}", index + 1)
}

/// Section 10.2: the overflow card's label, "n - k more items".
pub fn overflow_label(total: usize, shown: usize) -> String {
    format!("{} more items", total - shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 5;
    fn step(f: Focus, k: Key) -> (Focus, Option<KeyIntent>) {
        on_key(f, k, SheafState::Unfurled, N, false)
    }

    #[test]
    fn right_walks_the_arc_in_order_and_left_walks_it_back() {
        // focus enters at the innermost card
        let (mut f, i) = step(Focus::Tablet, Key::Right);
        assert_eq!((f, i), (Focus::Card(0), None));
        let mut order = vec![0];
        for _ in 0..4 {
            f = step(f, Key::Right).0;
            if let Focus::Card(c) = f {
                order.push(c);
            }
        }
        assert_eq!(order, vec![0, 1, 2, 3, 4], "arc order, innermost first");
        assert_eq!(step(f, Key::Right).0, Focus::Card(4), "no wrap past the outermost card");
        let mut back = vec![];
        for _ in 0..4 {
            f = step(f, Key::Left).0;
            if let Focus::Card(c) = f {
                back.push(c);
            }
        }
        assert_eq!(back, vec![3, 2, 1, 0], "and the same order backwards");
        assert_eq!(step(f, Key::Left).0, Focus::Tablet, "inward of the innermost card is the tablet");
    }

    #[test]
    fn down_and_up_are_the_same_axis_as_right_and_left() {
        let mut f = step(Focus::Tablet, Key::Down).0;
        assert_eq!(f, Focus::Card(0));
        f = step(f, Key::Down).0;
        assert_eq!(f, Focus::Card(1));
        f = step(f, Key::Up).0;
        assert_eq!(f, Focus::Card(0));
    }

    #[test]
    fn escape_gathers_and_returns_focus_to_the_tablet() {
        let (f, i) = step(Focus::Card(3), Key::Escape);
        assert_eq!((f, i), (Focus::Tablet, Some(KeyIntent::Gather)));
        assert_eq!(step(Focus::Tablet, Key::Escape), (Focus::Tablet, Some(KeyIntent::Gather)), "also from the tablet while unfurled");
        // gathered: Escape is not the sheaf's
        assert_eq!(on_key(Focus::Tablet, Key::Escape, SheafState::Gathered, N, false), (Focus::Tablet, None));
    }

    #[test]
    fn return_and_space_on_the_tablet_and_return_on_a_card() {
        assert_eq!(on_key(Focus::Tablet, Key::Return, SheafState::Gathered, N, false), (Focus::Tablet, Some(KeyIntent::OpenFolder)));
        assert_eq!(on_key(Focus::Tablet, Key::Space, SheafState::Gathered, N, false), (Focus::Tablet, Some(KeyIntent::Unfurl)));
        assert_eq!(on_key(Focus::Tablet, Key::Space, SheafState::Unfurled, N, false), (Focus::Tablet, None), "already unfurled");
        assert_eq!(step(Focus::Card(2), Key::Return), (Focus::Card(2), Some(KeyIntent::OpenItem(2))));
        // the overflow card opens the folder
        assert_eq!(on_key(Focus::Card(11), Key::Return, SheafState::Unfurled, 12, true), (Focus::Card(11), Some(KeyIntent::OpenFolder)));
        assert_eq!(on_key(Focus::Card(10), Key::Return, SheafState::Unfurled, 12, true), (Focus::Card(10), Some(KeyIntent::OpenItem(10))));
    }

    #[test]
    fn a_gathered_sheaf_has_no_cards_to_focus() {
        assert_eq!(on_key(Focus::Tablet, Key::Right, SheafState::Gathered, N, false), (Focus::Tablet, None));
        // focus on a card of a sheaf that gathered falls back to the tablet
        assert_eq!(on_key(Focus::Card(2), Key::Right, SheafState::Gathered, N, false), (Focus::Tablet, None));
        assert_eq!(on_key(Focus::Card(2), Key::Right, SheafState::Gathering, N, false), (Focus::Tablet, None));
    }

    #[test]
    fn labels_are_the_section_10_2_strings() {
        assert_eq!(container_label(12, 172), "expanded, 12 of 172 items");
        assert_eq!(card_label("platform-builder", 2, 12), "platform-builder, item 3 of 12");
        assert_eq!(overflow_label(172, 11), "161 more items");
    }
}
