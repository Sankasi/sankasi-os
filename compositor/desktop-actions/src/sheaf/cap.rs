//! Twelve-item cap and overflow card (desktop-sheaf.md 4.4, 10.2). Pure model.

/// Visible-card cap: 11 item cards plus the overflow card, or up to 12 items.
pub const MAX_CARDS: usize = 12;
/// Item cards shown when the folder overflows.
pub const OVERFLOW_ITEM_CARDS: usize = MAX_CARDS - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    /// The n-th item of the folder by the desktop's sort order (0-based).
    Item(usize),
    /// The "+N more" card standing for `hidden` items.
    Overflow { hidden: usize },
}

/// Where an activated overflow card sends the user: the folder, in a browser window of apps/files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFolderRequest {
    pub app: &'static str,
    pub folder: String,
    pub browser_window: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapPlan {
    pub total: usize,
    pub cards: Vec<CardKind>,
}

/// Cards for a folder of `count` items. Fewer than two items is not a sheaf (section 12).
pub fn plan(count: usize) -> Option<CapPlan> {
    if count < 2 {
        return None;
    }
    let cards = if count <= MAX_CARDS {
        (0..count).map(CardKind::Item).collect()
    } else {
        let mut v: Vec<CardKind> = (0..OVERFLOW_ITEM_CARDS).map(CardKind::Item).collect();
        v.push(CardKind::Overflow { hidden: count - OVERFLOW_ITEM_CARDS });
        v
    };
    Some(CapPlan { total: count, cards })
}

impl CapPlan {
    pub fn card_count(&self) -> usize {
        self.cards.len()
    }

    /// Item cards shown (k).
    pub fn visible_items(&self) -> usize {
        self.cards.iter().filter(|c| matches!(c, CardKind::Item(_))).count()
    }

    /// Overflow count N = count - 11, if the folder overflows.
    pub fn overflow_hidden(&self) -> Option<usize> {
        match self.cards.last() {
            Some(CardKind::Overflow { hidden }) => Some(*hidden),
            _ => None,
        }
    }

    /// Text on the overflow card, e.g. "+161".
    pub fn overflow_text(&self) -> Option<String> {
        self.overflow_hidden().map(|n| format!("+{n}"))
    }

    /// Accessibility label "n - k more items" (section 10.2), e.g. "161 more items".
    pub fn overflow_label(&self) -> Option<String> {
        self.overflow_hidden().map(|n| format!("{n} more items"))
    }

    /// Container label "expanded, k of n items" (section 10.2).
    pub fn container_label(&self) -> String {
        format!("expanded, {} of {} items", self.visible_items(), self.total)
    }

    /// Activating the overflow card (index into `cards`) opens the folder in a browser window.
    pub fn activate(&self, card: usize, folder: &str) -> Option<OpenFolderRequest> {
        match self.cards.get(card) {
            Some(CardKind::Overflow { .. }) => Some(OpenFolderRequest {
                app: "apps/files",
                folder: folder.to_string(),
                browser_window: true,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_to_twelve_items_get_one_card_each() {
        for n in 2..=12 {
            let p = plan(n).unwrap();
            assert_eq!(p.card_count(), n);
            assert_eq!(p.overflow_hidden(), None);
            assert_eq!(p.overflow_text(), None);
        }
    }

    #[test]
    fn thirteen_items_give_eleven_cards_plus_overflow() {
        let p = plan(13).unwrap();
        assert_eq!(p.card_count(), 12);
        assert_eq!(p.visible_items(), 11);
        assert_eq!(p.cards[11], CardKind::Overflow { hidden: 2 });
        assert_eq!(p.overflow_text().as_deref(), Some("+2"));
    }

    #[test]
    fn hundred_seventy_two_items_read_plus_161() {
        let p = plan(172).unwrap();
        assert_eq!(p.card_count(), 12);
        assert_eq!(p.overflow_text().as_deref(), Some("+161"));
        assert_eq!(p.overflow_label().as_deref(), Some("161 more items"));
        assert_eq!(p.container_label(), "expanded, 11 of 172 items");
    }

    #[test]
    fn card_counts_for_2_12_13_172() {
        let counts: Vec<usize> = [2, 12, 13, 172].iter().map(|&n| plan(n).unwrap().card_count()).collect();
        assert_eq!(counts, vec![2, 12, 12, 12]);
    }

    #[test]
    fn activating_overflow_opens_folder_in_browser_window() {
        let p = plan(172).unwrap();
        let req = p.activate(11, "/home/me/Projects").unwrap();
        assert_eq!(req.app, "apps/files");
        assert_eq!(req.folder, "/home/me/Projects");
        assert!(req.browser_window);
        // An ordinary item card issues no folder request.
        assert_eq!(p.activate(0, "/home/me/Projects"), None);
    }

    #[test]
    fn fewer_than_two_items_is_not_a_sheaf() {
        assert_eq!(plan(0), None);
        assert_eq!(plan(1), None);
    }
}
