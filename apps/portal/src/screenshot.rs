//! `org.freedesktop.impl.portal.Screenshot` and `org.freedesktop.impl.portal.Access`, both through the compositor's portal
//! capture door (compositor/src/portal_capture_door.rs, BL883):
//!
//! - Access: the frontend's "Allow X to take a screenshot?" is put to the person on the compositor's trusted surface (no app
//!   can see or press it); allowed is response 0, anything else 1. Without the door (no compositor session) it is denied.
//! - Screenshot: the compositor takes the picture itself (never a client's screencopy, never a tool such as grim), asks the
//!   person unless the Access just allowed it, and saves it to ~/Pictures/Screenshots; the answer is the file's URI.
use crate::door;
use crate::request::{self, RESPONSE_CANCELLED, RESPONSE_OK, RESPONSE_OTHER};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::interface;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub struct ScreenshotImpl {
    pub(crate) door: Option<PathBuf>,
}

pub struct AccessImpl {
    pub(crate) door: Option<PathBuf>,
}

#[interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl ScreenshotImpl {
    async fn screenshot(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !crate::capture_auth::frontend(conn, &header).await {
            return (RESPONSE_CANCELLED, HashMap::new());
        }
        let Some(path) = self.door.clone() else {
            log::warn!("Screenshot: no capture door configured");
            return (RESPONSE_OTHER, HashMap::new());
        };
        let ask = async move { door::call(&path, &json!({"op": "portal-shot", "app": app_id})).await };
        match request::run(server, &handle, ask).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Err(e)) => {
                log::warn!("Screenshot: {e}");
                (RESPONSE_OTHER, HashMap::new())
            }
            Some(Ok(v)) if v["ok"] == true => {
                let mut r = HashMap::new();
                let file = v["path"].as_str().unwrap_or("");
                r.insert("uri".to_string(), OwnedValue::try_from(Value::from(format!("file://{file}"))).unwrap());
                (RESPONSE_OK, r)
            }
            Some(Ok(v)) => {
                let why = v["reason"].as_str().unwrap_or("");
                // the person said no (or did not answer): the app is told it was cancelled, not that something broke
                if why == "denied" || why == "no answer" {
                    (RESPONSE_CANCELLED, HashMap::new())
                } else {
                    log::warn!("Screenshot: {why}");
                    (RESPONSE_OTHER, HashMap::new())
                }
            }
        }
    }

    /// Colour picking needs the compositor's picker: not offered yet (the frontend answers the app "not supported").
    async fn pick_color(
        &self,
        _handle: ObjectPath<'_>,
        _app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        (RESPONSE_OTHER, HashMap::new())
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

#[interface(name = "org.freedesktop.impl.portal.Access")]
impl AccessImpl {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !crate::capture_auth::frontend(conn, &header).await {
            return (RESPONSE_CANCELLED, HashMap::new());
        }
        let Some(path) = self.door.clone() else {
            log::info!("Access for {app_id} ({title}): no capture door, denied");
            return (RESPONSE_CANCELLED, HashMap::new());
        };
        let text = if body.is_empty() { subtitle } else { body };
        let ask = async move { door::call(&path, &json!({"op": "portal-ask", "app": app_id, "title": title, "body": text})).await };
        match request::run(server, &handle, ask).await {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Ok(v)) if v["ok"] == true => (RESPONSE_OK, HashMap::new()),
            Some(_) => (RESPONSE_CANCELLED, HashMap::new()),
        }
    }
}
