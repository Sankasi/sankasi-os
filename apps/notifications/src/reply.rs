#![cfg_attr(not(test), allow(dead_code))]
//! Inline reply: a notification that advertises the freedesktop `inline-reply` action (a chat message, a mail) gets a text field
//! and a Send button in its toast. This is the model: spotting the action, the text being typed, the keys that act on it and the
//! layout of the field. The toast surface feeds it keys and draws it; sending goes out as `NotificationReplied(id, text)` on the
//! session bus (and an `ActionInvoked(id, "inline-reply")`).

use crate::model::Notification;

/// The action key a notification uses to ask for an inline reply.
pub const ACTION_KEY: &str = "inline-reply";

/// How much taller the card gets while it holds the field: a 12 px gap, a 32 px field row and 12 px under it.
pub const EXTRA_H: i32 = 12 + 32 + 12;
/// Longest reply (chars).
pub const MAX_LEN: usize = 2000;

/// BL3368: the field slides open in the base token (220 ms, standard ease) and collapses in the instant token (80 ms).
pub const OPEN_MS: u64 = 220;
pub const CLOSE_MS: u64 = 80;

/// How far open the field is `since_ms` after Reply was pressed (0 to 1); Reduce Motion: open at once.
pub fn open_frac(since_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || since_ms >= OPEN_MS {
        return 1.0;
    }
    crate::swipe::standard_ease(since_ms as f64 / OPEN_MS as f64) as f32
}

/// How far open it still is `since_ms` after Enter or Escape (1 to 0); Reduce Motion: shut at once.
pub fn close_frac(since_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || since_ms >= CLOSE_MS {
        return 0.0;
    }
    1.0 - crate::swipe::standard_ease(since_ms as f64 / CLOSE_MS as f64) as f32
}

/// Whether `n` advertises inline reply (the action list is key, label pairs).
pub fn has_inline_reply(n: &Notification) -> bool {
    n.actions.chunks(2).any(|p| p.len() == 2 && p[0] == ACTION_KEY)
}

/// The label the app gave the reply action ("Reply" when it gave none).
pub fn reply_label(n: &Notification) -> String {
    n.actions.chunks(2).find(|p| p.len() == 2 && p[0] == ACTION_KEY).map(|p| p[1].clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| "Reply".into())
}

/// A key the field acts on (evdev codes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    Backspace,
    Send,
    Cancel,
    None,
}

pub fn key_action(evdev_key: u32) -> KeyAction {
    match evdev_key {
        14 => KeyAction::Backspace,
        28 | 96 => KeyAction::Send, // Enter, keypad Enter
        1 => KeyAction::Cancel,
        _ => KeyAction::None,
    }
}

/// The text of a reply being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: u32,
    pub text: String,
    /// BL3368: how far open the card's reply field is (the toast layer drives it with `open_frac` and `close_frac`); 1 when it is simply open
    pub frac: f32,
    /// BL3368: the field is collapsing after Enter or Escape: nothing is drawn in it
    pub closing: bool,
}

impl Reply {
    pub fn new(id: u32) -> Self {
        Reply { id, text: String::new(), frac: 1.0, closing: false }
    }
    /// Typed text (control characters are dropped).
    pub fn insert(&mut self, s: &str) {
        for c in s.chars().filter(|c| !c.is_control()) {
            if self.text.chars().count() < MAX_LEN {
                self.text.push(c);
            }
        }
    }
    pub fn backspace(&mut self) {
        self.text.pop();
    }
    /// Something to send (not only spaces).
    pub fn can_send(&self) -> bool {
        !self.text.trim().is_empty()
    }
    /// The text as sent: trimmed.
    pub fn to_send(&self) -> Option<String> {
        self.can_send().then(|| self.text.trim().to_string())
    }
}

