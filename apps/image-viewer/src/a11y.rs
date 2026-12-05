//! BL3282: the Image Viewer's accessibility tree: the controls the last frame drew, each with a spoken name (the arrows, the info button, the zoom
//! controls, the delete confirmation and the undo toast), and a press or focus request from assistive technology.

use crate::ui::ViewerUi;
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

impl ViewerUi {
    pub fn a11y_name(&self, id: &str) -> Option<(Role, String)> {
        Some(match id {
            "nav:prev" => (Role::Button, "Previous picture".into()),
            "nav:next" => (Role::Button, "Next picture".into()),
            "info" => (Role::Button, "Picture information".into()),
            "zoom:out" => (Role::Button, "Zoom out".into()),
            "zoom:in" => (Role::Button, "Zoom in".into()),
            "zoom:fit" => (Role::Button, "Fit to window".into()),
            "zoom:one" => (Role::Button, "Actual size, 100 percent".into()),
            "open" => (Role::Button, "Open a picture".into()),
            "trash" => (Role::Button, "Move picture to the bin".into()),
            "dialog:confirm" => (Role::Button, "Move to the bin".into()),
            "dialog:cancel" => (Role::Button, "Cancel".into()),
            "toast:undo" => (Role::Button, "Undo move to the bin".into()),
            "print" => (Role::Button, "Print".into()),
            "import" => (Role::Button, "Import pictures".into()),
            _ => return None,
        })
    }

    pub fn a11y_tree(&self) -> Tree {
        let mut nodes = Vec::new();
        for (r, id) in self.hits.0.iter() {
            let Some((role, name)) = self.a11y_name(id) else { continue };
            nodes.push(Node { key: id.clone(), role, name, bounds: sankasi_toolkit::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }, enabled: true, focused: self.focus.as_deref() == Some(id.as_str()), parent: None, selected: false, text: None, value: None });
        }
        Tree::new("sankasi-image-viewer", "Image Viewer", nodes)
    }

    pub fn a11y_request(&mut self, req: Request, now_ms: u64) -> bool {
        match req {
            Request::Activate(k) => self.act(&k, now_ms),
            Request::Focus(k) => {
                self.focus = Some(k);
                true
            }
            _ => false,
        }
    }
}
