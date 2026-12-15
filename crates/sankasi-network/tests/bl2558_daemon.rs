//! BL2558: the real connectivity daemon against a real HTTP server, a private session bus with a stand-in notification service, a stand-in
//! `xdg-open` and a fake sysfs: a portal is offered as the notification "Network Login Required" with the action "Open Login Page", the
//! action opens the login page through `xdg-open`, dismissing the notification keeps the warning in `sankasi/network-state`, and logging in
//! clears it (or closes the notification when it is still open).
use sankasi_network::presence::{NetworkStatus, Presence};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use zbus::{connection::Builder, interface, zvariant::OwnedValue, SignalContext};

const LOGIN: &str = "http://login.test/start";
const PATH: &str = "/org/freedesktop/Notifications";

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, Debug)]
struct Note {
    app: String,
    summary: String,
    body: String,
    actions: Vec<String>,
}
#[derive(Default, Clone)]
struct Seen {
    notes: Arc<Mutex<Vec<Note>>>,
    closed: Arc<Mutex<Vec<u32>>>,
}
struct Fake(Seen);
#[interface(name = "org.freedesktop.Notifications")]
impl Fake {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, app: String, _replaces: u32, _icon: String, summary: String, body: String, actions: Vec<String>, _hints: HashMap<String, OwnedValue>, _expire: i32) -> u32 {
        let mut notes = self.0.notes.lock().unwrap();
        notes.push(Note { app, summary, body, actions });
        notes.len() as u32
    }
    fn close_notification(&self, id: u32) {
        self.0.closed.lock().unwrap().push(id);
    }
    fn get_capabilities(&self) -> Vec<String> {
        vec!["actions".into(), "body".into()]
    }
    fn get_server_information(&self) -> (String, String, String, String) {
        ("fake".into(), "test".into(), "1".into(), "1.2".into())
    }
    #[zbus(signal)]
    async fn action_invoked(ctxt: &SignalContext<'_>, id: u32, key: String) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn notification_closed(ctxt: &SignalContext<'_>, id: u32, reason: u32) -> zbus::Result<()>;
}

struct Rig {
    _bus: Process,
    _daemon: Process,
    conn: zbus::Connection,
    seen: Seen,
    online: Arc<AtomicBool>,
    probes: Arc<AtomicUsize>,
    root: tempfile::TempDir,
}

