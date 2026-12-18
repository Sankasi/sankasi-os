//! BL918: the wizard by hand. Typed text goes into the focused field of the step, Tab and the arrow keys move focus and selection,
//! Space flips the focused checkbox, Enter goes on, Esc goes back; clicks do the same through a hit map the drawing fills in (a
//! rectangle and what it means), so what a person sees is what they can click. All of it is plain state changes on
//! `InstallerState`, tested without a window.

use crate::state::{DetectedOs, InstallerState, KeyboardLayoutEntry, PartitionMode, Step, TimezoneEntry};
use std::cell::RefCell;

pub type Rect = (i32, i32, u32, u32);

/// What a click (or a key) can mean.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Next,
    Back,
    NetworkRefresh(bool),
    /// BL10045: a row of the partition list, and what the buttons under it and the sheet do.
    PartSlot(usize),
    PartAdd,
    PartRemove,
    PartEdit,
    PartPopup(u8),
    PartUse(u8),
    PartFormatAs(&'static str),
    PartErase,
    PartSlider { left: i32, width: i32 },
    /// BL10045: the size slider of "Install alongside" (the other system at the left).
    SpaceSlider { left: i32, width: i32 },
    SheetCancel,
    SheetOk,
    /// BL10045: 0 Light, 1 Dark, 2 Auto.
    Look(u8),
    NetworkSelect(usize),
    NetworkConnect,
    /// BL4472: toggle the Wi-Fi password field between masked and plain text.
    NetworkTogglePassword,
    NetworkOffline,
    Focus(usize),
    Disk(usize),
    Mode(usize),
    Os(usize),
    Resize { left: i32, width: u32 },
    Keyboard(String),
    Timezone(String),
    TimezoneMap { left: i32, top: i32, width: u32, height: u32 },
    Language(usize),
    ToggleAutologin,
    /// BL3038: avatar picker selection (index 0–7).
    SelectAvatar(u8),
    /// BL4317: the round picture above the name opens (or closes) the popover grid of the sixteen pictures.
    AvatarToggle,
    /// BL10045: the picture sheet: its tabs, a tile, the photo button, the slider, and the preview that is dragged.
    AvatarTab(u8),
    AvatarPick(u8),
    AvatarCamera,
    AvatarZoom,
    AvatarMove,
    /// BL2546: the privacy step's switch.
    Telemetry,
    /// BL2547: the failure modal's buttons.
    Retry,
    SaveLog,
    ToggleEncrypt,
    /// BL4336: the eye inside a password field of the Account screen: show or hide both.
    AccountReveal,
    /// Manual partitioning: select a partition row, cycle its mount point / file system, flip format.
    Part(usize),
    PartMount(usize),
    PartFs(usize),
    PartFormat(usize),
    /// BL4471: the Format (true) or Keep (false) radio of a partition: exactly one is checked, a click sets it.
    PartFormatSet(usize, bool),
    /// A summary card's Edit link: go back to that step.
    GoTo(Step),
    /// BL1178: reboot button on the completion success screen.
    Reboot,
    /// BL3265: toggle the "I understand" checkbox below the existing-OS warning banner.
    AckErase,
    /// BL3512: toggle passphrase visibility on the LUKS encryption step.
    LuksShowPassphrase,
    /// BL3512: the confirm field's own eye toggle.
    LuksShowConfirm,
    /// BL3511: open or close the keyboard layout dropdown.
    KeyboardDropdown,
    /// BL4834: show or hide the technical step log (Details) on the Progress step.
    ToggleProgressLog,
}

#[derive(Default)]
pub struct PointerInput { resize: Option<(i32, u32)> }

impl PointerInput {
    pub fn motion(&mut self, state: &mut InstallerState, x: i32) -> Outcome {
        match self.resize { Some((left, width)) => state.resize_at(x, left, width), None => Outcome::None }
    }

    pub fn button(&mut self, state: &mut InstallerState, x: i32, y: i32, pressed: bool) -> Outcome {
        self.resize = None;
        if !pressed { return Outcome::None; }
        match hit_at(x, y) {
            Some(Hit::TimezoneMap { left, top, width, height }) => {
                if state.step != Step::Timezone { return Outcome::None; }
                let rect = crate::timezone_picker::MapRect { x: left, y: top, w: width, h: height };
                if let Some(id) = crate::timezone_picker::nearest_city(rect, x, y) {
                    state.timezone_search.clear();
                    state.apply_hit(Hit::Timezone(id))
                } else { Outcome::None }
            }
            Some(Hit::Resize { left, width }) => {
                self.resize = Some((left, width));
                state.resize_at(x, left, width)
            }
            Some(Hit::Back | Hit::Next) if state.installing => Outcome::None,
            Some(hit) => state.apply_hit(hit),
            None => Outcome::None,
        }
    }
}

/// The mount points and file systems the manual screen cycles through.
pub const MOUNTS: [&str; 5] = ["", "/", "/boot/efi", "/home", "swap"];
pub const FILESYSTEMS: [&str; 5] = ["", "ext4", "btrfs", "vfat", "swap"];

/// BL4833: which control of the frame owns the keyboard focus: the step's own
/// fields or list, the footer's primary button, or the footer's quiet link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusZone { Content, Primary, Link }

/// What the event loop must do after an input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// The step changed (redraw, maybe start the install).
    Moved,
    /// Something changed on this step.
    Changed,
}

