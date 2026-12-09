//! The `org.freedesktop.PolicyKit1.AuthenticationAgent` D-Bus object and its registration with polkitd.

use std::collections::HashMap;
#[allow(unused_imports)]
use std::time::Duration;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use zbus::zvariant::{OwnedValue, Value};

use crate::dialog::{AuthRequest, Identity, Outcome};

pub const AGENT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent";

/// A request on its way to the UI thread.
pub struct UiRequest {
    pub request: AuthRequest,
    /// The UI answers here; dropping it counts as cancelled.
    pub reply: tokio::sync::oneshot::Sender<Outcome>,
    /// Set when polkit cancels the request (`CancelAuthentication`).
    pub cancelled: Arc<AtomicBool>,
}

/// Errors the agent returns to polkitd.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The user cancelled (polkit treats this as a refusal, not a failure).
    Cancelled(String),
    Failed(String),
}

/// The exported object.
pub struct AuthAgent {
    tx: std::sync::mpsc::Sender<UiRequest>,
    pending: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    /// Wakes the UI thread (a byte on its wake socket).
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl AuthAgent {
    pub fn new(tx: std::sync::mpsc::Sender<UiRequest>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { tx, pending: Arc::new(Mutex::new(HashMap::new())), wake }
    }
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl AuthAgent {
    /// polkitd asks the agent to authenticate one of `identities`. Returns when the user has authenticated
    /// (the helper has already told polkitd), or an error when they cancelled.
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), AgentError> {
        let ids = resolve_identities(&identities);
        log::info!("BeginAuthentication {} cookie={} identities={:?}", action_id, cookie, ids);
        if ids.is_empty() {
            return Err(AgentError::Failed("no usable identity to authenticate".into()));
        }
        // BL3250: there is deliberately no agent-side "already authenticated, answer Ok" shortcut. polkitd counts an authentication only
        // when the setuid helper reports it for this cookie; an agent that returns Ok on its own is answered "Not authorized" (checked
        // against polkitd 126 with a stand-in agent, 30 Nov). The 5-minute window belongs to polkitd (`auth_admin_keep` / `auth_self_keep`
        // actions are kept for 5 minutes per action and caller and polkitd does not ask the agent again within it).
        let (reply, rx) = tokio::sync::oneshot::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.pending.lock().unwrap().insert(cookie.clone(), cancelled.clone());
        let req = UiRequest { request: AuthRequest { action_id: action_id.clone(), message, icon_name, cookie: cookie.clone(), identities: ids.clone() }, reply, cancelled };
        if self.tx.send(req).is_err() {
            self.pending.lock().unwrap().remove(&cookie);
            return Err(AgentError::Failed("the agent's UI is not running".into()));
        }
        (self.wake)();
        let outcome = rx.await;
        self.pending.lock().unwrap().remove(&cookie);
        match outcome {
            Ok(Outcome::Authenticated) => Ok(()),
            Ok(Outcome::Cancelled) | Err(_) => Err(AgentError::Cancelled("Authentication cancelled".into())),
        }
    }

    /// polkitd withdraws a request (the caller went away).
    async fn cancel_authentication(&self, cookie: String) {
        log::info!("CancelAuthentication cookie={}", cookie);
        if let Some(flag) = self.pending.lock().unwrap().get(&cookie) {
            flag.store(true, Ordering::SeqCst);
        }
        (self.wake)();
    }
}

/// `unix-user` identities by uid; `unix-group` identities expand to the group's members.
pub fn resolve_identities(raw: &[(String, HashMap<String, OwnedValue>)]) -> Vec<Identity> {
    let mut out: Vec<Identity> = Vec::new();
    let mut push = |uid: u32, name: String| {
        if !out.iter().any(|i| i.uid == uid) {
            out.push(Identity { uid, name });
        }
    };
    for (kind, details) in raw {
        match kind.as_str() {
            "unix-user" => {
                if let Some(uid) = details.get("uid").and_then(|v| v.try_clone().ok()).and_then(|v| u32::try_from(v).ok()) {
                    if let Some(name) = username_for_uid(uid) {
                        push(uid, name);
                    }
                }
            }
            "unix-group" => {
                if let Some(gid) = details.get("gid").and_then(|v| v.try_clone().ok()).and_then(|v| u32::try_from(v).ok()) {
                    for name in group_members(gid) {
                        if let Some(uid) = uid_for_username(&name) {
                            push(uid, name);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub fn username_for_uid(uid: u32) -> Option<String> {
    let mut buf = vec![0u8; 4096];
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut res: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res) };
    if rc != 0 || res.is_null() {
        return None;
    }
    Some(unsafe { std::ffi::CStr::from_ptr(pwd.pw_name) }.to_string_lossy().into_owned())
}

pub fn uid_for_username(name: &str) -> Option<u32> {
    let c = std::ffi::CString::new(name).ok()?;
    let mut buf = vec![0u8; 4096];
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut res: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe { libc::getpwnam_r(c.as_ptr(), &mut pwd, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res) };
    (rc == 0 && !res.is_null()).then_some(pwd.pw_uid)
}

pub fn group_members(gid: u32) -> Vec<String> {
    let mut buf = vec![0u8; 16384];
    let mut grp: libc::group = unsafe { std::mem::zeroed() };
    let mut res: *mut libc::group = std::ptr::null_mut();
    let rc = unsafe { libc::getgrgid_r(gid, &mut grp, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res) };
    if rc != 0 || res.is_null() {
        return Vec::new();
    }
    let mut v = Vec::new();
    let mut p = grp.gr_mem;
    unsafe {
        while !p.is_null() && !(*p).is_null() {
            v.push(std::ffi::CStr::from_ptr(*p).to_string_lossy().into_owned());
            p = p.add(1);
        }
    }
    v
}

/// The logind session this process belongs to: `XDG_SESSION_ID`, else `/proc/self/sessionid`.
pub fn current_session_id() -> Option<String> {
    if let Ok(s) = std::env::var("XDG_SESSION_ID") {
        if !s.is_empty() {
            return Some(s);
        }
    }
    let s = std::fs::read_to_string("/proc/self/sessionid").ok()?;
    let s = s.trim();
    (!s.is_empty() && s != "4294967295").then(|| s.to_string())
}

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    fn register_authentication_agent(&self, subject: (&str, HashMap<&str, Value<'_>>), locale: &str, object_path: &str) -> zbus::Result<()>;
    fn unregister_authentication_agent(&self, subject: (&str, HashMap<&str, Value<'_>>), object_path: &str) -> zbus::Result<()>;
}

/// Register the agent object at `path` with polkitd for logind session `session_id`.
pub async fn register(conn: &zbus::Connection, session_id: &str, locale: &str, path: &str) -> zbus::Result<()> {
    let proxy = AuthorityProxy::new(conn).await?;
    let mut subject: HashMap<&str, Value<'_>> = HashMap::new();
    subject.insert("session-id", Value::from(session_id));
    proxy.register_authentication_agent(("unix-session", subject), locale, path).await
}

/// Serve the agent object on `conn` (at [`AGENT_PATH`]).
pub async fn serve(conn: &zbus::Connection, agent: AuthAgent) -> zbus::Result<()> {
    conn.object_server().at(AGENT_PATH, agent).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A peer-to-peer connection pair (no bus daemon needed): `server` serves objects, `client` calls them.
    async fn pair(setup: impl FnOnce(zbus::connection::Builder<'static>) -> zbus::connection::Builder<'static>) -> (zbus::Connection, zbus::Connection) {
        let (a, b) = tokio::net::UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        let server = zbus::connection::Builder::unix_stream(a).server(guid).unwrap().p2p();
        let server = setup(server).build();
        let client = zbus::connection::Builder::unix_stream(b).p2p().build();
        let (s, c) = futures_util::future::join(server, client).await;
        (s.unwrap(), c.unwrap())
    }

    /// A stand-in for polkitd's Authority that records what the agent registers.
    struct FakeAuthority {
        seen: Arc<Mutex<Vec<(String, String, String, String)>>>,
    }

    #[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
    impl FakeAuthority {
        async fn register_authentication_agent(&self, subject: (String, HashMap<String, OwnedValue>), locale: String, object_path: String) {
            let sid = subject.1.get("session-id").and_then(|v| v.try_clone().ok()).and_then(|v| String::try_from(v).ok()).unwrap_or_default();
            self.seen.lock().unwrap().push((subject.0, sid, locale, object_path));
        }
    }

    /// The agent registers with polkitd for its logind session at the well-known object path.
    #[tokio::test]
    async fn the_agent_registers_with_the_authority() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let (_server, client) = pair(move |b| b.serve_at("/org/freedesktop/PolicyKit1/Authority", FakeAuthority { seen: seen2 }).unwrap()).await;
        register(&client, "c3", "en_US.UTF-8", AGENT_PATH).await.unwrap();
        assert_eq!(
            seen.lock().unwrap().clone(),
            vec![("unix-session".to_string(), "c3".to_string(), "en_US.UTF-8".to_string(), AGENT_PATH.to_string())]
        );
    }

    fn agent_pair_setup() -> (std::sync::mpsc::Receiver<UiRequest>, Arc<std::sync::atomic::AtomicUsize>, AuthAgent) {
        let (tx, rx) = std::sync::mpsc::channel();
        let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let w = wakes.clone();
        let agent = AuthAgent::new(tx, Arc::new(move || { w.fetch_add(1, Ordering::SeqCst); }));
        (rx, wakes, agent)
    }

    async fn begin(client: &zbus::Connection, cookie: &str) -> zbus::Result<()> {
        let uid = unsafe { libc::getuid() };
        let mut det: HashMap<String, Value<'_>> = HashMap::new();
        det.insert("uid".into(), Value::from(uid));
        let ids: Vec<(String, HashMap<String, Value<'_>>)> = vec![("unix-user".into(), det)];
        let details: HashMap<String, String> = HashMap::new();
        let p = zbus::Proxy::new(client, "org.freedesktop.PolicyKit1.Test", AGENT_PATH, "org.freedesktop.PolicyKit1.AuthenticationAgent").await?;
        p.call::<_, _, ()>("BeginAuthentication", &("org.example.action", "Do the thing", "", details, cookie, ids)).await
    }

    /// BeginAuthentication reaches the UI with the action, message and identities and returns Ok on success.
    #[tokio::test]
    async fn begin_authentication_goes_to_the_ui_and_returns_when_authenticated() {
        let (rx, wakes, agent) = agent_pair_setup();
        let (_s, client) = pair(move |b| b.serve_at(AGENT_PATH, agent).unwrap()).await;
        let call = tokio::spawn(async move { begin(&client, "ck1").await });
        let req = tokio::task::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
        assert_eq!(req.request.action_id, "org.example.action");
        assert_eq!(req.request.message, "Do the thing");
        assert_eq!(req.request.cookie, "ck1");
        assert!(!req.request.identities.is_empty(), "the caller's own uid resolves to a user");
        assert!(wakes.load(Ordering::SeqCst) >= 1, "the UI was woken");
        req.reply.send(Outcome::Authenticated).unwrap();
        call.await.unwrap().expect("Ok when authenticated");
    }

    /// Cancel from the dialog returns the polkit Cancelled error.
    #[tokio::test]
    async fn a_cancelled_dialog_returns_the_cancelled_error() {
        let (rx, _wakes, agent) = agent_pair_setup();
        let (_s, client) = pair(move |b| b.serve_at(AGENT_PATH, agent).unwrap()).await;
        let call = tokio::spawn(async move { begin(&client, "ck2").await });
        let req = tokio::task::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
        req.reply.send(Outcome::Cancelled).unwrap();
        let err = call.await.unwrap().expect_err("cancelled");
        let text = format!("{err:?}");
        assert!(text.contains("org.freedesktop.PolicyKit1.Error.Cancelled"), "{text}");
    }

    /// CancelAuthentication from polkitd flips the request's cancelled flag and wakes the UI.
    #[tokio::test]
    async fn cancel_authentication_flags_the_pending_request() {
        let (rx, wakes, agent) = agent_pair_setup();
        let (_s, client) = pair(move |b| b.serve_at(AGENT_PATH, agent).unwrap()).await;
        let client2 = client.clone();
        let call = tokio::spawn(async move { begin(&client2, "ck3").await });
        let req = tokio::task::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
        let before = wakes.load(Ordering::SeqCst);
        let p = zbus::Proxy::new(&client, "org.freedesktop.PolicyKit1.Test", AGENT_PATH, "org.freedesktop.PolicyKit1.AuthenticationAgent").await.unwrap();
        p.call::<_, _, ()>("CancelAuthentication", &("ck3",)).await.unwrap();
        assert!(req.cancelled.load(Ordering::SeqCst));
        assert!(wakes.load(Ordering::SeqCst) > before);
        drop(req.reply); // the UI gave up: the caller sees Cancelled
        assert!(call.await.unwrap().is_err());
    }

    #[test]
    #[serial_test::serial]
    fn unix_user_identities_resolve_and_groups_expand_to_members() {
        let uid = unsafe { libc::getuid() };
        let det = || {
            let mut d = HashMap::new();
            d.insert("uid".to_string(), OwnedValue::try_from(Value::from(uid)).unwrap());
            d
        };
        let ids = resolve_identities(&[("unix-user".to_string(), det()), ("unix-user".to_string(), det()), ("unix-netgroup".into(), HashMap::new())]);
        assert_eq!(ids.len(), 1, "duplicates and unknown kinds are dropped");
        assert_eq!(ids[0].uid, uid);
        assert!(!ids[0].name.is_empty());
        // root's uid 0 resolves to a name too
        assert_eq!(username_for_uid(0).as_deref(), Some("root"));
        assert_eq!(uid_for_username("root"), Some(0));
        assert!(username_for_uid(4_000_000_000).is_none());
    }

    #[test]
    #[serial_test::serial]
    fn the_session_id_comes_from_the_environment() {
        // not asserting the value (the test runner may have none), only that an explicit one wins
        std::env::set_var("XDG_SESSION_ID", "c7");
        assert_eq!(current_session_id().as_deref(), Some("c7"));
        std::env::remove_var("XDG_SESSION_ID");
    }

    // -------------------------------------------------------------------
    // BL3250
    // -------------------------------------------------------------------

    /// BL3250: a second request for an action that was just authenticated reaches the UI again. Answering Ok from the agent alone is
    /// "Not authorized" at polkitd (the helper's report is what counts), so the 5 minutes are polkitd's (`*_keep` actions).
    #[tokio::test]
    async fn bl3250_a_repeated_request_is_not_answered_by_the_agent_alone() {
        let (rx, _wakes, agent) = agent_pair_setup();
        let (_s, client) = pair(move |b| b.serve_at(AGENT_PATH, agent).unwrap()).await;
        for cookie in ["ck-first", "ck-second"] {
            let call = begin(&client, cookie);
            let ui = async {
                let req = loop {
                    if let Ok(r) = rx.try_recv() {
                        break r;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                };
                assert_eq!(req.request.cookie, cookie, "the UI is asked for every request");
                let _ = req.reply.send(Outcome::Authenticated);
            };
            let (result, ()) = tokio::join!(call, ui);
            assert!(result.is_ok());
        }
    }
}
