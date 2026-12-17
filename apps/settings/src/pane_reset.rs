//! BL3472: "Reset to Defaults" for one pane. BL3337 modelled the button, the confirmation dialog (360 ms, `slow`) and a 30 s undo; this is the
//! part that does the reset. Each pane lists the settings it owns and their documented defaults (docs/design/settings-defaults.md): the
//! ones kept in desktop.json are reset by ONE `desktop_config::update`, so the reset is atomic and persists across a reboot with the file;
//! Sound's live settings (PipeWire) are set after it and, if one fails, everything is put back. A reset touches only the pane's own
//! settings, never another pane's, and lists what it will change (only the settings that are not at their default already).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::bl3337_defaults_reset::{ConfirmState, UndoSnapshot, UNDO_TOAST_MS};
use crate::desktop_config::DesktopConfig;
use std::cell::RefCell;

/// Sound's documented defaults.
pub const SOUND_DEFAULT_VOLUME: u8 = 50;
pub const SOUND_DEFAULT_INPUT_VOLUME: u8 = 50;

/// One resettable setting of a pane.
#[derive(Clone)]
pub struct Setting {
    pub label: &'static str,
    pub key: &'static str,
    kind: Kind,
}

#[derive(Clone)]
enum Kind {
    /// A field of desktop.json: how to show it, and how to copy the default into it.
    Config { show: fn(&DesktopConfig) -> String, reset: fn(&mut DesktopConfig, &DesktopConfig) },
    SoundVolume,
    SoundMuted,
    SoundInputVolume,
}

macro_rules! cfg_setting {
    ($label:expr, $key:expr, $field:ident) => {
        Setting {
            label: $label,
            key: $key,
            kind: Kind::Config { show: |c| format!("{:?}", c.$field), reset: |c, d| c.$field = d.$field.clone() },
        }
    };
}

