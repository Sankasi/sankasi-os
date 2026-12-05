//! BL2036: revoking one capability of an extension takes effect at once: the call running now is cancelled, a new read is
//! refused with a named error, and the list shows what is still granted.
use crate::extensions::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Fixture {
    started: Arc<AtomicBool>,
    outcome: Arc<std::sync::Mutex<Option<Result<Vec<u8>, ApiError>>>>,
}
impl Extension for Fixture {
    fn run(&self, action: &str, paths: &[PathBuf], api: &HostApi) -> Result<String, ApiError> {
        match action {
            "Read" => Ok(format!("{} bytes", api.read(&paths[0])?.len())),
            // a long call: reads the file again and again until the host stops it
            "Scan" => {
                self.started.store(true, Ordering::Relaxed);
                loop {
                    let r = api.read(&paths[0]);
                    if r.is_err() || !api.alive() {
                        *self.outcome.lock().unwrap() = Some(r);
                        return Err(ApiError::Quota);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            "Thumb" => api.thumbnail(&paths[0]).map(|_| "thumb".into()),
            _ => Ok(String::new()),
        }
    }
}

const MANIFEST: &str = r#"{"id":"example.scanner","name":"Example Scanner","capabilities":["read","thumbnails","actions"],"slots":["context_action"],"actions":["Read","Scan","Thumb"],"quota_ms":5000}"#;

#[test]
fn bl2036_revoking_a_capability_mid_call_cancels_the_running_call_refuses_new_reads_by_name_and_the_list_shows_what_is_left() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("data.txt");
    std::fs::write(&f, b"0123456789").unwrap();
    let started = Arc::new(AtomicBool::new(false));
    let outcome = Arc::new(std::sync::Mutex::new(None));
    let mut host = Host::new().with_log_file(t.path().join("state/ext.log"));
    host.register(Manifest::parse(MANIFEST).unwrap(), Arc::new(Fixture { started: started.clone(), outcome: outcome.clone() })).unwrap();
    assert_eq!(host.list()[0].granted, [Capability::Read, Capability::Thumbnails, Capability::Actions], "listed with everything it holds");
    assert_eq!(host.run_action("example.scanner", "Read", &[f.clone()]).unwrap(), "10 bytes");

    // a call is running on its own thread when the grant is taken back
    let grants = host.grants("example.scanner").unwrap();
    let paths = vec![f.clone()];
    let running = std::thread::spawn(move || {
        let r = host.run_action("example.scanner", "Scan", &paths);
        (host, r)
    });
    let t0 = std::time::Instant::now();
    while !started.load(Ordering::Relaxed) {
        assert!(t0.elapsed() < Duration::from_secs(5), "the call started");
        std::thread::sleep(Duration::from_millis(2));
    }
    let revoked_at = std::time::Instant::now();
    assert!(grants.revoke(Capability::Read));
    assert!(!grants.revoke(Capability::Read), "revoking twice changes nothing");
    let (mut host, result) = running.join().unwrap();
    assert!(revoked_at.elapsed() < Duration::from_secs(2), "cancelled at once, not at its 5 s quota");
    let msg = result.unwrap_err();
    assert!(msg.contains("revoked") && msg.contains("read files"), "{msg}");
    assert_eq!(*outcome.lock().unwrap(), Some(Err(ApiError::Revoked(Capability::Read))), "the call's own read was refused with the named error");
    assert_eq!(host.state("example.scanner"), Some(State::Enabled), "the extension is not blamed or removed");

    // a new read is refused by name, not as a quota or a missing declaration
    let e = host.run_action("example.scanner", "Read", &[f.clone()]).unwrap_err();
    assert!(e.contains("lost its permission to read files") && e.contains("revoked"), "{e}");
    assert!(host.log_lines().iter().any(|l| l.contains("revoked: example.scanner lost Read")));
    assert!(host.log_lines().iter().any(|l| l.contains("after the Read grant was revoked")));

    // the list shows what is left, and the other capabilities still work
    let listed = host.list();
    assert_eq!(listed[0].granted, [Capability::Thumbnails, Capability::Actions]);
    assert_eq!(listed[0].line(), "Example Scanner: thumbnails, actions");
    assert_eq!(host.run_action("example.scanner", "Thumb", &[f.clone()]).unwrap(), "thumb");
}
