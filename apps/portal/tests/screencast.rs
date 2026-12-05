//! The ScreenCast backend interface against a real PipeWire daemon and WirePlumber, with a stand-in for the compositor's
//! capture door that speaks the `cast` op (a memfd ring passed with the first reply, a line per picture). The app side is a
//! zbus client calling the impl methods the way the xdg-desktop-portal frontend does; the consumer is a PipeWire stream that
//! connects to the node id Start answered with. Needs `--features pipewire`; skipped without pipewire/wireplumber.
#![cfg(feature = "pipewire")]
use futures_util::StreamExt;
use pipewire as pw;
use pw::{properties::properties, spa};
use sankasi_portal::{pwcast::format_pod, serve, Config, BACKEND_NAME, OBJECT_PATH};
use spa::pod::Pod;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

struct Daemons(Vec<Child>, tempfile::TempDir);
impl Drop for Daemons {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn start_daemons() -> Option<(Daemons, String)> {
    if !Path::new("/usr/bin/pipewire").exists() || !Path::new("/usr/bin/wireplumber").exists() || !Path::new("/usr/bin/dbus-daemon").exists() {
        eprintln!("no pipewire/wireplumber/dbus-daemon: skipping");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", dir.path());
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let bus = Command::new("/usr/bin/dbus-daemon").args(["--session", "--fork", "--print-address"]).output().ok()?;
    let addr = String::from_utf8_lossy(&bus.stdout).trim().to_string();
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
    let mut v = vec![];
    v.push(Command::new("/usr/bin/pipewire").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?);
    std::thread::sleep(Duration::from_millis(800));
    v.push(Command::new("/usr/bin/wireplumber").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?);
    std::thread::sleep(Duration::from_secs(2));
    Some((Daemons(v, dir), addr))
}

fn send_with_fd(sock: &UnixStream, data: &[u8], fd: RawFd) {
    // SAFETY: one iovec over `data` and one control message holding one fd, both alive for the call
    unsafe {
        let mut iov = libc::iovec { iov_base: data.as_ptr() as *mut _, iov_len: data.len() };
        let mut cbuf = vec![0u8; libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut _;
        msg.msg_controllen = cbuf.len() as _;
        let cm = libc::CMSG_FIRSTHDR(&msg);
        (*cm).cmsg_level = libc::SOL_SOCKET;
        (*cm).cmsg_type = libc::SCM_RIGHTS;
        (*cm).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
        std::ptr::copy_nonoverlapping(&fd as *const RawFd as *const u8, libc::CMSG_DATA(cm), std::mem::size_of::<RawFd>());
        assert!(libc::sendmsg(sock.as_raw_fd(), &msg, 0) >= 0);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Door {
    Allow,
    Deny,
}

/// The compositor's end: one cast request per connection. Allowed: the ring and a green picture (RGBA 0,255,0) every
/// 66 ms until `stop` is set (the person pressed Stop: the connection is closed) or the portal closes its end.
fn fake_door(path: &Path, mode: Arc<Mutex<Door>>, stop: Arc<AtomicBool>, requests: Arc<Mutex<Vec<String>>>) {
    let listener = UnixListener::bind(path).unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let (mode, stop, requests) = (mode.clone(), stop.clone(), requests.clone());
            std::thread::spawn(move || {
                let mut line = String::new();
                BufReader::new(conn.try_clone().unwrap()).read_line(&mut line).unwrap();
                requests.lock().unwrap().push(line.trim().to_string());
                if *mode.lock().unwrap() == Door::Deny {
                    let _ = (&conn).write_all(b"{\"ok\":false,\"reason\":\"denied\"}\n");
                    return;
                }
                let (w, h, slots) = (64u32, 48u32, 3usize);
                let slot_len = (w * h * 4) as usize;
                // SAFETY: plain syscalls, the fd is wrapped at once
                let ring = unsafe {
                    let fd = libc::memfd_create(c"test-ring".as_ptr(), libc::MFD_CLOEXEC);
                    std::fs::File::from(OwnedFd::from_raw_fd(fd))
                };
                ring.set_len((slot_len * slots) as u64).unwrap();
                let hello = format!("{{\"ok\":true,\"source\":\"monitor\",\"width\":{w},\"height\":{h},\"slots\":{slots},\"slot_len\":{slot_len},\"fps\":15}}\n");
                send_with_fd(&conn, hello.as_bytes(), ring.as_raw_fd());
                conn.set_nonblocking(true).unwrap();
                let mut seq = 0u64;
                let green = [0u8, 255, 0, 255].repeat((w * h) as usize);
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return; // dropping the connection is Stop
                    }
                    let mut b = [0u8; 8];
                    if let Ok(0) = std::io::Read::read(&mut &conn, &mut b) {
                        return; // the portal closed its end
                    }
                    let slot = (seq % slots as u64) as usize;
                    ring.write_all_at(&green, (slot * slot_len) as u64).unwrap();
                    seq += 1;
                    if (&conn).write_all(format!("{{\"slot\":{slot},\"seq\":{seq}}}\n").as_bytes()).is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(66));
                }
            });
        }
    });
}

