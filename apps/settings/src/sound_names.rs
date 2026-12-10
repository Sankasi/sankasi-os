//! BL1734: friendly role names for sound devices. The row leads with what the device is for ("Speakers",
//! "Headphones", "HDMI display", "Microphone"), worked out from the node's form factor, bus and port type; the raw
//! PipeWire description follows as secondary text and as the tooltip. A name the user set is never replaced.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::sound::SoundDirection;
use std::collections::HashMap;

/// What PipeWire says about a node (from `wpctl inspect <id>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    pub node_name: Option<String>,
    pub form_factor: Option<String>,
    pub bus: Option<String>,
    pub port_type: Option<String>,
    pub profile: Option<String>,
}

/// Parse `wpctl inspect` output: lines such as `  * device.form-factor = "headset"`.
pub fn parse_inspect(text: &str) -> Hints {
    let mut h = Hints::default();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('*').trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().replace('-', "_");
        let val = v.trim().trim_matches('"').to_string();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "node.name" => h.node_name = Some(val),
            "device.form_factor" => h.form_factor = Some(val.to_lowercase()),
            "device.bus" => h.bus = Some(val.to_lowercase()),
            "port.type" | "api.alsa.path" | "device.port.type" => h.port_type = Some(val.to_lowercase()),
            "device.profile.name" | "api.alsa.pcm.id" => h.profile = Some(val.to_lowercase()),
            _ => {}
        }
    }
    h
}

/// The role of a device: its job, not its hardware.
pub fn role_name(description: &str, h: &Hints, direction: &SoundDirection) -> &'static str {
    if *direction == SoundDirection::Input {
        return "Microphone";
    }
    let d = description.to_lowercase();
    let node = h.node_name.as_deref().unwrap_or("").to_lowercase();
    let port = h.port_type.as_deref().unwrap_or("");
    let profile = h.profile.as_deref().unwrap_or("");
    let ff = h.form_factor.as_deref().unwrap_or("");
    let hdmi = |s: &str| s.contains("hdmi") || s.contains("displayport") || s.contains("display-port");
    if hdmi(&d) || hdmi(&node) || hdmi(port) || hdmi(profile) {
        return "HDMI display";
    }
    if matches!(ff, "headphone" | "headset" | "hands-free" | "handset") || d.contains("headphone") || d.contains("headset") || node.contains("headset") {
        return "Headphones";
    }
    "Speakers"
}

/// How a device row reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The name shown first: the user's own name when they set one, else the role.
    pub primary: String,
    /// The raw PipeWire description, shown after the name (absent when it would repeat it).
    pub secondary: Option<String>,
    /// Hover text: the raw description and node name.
    pub tooltip: String,
    pub user_set: bool,
}

/// Names the user gave devices, keyed by node name (else description). Kept in `sound-device-names.json`.
#[derive(Clone, Debug, Default)]
pub struct UserNames(HashMap<String, String>);

fn names_path() -> std::path::PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| crate::tenv::var("HOME").map(|h| std::path::PathBuf::from(h).join(".config")).unwrap_or_else(|_| "/tmp".into()));
    base.join("sankasi").join("sound-device-names.json")
}

