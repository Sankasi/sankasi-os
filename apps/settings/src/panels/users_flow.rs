//! BL1840/BL1841/BL1842: the Users pane's account flows on accountsservice and polkit: the Add User form, the Remove User choice
//! (Keep files or Delete files, behind a polkit prompt) and the avatar picker.
//!
//! The forms use the pane's existing cards, rows, field bodies, switches and buttons. Anything beyond that (the built-in avatar
//! art, the look of the dialog) is design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;

/// Names that belong to the system or would mislead: never offered to a person.
const RESERVED: &[&str] = &[
    "root", "daemon", "bin", "sys", "sync", "games", "man", "lp", "mail", "news", "uucp", "proxy", "www-data", "backup", "list", "irc", "gnats",
    "nobody", "admin", "administrator", "guest", "sudo", "wheel", "adm", "sankasi", "greeter", "greetd", "user", "users", "shutdown", "halt",
    "operator", "postmaster", "ftp", "ssh", "sshd", "messagebus", "polkitd",
];

/// Why `name` cannot be a username, or Ok. `existing` is every account name on the system (system accounts included).
pub(crate) fn validate_username(name: &str, existing: &[String]) -> Result<(), String> {
    if name.is_empty() {
        return Err("Enter a username.".into());
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_lowercase() || first == '_') {
        return Err("A username starts with a lowercase letter.".into());
    }
    if name.len() > 32 {
        return Err("A username is at most 32 characters.".into());
    }
    if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Err("Use only lowercase letters, digits, - and _.".into());
    }
    if RESERVED.contains(&name) || name.starts_with("systemd-") {
        return Err(format!("\"{name}\" is reserved for the system."));
    }
    if existing.iter().any(|e| e == name) {
        return Err(format!("An account named \"{name}\" already exists."));
    }
    Ok(())
}

/// A username suggested by a full name: its first word, lowercase letters and digits only ("Ada Lovelace" is "ada").
pub(crate) fn suggest_username(full_name: &str) -> String {
    let word = full_name.split_whitespace().next().unwrap_or("");
    let mut s: String = word.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect();
    if s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.insert(0, 'u');
    }
    s.truncate(32);
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strength {
    Empty,
    Weak,
    Fair,
    Strong,
}

pub(crate) fn password_strength(pw: &str) -> Strength {
    if pw.is_empty() {
        return Strength::Empty;
    }
    let classes = [pw.chars().any(|c| c.is_ascii_lowercase()), pw.chars().any(|c| c.is_ascii_uppercase()), pw.chars().any(|c| c.is_ascii_digit()), pw.chars().any(|c| !c.is_ascii_alphanumeric())]
        .iter()
        .filter(|b| **b)
        .count();
    let len = pw.chars().count();
    if len >= 12 && classes >= 3 {
        Strength::Strong
    } else if len >= 8 && classes >= 2 {
        Strength::Fair
    } else {
        Strength::Weak
    }
}

