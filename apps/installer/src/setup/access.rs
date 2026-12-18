//! BL10045: what a screen reader finds in the window: the words of the page, and every control by its name, with what is chosen and what has the focus.
//! It is read off the frame that was drawn, so it has what a person sees and nothing else.
use super::flow::Stop;
use super::*;
use crate::interact::{FocusZone, Outcome};
use sankasi_a11y::{Node, TextContent, Tree, ValueRange};
use sankasi_toolkit::focus::Role;

/// The name, the kind and whether it is chosen, of the control that does `hit`.
fn control(hit: &Hit, s: &InstallerState) -> Option<(String, Role, bool)> {
    use crate::state::PartitionMode as Mode;
    let on = |name: &str, role, chosen| Some((name.to_string(), role, chosen));
    let plan = s.plan.as_ref();
    let sheet = plan.and_then(|p| p.sheet.as_ref());
    match hit {
        Hit::Next | Hit::SheetOk | Hit::Retry | Hit::Reboot => on(pages::primary(Page::of(s.step), s)?.label, Role::Button, false),
        Hit::Back if s.step == Step::LuksPassphrase => on("Cancel", Role::Button, false),
        Hit::Back => on("Back", Role::Button, false),
        Hit::SheetCancel => on("Cancel", Role::Button, false),
        Hit::SaveLog => on("Save Log", Role::Button, false),
        Hit::Focus(i) => on(
            match (s.step, i) {
                (Step::Intro | Step::Welcome, _) => "Search languages",
                (Step::KeyboardLayout | Step::Timezone, 0) => "Search keyboard layouts",
                (Step::KeyboardLayout | Step::Timezone, _) => "Search cities",
                (Step::Network, _) => "Password",
                (Step::UserSetup, 0) => "Full name",
                (Step::UserSetup, 1) => "Account name",
                (Step::UserSetup, 2) => "Password",
                (Step::UserSetup, 3) => "Confirm password",
                (Step::UserSetup, _) => "Password hint",
                (Step::LuksPassphrase, 0) => "Passphrase",
                (Step::LuksPassphrase, _) => "Verify passphrase",
                _ => "Size in GB",
            },
            Role::TextField,
            false,
        ),
        Hit::Language(i) => {
            let l = interact::LANGUAGES.get(*i)?;
            on(&format!("{}, {}", l.1, crate::welcome_lang::english_name(l.0)), Role::ListItem, l.0 == s.locale)
        }
        Hit::Keyboard(c) => on(&crate::state::KeyboardLayoutEntry::all().into_iter().find(|l| l.code == *c)?.name, Role::ListItem, *c == s.user.keyboard_layout),
        Hit::Timezone(z) => on(&format!("{}, {}", crate::zone_list::city_of(z), crate::zone_list::offset_label(z)), Role::ListItem, *z == s.user.timezone),
        Hit::NetworkSelect(i) => {
            let t = s.network.snapshot.targets().into_iter().nth(*i)?;
            let lock = if t.needs_password() { ", needs a password" } else { "" };
            let joined = if s.network.snapshot.target_connected(&t) { ", connected" } else { "" };
            on(&format!("{}{lock}{joined}", t.label()), Role::ListItem, s.network.selected.as_ref() == Some(&t))
        }
        Hit::NetworkOffline => on("Set up later", Role::Button, false),
        Hit::NetworkRefresh(_) => on("Turn on Wi-Fi", Role::Button, false),
        Hit::NetworkTogglePassword => on("Show password", Role::CheckBox, s.network.show_password),
        Hit::Disk(i) => {
            let d = s.disks.get(*i)?;
            let os = d.detected_oses.first().map(|o| format!(", {}", o.display_name())).unwrap_or_default();
            on(&format!("{}, {}{os}", d.model.trim(), size_words(d.size_bytes)), Role::RadioButton, s.selected_disk == Some(*i))
        }
        Hit::Mode(0) => on("Erase disk and install Sankasi", Role::RadioButton, s.partition_mode == Mode::Automatic),
        Hit::Mode(1) => on("Advanced partitioning", Role::Button, false),
        Hit::Mode(_) => on("Install alongside the other system", Role::RadioButton, s.partition_mode == Mode::Alongside),
        Hit::SpaceSlider { .. } => on("Space for Sankasi", Role::Slider, false),
        Hit::PartSlider { .. } => on("Size", Role::Slider, false),
        Hit::PartSlot(i) => {
            let p = plan?;
            let name = match *p.slots().get(*i)? {
                crate::partplan::Slot::Part(n) => format!("{}, {}", p.parts[n].name, size_words(p.parts[n].size)),
                crate::partplan::Slot::Free { size, .. } => format!("Free space, {}", size_words(size)),
            };
            on(&name, Role::ListItem, p.selected == *i)
        }
        Hit::PartAdd => on("Add a partition", Role::Button, false),
        Hit::PartRemove => on("Delete the partition", Role::Button, false),
        Hit::PartEdit => on("Edit the partition", Role::Button, false),
        Hit::PartPopup(0) => on(&format!("Use for: {}", sheet?.usage.label()), Role::ComboBox, false),
        Hit::PartPopup(_) => on(&format!("Format: {}", crate::partplan::format_label(&sheet?.fs)), Role::ComboBox, false),
        Hit::PartUse(i) => {
            let u = *crate::partplan::Use::ALL.get(*i as usize)?;
            on(u.label(), Role::MenuItem, sheet?.usage == u)
        }
        Hit::PartFormatAs(f) => on(&crate::partplan::format_label(f), Role::MenuItem, sheet?.fs == *f),
        Hit::PartErase => on("Erase", Role::Switch, sheet?.erase),
        Hit::AvatarToggle => on("Change the picture", Role::Button, false),
        Hit::AvatarTab(i) => on(avatar_sheet::TABS.get(*i as usize)?, Role::Tab, s.avatar_sheet.as_ref()?.tab == *i),
        Hit::AvatarPick(i) => on(&s.avatar_sheet.as_ref()?.tile_name(*i as usize)?, Role::RadioButton, s.avatar_sheet.as_ref()?.chosen() == Some(*i as usize)),
        Hit::AvatarCamera => on("Take Photo", Role::Button, false),
        Hit::AvatarZoom => on("Zoom", Role::Slider, false),
        Hit::ToggleAutologin => on("Log in automatically", Role::Switch, s.user.autologin),
        Hit::AccountReveal => on("Show password", Role::CheckBox, s.account_reveal),
        Hit::LuksShowPassphrase => on("Show passphrase", Role::CheckBox, s.luks_show_passphrase),
        Hit::LuksShowConfirm => on("Show the passphrase typed again", Role::CheckBox, s.luks_show_confirm),
        Hit::Look(i) => {
            let l = *Look::ALL.get(*i as usize)?;
            on(l.label(), Role::RadioButton, s.look == l)
        }
        Hit::GoTo(step) => on(
            match step {
                Step::Welcome => "Change the language",
                Step::KeyboardLayout => "Change the keyboard and time zone",
                Step::Network => "Change the network",
                _ => "Change the account",
            },
            Role::Button,
            false,
        ),
        Hit::ToggleEncrypt => on("Encrypt disk", Role::Switch, s.encrypt),
        Hit::ToggleProgressLog => on("Show details", Role::CheckBox, s.show_log),
        _ => None,
    }
}