/// A consumer on the node id: the first pixels of each of the first `n` frames.
fn consume(node: u32, w: u32, h: u32, n: usize) -> Vec<Vec<u8>> {
    pw::init();
    let ml = pw::main_loop::MainLoop::new(None).unwrap();
    let ctx = pw::context::Context::new(&ml).unwrap();
    let core = ctx.connect(None).unwrap();
    let mut props = properties! { *pw::keys::MEDIA_TYPE => "Video", *pw::keys::MEDIA_CATEGORY => "Capture", *pw::keys::MEDIA_ROLE => "Screen" };
    props.insert(*pw::keys::TARGET_OBJECT, node.to_string());
    let stream = pw::stream::Stream::new(&core, "test-consumer", props).unwrap();
    let got: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
    let (g2, ml2) = (got.clone(), ml.clone());
    let _l = stream
        .add_local_listener_with_user_data(())
        .process(move |s, _| {
            if let Some(mut b) = s.dequeue_buffer() {
                if b.datas_mut().first().map(|d| d.chunk().size()).unwrap_or(0) as usize >= (w * h * 4) as usize {
                    if let Some(px) = b.datas_mut().first_mut().and_then(|d| d.data().map(|x| x[..8].to_vec())) {
                        let mut g = g2.lock().unwrap();
                        g.push(px);
                        if g.len() >= n {
                            ml2.quit();
                        }
                    }
                }
            }
        })
        .register()
        .unwrap();
    let pod = format_pod(w, h, 15);
    let mut params = [Pod::from_bytes(&pod).unwrap()];
    stream.connect(spa::utils::Direction::Input, None, pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS, &mut params).unwrap();
    let ml3 = ml.clone();
    let t = ml.loop_().add_timer(move |_| ml3.quit());
    t.update_timer(Some(Duration::from_secs(12)), None).into_result().unwrap();
    ml.run();
    let r = got.lock().unwrap().clone();
    r
}

type Results = HashMap<String, OwnedValue>;

