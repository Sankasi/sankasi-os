//! BL10074 (owner/settings-transfer-or-reset): Settings > Transfer or Reset.
//!
//! The pane lists the three choices macOS puts under General > Transfer or Reset, and each one opens a sheet that
//! walks the guards of [`sankasi_transfer_reset::admin`]: the dry-run summary, the administrator's password, the typed
//! word when the plan needs it, and a final red confirmation. Nothing destructive happens before that last button.
//!
//! The decisions, the plans and the scripts live in the `sankasi-transfer-reset` crate; this module is the pane's
//! state and the text it shows, so a test can read what the sheet says without drawing a pixel.
#![allow(dead_code)] // the pane draws some of this; the the build host harness reads the rest

use crate::panels::hits::Act;
use sankasi_transfer_reset::{admin, disk, erase, handoff, remove, reset};
use sankasi_transfer_reset::reset::ResetBackend as _;
use std::cell::RefCell;

pub use sankasi_transfer_reset::Choice;

/// One of the three choices, as the pane's card shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionRow {
    pub choice: Choice,
    pub title: &'static str,
    pub detail: &'static str,
}

/// The three cards, in the order macOS lists them.
pub fn options() -> Vec<OptionRow> {
    vec![
        OptionRow {
            choice: Choice::ResetAllSettings,
            title: "Reset All Settings",
            detail: "Every Sankasi setting goes back to its default. Your files, apps and accounts are kept.",
        },
        OptionRow {
            choice: Choice::EraseAllContent,
            title: "Erase All Content and Settings",
            detail: "Delete every account, file and setting on this computer, then restart into the Setup Assistant. Sankasi stays installed.",
        },
        OptionRow {
            choice: Choice::RemoveSankasi,
            title: "Remove Sankasi from This Computer",
            detail: "Delete Sankasi and its boot entries so the computer boots Windows or its firmware. The running system cannot do this itself: it is armed for the next boot.",
        },
    ]
}

/// The ink of a sheet line: the pane draws danger lines in the danger token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Normal,
    Muted,
    Danger,
}

/// A field the sheet asks the person to type into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldId {
    Password,
    Word,
}

impl FieldId {
    pub const ALL: &'static [FieldId] = &[FieldId::Password, FieldId::Word];
}

/// One field of the sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub id: FieldId,
    pub label: String,
    pub value: String,
    /// A password is drawn as dots and never kept beyond the sheet.
    pub masked: bool,
    /// Whether the field accepts typing at this stage.
    pub enabled: bool,
}

/// One button of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub act: Act,
    /// The final confirmation of a destructive choice: drawn in the danger colour.
    pub danger: bool,
    pub enabled: bool,
}

/// What the sheet shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub choice: Choice,
    pub stage: admin::Stage,
    pub title: String,
    pub lines: Vec<(Ink, String)>,
    pub fields: Vec<Field>,
    pub buttons: Vec<Button>,
    /// The toggles of a removal (grow Windows / write a USB installer first).
    pub toggles: Vec<(String, bool, Act)>,
    /// What happened after the last confirmation, or why it was refused.
    pub notice: Option<String>,
}

thread_local! {
    static SHEET: RefCell<Option<SheetState>> = const { RefCell::new(None) };
    /// The disk layout of the last probe, so the sheet does not re-probe on every frame.
    static LAYOUT: RefCell<Option<LayoutSource>> = const { RefCell::new(None) };
}

/// Where the disk layout comes from: a probe of the machine, or a fixture a test (or the the build host harness) put here.
#[derive(Clone)]
enum LayoutSource {
    Probed(disk::DiskLayout),
    Fixed(disk::DiskLayout),
}

#[derive(Clone)]
struct SheetState {
    choice: Choice,
    guard: admin::Guard,
    fields: Vec<(FieldId, String)>,
    grow_windows: bool,
    make_usb: bool,
    notice: Option<String>,
    /// The plan of the last confirmation, kept so the sheet can show what was armed.
    armed: Option<String>,
}

impl SheetState {
    fn new(choice: Choice) -> Self {
        Self {
            choice,
            guard: admin::Guard::new(choice, false),
            fields: FieldId::ALL.iter().map(|id| (*id, String::new())).collect(),
            grow_windows: false,
            make_usb: false,
            notice: None,
            armed: None,
        }
    }