pub(crate) fn strength_hint(s: Strength) -> &'static str {
    match s {
        Strength::Empty => "",
        Strength::Weak => "Weak: use at least 8 characters and mix letters, digits and symbols",
        Strength::Fair => "Fair: a longer password is stronger",
        Strength::Strong => "Strong",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddField {
    Name,
    Username,
    Password,
    Confirm,
}

impl AddField {
    fn next(self) -> AddField {
        match self {
            AddField::Name => AddField::Username,
            AddField::Username => AddField::Password,
            AddField::Password => AddField::Confirm,
            AddField::Confirm => AddField::Name,
        }
    }
    fn index(self) -> u8 {
        self as u8
    }
    pub(crate) fn from_index(i: u8) -> AddField {
        match i {
            0 => AddField::Name,
            1 => AddField::Username,
            2 => AddField::Password,
            _ => AddField::Confirm,
        }
    }
}

/// BL3101: Dialog enter animation duration (slow token, 360 ms per look-and-feel §9).
pub(crate) const ADD_DIALOG_ENTER_MS: u64 = 360;

/// BL3101: Avatar picker tile size in the Add User dialog grid (px).
pub(crate) const ADD_AVATAR_TILE: u32 = 48;

/// BL3101: Gap between avatar tiles in the grid (px, space.2).
pub(crate) const ADD_AVATAR_GAP: u32 = 8;

/// BL3101: Accent ring width on the selected avatar (px).
pub(crate) const ADD_AVATAR_RING_PX: f32 = 2.0;

/// BL3101: Add User dialog dimensions (px).
pub(crate) const ADD_DIALOG_W: u32 = 480;
pub(crate) const ADD_DIALOG_H: u32 = 400;

/// BL3101: Add User dialog corner radius (lg = 14 px per look-and-feel §7).
pub(crate) const ADD_DIALOG_RADIUS: f32 = 14.0;

#[derive(Clone, Debug)]
pub(crate) struct AddForm {
    pub name: String,
    pub username: String,
    pub password: String,
    pub confirm: String,
    pub admin: bool,
    pub focus: Option<AddField>,
    /// The username was typed by hand: stop suggesting one from the name.
    pub username_touched: bool,
    pub error: Option<String>,
    /// BL3101: index into DEFAULT_AVATARS for the chosen avatar in the Add dialog,
    /// or None for random assignment at creation time.
    pub avatar_choice: Option<usize>,
    /// BL3101: when the dialog was opened (for slow-token enter animation).
    pub opened_at: std::time::Instant,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            username: String::new(),
            password: String::new(),
            confirm: String::new(),
            admin: false,
            focus: Some(AddField::Name),
            username_touched: false,
            error: None,
            avatar_choice: None,
            opened_at: std::time::Instant::now(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RemoveAsk {
    pub user: String,
    pub display: String,
    pub size: Option<u64>,
}

#[derive(Clone, Debug)]
pub(crate) enum Flow {
    None,
    Add(AddForm),
    Remove(RemoveAsk),
    /// BL1842: the avatar picker of this account.
    Avatar(String),
}

thread_local! {
    static FLOW: std::cell::RefCell<Flow> = const { std::cell::RefCell::new(Flow::None) };
    /// The last change's note, and the account it is about (BL1970: shown inside that account's row).
    static NOTE: std::cell::RefCell<Option<(String, bool, Option<String>)>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// Tests: what the flow drew ("hint:<text>", "error:<text>", "remove:<text>").
    pub(crate) static FLOW_LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn reset() {
    FLOW.with(|f| *f.borrow_mut() = Flow::None);
    NOTE.with(|n| *n.borrow_mut() = None);
}

pub(crate) fn note() -> Option<(String, bool)> {
    NOTE.with(|n| n.borrow().clone().map(|(t, ok, _)| (t, ok)))
}

/// BL1970: the note when it is about `user`.
pub(crate) fn note_for(user: &str) -> Option<(String, bool)> {
    NOTE.with(|n| n.borrow().clone().filter(|(_, _, u)| u.as_deref() == Some(user)).map(|(t, ok, _)| (t, ok)))
}

fn set_note(text: impl Into<String>, ok: bool) {
    let t = text.into();
    NOTE.with(|n| *n.borrow_mut() = Some((t, ok, None)));
}

/// BL1970: a note about one account: it appears beside that account, not in a banner above the list.
fn set_note_for(user: &str, text: impl Into<String>, ok: bool) {
    let t = text.into();
    NOTE.with(|n| *n.borrow_mut() = Some((t, ok, Some(user.to_string()))));
}

pub(crate) fn active() -> bool {
    FLOW.with(|f| !matches!(*f.borrow(), Flow::None))
}

pub(crate) fn add_form() -> Option<AddForm> {
    FLOW.with(|f| match &*f.borrow() {
        Flow::Add(a) => Some(a.clone()),
        _ => None,
    })
}

pub(crate) fn remove_ask() -> Option<RemoveAsk> {
    FLOW.with(|f| match &*f.borrow() {
        Flow::Remove(r) => Some(r.clone()),
        _ => None,
    })
}

pub(crate) fn avatar_open() -> Option<String> {
    FLOW.with(|f| match &*f.borrow() {
        Flow::Avatar(u) => Some(u.clone()),
        _ => None,
    })
}

thread_local! {
    /// BL2713: the picker's keyboard focus: a default avatar (0..DEFAULT_AVATARS), or the "Choose a photo" button (DEFAULT_AVATARS); None until a key is used.
    static AVATAR_FOCUS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn avatar_focus() -> Option<usize> {
    AVATAR_FOCUS.with(|f| f.get())
}

/// The picker's keys (docs/design/avatars.md 6.3): Left and Right move along a row, Up and Down between rows, Home and End to the first and
/// last avatar, Tab through the twelve and the "Choose a photo" button, Enter or Space choose, Escape closes. True when the picker took the key.
fn avatar_key(code: u32, user: &str) -> bool {
    const CHOOSE: usize = DEFAULT_AVATARS;
    let cur = avatar_focus();
    let start = cur.unwrap_or_else(|| selected_default(user).unwrap_or(0));
    let set = |i: Option<usize>| AVATAR_FOCUS.with(|f| f.set(i));
    match code {
        1 => {
            cancel();
            true
        }
        // the arrows: the first press only shows the focus (on the chosen avatar, else the first)
        105 | 106 | 103 | 108 | 102 | 107 if cur.is_none() => {
            set(Some(start));
            true
        }
        105 => {
            if start < CHOOSE && !start.is_multiple_of(4) { set(Some(start - 1)) }
            true
        }
        106 => {
            if start < CHOOSE && start % 4 < 3 { set(Some(start + 1)) }
            true
        }
        103 => {
            set(Some(if start == CHOOSE { CHOOSE - 4 } else if start >= 4 { start - 4 } else { start }));
            true
        }
        108 => {
            set(Some(if start == CHOOSE { CHOOSE } else if start + 4 < CHOOSE { start + 4 } else { start }));
            true
        }
        102 => {
            set(Some(0));
            true
        }
        107 => {
            set(Some(CHOOSE - 1));
            true
        }
        15 => {
            set(Some(match cur { None => 0, Some(c) if c >= CHOOSE => 0, Some(c) => c + 1 }));
            true
        }
        28 | 96 | 57 => {
            match cur {
                Some(i) if i < CHOOSE => {
                    let _ = pick_builtin(i);
                }
                Some(_) => {
                    let _ = choose_file();
                }
                None => {}
            }
            true
        }
        _ => false,
    }
}

pub(crate) fn begin_avatar(user: &str) {
    AVATAR_FOCUS.with(|f| f.set(None));
    FLOW.with(|f| *f.borrow_mut() = Flow::Avatar(user.to_string()));
    NOTE.with(|n| *n.borrow_mut() = None);
}

/// The default avatars: design review 17 Dec 4:10 PM, the installer's 12 Suggestions (sankasi_avatars::gallery), shown as a 4 x 3 grid, so a
/// new account here starts the same way as the first one did in the installer.
pub(crate) const DEFAULT_AVATARS: usize = sankasi_avatars::gallery::SUGGESTIONS.len();

/// Rows of the 4-wide default grid.
pub(crate) const AVATAR_ROWS: usize = DEFAULT_AVATARS.div_ceil(4);

/// Default avatar number `i` as a 512 px square picture (transparent outside its circle).
pub(crate) fn builtin_avatar(i: usize) -> image::RgbaImage {
    let raw = sankasi_avatars::gallery::picture_rgba(i % DEFAULT_AVATARS, 512).unwrap_or_else(|| vec![0; 512 * 512 * 4]);
    image::RgbaImage::from_raw(512, 512, raw).unwrap_or_else(|| image::RgbaImage::new(512, 512))
}

/// Default avatar `i` at `size` px, kept (the picker draws twelve of them every frame).
pub(crate) fn avatar_icon(i: usize, size: u32) -> std::rc::Rc<image::RgbaImage> {
    thread_local! {
        static ICONS: std::cell::RefCell<std::collections::HashMap<(usize, u32), std::rc::Rc<image::RgbaImage>>> = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(hit) = ICONS.with(|c| c.borrow().get(&(i, size)).cloned()) {
        return hit;
    }
    let raw = sankasi_avatars::gallery::picture_rgba(i % DEFAULT_AVATARS, size).unwrap_or_else(|| vec![0; (size * size * 4) as usize]);
    let img = std::rc::Rc::new(image::RgbaImage::from_raw(size, size, raw).unwrap_or_else(|| image::RgbaImage::new(size, size)));
    ICONS.with(|c| c.borrow_mut().insert((i, size), img.clone()));
    img
}

/// Where the signed-in account's chosen default avatar is remembered (the picker marks it): `~/.config/sankasi/avatar`.
fn selected_file() -> Option<std::path::PathBuf> {
    crate::avatar_choice::file()
}

/// Which default avatar the signed-in account has chosen, when it is one.
pub(crate) fn selected_default(user: &str) -> Option<usize> {
    if user != crate::system_info::current_user() {
        return None;
    }
    let name = std::fs::read_to_string(selected_file()?).ok()?;
    sankasi_avatars::gallery::suggestion_index(&name)
}

fn remember_default(user: &str, i: Option<usize>) {
    if user != crate::system_info::current_user() {
        return;
    }
    match i {
        Some(i) => crate::avatar_choice::save(sankasi_avatars::gallery::SUGGESTIONS[i % DEFAULT_AVATARS]),
        None => crate::avatar_choice::clear(),
    }
}

/// A new account gets one of the 12 Suggestions at random (design review 17 Dec, as the installer does), none given out twice on this machine until all have been (spec 3): the machine's record
/// of the motifs, the picture to ~/.face (for the signed-in account) and to the account's AccountsService icon. Returns the motif.
pub(crate) fn assign_default_avatar(user: &str) -> Result<&'static str, String> {
    // a test keeps its own record (the machine's and the person's are never touched by the suite)
    // (per test thread: HOME is each test's own, so tests that make accounts do not spend one another's no-repeat avatars)
    #[cfg(test)]
    let state = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| std::env::temp_dir().display().to_string())).join(".sankasi-test-assigned-avatars").join("assigned-avatars");
    #[cfg(not(test))]
    let state = sankasi_avatars::state_path();
    let name = sankasi_avatars::assign_random_in(&state, sankasi_avatars::random_seed(), &sankasi_avatars::gallery::SUGGESTIONS).map_err(|e| format!("could not record the avatar: {e}"))?;
    let i = sankasi_avatars::gallery::suggestion_index(name).unwrap_or(0);
    write_avatar(user, &image::DynamicImage::ImageRgba8(builtin_avatar(i)))?;
    remember_default(user, Some(i));
    Ok(name)
}

/// Open a picture by its content, not its name: `~/.face` has no extension.
pub(crate) fn open_picture(path: &std::path::Path) -> Result<image::DynamicImage, String> {
    image::io::Reader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())
}

/// A picture as an avatar: the centred square of it, 512 px on a side.
pub(crate) fn square_512(img: &image::DynamicImage) -> image::RgbaImage {
    let rgba = img.to_rgba8();
    let side = rgba.width().min(rgba.height());
    let (x0, y0) = ((rgba.width() - side) / 2, (rgba.height() - side) / 2);
    let square = image::imageops::crop_imm(&rgba, x0, y0, side, side).to_image();
    image::imageops::resize(&square, 512, 512, image::imageops::FilterType::Lanczos3)
}

/// Make `picture` the account's avatar: a 512 px square written to ~/.face (the signed-in account) and handed to accountsservice as the
/// account's icon, which the greeter, the top bar's user menu and the Users row read.
pub(crate) fn apply_avatar(user: &str, picture: &image::DynamicImage) -> Result<String, String> {
    write_avatar(user, picture)?;
    remember_default(user, None);
    cancel();
    set_note_for(user, "Profile picture changed.", true);
    Ok(format!("avatar {user}"))
}

/// The writing of `apply_avatar`: the picture to ~/.face (the signed-in account) and to the account's icon, with no dialog change.
fn write_avatar(user: &str, picture: &image::DynamicImage) -> Result<(), String> {
    let square = square_512(picture);
    let me = crate::system_info::current_user();
    let target = if user == me {
        let home = crate::tenv::var("HOME").map_err(|e| e.to_string())?;
        std::path::PathBuf::from(home).join(".face")
    } else {
        std::env::temp_dir().join(format!("sankasi-avatar-{user}.png"))
    };
    square.save_with_format(&target, image::ImageFormat::Png).map_err(|e| format!("could not write {}: {e}", target.display()))?;
    crate::accounts::set_avatar(user, target.to_str())
}

pub(crate) fn pick_builtin(i: usize) -> Result<String, String> {
    let Some(user) = avatar_open() else { return Err("No picker is open.".into()) };
    write_avatar(&user, &image::DynamicImage::ImageRgba8(builtin_avatar(i)))?;
    remember_default(&user, Some(i));
    cancel();
    set_note_for(&user, "Profile picture changed.", true);
    Ok(format!("avatar {user}"))
}

/// A picture from a file (what the Files chooser returned).
pub(crate) fn pick_file(path: &std::path::Path) -> Result<String, String> {
    let Some(user) = avatar_open() else { return Err("No picker is open.".into()) };
    let img = open_picture(path).map_err(|e| format!("Could not read that picture: {e}"))?;
    apply_avatar(&user, &img)
}

/// Choose picture from Files: the portal's chooser (a test's fixture path stands in for it).
pub(crate) fn choose_file() -> Result<String, String> {
    #[cfg(test)]
    let chosen = CHOSEN.with(|c| c.borrow().clone()).ok_or("no picture was chosen".to_string());
    #[cfg(not(test))]
    let chosen = crate::wallpaper_pane::portal_choose_image().and_then(|v| v.into_iter().next().ok_or_else(|| "No picture was chosen.".to_string()));
    let path = chosen?;
    pick_file(&path)
}

#[cfg(test)]
thread_local! {
    pub(crate) static CHOSEN: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// BL3711 (BL533): Take a photo: the Camera app runs with `--avatar-crop <file>`, takes one photo and writes its centre square there; the
/// picture is then applied as for a chosen file. Closing the Camera without a photo changes nothing. A test's fixture stands in for the Camera.
pub(crate) fn take_photo() -> Result<String, String> {
    let out = std::env::temp_dir().join(format!("sankasi-avatar-{}.jpg", std::process::id()));
    let _ = std::fs::remove_file(&out);
    run_camera(&out)?;
    if !out.exists() {
        return Err("No photo was taken.".into());
    }
    let r = pick_file(&out);
    let _ = std::fs::remove_file(&out);
    r
}

#[cfg(not(test))]
fn run_camera(out: &std::path::Path) -> Result<(), String> {
    let mut cmd = crate::accounts::take_photo_command();
    cmd.arg(out);
    cmd.status().map(|_| ()).map_err(|e| format!("The Camera could not be started: {e}"))
}

#[cfg(test)]
fn run_camera(out: &std::path::Path) -> Result<(), String> {
    // the Camera's work: the fixture picture, if the test set one, is "the photo taken"
    if let Some(p) = CAMERA_SHOT.with(|c| c.borrow().clone()) {
        std::fs::copy(p, out).map_err(|e| e.to_string())?;
    }
    CAMERA_RAN.with(|c| c.set(true));
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(crate) static CAMERA_SHOT: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
    pub(crate) static CAMERA_RAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Remove: the account has no picture (the initials show again).
pub(crate) fn remove_avatar() -> Result<String, String> {
    let Some(user) = avatar_open() else { return Err("No picker is open.".into()) };
    if user == crate::system_info::current_user() {
        if let Ok(home) = crate::tenv::var("HOME") {
            let _ = std::fs::remove_file(std::path::PathBuf::from(home).join(".face"));
        }
    }
    crate::accounts::set_avatar(&user, None)?;
    remember_default(&user, None);
    cancel();
    set_note_for(&user, "Profile picture removed.", true);
    Ok(format!("avatar {user} removed"))
}

pub(crate) fn begin_add() {
    FLOW.with(|f| *f.borrow_mut() = Flow::Add(AddForm {
        focus: Some(AddField::Name),
        opened_at: std::time::Instant::now(),
        ..Default::default()
    }));
    NOTE.with(|n| *n.borrow_mut() = None);
}

/// BL3101: select an avatar in the Add User dialog's picker grid.
pub(crate) fn add_avatar_pick(i: usize) {
    FLOW.with(|f| {
        if let Flow::Add(a) = &mut *f.borrow_mut() {
            a.avatar_choice = Some(i % DEFAULT_AVATARS);
        }
    });
}

pub(crate) fn cancel() {
    AVATAR_FOCUS.with(|f| f.set(None));
    FLOW.with(|f| *f.borrow_mut() = Flow::None);
}

pub(crate) fn focus_field(i: u8) {
    FLOW.with(|f| {
        if let Flow::Add(a) = &mut *f.borrow_mut() {
            a.focus = Some(AddField::from_index(i));
        }
    });
}

pub(crate) fn toggle_admin() {
    FLOW.with(|f| {
        if let Flow::Add(a) = &mut *f.borrow_mut() {
            a.admin = !a.admin;
        }
    });
}

/// A typed character into the Add form's focused field. True when the form took it.
pub(crate) fn typing(c: char) -> bool {
    FLOW.with(|f| {
        let Flow::Add(a) = &mut *f.borrow_mut() else { return false };
        if c.is_control() {
            return true;
        }
        a.error = None;
        match a.focus.unwrap_or(AddField::Name) {
            AddField::Name => {
                if a.name.chars().count() < 64 {
                    a.name.push(c);
                }
                if !a.username_touched {
                    a.username = suggest_username(&a.name);
                }
            }
            AddField::Username => {
                a.username_touched = true;
                // a username is lowercase: a capital typed here is its lowercase
                if a.username.len() < 32 {
                    a.username.push(c.to_ascii_lowercase());
                }
            }
            AddField::Password => {
                if a.password.chars().count() < 128 {
                    a.password.push(c);
                }
            }
            AddField::Confirm => {
                if a.confirm.chars().count() < 128 {
                    a.confirm.push(c);
                }
            }
        }
        true
    })
}

/// Backspace, Tab, Return, Esc in the Add form or the Remove choice. True when used.
pub(crate) fn key(code: u32) -> bool {
    if let Some(user) = avatar_open() {
        return avatar_key(code, &user);
    }
    if let Some(_r) = remove_ask() {
        if code == 1 {
            cancel();
            return true;
        }
        return false;
    }
    let Some(form) = add_form() else { return false };
    match code {
        14 => FLOW.with(|f| {
            if let Flow::Add(a) = &mut *f.borrow_mut() {
                a.error = None;
                match a.focus.unwrap_or(AddField::Name) {
                    AddField::Name => {
                        a.name.pop();
                        if !a.username_touched {
                            a.username = suggest_username(&a.name);
                        }
                    }
                    AddField::Username => {
                        a.username.pop();
                        a.username_touched = true;
                    }
                    AddField::Password => {
                        a.password.pop();
                    }
                    AddField::Confirm => {
                        a.confirm.pop();
                    }
                }
            }
        }),
        15 => FLOW.with(|f| {
            if let Flow::Add(a) = &mut *f.borrow_mut() {
                a.focus = Some(form.focus.unwrap_or(AddField::Name).next());
            }
        }),
        28 | 96 => {
            let _ = submit();
        }
        1 => cancel(),
        _ => return false,
    }
    true
}

/// The names of every account on the system, listed or not.
fn existing_names() -> Vec<String> {
    #[cfg_attr(test, allow(unused_mut))]
    let mut v: Vec<String> = crate::accounts::list_users().into_iter().map(|u| u.username).collect();
    #[cfg(not(test))]
    v.extend(std::fs::read_to_string("/etc/passwd").unwrap_or_default().lines().filter_map(|l| l.split(':').next()).map(String::from));
    v
}

/// Check the form and create the account. Err is the form's own message (also shown in it); Ok is a line for the log.
pub(crate) fn submit() -> Result<String, String> {
    let Some(form) = add_form() else { return Err("No form is open.".into()) };
    let fail = |m: &str| -> Result<String, String> {
        FLOW.with(|f| {
            if let Flow::Add(a) = &mut *f.borrow_mut() {
                a.error = Some(m.to_string());
            }
        });
        Err(m.to_string())
    };
    if form.name.trim().is_empty() {
        return fail("Enter the person's full name.");
    }
    if let Err(e) = validate_username(&form.username, &existing_names()) {
        return fail(&e);
    }
    if form.password.is_empty() {
        return fail("Enter a password.");
    }
    if form.password != form.confirm {
        return fail("The two passwords do not match.");
    }
    match crate::accounts::create_user(&form.username, form.name.trim(), form.admin, &form.password) {
        Ok(uid) => {
            // BL3101: use the chosen avatar from the dialog grid, or fall back to random.
            if let Some(i) = form.avatar_choice {
                let _ = write_avatar(&form.username, &image::DynamicImage::ImageRgba8(builtin_avatar(i)));
                remember_default(&form.username, Some(i));
            } else {
                let _ = assign_default_avatar(&form.username);
            }
            cancel();
            set_note(format!("Created the account {}.", form.username), true);
            Ok(format!("add user {} uid {uid}", form.username))
        }
        Err(e) => fail(&crate::panels::datetime::explain(&e)),
    }
}

/// Why `user` may not be removed, if so: the account in use, or the last administrator.
pub(crate) fn removal_refusal(user: &str) -> Option<String> {
    if user == crate::system_info::current_user() {
        return Some("You cannot remove the account you are signed in to.".into());
    }
    let all = crate::accounts::list_users();
    let admins = all.iter().filter(|u| u.is_admin).count();
    if all.iter().any(|u| u.username == user && u.is_admin) && admins <= 1 {
        return Some("You cannot remove the last administrator.".into());
    }
    None
}

/// Remove was asked for `user`: refusals first, then the polkit prompt, then the choice between keeping and deleting the files.
pub(crate) fn begin_remove(user: &str) -> Result<String, String> {
    if let Some(why) = removal_refusal(user) {
        set_note_for(user, why.clone(), false);
        return Err(why);
    }
    if let Err(e) = crate::accounts::authorize_user_admin() {
        set_note_for(user, crate::panels::datetime::explain(&e), false);
        return Err(e);
    }
    let display = crate::accounts::list_users().iter().find(|u| u.username == user).map(|u| if u.real_name.is_empty() { u.username.clone() } else { u.real_name.clone() }).unwrap_or_else(|| user.to_string());
    let size = crate::accounts::home_size(user);
    FLOW.with(|f| *f.borrow_mut() = Flow::Remove(RemoveAsk { user: user.to_string(), display, size }));
    NOTE.with(|n| *n.borrow_mut() = None);
    Ok(format!("remove {user}: keep or delete the files"))
}

/// The choice was made: Keep files (the home folder stays) or Delete files.
pub(crate) fn finish_remove(remove_files: bool) -> Result<String, String> {
    let Some(ask) = remove_ask() else { return Err("Nothing to remove.".into()) };
    // the refusals hold at the moment of removal too
    if let Some(why) = removal_refusal(&ask.user) {
        cancel();
        set_note_for(&ask.user, why.clone(), false);
        return Err(why);
    }
    let r = crate::accounts::delete_user(&ask.user, remove_files);
    cancel();
    match r {
        Ok(()) => {
            if crate::accounts::get_autologin_user().as_deref() == Some(ask.user.as_str()) {
                let _ = crate::accounts::set_autologin_user(None);
            }
            set_note(format!("Removed {}{}.", ask.display, if remove_files { " and their files" } else { ", their files were kept" }), true);
            Ok(format!("remove user {}", ask.user))
        }
        Err(e) => {
            let m = crate::panels::datetime::explain(&e);
            set_note_for(&ask.user, m.clone(), false);
            Err(m)
        }
    }
}

/// Draw the open flow at (x, y) and return the height it took (with the gap after it), 0 when none is open.
pub(super) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let danger = theme.token("danger").unwrap_or([255, 116, 121]);
    let ok_c = theme.token("ok").unwrap_or([85, 198, 152]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let mut cy = y;
    if let Some(a) = add_form() {
        // BL3101: Add User dialog — 480×400 px, radius lg (14 px), slow-token
        // enter animation (360 ms scale 0.96→1.0 + opacity 0→1).
        let elapsed_ms = a.opened_at.elapsed().as_millis() as u64;
        let t = (elapsed_ms as f32 / ADD_DIALOG_ENTER_MS as f32).min(1.0);
        // Standard ease: cubic-bezier(0.2, 0.8, 0.2, 1.0) approximated.
        let eased = if theme.reduce_motion { 1.0 } else {
            let t2 = t * t;
            let t3 = t2 * t;
            // Approximation of cubic-bezier(0.2, 0.8, 0.2, 1.0)
            3.0 * (1.0 - t) * (1.0 - t) * t * 0.8 + 3.0 * (1.0 - t) * t2 * 1.0 + t3
        };
        let scale = if theme.reduce_motion { 1.0 } else { 0.96 + 0.04 * eased };
        let alpha = if theme.reduce_motion { 1.0 } else { eased };
        let _ = (scale, alpha); // used below when compositor supports per-element transforms

        // Dialog dimensions centred within the pane width.
        let dw = ADD_DIALOG_W.min(w);
        let dh = ADD_DIALOG_H;
        let dx = x + ((w as i32) - (dw as i32)) / 2;
        let dy = cy;

        // Dialog background with radius lg.
        let surface = theme.token("surface").unwrap_or(theme.panel);
        let border_c = theme.token("border").unwrap_or([41, 46, 54]);
        buf.fill_rounded_rect(dx, dy, dw, dh, ADD_DIALOG_RADIUS as u32, border_c);
        buf.fill_rounded_rect(dx + 1, dy + 1, dw.saturating_sub(2), dh.saturating_sub(2), (ADD_DIALOG_RADIUS - 1.0) as u32, surface);

        // Title
        draw_text(buf, font, dx + 20, dy + 16, "Add User", theme.fg);

        // Form fields inside the dialog.
        let row_h: i32 = 32;
        let label_w: i32 = 100;
        let field_x = dx + label_w + 8;
        let field_w = (dw as i32 - label_w - 28).max(80);
        let mut fy = dy + 44;

        let strength = password_strength(&a.password);
        let fields: [(AddField, &str, String); 4] = [
            (AddField::Name, "Full name", a.name.clone()),
            (AddField::Username, "Username", a.username.clone()),
            (AddField::Password, "Password", "*".repeat(a.password.chars().count())),
            (AddField::Confirm, "Confirm", "*".repeat(a.confirm.chars().count())),
        ];
        for (field, label, shown) in &fields {
            draw_text(buf, font, dx + 16, fy + (row_h - font.line_height().ceil() as i32) / 2, label, theme.fg);
            let focused = a.focus == Some(*field);
            sankasi_toolkit::controls::draw_field_body(buf, theme, field_x, fy + 2, field_w, 28, focused);
            draw_text(buf, font, field_x + 8, fy + 2 + (28 - font.line_height().ceil() as i32) / 2, shown, theme.fg);
            if focused {
                let cxp = field_x + 8 + font.measure(shown).ceil() as i32 + 1;
                buf.fill_rect(cxp, fy + 6, 1, 20, accent);
            }
            hits::add(field_x, fy + 2, field_w as u32, 28, Act::FlowField(field.index()));
            fy += row_h;
        }

        // BL3101: Account type radio (Standard / Administrator) instead of toggle.
        let radio_y = fy + 4;
        draw_text(buf, font, dx + 16, radio_y + 4, "Account type", theme.fg);
        let std_x = field_x;
        let adm_x = field_x + 120;
        // Standard radio
        let std_selected = !a.admin;
        let radio_r: u32 = 7;
        if std_selected {
            // BL4831: shared ring + dot selection geometry (accent ring, panel gap, accent dot).
            let cx = std_x + radio_r as i32;
            let cy = radio_y + 10 + radio_r as i32;
            buf.fill_circle(cx, cy, radio_r, accent);
            buf.fill_circle(cx, cy, radio_r - 2, sankasi_toolkit::controls::raised(theme));
            buf.fill_circle(cx, cy, 3, accent);
        } else {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, std_x as f32, (radio_y + 10) as f32, radio_r as f32 * 2.0, radio_r as f32 * 2.0, radio_r as f32, 1.0, border_c);
        }
        draw_text(buf, font, std_x + radio_r as i32 * 2 + 6, radio_y + 6, "Standard", theme.fg);
        hits::add(std_x, radio_y + 4, 90, 24, Act::FlowAdmin); // toggles admin off
        // Administrator radio
        let adm_selected = a.admin;
        if adm_selected {
            // BL4831: shared ring + dot selection geometry (accent ring, panel gap, accent dot).
            let cx = adm_x + radio_r as i32;
            let cy = radio_y + 10 + radio_r as i32;
            buf.fill_circle(cx, cy, radio_r, accent);
            buf.fill_circle(cx, cy, radio_r - 2, sankasi_toolkit::controls::raised(theme));
            buf.fill_circle(cx, cy, 3, accent);
        } else {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, adm_x as f32, (radio_y + 10) as f32, radio_r as f32 * 2.0, radio_r as f32 * 2.0, radio_r as f32, 1.0, border_c);
        }
        draw_text(buf, font, adm_x + radio_r as i32 * 2 + 6, radio_y + 6, "Administrator", theme.fg);
        hits::add(adm_x, radio_y + 4, 120, 24, Act::FlowAdmin); // toggles admin on
        fy = radio_y + 28;

        // BL3101: Avatar picker grid — 4×4, 48 px tiles, 8 px gap, 2 px accent ring on selected.
        let grid_tile = ADD_AVATAR_TILE as i32;
        let grid_gap = ADD_AVATAR_GAP as i32;
        let grid_w = 4 * grid_tile + 3 * grid_gap;
        let grid_x = dx + ((dw as i32) - grid_w) / 2;
        let grid_y = fy + 4;
        draw_text(buf, font, dx + 16, grid_y - 16, "Avatar", muted);
        for i in 0..DEFAULT_AVATARS {
            let col = (i % 4) as i32;
            let row = (i / 4) as i32;
            let tx = grid_x + col * (grid_tile + grid_gap);
            let ty = grid_y + row * (grid_tile + grid_gap);
            super::blit_circle_picture(buf, &avatar_icon(i, ADD_AVATAR_TILE), tx, ty, ADD_AVATAR_TILE);
            let is_chosen = a.avatar_choice == Some(i);
            if is_chosen {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, tx as f32, ty as f32, grid_tile as f32, grid_tile as f32, grid_tile as f32 / 2.0, ADD_AVATAR_RING_PX, accent);
            } else {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, tx as f32, ty as f32, grid_tile as f32, grid_tile as f32, grid_tile as f32 / 2.0, 1.0, border_c);
            }
            hits::add(tx, ty, ADD_AVATAR_TILE, ADD_AVATAR_TILE, Act::AvatarPick(i));
        }
        fy = grid_y + AVATAR_ROWS as i32 * (grid_tile + grid_gap);

        // Hints and error below the grid.
        let mut lines: Vec<(String, [u8; 3])> = Vec::new();
        let hint = strength_hint(strength);
        if !hint.is_empty() {
            lines.push((hint.to_string(), if strength == Strength::Strong { ok_c } else { muted }));
        }
        if !a.confirm.is_empty() {
            let (t, c) = if a.confirm == a.password { ("Passwords match", ok_c) } else { ("Passwords do not match", danger) };
            lines.push((t.to_string(), c));
        }
        if let Some(e) = &a.error {
            lines.push((e.clone(), danger));
        }
        for (text, colour) in &lines {
            draw_text(buf, font, dx + 16, fy, text, *colour);
            #[cfg(test)]
            FLOW_LOG.with(|l| l.borrow_mut().push(format!("hint:{text}")));
            fy += 18;
        }

        // Buttons at the bottom of the dialog.
        let btn_y = dy + dh as i32 - 44;
        let create_w = font.measure("Create account").ceil() as u32 + 32;
        draw_button(buf, font, dx + dw as i32 - create_w as i32 - 12, btn_y, create_w, "Create account", theme);
        hits::add(dx + dw as i32 - create_w as i32 - 12, btn_y, create_w, 36, Act::FlowSubmit);
        let cancel_w = font.measure("Cancel").ceil() as u32 + 32;
        let cancel_x = dx + dw as i32 - create_w as i32 - cancel_w as i32 - 20;
        sankasi_toolkit::controls::draw_button_body(buf, theme, cancel_x, btn_y, cancel_w as i32, 36);
        draw_text(buf, font, cancel_x + 16, btn_y + 10, "Cancel", theme.fg);
        hits::add(cancel_x, btn_y, cancel_w, 36, Act::FlowCancel);

        return dh as i32 + 24;
    }
    if let Some(r) = remove_ask() {
        draw_section_header(buf, font, x, cy, "REMOVE ACCOUNT", theme);
        cy += section_h();
        draw_card(buf, theme, x, cy, w, 2 * 36);
        let q = format!("Remove {}?", r.display);
        draw_text(buf, font, x + 12, cy + 9, &q, theme.fg);
        let size = r.size.map(crate::accounts::human_size);
        let detail = match &size {
            Some(s) => format!("Their home folder holds {s}. Keep it, or delete it with the account."),
            None => "Keep their files, or delete them with the account.".to_string(),
        };
        draw_text(buf, font, x + 12, cy + 36 + 9, &detail, muted);
        #[cfg(test)]
        FLOW_LOG.with(|l| l.borrow_mut().push(format!("remove:{detail}")));
        cy += 2 * 36 + 12;
        let mut bx = x;
        let keep_w = font.measure("Keep files").ceil() as u32 + 32;
        draw_button(buf, font, bx, cy, keep_w, "Keep files", theme);
        hits::add(bx, cy, keep_w, 36, Act::FlowKeep);
        bx += keep_w as i32 + 8;
        let del = match &size {
            Some(s) => format!("Delete files ({s})"),
            None => "Delete files".to_string(),
        };
        let del_w = font.measure(&del).ceil() as i32 + 32;
        sankasi_toolkit::controls::draw_button_body(buf, theme, bx, cy, del_w, 36);
        draw_text(buf, font, bx + 16, cy + 10, &del, danger);
        hits::add(bx, cy, del_w as u32, 36, Act::FlowDelete);
        bx += del_w + 8;
        let cancel_w = font.measure("Cancel").ceil() as i32 + 32;
        sankasi_toolkit::controls::draw_button_body(buf, theme, bx, cy, cancel_w, 36);
        draw_text(buf, font, bx + 16, cy + 10, "Cancel", theme.fg);
        hits::add(bx, cy, cancel_w as u32, 36, Act::FlowCancel);
        return cy + 36 + 24 - y;
    }
    if let Some(user) = avatar_open() {
        draw_section_header(buf, font, x, cy, "PROFILE PICTURE", theme);
        cy += section_h();
        // docs/design/avatars.md 6: the current picture, 96 px, a 1 px border ring; under it the 4 x 3 grid of the twelve Suggestions, 48 px
        // each with 8 px between (216 px wide, centred); the chosen default has a 2 px accent ring; then the choose button
        let (preview, tile, gap) = (96i32, 48i32, 8i32);
        let grid_w = 4 * tile + 3 * gap;
        let grid_h = AVATAR_ROWS as i32 * tile + (AVATAR_ROWS as i32 - 1) * gap;
        let card_h = 12 + preview + 12 + grid_h + 12;
        draw_card(buf, theme, x, cy, w, card_h as u32);
        let centre = x + w as i32 / 2;
        let border = theme.token("border").unwrap_or([41, 46, 54]);
        let accent = theme.accent;
        let (px0, py0) = (centre - preview / 2, cy + 12);
        let current_path = crate::accounts::list_users().into_iter().find(|u| u.username == user).and_then(|u| u.avatar_path);
        match current_path.as_deref().and_then(|p| super::avatar_picture(p, preview as u32)) {
            Some(pic) => super::blit_circle_picture(buf, &pic, px0, py0, preview as u32),
            None => buf.fill_circle(px0 + preview / 2, py0 + preview / 2, (preview / 2) as u32, theme.line),
        }
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, px0 as f32, py0 as f32, preview as f32, preview as f32, preview as f32 / 2.0, 1.0, border);
        let chosen = selected_default(&user);
        let gx = centre - grid_w / 2;
        let gy = cy + 12 + preview + 12;
        for i in 0..DEFAULT_AVATARS {
            let (col, row) = ((i % 4) as i32, (i / 4) as i32);
            let (tx, ty) = (gx + col * (tile + gap), gy + row * (tile + gap));
            super::blit_circle_picture(buf, &avatar_icon(i, tile as u32), tx, ty, tile as u32);
            if chosen == Some(i) {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, tx as f32, ty as f32, tile as f32, tile as f32, tile as f32 / 2.0, 2.0, accent);
            } else {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, tx as f32, ty as f32, tile as f32, tile as f32, tile as f32 / 2.0, 1.0, border);
            }
            hits::add(tx, ty, tile as u32, tile as u32, Act::AvatarPick(i));
            if avatar_focus() == Some(i) {
                // keyboard focus: the 2 px focus ring around the avatar
                sankasi_toolkit::focus::draw_focus_ring_themed(buf, tx as f32 - 3.0, ty as f32 - 3.0, tile as f32 + 6.0, tile as f32 + 6.0, (tile / 2 + 3) as f32, theme);
            }
        }
        cy += card_h + 12;
        let mut bx = x;
        for (label, act) in [("Take a photo\u{2026}", Act::AvatarTake), ("Choose a photo\u{2026}", Act::AvatarChoose), ("Remove", Act::AvatarRemove), ("Cancel", Act::FlowCancel)] {
            let bw = font.measure(label).ceil() as i32 + 32;
            sankasi_toolkit::controls::draw_button_body(buf, theme, bx, cy, bw, 36);
            draw_text(buf, font, bx + 16, cy + 10, label, theme.fg);
            hits::add(bx, cy, bw as u32, 36, act.clone());
            if act == Act::AvatarChoose && avatar_focus() == Some(DEFAULT_AVATARS) {
                sankasi_toolkit::focus::draw_focus_ring_themed(buf, bx as f32 - 2.0, cy as f32 - 2.0, bw as f32 + 4.0, 40.0, 12.0, theme);
            }
            bx += bw + 8;
        }
        let _ = user;
        return cy + 36 + 24 - y;
    }
    // no dialog: how the last change went, if there is a note
    if let Some((text, ok)) = note() {
        // BL1970: a note about an account that is still listed is drawn in that account's row
        let about_listed = NOTE.with(|n| n.borrow().as_ref().and_then(|(_, _, u)| u.clone())).is_some_and(|u| crate::accounts::list_users().iter().any(|a| a.username == u));
        if !about_listed {
            draw_text(buf, font, x + 12, cy, &text, if ok { ok_c } else { danger });
            return 28;
        }
    }
    0
}
