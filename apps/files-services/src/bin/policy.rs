//! sankasi-files-policy: the Files policy service on the session bus; administrators only, through polkit.
use sankasi_files_services::*;
use std::sync::Arc;

fn main() {
    let state = std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| "/tmp".into());
    let service = Arc::new(PolicyService::new(config_file("managed.json"), Arc::new(SessionPolkit::session())).with_audit(Arc::new(FileAudit(state.join("sankasi/files-policy-audit.jsonl")))));
    let _ = service.migrate();
    let _conn = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.name(POLICY_BUS_NAME))
        .and_then(|b| b.serve_at(POLICY_OBJECT_PATH, PolicyBus(service)))
        .and_then(|b| b.build())
        .expect("sankasi-files-policy could not take org.sankasi.FilesPolicy1 on the session bus");
    loop {
        std::thread::park();
    }
}
