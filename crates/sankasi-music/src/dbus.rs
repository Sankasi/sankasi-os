//! The D-Bus binding of the MPRIS object (BL2959): `org.mpris.MediaPlayer2.sankasi-music` on the session bus, the two interfaces at
//! `/org/mpris/MediaPlayer2`, served by zbus on a thread of its own so the app never waits on the bus. The object is [`crate::mpris::Mpris`]
//! behind a mutex; every call here takes the lock, does one thing and emits the signals the object queued (`Seeked`, `PropertiesChanged`).
use crate::mpris::{Call, CallError, Mpris, Signal, Value, BUS_NAME, OBJECT_PATH};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::object_server::SignalContext;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value as ZValue};

pub type Shared = Arc<Mutex<Mpris>>;

fn z(v: Value) -> OwnedValue {
    let zv: ZValue = match v {
        Value::Bool(b) => ZValue::from(b),
        Value::I64(i) => ZValue::from(i),
        Value::F64(f) => ZValue::from(f),
        Value::Str(s) => ZValue::from(s),
        Value::StrArray(a) => ZValue::from(a),
        Value::ObjectPath(p) => ZValue::from(ObjectPath::try_from(p).unwrap_or_else(|_| ObjectPath::from_static_str_unchecked("/"))),
        Value::Dict(d) => {
            let m: HashMap<String, OwnedValue> = d.into_iter().map(|(k, v)| (k, z(v))).collect();
            ZValue::from(m)
        }
    };
    OwnedValue::try_from(zv).unwrap_or_else(|_| OwnedValue::from(0u8))
}

const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

fn bool_of(m: &Mpris, i: &str, n: &str) -> bool {
    matches!(m.get(i, n), Some(Value::Bool(true)))
}

fn f64_of(m: &Mpris, n: &str) -> f64 {
    match m.get(PLAYER, n) {
        Some(Value::F64(f)) => f,
        _ => 0.0,
    }
}

fn str_of(m: &Mpris, i: &str, n: &str) -> String {
    match m.get(i, n) {
        Some(Value::Str(s)) => s,
        _ => String::new(),
    }
}

struct Root {
    m: Shared,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        let _ = self.m.lock().unwrap().call(Call::Raise);
    }
    fn quit(&self) {
        let _ = self.m.lock().unwrap().call(Call::Quit);
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), ROOT, "CanQuit")
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), ROOT, "CanRaise")
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> String {
        str_of(&self.m.lock().unwrap(), ROOT, "Identity")
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        str_of(&self.m.lock().unwrap(), ROOT, "DesktopEntry")
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".into()]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        match self.m.lock().unwrap().get(ROOT, "SupportedMimeTypes") {
            Some(Value::StrArray(a)) => a,
            _ => vec![],
        }
    }
}

struct Player {
    m: Shared,
}

/// Emit what the object queued: `Seeked` as the signal, the property names as `PropertiesChanged`.
async fn flush(m: &Shared, ctxt: &SignalContext<'_>) {
    let signals = m.lock().unwrap().take_signals();
    for s in signals {
        match s {
            Signal::Seeked(pos) => {
                let _ = Player::seeked(ctxt, pos).await;
            }
            Signal::PropertiesChanged(names) => {
                let values: HashMap<String, OwnedValue> = {
                    let g = m.lock().unwrap();
                    names.iter().filter_map(|n| g.get(PLAYER, n).map(|v| (n.clone(), z(v)))).collect()
                };
                let owned: Vec<(String, ZValue)> = values.iter().map(|(k, v)| (k.clone(), ZValue::from(v.try_clone().unwrap_or_else(|_| OwnedValue::from(0u8))))).collect();
                let changed: HashMap<&str, &ZValue> = owned.iter().map(|(k, v)| (k.as_str(), v)).collect();
                let _ = zbus::fdo::Properties::properties_changed(ctxt, zbus::names::InterfaceName::from_static_str_unchecked(PLAYER), &changed, &[]).await;
            }
        }
    }
}

