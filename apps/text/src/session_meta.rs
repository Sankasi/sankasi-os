//! BL3493: what the editor remembers about a file between runs, in `$XDG_STATE_HOME/sankasi/text-editor/session.json`: whether soft wrap
//! was on for it.

use std::path::{Path, PathBuf};

pub fn state_file() -> Option<PathBuf> {
    crate::recent::state_file().map(|f| f.with_file_name("session.json"))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    wrap: std::collections::BTreeMap<String, bool>,
    file: Option<PathBuf>,
}

impl Session {
    pub fn load(file: Option<PathBuf>) -> Session {
        let wrap = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["wrap"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_bool()?))).collect()))
            .unwrap_or_default();
        Session { wrap, file }
    }

    pub fn wrap_for(&self, path: &Path) -> bool {
        self.wrap.get(&path.display().to_string()).copied().unwrap_or(false)
    }

    pub fn set_wrap(&mut self, path: &Path, on: bool) {
        if on {
            self.wrap.insert(path.display().to_string(), true);
        } else {
            self.wrap.remove(&path.display().to_string());
        }
        let Some(f) = &self.file else { return };
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = f.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::json!({ "wrap": self.wrap }).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, f);
        }
    }
}