impl UserNames {
    pub fn load() -> UserNames {
        let map = std::fs::read_to_string(names_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        UserNames(map)
    }

    pub fn set(key: &str, name: &str) -> Result<(), String> {
        let mut all = UserNames::load();
        if name.trim().is_empty() {
            all.0.remove(key);
        } else {
            all.0.insert(key.to_string(), name.trim().to_string());
        }
        let path = names_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&all.0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(|s| s.as_str())
    }
}

pub fn key_of(description: &str, h: &Hints) -> String {
    h.node_name.clone().unwrap_or_else(|| description.to_string())
}

pub fn label(description: &str, h: &Hints, direction: &SoundDirection, names: &UserNames) -> Label {
    let key = key_of(description, h);
    let user = names.get(&key).map(|s| s.to_string());
    let primary = user.clone().unwrap_or_else(|| role_name(description, h, direction).to_string());
    // BL3703 / BL649: apply friendly_device_name to the raw PipeWire/ALSA description so the
    // Sound pane shows "Pci 0000 00 1f 3 Analog Stereo (alsa_output.pci-…)" instead of the bare
    // ALSA node id. The helper already strips status fragments and collapses separators.
    let friendly = crate::panels::friendly_device_name(description);
    let secondary = if primary == friendly { None } else { Some(friendly.clone()) };
    let tooltip = match &h.node_name {
        Some(n) => format!("{friendly} ({n})"),
        None => friendly,
    };
    Label { primary, secondary, tooltip, user_set: user.is_some() }
}

thread_local! {
    static HINTS: std::cell::RefCell<HashMap<(String, String), Hints>> = std::cell::RefCell::new(HashMap::new());
}

/// Hints for a device, asked of PipeWire once per (id, description) and then remembered; none when wpctl cannot say.
pub fn hints_for(id: &str, description: &str) -> Hints {
    let key = (id.to_string(), description.to_string());
    if let Some(h) = HINTS.with(|c| c.borrow().get(&key).cloned()) {
        return h;
    }
    let h = crate::service_cli::command("wpctl")
        .args(["inspect", id])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_inspect(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    HINTS.with(|c| c.borrow_mut().insert(key, h.clone()));
    h
}

/// The label of a device as the Sound pane shows it.
pub fn label_for(id: &str, description: &str, direction: &SoundDirection) -> Label {
    label(description, &hints_for(id, description), direction, &UserNames::load())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANALOG: &str = "id 52, type PipeWire:Interface:Node\n    node.description = \"Built-in Audio Analog Stereo\"\n  * node.name = \"alsa_output.pci-0000_00_1f.3.analog-stereo\"\n    device.form-factor = \"internal\"\n    device.bus = \"pci\"\n";
    const HDMI: &str = "  * node.name = \"alsa_output.pci-0000_01_00.1.hdmi-stereo\"\n    device.form-factor = \"internal\"\n    device.profile.name = \"hdmi-stereo\"\n    device.bus = \"pci\"\n";
    const USB_OUT: &str = "  * node.name = \"alsa_output.usb-Logitech_G435.analog-stereo\"\n    device.form-factor = \"headset\"\n    device.bus = \"usb\"\n";
    const USB_IN: &str = "  * node.name = \"alsa_input.usb-Logitech_G435.mono-fallback\"\n    device.form-factor = \"headset\"\n    device.bus = \"usb\"\n";

    #[test]
    fn analog_hdmi_and_usb_headset_get_role_names_with_the_friendly_description_second() {
        // BL3703: secondary text and tooltip now run through friendly_device_name so the
        // Sound pane never shows bare ALSA node ids to the user.
        let none = UserNames::default();
        let a = label("Built-in Audio Analog Stereo", &parse_inspect(ANALOG), &SoundDirection::Output, &none);
        assert_eq!(a.primary, "Speakers");
        // "Built-in Audio Analog Stereo" has no alsa_ prefix, so friendly == raw.
        assert_eq!(a.secondary.as_deref(), Some("Built-in Audio Analog Stereo"));
        assert!(a.tooltip.contains("Built-in Audio Analog Stereo") && a.tooltip.contains("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        let h = label("TU106 High Definition Audio Controller Digital Stereo (HDMI)", &parse_inspect(HDMI), &SoundDirection::Output, &none);
        assert_eq!(h.primary, "HDMI display");
        assert_eq!(h.secondary.as_deref(), Some("TU106 High Definition Audio Controller Digital Stereo (HDMI)"));
        let o = label("G435 Wireless Gaming Headset Analog Stereo", &parse_inspect(USB_OUT), &SoundDirection::Output, &none);
        assert_eq!(o.primary, "Headphones");
        let i = label("G435 Wireless Gaming Headset Mono", &parse_inspect(USB_IN), &SoundDirection::Input, &none);
        assert_eq!(i.primary, "Microphone");
        assert!(i.secondary.is_some());
    }

    /// BL3703: an ALSA-style node description is rendered in friendly form; the leading
    /// human-readable words come first and the raw node id (when preserved) is parenthesised.
    #[test]
    fn bl3703_alsa_node_description_is_shown_in_friendly_form() {
        let none = UserNames::default();
        let h = Hints {
            node_name: Some("alsa_output.pci-0000_00_1f.3.analog-stereo".into()),
            ..Hints::default()
        };
        let l = label("alsa_output.pci-0000_00_1f.3.analog-stereo", &h, &SoundDirection::Output, &none);
        assert_eq!(l.primary, "Speakers");
        let sec = l.secondary.expect("secondary must be present when primary != friendly");
        // friendly_device_name returns "Friendly (raw)" when it strips a prefix, so the
        // secondary starts with the capitalised hardware words and only then carries the
        // raw node id in parentheses. The user-facing portion must not begin with "alsa_".
        assert!(!sec.starts_with("alsa_"), "secondary must lead with the friendly form: {sec}");
        assert!(sec.contains("Pci"), "secondary must be the friendly form: {sec}");
        assert!(l.tooltip.contains("Pci"), "tooltip must use the friendly form: {}", l.tooltip);
        assert!(l.tooltip.contains("alsa_output.pci-0000_00_1f.3.analog-stereo"), "tooltip must still carry the node name");
    }

    #[test]
    fn a_name_the_user_set_survives_a_refresh_and_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        let h = parse_inspect(USB_OUT);
        UserNames::set(&key_of("G435 Wireless Gaming Headset Analog Stereo", &h), "Desk headset").unwrap();
        // a refresh re-reads the devices and the saved names
        for _ in 0..2 {
            let l = label("G435 Wireless Gaming Headset Analog Stereo", &h, &SoundDirection::Output, &UserNames::load());
            assert_eq!(l.primary, "Desk headset");
            assert!(l.user_set);
            // BL3703: secondary runs through friendly_device_name; this description has no
            // alsa_ prefix so the friendly form equals the raw description.
            assert_eq!(l.secondary.as_deref(), Some("G435 Wireless Gaming Headset Analog Stereo"));
        }
        // other devices keep their role names
        let other = label("Built-in Audio Analog Stereo", &parse_inspect(ANALOG), &SoundDirection::Output, &UserNames::load());
        assert_eq!((other.primary.as_str(), other.user_set), ("Speakers", false));
    }

    #[test]
    fn without_wpctl_hints_the_description_still_gives_a_role() {
        let h = Hints::default();
        let n = UserNames::default();
        assert_eq!(label("HDMI / DisplayPort Digital Stereo", &h, &SoundDirection::Output, &n).primary, "HDMI display");
        assert_eq!(label("USB Headphones Analog Stereo", &h, &SoundDirection::Output, &n).primary, "Headphones");
        assert_eq!(label("Anything", &h, &SoundDirection::Input, &n).primary, "Microphone");
    }
}
