//! BL10045: moving through the pages by mouse, touch and keyboard. Continue is Enter and Back is Esc on every page and in every sheet; Tab goes over
//! what the page offers, then the two buttons; the arrows move in a list or between choices; Space presses what has the focus.
use super::*;
use crate::interact::{FocusZone, Outcome};
use crate::network_setup::Target;
use crate::partplan::Use;
use crate::state::{KeyboardLayoutEntry, PartitionMode};

const GB: u64 = 1_000_000_000;
const MIB: u64 = 1 << 20;

/// One thing on the page the keyboard can be on.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// A text field.
    Text,
    /// Choices the arrows move between; the hit is the chosen one's.
    Choice(Hit),
    /// Something Space presses.
    Press(Hit),
}

/// The sizes of the steps the arrows move a size by.
const SPACE_STEP: u64 = 5 * GB;

impl InstallerState {
    /// What the keyboard can be on, in the order of Tab.
    pub fn stops(&self) -> Vec<Stop> {
        use Stop::*;
        if self.failure_modal_open() {
            return Vec::new();
        }
        match self.step {
            Step::Intro | Step::Welcome => vec![Text],
            Step::KeyboardLayout | Step::Timezone => vec![Text, Text],
            Step::Network if self.wifi_sheet => vec![Text, Press(Hit::NetworkTogglePassword)],
            Step::Network => {
                let targets = self.network.snapshot.targets();
                let at = self.network.selected.as_ref().and_then(|t| targets.iter().position(|x| x == t)).unwrap_or(0);
                let mut v = Vec::new();
                if !targets.is_empty() {
                    v.push(Choice(Hit::NetworkSelect(at)));
                }
                if !self.network.snapshot.connected() && !self.network.connecting {
                    v.push(Press(Hit::NetworkOffline));
                }
                v
            }
            Step::ManualPartition => {
                let Some(p) = &self.plan else { return Vec::new() };
                match &p.sheet {
                    Some(s) => {
                        let size = if s.resizable(&p.parts) { Text } else { Press(Hit::PartPopup(0)) };
                        let mut v = vec![size, Press(Hit::PartPopup(0)), Press(Hit::PartPopup(1))];
                        if s.part.is_some_and(|i| p.parts[i].dev.is_some()) && !matches!(s.usage, Use::Root | Use::None) {
                            v.push(Press(Hit::PartErase));
                        }
                        v
                    }
                    None => vec![Choice(Hit::PartSlot(p.selected)), Press(Hit::PartAdd), Press(Hit::PartRemove), Press(Hit::PartEdit)],
                }
            }
            Step::DiskSelect | Step::PartitionMode | Step::InstallAlongside | Step::ConfirmManual => {
                let mut v = vec![Choice(Hit::Disk(self.selected_disk.unwrap_or(0))), Choice(Hit::Mode(if self.partition_mode == PartitionMode::Alongside { 2 } else { 0 }))];
                if self.partition_mode == PartitionMode::Alongside {
                    v.push(Text);
                }
                v.push(Press(Hit::Mode(1)));
                v
            }
            Step::UserSetup if self.avatar_sheet.is_some() => avatar_sheet::stops(self),
            Step::UserSetup | Step::Privacy => vec![Text, Text, Text, Text, Text, Press(Hit::ToggleAutologin), Press(Hit::AccountReveal), Press(Hit::AvatarToggle)],
            Step::Look => vec![Choice(Hit::Look(Look::ALL.iter().position(|l| *l == self.look).unwrap_or(0) as u8))],
            Step::Summary | Step::ConfirmErase => {
                let mut v: Vec<Stop> = pages::REVIEW_ROWS.iter().map(|s| Press(Hit::GoTo(*s))).collect();
                if self.partition_mode == PartitionMode::Automatic {
                    v.push(Press(Hit::ToggleEncrypt));
                }
                v
            }
            Step::LuksPassphrase => vec![Text, Text, Press(Hit::LuksShowPassphrase), Press(Hit::LuksShowConfirm)],
            Step::Progress => vec![Press(Hit::ToggleProgressLog)],
            Step::Done => Vec::new(),
        }
    }

    fn stop(&self) -> Option<Stop> {
        if self.focus_zone == FocusZone::Content { self.stops().get(self.focus).cloned() } else { None }
    }