    fn field(&self, id: FieldId) -> &str {
        self.fields.iter().find(|(f, _)| *f == id).map(|(_, v)| v.as_str()).unwrap_or("")
    }

    fn set_field(&mut self, id: FieldId, value: String) {
        if let Some(slot) = self.fields.iter_mut().find(|(f, _)| *f == id) {
            slot.1 = value;
        }
    }
}

/// Test hook: the layout the removal plans are built from, instead of a probe of the machine.
pub fn set_layout_for_test(layout: disk::DiskLayout) {
    LAYOUT.with(|c| *c.borrow_mut() = Some(LayoutSource::Fixed(layout)));
}

/// Test hook: forget a fixture layout.
pub fn clear_layout_for_test() {
    LAYOUT.with(|c| *c.borrow_mut() = None);
}

/// The disk layout: the fixture when one is set, otherwise a probe of this machine (once per sheet).
fn layout() -> disk::DiskLayout {
    if let Some(LayoutSource::Fixed(l)) = LAYOUT.with(|c| c.borrow().clone()) {
        return l;
    }
    let probed = disk::probe(&disk::SystemRunner);
    LAYOUT.with(|c| *c.borrow_mut() = Some(LayoutSource::Probed(probed.clone())));
    probed
}

/// The root the one-shot scripts and their unit are written to. `/` on a machine; the the build host harness and the tests point
/// it at a directory they can read back.
pub fn target_root() -> std::path::PathBuf {
    crate::tenv::var("SANKASI_TRANSFER_RESET_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/"))
}

thread_local! {
    /// A test's stand-in for the machine: whether the account is an administrator, and the password helper.
    static ADMIN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static VERIFIER: RefCell<Option<std::rc::Rc<dyn admin::PasswordVerifier>>> = const { RefCell::new(None) };
}

/// Test hook: answer the administrator question with `yes` instead of reading the account list.
pub fn set_administrator_for_test(yes: bool) {
    ADMIN.with(|c| c.set(Some(yes)));
}

/// Test hook: the password helper the sheet asks (a test's fake, or none: the shipped one).
pub fn set_verifier_for_test(v: impl admin::PasswordVerifier + 'static) {
    VERIFIER.with(|c| *c.borrow_mut() = Some(std::rc::Rc::new(v)));
}

fn verifier() -> std::rc::Rc<dyn admin::PasswordVerifier> {
    VERIFIER.with(|c| c.borrow().clone()).unwrap_or_else(|| std::rc::Rc::new(admin::HelperVerifier))
}

/// Whether the account using Settings is an administrator.
fn is_administrator() -> bool {
    if let Some(yes) = ADMIN.with(|c| c.get()) {
        return yes;
    }
    let users = crate::accounts::list_users();
    let me = std::env::var("USER").unwrap_or_default();
    let uid = unsafe { libc::getuid() };
    users
        .iter()
        .find(|u| u.uid == uid || (!me.is_empty() && u.username == me))
        .map(|u| u.is_admin)
        .unwrap_or(false)
}

/// The accounts an erase removes: every local account of a person (uid 1000 and above).
fn removable_users() -> Vec<String> {
    crate::accounts::list_users().into_iter().filter(|u| u.uid >= 1000).map(|u| u.username).collect()
}

/// Open the sheet of `choice`.
pub fn open(choice: Choice) {
    let mut state = SheetState::new(choice);
    let needs_word = choice == Choice::RemoveSankasi && remove::classify(&layout()) == remove::Setup::SankasiOnly;
    state.guard.open(choice, is_administrator(), needs_word);
    SHEET.with(|c| *c.borrow_mut() = Some(state));
}

/// Close the sheet, forgetting the password and the word.
pub fn close() {
    SHEET.with(|c| {
        if let Some(mut s) = c.borrow_mut().as_mut() {
            s.guard.cancel();
        }
    });
    SHEET.with(|c| *c.borrow_mut() = None);
}

/// Whether a sheet is open.
pub fn is_open() -> bool {
    SHEET.with(|c| c.borrow().is_some())
}

