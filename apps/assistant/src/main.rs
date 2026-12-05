//! sankasi-assistant: the Ask Sankasi agent service. No model or network planner is wired in yet: until one is configured the
//! service answers every request with the named error `NoPlanner`.
use sankasi_assistant::{Scope, Service, FileSettings, Settings};
use std::sync::Arc;

fn main() {
    // BL1985/BL1986: the person's chosen planner (the rule planner unless Settings says otherwise), read on every request
    let settings: Arc<dyn sankasi_assistant::Settings> = Arc::new(FileSettings::default());
    let backend = sankasi_assistant::backends::SelectedBackend::new(std::path::PathBuf::from(sankasi_assistant::backends::DEFAULT_DIR), sankasi_assistant::config_path(), settings.clone());
    let service = Service::new(Arc::new(backend), settings, Scope::for_current_user());
    let _conn = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.name(sankasi_assistant::BUS_NAME))
        .and_then(|b| b.serve_at(sankasi_assistant::OBJECT_PATH, service))
        .and_then(|b| b.build())
        .expect("sankasi-assistant could not take org.sankasi.Assistant1 on the session bus");
    loop {
        std::thread::park();
    }
}
