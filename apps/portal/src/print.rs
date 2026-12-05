//! `org.freedesktop.impl.portal.Print`: PreparePrint shows Sankasi's print dialog and answers with the chosen settings and page setup
//! (and a token); Print takes the document (a file descriptor) and submits it to CUPS through `sankasi-print`, with the settings the token
//! stands for, or after asking in the dialog when there is none. The dialog is `sankasi-print-dialog --portal`, a real window: the
//! backend starts it with `--request JSON --result FILE`, waits, and reads the answer the dialog writes before it exits
//! (`{"outcome": "print" | "cancel", ...}`), as the file chooser does. If the app closes the request first, the dialog is killed.
//!
//! The command is `SANKASI_PORTAL_PRINT_DIALOG` (a path) or `sankasi-print-dialog`; CUPS is `SANKASI_PORTAL_CUPS` (`unix:PATH` or
//! `tcp:HOST:PORT`) or the system's.
use crate::request::{self, RESPONSE_CANCELLED, RESPONSE_OK, RESPONSE_OTHER};
use sankasi_print::ipp::Endpoint;
use sankasi_print::queue::{self, JobOptions};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use zbus::interface;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{ObjectPath, OwnedFd, OwnedValue, Value};

/// What the dialog is asked: one JSON object on the `--request` argument.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Clone)]
pub struct PrintRequest {
    pub app_id: String,
    pub parent_window: String,
    pub title: String,
    pub modal: bool,
    /// `unix:PATH` or `tcp:HOST:PORT`; empty: the system's CUPS
    pub cups: String,
    /// what the app already chose (GtkPrintSettings keys): printer, n-copies, paper-format, orientation, print-pages, page-ranges
    pub settings: HashMap<String, String>,
}

/// What the dialog answers.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Clone)]
pub struct Chosen {
    pub outcome: String,
    #[serde(default)]
    pub printer: String,
    #[serde(default)]
    pub copies: u32,
    /// the paper size as read ("A4")
    #[serde(default)]
    pub media: String,
    /// IPP orientation-requested: 3 portrait, 4 landscape
    #[serde(default)]
    pub orientation_requested: u32,
    /// "1-3, 7" (1-based); empty: all pages
    #[serde(default)]
    pub page_range: String,
}

pub struct PrintImpl {
    pub(crate) dialog: Option<PathBuf>,
    pub(crate) cups: Option<Endpoint>,
    pub(crate) tokens: Arc<Mutex<HashMap<u32, Chosen>>>,
    pub(crate) next_token: AtomicU32,
}

impl PrintImpl {
    pub fn new(dialog: Option<PathBuf>, cups: Option<Endpoint>) -> PrintImpl {
        PrintImpl { dialog, cups, tokens: Default::default(), next_token: AtomicU32::new(1) }
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn result_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("sankasi-portal-print-{}-{}.json", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)))
}

fn str_of(o: &HashMap<String, OwnedValue>, k: &str) -> Option<String> {
    match o.get(k).map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.to_string()),
        _ => None,
    }
}

/// The app's settings and page setup as the dialog's starting point.
pub fn request_of(app_id: &str, parent: &str, title: &str, settings: &HashMap<String, OwnedValue>, page_setup: &HashMap<String, OwnedValue>, options: &HashMap<String, OwnedValue>, cups: &Option<Endpoint>) -> PrintRequest {
    let mut s: HashMap<String, String> = HashMap::new();
    for (k, v) in settings {
        if let Value::Str(x) = &**v {
            s.insert(k.clone(), x.to_string());
        }
    }
    if let Some(o) = str_of(page_setup, "Orientation") {
        s.entry("orientation".into()).or_insert(o);
    }
    if let Some(n) = str_of(page_setup, "Name") {
        s.entry("paper-format".into()).or_insert(n);
    }
    PrintRequest {
        app_id: app_id.into(),
        parent_window: parent.into(),
        title: title.into(),
        modal: options.get("modal").map(|v| !matches!(&**v, Value::Bool(false))).unwrap_or(true),
        cups: cups.as_ref().map(|e| e.to_arg()).unwrap_or_default(),
        settings: s,
    }
}

/// 1-based "1-3, 7" as GtkPrintSettings writes ranges: 0-based "0-2,6".
pub fn gtk_ranges(text: &str) -> Option<String> {
    let r = sankasi_print::queue::page_ranges(text)?;
    Some(r.iter().map(|(a, b)| if a == b { format!("{}", a - 1) } else { format!("{}-{}", a - 1, b - 1) }).collect::<Vec<_>>().join(","))
}