/// The dry-run summary of the open sheet: the reset plan, or the erase or removal plan of the probed layout.
fn summary_of(state: &SheetState) -> sankasi_transfer_reset::Summary {
    match state.choice {
        Choice::ResetAllSettings => reset::Plan::new().summary(),
        Choice::EraseAllContent => erase::Plan::new(&layout(), &removable_users()).summary(),
        Choice::RemoveSankasi => {
            let options = remove::Options { grow_windows: state.grow_windows, make_usb_installer: state.make_usb };
            remove::Plan::new(&layout(), options).summary()
        }
    }
}

/// What the sheet shows now.
pub fn sheet() -> Option<Sheet> {
    SHEET.with(|c| {
        let state = c.borrow();
        let state = state.as_ref()?;
        let summary = summary_of(state);
        let stage = state.guard.stage;
        let mut lines: Vec<(Ink, String)> = Vec::new();
        for (i, c) in summary.changes.iter().enumerate() {
            let _ = i;
            lines.push((Ink::Normal, c.clone()));
        }
        if !summary.kept.is_empty() {
            lines.push((Ink::Muted, "Kept".to_string()));
            for k in &summary.kept {
                lines.push((Ink::Muted, k.clone()));
            }
        }
        for a in &summary.after {
            lines.push((Ink::Muted, a.clone()));
        }
        // a destructive choice a standard account cannot continue: the sheet says so before the button
        if state.guard.stage == admin::Stage::Summary && state.guard.requires_administrator() && !state.guard.administrator {
            lines.push((Ink::Danger, "Only an administrator can erase or remove Sankasi.".to_string()));
        }
        lines.push((Ink::Danger, summary.warning.clone()));
        if let Some(r) = state.guard.refusal.as_deref() {
            lines.push((Ink::Danger, r.to_string()));
        }
        if let Some(a) = state.armed.as_deref() {
            lines.push((Ink::Normal, a.to_string()));
        }

        let fields = match stage {
            admin::Stage::Password => vec![Field {
                id: FieldId::Password,
                label: "Password of an administrator:".to_string(),
                value: state.field(FieldId::Password).to_string(),
                masked: true,
                enabled: true,
            }],
            admin::Stage::TypedWord => vec![Field {
                id: FieldId::Word,
                label: format!("Type {} to continue:", remove::CONFIRMATION_WORD),
                value: state.field(FieldId::Word).to_string(),
                masked: false,
                enabled: true,
            }],
            _ => Vec::new(),
        };

        let mut buttons = Vec::new();
        buttons.push(Button { label: "Cancel".to_string(), act: Act::TrCancel, danger: false, enabled: true });
        match stage {
            admin::Stage::Summary => buttons.push(Button {
                label: "Continue".to_string(),
                act: Act::TrContinue,
                danger: false,
                enabled: state.guard.cont_enabled(),
            }),
            admin::Stage::Password | admin::Stage::TypedWord => buttons.push(Button {
                label: "Continue".to_string(),
                act: Act::TrContinue,
                danger: false,
                enabled: !state.field(match stage {
                    admin::Stage::Password => FieldId::Password,
                    _ => FieldId::Word,
                })
                .is_empty(),
            }),
            admin::Stage::RedConfirm => buttons.push(Button {
                label: match state.choice {
                    Choice::ResetAllSettings => "Reset All Settings".to_string(),
                    Choice::EraseAllContent => "Erase".to_string(),
                    Choice::RemoveSankasi => "Remove Sankasi".to_string(),
                },
                act: Act::TrConfirm,
                danger: true,
                enabled: state.guard.cont_enabled(),
            }),
            admin::Stage::Closed | admin::Stage::Arming => {}
        }

        let toggles = match (state.choice, stage) {
            (Choice::RemoveSankasi, admin::Stage::Summary) => {
                let dual = remove::classify(&layout()) == remove::Setup::DualBootWindows;
                let mut t = Vec::new();
                if dual {
                    t.push((
                        format!("Grow the Windows partition into the freed space{}", if state.grow_windows { " (on)" } else { "" }),
                        state.grow_windows,
                        Act::TrGrowWindows,
                    ));
                } else {
                    t.push((
                        format!("Write a bootable USB installer for another operating system first{}",
                            if state.make_usb { " (on)" } else { "" }),
                        state.make_usb,
                        Act::TrUsbInstaller,
                    ));
                }
                t
            }
            _ => Vec::new(),
        };

        Some(Sheet {
            choice: state.choice,
            stage,
            title: summary.title.to_string(),
            lines,
            fields,
            buttons,
            toggles,
            notice: state.notice.clone().or_else(|| state.guard.refusal.clone()),
        })
    })
}