/// The field and the Send button inside a card `(x, y, w, h)` that has grown by `EXTRA_H`: the field takes the width minus the
/// button, 32 px tall, along the bottom.
pub fn field_rects(card: (i32, i32, u32, u32)) -> ((i32, i32, u32, u32), (i32, i32, u32, u32)) {
    let (x, y, w, h) = card;
    let top = y + h as i32 - 12 - 32;
    let send_w = 64u32;
    let field = (x + 14, top, w - 28 - send_w - 8, 32);
    let send = (x + w as i32 - 14 - send_w as i32, top, send_w, 32);
    (field, send)
}

/// The visible tail of `text` that fits `max_w` logical px according to `measure` (the caret end stays in view).
pub fn visible_tail(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    while start < chars.len() && measure(&chars[start..].iter().collect::<String>()) > max_w {
        start += 1;
    }
    chars[start..].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Urgency;

    fn notif(actions: &[&str]) -> Notification {
        Notification { id: 5, app_name: "Chat".into(), summary: "Alice".into(), body: "lunch?".into(), icon: String::new(), urgency: Urgency::Normal, timestamp: 0, read: false, actions: actions.iter().map(|s| s.to_string()).collect(), expire_timeout: -1, sensitive: false, persistent: false, enter_ms: None, card: None }
    }

    #[test]
    fn the_inline_reply_action_is_spotted_with_its_label() {
        assert!(has_inline_reply(&notif(&["default", "Open", "inline-reply", "Answer"])));
        assert_eq!(reply_label(&notif(&["inline-reply", "Answer"])), "Answer");
        assert_eq!(reply_label(&notif(&["inline-reply", ""])), "Reply");
        assert!(!has_inline_reply(&notif(&["open", "Open"])));
        assert!(!has_inline_reply(&notif(&[])));
        assert!(!has_inline_reply(&notif(&["inline-reply"])), "a key without its label is not a pair");
    }

    #[test]
    fn typing_editing_and_sending() {
        let mut r = Reply::new(5);
        assert!(!r.can_send() && r.to_send().is_none());
        r.insert("hel");
        r.insert("lo\n\u{7}");
        assert_eq!(r.text, "hello", "control characters are dropped");
        r.backspace();
        assert_eq!(r.text, "hell");
        r.insert("   ");
        assert_eq!(r.to_send().as_deref(), Some("hell"), "trimmed");
        let mut blank = Reply::new(1);
        blank.insert("   ");
        assert!(!blank.can_send());
        let mut long = Reply::new(2);
        long.insert(&"x".repeat(MAX_LEN + 50));
        assert_eq!(long.text.chars().count(), MAX_LEN);
        r.backspace();
        for _ in 0..10 {
            r.backspace();
        }
        assert_eq!(r.text, "");
    }

    #[test]
    fn enter_sends_escape_cancels_backspace_edits() {
        assert_eq!(key_action(28), KeyAction::Send);
        assert_eq!(key_action(96), KeyAction::Send);
        assert_eq!(key_action(1), KeyAction::Cancel);
        assert_eq!(key_action(14), KeyAction::Backspace);
        assert_eq!(key_action(30), KeyAction::None, "a letter is text, not an action");
    }

    #[test]
    fn the_field_and_send_button_sit_along_the_bottom_of_the_taller_card() {
        let card = (16, 16, 348u32, 80 + EXTRA_H as u32);
        let (f, s) = field_rects(card);
        assert_eq!((f.1, s.1), (16 + 80 + EXTRA_H - 12 - 32, 16 + 80 + EXTRA_H - 12 - 32));
        assert!(f.0 + f.2 as i32 + 8 <= s.0, "the field ends before the button");
        assert!(s.0 + s.2 as i32 <= card.0 + card.2 as i32 - 14 + 1, "inside the card");
        assert_eq!(f.3, 32);
        assert!(f.1 >= card.1 + 80, "below the text rows");
    }

    #[test]
    fn a_long_reply_shows_its_end() {
        let m = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(visible_tail("short", 100.0, &m), "short");
        assert_eq!(visible_tail("abcdefghijklmnop", 50.0, &m), "lmnop");
        assert_eq!(visible_tail("", 50.0, &m), "");
    }
}
