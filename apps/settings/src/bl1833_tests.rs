//! BL1833: Privacy & Security lists camera, microphone, location, files and screen capture with the apps that could use each, a grant
//! toggle per app, Reset all and the note that a change applies at the next request. This drives the real Settings pane
//! (clicks on the registered controls) against the real Permission Broker, and asks the broker the way a portal does.
use crate::consent_review as cr;
use crate::panels::hits::Act;
use crate::pane_clicks::{click, open, redraw};
use sankasi_permissions::consent::PLATFORM_SIGNER;
use sankasi_permissions::service::{spawn, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

#[path = "../../../crates/permissions/tests/signed_fixture/mod.rs"]
mod signed_fixture;

fn ask(host: &Path, method: &str, what: &str) -> Value {
    let mut s = UnixStream::connect(host).unwrap();
    writeln!(s, "{}", json!({"method": method, "signer": PLATFORM_SIGNER, "app_id": "recorder", "what": what, "session": "s1"})).unwrap();
    let mut l = String::new();
    BufReader::new(s).read_line(&mut l).unwrap();
    serde_json::from_str(&l).unwrap()
}

#[test]
fn bl1833_settings_toggle_grants_then_revokes_microphone_and_the_next_portal_request_is_denied() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    // the broker threads read the real process environment (Settings itself reads its per-thread test environment)
    crate::tenv::set_process_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    crate::tenv::set_process_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(&p.join("packages"), &json!({"id": "recorder", "name": "Recorder", "permissions": ["microphone.read", "camera.read"]}), &[]);
    // SAFETY: getegid has no failure mode and touches no memory
    let gid = unsafe { libc::getegid() };
    let c = Config {
        socket: p.join("run/permissions.sock"),
        surface_socket: p.join("run/surface.sock"),
        state_dir: p.join("state"),
        packages_dir: p.join("packages"),
        apps_dir: p.join("apps"),
        surface_gid: gid,
    };
    let host = c.socket.clone();
    let store = c.state_dir.join("decisions.log");
    spawn(c).unwrap();
    crate::tenv::set_var("SANKASI_PERMISSIONS_SOCKET", &host);

    // the pane lists the four devices; the Recorder asks for camera and microphone only
    let mut s = open("Privacy & Security");
    let r = cr::current();
    let objects: Vec<&str> = r.devices.iter().map(|d| d.object.as_str()).collect();
    assert_eq!(objects, ["camera", "microphone", "location", "files", "screen"], "{r:?}");
    let titles: Vec<&str> = r.devices.iter().map(|d| d.title()).collect();
    assert_eq!(titles, ["Camera", "Microphone", "Location", "Files and folders", "Screen capture"]);
    assert_eq!(r.devices[1].apps.len(), 1);
    assert_eq!(r.devices[1].apps[0].name, "Recorder");
    assert!(r.devices[2].apps.is_empty() && r.devices[3].apps.is_empty() && r.devices[4].apps.is_empty(), "no app asks for location, files or screen: {r:?}");
    assert!(!r.devices[1].apps[0].on(), "nothing is granted yet");
    let toggle = Act::TogglePermission(1, 0);
    assert!(crate::panels::hits::centre_of(&toggle).is_some(), "the microphone row has its grant toggle");
    assert!(crate::panels::hits::centre_of(&Act::ResetPermissions).is_some(), "Reset all is there");
    assert_eq!(ask(&host, "check", "microphone.read")["state"], "unset");

    // the person turns the microphone on for the Recorder
    let size0 = std::fs::metadata(&store).map(|m| m.len()).unwrap_or(0);
    assert!(click(&mut s, &toggle));
    assert_eq!(ask(&host, "check", "microphone.read")["state"], "allowed");
    let size1 = std::fs::metadata(&store).unwrap().len();
    assert!(size1 > size0, "the permission store file recorded the grant");
    redraw(&s);
    assert!(cr::current().devices[1].apps[0].on(), "the toggle reads on after the re-read");

    // and off again: the next portal request is denied, and the store file is updated
    assert!(click(&mut s, &toggle));
    assert_eq!(ask(&host, "check", "microphone.read")["state"], "denied", "revocation applies on the next request");
    assert!(std::fs::metadata(&store).unwrap().len() > size1, "the permission store file recorded the revocation");
    redraw(&s);
    assert!(!cr::current().devices[1].apps[0].on());

    // Reset all withdraws every decision: the Recorder asks again
    assert!(click(&mut s, &Act::ResetPermissions));
    assert_eq!(ask(&host, "check", "microphone.read")["state"], "unset");
    redraw(&s);
    assert_eq!(cr::current().devices[1].apps[0].state, "unset");
    assert!(cr::REVOCATION_NOTE.contains("next time the app asks"));

    crate::tenv::remove_process_var("SANKASI_TRUST_DIR");
    crate::tenv::remove_process_var("SANKASI_TRUSTED_SIGNING_KEY");
    crate::tenv::remove_var("SANKASI_PERMISSIONS_SOCKET");
}
