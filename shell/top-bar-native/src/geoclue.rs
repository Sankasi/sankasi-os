//! BL9864: who is using the location, followed on the system bus's signals. The bar used to run `busctl` every 750 ms, for ever, also
//! where GeoClue is not installed (PC5). It also asked each client for its `Active` and `DesktopId`, which the real GeoClue refuses
//! ("Access denied") to everyone but the app that owns the client, so the location indicator could not appear.
//!
//! What GeoClue tells everyone: the manager's `InUse` (true while an app that is not a system component reads the location), and the
//! `PropertiesChanged` signals of the manager and of every client. `InUse` decides whether the indicator shows; the clients' signals
//! name the apps. An app that was already reading when the bar started has sent its name before: it is "An app".
use crate::privacy::{Kind, Use};
use std::collections::{BTreeMap, HashMap};
use zbus::zvariant::OwnedValue;

pub const NAME: &str = "org.freedesktop.GeoClue2";
const MANAGER: &str = "/org/freedesktop/GeoClue2/Manager";
const CLIENTS: &str = "/org/freedesktop/GeoClue2/Client/";

#[derive(Default, Debug, Clone, PartialEq)]
struct Client {
    app: String,
    active: bool,
}

/// A client's signal and the manager's come one after the other: for this long an app without a name is not shown, so that the
/// indicator does not say "An app" between an app's stop and the manager's (or between the manager's start and the app's).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(100);

/// GeoClue's state as its signals tell it.
#[derive(Default, Debug)]
pub struct Location {
    in_use: bool,
    clients: BTreeMap<String, Client>,
}

impl Location {
    /// GeoClue left the bus (or another one took its place): nobody reads the location through it.
    pub fn gone(&mut self) {
        *self = Self::default();
    }

    pub fn set_in_use(&mut self, on: bool) {
        self.in_use = on;
        if !on {
            // an app that crashed does not say that it stopped
            self.clients.values_mut().for_each(|c| c.active = false);
        }
    }

    /// A client's `Active` or `DesktopId` changed.
    pub fn client(&mut self, path: &str, active: Option<bool>, app: Option<String>) {
        let c = self.clients.entry(path.to_string()).or_default();
        if let Some(active) = active {
            c.active = active;
        }
        if let Some(app) = app {
            c.app = app;
        }
    }

    /// In use, and no signal has named the app.
    fn unnamed(&self) -> bool {
        self.in_use && !self.clients.values().any(|c| c.active && !c.app.is_empty())
    }

    pub fn in_use(&self) -> Option<Use> {
        if !self.in_use {
            return None;
        }
        let mut apps: Vec<String> = self.clients.values().filter(|c| c.active && !c.app.is_empty()).map(|c| c.app.clone()).collect();
        apps.sort();
        apps.dedup();
        if apps.is_empty() {
            apps.push("An app".into());
        }
        let nodes = vec![vec![]; apps.len()];
        Some(Use { kind: Kind::Location, apps, nodes })
    }

    /// One `PropertiesChanged` of GeoClue's object `path`.
    fn changed(&mut self, path: &str, props: &HashMap<String, OwnedValue>) {
        let flag = |k: &str| props.get(k).and_then(|v| bool::try_from(v).ok());
        if path == MANAGER {
            if let Some(on) = flag("InUse") {
                self.set_in_use(on);
            }
        } else if path.starts_with(CLIENTS) {
            let app = props.get("DesktopId").and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
            let active = flag("Active");
            if active.is_some() || app.is_some() {
                self.client(path, active, app);
            }
        }
    }
}

/// Follow GeoClue on the system bus (`address`: another bus, for a test) and call `on_change` with the apps reading the location, once at
/// the start and then each time they change. Sleeps until the bus delivers a signal. Returns when the connection ends.
pub async fn follow(address: Option<&str>, mut on_change: impl FnMut(Option<Use>)) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let conn = match address {
        Some(a) => zbus::connection::Builder::address(a)?.build().await?,
        None => zbus::Connection::system().await?,
    };
    let bus = zbus::fdo::DBusProxy::new(&conn).await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NAME)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .build();
    // both are followed before the first question, so nothing falls between
    let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, None).await?;
    let mut owners = bus.receive_name_owner_changed_with_args(&[(0, NAME)]).await?;

    let mut at = Location::default();
    let mut owner = owner_of(&bus).await;
    if let Some(o) = &owner {
        at.set_in_use(read_in_use(&conn, o).await);
    }
    let mut last = at.in_use();
    on_change(last.clone());
    let mut settle: Option<tokio::time::Instant> = None;
    loop {
        let mut settled = false;
        tokio::select! {
            _ = tokio::time::sleep_until(settle.unwrap_or_else(tokio::time::Instant::now)), if settle.is_some() => settled = true,
            change = owners.next() => {
                if change.is_none() { break }
                let now = owner_of(&bus).await;
                if now != owner {
                    owner = now;
                    at.gone();
                }
                if let Some(o) = &owner {
                    at.set_in_use(read_in_use(&conn, o).await);
                }
            }
            msg = signals.next() => {
                let Some(msg) = msg else { break };
                let Ok(msg) = msg else { continue };
                let header = msg.header();
                let (Some(sender), Some(path)) = (header.sender(), header.path()) else { continue };
                // Anyone on the bus can send us a signal directly, and zbus does not check a well-known sender: only GeoClue itself may
                // turn a privacy indicator on or off. A GeoClue that just started can signal before its name change is read here.
                if owner.as_deref() != Some(sender.as_str()) {
                    let now = owner_of(&bus).await;
                    if now.as_deref() != Some(sender.as_str()) { continue }
                    at.gone();
                    owner = now;
                }
                let body = msg.body();
                let Ok((_, props, _)) = body.deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>() else { continue };
                at.changed(path.as_str(), &props);
            }
        }
        let now = at.in_use();
        if now != last && at.unnamed() && !settled {
            settle = settle.or_else(|| Some(tokio::time::Instant::now() + SETTLE));
            continue;
        }
        settle = None;
        if now != last {
            last = now.clone();
            on_change(now);
        }
    }
    Ok(())
}

/// The connection that owns GeoClue's name. Asking the bus for it does not start GeoClue.
async fn owner_of(bus: &zbus::fdo::DBusProxy<'_>) -> Option<String> {
    bus.get_name_owner(NAME.try_into().ok()?).await.ok().map(|o| o.to_string())
}

/// The manager's `InUse`, asked of the connection `owner`: a call to the well-known name would start GeoClue.
async fn read_in_use(conn: &zbus::Connection, owner: &str) -> bool {
    let ask = conn.call_method(Some(owner), MANAGER, Some("org.freedesktop.DBus.Properties"), "Get", &("org.freedesktop.GeoClue2.Manager", "InUse"));
    // a GeoClue that does not answer must not stop the bar from hearing it leave
    let Ok(Ok(reply)) = tokio::time::timeout(std::time::Duration::from_secs(5), ask).await else { return false };
    reply.body().deserialize::<OwnedValue>().ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}

/// The bar's thread: follow GeoClue; where the bus goes away (or is not there yet), try again every 30 s.
pub fn spawn(on_change: impl Fn(Option<Use>) + Send + 'static) {
    let _ = std::thread::Builder::new().name("privacy-location".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        loop {
            if let Err(e) = rt.block_on(follow(None, &on_change)) {
                log::debug!("BL9864: no system bus to follow the location on: {e}");
            }
            on_change(None);
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
#[path = "bl9864_tests.rs"]
mod bl9864_tests;