/// Continue from the sheet's current stage.
pub fn cont() -> Result<String, String> {
    SHEET.with(|c| {
        let mut borrow = c.borrow_mut();
        let state = borrow.as_mut().ok_or("no sheet is open")?;
        if state.guard.stage == admin::Stage::Password || state.guard.stage == admin::Stage::TypedWord {
            // the field is answered on its own: the sheet's Continue submits what is typed
            let id = match state.guard.stage {
                admin::Stage::Password => FieldId::Password,
                _ => FieldId::Word,
            };
            return submit_field(state, id);
        }
        state.guard.cont()?;
        Ok(format!("{}", describe_stage(state)))
    })
}

fn describe_stage(state: &SheetState) -> String {
    match state.guard.stage {
        admin::Stage::Password => "the administrator password is asked".to_string(),
        admin::Stage::TypedWord => format!("type {}", remove::CONFIRMATION_WORD),
        admin::Stage::RedConfirm => "the final confirmation".to_string(),
        _ => format!("{:?}", state.guard.stage),
    }
}

/// Answer a field: the password goes to the verifier, the word to the exact match.
fn submit_field(state: &mut SheetState, id: FieldId) -> Result<String, String> {
    let value = state.field(id).to_string();
    match id {
        FieldId::Password => {
            state.guard.submit_password(verifier().as_ref(), &value)?;
            state.set_field(FieldId::Password, String::new());
            if state.guard.stage == admin::Stage::Password {
                return Ok("the password was refused".to_string());
            }
            Ok(describe_stage(state))
        }
        FieldId::Word => {
            state.guard.submit_word(&value)?;
            if state.guard.stage == admin::Stage::TypedWord {
                return Ok("the word was refused".to_string());
            }
            Ok(describe_stage(state))
        }
    }
}

/// The final confirmation: performs the choice.
pub fn confirm() -> Result<String, String> {
    SHEET.with(|c| {
        let mut borrow = c.borrow_mut();
        let state = borrow.as_mut().ok_or("no sheet is open")?;
        state.guard.confirm()?;
        let options = remove::Options { grow_windows: state.grow_windows, make_usb_installer: state.make_usb };
        let result = match state.choice {
            Choice::ResetAllSettings => apply_reset(),
            Choice::EraseAllContent => arm_erase(),
            Choice::RemoveSankasi => arm_remove(options),
        };
        match result {
            Ok(text) => {
                state.armed = Some(text.clone());
                state.guard.stage = admin::Stage::Arming;
                Ok(text)
            }
            Err(e) => {
                // the guards were satisfied but the work failed: the sheet stays on its red confirmation and says why
                state.guard.stage = admin::Stage::RedConfirm;
                state.notice = Some(e.clone());
                Err(e)
            }
        }
    })
}

/// Type one character into a field.
pub fn type_char(id: FieldId, ch: char) {
    SHEET.with(|c| {
        if let Some(state) = c.borrow_mut().as_mut() {
            let mut value = state.field(id).to_string();
            value.push(ch);
            state.set_field(id, value);
        }
    });
}

/// One typed character: it goes to the sheet's field when a sheet is open, and to nothing otherwise. True when the
/// sheet used it (the pane's `input_text` asks before its global search does).
pub fn typing(ch: char) -> bool {
    let Some(sh) = sheet() else { return false };
    let Some(field) = sh.fields.first() else { return false };
    type_char(field.id, ch);
    true
}

/// The sheet's keys: Backspace deletes, Return continues, Escape cancels. True when the sheet used the key.
pub fn key(keycode: u32) -> bool {
    if !is_open() {
        return false;
    }
    match keycode {
        // Backspace (evdev 14 and the legacy 0xE)
        14 | 0xE => {
            if let Some(sh) = sheet() {
                if let Some(field) = sh.fields.first() {
                    backspace(field.id);
                }
            }
            true
        }
        // Return (evdev 28 and the legacy 0x24 / 0x9C) or Escape (evdev 1, legacy 0x1B)
        28 | 0x24 | 0x9C | 1 | 0x1B => {
            if keycode == 1 || keycode == 0x1B {
                close();
            } else if let Err(e) = cont() {
                // the refusal is the sheet's red line
                let _ = e;
            }
            true
        }
        _ => false,
    }
}

