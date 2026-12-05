//! BL2159 (dbusmock): the Updates flow against a PackageKit service. python-dbusmock serves org.freedesktop.PackageKit on the private
//! system bus of dbusmock_harness (tools/dbusmock/packagekit.py: a repository with one update, progress while installing, a broken
//! package that fails the transaction); the pane's PackageKit client talks to it. Check lists the update, Install reports progress and the
//! installed version changes, and a deliberately broken package shows PackageKit's error with the installed version unchanged.
use crate::dbusmock_harness::MockBus;
use crate::os_update::{PackageKit, PkEvent, RealPackageKit, Step};
use std::time::{Duration, Instant};

const CALL: &str = "pk = dbus.Interface(bus.get_object('org.freedesktop.PackageKit', '/org/freedesktop/PackageKit'), 'org.freedesktop.PackageKit')\n";

fn installed(bus: &MockBus, name: &str) -> String {
    bus.python(&format!("{CALL}print(pk.MockInstalledVersion('{name}'))"))
}

/// Run one step to its end: every event it sent.
fn run(pk: &mut RealPackageKit, step: Step) -> Vec<PkEvent> {
    pk.begin(step);
    let mut all = Vec::new();
    let t0 = Instant::now();
    loop {
        for e in pk.poll() {
            let end = matches!(e, PkEvent::Done { .. } | PkEvent::Error(_) | PkEvent::Cancelled);
            all.push(e);
            if end {
                return all;
            }
        }
        assert!(t0.elapsed() < Duration::from_secs(60), "{step:?} finished: {all:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn bl2159_dbusmock_packagekit_check_install_with_progress_and_a_broken_package_leaves_the_system_unchanged() {
    if !crate::dbusmock_harness::venv().join("bin/python").exists() {
        eprintln!("bl2159: the dbusmock venv is missing, skipped");
        return;
    }
    let mut bus = MockBus::start();
    let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/dbusmock/packagekit.py");
    bus.mock(template.to_str().unwrap(), "org.freedesktop.PackageKit");
    bus.python(&format!("{CALL}pk.MockSetInstalled('hello', '1.0')\npk.MockAddUpdate('hello', '2.0', 'Hello package', 1000)"));
    // the pane's PackageKit client, pointed at the private bus (the step runs on its own thread: a process-wide variable)
    crate::tenv::set_process_var("SANKASI_TEST_PACKAGEKIT_BUS", &bus.address());
    let mut pk = RealPackageKit::default();

    // check: the pane lists the update PackageKit offers
    let ev = run(&mut pk, Step::Check);
    let listed = ev.iter().find_map(|e| match e { PkEvent::Updates { packages, .. } => Some(packages.clone()), _ => None }).expect("an update list");
    assert_eq!(listed, vec!["hello-2.0".to_string()], "{ev:?}");
    assert_eq!(installed(&bus, "hello"), "1.0");

    // install: progress events rise to 100 and the installed version changes
    let ev = run(&mut pk, Step::Install);
    let pct: Vec<u8> = ev.iter().filter_map(|e| match e { PkEvent::Progress(p) => Some(*p), _ => None }).collect();
    assert!(pct.len() >= 4 && pct.windows(2).all(|w| w[0] <= w[1]) && pct.last() == Some(&100), "progress {pct:?}");
    assert!(matches!(ev.last(), Some(PkEvent::Done { .. })), "{ev:?}");
    assert_eq!(installed(&bus, "hello"), "2.0", "the installed version changed");

    // a deliberately broken package: PackageKit's error, and the version stays
    bus.python(&format!("{CALL}pk.MockAddUpdate('hello', '3.0', 'Hello broken', 1000)\npk.MockSetBroken('hello', True)"));
    let ev = run(&mut pk, Step::Check);
    assert!(ev.iter().any(|e| matches!(e, PkEvent::Updates { packages, .. } if packages == &vec!["hello-3.0".to_string()])), "{ev:?}");
    let ev = run(&mut pk, Step::Install);
    let err = ev.iter().find_map(|e| match e { PkEvent::Error(t) => Some(t.clone()), _ => None }).expect("the install failed");
    assert!(err.to_lowercase().contains("broken") || err.to_lowercase().contains("failed"), "PackageKit's text: {err}");
    assert_eq!(installed(&bus, "hello"), "2.0", "the failed install left the system unchanged");
    crate::tenv::remove_process_var("SANKASI_TEST_PACKAGEKIT_BUS");
}