impl Rig {
    async fn new() -> Rig {
        let root = tempfile::tempdir().unwrap();
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("private session bus");
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let bus = Process(bus);
        let seen = Seen::default();
        let conn = Builder::address(address.trim())
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at(PATH, Fake(seen.clone()))
            .unwrap()
            .build()
            .await
            .unwrap();
        // the portal: 204 once "logged in", a redirect before
        let online = Arc::new(AtomicBool::new(false));
        let probes = Arc::new(AtomicUsize::new(0));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/check", listener.local_addr().unwrap());
        {
            let (online, probes) = (online.clone(), probes.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut stream = stream;
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    probes.fetch_add(1, Ordering::SeqCst);
                    let answer = if online.load(Ordering::SeqCst) {
                        "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_string()
                    } else {
                        format!("HTTP/1.1 302 Found\r\nLocation: {LOGIN}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    };
                    let _ = stream.write_all(answer.as_bytes());
                }
            });
        }
        // a link that is up, and an xdg-open that records what it was asked to open
        let sys = root.path().join("sys-class-net/eth0");
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::write(sys.join("carrier"), "1\n").unwrap();
        std::fs::write(sys.join("operstate"), "up\n").unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let script = bin.join("xdg-open");
        std::fs::write(&script, format!("#!/bin/sh\necho \"$1\" >> {}/opened\n", root.path().display())).unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        // BL9788: the warning is gated on NM's fresh connectivity check; the rig's
        // stand-in nmcli answers from a verdict file the test flips portal -> full.
        std::fs::write(root.path().join("nm-verdict"), "portal\n").unwrap();
        let nmcli = bin.join("nmcli");
        std::fs::write(&nmcli, format!("#!/bin/sh\ncat {}/nm-verdict\n", root.path().display())).unwrap();
        std::fs::set_permissions(&nmcli, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let run = root.path().join("run");
        std::fs::create_dir(&run).unwrap();
        let daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-connectivityd"))
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_RUNTIME_DIR", &run)
            .env("DBUS_SESSION_BUS_ADDRESS", address.trim())
            .env("SANKASI_PROBE_URL", &url)
            .env("SANKASI_PROBE_INTERVAL_MS", "300")
            .env("SANKASI_SYS_CLASS_NET", root.path().join("sys-class-net"))
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Rig { _bus: bus, _daemon: Process(daemon), conn, seen, online, probes, root }
    }
    async fn until(&self, what: &str, mut cond: impl FnMut(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !cond(self) {
            assert!(Instant::now() < end, "not observed: {what}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
    fn status(&self) -> Option<NetworkStatus> {
        NetworkStatus::read(&self.root.path().join("run"))
    }
    fn opened(&self) -> String {
        std::fs::read_to_string(self.root.path().join("opened")).unwrap_or_default()
    }
    async fn signal(&self, action: Option<&str>, id: u32) {
        let iface = self.conn.object_server().interface::<_, Fake>(PATH).await.unwrap();
        let ctxt = iface.signal_context();
        match action {
            Some(key) => Fake::action_invoked(ctxt, id, key.into()).await.unwrap(),
            None => Fake::notification_closed(ctxt, id, 2).await.unwrap(),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2558_a_portal_is_offered_the_action_opens_it_with_xdg_open_dismissing_keeps_the_warning_and_a_login_clears_it() {
    let rig = Rig::new().await;
    // offered once, with the design team's title and the action
    rig.until("the notification", |r| !r.seen.notes.lock().unwrap().is_empty()).await;
    let note = rig.seen.notes.lock().unwrap()[0].clone();
    assert_eq!(note.summary, "Network Login Required");
    assert_eq!(note.actions, ["open-login", "Open Login Page"]);
    assert_eq!(note.body, "login.test");
    assert_eq!(note.app, "Network");
    // re-probes (every 300 ms here, 30 s in the product) do not offer it again
    let at = rig.probes.load(Ordering::SeqCst);
    rig.until("more probes", |r| r.probes.load(Ordering::SeqCst) >= at + 3).await;
    assert_eq!(rig.seen.notes.lock().unwrap().len(), 1, "a known portal is not offered again");
    assert_eq!(rig.status().unwrap().portal_warning, false, "the notification is still open: no warning yet");
    assert_eq!(rig.status().unwrap().presence, Presence::Portal);
    // an action of another notification does nothing; ours opens the page in the default browser
    rig.signal(Some("open-login"), 99).await;
    rig.signal(Some("something-else"), 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.opened(), "", "only our notification's open-login action opens the page");
    rig.signal(Some("open-login"), 1).await;
    rig.until("xdg-open", |r| r.opened().contains(LOGIN)).await;
    assert_eq!(rig.opened().trim(), LOGIN);
    // dismissed without logging in: the bar's warning triangle stays
    rig.signal(None, 1).await;
    rig.until("the warning", |r| r.status().is_some_and(|s| s.portal_warning)).await;
    let s = rig.status().unwrap();
    assert_eq!(s.overlay(), Some(sankasi_network::presence::Overlay::PortalWarning));
    assert_eq!(s.tooltip(), Some("Wi-Fi login required"));
    let at = rig.probes.load(Ordering::SeqCst);
    rig.until("a re-probe", |r| r.probes.load(Ordering::SeqCst) > at).await;
    assert!(rig.status().unwrap().portal_warning, "the warning persists across re-probes");
    assert_eq!(rig.seen.notes.lock().unwrap().len(), 1, "and does not offer the page again");
    // logged in: the next probe answers 204 and the warning clears
    std::fs::write(rig.root.path().join("nm-verdict"), "full\n").unwrap();
    rig.online.store(true, Ordering::SeqCst);
    rig.until("cleared", |r| r.status() == Some(NetworkStatus::new(Presence::Online, false))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2558_logging_in_while_the_notification_is_open_closes_it() {
    let rig = Rig::new().await;
    rig.until("the notification", |r| !r.seen.notes.lock().unwrap().is_empty()).await;
    std::fs::write(rig.root.path().join("nm-verdict"), "full\n").unwrap();
    rig.online.store(true, Ordering::SeqCst);
    rig.until("closed by the daemon", |r| r.seen.closed.lock().unwrap().contains(&1)).await;
    rig.until("online", |r| r.status() == Some(NetworkStatus::new(Presence::Online, false))).await;
}
