//! BL9604 (astra57/users-autologin-helper-containment): the Users pane's automatic-login control and its
//! explanation live in ONE measured card.
//!
//! Before this row the control was a 36 px card and the helper/target line floated 4 px below it, outside
//! the capsule (defect/27-settings-users). The card is now measured from its contents: 8 px of padding above
//! the 36 px control row, an 8 px gap, a 16 px helper line and 12 px below, so the explanation is contained
//! whatever it says and whatever the card width is.

/// Padding above the control row.
pub(crate) const TOP_PAD: u32 = 8;
/// Padding left and right of the card's contents.
pub(crate) const SIDE_PAD: u32 = 12;
/// Padding below the helper line.
pub(crate) const BOTTOM_PAD: u32 = 12;
/// Height of the control row (label, value, avatar and the switch).
pub(crate) const CONTROL_ROW_H: u32 = 36;
/// Gap between the control row and the helper line.
pub(crate) const GAP: u32 = 8;
/// Height of the helper line.
pub(crate) const HELPER_LINE_H: u32 = 16;
/// Size of the helper line's text.
pub(crate) const HELPER_FONT: f32 = 11.0;

/// The explanation shown while no account is selected.
pub(crate) const HELPER_OFF: &str = "Choosing an account signs it in at startup and skips the login screen.";

/// The geometry of the automatic-login card, in px, relative to the card's top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AutologinCard {
    /// Card width (as passed in).
    pub card_w: u32,
    /// Total card height: TOP_PAD + CONTROL_ROW_H + GAP + HELPER_LINE_H + BOTTOM_PAD.
    pub h: u32,
    /// Width available to the card's contents (card_w - 2 * SIDE_PAD).
    pub inner_w: u32,
    /// Top of the control row, relative to the card top.
    pub row_y: u32,
    /// Height of the control row.
    pub row_h: u32,
    /// Top of the helper line, relative to the card top.
    pub helper_y: u32,
    /// Height of the helper line.
    pub helper_h: u32,
}

impl AutologinCard {
    /// Where the switch sits inside the control row: right-aligned with a 12 px inset (BL617/BL9882).
    pub(crate) fn toggle_x(&self, row_x: i32) -> i32 {
        let sw = sankasi_toolkit::controls::spec::switch_width() as i32;
        row_x + self.inner_w as i32 - sw - 12
    }

    /// The width the control row's label and value may use: everything left of the switch, minus an 8 px
    /// gap, so a long account name can never run under the switch.
    pub(crate) fn text_w(&self) -> u32 {
        let sw = sankasi_toolkit::controls::spec::switch_width() as u32;
        self.inner_w.saturating_sub(sw + 20)
    }
}

/// The measured automatic-login card for a card `card_w` px wide.
pub(crate) fn layout(card_w: u32) -> AutologinCard {
    let h = TOP_PAD + CONTROL_ROW_H + GAP + HELPER_LINE_H + BOTTOM_PAD;
    AutologinCard {
        card_w,
        h,
        inner_w: card_w.saturating_sub(2 * SIDE_PAD),
        row_y: TOP_PAD,
        row_h: CONTROL_ROW_H,
        helper_y: TOP_PAD + CONTROL_ROW_H + GAP,
        helper_h: HELPER_LINE_H,
    }
}

/// The single explanation of the control: who signs in at startup when an account is selected, or what
/// choosing one does while it is off.
pub(crate) fn helper_text(auto_user: Option<&str>, users: &[crate::accounts::UserAccount]) -> Option<String> {
    let name = auto_user?;
    let display = users
        .iter()
        .find(|u| u.username == name)
        .map(|u| if u.real_name.is_empty() { u.username.as_str() } else { u.real_name.as_str() })
        .unwrap_or(name);
    Some(format!("Automatically signs in as {display}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9604: the card is measured from its contents — 8 + 36 + 8 + 16 + 12.
    #[test]
    fn bl9604_card_is_measured_from_its_contents() {
        let c = layout(720);
        assert_eq!(c.h, 80, "8 px top + 36 px control row + 8 px gap + 16 px helper line + 12 px bottom");
        assert_eq!((c.row_y, c.row_h), (8, 36), "the control row is 36 px high, 8 px below the card top");
        assert_eq!((c.helper_y, c.helper_h), (52, 16), "the helper line is 8 px below the control row and 16 px high");
        assert_eq!(c.inner_w, 720 - 24, "12 px of padding on each side");
        assert_eq!(c.helper_y + c.helper_h + BOTTOM_PAD, c.h, "the helper line and 12 px of padding end the card");
    }

    /// BL9604: the explanation names the target account (its real name, falling back to the username).
    #[test]
    fn bl9604_helper_names_the_target_account() {
        let u = |name: &str, real: &str| crate::accounts::UserAccount {
            username: name.into(),
            real_name: real.into(),
            uid: 1000,
            is_admin: false,
            avatar_path: None,
            locked: false,
            automatic_login: false,
        };
        let users = vec![u("robin", "Robin K"), u("ana", "")];
        assert_eq!(helper_text(Some("robin"), &users).as_deref(), Some("Automatically signs in as Robin K"));
        assert_eq!(helper_text(Some("ana"), &users).as_deref(), Some("Automatically signs in as ana"));
        assert_eq!(helper_text(Some("ghost"), &users).as_deref(), Some("Automatically signs in as ghost"));
        assert_eq!(helper_text(None, &users), None, "off: the card shows the off explanation");
    }
}