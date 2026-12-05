//! BL2558: the freedesktop notification the portal login is offered with, over the session bus (the standard `Notify` call, and the
//! `ActionInvoked` and `NotificationClosed` signals back).
use crate::portal;
use futures_util::StreamExt;
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedSender;
use zbus::{zvariant::Value, Connection, Proxy};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Action { id: u32, key: String },
    Closed { id: u32 },
}

pub struct Notifier {
    conn: Connection,
}

impl Notifier {
    pub async fn session() -> zbus::Result<Self> {
        Ok(Self { conn: Connection::session().await? })
    }
    pub fn new(conn: Connection) -> Self {
        Self { conn }
    }
    async fn proxy(&self) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.conn, SERVICE, PATH, SERVICE).await
    }
    /// Shows "Network Login Required" with the action "Open Login Page"; the notification stays until it is dismissed or used.
    pub async fn show_login(&self, url: &str) -> zbus::Result<u32> {
        let hints: HashMap<&str, Value<'_>> = HashMap::from([("urgency", Value::U8(1)), ("resident", Value::Bool(true))]);
        self.proxy()
            .await?
            .call(
                "Notify",
                &(
                    portal::APP_NAME,
                    0u32,
                    portal::ICON,
                    portal::NOTIFICATION_SUMMARY,
                    portal::body_for(url),
                    vec![portal::ACTION_KEY, portal::ACTION_LABEL],
                    hints,
                    0i32,
                ),
            )
            .await
    }
    pub async fn close(&self, id: u32) -> zbus::Result<()> {
        self.proxy().await?.call("CloseNotification", &(id,)).await
    }
    /// Forwards the signals of the notification service until the bus goes away.
    pub async fn forward_events(&self, tx: UnboundedSender<Event>) -> zbus::Result<()> {
        let proxy = self.proxy().await?;
        let mut actions = proxy.receive_signal("ActionInvoked").await?;
        let mut closed = proxy.receive_signal("NotificationClosed").await?;
        loop {
            let event = tokio::select! {
                Some(m) = actions.next() => m.body().deserialize::<(u32, String)>().ok().map(|(id, key)| Event::Action { id, key }),
                Some(m) = closed.next() => m.body().deserialize::<(u32, u32)>().ok().map(|(id, _)| Event::Closed { id }),
                else => return Ok(()),
            };
            if let Some(e) = event {
                if tx.send(e).is_err() {
                    return Ok(());
                }
            }
        }
    }
}
