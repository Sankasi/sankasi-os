//! `org.freedesktop.impl.portal.AppChooser`: the frontend's OpenURI / OpenFile asks which app to use. Sankasi picks the
//! first of the apps the frontend offers (its own default-handler ranking), unless the dialog hook is configured: the
//! same picker as the file dialog, `SANKASI_PORTAL_APPCHOOSER`, gets the list and answers a choice.
use crate::request::{self, RESPONSE_CANCELLED, RESPONSE_OK, RESPONSE_OTHER};
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::interface;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub struct AppChooserImpl {
    pub(crate) chooser: Option<PathBuf>,
}

impl AppChooserImpl {
    /// BL2504: sort handler choices by recency (last-used first) before presenting
    /// them to the user or auto-selecting. Records the chosen handler for future
    /// recency sorting. When `always` is true, persists the choice to mimeapps.list
    /// so subsequent OpenURI calls skip the chooser entirely.
    async fn pick(&self, scheme: &str, choices: &[String], always: bool) -> Option<String> {
        // Sort candidates by last-used timestamp so the most recently used handler
        // appears first in the chooser list.
        let sorted = crate::app_recency::sort_by_recency(scheme, choices);
        let chosen = match &self.chooser {
            None => sorted.first().cloned(),
            Some(p) => {
                let out = tokio::process::Command::new(p).args(&sorted).kill_on_drop(true).output().await.ok()?;
                if !out.status.success() {
                    return None;
                }
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                (sorted.contains(&s)).then_some(s)
            }
        };
        if let Some(ref c) = chosen {
            // Record this use for future recency sorting.
            crate::app_recency::record_use(scheme, c);
            // BL2504: persist "Always use this app" to mimeapps.list so the
            // frontend's default-handler ranking picks it next time without
            // showing the chooser again.
            if always {
                let mime = format!("x-scheme-handler/{}", scheme);
                crate::app_recency::persist_default(&mime, c);
            }
        }
        chosen
    }
}

#[interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooserImpl {
    async fn choose_application(
        &self,
        handle: ObjectPath<'_>,
        _app_id: String,
        _parent_window: String,
        choices: Vec<String>,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if choices.is_empty() {
            return (RESPONSE_CANCELLED, HashMap::new());
        }
        // BL2504: extract scheme from content_type for recency sorting and persistence.
        let scheme_owned = options
            .get("content_type")
            .and_then(|v| v.downcast_ref::<String>().ok())
            .unwrap_or_else(|| "https".to_string());
        let always = options
            .get("always_ask")
            .and_then(|v| v.downcast_ref::<bool>().ok())
            .map(|b| !b)
            .unwrap_or(false);
        match request::run(server, &handle, self.pick(&scheme_owned, &choices, always)).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(None) => (RESPONSE_CANCELLED, HashMap::new()),
            Some(Some(c)) => {
                let mut r = HashMap::new();
                r.insert("choice".to_string(), OwnedValue::try_from(Value::from(c)).unwrap());
                (RESPONSE_OK, r)
            }
        }
    }

    async fn update_choices(&self, _handle: ObjectPath<'_>, _choices: Vec<String>) {}
}
