//! sankasi-files-share: the Files share service on the session bus. Sweeps expired links every thirty seconds.
use sankasi_files_services::*;
use std::sync::Arc;

fn main() {
    let service = Arc::new(ShareService::new(config_file("shares.json"), Arc::new(SystemClock)));
    let sweeper = service.clone();
    std::thread::spawn(move || loop {
        let _ = sweeper.sweep();
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
    let _conn = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.name(SHARE_BUS_NAME))
        .and_then(|b| b.serve_at(SHARE_OBJECT_PATH, ShareBus { service, identity: Arc::new(DbusIdentity::session()) }))
        .and_then(|b| b.build())
        .expect("sankasi-files-share could not take org.sankasi.FilesShare1 on the session bus");
    loop {
        std::thread::park();
    }
}
