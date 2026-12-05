//! BL3468: the real notification service and Store behind `sankasi_updates::notification_action`: `ActionInvoked` and `NotificationClosed`
//! from the session bus, and `sankasi-store` started with its flags.

use futures_util::StreamExt;
use sankasi_updates::notification_action::{ActionRunner, ActionSource, Outcome};
use std::time::Duration;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

pub struct DbusSource;

impl ActionSource for DbusSource {
    fn wait(&self, id: u32, timeout: Duration) -> Outcome {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return Outcome::TimedOut };
        rt.block_on(async {
            let wait = async {
                let conn = zbus::Connection::session().await.ok()?;
                let proxy = zbus::Proxy::new(&conn, SERVICE, PATH, SERVICE).await.ok()?;
                let mut invoked = proxy.receive_signal("ActionInvoked").await.ok()?;
                let mut closed = proxy.receive_signal("NotificationClosed").await.ok()?;
                loop {
                    tokio::select! {
                        Some(m) = invoked.next() => {
                            if let Ok((nid, key)) = m.body().deserialize::<(u32, String)>() {
                                if nid == id {
                                    return Some(Outcome::Action(key));
                                }
                            }
                        }
                        Some(m) = closed.next() => {
                            if let Ok((nid, _reason)) = m.body().deserialize::<(u32, u32)>() {
                                if nid == id {
                                    return Some(Outcome::Closed);
                                }
                            }
                        }
                        else => return None,
                    }
                }
            };
            tokio::time::timeout(timeout, wait).await.ok().flatten().unwrap_or(Outcome::TimedOut)
        })
    }
}

pub struct CommandRunner;

fn spawn(cmd: Vec<String>) {
    if let Err(e) = std::process::Command::new(&cmd[0]).args(&cmd[1..]).stdin(std::process::Stdio::null()).spawn() {
        log::warn!("could not start {}: {e}", cmd.join(" "));
    }
}

impl ActionRunner for CommandRunner {
    fn update_all(&self) {
        spawn(sankasi_updates::notification_action::update_all_command());
    }

    fn open_updates(&self) {
        spawn(sankasi_updates::notification_action::view_command());
    }
}
