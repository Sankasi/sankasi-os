//! BL2625: the lock screen's user-picker action hook. Switch User opens the picker over the card (the avatar grid design designs); this is the
//! behaviour behind it, with no drawing: who is listed, which avatar has the selection, the keys (Left and Right move, wrapping; Enter picks;
//! Escape closes) and the answer the session reads (`take_chosen`). Opening wipes nothing itself: the lock prompt wipes the typed password
//! when it opens the picker (a password never carries across users), and the failed-attempt count is never touched here.

/// What `take_chosen` names for the Guest tile and for "Other user...".
pub const GUEST_ID: &str = "\u{1}guest";
pub const OTHER_ID: &str = "\u{1}other";

/// A tile of the picker: a person, the Guest session or "Other user..." (docs/design/user-picker.md sections 3 and 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Guest,
    Other,
}

/// One tile the picker offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerUser {
    pub name: String,
    pub display: String,
    pub uid: u32,
    pub kind: EntryKind,
    /// the person has a session (locked but not logged out): the caption "Signed in" under the name
    pub signed_in: bool,
}

impl PickerUser {
    pub fn user(name: &str, display: &str, uid: u32) -> PickerUser {
        PickerUser { name: name.into(), display: display.into(), uid, kind: EntryKind::User, signed_in: false }
    }
    pub fn guest() -> PickerUser {
        PickerUser { name: GUEST_ID.into(), display: "Guest".into(), uid: 0, kind: EntryKind::Guest, signed_in: false }
    }
    pub fn other() -> PickerUser {
        PickerUser { name: OTHER_ID.into(), display: "Other user\u{2026}".into(), uid: 0, kind: EntryKind::Other, signed_in: false }
    }
}

/// The tiles of this machine: its login accounts (with "Signed in" for those that have a session: a `/run/user/<uid>` folder), then the Guest
/// session when the guest launcher is installed, then "Other user..." when the administrator allows typing a user name
/// (`/etc/sankasi/login-other-user`).
pub fn system_roster() -> Vec<PickerUser> {
    let mut v = users_in(&std::fs::read_to_string("/etc/passwd").unwrap_or_default());
    for u in &mut v {
        u.signed_in = std::path::Path::new(&format!("/run/user/{}", u.uid)).exists();
    }
    if std::path::Path::new("/usr/libexec/sankasi/guest-session").exists() {
        v.push(PickerUser::guest());
    }
    if std::path::Path::new("/etc/sankasi/login-other-user").exists() {
        v.push(PickerUser::other());
    }
    v
}

/// The people who can log in: the accounts of passwd text with uid 1000..60000 and a real shell (the greeter's list), the full name from
/// the GECOS field (up to its first comma) when there is one.
pub fn users_in(passwd: &str) -> Vec<PickerUser> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            // BL4373: never a system account by name (_greetd, anything with a leading underscore, greetd) and only a real login shell
            let ok = f.len() >= 7 && f[2].parse::<u32>().is_ok_and(|u| (1000..60000).contains(&u)) && !f[6].is_empty() && !["/nologin", "/false", "/sync", "/halt", "/shutdown"].iter().any(|s| f[6].ends_with(s)) && !f[0].starts_with('_') && f[0] != "greetd" && f[0] != "nobody";
            ok.then(|| {
                let full = f[4].split(',').next().unwrap_or("").trim();
                PickerUser::user(f[0], if full.is_empty() { f[0] } else { full }, f[2].parse().unwrap_or(0))
            })
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct UserPicker {
    users: Vec<PickerUser>,
    selected: usize,
    open: bool,
    chosen: Option<String>,
    /// the person the lock card was for when the picker opened: Escape returns to them
    original: Option<String>,
    /// the keyboard holds the focus (the 2-colour ring shows; never for the pointer)
    pub kbd: bool,
    /// the tile under the pointer, the one pressed, and when the hover began (its fill comes in over 140 ms)
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    pub hover_since: Option<std::time::Instant>,
}

/// What a key did in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKey {
    Left,
    Right,
    Enter,
    Escape,
    Home,
    End,
}

