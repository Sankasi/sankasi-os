//! sankasi-files-helper: started by D-Bus activation on the first call, exits after 60 idle seconds.
use sankasi_files_helper::*;
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let helper = Arc::new(Helper::new(
        Arc::new(PolkitAuthority::system()),
        Arc::new(DbusCallers::system()),
        Config { allowed_exes: vec!["/usr/bin/sankasi-files".into()], audit_file: "/var/log/sankasi/files-helper-audit.log".into() },
        Arc::new(SystemClock),
    ));
    let _conn = zbus::blocking::connection::Builder::system()
        .and_then(|b| b.name(BUS_NAME))
        .and_then(|b| b.serve_at(OBJECT_PATH, Service(helper.clone())))
        .and_then(|b| b.build())
        .expect("sankasi-files-helper could not take org.sankasi.FilesHelper1 on the system bus");
    wait_until_idle(&helper, &SystemClock, Duration::from_secs(1));
}