    /// The text the keys change, when the focus is in a field.
    fn setup_target(&mut self) -> Option<&mut String> {
        if self.stop() != Some(Stop::Text) {
            return None;
        }
        Some(match (self.step, self.focus) {
            (Step::Intro | Step::Welcome, _) => &mut self.language_search,
            (Step::KeyboardLayout | Step::Timezone, 0) => &mut self.keyboard_search,
            (Step::KeyboardLayout | Step::Timezone, _) => &mut self.timezone_search,
            (Step::Network, _) => &mut self.network.password,
            (Step::ManualPartition, _) => &mut self.plan.as_mut()?.sheet.as_mut()?.size_text,
            (Step::UserSetup, 0) => &mut self.user.full_name,
            (Step::UserSetup, 1) => &mut self.user.username,
            (Step::UserSetup, 2) => &mut self.user.password_plain,
            (Step::UserSetup, 3) => &mut self.user.password_confirm,
            (Step::UserSetup, _) => &mut self.password_hint,
            (Step::LuksPassphrase, 0) => &mut self.luks_passphrase,
            (Step::LuksPassphrase, _) => &mut self.luks_passphrase_confirm,
            (Step::DiskSelect, _) => &mut self.space_text,
            _ => return None,
        })
    }

    fn edited(&mut self) -> Outcome {
        self.error_message = None;
        match (self.step, self.focus) {
            (Step::Intro | Step::Welcome, _) => {
                self.language_scroll = 0;
                let found = self.filtered_languages();
                if !found.is_empty() && !found.iter().any(|l| l.1 == self.locale) {
                    self.set_language(found[0].0, 0);
                }
                self.language_scroll_to_selection(pages::LANGUAGE_ROWS);
            }
            (Step::KeyboardLayout | Step::Timezone, 0) => {
                self.list_top[0] = None;
                let l = self.layouts_found();
                if !l.is_empty() && !l.contains(&self.user.keyboard_layout) {
                    self.user.keyboard_layout = l[0].clone();
                }
            }
            (Step::KeyboardLayout | Step::Timezone, _) => {
                self.list_top[1] = None;
                let z = self.zones_found();
                if !z.is_empty() && !z.contains(&self.user.timezone) {
                    self.user.timezone = z[0].clone();
                    self.timezone_manual_override = true;
                }
            }
            (Step::UserSetup, 0) => self.follow_full_name(),
            (Step::UserSetup, 1) => self.username_touched = true,
            (Step::DiskSelect, _) => {
                if let Ok(v) = self.space_text.trim().parse::<f64>() {
                    let take = (v.max(0.0) * 1e9) as u64 / MIB * MIB;
                    self.alongside_resize_bytes = self.alongside_original_size().saturating_sub(take);
                }
            }
            (Step::ManualPartition, _) => {
                if let Some(p) = self.plan.as_mut() {
                    p.sheet_size_typed();
                }
            }
            _ => {}
        }
        Outcome::Changed
    }

    /// What the person's own layout makes of the key that gave `text`. The session types with the US layout whatever was chosen, and a password typed so
    /// would be another one on the installed system. Text that is not the US layout's is left alone: then the session already has another layout.
    fn as_typed(&self, text: &str) -> String {
        use crate::keyboard_diagram::legend;
        let layout = &self.user.keyboard_layout;
        let mut chars = text.chars();
        let (Some((code, shift)), Some(c), None) = (self.last_key, chars.next(), chars.next()) else { return text.into() };
        if layout == "us" || matches!(self.step, Step::Intro | Step::Welcome) {
            return text.into();
        }
        let (Some(us), Some(own)) = (legend("us", code, shift), legend(layout, code, shift)) else { return text.into() };
        // an account name and a Wi-Fi password are made of plain letters
        let plain = self.step == Step::Network || (self.step == Step::UserSetup && self.focus == 1);
        if plain && !own.is_ascii() {
            return text.into();
        }
        if c == us {
            own.to_string()
        } else if c.to_lowercase().eq(us.to_lowercase()) {
            // Caps Lock
            if own.is_lowercase() { own.to_uppercase().collect() } else { own.to_lowercase().collect() }
        } else {
            text.into()
        }
    }

    /// Typed text goes into the field with the focus.
    pub fn setup_text(&mut self, text: &str) -> Outcome {
        let text = self.as_typed(text);
        let number = matches!(self.step, Step::DiskSelect | Step::ManualPartition);
        let typed: String = text.chars().filter(|c| !c.is_control() && (!number || c.is_ascii_digit() || *c == '.')).collect();
        if typed.is_empty() {
            return Outcome::None;
        }
        match self.setup_target() {
            Some(t) => t.push_str(&typed),
            None => return Outcome::None,
        }
        self.edited()
    }