/// (name, width mm, height mm) of the paper sizes the dialog offers.
pub fn paper_of(label: &str) -> (String, f64, f64) {
    let name = sankasi_print::queue::media_pwg(label);
    let dims = match label {
        "Letter" => (215.9, 279.4),
        "Legal" => (215.9, 355.6),
        "Executive" => (184.15, 266.7),
        "Tabloid" => (279.4, 431.8),
        "A3" => (297.0, 420.0),
        "A4" => (210.0, 297.0),
        "A5" => (148.0, 210.0),
        "A6" => (105.0, 148.0),
        "B5" => (176.0, 250.0),
        "Envelope DL" => (110.0, 220.0),
        _ => (210.0, 297.0),
    };
    (name, dims.0, dims.1)
}

fn ov<'a, T: Into<Value<'a>>>(v: T) -> OwnedValue {
    OwnedValue::try_from(v.into()).unwrap()
}

/// The portal's answer for a choice: settings, page setup and a token.
pub fn results_of(c: &Chosen, token: u32) -> HashMap<String, OwnedValue> {
    let mut settings: HashMap<String, OwnedValue> = HashMap::new();
    settings.insert("printer".into(), ov(c.printer.as_str()));
    settings.insert("n-copies".into(), ov(c.copies.to_string()));
    let (pwg, w, h) = paper_of(&c.media);
    // GtkPaperSize names are the PWG ones without the size suffix ("iso_a4")
    let short = pwg.rsplit_once('_').map(|(a, _)| a.to_string()).unwrap_or(pwg.clone());
    settings.insert("paper-format".into(), ov(short));
    let orientation = if c.orientation_requested == 4 { "landscape" } else { "portrait" };
    settings.insert("orientation".into(), ov(orientation));
    match gtk_ranges(&c.page_range) {
        Some(r) => {
            settings.insert("print-pages".into(), ov("ranges"));
            settings.insert("page-ranges".into(), ov(r));
        }
        None => {
            settings.insert("print-pages".into(), ov("all"));
        }
    }
    let mut setup: HashMap<String, OwnedValue> = HashMap::new();
    setup.insert("Name".into(), ov(pwg.as_str()));
    setup.insert("DisplayName".into(), ov(c.media.as_str()));
    setup.insert("Width".into(), ov(w));
    setup.insert("Height".into(), ov(h));
    for m in ["MarginTop", "MarginBottom", "MarginLeft", "MarginRight"] {
        setup.insert(m.into(), ov(0.0f64));
    }
    setup.insert("Orientation".into(), ov(orientation));
    let mut r: HashMap<String, OwnedValue> = HashMap::new();
    r.insert("settings".into(), ov(settings));
    r.insert("page-setup".into(), ov(setup));
    r.insert("token".into(), ov(token));
    r
}

impl PrintImpl {
    /// Show the dialog; None when it was cancelled or could not be started.
    pub async fn ask(&self, req: &PrintRequest) -> Result<Option<Chosen>, String> {
        let out = result_path();
        let _ = std::fs::remove_file(&out);
        let mut cmd = match &self.dialog {
            Some(p) => tokio::process::Command::new(p),
            None => tokio::process::Command::new("sankasi-print-dialog"),
        };
        cmd.arg("--portal").arg("--request").arg(serde_json::to_string(req).map_err(|e| e.to_string())?).arg("--result").arg(&out).kill_on_drop(true);
        let status = cmd.status().await.map_err(|e| format!("the print dialog could not be started: {e}"))?;
        let text = std::fs::read_to_string(&out).ok();
        let _ = std::fs::remove_file(&out);
        if !status.success() {
            return Ok(None);
        }
        Ok(text.and_then(|t| serde_json::from_str::<Chosen>(&t).ok()).filter(|c| c.outcome == "print" && !c.printer.is_empty()))
    }

    fn endpoint(&self) -> Endpoint {
        self.cups.clone().unwrap_or_else(Endpoint::system)
    }
}