/// The settings a pane owns (empty for a pane with nothing to reset: it has no button).
pub fn settings_of(pane_label: &str) -> Vec<Setting> {
    match pane_label {
        "Mouse & Touchpad" => vec![
            cfg_setting!("Pointer speed", "pointer_speed", pointer_speed),
            cfg_setting!("Natural scrolling", "natural_scroll", natural_scroll),
            cfg_setting!("Tap to click", "tap_to_click", tap_to_click),
            cfg_setting!("Two-finger scroll", "two_finger_scroll", two_finger_scroll),
            cfg_setting!("Disable while typing", "disable_while_typing", disable_while_typing),
            cfg_setting!("Three-finger tap", "three_finger_tap", three_finger_tap),
            cfg_setting!("Double-click delay", "double_click_delay_ms", double_click_delay_ms),
            cfg_setting!("Touchpad sensitivity", "touchpad_sensitivity", touchpad_sensitivity),
        ],
        // BL9900: the Trackpad page beside it; Touchpad sensitivity stays with Mouse & Touchpad, which writes the same key.
        "Trackpad" => vec![
            cfg_setting!("Click pressure", "trackpad_click_force", trackpad_click_force),
            cfg_setting!("Force Click and haptic feedback", "trackpad_force_click_feedback", trackpad_force_click_feedback),
            cfg_setting!("Look up & data detectors", "trackpad_lookup_mode", trackpad_lookup_mode),
            cfg_setting!("Secondary click", "trackpad_secondary_click", trackpad_secondary_click),
        ],
        "Keyboard" => vec![
            cfg_setting!("Key repeat", "keyboard_repeat_enabled", keyboard_repeat_enabled),
            cfg_setting!("Repeat delay", "keyboard_repeat_delay", keyboard_repeat_delay),
            cfg_setting!("Repeat rate", "keyboard_repeat_rate", keyboard_repeat_rate),
        ],
        "Accessibility" => vec![
            cfg_setting!("Reduce transparency", "reduce_transparency", reduce_transparency),
            cfg_setting!("Increase contrast", "increased_contrast", increased_contrast),
            cfg_setting!("Reduce motion", "reduce_motion", reduce_motion),
        ],
        "Display" => vec![
            cfg_setting!("Scale", "display_scale", display_scale),
            cfg_setting!("Native mode", "native_mode", native_mode),
            cfg_setting!("Brightness", "display_brightness", display_brightness),
            cfg_setting!("Variable refresh rate", "vrr_enabled", vrr_enabled),
            cfg_setting!("Night Light", "night_light", night_light),
            cfg_setting!("Night Light schedule", "night_light_schedule", night_light_schedule),
            cfg_setting!("Night Light strength", "night_light_strength", night_light_strength),
        ],
        "Power" => vec![
            cfg_setting!("Lock after", "idle_lock_timeout_secs", idle_lock_timeout_secs),
            cfg_setting!("Turn off the screen after", "dpms_timeout_secs", dpms_timeout_secs),
            cfg_setting!("Dim after", "dim_timeout_secs", dim_timeout_secs),
            cfg_setting!("Suspend after", "suspend_timeout_secs", suspend_timeout_secs),
            cfg_setting!("Low battery warnings", "low_battery_warnings", low_battery_warnings),
            cfg_setting!("Closing the lid", "lid_close_action", lid_close_action),
            cfg_setting!("Closing the lid on power", "lid_close_action_ac", lid_close_action_ac),
            cfg_setting!("USB mouse wakes the computer", "usb_mouse_wake", usb_mouse_wake),
            cfg_setting!("Power button", "power_button_action", power_button_action),
        ],
        "Appearance" => vec![
            cfg_setting!("Appearance", "theme_mode", theme_mode),
            cfg_setting!("Accent colour", "accent_colour", accent_colour),
            cfg_setting!("Text size", "font_size", font_size),
            cfg_setting!("Interface font", "ui_font_family", ui_font_family),
            cfg_setting!("Monospace font", "monospace_font_family", monospace_font_family),
        ],
        "Notifications" => vec![cfg_setting!("Do Not Disturb", "do_not_disturb", do_not_disturb), cfg_setting!("Do Not Disturb schedule", "dnd_schedule", dnd_schedule)],
        "Privacy & Security" => vec![
            cfg_setting!("Camera in-use indicator", "camera_in_use_indicator", camera_in_use_indicator),
            cfg_setting!("Microphone in-use indicator", "mic_in_use_indicator", mic_in_use_indicator),
            cfg_setting!("Location services", "location_services", location_services),
            cfg_setting!("Diagnostic data", "diagnostic_data", diagnostic_data),
            cfg_setting!("Clipboard history", "clipboard_history", clipboard_history),
            cfg_setting!("Lock on suspend", "lock_on_suspend", lock_on_suspend),
        ],
        "Sound" => vec![
            Setting { label: "Output volume", key: "sound.output_volume", kind: Kind::SoundVolume },
            Setting { label: "Mute", key: "sound.muted", kind: Kind::SoundMuted },
            Setting { label: "Input volume", key: "sound.input_volume", kind: Kind::SoundInputVolume },
        ],
        _ => Vec::new(),
    }
}

/// Whether the pane has a "Reset to Defaults" button.
pub fn has_reset(pane_label: &str) -> bool {
    !settings_of(pane_label).is_empty()
}

/// A setting that differs from its default: what the confirmation dialog lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub label: &'static str,
    pub key: &'static str,
    pub current: String,
    pub default: String,
}

fn sound_now() -> (u8, bool, u8) {
    let s = crate::sound::get_state();
    (s.volume_percent, s.muted, s.input_level)
}

/// The settings of `pane_label` that are not at their default.
pub fn pending(pane_label: &str) -> Vec<Changed> {
    let cfg = crate::desktop_config::load();
    let defaults = DesktopConfig::default();
    let (vol, muted, input) = sound_now();
    settings_of(pane_label)
        .into_iter()
        .filter_map(|s| {
            let (current, default) = match &s.kind {
                Kind::Config { show, .. } => (show(&cfg), show(&defaults)),
                Kind::SoundVolume => (format!("{vol}%"), format!("{SOUND_DEFAULT_VOLUME}%")),
                Kind::SoundMuted => (muted.to_string(), "false".into()),
                Kind::SoundInputVolume => (format!("{input}%"), format!("{SOUND_DEFAULT_INPUT_VOLUME}%")),
            };
            (current != default).then_some(Changed { label: s.label, key: s.key, current, default })
        })
        .collect()
}

