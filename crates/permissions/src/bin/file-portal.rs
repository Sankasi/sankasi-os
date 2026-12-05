//! sankasi-file-portal: the file portal of one person's session (F12), run as that person. See `portal.rs`.
//!
//! A host socket in the session's runtime folder, never bound into a sandbox: the host says the person chose a file
//! (`grant`), or asks for an app's socket (`app_socket`), which the launcher binds into that app's sandbox alone.
use sankasi_caller_identity::Holder;
use sankasi_permissions::consent::Who;
use sankasi_permissions::portal::{listen_for_app, Gesture, Portal};
use sankasi_permissions::service::{access_of, Client, SOCKET};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn app_path(dir: &Path, who: &Who) -> Option<PathBuf> {
    let ok = !who.app_id.is_empty()
        && who.app_id.len() <= 128
        && !who.app_id.starts_with('.')
        && who
            .app_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    ok.then(|| dir.join("apps").join(format!("{}.sock", who.app_id)))
}

/// The process a grant is for: `{"pid", "start"}` as the runtime saw it, accepted only while that exact process lives.
fn holder_of(v: &Value) -> Result<Holder, String> {
    let (Some(pid), Some(start)) = (v["pid"].as_i64(), v["start"].as_u64()) else {
        return Err("a grant names the process of the app it is for (holder pid and start)".into());
    };
    let pid = i32::try_from(pid).map_err(|_| "that is not a process")?;
    Holder::vouched(pid, start).map_err(|_| "that app process is not running".to_string())
}

fn serve(s: UnixStream, portal: Arc<Portal>, dir: PathBuf, served: Arc<Mutex<HashSet<Who>>>) {
    let Ok(mut w) = s.try_clone() else { return };
    for line in BufReader::new(s).lines() {
        let Ok(line) = line else { return };
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            return;
        };
        let who = Who {
            signer: v["signer"].as_str().unwrap_or("").into(),
            app_id: v["app_id"].as_str().unwrap_or("").into(),
        };
        let reply: Result<Value, String> = match v["method"].as_str() {
            Some("grant") => (|| {
                let access = access_of(v["access"].as_str().unwrap_or("read"))
                    .ok_or("access is read or write")?;
                let gesture = Gesture::from_name(v["by"].as_str().unwrap_or(""))
                    .ok_or("a grant comes from a picker, a drop or open-with")?;
                // S1: the app's own process, from the runtime's record of which process is which app. No holder,
                // no grant: a handle is never left for the first process that reaches the socket.
                let holder = holder_of(&v["holder"])?;
                portal.grant(
                    &who,
                    Path::new(v["path"].as_str().ok_or("a grant names a path")?),
                    access,
                    gesture,
                    holder,
                )
            })(),
            Some("app_socket") => (|| {
                let p = app_path(&dir, &who).ok_or("that is not an app id")?;
                let mut set = served.lock().unwrap();
                if !set.contains(&who) {
                    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
                    listen_for_app(portal.clone(), who.clone(), &p)?;
                    set.insert(who.clone());
                }
                Ok(json!({"path": p}))
            })(),
            Some("drop_app") => {
                portal.drop_app(&who);
                Ok(json!({}))
            }
            _ => Err("unknown method".to_string()),
        };
        let out = match reply {
            Ok(mut o) => {
                o["ok"] = json!(true);
                o
            }
            Err(e) => json!({"ok": false, "error": e}),
        };
        if writeln!(w, "{out}").is_err() {
            return;
        }
    }
}

fn main() {
    let rt = std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR");
    let dir = PathBuf::from(rt).join("sankasi/portal");
    std::fs::create_dir_all(&dir).expect("runtime folder");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("runtime folder");
    let home = PathBuf::from(std::env::var("HOME").expect("HOME"));
    // SAFETY: getuid has no failure mode and touches no memory
    let uid = unsafe { libc::getuid() };
    let session = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "session".into());
    let consent_sock = sankasi_env::var("SANKASI_CONSENT_SOCK").unwrap_or_else(|_| SOCKET.into());
    let portal = Arc::new(Portal::new(
        home,
        uid,
        session,
        Arc::new(Client::new(consent_sock)),
    ));
    let host = dir.join("host.sock");
    let _ = std::fs::remove_file(&host);
    let l = UnixListener::bind(&host).expect("host socket");
    std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o600)).expect("host socket");
    let served = Arc::new(Mutex::new(HashSet::new()));
    for s in l.incoming().flatten() {
        // S1: the caller from the kernel with a pidfd, and this user's own
        if !sankasi_caller_identity::CallerIdentity::of(&s).is_ok_and(|c| c.is_this_user()) {
            continue;
        }
        let (p, d, set) = (portal.clone(), dir.clone(), served.clone());
        std::thread::spawn(move || serve(s, p, d, set));
    }
}