    fn layouts_found(&self) -> Vec<String> {
        pages::layouts(self).into_iter().map(|l: KeyboardLayoutEntry| l.code).collect()
    }

    fn zones_found(&self) -> Vec<String> {
        crate::zone_list::visible(&self.timezone_search, &self.locale).into_iter().map(|z| z.id).collect()
    }

    fn go(&mut self, step: Step) -> Outcome {
        // BL10054: a change made from Review goes back to Review once it is done (the VM walked on through every step)
        let at = |p: Page| Page::ALL.iter().position(|q| *q == p);
        let step = match self.review_edit {
            Some(from) if at(Page::of(step)) > at(from) && Page::of(step) != Page::Review => Step::Summary,
            _ => step,
        };
        if Page::of(step) == Page::Review {
            self.review_edit = None;
        }
        self.step = step;
        self.focus = 0;
        self.focus_zone = if step == Step::Done { FocusZone::Primary } else { FocusZone::Content };
        self.error_message = None;
        Outcome::Moved
    }

    /// What is offered first on a disk: to keep the system that is on it, when there is one that can be made smaller. Nothing is erased by default there.
    pub fn default_mode(&mut self) {
        self.set_mode(if self.offers_alongside() { PartitionMode::Alongside } else { PartitionMode::Automatic });
    }

    pub fn set_mode(&mut self, mode: PartitionMode) {
        self.choose_mode(mode);
        if mode != PartitionMode::Automatic {
            self.forget_passphrase();
        }
        if mode == PartitionMode::Alongside {
            self.select_os(0);
            self.fit_space();
        }
    }

    fn forget_passphrase(&mut self) {
        self.encrypt = false;
        self.luks_passphrase.clear();
        self.luks_passphrase_confirm.clear();
    }

    /// Keep Sankasi's space inside what the disk allows, and the field saying it.
    pub fn fit_space(&mut self) {
        let whole = self.alongside_original_size();
        if let Some((least, most, _)) = pages::space_limits(self) {
            let take = whole.saturating_sub(self.alongside_resize_bytes).clamp(least, most);
            self.alongside_resize_bytes = whole - take / MIB * MIB;
        }
        self.space_text = crate::partplan::gb_text(whole.saturating_sub(self.alongside_resize_bytes));
    }

    /// Open "Advanced partitioning" for the chosen disk.
    fn open_manual(&mut self) -> Outcome {
        let Some(d) = self.selected_disk.and_then(|i| self.disks.get(i)) else { return Outcome::None };
        if self.plan.as_ref().is_none_or(|p| p.disk != d.device) {
            self.plan = crate::partplan::read(d);
        }
        self.set_mode(PartitionMode::Manual);
        self.go(Step::ManualPartition)
    }

    /// The network that is used, kept for the installed system.
    fn keep_network(&mut self) {
        self.offline = !self.network.snapshot.connected();
        self.network_enabled = !self.offline;
        self.network_configured = true;
        if let Some(target) = &self.network.selected {
            self.network_interface = target.interface().into();
            self.network_ssid = if let Target::Wifi { ssid, .. } = target { ssid.clone() } else { String::new() };
        }
        self.network.password.clear();
    }

    /// Join the chosen network, after asking for its password when it needs one.
    fn join(&mut self) -> Outcome {
        let Some(t) = self.network.selected.clone() else { return Outcome::None };
        if self.network.snapshot.target_connected(&t) || self.network.connecting {
            return Outcome::Changed;
        }
        if t.needs_password() && self.network.password.is_empty() {
            self.wifi_sheet = true;
            self.focus = 0;
            self.focus_zone = FocusZone::Content;
            return Outcome::Changed;
        }
        self.offline = false;
        self.network_enabled = true;
        if self.network.busy {
            // a look around for networks is running: join as soon as it is done
            self.join_waits = true;
        } else {
            self.network.connect();
        }
        Outcome::Changed
    }

    fn select_network(&mut self, i: usize) {
        let Some(t) = self.network.snapshot.targets().get(i).cloned() else { return };
        if self.network.connecting {
            return;
        }
        if self.network.selected.as_ref() != Some(&t) {
            self.network.password.clear();
        }
        self.network.selected = Some(t);
        self.network.message = None;
    }

    fn sheet_open(&self) -> bool {
        self.plan.as_ref().is_some_and(|p| p.sheet.is_some()) && self.step == Step::ManualPartition
    }