/// What `undo` needs to put the pane back as it was.
#[derive(Clone)]
pub struct ResetUndo {
    pub pane: String,
    config_before: DesktopConfig,
    sound_before: Option<(u8, bool, u8)>,
    config_keys: Vec<&'static str>,
    sound_touched: bool,
    /// BL3337's 30 s window and the keys and values it names.
    pub window: UndoSnapshot,
    pub changed: Vec<Changed>,
}

fn set_muted(want: bool) -> Result<(), String> {
    let now = crate::sound::get_state().muted;
    if now != want {
        crate::sound::toggle_mute().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn apply_sound(vol: u8, muted: bool, input: u8) -> Result<(), String> {
    crate::sound::set_volume(vol).map_err(|e| e.to_string())?;
    set_muted(muted)?;
    crate::sound::set_input_volume(input).map_err(|e| e.to_string())
}

/// Reset the pane. The desktop.json settings are one atomic write; Sound's are applied after it and, if one fails, all is put back and the
/// error returned.
pub fn reset(pane_label: &str) -> Result<ResetUndo, String> {
    let settings = settings_of(pane_label);
    if settings.is_empty() {
        return Err(format!("{pane_label} has nothing to reset"));
    }
    let changed = pending(pane_label);
    let config_before = crate::desktop_config::load();
    let defaults = DesktopConfig::default();
    let config_settings: Vec<&Setting> = settings.iter().filter(|s| matches!(s.kind, Kind::Config { .. })).collect();
    let sound_settings = settings.iter().any(|s| !matches!(s.kind, Kind::Config { .. }));
    let sound_before = sound_settings.then(sound_now);
    if !config_settings.is_empty() {
        crate::desktop_config::update(|c| {
            for s in &config_settings {
                if let Kind::Config { reset, .. } = &s.kind {
                    reset(c, &defaults);
                }
            }
        })?;
    }
    if sound_settings {
        if let Err(e) = apply_sound(SOUND_DEFAULT_VOLUME, false, SOUND_DEFAULT_INPUT_VOLUME) {
            // all or nothing: the file and the sound as they were
            if !config_settings.is_empty() {
                let _ = crate::desktop_config::save(&config_before);
            }
            if let Some((v, m, i)) = sound_before {
                let _ = apply_sound(v, m, i);
            }
            return Err(format!("Could not reset {pane_label}: {e}"));
        }
    }
    let window = UndoSnapshot { previous_values: changed.iter().map(|c| (c.key.to_string(), c.current.clone())).collect(), remaining_ms: UNDO_TOAST_MS };
    Ok(ResetUndo {
        pane: pane_label.to_string(),
        config_before,
        sound_before,
        config_keys: config_settings.iter().map(|s| s.key).collect(),
        sound_touched: sound_settings,
        window,
        changed,
    })
}

/// Put the pane back as it was before the reset (the 30 s undo; kept in memory only).
pub fn undo(u: &ResetUndo) -> Result<(), String> {
    if !u.window.is_active() {
        return Err("The undo window has closed".into());
    }
    if !u.config_keys.is_empty() {
        // only this pane's keys: another pane's change made since is kept
        let before = u.config_before.clone();
        let settings = settings_of(&u.pane);
        crate::desktop_config::update(|c| {
            for s in settings.iter() {
                if let Kind::Config { reset, .. } = &s.kind {
                    reset(c, &before);
                }
            }
        })?;
    }
    if u.sound_touched {
        if let Some((v, m, i)) = u.sound_before {
            apply_sound(v, m, i)?;
        }
    }
    Ok(())
}

// ---- the pane's reset flow: the button, the dialog, the undo --------------------------------------------------------------------

#[derive(Default)]
struct Flow {
    pane: Option<String>,
    confirm: Option<ConfirmState>,
    listed: Vec<Changed>,
    undo: Option<ResetUndo>,
    last: Option<String>,
}

thread_local! {
    static FLOW: RefCell<Flow> = RefCell::new(Flow::default());
}

/// The "Reset to Defaults" button was pressed: open the confirmation listing what would change. A pane with nothing to change says so.
pub fn request(pane_label: &str) -> Result<String, String> {
    if !has_reset(pane_label) {
        return Err(format!("{pane_label} has no settings to reset"));
    }
    let listed = pending(pane_label);
    FLOW.with(|f| {
        let mut f = f.borrow_mut();
        f.pane = Some(pane_label.to_string());
        f.listed = listed.clone();
        f.confirm = Some(ConfirmState::Opening { elapsed_ms: 0 });
    });
    Ok(format!("reset {pane_label}: {} settings to confirm", listed.len()))
}

pub fn cancel() -> String {
    FLOW.with(|f| {
        let mut f = f.borrow_mut();
        f.confirm = None;
        f.listed.clear();
    });
    "reset cancelled".into()
}

/// The confirmation was accepted: reset, and keep the undo.
pub fn confirm() -> Result<String, String> {
    let pane = FLOW.with(|f| f.borrow().pane.clone()).ok_or("Nothing to confirm")?;
    let open = FLOW.with(|f| f.borrow().confirm.is_some());
    if !open {
        return Err("Nothing to confirm".into());
    }
    let u = reset(&pane)?;
    let message = crate::bl3337_defaults_reset::undo_toast_message(u.changed.len());
    FLOW.with(|f| {
        let mut f = f.borrow_mut();
        f.confirm = None;
        f.listed.clear();
        f.undo = Some(u);
        f.last = Some(message.clone());
    });
    Ok(message)
}

/// The Undo of the toast.
pub fn undo_last() -> Result<String, String> {
    let u = FLOW.with(|f| f.borrow_mut().undo.take()).ok_or("Nothing to undo")?;
    undo(&u)?;
    FLOW.with(|f| f.borrow_mut().last = None);
    Ok(format!("{} restored", u.pane))
}

/// The dialog's state, what it lists and the pane it is for.
pub fn dialog() -> Option<(String, ConfirmState, Vec<Changed>)> {
    FLOW.with(|f| {
        let f = f.borrow();
        Some((f.pane.clone()?, f.confirm?, f.listed.clone()))
    })
}

/// Advance the dialog's entry and the undo window by `delta_ms`; true while either is moving.
pub fn tick(delta_ms: u64) -> bool {
    FLOW.with(|f| {
        let mut f = f.borrow_mut();
        let mut moving = false;
        if let Some(c) = f.confirm.as_mut() {
            moving |= c.tick(delta_ms);
        }
        if let Some(u) = f.undo.as_mut() {
            if !u.window.tick(delta_ms) {
                f.undo = None;
                f.last = None;
            } else {
                moving = true;
            }
        }
        moving
    })
}

/// The toast's text and whether Undo is still on offer.
pub fn toast() -> Option<(String, bool)> {
    FLOW.with(|f| {
        let f = f.borrow();
        Some((f.last.clone()?, f.undo.is_some()))
    })
}

/// BL3472 (spec 3.3): the undo toast's label, while its undo is on offer.
pub fn toast_label() -> Option<String> {
    FLOW.with(|f| f.borrow().undo.as_ref().map(|u| format!("{} reset to defaults", u.pane)))
}

/// The pointer is on the toast: its 30 s start again.
pub fn hold() {
    FLOW.with(|f| {
        if let Some(u) = f.borrow_mut().undo.as_mut() {
            u.window.remaining_ms = UNDO_TOAST_MS;
        }
    });
}

#[cfg(test)]
pub fn reset_flow_for_test() {
    FLOW.with(|f| *f.borrow_mut() = Flow::default());
}

#[cfg(test)]
#[path = "bl3472_tests.rs"]
mod bl3472_tests;
