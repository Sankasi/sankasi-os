//! A stand-in `org.freedesktop.Notifications` service on a private session bus for the checker's tests: every Notify is one line of JSON in
//! the notes file ({app_name, app_icon, summary, body, actions, hints, expire_timeout}). The real service is tested in
//! apps/notifications/tests/bl2487_update_notification_over_dbus.rs.
#![allow(dead_code)]
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use zbus::zvariant::{OwnedValue, Value};

struct Fake(PathBuf);

fn json(v: &Value<'_>) -> serde_json::Value {
    match v {
        Value::U8(n) => (*n).into(),
        Value::U32(n) => (*n).into(),
        Value::I32(n) => (*n).into(),
        Value::Bool(b) => (*b).into(),
        Value::Str(s) => s.as_str().into(),
        _ => serde_json::Value::Null,
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Fake {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, app_name: String, _replaces_id: u32, app_icon: String, summary: String, body: String, actions: Vec<String>, hints: HashMap<String, OwnedValue>, expire_timeout: i32) -> u32 {
        let hints: serde_json::Map<String, serde_json::Value> = hints.iter().map(|(k, v)| (k.clone(), json(v))).collect();
        let line = serde_json::json!({"app_name": app_name, "app_icon": app_icon, "summary": summary, "body": body, "actions": actions, "hints": hints, "expire_timeout": expire_timeout});
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.0).unwrap();
        writeln!(f, "{line}").unwrap();
        1
    }
    fn close_notification(&self, _id: u32) {}
    fn get_capabilities(&self) -> Vec<String> {
        vec!["actions".into(), "body".into()]
    }
    fn get_server_information(&self) -> (String, String, String, String) {
        ("fake".into(), "test".into(), "1".into(), "1.2".into())
    }
}

pub struct FakeBus {
    bus: Child,
    pub address: String,
}
impl Drop for FakeBus {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}
impl FakeBus {
    pub fn start(notes: &Path) -> Self {
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("a private session bus (dbus-daemon)");
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_string();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (addr, notes) = (address.clone(), notes.to_path_buf());
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async move {
                let _conn = zbus::connection::Builder::address(addr.as_str())
                    .unwrap()
                    .name("org.freedesktop.Notifications")
                    .unwrap()
                    .serve_at("/org/freedesktop/Notifications", Fake(notes))
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                ready_tx.send(()).unwrap();
                std::future::pending::<()>().await
            });
        });
        ready_rx.recv().expect("the stand-in service is up");
        FakeBus { bus, address }
    }
}
