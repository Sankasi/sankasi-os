//! `org.freedesktop.impl.portal.FileChooser`: OpenFile, SaveFile and SaveFiles show Sankasi's own file dialog, which is
//! Files started in its picker mode (`sankasi-files --pick ...`, so the dialog has Files' views, sidebar and search). The
//! backend starts the dialog, waits, and reads the person's answer from a result file the dialog writes before it exits:
//! `{"uris": ["file:///..."], "current_filter": n}`. An exit without a result file, or an empty list, is Cancel. If the app
//! closes the request first, the dialog process is killed with it.
//!
//! The command is `SANKASI_PORTAL_PICKER` (a path; tests use a script) or `sankasi-files` with `--pick`.
use crate::request::{self, RESPONSE_CANCELLED, RESPONSE_OK, RESPONSE_OTHER};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::interface;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub struct FileChooserImpl {
    pub(crate) picker: Option<PathBuf>,
    /// BL2500: `$XDG_STATE_HOME/sankasi-portals` (None: nothing is remembered)
    pub(crate) state_dir: Option<PathBuf>,
}

static STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(Ok(v)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `$XDG_STATE_HOME/sankasi-portals`, or `~/.local/state/sankasi-portals`.
pub fn default_state_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("sankasi-portals"))
}

/// BL2500: the folder last used by `app_id` (a key of its own: one app never sees another's). `None` for a host app without an id, or when
/// nothing is stored or the folder is gone.
pub fn last_folder(state_dir: &std::path::Path, app_id: &str) -> Option<String> {
    if app_id.is_empty() {
        return None;
    }
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(state_dir.join("file-chooser.json")).ok()?).ok()?;
    let d = v.get(app_id)?.as_str()?.to_string();
    std::path::Path::new(&d).is_dir().then_some(d)
}

/// BL2500: remember `folder` for `app_id` (written whole to a temporary file and renamed, so a crash never leaves half a file).
pub fn remember_folder(state_dir: &std::path::Path, app_id: &str, folder: &str) {
    if app_id.is_empty() || folder.is_empty() {
        return;
    }
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let file = state_dir.join("file-chooser.json");
    let mut m: serde_json::Map<String, serde_json::Value> =
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    m.insert(app_id.to_string(), serde_json::Value::String(folder.to_string()));
    let _ = std::fs::create_dir_all(state_dir);
    let tmp = state_dir.join("file-chooser.json.tmp");
    if std::fs::write(&tmp, serde_json::Value::Object(m).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
}

/// The folder an answer was in: the folder itself when a folder was chosen, else the first file's parent.
fn answer_folder(mode: &str, uris: &[String]) -> Option<String> {
    let first = percent_decode(uris.first()?.strip_prefix("file://")?);
    let p = std::path::Path::new(&first);
    if mode == "open-folder" { Some(first.clone()) } else { p.parent().map(|d| d.to_string_lossy().into_owned()) }
}

/// What the dialog is asked: one JSON object on the `--request` argument.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct PickRequest {
    /// "open" | "save" | "save-files"
    pub mode: String,
    pub app_id: String,
    pub parent_window: String,
    pub title: String,
    pub multiple: bool,
    pub directory: bool,
    pub modal: bool,
    pub accept_label: String,
    pub current_name: String,
    pub current_folder: String,
    pub current_file: String,
    /// (name, [(kind 0 glob / 1 mime, pattern)])
    pub filters: Vec<(String, Vec<(u32, String)>)>,
    pub current_filter: Option<(String, Vec<(u32, String)>)>,
    /// for SaveFiles: the file names to write into the chosen folder
    pub files: Vec<String>,
    /// BL2501: the app's `open_mode` hint, "read-only" or "read-write" (default)
    pub open_mode: String,
}

fn bool_opt(o: &HashMap<String, OwnedValue>, k: &str) -> bool {
    matches!(o.get(k).map(|v| &**v), Some(Value::Bool(true)))
}

fn str_opt(o: &HashMap<String, OwnedValue>, k: &str) -> String {
    match o.get(k).map(|v| &**v) {
        Some(Value::Str(s)) => s.to_string(),
        _ => String::new(),
    }
}

