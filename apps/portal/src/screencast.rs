//! `org.freedesktop.impl.portal.ScreenCast`: screen and window sharing for browsers, meeting apps and Flatpaks.
//!
//! CreateSession and SelectSources only remember what the app asked for (source types, cursor mode). Start is where
//! the person is asked: the backend sends `{"op":"cast",...}` to the compositor's capture door, which puts the question on
//! its trusted surface; on a yes the compositor sends a memfd ring of pictures and a line per new one. This process turns
//! them into a PipeWire `Video/Source` node (pwcast.rs) and answers the app with its node id. The compositor shows the
//! red "Sharing" pill with Stop while it runs; Stop, a screen lock, the window closing, or the app's Session.Close end it
//! and the node goes away.
use crate::pwcast::{Frame, Publisher};
use crate::request::{self, RESPONSE_CANCELLED, RESPONSE_OK, RESPONSE_OTHER};
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zbus::interface;
use zbus::object_server::{ObjectServer, SignalContext};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub const SOURCE_MONITOR: u32 = 1;
pub const SOURCE_WINDOW: u32 = 2;
pub const CURSOR_HIDDEN: u32 = 1;
pub const CURSOR_EMBEDDED: u32 = 2;

#[derive(Default)]
pub struct Session {
    app_id: String,
    types: u32,
    cursor: u32,
    /// the compositor's end of a running share: shutting it down ends the share
    running: Option<UnixStream>,
    started: bool,
    pending: Option<Arc<Mutex<Attempt>>>,
}

// A blocking consent read must end when Request.Close or Session.Close wins the race.
#[derive(Default)]
struct Attempt {
    cancelled: bool,
    socket: Option<UnixStream>,
}
impl Attempt {
    fn cancel(&mut self) {
        self.cancelled = true;
        if let Some(s) = self.socket.take() { let _ = s.shutdown(std::net::Shutdown::Both); }
    }
}
struct Pending(Arc<Mutex<Attempt>>);
impl Drop for Pending {
    fn drop(&mut self) { self.0.lock().unwrap().cancel(); }
}

pub type Sessions = Arc<Mutex<HashMap<String, Session>>>;

pub struct ScreenCastImpl {
    pub(crate) door: Option<PathBuf>,
    pub(crate) sessions: Sessions,
}

/// `org.freedesktop.impl.portal.Session` at the session handle: the app closes it, or the share ends by itself.
pub struct SessionImpl {
    key: String,
    sessions: Sessions,
}

#[interface(name = "org.freedesktop.impl.portal.Session")]
impl SessionImpl {
    async fn close(&self, #[zbus(object_server)] server: &ObjectServer,
        #[zbus(connection)] conn: &zbus::Connection, #[zbus(header)] header: zbus::message::Header<'_>) {
        if !crate::capture_auth::frontend(conn,&header).await { return; }
        end(&self.sessions, &self.key);
        let _ = server.remove::<SessionImpl, _>(self.key.as_str()).await;
    }