fn err(e: CallError) -> zbus::fdo::Error {
    match e {
        CallError::NoSuchTrack => zbus::fdo::Error::InvalidArgs("no such track".into()),
        CallError::NotSeekable => zbus::fdo::Error::Failed("nothing to seek".into()),
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn next(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::Next);
        flush(&self.m, &ctxt).await;
    }
    async fn previous(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::Previous);
        flush(&self.m, &ctxt).await;
    }
    async fn pause(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::Pause);
        flush(&self.m, &ctxt).await;
    }
    async fn play_pause(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::PlayPause);
        flush(&self.m, &ctxt).await;
    }
    async fn stop(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::Stop);
        flush(&self.m, &ctxt).await;
    }
    async fn play(&self, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let _ = self.m.lock().unwrap().call(Call::Play);
        flush(&self.m, &ctxt).await;
    }
    async fn seek(&self, offset: i64, #[zbus(signal_context)] ctxt: SignalContext<'_>) -> zbus::fdo::Result<()> {
        let r = self.m.lock().unwrap().call(Call::Seek(offset));
        flush(&self.m, &ctxt).await;
        r.map_err(err)
    }
    async fn set_position(&self, track: ObjectPath<'_>, position: i64, #[zbus(signal_context)] ctxt: SignalContext<'_>) -> zbus::fdo::Result<()> {
        let r = self.m.lock().unwrap().call(Call::SetPosition(track.to_string(), position));
        flush(&self.m, &ctxt).await;
        r.map_err(err)
    }
    fn open_uri(&self, _uri: String) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported("OpenUri".into()))
    }
    #[zbus(signal)]
    async fn seeked(ctxt: &SignalContext<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> String {
        str_of(&self.m.lock().unwrap(), PLAYER, "PlaybackStatus")
    }
    #[zbus(property)]
    fn loop_status(&self) -> String {
        str_of(&self.m.lock().unwrap(), PLAYER, "LoopStatus")
    }
    #[zbus(property)]
    fn set_loop_status(&self, v: String) {
        self.m.lock().unwrap().set(PLAYER, "LoopStatus", Value::Str(v));
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        f64_of(&self.m.lock().unwrap(), "Rate")
    }
    #[zbus(property)]
    fn set_rate(&self, _v: f64) {}
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "Shuffle")
    }
    #[zbus(property)]
    fn set_shuffle(&self, v: bool) {
        self.m.lock().unwrap().set(PLAYER, "Shuffle", Value::Bool(v));
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.m.lock().unwrap().metadata().into_iter().map(|(k, v)| (k, z(v))).collect()
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        f64_of(&self.m.lock().unwrap(), "Volume")
    }
    #[zbus(property)]
    fn set_volume(&self, v: f64) {
        self.m.lock().unwrap().set(PLAYER, "Volume", Value::F64(v));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        match self.m.lock().unwrap().get(PLAYER, "Position") {
            Some(Value::I64(p)) => p,
            _ => 0,
        }
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "CanGoNext")
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "CanGoPrevious")
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "CanPlay")
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "CanPause")
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        bool_of(&self.m.lock().unwrap(), PLAYER, "CanSeek")
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Serve `m` on the bus at `address` (None: the session bus). The returned guard keeps the name; dropping it stops the thread.
pub struct Service {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Service {
    pub fn start(m: Shared, address: Option<&str>) -> Result<Service, String> {
        let address = address.map(str::to_string);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("music-mpris".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.to_string()));
                        return;
                    }
                };
                rt.block_on(async move {
                    let builder = match &address {
                        Some(a) => zbus::connection::Builder::address(a.as_str()),
                        None => zbus::connection::Builder::session(),
                    };
                    let conn = async {
                        builder?
                            .name(BUS_NAME)?
                            .serve_at(OBJECT_PATH, Root { m: m.clone() })?
                            .serve_at(OBJECT_PATH, Player { m: m.clone() })?
                            .build()
                            .await
                    }
                    .await;
                    match conn {
                        Ok(conn) => {
                            let _ = ready_tx.send(Ok(()));
                            // changes the app makes itself (its own scrub bar, a track ending) are flushed from here every 200 ms
                            let ctxt = SignalContext::new(&conn, OBJECT_PATH).ok();
                            let mut stop_rx = stop_rx;
                            loop {
                                tokio::select! {
                                    _ = &mut stop_rx => break,
                                    _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                                        if let Some(c) = &ctxt {
                                            flush(&m, c).await;
                                        }
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e.to_string()));
                        }
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Service { stop: Some(stop_tx), thread: Some(thread) }),
            Ok(Err(e)) => Err(e),
            Err(e) => Err(e.to_string()),
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[allow(dead_code)]
fn _path(p: OwnedObjectPath) -> String {
    p.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Player as KPlayer, Status};
    use crate::queue::Queue;
    use crate::Track;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};

    struct Bus(Child);
    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn private_bus() -> (Bus, String) {
        let mut child = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("private test bus");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
        (Bus(child), address.trim().to_string())
    }

    fn t(i: usize, secs: u64) -> Track {
        Track { path: PathBuf::from(format!("/m/{i}.mp3")), title: format!("Song {i}"), artist: "Miles Davis".into(), album: "Kind of Blue".into(), album_artist: "Miles Davis".into(), year: 1959, track_no: i as u32, disc_no: 1, duration_ms: secs * 1000, disc_id: None, modified: 0, size: 0, added: 0, cover: None }
    }

    fn shared() -> Shared {
        let mut q = Queue::new(1);
        q.add_all([t(1, 300), t(2, 200), t(3, 100)]);
        q.current = Some(0);
        let mut p = KPlayer::new(q);
        p.status = Status::Playing;
        Arc::new(Mutex::new(Mpris::new(p)))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_object_is_served_on_a_real_bus_properties_methods_and_the_seeked_signal() {
        let (_bus, address) = private_bus();
        let m = shared();
        let _svc = Service::start(m.clone(), Some(&address)).expect("served");
        let client = zbus::connection::Builder::address(address.as_str()).unwrap().build().await.unwrap();
        let proxy = zbus::proxy::Builder::<zbus::Proxy>::new(&client).destination(BUS_NAME).unwrap().path(OBJECT_PATH).unwrap().interface(PLAYER).unwrap().cache_properties(zbus::proxy::CacheProperties::No).build().await.unwrap();
        let root = zbus::Proxy::new(&client, BUS_NAME, OBJECT_PATH, ROOT).await.unwrap();
        assert_eq!(root.get_property::<String>("Identity").await.unwrap(), "Music");
        assert!(root.get_property::<bool>("CanRaise").await.unwrap());
        assert_eq!(proxy.get_property::<String>("PlaybackStatus").await.unwrap(), "Playing");
        let md: HashMap<String, OwnedValue> = proxy.get_property("Metadata").await.unwrap();
        assert_eq!(<&str>::try_from(&md["xesam:title"]).unwrap(), "Song 1");
        let artist = Vec::<String>::try_from(md["xesam:artist"].try_clone().unwrap()).unwrap();
        assert_eq!(artist, ["Miles Davis"]);
        assert_eq!(i64::try_from(&md["mpris:length"]).unwrap(), 300_000_000);
        // Seek +60 s: the position moves and Seeked arrives
        use futures_util::StreamExt;
        let mut seeked = proxy.receive_signal("Seeked").await.unwrap();
        proxy.call_method("Seek", &(60_000_000i64,)).await.unwrap();
        assert_eq!(proxy.get_property::<i64>("Position").await.unwrap(), 60_000_000);
        let sig = tokio::time::timeout(std::time::Duration::from_secs(3), seeked.next()).await.expect("the Seeked signal").unwrap();
        assert_eq!(sig.body().deserialize::<i64>().unwrap(), 60_000_000);
        // PlayPause pauses; Next moves the track
        proxy.call_method("PlayPause", &()).await.unwrap();
        assert_eq!(proxy.get_property::<String>("PlaybackStatus").await.unwrap(), "Paused");
        proxy.call_method("Next", &()).await.unwrap();
        let md: HashMap<String, OwnedValue> = proxy.get_property("Metadata").await.unwrap();
        assert_eq!(<&str>::try_from(&md["xesam:title"]).unwrap(), "Song 2");
        // the writable properties
        proxy.set_property("Volume", 0.4f64).await.unwrap();
        assert_eq!(proxy.get_property::<f64>("Volume").await.unwrap(), 0.4);
        // Raise and Quit reach the app
        root.call_method("Raise", &()).await.unwrap();
        assert!(m.lock().unwrap().raise_requested);
        root.call_method("Quit", &()).await.unwrap();
        assert!(m.lock().unwrap().quit_requested);
        assert_eq!(m.lock().unwrap().player.status, Status::Stopped);
        // a bad track id is an error to the caller
        assert!(proxy.call_method("SetPosition", &(ObjectPath::try_from("/wrong").unwrap(), 1i64)).await.is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_scrub_made_by_the_app_itself_emits_seeked_from_the_flush_loop() {
        let (_bus, address) = private_bus();
        let m = shared();
        let _svc = Service::start(m.clone(), Some(&address)).unwrap();
        let client = zbus::connection::Builder::address(address.as_str()).unwrap().build().await.unwrap();
        let proxy = zbus::proxy::Builder::<zbus::Proxy>::new(&client).destination(BUS_NAME).unwrap().path(OBJECT_PATH).unwrap().interface(PLAYER).unwrap().cache_properties(zbus::proxy::CacheProperties::No).build().await.unwrap();
        use futures_util::StreamExt;
        let mut seeked = proxy.receive_signal("Seeked").await.unwrap();
        m.lock().unwrap().position_changed(90_000_000);
        let sig = tokio::time::timeout(std::time::Duration::from_secs(3), seeked.next()).await.expect("the signal within a flush").unwrap();
        assert_eq!(sig.body().deserialize::<i64>().unwrap(), 90_000_000);
    }
}