    /// Continue: Enter, or the accent button.
    pub fn setup_next(&mut self) -> Outcome {
        if self.failure_modal_open() {
            self.retry();
            return Outcome::Changed;
        }
        if self.installing || !pages::primary(Page::of(self.step), self).is_some_and(|p| p.ready) {
            return self.first_problem();
        }
        self.error_message = None;
        match self.step {
            Step::Intro | Step::Welcome => {
                if !self.timezone_manual_override {
                    if let Some(z) = crate::zone_list::default_zone(&self.locale) {
                        self.user.timezone = z;
                    }
                }
                self.keyboard_search.clear();
                self.timezone_search.clear();
                self.list_top = [None; 2];
                self.go(Step::KeyboardLayout)
            }
            Step::KeyboardLayout | Step::Timezone => {
                self.wifi_skipped = self.network.snapshot.connected();
                if self.wifi_skipped {
                    self.keep_network();
                    return self.enter_disk();
                }
                self.network.refresh(false);
                self.go(Step::Network)
            }
            Step::Network if self.wifi_sheet => {
                self.wifi_sheet = false;
                self.join()
            }
            Step::Network if self.network.snapshot.connected() => {
                self.keep_network();
                self.enter_disk()
            }
            Step::Network => self.join(),
            Step::ManualPartition if self.sheet_open() => {
                let Some(p) = self.plan.as_mut() else { return Outcome::None };
                if p.sheet.as_ref().is_some_and(|s| s.popup.is_some()) {
                    p.sheet.as_mut().expect("checked").popup = None;
                } else {
                    p.accept();
                    self.focus = 0;
                    self.focus_zone = FocusZone::Content;
                }
                Outcome::Changed
            }
            Step::DiskSelect | Step::PartitionMode | Step::InstallAlongside | Step::ConfirmManual | Step::ManualPartition => self.go(Step::UserSetup),
            Step::UserSetup if self.avatar_sheet.is_some() => {
                if let Some(sh) = self.avatar_sheet.take() {
                    self.avatar = sh.choice;
                }
                self.focus = 7;
                self.focus_zone = FocusZone::Content;
                Outcome::Changed
            }
            Step::UserSetup | Step::Privacy => self.go(Step::Look),
            Step::Look => self.go(Step::Summary),
            Step::LuksPassphrase => self.go(Step::Summary),
            Step::Summary | Step::ConfirmErase => {
                if self.partition_mode == PartitionMode::Manual && self.table_token.is_empty() {
                    self.table_token = format!("{:06x}", sankasi_avatars::random_seed() & 0xFF_FFFF);
                }
                if self.begin_install() {
                    self.focus = 0;
                    self.focus_zone = FocusZone::Content;
                    return Outcome::Moved;
                }
                Outcome::Changed
            }
            Step::Progress => Outcome::None,
            Step::Done => self.apply_hit(Hit::Reboot),
        }
    }

    /// The disks, with what is offered on the chosen one.
    fn enter_disk(&mut self) -> Outcome {
        if self.selected_disk.is_none_or(|i| self.disks.get(i).is_none_or(|d| d.is_live_system)) {
            self.selected_disk = pages::targets(self).first().copied();
        }
        if !self.partition_mode_chosen || self.partition_mode == PartitionMode::Manual {
            self.default_mode();
        }
        self.go(Step::DiskSelect)
    }

    /// Enter on a page that is not complete goes to the field that keeps it from being so.
    fn first_problem(&mut self) -> Outcome {
        if self.step != Step::UserSetup {
            return Outcome::None;
        }
        let u = &self.user;
        self.focus = if u.full_name.trim().is_empty() {
            0
        } else if u.username.is_empty() || crate::state::username_error(&u.username).is_some() {
            1
        } else if u.password_plain.is_empty() {
            2
        } else {
            3
        };
        self.focus_zone = FocusZone::Content;
        Outcome::Changed
    }

