//! BL3282: the Camera's accessibility tree (AT-SPI through `sankasi-a11y`): every control that was drawn is a node with a spoken name; the icon-only ones
//! (the shutter, the gear, the mirror and microphone toggles, the thumbnail) say what they do, and the microphone says exactly what its tooltip says.

use super::*;
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

impl CameraUi {
    /// The role and spoken name of a control (a hit id).
    pub fn a11y_name(&self, id: &str) -> Option<(Role, String)> {
        let on = |b: bool| if b { "on" } else { "off" };
        Some(match id {
            "shutter" => (Role::Button, if self.mode == Mode::Video { "Start recording".into() } else { "Take photo".into() }),
            "stop" => (Role::Button, "Stop recording".into()),
            "seg:photo" => (Role::RadioButton, "Photo".into()),
            "seg:video" => (Role::RadioButton, "Video".into()),
            "mirror" => (Role::Button, format!("Mirror preview, {}", on(self.mirror.should_mirror_preview()))),
            "gear" => (Role::Button, "Camera settings".into()),
            // the microphone's name is its tooltip
            "mute" => (Role::Button, self.mute_state().tooltip().to_string()),
            "thumb" => (Role::Button, "Last capture, open in Image Viewer".into()),
            "settings" => (Role::Button, "Open Settings".into()),
            "check_again" => (Role::Button, "Check Again".into()),
            "res" => (Role::ComboBox, format!("Resolution, {}", self.camera.as_ref().map(|c| c.resolution()).filter(|m| m.0 > 0).map(sheet::mode_label).unwrap_or_default())),
            "set:grid" => (Role::Switch, format!("Grid overlay, {}", on(self.show_grid))),
            "set:sound" => (Role::Switch, format!("Capture sound, {}", on(self.sound.is_enabled()))),
            "set:mirror" => (Role::Switch, format!("Mirror front camera, {}", on(self.mirror.should_mirror_preview()))),
            "set:save" => (Role::Button, format!("Save location, {}", sheet::shown_path(&self.pictures))),
            "sheet" => return None,
            t if t.starts_with("set:timer:") => {
                let i: usize = t["set:timer:".len()..].parse().unwrap_or(0);
                let label = ["Off", "3 seconds", "10 seconds"].get(i).copied().unwrap_or("Off");
                (Role::RadioButton, format!("Self-timer {label}"))
            }
            _ => return None,
        })
    }

    /// The controls of the last frame as an accessibility tree.
    pub fn a11y_tree(&self) -> Tree {
        let mut nodes = Vec::new();
        for (r, id) in self.hits.0.iter() {
            let Some((role, name)) = self.a11y_name(id) else { continue };
            let selected = match id.as_str() {
                "seg:photo" => self.mode == Mode::Photo,
                "seg:video" => self.mode == Mode::Video,
                t if t.starts_with("set:timer:") => self.timer_index() == t["set:timer:".len()..].parse::<usize>().unwrap_or(9),
                _ => false,
            };
            nodes.push(Node { key: id.clone(), role, name, bounds: sankasi_toolkit::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true, focused: self.focus.as_deref() == Some(id.as_str()), parent: None, selected, text: None, value: None });
        }
        Tree::new("sankasi-camera", "Camera", nodes)
    }

    /// What assistive technology asked for: a press is the click; a focus request moves the ring.
    pub fn a11y_request(&mut self, req: Request) -> bool {
        match req {
            Request::Activate(k) => self.act(&k),
            Request::Focus(k) => {
                self.focus = Some(k);
                true
            }
            _ => false,
        }
    }
}