#[interface(name = "org.freedesktop.impl.portal.Print")]
impl PrintImpl {
    #[allow(clippy::too_many_arguments)]
    async fn prepare_print(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        settings: HashMap<String, OwnedValue>,
        page_setup: HashMap<String, OwnedValue>,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let req = request_of(&app_id, &parent_window, &title, &settings, &page_setup, &options, &self.cups);
        match request::run(server, &handle, async { self.ask(&req).await }).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Err(e)) => {
                log::warn!("Print: {e}");
                (RESPONSE_OTHER, HashMap::new())
            }
            Some(Ok(None)) => (RESPONSE_CANCELLED, HashMap::new()),
            Some(Ok(Some(c))) => {
                let token = self.next_token.fetch_add(1, Ordering::Relaxed);
                let r = results_of(&c, token);
                self.tokens.lock().unwrap().insert(token, c);
                (RESPONSE_OK, r)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn print(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        fd: OwnedFd,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let token = match options.get("token").map(|v| &**v) {
            Some(Value::U32(t)) => Some(*t),
            _ => None,
        };
        let known = token.and_then(|t| self.tokens.lock().unwrap().get(&t).cloned());
        let work = async {
            // no token (or one this backend did not hand out): ask now
            let chosen = match known {
                Some(c) => c,
                None => {
                    let req = request_of(&app_id, &parent_window, &title, &HashMap::new(), &HashMap::new(), &options, &self.cups);
                    match self.ask(&req).await? {
                        Some(c) => c,
                        None => return Ok(None),
                    }
                }
            };
            let mut file = std::fs::File::from(std::os::fd::OwnedFd::from(fd));
            let ep = self.endpoint();
            let opts = JobOptions {
                copies: Some(chosen.copies.max(1)),
                media: Some(chosen.media.clone()).filter(|m| !m.is_empty()),
                orientation_requested: Some(chosen.orientation_requested).filter(|o| *o != 0),
                page_ranges: Some(chosen.page_range.clone()).filter(|r| !r.trim().is_empty()),
            };
            let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
            let (printer, name) = (chosen.printer.clone(), title.clone());
            tokio::task::spawn_blocking(move || -> Result<Option<u32>, String> {
                let mut data = vec![];
                file.read_to_end(&mut data).map_err(|e| format!("the document could not be read: {e}"))?;
                queue::submit_with(&ep, &printer, &user, &name, data, &opts).map(Some)
            })
            .await
            .map_err(|e| e.to_string())?
        };
        match request::run(server, &handle, work).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Err(e)) => {
                log::warn!("Print: {e}");
                (RESPONSE_OTHER, HashMap::new())
            }
            Some(Ok(None)) => (RESPONSE_CANCELLED, HashMap::new()),
            Some(Ok(Some(_job))) => (RESPONSE_OK, HashMap::new()),
        }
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
    fn a_choice_becomes_gtk_settings_and_a_page_setup() {
        let c = Chosen { outcome: "print".into(), printer: "Studio_Photo".into(), copies: 2, media: "A4".into(), orientation_requested: 4, page_range: "1-3, 7".into() };
        let r = results_of(&c, 9);
        let settings: HashMap<String, OwnedValue> = r["settings"].try_clone().unwrap().try_into().unwrap();
        let s = |k: &str| String::try_from(settings[k].try_clone().unwrap()).unwrap();
        assert_eq!((s("printer").as_str(), s("n-copies").as_str(), s("paper-format").as_str(), s("orientation").as_str()), ("Studio_Photo", "2", "iso_a4", "landscape"));
        assert_eq!((s("print-pages").as_str(), s("page-ranges").as_str()), ("ranges", "0-2,6"), "GTK counts pages from 0");
        let setup: HashMap<String, OwnedValue> = r["page-setup"].try_clone().unwrap().try_into().unwrap();
        assert_eq!(String::try_from(setup["Name"].try_clone().unwrap()).unwrap(), "iso_a4_210x297mm");
        assert_eq!((f64::try_from(setup["Width"].try_clone().unwrap()).unwrap(), f64::try_from(setup["Height"].try_clone().unwrap()).unwrap()), (210.0, 297.0));
        assert_eq!(u32::try_from(r["token"].try_clone().unwrap()).unwrap(), 9);
        let all = results_of(&Chosen { page_range: String::new(), ..c }, 1);
        let settings: HashMap<String, OwnedValue> = all["settings"].try_clone().unwrap().try_into().unwrap();
        assert_eq!(String::try_from(settings["print-pages"].try_clone().unwrap()).unwrap(), "all");
    }

    #[test]
    fn the_apps_settings_and_page_setup_seed_the_dialog() {
        let mut s: HashMap<String, OwnedValue> = HashMap::new();
        s.insert("printer".into(), ov("Office_Laser"));
        s.insert("n-copies".into(), ov("3"));
        let mut p: HashMap<String, OwnedValue> = HashMap::new();
        p.insert("Orientation".into(), ov("landscape"));
        let r = request_of("org.example.App", "x11:1", "Doc", &s, &p, &HashMap::new(), &Some(Endpoint::Tcp("127.0.0.1:631".into())));
        assert_eq!((r.settings["printer"].as_str(), r.settings["n-copies"].as_str(), r.settings["orientation"].as_str()), ("Office_Laser", "3", "landscape"));
        assert!(r.modal);
        assert_eq!(r.cups, "tcp:127.0.0.1:631");
    }
}