    /// Back: Esc, the Back button, or Cancel in a sheet.
    pub fn setup_back(&mut self) -> Outcome {
        if self.installing || self.failure_modal_open() || self.network.connecting {
            return Outcome::None;
        }
        self.error_message = None;
        match self.step {
            Step::Network if self.wifi_sheet => {
                self.wifi_sheet = false;
                self.network.password.clear();
                self.focus = 0;
                self.focus_zone = FocusZone::Content;
                Outcome::Changed
            }
            Step::ManualPartition if self.sheet_open() => {
                let Some(p) = self.plan.as_mut() else { return Outcome::None };
                match p.sheet.as_mut() {
                    Some(s) if s.popup.is_some() => s.popup = None,
                    _ => {
                        p.sheet = None;
                        self.focus = 0;
                        self.focus_zone = FocusZone::Content;
                    }
                }
                Outcome::Changed
            }
            Step::UserSetup if self.avatar_sheet.is_some() => {
                self.avatar_sheet = None;
                self.focus = 7;
                self.focus_zone = FocusZone::Content;
                Outcome::Changed
            }
            Step::LuksPassphrase => {
                self.forget_passphrase();
                self.go(Step::Summary)
            }
            Step::KeyboardLayout | Step::Timezone => self.go(Step::Welcome),
            Step::Network => self.go(Step::KeyboardLayout),
            Step::DiskSelect | Step::PartitionMode | Step::InstallAlongside | Step::ConfirmManual => self.go(if self.wifi_skipped { Step::KeyboardLayout } else { Step::Network }),
            Step::ManualPartition => {
                self.default_mode();
                self.go(Step::DiskSelect)
            }
            Step::UserSetup | Step::Privacy => self.go(if self.partition_mode == PartitionMode::Manual { Step::ManualPartition } else { Step::DiskSelect }),
            Step::Look => self.go(Step::UserSetup),
            Step::Summary | Step::ConfirmErase => self.go(Step::Look),
            Step::Intro | Step::Welcome | Step::Progress | Step::Done => Outcome::None,
        }
    }

    /// A click (or a press from the keyboard or a screen reader).
    pub fn setup_hit(&mut self, hit: Hit) -> Outcome {
        match hit {
            Hit::Next | Hit::SheetOk | Hit::Retry => self.setup_next(),
            Hit::Back | Hit::SheetCancel => self.setup_back(),
            Hit::Focus(i) => {
                self.focus = i;
                self.focus_zone = FocusZone::Content;
                Outcome::Changed
            }
            Hit::AvatarToggle | Hit::AvatarTab(_) | Hit::AvatarPick(_) | Hit::AvatarCamera => {
                avatar_sheet::hit(self, &hit);
                Outcome::Changed
            }
            Hit::NetworkSelect(i) => {
                self.select_network(i);
                self.join()
            }
            Hit::NetworkOffline => {
                if self.network.connecting {
                    return Outcome::None;
                }
                self.offline = true;
                self.network_enabled = false;
                self.network_configured = true;
                self.network.password.clear();
                self.enter_disk()
            }
            Hit::Disk(i) => {
                if self.selected_disk != Some(i) && self.disks.get(i).is_some_and(|d| !d.is_live_system) {
                    self.selected_disk = Some(i);
                    self.plan = None;
                    self.default_mode();
                }
                Outcome::Changed
            }
            Hit::Mode(1) => self.open_manual(),
            Hit::Mode(0) => {
                self.set_mode(PartitionMode::Automatic);
                Outcome::Changed
            }
            Hit::Mode(_) => {
                if self.partition_mode != PartitionMode::Alongside && self.offers_alongside() {
                    self.set_mode(PartitionMode::Alongside);
                }
                Outcome::Changed
            }
            Hit::ToggleEncrypt => {
                if self.encrypt {
                    self.forget_passphrase();
                    return Outcome::Changed;
                }
                self.encrypt = true;
                self.go(Step::LuksPassphrase)
            }
            Hit::GoTo(step) => {
                if step == Step::Network {
                    // BL10054: not `wifi_skipped = false`: that put the step back in the count ("Step 7 of 8" after "of 7")
                    self.network.refresh(false);
                }
                let edit = (Page::of(self.step) == Page::Review && Page::of(step) != Page::Review).then_some(Page::of(step));
                let out = self.go(step);
                self.review_edit = edit;
                out
            }
            Hit::Keyboard(code) => {
                (self.user.keyboard_layout, self.focus, self.focus_zone) = (code, 0, FocusZone::Content);
                Outcome::Changed
            }
            Hit::Timezone(id) => {
                (self.user.timezone, self.focus, self.focus_zone) = (id, 1, FocusZone::Content);
                self.timezone_manual_override = true;
                Outcome::Changed
            }
            Hit::Language(i) => {
                let top = self.language_scroll;
                self.set_language(i, 0);
                self.language_scroll = top;
                (self.focus, self.focus_zone) = (0, FocusZone::Content);
                Outcome::Changed
            }
            Hit::PartSlot(_) | Hit::PartAdd | Hit::PartEdit => {
                (self.focus, self.focus_zone) = (0, FocusZone::Content);
                self.apply_hit(hit)
            }
            _ => self.apply_hit(hit),
        }
    }