    #[zbus(signal)]
    pub async fn closed(ctxt: &SignalContext<'_>) -> zbus::Result<()>;

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}

/// Forget the session and end its share.
fn end(sessions: &Sessions, key: &str) {
    if let Some(s) = sessions.lock().unwrap().remove(key) {
        if let Some(p) = s.pending { p.lock().unwrap().cancel(); }
        if let Some(c) = s.running {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// What a share asks of the compositor: just the whole screen when that is all the app allows, else the person picks on the
/// compositor's trusted list (the screen and/or the windows the app allows).
pub fn source_of(types: u32) -> &'static str {
    match types & (SOURCE_MONITOR | SOURCE_WINDOW) {
        0 | SOURCE_MONITOR => "monitor",
        _ => "pick",
    }
}

fn opt_u32(o: &HashMap<String, OwnedValue>, k: &str) -> Option<u32> {
    match o.get(k).map(|v| &**v) {
        Some(Value::U32(n)) => Some(*n),
        _ => None,
    }
}

/// The compositor said yes: its first line and the ring.
struct Hello {
    width: u32,
    height: u32,
    slots: usize,
    slot_len: usize,
    fps: u32,
    monitor: bool,
}

fn hello_of(line: &str) -> Result<Hello, String> {
    let v: Json = serde_json::from_str(line.trim()).map_err(|e| format!("bad answer from the compositor: {e}"))?;
    if v["ok"] != true {
        return Err(v["reason"].as_str().unwrap_or("refused").to_string());
    }
    let n = |k: &str| v[k].as_u64().ok_or_else(|| format!("no {k}"));
    Ok(Hello { width: n("width")? as u32, height: n("height")? as u32, slots: n("slots")? as usize, slot_len: n("slot_len")? as usize, fps: n("fps")? as u32, monitor: v["source"] == "monitor" })
}

/// What `begin` hands back.
pub struct Started {
    pub node_id: u32,
    pub width: u32,
    pub height: u32,
    pub monitor: bool,
}

/// Blocking: connect to the door, ask, wait for the person, start the PipeWire node, and run the pump thread that copies
/// each announced picture into it. `on_end` is called once when the share is over, whoever ended it. The returned
/// stream is the compositor's end (shut it down to stop).
pub fn begin(door: &std::path::Path, app: &str, types: u32, cursor: u32, node_name: &str, on_end: impl FnOnce() + Send + 'static) -> Result<(Started, UnixStream), String> {
    begin_cancellable(door, app, types, cursor, node_name, on_end, None)
}

fn begin_cancellable(door: &std::path::Path, app: &str, types: u32, cursor: u32, node_name: &str, on_end: impl FnOnce() + Send + 'static, pending: Option<&Arc<Mutex<Attempt>>>) -> Result<(Started, UnixStream), String> {
    let stream = UnixStream::connect(door).map_err(|e| format!("the compositor's capture door is not there: {e}"))?;
    if let Some(p) = pending {
        let mut p = p.lock().unwrap();
        if p.cancelled { return Err("cancelled".into()); }
        p.socket = Some(stream.try_clone().map_err(|e| e.to_string())?);
    }
    let req = json!({"op": "cast", "app": app, "source": source_of(types), "types": if types == 0 { SOURCE_MONITOR } else { types }, "cursor": if cursor & CURSOR_EMBEDDED != 0 { "embedded" } else { "hidden" }, "fps": 15});
    (&stream).write_all(format!("{req}\n").as_bytes()).map_err(|e| e.to_string())?;
    // the person may take a while to answer: no read timeout
    let (first, fd): (Vec<u8>, Option<OwnedFd>) = crate::door::recv_with_fd(&stream).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&first).to_string();
    let (line, rest) = match text.split_once('\n') {
        Some((l, r)) => (l.to_string(), r.to_string()),
        None => (text.clone(), String::new()),
    };
    let hello = hello_of(&line)?;
    let ring = std::fs::File::from(fd.ok_or("the compositor sent no frames")?);
    let publisher = Publisher::start(node_name, hello.width, hello.height, hello.fps)?;
    let node_id = publisher.node_id(std::time::Duration::from_secs(5)).ok_or("PipeWire made no node")?;
    let ctl = stream.try_clone().map_err(|e| e.to_string())?;
    let (w, h) = (hello.width, hello.height);
    let monitor = hello.monitor;
    std::thread::Builder::new()
        .name("portal-cast-pump".into())
        .spawn(move || {
            let mut pending = rest;
            let mut reader = BufReader::new(stream);
            let mut buf = vec![0u8; hello.slot_len];
            let mut handle = |line: &str| {
                if let Ok(v) = serde_json::from_str::<Json>(line.trim()) {
                    if let Some(slot) = v["slot"].as_u64().filter(|s| (*s as usize) < hello.slots) {
                        if ring.read_exact_at(&mut buf, slot * hello.slot_len as u64).is_ok() {
                            publisher.push(Frame::from_rgba(w, h, &buf));
                        }
                    }
                }
            };
            for l in pending.lines() {
                handle(l);
            }
            pending.clear();
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => handle(&line),
                }
            }
            drop(publisher);
            on_end();
        })
        .map_err(|e| e.to_string())?;
    Ok((Started { node_id, width: w, height: h, monitor }, ctl))
}