async fn call(c: &zbus::Connection, method: &str, body: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> (u32, Results) {
    c.call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.ScreenCast"), method, body)
        .await
        .unwrap()
        .body()
        .deserialize::<(u32, Results)>()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_becomes_a_pipewire_node_a_consumer_reads_and_stop_closes_the_session() {
    let Some((_d, addr)) = start_daemons() else { return };
    let dir = tempfile::tempdir().unwrap();
    let door_path = dir.path().join("door.sock");
    let mode = Arc::new(Mutex::new(Door::Allow));
    let stop = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(Mutex::new(vec![]));
    fake_door(&door_path, mode.clone(), stop.clone(), requests.clone());
    let server = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    serve(&server, Config { door: Some(door_path), desktop_json: dir.path().join("desktop.json"), poll: Duration::from_millis(500), ..Default::default() }).await.unwrap();
    let app = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    app.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let proxy = zbus::Proxy::new(&app, BACKEND_NAME, OBJECT_PATH, "org.freedesktop.impl.portal.ScreenCast").await.unwrap();
    assert_eq!(proxy.get_property::<u32>("AvailableSourceTypes").await.unwrap(), 3);
    assert_eq!(proxy.get_property::<u32>("AvailableCursorModes").await.unwrap(), 3);

    let session = "/org/freedesktop/portal/desktop/session/_1_9/s1";
    let h = |n: &str| ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/_1_9/{n}")).unwrap();
    let (r, res) = call(&app, "CreateSession", &(h("r1"), ObjectPath::try_from(session).unwrap(), "org.mozilla.firefox", HashMap::<String, Value<'_>>::new())).await;
    assert_eq!(r, 0);
    assert_eq!(String::try_from(res["session_id"].try_clone().unwrap()).unwrap(), "s1");
    let mut sel: HashMap<String, Value<'_>> = HashMap::new();
    sel.insert("types".into(), Value::from(1u32));
    sel.insert("cursor_mode".into(), Value::from(2u32));
    let (r, _) = call(&app, "SelectSources", &(h("r2"), ObjectPath::try_from(session).unwrap(), "org.mozilla.firefox", sel)).await;
    assert_eq!(r, 0);

    // the session's own Closed signal, to see Stop reach the app
    let sess_proxy = zbus::Proxy::new(&app, BACKEND_NAME, session, "org.freedesktop.impl.portal.Session").await.unwrap();
    let mut closed = sess_proxy.receive_signal("Closed").await.unwrap();

    let (r, res) = call(&app, "Start", &(h("r3"), ObjectPath::try_from(session).unwrap(), "org.mozilla.firefox", "x11:1", HashMap::<String, Value<'_>>::new())).await;
    assert_eq!(r, 0, "Start answered {r}");
    let streams: Vec<(u32, HashMap<String, OwnedValue>)> = res["streams"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(streams.len(), 1);
    let (node, props) = &streams[0];
    let (sw, sh): (i32, i32) = props["size"].try_clone().unwrap().try_into().unwrap();
    assert_eq!((sw, sh), (64, 48));
    assert_eq!(u32::try_from(props["source_type"].try_clone().unwrap()).unwrap(), 1);
    {
        let req = requests.lock().unwrap();
        assert!(req[0].contains("\"op\":\"cast\"") && req[0].contains("org.mozilla.firefox") && req[0].contains("\"source\":\"monitor\"") && req[0].contains("\"cursor\":\"embedded\""), "{req:?}");
    }

    // the consumer: the compositor's green pictures, as BGRx
    let node = *node;
    let frames = tokio::task::spawn_blocking(move || consume(node, 64, 48, 5)).await.unwrap();
    assert!(frames.len() >= 5, "the consumer got {} frames", frames.len());
    assert_eq!(&frames[0][..3], &[0, 255, 0], "a green picture (BGRx green is 0,255,0)");

    // Stop on the pill: the compositor closes its end, the session closes
    stop.store(true, Ordering::Relaxed);
    tokio::time::timeout(Duration::from_secs(10), closed.next()).await.expect("the Closed signal").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_is_cancelled_and_the_apps_close_ends_the_share() {
    let Some((_d, addr)) = start_daemons() else { return };
    let dir = tempfile::tempdir().unwrap();
    let door_path = dir.path().join("door.sock");
    let mode = Arc::new(Mutex::new(Door::Deny));
    let requests = Arc::new(Mutex::new(vec![]));
    fake_door(&door_path, mode.clone(), Arc::new(AtomicBool::new(false)), requests);
    let server = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    serve(&server, Config { door: Some(door_path), desktop_json: dir.path().join("desktop.json"), poll: Duration::from_millis(500), ..Default::default() }).await.unwrap();
    let app = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    app.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let session = "/org/freedesktop/portal/desktop/session/_1_9/s2";
    let h = |n: &str| ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/_1_9/{n}")).unwrap();
    let sp = || ObjectPath::try_from(session).unwrap();
    call(&app, "CreateSession", &(h("q1"), sp(), "a.b", HashMap::<String, Value<'_>>::new())).await;
    let (r, res) = call(&app, "Start", &(h("q2"), sp(), "a.b", "", HashMap::<String, Value<'_>>::new())).await;
    assert_eq!((r, res.len()), (1, 0), "the person said no: Cancelled, no streams");

    // allowed now; the app closes the session
    *mode.lock().unwrap() = Door::Allow;
    let (r, _) = call(&app, "Start", &(h("q3"), sp(), "a.b", "", HashMap::<String, Value<'_>>::new())).await;
    assert_eq!(r, 0);
    app.call_method(Some(BACKEND_NAME), session, Some("org.freedesktop.impl.portal.Session"), "Close", &()).await.unwrap();
    // the session is gone
    assert!(app.call_method(Some(BACKEND_NAME), session, Some("org.freedesktop.impl.portal.Session"), "Close", &()).await.is_err());
}

/// The same share through the REAL xdg-desktop-portal frontend, as a browser asks for it: CreateSession, SelectSources and
/// Start on `org.freedesktop.portal.ScreenCast`, each answered by a Response signal, then a consumer on the node id.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_through_the_real_frontend() {
    let Some((_d, addr)) = start_daemons() else { return };
    let Some(front) = ["/usr/libexec/xdg-desktop-portal", "/usr/lib/xdg-desktop-portal"].iter().map(std::path::PathBuf::from).find(|p| p.exists()) else {
        eprintln!("no xdg-desktop-portal: skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let portals = dir.path().join("portals");
    std::fs::create_dir_all(&portals).unwrap();
    std::fs::copy(data.join("sankasi.portal"), portals.join("sankasi.portal")).unwrap();
    let cfgdir = dir.path().join("config/xdg-desktop-portal");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::copy(data.join("sankasi-portals.conf"), cfgdir.join("sankasi-portals.conf")).unwrap();
    let door_path = dir.path().join("door.sock");
    let stop = Arc::new(AtomicBool::new(false));
    fake_door(&door_path, Arc::new(Mutex::new(Door::Allow)), stop.clone(), Arc::new(Mutex::new(vec![])));
    let server = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    serve(&server, Config { door: Some(door_path), desktop_json: dir.path().join("desktop.json"), poll: Duration::from_millis(500), ..Default::default() }).await.unwrap();
    let fe = Command::new(front)
        .env("XDG_DESKTOP_PORTAL_DIR", &portals)
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .env("XDG_CURRENT_DESKTOP", "sankasi")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    struct K(Child);
    impl Drop for K {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _fe = K(fe);
    let app = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    let mut up = false;
    for _ in 0..100 {
        if app.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &("org.freedesktop.portal.Desktop",)).await.ok().and_then(|m| m.body().deserialize::<bool>().ok()) == Some(true) {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(up, "the frontend did not start");
    let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.freedesktop.portal.Request").unwrap().member("Response").unwrap().build();
    let mut responses = zbus::MessageStream::for_match_rule(rule, &app, None).await.unwrap();
    let sc = |m: &'static str| (Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.portal.ScreenCast"), m);

    // CreateSession(options)
    let mut o: HashMap<&str, Value<'_>> = HashMap::new();
    o.insert("handle_token", Value::from("h1"));
    o.insert("session_handle_token", Value::from("sess1"));
    let (d, p, i, m) = sc("CreateSession");
    app.call_method(d, p, i, m, &(o,)).await.expect("CreateSession through the frontend");
    let msg = tokio::time::timeout(Duration::from_secs(10), responses.next()).await.expect("Response").unwrap().unwrap();
    let (code, res): (u32, Results) = msg.body().deserialize().unwrap();
    assert_eq!(code, 0);
    let session: String = res["session_handle"].try_clone().unwrap().try_into().unwrap();

    // SelectSources(session, options)
    let mut o: HashMap<&str, Value<'_>> = HashMap::new();
    o.insert("handle_token", Value::from("h2"));
    o.insert("types", Value::from(1u32));
    o.insert("cursor_mode", Value::from(1u32));
    let (d, p, i, m) = sc("SelectSources");
    app.call_method(d, p, i, m, &(ObjectPath::try_from(session.as_str()).unwrap(), o)).await.expect("SelectSources");
    let msg = tokio::time::timeout(Duration::from_secs(10), responses.next()).await.expect("Response").unwrap().unwrap();
    assert_eq!(msg.body().deserialize::<(u32, Results)>().unwrap().0, 0);

    // Start(session, parent, options)
    let mut o: HashMap<&str, Value<'_>> = HashMap::new();
    o.insert("handle_token", Value::from("h3"));
    let (d, p, i, m) = sc("Start");
    app.call_method(d, p, i, m, &(ObjectPath::try_from(session.as_str()).unwrap(), "", o)).await.expect("Start");
    let msg = tokio::time::timeout(Duration::from_secs(15), responses.next()).await.expect("Response").unwrap().unwrap();
    let (code, res): (u32, Results) = msg.body().deserialize().unwrap();
    assert_eq!(code, 0, "Start through the frontend");
    let streams: Vec<(u32, HashMap<String, OwnedValue>)> = res["streams"].try_clone().unwrap().try_into().unwrap();
    let node = streams[0].0;
    let frames = tokio::task::spawn_blocking(move || consume(node, 64, 48, 5)).await.unwrap();
    assert!(frames.len() >= 5, "a consumer got {} frames from the node the frontend returned", frames.len());
    assert_eq!(&frames[0][..3], &[0, 255, 0]);
    stop.store(true, Ordering::Relaxed);
}