    /// Enter goes on and Esc goes back, Tab and the arrows move, Space presses. Letters arrive as text ([`InstallerState::setup_text`]).
    pub fn setup_key(&mut self, code: u32, shift: bool) -> Outcome {
        self.last_key = Some((code, shift));
        match code {
            28 | 96 if self.focus_zone == FocusZone::Link => self.second_button(),
            28 | 96 => self.setup_next(),
            1 => self.setup_back(),
            14 => match self.setup_target().map(|t| t.pop().is_some()) {
                Some(true) => self.edited(),
                _ => Outcome::None,
            },
            15 => self.setup_tab(if shift { -1 } else { 1 }),
            57 => match self.focus_zone {
                FocusZone::Primary => self.setup_next(),
                FocusZone::Link => self.second_button(),
                FocusZone::Content => match self.stop() {
                    Some(Stop::Press(h)) => self.setup_hit(h),
                    _ => Outcome::None,
                },
            },
            103 | 108 => self.setup_arrow(if code == 103 { -1 } else { 1 }, true),
            105 | 106 => self.setup_arrow(if code == 105 { -1 } else { 1 }, false),
            _ => Outcome::None,
        }
    }

    /// The button at the left of the accent one: Back, Cancel, or Save Log.
    fn second_button(&mut self) -> Outcome {
        if self.failure_modal_open() {
            self.save_log_to_default();
            return Outcome::Changed;
        }
        self.setup_back()
    }

    pub fn setup_tab(&mut self, delta: i32) -> Outcome {
        let n = self.stops().len();
        let page = Page::of(self.step);
        let mut ring: Vec<(FocusZone, usize)> = (0..n).map(|i| (FocusZone::Content, i)).collect();
        if sheets::open(self) || pages::primary(page, self).is_some_and(|p| p.ready) {
            ring.push((FocusZone::Primary, 0));
        }
        if sheets::open(self) || pages::has_back(page, self) {
            ring.push((FocusZone::Link, 0));
        }
        if ring.is_empty() {
            return Outcome::None;
        }
        let at = ring.iter().position(|(z, i)| *z == self.focus_zone && (*z != FocusZone::Content || *i == self.focus));
        let next = match at {
            Some(i) => (i as i32 + delta).rem_euclid(ring.len() as i32) as usize,
            None => 0,
        };
        (self.focus_zone, self.focus) = ring[next];
        self.focus_visible = true;
        Outcome::Changed
    }

