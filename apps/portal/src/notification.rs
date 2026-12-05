//! `org.freedesktop.impl.portal.Notification`: an app's portal notification is shown by Sankasi's own notification daemon
//! (`org.freedesktop.Notifications`, apps/notifications) so it lands in the same centre, with the same Do Not Disturb and
//! per-app switches as every other notification; the daemon's ActionInvoked comes back as the portal's.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::interface;
use zbus::object_server::SignalContext;
use zbus::zvariant::{OwnedValue, Value};

/// (app_id, portal id) -> the daemon's id, so a replace reuses it and a remove closes it.
pub type Shown = Arc<Mutex<HashMap<(String, String), u32>>>;

pub struct NotificationImpl {
    pub(crate) conn: zbus::Connection,
    pub(crate) shown: Shown,
}

/// The pieces of a portal notification (`a{sv}`) the daemon takes.
#[derive(Debug, Default, PartialEq)]
pub struct Parts {
    pub title: String,
    pub body: String,
    pub icon: String,
    pub urgency: u8,
    pub actions: Vec<String>,
}

fn string_of(v: &OwnedValue) -> Option<String> {
    match &**v {
        Value::Str(s) => Some(s.to_string()),
        _ => None,
    }
}

/// portal priority "low" | "normal" | "high" | "urgent" -> freedesktop urgency 0/1/2.
pub fn urgency_of(priority: &str) -> u8 {
    match priority {
        "low" => 0,
        "high" | "urgent" => 2,
        _ => 1,
    }
}

pub fn parts_of(n: &HashMap<String, OwnedValue>) -> Parts {
    let mut p = Parts { urgency: 1, ..Default::default() };
    if let Some(s) = n.get("title").and_then(string_of) {
        p.title = s;
    }
    if let Some(s) = n.get("body").and_then(string_of) {
        p.body = s;
    }
    if let Some(s) = n.get("priority").and_then(string_of) {
        p.urgency = urgency_of(&s);
    }
    // icon: a themed name "('themed', <['name']>)" or a plain string
    if let Some(v) = n.get("icon") {
        if let Value::Structure(st) = &**v {
            let f = st.fields();
            if let (Some(Value::Str(kind)), Some(Value::Value(inner))) = (f.first(), f.get(1)) {
                if kind.as_str() == "themed" {
                    if let Value::Array(a) = &**inner {
                        if let Some(Value::Str(name)) = a.iter().next() {
                            p.icon = name.to_string();
                        }
                    }
                }
            }
        } else if let Value::Str(s) = &**v {
            p.icon = s.to_string();
        }
    }
    // buttons: a{sv} each with "label" and "action": the daemon wants [key, label, key, label ...]
    if let Some(v) = n.get("buttons") {
        if let Value::Array(a) = &**v {
            for item in a.iter() {
                if let Value::Dict(d) = item {
                    let get = |k: &str| match d.get::<&str, Value>(&k) {
                        Ok(Some(Value::Str(s))) => Some(s.to_string()),
                        Ok(Some(Value::Value(b))) => match *b {
                            Value::Str(s) => Some(s.to_string()),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let (Some(action), Some(label)) = (get("action"), get("label")) {
                        p.actions.push(action);
                        p.actions.push(label);
                    }
                }
            }
        }
    }
    if let Some(s) = n.get("default-action").and_then(string_of) {
        p.actions.insert(0, "default".into());
        p.actions.insert(1, s);
    }
    p
}

#[interface(name = "org.freedesktop.impl.portal.Notification")]
impl NotificationImpl {
    async fn add_notification(&self, app_id: String, id: String, notification: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        let parts = parts_of(&notification);
        let replaces = self.shown.lock().unwrap().get(&(app_id.clone(), id.clone())).copied().unwrap_or(0);
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::U8(parts.urgency));
        hints.insert("desktop-entry", Value::from(app_id.trim_end_matches(".desktop").to_string()));
        let reply = self
            .conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(app_id.as_str(), replaces, parts.icon.as_str(), parts.title.as_str(), parts.body.as_str(), parts.actions.clone(), hints, -1i32),
            )
            .await
            .map_err(|e| zbus::fdo::Error::Failed(format!("the notification daemon did not take it: {e}")))?;
        let daemon_id: u32 = reply.body().deserialize().map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        self.shown.lock().unwrap().insert((app_id, id), daemon_id);
        Ok(())
    }

    async fn remove_notification(&self, app_id: String, id: String) -> zbus::fdo::Result<()> {
        let daemon_id = self.shown.lock().unwrap().remove(&(app_id, id));
        if let Some(n) = daemon_id {
            let _ = self
                .conn
                .call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "CloseNotification", &(n,))
                .await;
        }
        Ok(())
    }

    #[zbus(signal)]
    pub async fn action_invoked(ctxt: &SignalContext<'_>, app_id: &str, id: &str, action: &str, parameter: Vec<Value<'_>>) -> zbus::Result<()>;

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

/// Turn the daemon's ActionInvoked(id, action) into the portal's ActionInvoked(app_id, id, action, []).
pub async fn forward_actions(conn: zbus::Connection, shown: Shown) {
    use futures_util::StreamExt;
    let Ok(proxy) = zbus::Proxy::new(&conn, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications").await else {
        return;
    };
    let Ok(mut stream) = proxy.receive_signal("ActionInvoked").await else { return };
    while let Some(msg) = stream.next().await {
        let Ok((daemon_id, action)) = msg.body().deserialize::<(u32, String)>() else { continue };
        let found = shown.lock().unwrap().iter().find(|(_, v)| **v == daemon_id).map(|(k, _)| k.clone());
        if let Some((app_id, id)) = found {
            if let Ok(ctxt) = SignalContext::new(&conn, "/org/freedesktop/portal/desktop") {
                let _ = NotificationImpl::action_invoked(&ctxt, &app_id, &id, &action, vec![]).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ov(v: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(v).unwrap()
    }

    #[test]
    fn a_portal_notification_becomes_a_daemon_notification() {
        let mut n = HashMap::new();
        n.insert("title".to_string(), ov(Value::from("Done")));
        n.insert("body".to_string(), ov(Value::from("The export finished")));
        n.insert("priority".to_string(), ov(Value::from("high")));
        n.insert("default-action".to_string(), ov(Value::from("app.open")));
        let p = parts_of(&n);
        assert_eq!(p.title, "Done");
        assert_eq!(p.body, "The export finished");
        assert_eq!(p.urgency, 2);
        assert_eq!(p.actions, vec!["default", "app.open"]);
        assert_eq!(urgency_of("low"), 0);
        assert_eq!(urgency_of("normal"), 1);
    }
}