/// The controls of the last frame: each once, in the order they were drawn, with the rectangle it answers on.
fn controls_drawn(s: &InstallerState) -> Vec<(interact::Rect, Hit, (String, Role, bool))> {
    let mut out: Vec<(interact::Rect, Hit, (String, Role, bool))> = Vec::new();
    for (r, h) in interact::all_hits() {
        if out.iter().any(|(_, x, _)| *x == h) {
            continue;
        }
        if let Some(c) = control(&h, s) {
            out.push((r, h, c));
        }
    }
    out
}

/// The tree of the frame that was just drawn.
pub fn tree(s: &InstallerState) -> Tree {
    let focus = match s.focus_zone {
        FocusZone::Content => s.stops().get(s.focus).map(|x| match x {
            Stop::Text => Hit::Focus(s.focus),
            Stop::Choice(h) | Stop::Press(h) => h.clone(),
        }),
        FocusZone::Primary => pages::primary(Page::of(s.step), s).map(|p| p.hit),
        FocusZone::Link => Some(if s.failure_modal_open() { Hit::SaveLog } else if sheets::open(s) && s.step != Step::LuksPassphrase { Hit::SheetCancel } else { Hit::Back }),
    };
    let node = |key: String, role, name: &str, bounds| Node { key, role, name: name.into(), bounds, enabled: true, focused: false, text: None, parent: None, selected: false, value: None };
    let none = sankasi_toolkit::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut nodes = Vec::new();
    let controls = controls_drawn(s);
    let mut said: Vec<String> = controls.iter().map(|c| c.2 .0.clone()).collect();
    for (i, l) in interact::labels().into_iter().enumerate() {
        if l == "accent-button" || l.contains('\u{2022}') || said.contains(&l) {
            continue;
        }
        nodes.push(node(format!("text-{i}"), Role::Label, &l, none));
        said.push(l);
    }
    for (i, (r, h, (name, role, chosen))) in controls.into_iter().enumerate() {
        let mut n = node(format!("control-{i}"), role, &name, sankasi_toolkit::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 });
        n.selected = chosen;
        n.focused = focus.as_ref() == Some(&h);
        nodes.push(n);
    }
    if s.step == Step::Progress && !s.failure_modal_open() {
        let mut p = node("progress".into(), Role::ProgressBar, "Installing Sankasi", none);
        p.value = Some(ValueRange { current: s.progress_percent as f64, min: 0.0, max: 100.0, step: 1.0 });
        nodes.push(p);
    }
    // said as soon as it appears: what went wrong, or that it is done
    let say = if s.failure_modal_open() {
        let (a, b) = s.failure_info();
        Some(format!("{a}. {b}"))
    } else if s.step == Step::Done {
        Some("Sankasi is installed. Restart to start using your computer.".into())
    } else {
        s.error_message.clone()
    };
    if let Some(t) = say {
        let mut n = node("say".into(), Role::Alert, &t, none);
        n.text = Some(TextContent { text: t, caret: 0, selection: None });
        nodes.push(n);
    }
    Tree::new("sankasi-installer", "Install Sankasi", nodes)
}

/// Assistive technology pressed the control `key` of the last tree.
pub fn activate(s: &mut InstallerState, key: &str) -> Outcome {
    let Some(i) = key.strip_prefix("control-").and_then(|i| i.parse::<usize>().ok()) else { return Outcome::None };
    match controls_drawn(s).into_iter().nth(i) {
        Some((_, h, _)) => s.setup_hit(h),
        None => Outcome::None,
    }
}