    /// Up and Down (`vertical`), Left and Right.
    fn setup_arrow(&mut self, d: i32, vertical: bool) -> Outcome {
        self.focus_visible = true;
        if self.focus_zone != FocusZone::Content {
            self.focus_zone = FocusZone::Content;
            self.focus = self.focus.min(self.stops().len().saturating_sub(1));
        }
        /// The neighbour of `at` in a list of `n`, staying inside it.
        fn step(at: Option<usize>, n: usize, d: i32) -> Option<usize> {
            (n > 0).then(|| at.map_or(0, |i| (i as i32 + d).clamp(0, n as i32 - 1) as usize))
        }
        match self.step {
            Step::UserSetup if self.avatar_sheet.is_some() => return avatar_sheet::arrow(self, d, vertical),
            Step::Intro | Step::Welcome if vertical => {
                let l = self.filtered_languages();
                let Some(i) = step(l.iter().position(|x| x.1 == self.locale), l.len(), d) else { return Outcome::None };
                self.set_language(l[i].0, 0);
                self.language_scroll_to_selection(pages::LANGUAGE_ROWS);
            }
            Step::KeyboardLayout | Step::Timezone if vertical && self.focus == 0 => {
                let l = self.layouts_found();
                let Some(i) = step(l.iter().position(|x| *x == self.user.keyboard_layout), l.len(), d) else { return Outcome::None };
                self.user.keyboard_layout = l[i].clone();
                self.list_top[0] = None;
            }
            Step::KeyboardLayout | Step::Timezone if vertical => {
                let l = self.zones_found();
                let Some(i) = step(l.iter().position(|x| *x == self.user.timezone), l.len(), d) else { return Outcome::None };
                self.user.timezone = l[i].clone();
                self.timezone_manual_override = true;
                self.list_top[1] = None;
            }
            Step::Network if !self.wifi_sheet => {
                let t = self.network.snapshot.targets();
                let at = self.network.selected.as_ref().and_then(|s| t.iter().position(|x| x == s));
                let Some(i) = step(at, t.len(), d) else { return Outcome::None };
                self.select_network(i);
                self.focus = 0;
            }
            Step::DiskSelect => match self.focus {
                0 => {
                    let l = pages::targets(self);
                    let Some(i) = step(l.iter().position(|x| Some(*x) == self.selected_disk), l.len(), d) else { return Outcome::None };
                    return self.setup_hit(Hit::Disk(l[i]));
                }
                1 => {
                    let alongside = self.partition_mode == PartitionMode::Alongside;
                    return match (d > 0, alongside) {
                        (true, false) => self.setup_hit(Hit::Mode(2)),
                        (false, true) => self.setup_hit(Hit::Mode(0)),
                        _ => Outcome::None,
                    };
                }
                2 if self.partition_mode == PartitionMode::Alongside => {
                    // up is more for Sankasi; right moves the slider's knob right: more for the other system
                    let keep = self.alongside_resize_bytes;
                    self.alongside_resize_bytes = if d > 0 { (keep + SPACE_STEP).min(self.alongside_original_size()) } else { keep.saturating_sub(SPACE_STEP) };
                    self.fit_space();
                }
                _ => return Outcome::None,
            },
            Step::ManualPartition => {
                let focus = self.focus;
                let Some(p) = self.plan.as_mut() else { return Outcome::None };
                let Some(s) = p.sheet.clone() else {
                    let Some(i) = step(Some(p.selected), p.slots().len(), d) else { return Outcome::None };
                    p.selected = i;
                    self.focus = 0;
                    return Outcome::Changed;
                };
                // an open menu takes the arrows, else the thing with the focus
                match s.popup.map_or(focus, |m| m as usize + 1) {
                    0 if s.resizable(&p.parts) => {
                        let more = if vertical { -d } else { d };
                        let size = if more > 0 { (s.size + GB).min(s.room) } else { s.size.saturating_sub(GB).max(GB.min(s.room)) };
                        p.sheet_fraction(size as f64 / s.room.max(1) as f64);
                    }
                    0 | 1 => {
                        let Some(i) = step(Use::ALL.iter().position(|u| *u == s.usage), Use::ALL.len(), d) else { return Outcome::None };
                        p.sheet_use(Use::ALL[i]);
                        if let Some(n) = p.sheet.as_mut() {
                            n.popup = s.popup;
                        }
                    }
                    2 => {
                        let f = s.usage.formats();
                        let Some(i) = step(f.iter().position(|x| *x == s.fs), f.len(), d) else { return Outcome::None };
                        p.sheet_fs(f[i]);
                        if let Some(n) = p.sheet.as_mut() {
                            n.popup = s.popup;
                        }
                    }
                    _ => return Outcome::None,
                }
            }
            Step::Look => {
                let Some(i) = step(Look::ALL.iter().position(|l| *l == self.look), 3, d) else { return Outcome::None };
                self.look = Look::ALL[i];
            }
            _ if vertical => {
                let n = self.stops().len();
                let Some(i) = step(Some(self.focus), n, d) else { return Outcome::None };
                self.focus = i;
            }
            _ => return Outcome::None,
        }
        Outcome::Changed
    }

    /// The wheel (or a finger) over a list: `dy` pt towards its end.
    pub fn setup_scroll(&mut self, x: i32, y: i32, dy: f64) -> Outcome {
        let Some((which, first, rows, len, row_h)) = pages::list_at(x, y) else { return Outcome::None };
        self.scroll_rest += dy / row_h.max(1) as f64;
        let by = self.scroll_rest.trunc();
        self.scroll_rest -= by;
        let top = (first as f64 + by).clamp(0.0, len.saturating_sub(rows) as f64) as usize;
        if top == first {
            return Outcome::None;
        }
        match which {
            0 | 1 => self.list_top[which] = Some(top),
            _ => self.language_scroll = top,
        }
        Outcome::Changed
    }