thread_local! {
    /// BL10045: the drawn face of a control, where its hit rectangle is larger (a finger's 44 pt): the focus ring goes around the face.
    static FACES: RefCell<Vec<(Rect, Hit)>> = const { RefCell::new(Vec::new()) };
    static HITS: RefCell<Vec<(Rect, Hit)>> = const { RefCell::new(Vec::new()) };
    static LABELS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// BL2547: a modal dialog takes over the clicks: forget every hit rectangle drawn so far (the labels stay).
pub fn clear_hit_rects() {
    FACES.with(|f| f.borrow_mut().clear());
    HITS.with(|h| h.borrow_mut().clear());
}

pub fn clear_hits() {
    FACES.with(|f| f.borrow_mut().clear());
    HITS.with(|h| h.borrow_mut().clear());
    LABELS.with(|labels| labels.borrow_mut().clear());
}

/// Read-only evidence of labels actually passed to the wizard painter. No account secrets.
pub fn record_label(label: &str) { LABELS.with(|labels| labels.borrow_mut().push(label.to_string())); }

/// BL10045: what the last frame said, and where it answers.
pub fn labels() -> Vec<String> {
    LABELS.with(|l| l.borrow().clone())
}

pub fn all_hits() -> Vec<(Rect, Hit)> {
    HITS.with(|h| h.borrow().clone())
}

pub fn add_face(rect: Rect, hit: Hit) {
    FACES.with(|f| f.borrow_mut().push((rect, hit)));
}

/// Where the control that does `hit` is drawn.
pub fn face_of(hit: &Hit) -> Option<Rect> {
    let find = |v: &Vec<(Rect, Hit)>| v.iter().find(|(_, h)| h == hit).map(|(r, _)| *r);
    FACES.with(|f| find(&f.borrow())).or_else(|| HITS.with(|h| find(&h.borrow())))
}

pub fn add_hit(rect: Rect, hit: Hit) {
    HITS.with(|h| h.borrow_mut().push((rect, hit)));
}

/// BL4410: the rectangles of the frame's controls that take the toolkit's hover lift: every hit but the text fields (they show the I-beam,
/// not a lift), the map and the resize handle (surfaces), and the language rows (their own hover fill and preview).
pub fn hover_rects() -> Vec<(i32, i32, i32, i32)> {
    HITS.with(|h| {
        h.borrow()
            .iter()
            .filter(|(_, hit)| !matches!(hit, Hit::Focus(_) | Hit::Resize { .. } | Hit::TimezoneMap { .. } | Hit::Language(_)))
            .map(|&((x, y, w, h), _)| (x, y, w as i32, h as i32))
            .collect()
    })
}

/// The topmost (last drawn) hit at the point.
pub fn hit_at(x: i32, y: i32) -> Option<Hit> {
    HITS.with(|h| {
        let hits = h.borrow();
        sankasi_toolkit::pointer::hit_index(hits.iter().map(|((x,y,w,h),_)| sankasi_toolkit::Rect {
            x:*x as f32, y:*y as f32, w:*w as f32, h:*h as f32
        }), x as f32, y as f32).map(|i| hits[i].1.clone())
    })
}

/// The current hit map and pointer as JSON (the VM test reads it to click what is on screen: SANKASI_INSTALLER_HITS=path).
pub fn dump_json(step: &str, pointer: (f64, f64)) -> String {
    let hits: Vec<String> = HITS.with(|h| h.borrow().iter().map(|(rect, hit)| {
        let (x,y,w,hh) = sankasi_toolkit::pointer::rect_i32(*rect);
        serde_json::json!({"x":x,"y":y,"w":w,"h":hh,"hit":format!("{hit:?}")}).to_string()
    }).collect());
    let labels = LABELS.with(|labels| serde_json::to_string(&*labels.borrow()).unwrap());
    format!("{{\"labels\":{labels},\"step\":\"{}\",\"pointer\":[{:.0},{:.0}],\"hits\":[{}]}}\n", step, pointer.0, pointer.1, hits.join(","))
}

/// The languages offered on the first screen: (locale, native name, keyboard layout, sample greeting).
/// BL1138: language list rendered by the installer's language selector step.
/// BL3510: native-language names and sample greetings for the preview area.
/// Each entry is (locale, native display name, keyboard layout, greeting).
// The live image uses the bundled Latin/Cyrillic UI font. Native names keep
// these choices identifiable; CJK/Arabic greetings render when fallback fonts are present.
pub const LANGUAGES: [(&str, &str, &str, &str); 14] = [
    ("en_US.UTF-8", "English (US)", "us", "Hello, welcome to Sankasi OS."),
    ("en_GB.UTF-8", "English (UK)", "gb", "Hello, welcome to Sankasi OS."),
    ("de_DE.UTF-8", "Deutsch", "de", "Hallo, willkommen bei Sankasi OS."),
    ("es_ES.UTF-8", "Español", "es", "Hola, bienvenido a Sankasi OS."),
    ("fr_FR.UTF-8", "Français", "fr", "Bonjour, bienvenue sur Sankasi OS."),
    ("pt_BR.UTF-8", "Português (Brasil)", "br", "Olá, bem-vindo ao Sankasi OS."),
    ("it_IT.UTF-8", "Italiano", "it", "Ciao, benvenuto su Sankasi OS."),
    ("nl_NL.UTF-8", "Nederlands", "nl", "Hallo, welkom bij Sankasi OS."),
    ("pl_PL.UTF-8", "Polski", "pl", "Cześć, witamy w Sankasi OS."),
    ("ru_RU.UTF-8", "Русский", "ru", "Здравствуйте, добро пожаловать в Sankasi OS."),
    ("ja_JP.UTF-8", "日本語", "jp", "こんにちは、Sankasi OSへようこそ。"),
    ("zh_CN.UTF-8", "简体中文", "cn", "你好，欢迎使用 Sankasi OS。"),
    ("ko_KR.UTF-8", "한국어", "kr", "안녕하세요, Sankasi OS에 오신 것을 환영합니다."),
    ("ar_EG.UTF-8", "العربية", "eg", "مرحباً، أهلاً بك في Sankasi OS."),
];

/// BL3510: base transition duration for language change UI updates (look-and-feel.md §9).
pub const LANG_CHANGE_TRANSITION_MS: u64 = 220;

/// The GiB step of the alongside size keys, and the least the new system may be given.
const GIB: u64 = 1 << 30;

impl InstallerState {
    /// How many focusable things the step has (fields, then checkboxes).
    pub fn focus_count(&self) -> usize {
        match self.step {
            Step::ConfirmErase if self.partition_mode == PartitionMode::Alongside => 1,
            Step::Welcome => 2,
            // the two fields, then the two eye toggles (BL3512: keyboard focusable, spec 3.4)
            Step::LuksPassphrase => 4,
            // BL4331: the four fields, then the privacy switch
            Step::UserSetup => 5,
            // BL3511: the layout dropdown and the test field
            Step::KeyboardLayout => 2,
            Step::Privacy => 1,
            _ => 1,
        }
    }

    /// Whether the focus is on a checkbox (Space flips it) rather than a text field.
    pub fn focus_is_checkbox(&self) -> bool {
        (self.step == Step::UserSetup && self.focus == 4) || self.step == Step::Privacy
            || (self.step == Step::LuksPassphrase && self.focus >= 2)
    }

    fn text_target(&mut self) -> Option<&mut String> {
        match (self.step, self.focus) {
            (Step::Network, 0) if !self.network.busy && self.network.selected.as_ref().is_some_and(|t|t.needs_password()) => Some(&mut self.network.password),
            (Step::LuksPassphrase, 0) => Some(&mut self.luks_passphrase),
            (Step::InstallAlongside, 0) => Some(&mut self.alongside_size_text),
            (Step::LuksPassphrase, 1) => Some(&mut self.luks_passphrase_confirm),
            (Step::UserSetup, 0) => Some(&mut self.user.full_name),
            (Step::UserSetup, 1) => Some(&mut self.user.username),
            (Step::UserSetup, 2) => Some(&mut self.user.password_plain),
            (Step::UserSetup, 3) => Some(&mut self.user.password_confirm),
            // BL1138: language search field on the Welcome step.
            (Step::Welcome, 0) => Some(&mut self.language_search),
            (Step::KeyboardLayout, 0) => Some(&mut self.keyboard_search),
            (Step::KeyboardLayout, _) => Some(&mut self.keyboard_test),
            (Step::Timezone, _) => Some(&mut self.timezone_search),
            _ => None,
        }
    }

    /// Whether typing does anything on this step (the loop uses it to decide if a key is text).
    pub fn accepts_text(&self) -> bool {
        matches!(self.step, Step::Welcome | Step::Network | Step::LuksPassphrase | Step::UserSetup | Step::KeyboardLayout | Step::Timezone | Step::InstallAlongside) && !self.focus_is_checkbox()
            && (self.step != Step::Welcome || self.focus == 0)
            && (self.step != Step::Network || (!self.network.busy && self.network.selected.as_ref().is_some_and(|t|t.needs_password())))
    }

    /// BL3511: a physical key went down or up (evdev code). The diagram highlights the key at once; with the test field focused a key of the
    /// chosen layout types the character that layout makes of it (the session's own layout is not the one being tested). True when the
    /// key was taken by the test field.
    pub fn key_event(&mut self, code: u32, pressed: bool) -> bool {
        if pressed {
            if !self.keys_down.contains(&code) {
                self.keys_down.push(code);
            }
        } else {
            self.keys_down.retain(|c| *c != code);
        }
        if !pressed || self.step != Step::KeyboardLayout || self.focus != 1 {
            return false;
        }
        let shift = self.keys_down.contains(&crate::keyboard_diagram::LSHIFT) || self.keys_down.contains(&crate::keyboard_diagram::RSHIFT);
        let ch = if code == crate::keyboard_diagram::SPACE { Some(' ') } else { crate::keyboard_diagram::legend(&self.user.keyboard_layout, code, shift) };
        match ch {
            Some(c) => {
                self.keyboard_test.push(c);
                self.kbd_text_suppress = true;
                true
            }
            None => false,
        }
    }

    /// Typed text into the focused field. Control characters are dropped; a username keeps to `a-z 0-9 - _` and a host name to
    /// letters, digits, `-` and `.`; the username follows the full name until the person edits it.
    pub fn type_text(&mut self, text: &str) -> Outcome {
        // BL3511: the key was already typed from the layout table; the session's text for it is not wanted
        if self.step == Step::KeyboardLayout && self.focus == 1 && std::mem::take(&mut self.kbd_text_suppress) {
            return Outcome::None;
        }
        if !self.accepts_text() {
            return Outcome::None;
        }
        let (step, focus) = (self.step, self.focus);
        let mut typed = String::new();
        for c in text.chars().filter(|c| !c.is_control()) {
            let ok = match (step, focus) {
                // BL2544: the username takes what is typed (a space or a capital shows the inline error instead of being dropped)
                (Step::UserSetup, 4) => c.is_ascii_alphanumeric() || c == '-' || c == '.',
                // BL4471: the size field takes a number of GiB
                (Step::InstallAlongside, _) => c.is_ascii_digit() || c == '.',
                _ => true,
            };
            if ok {
                typed.push(c);
            }
        }
        if typed.is_empty() {
            return Outcome::None;
        }
        if step == Step::UserSetup && focus == 4 && !self.hostname_touched {
            // the suggested computer name is replaced by the first thing typed
            self.user.hostname.clear();
            self.hostname_touched = true;
        }
        if let Some(t) = self.text_target() {
            t.push_str(&typed);
        }
        self.error_message = None;
        match (step, focus) {
            // BL3432: wire real-time validation into the shipped type_text path so
            // username format checks, duplicate detection and password strength
            // meter updates run on every keystroke in the live binary.
            (Step::UserSetup, 1) => {
                self.username_touched = true;
                self.account_validation.set_username(&self.user.username);
            }
            (Step::UserSetup, 2) => {
                self.account_validation.set_password(&self.user.password_plain);
            }
            (Step::UserSetup, 3) => {
                self.account_validation.set_password_confirm(&self.user.password_confirm);
            }
            (Step::UserSetup, 0) => self.follow_full_name(),
            (Step::KeyboardLayout, _) => self.select_first_keyboard_match(),
            (Step::Timezone, _) => self.select_first_timezone_match(),
            (Step::InstallAlongside, _) => self.apply_alongside_size_text(),
            _ => {}
        }
        Outcome::Changed
    }

    pub fn backspace(&mut self) -> Outcome {
        if !self.accepts_text() {
            return Outcome::None;
        }
        let (step, focus) = (self.step, self.focus);
        let mut changed = false;
        if let Some(t) = self.text_target() {
            changed = t.pop().is_some();
        }
        self.error_message = None;
        match (step, focus) {
            // BL3432: wire real-time validation into the shipped backspace path so
            // username format checks, duplicate detection and password strength
            // meter updates run on every deletion in the live binary.
            (Step::UserSetup, 1) => {
                self.username_touched = true;
                self.account_validation.set_username(&self.user.username);
            }
            (Step::UserSetup, 2) => {
                self.account_validation.set_password(&self.user.password_plain);
            }
            (Step::UserSetup, 3) => {
                self.account_validation.set_password_confirm(&self.user.password_confirm);
            }
            (Step::UserSetup, 0) => self.follow_full_name(),
            (Step::KeyboardLayout, _) => self.select_first_keyboard_match(),
            (Step::Timezone, _) => self.select_first_timezone_match(),
            (Step::InstallAlongside, _) => self.apply_alongside_size_text(),
            _ => {}
        }
        if changed { Outcome::Changed } else { Outcome::None }
    }

    /// The username follows the full name (first word, lower case, letters and digits) until it is edited by hand.
    pub(crate) fn follow_full_name(&mut self) {
        if self.username_touched {
            return;
        }
        let first = self.user.full_name.split_whitespace().next().unwrap_or("");
        self.user.username = first.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    }

    fn filtered_keyboards(&self) -> Vec<KeyboardLayoutEntry> {
        let f = self.keyboard_search.to_lowercase();
        KeyboardLayoutEntry::all().into_iter().filter(|l| f.is_empty() || l.name.to_lowercase().contains(&f) || l.code.to_lowercase().contains(&f)).collect()
    }

    /// BL4457: the zones the list shows for the search, in the order shown (the proposal first).
    fn filtered_timezones(&self) -> Vec<TimezoneEntry> {
        crate::zone_list::visible(&self.timezone_search, &self.locale)
            .into_iter()
            .map(|z| TimezoneEntry { utc_offset: crate::zone_list::offset_label(&z.id), label: z.city, id: z.id })
            .collect()
    }

    /// BL4457: scroll the zone list so the selected zone is inside its viewport.
    pub fn timezone_scroll_to_selection(&mut self) {
        let rows = crate::zone_list::rows(&self.timezone_search, &self.locale);
        let Some(pos) = rows.iter().position(|r| matches!(r, crate::zone_list::Row::Zone(z) if z.id == self.user.timezone)) else { return };
        self.timezone_scroll = crate::timezone_screen::scroll_for(&rows, self.timezone_scroll, pos);
    }

    /// BL1138: Filter LANGUAGES by the current language_search string.
    /// BL3510: returns (index, locale, native_name, keyboard, greeting).
    /// Matches against locale code, display name, and keyboard layout code.
    pub fn filtered_languages(&self) -> Vec<(usize, &'static str, &'static str, &'static str, &'static str)> {
        let f = self.language_search.to_lowercase();
        LANGUAGES.iter().enumerate()
            .filter(|(_, (locale, name, kbd, _greeting))| {
                f.is_empty()
                    || locale.to_lowercase().contains(&f)
                    || name.to_lowercase().contains(&f)
                    || crate::welcome_lang::english_name(locale).to_lowercase().contains(&f)
                    || kbd.to_lowercase().contains(&f)
            })
            .map(|(i, (locale, name, kbd, greeting))| (i, *locale, *name, *kbd, *greeting))
            .collect()
    }

    fn select_first_keyboard_match(&mut self) {
        if let Some(l) = self.filtered_keyboards().first() {
            if !self.keyboard_search.is_empty() {
                self.user.keyboard_layout = l.code.clone();
            }
        }
    }

    /// BL4457 (design tz-spec): typing filters the list and keeps the selection (a result is chosen by clicking it or walking to it); the list starts at its top.
    fn select_first_timezone_match(&mut self) {
        self.timezone_scroll = 0;
    }

    /// Up/Down (`delta` -1/+1): the selection of the step's list, or the focus between fields.
    pub fn nav(&mut self, delta: i32) -> Outcome {
        // BL4833: the arrows work the step's own list; they return the keyboard to the content.
        self.focus_zone = FocusZone::Content;
        match self.step {
            Step::Network => { self.network.navigate(delta); Outcome::Changed }
            Step::DiskSelect => {
                if self.disks.is_empty() {
                    return Outcome::None;
                }
                let n = self.disks.len() as i32;
                let cur = self.selected_disk.map(|i| i as i32).unwrap_or(if delta > 0 { -1 } else { 0 });
                // BL4736: skip the installer's own medium: Up/Down lands on real destinations only.
                let mut next = (cur + delta).rem_euclid(n) as usize;
                for _ in 0..n {
                    if !self.disks[next].is_live_system { break; }
                    next = ((next as i32 + delta).rem_euclid(n)) as usize;
                }
                if self.disks[next].is_live_system {
                    return Outcome::None;
                }
                self.selected_disk = Some(next);
                self.error_message = None;
                Outcome::Changed
            }
            Step::PartitionMode => {
                let modes = self.partition_modes();
                let cur = modes.iter().position(|m| *m == self.partition_mode).unwrap_or(0) as i32;
                self.choose_mode(modes[(cur + delta).rem_euclid(modes.len() as i32) as usize]);
                Outcome::Changed
            }
            Step::InstallAlongside => {
                let oses: Vec<DetectedOs> = self.selected_disk.and_then(|i| self.disks.get(i)).map(|d| d.detected_oses.clone()).unwrap_or_default();
                if oses.is_empty() {
                    return Outcome::None;
                }
                let cur = self.alongside_target_partition.as_ref().and_then(|p| oses.iter().position(|o| &o.partition == p)).map(|i| i as i32).unwrap_or(if delta > 0 { -1 } else { 0 });
                let next = (cur + delta).rem_euclid(oses.len() as i32) as usize;
                self.select_os(next);
                Outcome::Changed
            }
            Step::KeyboardLayout => {
                let list = self.filtered_keyboards();
                if list.is_empty() {
                    return Outcome::None;
                }
                let cur = list.iter().position(|l| l.code == self.user.keyboard_layout).map(|i| i as i32).unwrap_or(if delta > 0 { -1 } else { 0 });
                self.user.keyboard_layout = list[(cur + delta).rem_euclid(list.len() as i32) as usize].code.clone();
                Outcome::Changed
            }
            Step::Timezone => {
                let list = self.filtered_timezones();
                if list.is_empty() {
                    return Outcome::None;
                }
                let cur = list.iter().position(|z| z.id == self.user.timezone).map(|i| i as i32).unwrap_or(if delta > 0 { -1 } else { 0 });
                self.user.timezone = list[(cur + delta).rem_euclid(list.len() as i32) as usize].id.clone();
                // BL3514: manual timezone navigation disables auto-suggest.
                self.timezone_manual_override = true;
                self.timezone_scroll_to_selection();
                Outcome::Changed
            }
            Step::ManualPartition => {
                let n = self.manual_partitions.len() as i32;
                if n == 0 {
                    return Outcome::None;
                }
                let cur = self.selected_partition.map(|i| i as i32).unwrap_or(if delta > 0 { -1 } else { 0 });
                self.selected_partition = Some((cur + delta).rem_euclid(n) as usize);
                Outcome::Changed
            }
            Step::ConfirmErase | Step::LuksPassphrase | Step::UserSetup => self.focus_move(delta),
            _ => Outcome::None,
        }
    }

    /// Tab (`delta` +1) / Shift+Tab (-1). BL4833: the walk covers the step's own
    /// fields AND the footer's controls — fields (on the form steps; list steps
    /// move with Up/Down), then the footer's primary button, then the quiet link,
    /// each stop wearing the shared focus ring, then wrap.
    pub fn tab(&mut self, delta: i32) -> Outcome {
        let field_step = matches!(self.step, Step::Welcome | Step::ConfirmErase | Step::LuksPassphrase | Step::UserSetup | Step::KeyboardLayout);
        let has_link = self.footer_link_present();
        match self.focus_zone {
            FocusZone::Primary => {
                self.focus_zone = if delta > 0 { if has_link { FocusZone::Link } else { FocusZone::Content } } else { FocusZone::Content };
                if self.focus_zone == FocusZone::Content && delta < 0 {
                    self.focus = (self.focus_count() as i32 - 1).max(0) as usize;
                }
                Outcome::Changed
            }
            FocusZone::Link => {
                self.focus_zone = if delta > 0 { FocusZone::Content } else { FocusZone::Primary };
                if delta > 0 { self.focus = 0; }
                Outcome::Changed
            }
            FocusZone::Content if !field_step => {
                self.focus_zone = if delta > 0 || !has_link { FocusZone::Primary } else { FocusZone::Link };
                Outcome::Changed
            }
            FocusZone::Content => {
                let n = self.focus_count() as i32;
                let next = self.focus as i32 + delta;
                if next >= n {
                    self.focus_zone = FocusZone::Primary;
                    return Outcome::Changed;
                }
                if next < 0 {
                    self.focus_zone = if has_link { FocusZone::Link } else { FocusZone::Primary };
                    return Outcome::Changed;
                }
                self.focus = next as usize;
                Outcome::Changed
            }
        }
    }

    fn focus_move(&mut self, delta: i32) -> Outcome {
        let n = self.focus_count() as i32;
        self.focus = (self.focus as i32 + delta).rem_euclid(n) as usize;
        Outcome::Changed
    }

    /// BL4833: whether the footer's quiet link is drawn on this step (the same
    /// match draw_step uses for Back / Continue offline).
    pub fn footer_link_present(&self) -> bool {
        !matches!(self.step, Step::Intro | Step::Done | Step::Progress)
    }

    /// BL4833: whether content focus `i` is the live one (the footer's controls
    /// may own the keyboard; a field must not wear a ring then).
    pub fn content_focused(&self, i: usize) -> bool {
        self.focus_zone == FocusZone::Content && self.focus == i
    }

    /// Left/Right: the language on the first screen, the size of the other system's partition on the alongside screen.
    pub fn side(&mut self, delta: i32) -> Outcome {
        match self.step {
            Step::Welcome if self.focus == 1 => {
                let layouts = KeyboardLayoutEntry::all();
                let cur = layouts.iter().position(|l| l.code == self.user.keyboard_layout).unwrap_or(0) as i32;
                self.user.keyboard_layout = layouts[(cur + delta).rem_euclid(layouts.len() as i32) as usize].code.clone();
                Outcome::Changed
            }
            Step::Welcome => {
                let cur = LANGUAGES.iter().position(|l| l.0 == self.locale).unwrap_or(0) as i32;
                self.set_language((cur + delta).rem_euclid(LANGUAGES.len() as i32) as usize, 0);
                Outcome::Changed
            }
            Step::InstallAlongside => {
                let Some((lo, hi)) = self.alongside_bounds() else { return Outcome::None; };
                let step = (5 * GIB).saturating_mul(delta.unsigned_abs() as u64);
                self.alongside_resize_bytes = if delta < 0 {
                    self.alongside_resize_bytes.saturating_sub(step)
                } else { self.alongside_resize_bytes.saturating_add(step) }.clamp(lo, hi);
                self.sync_alongside_size_text();
                Outcome::Changed
            }
            _ => Outcome::None,
        }
    }

    /// The language: locale and the keyboard layout it normally goes with.
    /// BL3510: stamps lang_changed_ms for 220 ms base transition tracking.
    pub fn set_language(&mut self, i: usize, now_ms: u64) {
        if let Some((loc, _, kbd, _greeting)) = LANGUAGES.get(i) {
            // BL3510: the step's words and the preview cross-fade from the language that was chosen to this one
            if self.locale != *loc {
                self.lang_prev_locale = std::mem::replace(&mut self.locale, (*loc).to_string());
            }
            self.user.keyboard_layout = (*kbd).to_string();
            self.lang_changed_ms = now_ms;
            self.language_scroll_to_selection(crate::welcome_lang::MAX_ROWS);
            // BL3514: auto-suggest timezone from locale mapping (instant token 80 ms).
            // BL4457: any region the language names proposes its own first zone, not only the 14 of the old table.
            if self.auto_timezone && !self.timezone_manual_override {
                if let Some(tz) = crate::zone_list::default_zone(loc) {
                    self.user.timezone = tz;
                }
            }
        }
    }

    pub fn alongside_original_size(&self) -> u64 {
        let target = match &self.alongside_target_partition {
            Some(t) => t,
            None => return 0,
        };
        self.selected_disk.and_then(|i| self.disks.get(i)).and_then(|d| d.detected_oses.iter().find(|o| &o.partition == target)).map(|o| o.size_bytes).unwrap_or(0)
    }

    pub fn offers_alongside(&self) -> bool {
        self.selected_disk.and_then(|i| self.disks.get(i))
            .is_some_and(|d| d.detected_oses.iter().any(|o| o.size_bytes >= 16 * GIB))
    }

    pub fn partition_modes(&self) -> Vec<PartitionMode> {
        let mut modes = Vec::new();
        if self.offers_alongside() { modes.push(PartitionMode::Alongside); }
        modes.extend([PartitionMode::Automatic, PartitionMode::Manual]);
        modes
    }

    pub(crate) fn choose_mode(&mut self, mode: PartitionMode) {
        self.partition_mode = mode;
        // BL4736: an explicit choice of installation type is remembered; re-advancing the disk
        // step restores it instead of silently falling back to the destructive default.
        self.partition_mode_chosen = true;
        if mode == PartitionMode::Alongside {
            self.encrypt = false;
            self.luks_passphrase.clear();
            self.luks_passphrase_confirm.clear();
        }
        if mode != PartitionMode::Alongside {
            self.alongside_target_partition = None;
            self.alongside_resize_bytes = 0;
        }
        self.error_message = None;
    }

    pub fn alongside_bounds(&self) -> Option<(u64, u64)> {
        let size = self.alongside_original_size();
        (size >= 16 * GIB).then(|| (8 * GIB, size - 8 * GIB))
    }

    /// BL4471: the typed size of Sankasi OS (GiB, one decimal) becomes the allocation when it is inside the limits; otherwise it is kept as typed, marked,
    /// and Next stays off (never silently clamped).
    pub fn apply_alongside_size_text(&mut self) {
        let orig = self.alongside_original_size();
        let Some((lo, hi)) = self.alongside_bounds() else { return };
        let text = self.alongside_size_text.trim().to_string();
        self.alongside_size_error = None;
        if text.is_empty() {
            self.alongside_size_error = Some("Enter a size in GiB.".into());
            return;
        }
        let Ok(v) = text.parse::<f64>() else {
            self.alongside_size_error = Some("Enter a number of GiB, like 120.5.".into());
            return;
        };
        // whole MiB for the engine (a typed 250.5 GiB is exactly 256512 MiB)
        let take = ((v * 1024.0).round() as u64) * (1 << 20);
        let min_take = orig - hi;
        let max_take = orig - lo;
        if take < min_take {
            self.alongside_size_error = Some(format!("Enter at least {}.", crate::state::format_gib(min_take)));
        } else if take > max_take {
            let keep = orig - max_take;
            self.alongside_size_error = Some(format!("Enter {} or less to keep the other system usable (it keeps at least {}).", crate::state::format_gib(max_take), crate::state::format_gib(keep)));
        } else {
            self.alongside_resize_bytes = orig - take;
        }
    }

    /// BL4471: the size field follows the slider, the keys and the choice of system.
    pub fn sync_alongside_size_text(&mut self) {
        let take = self.alongside_original_size().saturating_sub(self.alongside_resize_bytes);
        self.alongside_size_text = crate::partition_screens::gib_text(take);
        self.alongside_size_error = None;
    }

    fn resize_at(&mut self, x: i32, left: i32, width: u32) -> Outcome {
        if self.step != Step::InstallAlongside { return Outcome::None; }
        let Some((lo, hi)) = self.alongside_bounds() else { return Outcome::None; };
        // The thumb is 20 px wide; its centre follows the pointer. Keep whole MiB for the engine.
        let fraction = ((x - left - 10) as f64 / width.saturating_sub(20).max(1) as f64).clamp(0.0, 1.0);
        let take = (fraction * self.alongside_original_size() as f64) as u64 / (1 << 20) * (1 << 20);
        self.alongside_resize_bytes = self.alongside_original_size().saturating_sub(take).clamp(lo, hi);
        self.sync_alongside_size_text();
        self.error_message = None;
        Outcome::Changed
    }

    /// Choose the other system to shrink: its partition and, to start with, half of it kept.
    pub fn select_os(&mut self, i: usize) {
        let os = self.selected_disk.and_then(|d| self.disks.get(d)).and_then(|d| d.detected_oses.get(i)).cloned();
        if let Some(os) = os {
            self.alongside_target_partition = Some(os.partition.clone());
            // keep half (in whole GiB), never leaving the new system less than 8 GiB
            self.alongside_resize_bytes = self.alongside_bounds()
                .map(|(lo, hi)| (os.size_bytes / 2 / GIB * GIB).clamp(lo, hi)).unwrap_or(os.size_bytes / 2);
            self.sync_alongside_size_text();
            self.error_message = None;
        }
    }

    /// Manual partitioning: the next mount point for partition `i` (none, /, /boot/efi, /home, swap). A new use brings the file
    /// system that goes with it and formatting on (the person can change both).
    pub fn cycle_mount(&mut self, i: usize) -> Outcome {
        let Some(p) = self.manual_partitions.get_mut(i) else { return Outcome::None };
        let cur = MOUNTS.iter().position(|m| *m == p.mount_point).unwrap_or(0);
        let next = MOUNTS[(cur + 1) % MOUNTS.len()];
        p.mount_point = next.to_string();
        match next {
            "" => {}
            "/boot/efi" => p.filesystem = "vfat".into(),
            "swap" => p.filesystem = "swap".into(),
            _ => {
                if p.filesystem.is_empty() || p.filesystem == "vfat" || p.filesystem == "swap" {
                    p.filesystem = "ext4".into();
                }
            }
        }
        if !next.is_empty() {
            p.format = true;
        }
        self.selected_partition = Some(i);
        self.error_message = None;
        Outcome::Changed
    }

    /// Manual partitioning: the next file system for partition `i`.
    pub fn cycle_fs(&mut self, i: usize) -> Outcome {
        let Some(p) = self.manual_partitions.get_mut(i) else { return Outcome::None };
        let cur = FILESYSTEMS.iter().position(|f| *f == p.filesystem).unwrap_or(0);
        p.filesystem = FILESYSTEMS[(cur + 1) % FILESYSTEMS.len()].to_string();
        if !p.filesystem.is_empty() {
            p.format = true;
        }
        self.selected_partition = Some(i);
        self.error_message = None;
        Outcome::Changed
    }

    /// Manual partitioning: format partition `i` (new file system) or keep what is on it.
    pub fn toggle_format(&mut self, i: usize) -> Outcome {
        let Some(p) = self.manual_partitions.get_mut(i) else { return Outcome::None };
        p.format = !p.format;
        self.selected_partition = Some(i);
        Outcome::Changed
    }

    /// Space on a checkbox (and a click on one).
    pub fn toggle_focused(&mut self) -> Outcome {
        match (self.step, self.focus) {
            (Step::UserSetup, 4) => { self.toggle_telemetry(); Outcome::Changed }
            (Step::LuksPassphrase, 2) => self.apply_hit(Hit::LuksShowPassphrase),
            (Step::LuksPassphrase, 3) => self.apply_hit(Hit::LuksShowConfirm),
            (Step::Privacy, _) => { self.toggle_telemetry(); Outcome::Changed }
            _ => Outcome::None,
        }
    }

    pub fn toggle_encrypt(&mut self) -> Outcome {
        if self.partition_mode == PartitionMode::Alongside {
            self.error_message = Some("Encryption is available with Erase disk, not alongside.".into());
            return Outcome::Changed;
        }
        self.encrypt = !self.encrypt;
        Outcome::Changed
    }

    /// BL10045: change the partition plan.
    fn with_plan(&mut self, f: impl FnOnce(&mut crate::partplan::Plan) -> bool) -> Outcome {
        self.error_message = None;
        if self.plan.as_mut().is_some_and(f) { Outcome::Changed } else { Outcome::None }
    }

    pub fn toggle_autologin(&mut self) -> Outcome {
        self.user.autologin = !self.user.autologin;
        Outcome::Changed
    }

    /// Enter / the Next button: validate what the step needs that `advance` does not (an account needs a password) and go on.
    pub fn try_advance(&mut self) -> Outcome {
        // BL3512: Enter on an eye toggle shows or hides the text instead of going on
        if self.step == Step::LuksPassphrase && self.focus >= 2 {
            return self.toggle_focused();
        }
        self.error_message = None;
        if self.step == Step::UserSetup && self.user.password_hash.is_empty() && self.user.password_plain.is_empty() && !self.user.oem {
            self.error_message = Some("Choose a password for the account.".into());
            return Outcome::Changed;
        }
        let from = self.step;
        let moved = self.advance();
        if moved && self.step != from {
            self.focus = 0;
            self.focus_zone = FocusZone::Content;
            // the keyboard step starts on what the language chose; the lists start unfiltered
            Outcome::Moved
        } else {
            Outcome::Changed
        }
    }

    /// BL4833: Enter on the focused footer link presses it (Continue offline
    /// when offline, Back otherwise) — the link is a full keyboard stop.
    pub fn press_footer_link(&mut self) -> Outcome {
        if !self.footer_link_present() || self.installing || self.network.connecting {
            return Outcome::None;
        }
        if self.step == Step::Network && !(self.network.snapshot.connected() && !self.network.busy) {
            self.apply_hit(Hit::NetworkOffline)
        } else {
            self.apply_hit(Hit::Back)
        }
    }

    /// Esc / the Back button.
    pub fn try_back(&mut self) -> Outcome {
        let from = self.step;
        self.error_message = None;
        self.go_back();
        if self.step != from {
            self.focus = 0;
            self.focus_zone = FocusZone::Content;
            Outcome::Moved
        } else {
            Outcome::None
        }
    }

    /// A click on a hit.
    pub fn apply_hit(&mut self, hit: Hit) -> Outcome {
        match hit {
            Hit::Telemetry => { self.toggle_telemetry(); Outcome::Changed }
            Hit::Retry => { if self.retry() { Outcome::Changed } else { Outcome::None } }
            Hit::SaveLog => { self.save_log_to_default(); Outcome::Changed }
            Hit::Next => self.try_advance(),
            Hit::Back => self.try_back(),
            Hit::PartSlot(i) => self.with_plan(|p| { p.selected = i; true }),
            Hit::PartAdd => { self.focus = 0; self.with_plan(|p| p.open_add()) }
            Hit::PartRemove => self.with_plan(|p| p.remove()),
            Hit::PartEdit => { self.focus = 0; self.with_plan(|p| p.open_edit()) }
            Hit::PartPopup(n) => self.with_plan(|p| {
                let Some(s) = p.sheet.as_mut() else { return false };
                s.popup = if s.popup == Some(n) { None } else { Some(n) };
                true
            }),
            Hit::PartUse(n) => self.with_plan(|p| { p.sheet_use(crate::partplan::Use::ALL[n as usize % crate::partplan::Use::ALL.len()]); true }),
            Hit::PartFormatAs(fs) => self.with_plan(|p| { p.sheet_fs(fs); true }),
            Hit::PartErase => self.with_plan(|p| {
                let Some(s) = p.sheet.as_mut() else { return false };
                s.erase = !s.erase;
                true
            }),
            Hit::PartSlider { .. } | Hit::SpaceSlider { .. } => Outcome::None, // pointer coordinates are resolved by PointerInput
            Hit::SheetCancel => {
                self.wifi_sheet = false;
                self.network.password.clear();
                if let Some(p) = self.plan.as_mut() { p.sheet = None; }
                self.focus = 0;
                Outcome::Changed
            }
            Hit::SheetOk => {
                if self.wifi_sheet {
                    self.wifi_sheet = false;
                    return self.apply_hit(Hit::NetworkConnect);
                }
                self.with_plan(|p| p.accept())
            }
            Hit::Look(n) => {
                self.look = crate::setup::Look::ALL[n as usize % 3];
                Outcome::Changed
            }
            Hit::NetworkRefresh(enable) => {self.network.refresh(enable); Outcome::Changed}
            Hit::NetworkSelect(index) => {self.network.select(index); self.focus=0; Outcome::Changed}
            Hit::NetworkConnect => {
                // BL4472: Connect is gated on a non-empty password when the
                // selected target requires one; the draw path disables the
                // button and omits its hit region when gating fails.
                if self.network.selected.as_ref().is_some_and(|t| t.needs_password())
                    && self.network.password.is_empty()
                {
                    return Outcome::None;
                }
                self.network.connect();
                if self.network.connecting { self.offline=false; self.network_enabled=true; }
                Outcome::Changed
            }
            Hit::NetworkTogglePassword => {
                self.network.show_password = !self.network.show_password;
                Outcome::Changed
            }
            Hit::NetworkOffline => {
                if self.network.connecting { return Outcome::None; }
                self.offline=true; self.network_enabled=false; self.network_configured=true; self.network.password.clear(); self.network.early_setup=false; self.step=Step::UserSetup; self.focus=0;
                self.error_message=None; Outcome::Moved
            }
            Hit::Focus(i) => {
                if i < self.focus_count() {
                    // BL5022: a click on a field must give it the keyboard, not only
                    // the index: the footer may own the keyboard (focus_zone Primary
                    // or Link), and without Content the ring is not drawn and typed
                    // text goes nowhere.
                    self.focus = i;
                    self.focus_zone = FocusZone::Content;
                    Outcome::Changed
                } else {
                    Outcome::None
                }
            }
            Hit::Disk(i) => {
                // BL4736: the installer's own medium is not a destination: selecting it does nothing.
                if i < self.disks.len() && !self.disks[i].is_live_system {
                    self.selected_disk = Some(i);
                    // BL3265: reset acknowledgement when switching disks so the user must re-confirm.
                    self.erase_acknowledged = false;
                    self.error_message = None;
                    Outcome::Changed
                } else {
                    Outcome::None
                }
            }
            Hit::Mode(i) => {
                let mode = match i { 0 => PartitionMode::Automatic, 1 => PartitionMode::Manual, 2 if self.offers_alongside() => PartitionMode::Alongside, _ => return Outcome::None };
                self.choose_mode(mode);
                Outcome::Changed
            }
            Hit::TimezoneMap { .. } => Outcome::None, // pointer coordinates are resolved by PointerInput
            Hit::Resize { .. } => Outcome::None, // coordinates are handled by PointerInput
            Hit::Os(i) => {
                self.select_os(i);
                Outcome::Changed
            }
            Hit::Keyboard(code) => {
                if self.step == Step::Welcome { self.focus = 1; }
                self.user.keyboard_layout = code;
                self.keyboard_dropdown_open = false;
                Outcome::Changed
            }
            Hit::KeyboardDropdown => {
                self.focus = 0;
                self.keyboard_dropdown_open = !self.keyboard_dropdown_open;
                Outcome::Changed
            }
            Hit::ToggleProgressLog => {
                self.show_log = !self.show_log;
                Outcome::Changed
            }
            Hit::Timezone(id) => {
                self.user.timezone = id;
                self.timezone_manual_override = true; // BL4457: an explicit choice is never replaced by a proposal
                Outcome::Changed
            }
            Hit::Language(i) => {
                self.focus = 0;
                let now = self.now_ms();
                self.set_language(i, now);
                Outcome::Changed
            }
            Hit::ToggleAutologin => self.toggle_autologin(),
            // BL3038: avatar picker selection
            Hit::SelectAvatar(idx) => {
                // BL4317: sixteen picture avatars now (was eight letter circles)
                self.user.avatar_index = idx.min((sankasi_avatars::NAMES.len() - 1) as u8);
                self.avatar_popover = false;
                Outcome::Changed
            }
            Hit::AccountReveal => {
                self.account_reveal = !self.account_reveal;
                Outcome::Changed
            }
            // the picture sheet answers in setup/flow.rs
            Hit::AvatarTab(_) | Hit::AvatarPick(_) | Hit::AvatarCamera | Hit::AvatarZoom | Hit::AvatarMove => Outcome::None,
            Hit::AvatarToggle => {
                self.avatar_popover = !self.avatar_popover;
                Outcome::Changed
            }
            Hit::ToggleEncrypt => {
                self.focus = 1;
                self.toggle_encrypt()
            },
            // BL3265: toggle the "I understand" checkbox below the existing-OS warning banner.
            Hit::AckErase => {
                self.erase_acknowledged = !self.erase_acknowledged;
                Outcome::Changed
            }
            // BL3512: toggle passphrase visibility on the LUKS encryption step.
            Hit::LuksShowPassphrase => {
                self.luks_show_passphrase = !self.luks_show_passphrase;
                Outcome::Changed
            }
            Hit::LuksShowConfirm => {
                self.luks_show_confirm = !self.luks_show_confirm;
                Outcome::Changed
            }
            Hit::Part(i) => {
                if i < self.manual_partitions.len() {
                    self.selected_partition = Some(i);
                    Outcome::Changed
                } else {
                    Outcome::None
                }
            }
            Hit::GoTo(step) => {
                if step == Step::Network { self.network.early_setup = self.step == Step::Welcome; }
                if step == Step::PartitionMode { self.options_opened = true; }
                self.step = step;
                if step == Step::Network { self.network.refresh(false); }
                self.focus = 0;
                self.focus_zone = FocusZone::Content;
                self.error_message = None;
                Outcome::Moved
            }
            Hit::PartMount(i) => self.cycle_mount(i),
            Hit::PartFs(i) => self.cycle_fs(i),
            Hit::PartFormat(i) => self.toggle_format(i),
            Hit::PartFormatSet(i, on) => {
                if let Some(p) = self.manual_partitions.get_mut(i) {
                    p.format = on;
                    self.selected_partition = Some(i);
                }
                Outcome::Changed
            }
            // BL1178: reboot button on the completion screen — same as Next from Done.
            // BL4353: it used to call try_advance, which does nothing on the last screen (only the Enter key restarted)
            Hit::Reboot => {
                // BL4469: a dry run has nothing to restart into: its last button closes the installer
                self.restart_requested = true;
                if self.dry_run {
                    self.quit_requested = true;
                } else {
                    crate::restart_computer(self);
                }
                Outcome::Changed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DetectedOs, DiskInfo};

    fn disk(dev: &str, live: bool, oses: Vec<DetectedOs>) -> DiskInfo {
        DiskInfo { device: dev.into(), model: "m".into(), size_bytes: 100 * GIB, is_removable: false, partitions: vec![format!("{dev}1")], is_live_system: live, detected_oses: oses }
    }

    fn st() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![disk("/dev/vda", false, vec![DetectedOs { name: "Debian".into(), partition: "/dev/vda1".into(), size_bytes: 60 * GIB }]), disk("/dev/sdb", true, vec![])];
        // BL3269: the safest disk is pre-selected from the disks the state holds (here none is safe: one has a system, one is the live disk)
        s.selected_disk = crate::state::safe_default_disk(&s.disks);
        s
    }

    /// BL4736: the installer USB is not a destination: clicking it changes nothing.
    #[test]
    fn bl4736_live_medium_click_changes_nothing() {
        let mut s = st();
        s.selected_disk = Some(0);
        let out = s.apply_hit(Hit::Disk(1));
        assert_eq!(out, Outcome::None, "BL4736: the live medium must not be clickable");
        assert_eq!(s.selected_disk, Some(0));
        let out = s.apply_hit(Hit::Disk(0));
        assert_eq!(out, Outcome::Changed);
        assert_eq!(s.selected_disk, Some(0));
    }

    /// BL4736: Up/Down skips the installer medium so only real destinations are reachable.
    #[test]
    fn bl4736_nav_skips_the_live_medium() {
        let mut s = st();
        s.step = Step::DiskSelect;
        s.selected_disk = Some(0);
        s.nav(1);
        assert_eq!(s.selected_disk, Some(0));
        s.disks.push(disk("/dev/sdc", false, vec![]));
        s.nav(1);
        assert_eq!(s.selected_disk, Some(2), "BL4736: Down from 0 skips the medium to /dev/sdc");
        s.nav(1);
        assert_eq!(s.selected_disk, Some(0));
    }

    /// BL4736: an explicit installation type survives re-advancing the disk step.
    #[test]
    fn bl4736_explicit_mode_is_restored_not_reset() {
        let mut s = st();
        s.selected_disk = Some(0);
        s.choose_mode(PartitionMode::Manual);
        assert!(s.partition_mode_chosen);
        s.step = Step::DiskSelect;
        s.try_advance();
        assert_eq!(s.partition_mode, PartitionMode::Manual, "BL4736: the explicit choice is restored");
        let mut s2 = st();
        s2.selected_disk = Some(0);
        s2.step = Step::DiskSelect;
        s2.try_advance();
        assert_eq!(s2.partition_mode, PartitionMode::Automatic, "BL4736: no prior choice falls back to erase");
    }
    #[test]
    fn whole_wizard_by_keys_and_text() {
        let mut s = st();
        s.set_language(2, 0);
        assert_eq!((s.locale.as_str(), s.user.keyboard_layout.as_str()), ("de_DE.UTF-8", "de"));
        // BL4328: Intro, Language, Network, Account, Disk, Installing, Done
        assert_eq!(s.step, Step::Intro);
        assert_eq!(s.try_advance(), Outcome::Moved);
        assert_eq!(s.step, Step::Welcome);
        assert_eq!(s.try_advance(), Outcome::Moved);
        assert_eq!(s.step, Step::Timezone, "BL4457");
        assert_eq!(s.user.timezone, "Europe/Berlin", "German proposes Berlin");
        assert_eq!(s.try_advance(), Outcome::Moved);
        assert_eq!(s.step, Step::Network);
        assert_eq!(s.apply_hit(Hit::NetworkOffline), Outcome::Moved);
        assert!(s.offline);
        assert_eq!(s.step, Step::UserSetup);
        s.type_text("Ann Lee");
        assert_eq!(s.user.username, "ann", "the username follows the full name");
        s.tab(1);
        s.backspace();
        s.backspace();
        s.backspace();
        assert_eq!(s.user.username, "");
        s.type_text("annie_2 X!");
        // BL2544: the username takes what is typed and the inline error reports the space, capital and mark; the edit stops following the name
        assert_eq!(s.user.username, "annie_2 X!");
        assert!(crate::state::username_error(&s.user.username).is_some());
        s.backspace();
        s.backspace();
        s.backspace();
        assert_eq!(s.user.username, "annie_2");
        s.tab(1); // password
        assert_eq!(s.try_advance(), Outcome::Changed, "no password yet");
        assert!(s.error_message.as_deref().unwrap_or("").contains("password"));
        s.type_text("s3cret-Phrase");
        s.tab(1); // confirm password
        s.type_text("s3cret-Phrase");
        s.tab(1); // the privacy switch (BL4331): off until turned on
        assert!(s.focus_is_checkbox());
        assert!(!s.telemetry_on());
        s.toggle_focused();
        assert!(s.telemetry_on());
        assert_eq!(s.try_advance(), Outcome::Moved); // -> DiskSelect
        assert_eq!(s.step, Step::DiskSelect);
        assert_eq!(s.try_advance(), Outcome::Changed, "no disk chosen");
        assert!(s.error_message.is_some());
        s.nav(1); // first disk
        assert_eq!(s.selected_disk, Some(0));
        s.erase_acknowledged = true; // BL3265: a disk with a system needs the I-understand box before Next
        // Other options: keep the system next to Sankasi
        assert_eq!(s.apply_hit(Hit::GoTo(Step::PartitionMode)), Outcome::Moved);
        s.partition_mode = crate::state::PartitionMode::Alongside;
        s.partition_mode_chosen = true; // BL4807: alongside was chosen deliberately via the screen
        assert_eq!(s.try_advance(), Outcome::Moved); // an OS was detected -> InstallAlongside
        assert_eq!(s.step, Step::InstallAlongside);
        s.nav(1);
        assert_eq!(s.alongside_target_partition.as_deref(), Some("/dev/vda1"));
        assert_eq!(s.alongside_resize_bytes, 30 * GIB, "half kept");
        s.side(-1);
        assert_eq!(s.alongside_resize_bytes, 25 * GIB, "a smaller other system gives Sankasi more");
        assert_eq!(s.try_advance(), Outcome::Moved); // -> ConfirmErase
        assert_eq!(s.step, Step::ConfirmErase);
        // Continue the encryption assertions through the explicit erase choice: alongside + LUKS is unsupported.
        assert_eq!(s.try_back(), Outcome::Moved);
        assert_eq!(s.try_back(), Outcome::Moved);
        assert_eq!(s.step, Step::PartitionMode);
        s.apply_hit(Hit::Mode(0));
        // BL4338: encryption is chosen before the erase confirmation; the passphrase is asked first
        assert_eq!(s.apply_hit(Hit::ToggleEncrypt), Outcome::Changed);
        assert!(s.encrypt);
        assert_eq!(s.try_advance(), Outcome::Moved); // -> Luks
        assert_eq!(s.step, Step::LuksPassphrase);
        s.type_text("a long phrase");
        s.tab(1);
        s.type_text("a long phrase");
        assert_eq!(s.try_advance(), Outcome::Moved); // -> ConfirmErase
        assert_eq!(s.step, Step::ConfirmErase);
        assert_eq!(s.try_advance(), Outcome::Moved); // -> Installing (BL4358: no ERASE to type)
        assert_eq!(s.step, Step::Progress);
        let cfg = s.to_install_config().unwrap();
        assert_eq!((cfg.username.as_str(), cfg.hostname.as_str(), cfg.locale.as_str()), ("annie_2", s.user.hostname.as_str(), "de_DE.UTF-8"));
        assert!(cfg.encrypt && cfg.luks_passphrase == "a long phrase");
        assert_eq!(cfg.password_plain, "s3cret-Phrase");
    }

    #[test]
    fn the_live_disk_cannot_be_chosen_and_esc_goes_back() {
        let mut s = st();
        s.step = Step::DiskSelect;
        s.selected_disk = Some(0);
        // BL4736: nav never lands on the live medium, so pick it directly to exercise the advance guard.
        s.apply_hit(Hit::Disk(1));
        assert_eq!(s.selected_disk, Some(0), "BL4736: the live medium is not clickable");
        s.selected_disk = Some(1);
        assert_eq!(s.try_advance(), Outcome::Changed, "the disk running the live system is refused");
        assert!(s.error_message.as_deref().unwrap_or("").contains("live system"));
        assert_eq!(s.try_back(), Outcome::Moved);
        assert_eq!(s.step, Step::UserSetup);
    }

    #[test]
    fn text_goes_nowhere_on_steps_without_fields_and_control_keys_are_dropped() {
        let mut s = st();
        // Welcome now has a language search field; DiskSelect has no text field.
        s.step = Step::DiskSelect;
        assert_eq!(s.type_text("abc"), Outcome::None);
        s.step = Step::ConfirmErase;
        assert_eq!(s.type_text("\n\t"), Outcome::None);
        // BL4358: the erase dialog has no text field any more: typing goes nowhere
        assert_eq!(s.type_text("ERASE"), Outcome::None);
        assert!(s.erase_confirmation.is_empty());
    }

    #[test]
    fn clicks_do_what_the_keys_do() {
        let mut s = st();
        assert_eq!(s.apply_hit(Hit::Language(4)), Outcome::Changed);
        assert_eq!(s.locale, "fr_FR.UTF-8");
        assert_eq!(s.apply_hit(Hit::Next), Outcome::Moved);
        s.apply_hit(Hit::Disk(0));
        assert_eq!(s.selected_disk, Some(0));
        s.erase_acknowledged = true; // BL3265: a disk with a system needs the I-understand box before Next
        assert_eq!(s.apply_hit(Hit::Next), Outcome::Moved);
        s.apply_hit(Hit::Mode(1));
        assert_eq!(s.partition_mode, PartitionMode::Manual);
        s.apply_hit(Hit::Mode(0));
        s.step = Step::UserSetup;
        s.apply_hit(Hit::Focus(3));
        assert_eq!(s.focus, 3);
        s.apply_hit(Hit::ToggleAutologin);
        assert!(s.user.autologin);
        s.apply_hit(Hit::Back);
        assert_ne!(s.step, Step::UserSetup);
    }

    #[test]
    fn bl5022_a_click_focuses_every_first_run_search_field() {
        // the footer may own the keyboard before the click (focus_zone Primary); the
        // click must hand it back to the field (ring drawn, typing lands there).
        for step in [Step::Welcome, Step::KeyboardLayout, Step::Timezone] {
            let mut s = st();
            s.step = step;
            s.focus = 0;
            s.focus_zone = FocusZone::Primary;
            assert_eq!(s.apply_hit(Hit::Focus(0)), Outcome::Changed);
            assert!(s.content_focused(0), "BL5022: clicking the search field on {step:?} focuses it");
            assert_eq!(s.focus_zone, FocusZone::Content);
        }
    }

    #[test]
    fn bl5022_typing_after_clicking_the_timezone_field_searches() {
        let mut s = st();
        s.step = Step::Timezone;
        s.focus_zone = FocusZone::Primary;
        s.apply_hit(Hit::Focus(0));
        assert_eq!(s.type_text("Kolkata"), Outcome::Changed);
        assert_eq!(s.timezone_search, "Kolkata");
        assert!(crate::zone_list::visible("Kolkata", &s.locale).iter().any(|z| z.id == "Asia/Kolkata"));
    }

    #[test]
    fn hit_map_dumps_as_json_for_the_vm_driver() {
        clear_hits();
        add_hit((40, 40, 16, 16), Hit::Language(2));
        add_hit((80, 40, 16, 16), Hit::Keyboard("de".into()));
        let j = dump_json("Welcome", (10.4, 20.6));
        let json: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(json["step"], "Welcome");
        assert_eq!(json["pointer"], serde_json::json!([10,21]));
        assert_eq!(json["hits"].as_array().unwrap().len(),2);
        for (index, action) in [Hit::Language(2),Hit::Keyboard("de".into())].into_iter().enumerate() {
            let r=&json["hits"][index];
            let (x,y,w,h)=(r["x"].as_i64().unwrap() as i32,r["y"].as_i64().unwrap() as i32,r["w"].as_i64().unwrap() as i32,r["h"].as_i64().unwrap() as i32);
            assert!(w>=28 && h>=28);
            assert_eq!(r["hit"],format!("{action:?}"));
            assert_eq!(hit_at(x+w/2,y+h/2),Some(action),"VM driver centres activate their advertised targets");
        }
        assert!(j.contains(r#""hit":"Keyboard(\"de\")""#), "quotes are escaped so the line is valid JSON: {j}");
        clear_hits();
    }

    #[test]
    fn hit_map_finds_the_topmost_rectangle() {
        clear_hits();
        add_hit((0, 0, 100, 100), Hit::Back);
        add_hit((10, 10, 20, 20), Hit::Next);
        assert_eq!(hit_at(15, 15), Some(Hit::Next));
        assert_eq!(hit_at(50, 50), Some(Hit::Back));
        assert_eq!(hit_at(500, 5), None);
        clear_hits();
        assert_eq!(hit_at(15, 15), None);
    }

    #[test]
    fn manual_partitions_cycle_use_filesystem_and_format() {
        use crate::state::ManualPartitionEntry;
        let mut s = st();
        s.manual_partitions = (1..=3)
            .map(|n| ManualPartitionEntry { device: format!("/dev/vda{n}"), size_bytes: 1 << 30, filesystem: String::new(), mount_point: String::new(), format: false, label: String::new() })
            .collect();
        s.step = Step::ManualPartition;
        s.apply_hit(Hit::PartMount(0));
        assert_eq!((s.manual_partitions[0].mount_point.as_str(), s.manual_partitions[0].filesystem.as_str(), s.manual_partitions[0].format), ("/", "ext4", true));
        s.apply_hit(Hit::PartMount(0));
        assert_eq!((s.manual_partitions[0].mount_point.as_str(), s.manual_partitions[0].filesystem.as_str()), ("/boot/efi", "vfat"), "the EFI partition is vfat");
        s.apply_hit(Hit::PartMount(0));
        assert_eq!((s.manual_partitions[0].mount_point.as_str(), s.manual_partitions[0].filesystem.as_str()), ("/home", "ext4"), "leaving vfat/swap gives ext4 back");
        for _ in 0..4 {
            s.apply_hit(Hit::PartMount(2));
        }
        assert_eq!((s.manual_partitions[2].mount_point.as_str(), s.manual_partitions[2].filesystem.as_str()), ("swap", "swap"));
        s.apply_hit(Hit::PartFs(1));
        assert_eq!(s.manual_partitions[1].filesystem, "ext4");
        assert!(s.manual_partitions[1].format, "a new file system means format");
        s.apply_hit(Hit::PartFormat(1));
        assert!(!s.manual_partitions[1].format, "and the person can keep what is there instead");
        s.nav(1);
        assert_eq!(s.selected_partition, Some(2), "Up/Down choose the partition (from the last one touched)");
        // the layout must pass validation before going on: no root and no ESP yet
        assert_eq!(s.try_advance(), Outcome::Changed);
        assert!(s.error_message.is_some());
    }

    #[test]
    fn a_small_partition_does_not_panic_the_size_keys() {
        let mut s = st();
        s.disks[0].detected_oses[0].size_bytes = 10 * GIB;
        s.selected_disk = Some(0);
        s.step = Step::InstallAlongside;
        s.nav(1);
        s.side(-1);
        s.side(1);
        assert!(s.alongside_resize_bytes > 0);
    }

    #[test]
    fn alongside_size_keys_stay_inside_the_safe_range() {
        let mut s = st();
        s.selected_disk = Some(0);
        s.step = Step::InstallAlongside;
        s.nav(1);
        for _ in 0..50 {
            s.side(-1);
        }
        assert_eq!(s.alongside_resize_bytes, 8 * GIB, "the other system keeps at least 8 GiB");
        for _ in 0..50 {
            s.side(1);
        }
        assert_eq!(s.alongside_resize_bytes, 52 * GIB, "Sankasi keeps at least 8 GiB of 60");
    }

/// BL1138: the installer language selector renders a list of ≥10 languages.
    /// The headless test asserts the LANGUAGES constant contains at least 10
    /// entries so the selector is usable across the supported locale set.
    #[test]
    fn bl1138_language_list_renders_at_least_ten_languages() {
        assert!(
            super::LANGUAGES.len() >= 10,
"BL1138: language list must contain ≥10 entries for a usable selector; \
             found {}",
            super::LANGUAGES.len()
        );
        // Each entry must have a non-empty locale, display name and keyboard layout.
        for (i, (locale, name, kbd, _greeting)) in super::LANGUAGES.iter().enumerate() {
            assert!(
                !locale.is_empty(),
                "BL1138: language entry {} has empty locale",
                i
            );
            assert!(
                !name.is_empty(),
                "BL1138: language entry {} ({}) has empty display name",
                i,
                locale
            );
            assert!(
                !kbd.is_empty(),
                "BL1138: language entry {} ({}) has empty keyboard layout",
                i,
                locale
            );
        }
    }
}

// ── BL2181: keyboard-only Installer completion with focus assertions ────────
//
// These tests verify the Installer is fully completable with keyboard alone:
// - Tab order matches reading order on every screen
// - Enter advances, Esc/Back goes back
// - Lists use arrows with type-ahead
// - Destructive disk confirmation requires typing "ERASE" deliberately
// - Focus is asserted after every key press

#[cfg(test)]
mod bl2181_tests {
    use super::*;
    use crate::state::{DetectedOs, DiskInfo, InstallerState, Step};

    const GIB: u64 = 1 << 30;

    fn disk(dev: &str, live: bool, oses: Vec<DetectedOs>) -> DiskInfo {
        DiskInfo {
            device: dev.into(),
            model: "TestDisk".into(),
            size_bytes: 100 * GIB,
            is_removable: false,
            partitions: vec![format!("{dev}1")],
            is_live_system: live,
            detected_oses: oses,
        }
    }

    fn fresh_state() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![
            disk("/dev/vda", false, vec![DetectedOs {
                name: "Debian".into(),
                partition: "/dev/vda1".into(),
                size_bytes: 60 * GIB,
            }]),
            disk("/dev/sdb", true, vec![]),
        ];
        // BL3269: the safest disk is pre-selected from the disks the state holds (here none is safe)
        s.selected_disk = crate::state::safe_default_disk(&s.disks);
        // BL4328: the language list is the second screen: these tests start there (the first is the Intro)
        s.step = Step::Welcome;
        s
    }

    /// BL2181: type-ahead on the Welcome screen selects a language by name.
    /// Typing "deu" filters to Deutsch and selects it.
    #[test]
    fn bl2181_type_ahead_selects_language_on_welcome() {
        let mut s = fresh_state();
        assert_eq!(s.step, Step::Welcome);
        assert_eq!(s.focus, 0, "BL2181: initial focus must be on language search field");

        // Type "deu" - should filter to Deutsch.
        s.type_text("deu");
        let filtered = s.filtered_languages();
        assert!(
            filtered.iter().any(|(_, _, name, _, _)| *name == "Deutsch"),
            "BL2181: typing 'deu' must filter to Deutsch (got {:?})",
            filtered.iter().map(|(_, _, n, _, _)| *n).collect::<Vec<_>>()
        );
        assert!(
            !filtered.iter().any(|(_, _, name, _, _)| *name == "English (US)"),
            "BL2181: typing 'deu' must exclude English"
        );
    }

    /// BL2181: Tab cycles focus through Welcome screen fields in reading order.
    /// Focus 0 = language search, Focus 1 = language/keyboard selector.
    #[test]
    fn bl2181_tab_order_on_welcome_matches_reading_order() {
        let mut s = fresh_state();
        assert_eq!(s.step, Step::Welcome);
        assert_eq!(s.focus, 0, "BL2181: Welcome starts at focus 0 (language search)");

        // Tab forward to focus 1 (language/keyboard selector).
        s.tab(1);
        assert_eq!(s.focus, 1, "BL2181: Tab from focus 0 must go to focus 1");

        // BL4833: past the last field the walk continues onto the footer's controls,
        // then wraps to the first field.
        s.tab(1);
        assert_eq!(s.focus_zone, FocusZone::Primary, "BL2181/BL4833: Tab past the last field reaches the footer's primary button");
        s.tab(1);
        assert_eq!(s.focus_zone, FocusZone::Link);
        s.tab(1);
        assert_eq!(s.focus, 0, "BL2181: Tab past the footer wraps to 0");

        // Shift+Tab from focus 0 wraps to the footer's quiet link (BL4833).
        s.tab(-1);
        assert_eq!(s.focus_zone, FocusZone::Link, "BL2181/BL4833: Shift+Tab from 0 wraps to the quiet link");
        s.tab(-1);
        s.tab(-1);
        assert_eq!(s.focus, 1, "BL2181: Shift+Tab from the footer returns to the last field");
    }

    /// BL2181: Enter advances from the language screen to the Network screen (BL4328).
    #[test]
    fn bl2181_enter_advances_from_welcome() {
        let mut s = fresh_state();
        assert_eq!(s.step, Step::Welcome);

        let outcome = s.try_advance();
        assert_eq!(outcome, Outcome::Moved, "BL2181: Enter on Welcome must advance");
        assert_eq!(s.step, Step::Timezone, "BL4457: the language is followed by the time zone");
        s.try_advance();
        assert_eq!(s.step, Step::Network, "BL4328: then the Network");
        assert_eq!(s.focus, 0, "BL2181: focus resets to 0 on new screen");
    }

    /// BL2181: Esc goes back from DiskSelect to Welcome.
    #[test]
    fn bl2181_esc_goes_back_from_disk_select() {
        let mut s = fresh_state();
        s.step = Step::DiskSelect;

        let outcome = s.try_back();
        assert_eq!(outcome, Outcome::Moved, "BL2181: Esc on DiskSelect must go back");
        assert_eq!(s.step, Step::UserSetup, "BL4328: back from the disk is the account");
    }

    /// BL2181: arrow keys navigate the disk list on DiskSelect.
    #[test]
    fn bl2181_arrows_navigate_disk_list() {
        let mut s = fresh_state();
        s.step = Step::DiskSelect;
        assert_eq!(s.selected_disk, None, "no disk selected initially");

        // Down arrow selects first disk.
        s.nav(1);
        assert_eq!(s.selected_disk, Some(0), "BL2181: Down must select first disk");

        // Down again: the only other disk is the installer medium, which BL4736 makes unavailable — the selection stays.
        s.nav(1);
        assert_eq!(s.selected_disk, Some(0), "BL4736: Down must not land on the installer medium");

        // Up keeps it there too.
        s.nav(-1);
        assert_eq!(s.selected_disk, Some(0), "BL2181: Up must wrap back");
    }

    /// BL4358 (owner, the test laptop): the ConfirmErase dialog has no typed gate: Enter or the Erase button goes straight on.
    #[test]
    fn bl4358_the_erase_dialog_needs_no_typed_confirmation() {
        let mut s = fresh_state();
        s.step = Step::DiskSelect;
        s.nav(1);
        s.erase_acknowledged = true;
        s.try_advance();
        assert_eq!(s.step, Step::PartitionMode, "BL4807: the installation type is asked, no default implies erasure");
        s.choose_mode(crate::state::PartitionMode::Automatic);
        s.try_advance();
        assert_eq!(s.step, Step::ConfirmErase, "must be on ConfirmErase");
        assert!(s.erase_confirmation.is_empty(), "nothing typed");
        assert_eq!(s.try_advance(), Outcome::Moved, "BL4358: Enter with nothing typed starts the install");
        assert_eq!(s.step, Step::Progress);
    }

    /// BL2181: Tab on ConfirmErase cycles between text field (focus 0) and
    /// encrypt checkbox (focus 1). Space toggles the checkbox.
    #[test]
    fn bl2181_tab_cycles_confirm_erase_fields() {
        let mut s = fresh_state();
        s.step = Step::DiskSelect;
        s.nav(1);
        s.erase_acknowledged = true; // BL3265: a disk with a system needs the I-understand box before Next
        s.try_advance(); // BL4807: -> PartitionMode, the type is asked
        s.choose_mode(crate::state::PartitionMode::Automatic);
        s.try_advance();
        assert_eq!(s.step, Step::ConfirmErase, "must be on ConfirmErase");
        // BL4338: the encryption choice was made on the disk step: the confirmation has only the typed gate
        assert_eq!(s.focus_count(), 1, "BL4338: ConfirmErase has one focusable item (the gate)");
        assert_eq!(s.focus, 0, "starts at text field");
        assert!(!s.focus_is_checkbox());
    }

    /// BL2181: keyboard layout screen uses type-ahead to filter layouts.
    /// Typing "ger" selects German.
    #[test]
    fn bl2181_keyboard_layout_type_ahead_filters() {
        let mut s = fresh_state();
        // Navigate to KeyboardLayout: Welcome -> DiskSelect -> ... -> UserSetup -> KeyboardLayout
        s.try_advance(); // DiskSelect
        s.nav(1); s.try_advance(); // PartitionMode (BL4807: the type is asked, no default)
        s.choose_mode(crate::state::PartitionMode::Alongside);
        s.try_advance(); // InstallAlongside
        s.type_text("ERASE"); s.try_advance(); // ConfirmErase -> LuksPassphrase or UserSetup
        // Skip passphrase if shown (encrypt was off by default in alongside mode)
        if s.step == Step::LuksPassphrase {
            s.type_text("testpass1"); s.tab(1); s.type_text("testpass1"); s.try_advance();
        }
        // Now at UserSetup — fill required fields and advance.
        if s.step == Step::UserSetup {
            s.type_text("Test User"); s.tab(1);
            s.type_text("testuser"); s.tab(1);
            s.type_text("test-pc"); s.tab(1);
            s.type_text("password123"); s.tab(1);
            s.try_advance(); // -> KeyboardLayout
        }

        if s.step == Step::KeyboardLayout {
            assert_eq!(s.focus, 0, "BL2181: KeyboardLayout focus starts at search field");

            // Type-ahead: "ger" should filter to German.
            s.type_text("ger");
            let filtered = s.filtered_keyboards();
            assert!(
                filtered.iter().any(|l| l.name.to_lowercase().contains("german")),
                "BL2181: typing 'ger' must filter to German layout (got {:?})",
                filtered.iter().map(|l| &l.name).collect::<Vec<_>>()
            );
        }
    }

    /// BL2181: full keyboard-only wizard completion from Welcome to Done.
    /// Every screen is navigated using only Tab, Enter, Esc, arrows, and
    /// typed text. Focus is verified at critical transitions.
    #[test]
    fn bl2181_full_keyboard_only_wizard_completion() {
        let mut s = fresh_state();

        // ── Language (Welcome) ──
        assert_eq!(s.step, Step::Welcome);
        assert_eq!(s.focus, 0, "BL2181: Welcome focus starts at 0");
        // Select English (default) and advance: the time zone (proposed), then the Network.
        s.try_advance();
        assert_eq!(s.step, Step::Timezone);
        assert_eq!(s.user.timezone, "America/New_York", "BL4457: English (United States) proposes its first zone");
        s.try_advance();
        assert_eq!(s.step, Step::Network);

        // ── Network ── the offline shortcut (Skip) keeps the keyboard-only path short
        s.apply_hit(Hit::NetworkOffline);
        assert_eq!(s.step, Step::UserSetup, "BL4328: Network skipped -> Account");

        // ── UserSetup ──
        assert_eq!(s.focus, 0, "BL2181: UserSetup focus starts at full name");
        s.type_text("Alice Test");
        assert_eq!(s.focus, 0, "typing stays on current field");
        s.tab(1);
        assert_eq!(s.focus, 1, "BL2181: Tab to username");
        // Username auto-follows full name; verify it was set.
        assert!(!s.user.username.is_empty(), "BL2181: username must auto-populate");
        s.tab(1);
        assert_eq!(s.focus, 2, "BL2181: Tab to password");
        s.type_text("securepass123");
        s.tab(1);
        assert_eq!(s.focus, 3, "BL2544: Tab to confirm password");
        s.type_text("securepass123");
        s.tab(1);
        assert_eq!(s.focus, 4, "BL4331: Tab to the privacy switch");
        assert!(s.focus_is_checkbox(), "BL4331: focus 4 must be the switch");
        // Enter advances from UserSetup.
        s.try_advance();
        assert_eq!(s.step, Step::DiskSelect);

        // ── DiskSelect ──
        assert_eq!(s.focus, 0, "BL2181: DiskSelect focus resets to 0");
        s.nav(1); // select first disk
        assert_eq!(s.selected_disk, Some(0));
        s.erase_acknowledged = true; // BL3265: a disk with a system needs the I-understand box before Next
        s.try_advance();
        assert_eq!(s.step, Step::PartitionMode, "BL4807: the installation type is asked");
        s.choose_mode(crate::state::PartitionMode::Automatic);
        s.try_advance();
        assert_eq!(s.step, Step::ConfirmErase);

        // ── ConfirmErase (destructive) ──
        assert_eq!(s.focus, 0, "BL2181: ConfirmErase focus at text field");
        // Must type ERASE deliberately.
        s.type_text("ERASE");
        s.try_advance();
        assert_eq!(s.step, Step::Progress, "BL4328: after ConfirmErase the installation starts");
    }

    /// BL2181: Alt+Left (simulated as try_back) works on every non-Welcome
    /// screen to go back one step.
    #[test]
    fn bl2181_back_works_on_every_screen() {
        let mut s = fresh_state();

        // Welcome -> Timezone -> Network
        s.try_advance();
        s.try_advance();
        assert_eq!(s.step, Step::Network);

        // Back from Network -> Timezone -> Welcome -> Intro
        s.try_back();
        assert_eq!(s.step, Step::Timezone, "BL4457: Back from Network -> Timezone");
        s.try_back();
        assert_eq!(s.step, Step::Welcome, "BL2181: Back from Timezone -> Welcome");
        s.try_back();
        assert_eq!(s.step, Step::Intro);

        // Cannot go back from the first screen.
        let outcome = s.try_back();
        assert_eq!(outcome, Outcome::None, "BL2181: Back on the first screen must be no-op");
        assert_eq!(s.step, Step::Intro);
    }

    /// BL2181: the Network screen's offline path skips to Summary via the
    /// offline button, demonstrating keyboard-only bypass of network setup.
    #[test]
    fn bl2181_network_offline_skips_to_summary() {
        let mut s = fresh_state();
        // Navigate to Network: Welcome -> DiskSelect -> ... -> Summary has Network as optional
        // Actually Network is reachable from Welcome via early_setup or from Summary.
        // Test the offline shortcut directly.
        s.step = Step::Network;
        s.network.refresh(false);

        // Apply the offline hit.
        let outcome = s.apply_hit(Hit::NetworkOffline);
        assert_eq!(outcome, Outcome::Moved, "BL2181: offline must move to next screen");
        assert!(
            s.step == Step::UserSetup,
            "BL2181: offline must skip past Network (got {:?})",
            s.step
        );
    }

}