/// The field the sheet's keyboard goes to (the pane draws its caret there).
pub fn focus_field(id: FieldId) {
    FOCUSED.with(|c| c.set(Some(id)));
}

/// The focused field.
pub fn focused_field() -> Option<FieldId> {
    FOCUSED.with(|c| c.get())
}

thread_local! {
    static FOCUSED: std::cell::Cell<Option<FieldId>> = const { std::cell::Cell::new(None) };
}

/// Delete the last character of a field.
pub fn backspace(id: FieldId) {
    SHEET.with(|c| {
        if let Some(state) = c.borrow_mut().as_mut() {
            let mut value = state.field(id).to_string();
            value.pop();
            state.set_field(id, value);
        }
    });
}

/// Toggle "grow the Windows partition".
pub fn toggle_grow_windows() {
    SHEET.with(|c| {
        if let Some(state) = c.borrow_mut().as_mut() {
            state.grow_windows = !state.grow_windows;
        }
    });
}

/// Toggle "write a USB installer for another system first".
pub fn toggle_usb_installer() {
    SHEET.with(|c| {
        if let Some(state) = c.borrow_mut().as_mut() {
            state.make_usb = !state.make_usb;
        }
    });
}

/// "Reset All Settings": every group through the same code the per-pane buttons use.
fn apply_reset() -> Result<String, String> {
    let mut backend = SettingsBackend;
    let report = backend.run(&reset::Plan::new())?;
    Ok(report.to_text())
}

/// The groups of a reset and how the settings app performs each one.
struct SettingsBackend;

impl reset::ResetBackend for SettingsBackend {
    fn reset(&mut self, group: reset::Group) -> Result<(), String> {
        match group {
            reset::Group::KeyboardShortcuts => crate::desktop_config::reset_all_shortcuts(),
            reset::Group::PrivacyGrants => crate::consent_review::reset_all().map(|_| ()),
            reset::Group::Sound => crate::pane_reset::reset("Sound").map(|_| ()),
            reset::Group::Displays => {
                crate::desktop_config::save(&crate::desktop_config::DesktopConfig::default())?;
                clear_display_keys()
            }
            _ => crate::desktop_config::save(&crate::desktop_config::DesktopConfig::default()),
        }
    }
}

/// The per-output keys the Display pane writes beside the settings struct: they go back to "no arrangement".
fn clear_display_keys() -> Result<(), String> {
    let path = crate::desktop_config::config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if text.trim().is_empty() {
        return Ok(());
    }
    let mut json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("desktop.json: {e}"))?;
    if let Some(obj) = json.as_object_mut() {
        for key in ["output_positions", "mirrored_outputs", "primary_output", "outputs"] {
            obj.remove(key);
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// "Erase All Content and Settings": the script and its one-shot unit, armed for the next boot.
fn arm_erase() -> Result<String, String> {
    let plan = erase::Plan::new(&layout(), &removable_users());
    let lines = erase::script(&plan);
    let root = target_root();
    let armed = handoff::arm(&root, erase::SCRIPT, "Erase all content and settings (BL10074)", &lines)?;
    Ok(format!("Erase armed for the next boot: {}", armed.script.display()))
}

/// "Remove Sankasi from This Computer": the plan's script and its one-shot unit, armed for the recovery boot.
fn arm_remove(options: remove::Options) -> Result<String, String> {
    let layout = layout();
    let plan = remove::Plan::new(&layout, options);
    let lines = remove::script(&layout, &plan);
    let root = target_root();
    let armed = handoff::arm(&root, remove::SCRIPT, "Remove Sankasi from this computer (BL10074)", &lines)?;
    Ok(format!("Removal armed for the next boot: {}", armed.script.display()))
}

/// Forget everything the sheet held (a test's clean slate).
pub fn reset_for_test() {
    SHEET.with(|c| *c.borrow_mut() = None);
    FOCUSED.with(|c| c.set(None));
    clear_layout_for_test();
}