/// A path option sent as a NUL-terminated byte array (`ay`).
fn path_opt(o: &HashMap<String, OwnedValue>, k: &str) -> String {
    match o.get(k).map(|v| &**v) {
        Some(Value::Array(a)) => {
            let bytes: Vec<u8> = a.iter().filter_map(|b| if let Value::U8(b) = b { Some(*b) } else { None }).collect();
            String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or(&[])).to_string()
        }
        _ => String::new(),
    }
}

fn filter_of(v: &Value<'_>) -> Option<(String, Vec<(u32, String)>)> {
    let Value::Structure(st) = v else { return None };
    let f = st.fields();
    let Value::Str(name) = f.first()? else { return None };
    let Value::Array(items) = f.get(1)? else { return None };
    let mut pats = vec![];
    for it in items.iter() {
        if let Value::Structure(p) = it {
            if let (Some(Value::U32(k)), Some(Value::Str(s))) = (p.fields().first(), p.fields().get(1)) {
                pats.push((*k, s.to_string()));
            }
        }
    }
    Some((name.to_string(), pats))
}

pub fn request_of(mode: &str, app_id: &str, parent: &str, title: &str, o: &HashMap<String, OwnedValue>) -> PickRequest {
    let mut r = PickRequest {
        mode: mode.into(),
        app_id: app_id.into(),
        parent_window: parent.into(),
        title: title.into(),
        multiple: bool_opt(o, "multiple"),
        directory: bool_opt(o, "directory"),
        modal: o.get("modal").map(|v| !matches!(&**v, Value::Bool(false))).unwrap_or(true),
        accept_label: str_opt(o, "accept_label"),
        current_name: str_opt(o, "current_name"),
        current_folder: path_opt(o, "current_folder"),
        current_file: path_opt(o, "current_file"),
        open_mode: str_opt(o, "open_mode"),
        ..Default::default()
    };
    if let Some(Value::Array(fs)) = o.get("filters").map(|v| &**v) {
        r.filters = fs.iter().filter_map(filter_of).collect();
    }
    if let Some(v) = o.get("current_filter") {
        r.current_filter = filter_of(v);
    }
    if let Some(Value::Array(a)) = o.get("files").map(|v| &**v) {
        r.files = a
            .iter()
            .filter_map(|b| match b {
                Value::Array(bytes) => {
                    let bs: Vec<u8> = bytes.iter().filter_map(|x| if let Value::U8(x) = x { Some(*x) } else { None }).collect();
                    Some(String::from_utf8_lossy(bs.split(|b| *b == 0).next().unwrap_or(&[])).to_string())
                }
                _ => None,
            })
            .collect();
    }
    r
}

/// The answer a dialog wrote.
#[derive(Debug, PartialEq)]
pub struct Answer {
    pub uris: Vec<String>,
    pub current_filter: Option<u32>,
    /// BL2501: the person granted read-only access although the app asked to save (the dialog writes `"read_only": true`)
    pub read_only: bool,
}

pub fn answer_of(text: &str) -> Option<Answer> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let uris: Vec<String> = v.get("uris")?.as_array()?.iter().filter_map(|u| u.as_str().map(String::from)).filter(|u| u.starts_with("file://")).collect();
    if uris.is_empty() {
        return None;
    }
    Some(Answer { uris, current_filter: v.get("current_filter").and_then(|f| f.as_u64()).map(|f| f as u32), read_only: v.get("read_only").and_then(|f| f.as_bool()).unwrap_or(false) })
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn result_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("sankasi-portal-{}-{}.json", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)))
}

impl FileChooserImpl {
    /// Show the dialog and return the person's answer (None: cancelled, or no dialog could be started).
    pub async fn ask(&self, req: &PickRequest) -> Result<Option<Answer>, String> {
        let out = result_path();
        let _ = std::fs::remove_file(&out);
        let mut cmd = match &self.picker {
            Some(p) => tokio::process::Command::new(p),
            None => {
                let mut c = tokio::process::Command::new("sankasi-files");
                c.arg("--pick");
                c
            }
        };
        cmd.arg("--request").arg(serde_json::to_string(req).map_err(|e| e.to_string())?).arg("--result").arg(&out).kill_on_drop(true);
        let status = cmd.status().await.map_err(|e| format!("the file dialog could not be started: {e}"))?;
        let text = std::fs::read_to_string(&out).ok();
        let _ = std::fs::remove_file(&out);
        if !status.success() {
            return Ok(None);
        }
        Ok(text.as_deref().and_then(answer_of))
    }