#[interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl ScreenCastImpl {
    async fn create_session(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: String,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !crate::capture_auth::frontend(conn, &header).await {return (RESPONSE_CANCELLED,HashMap::new());}
        let key = session_handle.to_string();
        {
            let mut sessions = self.sessions.lock().unwrap();
            if sessions.contains_key(&key) { return (RESPONSE_OTHER, HashMap::new()); }
            sessions.insert(key.clone(), Session { app_id, types: SOURCE_MONITOR, cursor: CURSOR_HIDDEN, ..Default::default() });
        }
        let _ = server.at(&session_handle, SessionImpl { key: key.clone(), sessions: self.sessions.clone() }).await;
        let mut r = HashMap::new();
        r.insert("session_id".to_string(), OwnedValue::try_from(Value::from(key.rsplit('/').next().unwrap_or("").to_string())).unwrap());
        (RESPONSE_OK, r)
    }

    async fn select_sources(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !crate::capture_auth::frontend(conn, &header).await {return (RESPONSE_CANCELLED,HashMap::new());}
        let mut sessions = self.sessions.lock().unwrap();
        let Some(s) = sessions.get_mut(session_handle.as_str()) else { return (RESPONSE_OTHER, HashMap::new()) };
        if s.app_id != app_id || s.started {return (RESPONSE_OTHER,HashMap::new());}
        if let Some(t) = opt_u32(&options, "types") {
            s.types = t & (SOURCE_MONITOR | SOURCE_WINDOW);
        }
        if let Some(c) = opt_u32(&options, "cursor_mode") {
            s.cursor = c;
        }
        (RESPONSE_OK, HashMap::new())
    }

    #[allow(clippy::too_many_arguments)]
    async fn start(
        &self,
        handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !crate::capture_auth::frontend(conn, &header).await {return (RESPONSE_CANCELLED,HashMap::new());}
        let key = session_handle.to_string();
        let Some(door) = self.door.clone() else {
            log::warn!("ScreenCast: no capture door configured");
            return (RESPONSE_OTHER, HashMap::new());
        };
        let pending = Pending(Arc::new(Mutex::new(Attempt::default())));
        let (types, cursor) = {
            let mut sessions = self.sessions.lock().unwrap();
            let Some(s) = sessions.get_mut(&key) else { return (RESPONSE_OTHER, HashMap::new()); };
            if s.app_id != app_id || s.started { return (RESPONSE_OTHER, HashMap::new()); }
            s.started = true;
            s.pending = Some(pending.0.clone());
            (s.types, s.cursor)
        };
        let attempt = pending.0.clone();
        let (end_tx, mut end_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let name = format!("sankasi-screencast-{}", key.rsplit('/').next().unwrap_or("0"));
        let app = app_id.clone();
        let work = async move {
            tokio::task::spawn_blocking(move || begin_cancellable(&door, &app, types, cursor, &name, move || {
                let _ = end_tx.send(());
            }, Some(&attempt)))
            .await
            .map_err(|e| e.to_string())?
        };
        let result = request::run(server, &handle, work).await;
        if !matches!(result, Some(Ok(_))) {
            pending.0.lock().unwrap().cancel();
            if let Some(s) = self.sessions.lock().unwrap().get_mut(&key).filter(|s| s.pending.as_ref().is_some_and(|p| Arc::ptr_eq(p, &pending.0))) {
                s.pending = None;
                s.started = false;
            }
        }
        match result {
            None => (RESPONSE_OTHER, HashMap::new()),
            Some(Err(why)) => {
                log::info!("ScreenCast for {app_id}: {why}");
                // the person said no, or never answered: the app is told it was cancelled
                if why == "denied" || why == "no answer" {
                    (RESPONSE_CANCELLED, HashMap::new())
                } else {
                    (RESPONSE_OTHER, HashMap::new())
                }
            }
            Some(Ok((started, ctl))) => {
                {
                    let mut sessions = self.sessions.lock().unwrap();
                    let Some(s) = sessions.get_mut(&key).filter(|s| s.pending.as_ref().is_some_and(|p| Arc::ptr_eq(p, &pending.0))) else {
                        let _ = ctl.shutdown(std::net::Shutdown::Both);
                        return (RESPONSE_CANCELLED, HashMap::new());
                    };
                    pending.0.lock().unwrap().socket = None;
                    s.pending = None;
                    s.running = Some(ctl);
                }
                // when the share ends by itself (Stop on the pill, a lock...), the session closes: Closed, then gone
                let (sessions, key2, conn2) = (self.sessions.clone(), key.clone(), conn.clone());
                tokio::spawn(async move {
                    if end_rx.recv().await.is_some() {
                        let had = sessions.lock().unwrap().contains_key(&key2);
                        end(&sessions, &key2);
                        if had {
                            if let Ok(ctxt) = SignalContext::new(&conn2, key2.as_str()) {
                                let _ = SessionImpl::closed(&ctxt).await;
                            }
                            let _ = conn2.object_server().remove::<SessionImpl, _>(key2.as_str()).await;
                        }
                    }
                });
                let mut props: HashMap<String, OwnedValue> = HashMap::new();
                props.insert("position".into(), OwnedValue::try_from(Value::from((0i32, 0i32))).unwrap());
                props.insert("size".into(), OwnedValue::try_from(Value::from((started.width as i32, started.height as i32))).unwrap());
                props.insert("source_type".into(), OwnedValue::try_from(Value::from(if started.monitor { SOURCE_MONITOR } else { SOURCE_WINDOW })).unwrap());
                let streams: Vec<(u32, HashMap<String, OwnedValue>)> = vec![(started.node_id, props)];
                let mut r: HashMap<String, OwnedValue> = HashMap::new();
                r.insert("streams".into(), OwnedValue::try_from(Value::from(streams)).unwrap());
                (RESPONSE_OK, r)
            }
        }
    }

    #[zbus(property)]
    fn available_source_types(&self) -> u32 {
        SOURCE_MONITOR | SOURCE_WINDOW
    }

    #[zbus(property)]
    fn available_cursor_modes(&self) -> u32 {
        CURSOR_HIDDEN | CURSOR_EMBEDDED
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_follows_what_the_app_allows() {
        assert_eq!(source_of(SOURCE_MONITOR), "monitor");
        assert_eq!(source_of(SOURCE_MONITOR | SOURCE_WINDOW), "pick", "the person chooses when both are allowed");
        assert_eq!(source_of(SOURCE_WINDOW), "pick", "and among the windows when only they are");
        assert_eq!(source_of(0), "monitor");
    }

    #[test]
    fn the_compositors_first_line_is_read_and_a_refusal_is_its_reason() {
        let h = hello_of(r#"{"ok":true,"source":"monitor","width":1920,"height":1080,"slots":3,"slot_len":8294400,"fps":15}"#).unwrap();
        assert_eq!((h.width, h.height, h.slots, h.fps, h.monitor), (1920, 1080, 3, 15, true));
        assert_eq!(hello_of(r#"{"ok":false,"reason":"denied"}"#).err().as_deref(), Some("denied"));
        assert!(hello_of("garbage").is_err());
    }
}
