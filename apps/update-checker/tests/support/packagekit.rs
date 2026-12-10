//! Private bus and strict PackageKit protocol fixture. Never uses the host system bus.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
};
use zbus::{object_server::SignalContext, zvariant::OwnedObjectPath, Connection};

pub const BUS: &str = "org.freedesktop.PackageKit";
pub const IFACE: &str = "org.freedesktop.PackageKit.Transaction";
#[derive(Clone, Copy, Default)]
pub enum Mode {
    #[default]
    Success,
    QueryError,
    FailedExit,
    NoFinish,
    RefreshError,
}
#[derive(Default)]
pub struct Scenario {
    pub packages: Mutex<Vec<String>>,
    pub mode: Mutex<Mode>,
    pub calls: Mutex<Vec<String>>,
    next: AtomicU32,
}
struct Daemon(Arc<Scenario>);
#[zbus::interface(name = "org.freedesktop.PackageKit")]
impl Daemon {
    async fn create_transaction(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let id = self.0.next.fetch_add(1, Ordering::SeqCst);
        let path =
            OwnedObjectPath::try_from(format!("/org/freedesktop/PackageKit/transactions/t{id}"))
                .unwrap();
        server
            .at(path.clone(), Transaction(self.0.clone()))
            .await
            .unwrap();
        Ok(path)
    }
}
struct Transaction(Arc<Scenario>);
#[zbus::interface(name = "org.freedesktop.PackageKit.Transaction")]
impl Transaction {
    async fn refresh_cache(
        &self,
        force: bool,
        #[zbus(signal_context)] context: SignalContext<'_>,
    ) -> zbus::fdo::Result<()> {
        assert!(
            !force,
            "the periodic refresh must respect PackageKit's cache"
        );
        self.0.calls.lock().unwrap().push("RefreshCache".into());
        if matches!(*self.0.mode.lock().unwrap(), Mode::RefreshError) {
            context
                .connection()
                .emit_signal(
                    None::<&str>,
                    context.path(),
                    IFACE,
                    "ErrorCode",
                    &(1u32, "offline"),
                )
                .await
                .unwrap();
        } else {
            context
                .connection()
                .emit_signal(
                    None::<&str>,
                    context.path(),
                    IFACE,
                    "Finished",
                    &(1u32, 0u32),
                )
                .await
                .unwrap();
        }
        Ok(())
    }
    async fn get_updates(
        &self,
        filters: u64,
        #[zbus(signal_context)] context: SignalContext<'_>,
    ) -> zbus::fdo::Result<()> {
        assert_eq!(filters, 0);
        self.0.calls.lock().unwrap().push("GetUpdates".into());
        let conn = context.connection();
        // Noise that the old connection-wide stream incorrectly consumed.
        conn.emit_signal(
            None::<&str>,
            "/org/freedesktop/PackageKit/transactions/unrelated",
            IFACE,
            "Package",
            &(1u32, "noise;9;amd64;repo", "not this transaction"),
        )
        .await
        .unwrap();
        conn.emit_signal(
            None::<&str>,
            "/org/freedesktop/PackageKit/transactions/unrelated",
            IFACE,
            "Finished",
            &(1u32, 0u32),
        )
        .await
        .unwrap();
        conn.emit_signal(
            None::<&str>,
            context.path(),
            "org.sankasi.Unrelated",
            "Finished",
            &(1u32, 0u32),
        )
        .await
        .unwrap();
        let packages = self.0.packages.lock().unwrap().clone();
        for id in packages {
            // Signals deliberately precede the method reply, including duplicates.
            for _ in 0..2 {
                conn.emit_signal(
                    None::<&str>,
                    context.path(),
                    IFACE,
                    "Package",
                    &(1u32, &id, "Update"),
                )
                .await
                .unwrap();
            }
        }
        let mode = *self.0.mode.lock().unwrap();
        match mode {
            Mode::QueryError => conn
                .emit_signal(
                    None::<&str>,
                    context.path(),
                    IFACE,
                    "ErrorCode",
                    &(1u32, "query failed after a partial list"),
                )
                .await
                .unwrap(),
            Mode::NoFinish => (),
            _ => conn
                .emit_signal(
                    None::<&str>,
                    context.path(),
                    IFACE,
                    "Finished",
                    &(
                        if matches!(mode, Mode::FailedExit) {
                            2u32
                        } else {
                            1u32
                        },
                        0u32,
                    ),
                )
                .await
                .unwrap(),
        }
        Ok(())
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub struct Fixture {
    pub address: String,
    pub scenario: Arc<Scenario>,
    pub client: Connection,
    _server: Connection,
    _daemon: Process,
}
impl Fixture {
    pub async fn start() -> Self {
        let mut daemon = Process(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("BL525 requires dbus-daemon"),
        );
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        assert!(!address.is_empty());
        let scenario = Arc::new(Scenario::default());
        let server = zbus::connection::Builder::address(address.as_str())
            .unwrap()
            .name(BUS)
            .unwrap()
            .serve_at("/org/freedesktop/PackageKit", Daemon(scenario.clone()))
            .unwrap()
            .build()
            .await
            .unwrap();
        let client = zbus::connection::Builder::address(address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap();
        Self {
            address,
            scenario,
            client,
            _server: server,
            _daemon: daemon,
        }
    }
}