    async fn respond(
        &self,
        server: &ObjectServer,
        handle: &ObjectPath<'_>,
        mut req: PickRequest,
    ) -> (u32, HashMap<String, OwnedValue>) {
        // BL2500: an app that names no folder gets the one it used last time
        if let Some(d) = &self.state_dir {
            if req.current_folder.is_empty() && req.current_file.is_empty() {
                if let Some(f) = last_folder(d, &req.app_id) {
                    req.current_folder = f;
                }
            }
        }
        let work = async { self.ask(&req).await };
        match request::run(server, handle, work).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Err(e)) => {
                log::warn!("FileChooser: {e}");
                (RESPONSE_OTHER, HashMap::new())
            }
            Some(Ok(None)) => (RESPONSE_CANCELLED, HashMap::new()),
            Some(Ok(Some(a))) => {
                if let (Some(d), Some(f)) = (&self.state_dir, answer_folder(&req.mode, &a.uris)) {
                    remember_folder(d, &req.app_id, &f);
                }
                let mut r: HashMap<String, OwnedValue> = HashMap::new();
                r.insert("uris".into(), OwnedValue::try_from(Value::from(a.uris)).unwrap());
                r.insert("writable".into(), OwnedValue::try_from(Value::from(!a.read_only)).unwrap());
                if let Some(f) = a.current_filter {
                    if let Some(cf) = req.filters.get(f as usize) {
                        let pats: Vec<(u32, &str)> = cf.1.iter().map(|(k, p)| (*k, p.as_str())).collect();
                        r.insert("current_filter".into(), OwnedValue::try_from(Value::from((cf.0.as_str(), pats))).unwrap());
                    }
                }
                (RESPONSE_OK, r)
            }
        }
    }
}

#[interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooserImpl {
    async fn open_file(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let mode = if bool_opt(&options, "directory") { "open-folder" } else { "open" };
        self.respond(server, &handle, request_of(mode, &app_id, &parent_window, &title, &options)).await
    }

    async fn save_file(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.respond(server, &handle, request_of("save", &app_id, &parent_window, &title, &options)).await
    }

    async fn save_files(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.respond(server, &handle, request_of("save-files", &app_id, &parent_window, &title, &options)).await
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_answer_is_read_and_an_empty_one_is_cancel() {
        let a = answer_of(r#"{"uris":["file:///home/a/x.txt","file:///home/a/y.txt"],"current_filter":1}"#).unwrap();
        assert_eq!(a.uris.len(), 2);
        assert_eq!(a.current_filter, Some(1));
        assert_eq!(answer_of(r#"{"uris":[]}"#), None);
        assert_eq!(answer_of(r#"{"uris":["http://evil/x"]}"#), None, "only files");
        assert_eq!(answer_of("garbage"), None);
    }

    #[test]
    fn options_become_the_dialogs_request() {
        let mut o: HashMap<String, OwnedValue> = HashMap::new();
        o.insert("multiple".into(), OwnedValue::try_from(Value::from(true)).unwrap());
        o.insert("current_name".into(), OwnedValue::try_from(Value::from("a.txt")).unwrap());
        o.insert("accept_label".into(), OwnedValue::try_from(Value::from("Attach")).unwrap());
        let r = request_of("open", "org.mozilla.firefox", "x11:1", "Upload", &o);
        assert!(r.multiple && !r.directory && r.modal);
        assert_eq!((r.current_name.as_str(), r.accept_label.as_str(), r.mode.as_str()), ("a.txt", "Attach", "open"));
        o.insert("modal".into(), OwnedValue::try_from(Value::from(false)).unwrap());
        assert!(!request_of("open", "", "", "", &o).modal);
        // BL2501: the app's open_mode hint goes to the dialog, which starts its read-only box checked and disabled
        o.insert("open_mode".into(), OwnedValue::try_from(Value::from("read-only")).unwrap());
        let r = request_of("open", "a", "", "", &o);
        assert_eq!(r.open_mode, "read-only");
        assert!(serde_json::to_string(&r).unwrap().contains(r#""open_mode":"read-only""#));
    }
}
