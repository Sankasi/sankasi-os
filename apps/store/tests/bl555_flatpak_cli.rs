//! BL555: unified search and the real Flatpak process boundary, without package/network changes.
use sankasi_store::{
    dbus::flatpak_cli,
    state::StoreState,
    store_core::{AppInfo, AppSource, Catalog, SearchFilter},
};
use std::{
    cell::RefCell,
    os::unix::fs::PermissionsExt,
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn bl555_search_and_real_cli_streams_do_not_deadlock_or_report_false_success() {
    if std::env::var_os("SANKASI_BL555_CHILD").is_some() {
        child_checks();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("flatpak");
    std::fs::write(&cli,r#"#!/usr/bin/python3
import sys,os,json
from pathlib import Path
state=Path(os.environ['SANKASI_BL555_STATE'])
args=sys.argv[1:]
with open(os.environ['SANKASI_BL555_LOG'],'a') as f: f.write(json.dumps(args)+'\n')
if args[0]=='--version': print('Flatpak fixture 1.0')
elif args[0]=='list':
 if state.exists() and state.read_text()=='1':
  print('org.example.Paint' if args[-1]=='--columns=application' else 'org.example.Paint\tExample Paint\t1.0')
elif args[0]=='remote-info': print('[Context]\nshared=network;\nsockets=wayland;')
elif args[0] in ['install','uninstall']:
 # Exceeds the kernel pipe capacity while stdout remains open: sequential drains hang.
 sys.stderr.write('x'*1048576+'\n');sys.stderr.flush()
 sys.stderr.write('Downloading 37%\r');sys.stderr.flush()
 sys.stdout.write('Installing 62%\r');sys.stdout.flush()
 if args[-1]=='org.example.Fail':
  sys.stderr.write('network unreachable\n');sys.exit(1)
 state.write_text('1' if args[0]=='install' else '0')
 # Final progress is deliberately not newline-terminated.
 sys.stderr.write('Finishing 91%');sys.stderr.flush()
elif args[0] not in ['remote-add','update']: sys.exit(9)
"#).unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.path().join("calls.jsonl");
    let mut worker = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bl555_search_and_real_cli_streams_do_not_deadlock_or_report_false_success",
            "--nocapture",
        ])
        .env("SANKASI_BL555_CHILD", "1")
        .env("SANKASI_BL555_LOG", &log)
        .env("SANKASI_BL555_STATE", dir.path().join("installed"))
        .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = worker.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(8) {
            let _ = worker.kill();
            let _ = worker.wait();
            panic!("Flatpak stdout/stderr processing deadlocked");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.success(), "CLI child checks failed: {status}");
    let calls: Vec<Vec<String>> = std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(calls.contains(&vec![
        "remote-add".into(),
        "--user".into(),
        "--if-not-exists".into(),
        "flathub".into(),
        flatpak_cli::FLATHUB_REPO_URL.into()
    ]));
    for verb in ["install", "uninstall"] {
        assert!(calls.iter().any(|c| c[0] == verb
            && c.iter().any(|a| a == "--user")
            && c.iter().any(|a| a == "--noninteractive")
            && c.last().unwrap() == "org.example.Paint"));
    }
}
fn child_checks() {
    let deb = AppInfo {
        id: "paint.desktop".into(),
        name: "Example Paint".into(),
        package_name: "paint-deb".into(),
        source: AppSource::Deb,
        ..Default::default()
    };
    let fp = AppInfo {
        id: "org.example.Paint".into(),
        name: "Example Paint".into(),
        package_name: "org.example.Paint".into(),
        origin: "flathub".into(),
        source: AppSource::Flatpak,
        ..Default::default()
    };
    let mut state = StoreState::new_for_test();
    state.catalog = Catalog::new(vec![deb.clone(), fp.clone()]);
    let found = state.catalog.search(&SearchFilter {
        query: "example paint".into(),
        ..Default::default()
    });
    // BL5161 (newer): the same app from two sources is ONE card; the other edition is its folded twin
    assert_eq!(found.len(), 1);
    assert!(state.catalog.all_with_twins().any(|a| a.source == AppSource::Deb));
    assert!(state.catalog.all_with_twins().any(|a| a.source == AppSource::Flatpak));
    assert!(state.is_flatpak_id(&fp.package_name));
    assert!(!state.is_flatpak_id(&deb.package_name));
    assert!(flatpak_cli::available());
    flatpak_cli::update_appstream().unwrap();
    assert!(flatpak_cli::installed_app_ids().is_empty());
    assert!(flatpak_cli::permissions(&fp.package_name)
        .unwrap()
        .contains(&"Network access".to_string()));
    let progress = RefCell::new(Vec::new());
    flatpak_cli::install(&fp.package_name, &|p, s| progress.borrow_mut().push((p, s))).unwrap();
    let got = progress.borrow();
    for percent in [37, 62, 91] {
        assert!(
            got.iter().any(|(p, _)| *p == Some(percent)),
            "missing {percent}% from both streams/final partial line: {got:?}"
        );
    }
    assert_eq!(got.last(), Some(&(Some(100), "Finished".into())));
    drop(got);
    assert_eq!(flatpak_cli::installed_app_ids(), ["org.example.Paint"]);
    let entries =
        sankasi_store::installed_apps::flatpak_entries(&flatpak_cli::installed_apps_listing());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].exec, "flatpak run org.example.Paint");
    state.mark_flatpak_installed(&fp.id);
    assert!(state.is_app_installed(&fp));
    assert!(!state.is_app_installed(&deb));
    let progress = RefCell::new(Vec::new());
    let error = flatpak_cli::install("org.example.Fail", &|p, s| {
        progress.borrow_mut().push((p, s))
    })
    .unwrap_err();
    assert!(matches!(
        error,
        sankasi_store::store_core::FlatpakError::NetworkDown(_)
    ));
    assert!(
        !progress.borrow().iter().any(|(_, s)| s == "Finished"),
        "failed process must not announce completion"
    );
    flatpak_cli::remove(&fp.package_name, &|_, _| {}).unwrap();
    state.mark_flatpak_removed(&fp.id);
    assert!(!state.is_app_installed(&fp));
    assert!(flatpak_cli::installed_app_ids().is_empty());
}