    /// What changes without a key: the network answers, and the steps there are follow it. True when there is something to redraw.
    pub fn setup_tick(&mut self, now: std::time::Instant) -> bool {
        let mut changed = avatar_sheet::tick(self);
        if matches!(self.step, Step::Intro | Step::Welcome | Step::KeyboardLayout | Step::Timezone) {
            let on = self.network.snapshot.connected();
            changed = self.wifi_skipped != on;
            self.wifi_skipped = on;
        }
        if self.step == Step::Network && !self.network.busy {
            if std::mem::take(&mut self.join_waits) {
                self.join();
                return true;
            }
            // look again every quarter of a minute, as long as nothing is being done
            let due = self.network_looked.is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 15);
            if due && !self.wifi_sheet && !self.network.snapshot.connected() {
                let said = self.network.message.take();
                self.network.refresh(false);
                self.network.message = said;
                self.network_looked = Some(now);
            }
        }
        changed
    }

    /// The partition whose files still have to be measured for "Install alongside".
    pub fn to_measure(&self) -> Option<String> {
        let part = self.alongside_target_partition.as_ref()?;
        (self.step == Step::DiskSelect && self.partition_mode == PartitionMode::Alongside && !self.os_used.contains_key(part) && !self.os_unknown.contains(part)).then(|| part.clone())
    }

    /// The answer of [`files_need`].
    pub fn measured(&mut self, part: String, used: Option<u64>) {
        match used {
            Some(u) => {
                self.os_used.insert(part, u);
                if self.focus != 2 || self.focus_zone != FocusZone::Content {
                    self.fit_space();
                }
            }
            None => {
                self.os_unknown.insert(part);
            }
        }
    }
}

/// How many bytes the files on `part` need. Nothing is written to it.
pub fn files_need(part: &str) -> Option<u64> {
    let run = |tool: &str, args: &[&str]| -> Option<String> {
        let out = std::process::Command::new(crate::install::resolve_tool(tool)).args(args).arg(part).stdin(std::process::Stdio::null()).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if let Some(min) = run("ntfsresize", &["--info", "--force", "--no-progress-bar"]).and_then(|o| crate::layout::parse_ntfs_min(&o)) {
        return Some(min);
    }
    let o = run("dumpe2fs", &["-h"])?;
    let n = |key: &str| o.lines().find_map(|l| l.strip_prefix(key)).and_then(|v| v.trim().parse::<u64>().ok());
    Some(n("Block count:")?.checked_sub(n("Free blocks:")?)? * n("Block size:")?)
}

/// The pointer: presses go to what is under it, and a slider follows it until the button is let go.
#[derive(Default)]
pub struct Pointer {
    drag: Option<Hit>,
    /// Where the pointer was when it last moved.
    at: (i32, i32),
}

impl Pointer {
    pub fn motion(&mut self, s: &mut InstallerState, x: i32, y: i32) -> Outcome {
        let moved = (x - self.at.0, y - self.at.1);
        self.at = (x, y);
        // the knob's middle is under the pointer
        let at = |left: i32, width: i32| ((x - left) as f64 / width.max(1) as f64).clamp(0.0, 1.0);
        match &self.drag {
            Some(Hit::SpaceSlider { left, width }) => {
                let whole = s.alongside_original_size();
                s.alongside_resize_bytes = (whole as f64 * at(*left, *width)) as u64;
                s.fit_space();
                Outcome::Changed
            }
            Some(Hit::PartSlider { left, width }) => {
                if let Some(p) = s.plan.as_mut() {
                    p.sheet_fraction(at(*left, *width));
                }
                Outcome::Changed
            }
            Some(Hit::AvatarZoom) => {
                if let (Some((left, _, width, _)), Some(sh)) = (interact::face_of(&Hit::AvatarZoom), s.avatar_sheet.as_mut()) {
                    sh.choice.set_zoom(at(left, width as i32) as f32);
                }
                Outcome::Changed
            }
            Some(Hit::AvatarMove) => {
                if let Some(sh) = s.avatar_sheet.as_mut() {
                    sh.choice.drag(moved.0 as f32 / avatar_sheet::PREVIEW as f32, moved.1 as f32 / avatar_sheet::PREVIEW as f32);
                }
                Outcome::Changed
            }
            _ => Outcome::None,
        }
    }

    pub fn button(&mut self, s: &mut InstallerState, x: i32, y: i32, pressed: bool) -> Outcome {
        self.drag = None;
        if !pressed {
            return Outcome::None;
        }
        s.focus_visible = false;
        self.at = (x, y);
        match interact::hit_at(x, y) {
            Some(h @ (Hit::SpaceSlider { .. } | Hit::PartSlider { .. } | Hit::AvatarZoom | Hit::AvatarMove)) => {
                self.drag = Some(h);
                self.motion(s, x, y)
            }
            Some(h) => s.setup_hit(h),
            None => Outcome::None,
        }
    }
}