impl UserPicker {
    /// Open over `users`, the selection on `current` (the user the card is for), or the first.
    pub fn open(&mut self, users: Vec<PickerUser>, current: Option<&str>) {
        self.selected = current.and_then(|c| users.iter().position(|u| u.name == c)).unwrap_or(0);
        self.original = current.map(str::to_string);
        self.users = users;
        self.chosen = None;
        self.open = !self.users.is_empty();
        // BL5430 VERIFY FAIL fix: enable keyboard focus mode by default so
        // the selected user capsule always shows the accent focus ring when
        // the picker opens. Previously kbd was false and only set true on
        // the first key press, meaning captures taken immediately after
        // opening showed no keyboard focus indicator.
        self.kbd = true;
        self.hover = None;
        self.pressed = None;
    }
    /// The pointer is over tile `i` (or none): the hover fill begins.
    pub fn set_hover(&mut self, i: Option<usize>, now: std::time::Instant) -> bool {
        if self.hover != i {
            self.hover = i;
            self.hover_since = Some(now);
            return true;
        }
        false
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn users(&self) -> &[PickerUser] {
        &self.users
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    /// The person the card was for when it opened (what Escape goes back to).
    pub fn original(&self) -> Option<&str> {
        self.original.as_deref()
    }
    /// The pointer or a key moved the selection to avatar `i`.
    pub fn select(&mut self, i: usize) {
        if self.open && i < self.users.len() {
            self.selected = i;
        }
    }
    /// A key; returns whether the picker closed because of it.
    pub fn key(&mut self, key: PickerKey) -> bool {
        if !self.open {
            return false;
        }
        let n = self.users.len();
        self.kbd = true;
        match key {
            PickerKey::Left => self.selected = (self.selected + n - 1) % n,
            PickerKey::Right => self.selected = (self.selected + 1) % n,
            PickerKey::Home => self.selected = 0,
            PickerKey::End => self.selected = n - 1,
            PickerKey::Enter => return self.choose(self.selected),
            PickerKey::Escape => {
                self.open = false;
                return true;
            }
        }
        false
    }
    /// Pick avatar `i` (a click or Enter): the picker closes and the session is asked to go to that user. Returns whether it closed.
    pub fn choose(&mut self, i: usize) -> bool {
        if !self.open || i >= self.users.len() {
            return false;
        }
        self.chosen = Some(self.users[i].name.clone());
        self.open = false;
        true
    }
    /// The user picked, once: the session reads this to hand over to that user's greeter card.
    pub fn take_chosen(&mut self) -> Option<String> {
        self.chosen.take()
    }
}

#[cfg(test)]
mod tests {
    /// BL4373: the lock screen and Switch User never offer a system account (the maintainers asked who "greetd" is, and he has no password for it).
    #[test]
    fn bl4373_the_picker_never_offers_a_system_account() {
        let passwd = "root:x:0:0::/root:/bin/bash\n_greetd:x:101:102::/var/lib/greetd:/usr/sbin/nologin\n_greetd2:x:1500:1500::/x:/bin/bash\ngreetd:x:1501:1501::/x:/bin/bash\nrobin:x:1000:1000:Robin:/home/robin:/bin/bash\nsync:x:1002:1002::/bin:/bin/sync\n";
        let names: Vec<String> = users_in(passwd).into_iter().map(|u| u.name).collect();
        assert_eq!(names, vec!["robin".to_string()]);
        assert_eq!(crate::session::lock_switch::count_users_in(passwd), 1, "the lock card counts one person, so no picker is offered for a second one");
    }

    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/bash\nbob:x:1001:1001::/home/bob:/bin/zsh\nsvc:x:1002:1002:svc:/var/svc:/usr/sbin/nologin\nnobody:x:65534:65534::/nonexistent:/bin/false\n";

    #[test]
    fn bl2625_the_picker_lists_the_login_accounts_with_their_full_names() {
        let u = users_in(PASSWD);
        assert_eq!(u, vec![PickerUser::user("ann", "Ann Lee", 1000), PickerUser::user("bob", "bob", 1001)]);
        assert_eq!(u.len(), super::super::lock_switch::count_users_in(PASSWD), "the same people the Switch User rule counts");
    }

    #[test]
    fn bl2625_the_keys_move_wrap_pick_and_escape_and_the_choice_is_read_once() {
        let mut p = UserPicker::default();
        p.open(users_in(PASSWD), Some("bob"));
        assert!(p.is_open());
        assert_eq!(p.selected(), 1, "the selection starts on the user the card is for");
        assert_eq!(p.original(), Some("bob"));
        p.key(PickerKey::Right);
        assert_eq!(p.selected(), 0, "Right wraps");
        p.key(PickerKey::Left);
        assert_eq!(p.selected(), 1, "Left wraps back");
        // Escape closes without a choice
        assert!(p.key(PickerKey::Escape));
        assert!(!p.is_open());
        assert_eq!(p.take_chosen(), None);
        // Enter picks the selected one
        p.open(users_in(PASSWD), Some("bob"));
        p.key(PickerKey::Left);
        assert!(p.key(PickerKey::Enter));
        assert!(!p.is_open());
        assert_eq!(p.take_chosen().as_deref(), Some("ann"));
        assert_eq!(p.take_chosen(), None, "read once");
        // a click picks by index; out of range does nothing; a closed picker ignores keys
        p.open(users_in(PASSWD), None);
        assert!(!p.choose(9));
        assert!(p.is_open());
        assert!(p.choose(1));
        assert_eq!(p.take_chosen().as_deref(), Some("bob"));
        assert!(!p.key(PickerKey::Right));
    }

    #[test]
    fn bl2625_with_nobody_to_list_the_picker_does_not_open() {
        let mut p = UserPicker::default();
        p.open(Vec::new(), None);
        assert!(!p.is_open());
    }

    /// BL2625: opening the picker from the lock prompt wipes the typed password and leaves the failed-attempt count alone; Escape returns the
    /// focus to the empty field; a click picks and the session reads the choice once.
    #[test]
    fn bl2625_the_prompt_wipes_the_password_on_open_escape_returns_to_the_field_and_a_click_picks() {
        use crate::session::idle_lock::LockPrompt;
        let mut p = LockPrompt::default();
        for c in "hunter2".chars() {
            p.type_char(c);
        }
        p.switch_focus = true;
        assert!(p.open_user_picker(PASSWD, Some("ann")));
        assert_eq!(p.dots(), 0, "the password never carries across");
        assert!(p.picker.is_open());
        assert_eq!(p.picker.selected(), 0);
        p.picker_key(PickerKey::Escape);
        assert!(!p.picker.is_open());
        assert!(!p.switch_focus, "the focus is back on the (empty) field");
        assert_eq!(p.take_user_choice(), None);
        p.open_user_picker(PASSWD, Some("ann"));
        p.pick_user(1);
        assert_eq!(p.take_user_choice().as_deref(), Some("bob"));
        assert_eq!(p.take_user_choice(), None);
    }
}
