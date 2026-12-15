//! BL9778 (PC5 idle, owner: "when idle, CPU should be ~0"): the bar used 6-7 % CPU doing nothing. Its 100 ms tray timer ran
//! `wpctl get-volume` 10 times a second (BL9656), the host-status worker ran six nmcli and an upower every 2 s, the tray host
//! fetched every item's icons again on each of the session bus's ~18 NameOwnerChanged a second, and the worker's wait woke
//! every 20 ms.
use std::time::Duration;

#[test]
fn bl9778_the_volume_is_read_on_a_pipewire_change_not_every_tick() {
    use crate::dbus::volume_reread_due;
    // the first look reads
    assert!(volume_reread_due(false, true, None));
    // with the pw-dump monitor: nothing changed, read only every 30 s
    assert!(!volume_reread_due(false, true, Some(Duration::from_millis(100))));
    assert!(!volume_reread_due(false, true, Some(Duration::from_secs(29))));
    assert!(volume_reread_due(false, true, Some(Duration::from_secs(30))));
    // a PipeWire change (a volume key, Settings, pactl) reads at once
    assert!(volume_reread_due(true, true, Some(Duration::from_millis(100))));
    // without the monitor: every 2 s, not every 100 ms tick
    assert!(!volume_reread_due(false, false, Some(Duration::from_millis(100))));
    assert!(volume_reread_due(false, false, Some(Duration::from_secs(2))));
    // an idle minute with the monitor: 2 reads, not 600
    let mut reads = 0;
    let mut since: Option<Duration> = None;
    for _ in 0..600 {
        if volume_reread_due(false, true, since) { reads += 1; since = Some(Duration::ZERO); }
        since = since.map(|d| d + Duration::from_millis(100));
    }
    assert!(reads <= 2, "{reads} reads in an idle minute");
}

#[test]
fn bl9778_the_host_status_follows_signals_with_a_slow_fallback() {
    assert_eq!(crate::dbus::host_poll_ms(true), 30_000);
    assert_eq!(crate::dbus::host_poll_ms(false), 2_000, "without the system-bus watcher it polls as before (BL3440)");
}

#[test]
fn bl9778_only_a_tray_items_own_bus_name_refreshes_the_tray() {
    use crate::sni_host::owner_change_matters;
    let keys = vec![":1.42/StatusNotifierItem".to_string(), "org.kde.StatusNotifierItem-777-1/StatusNotifierItem".to_string()];
    assert!(owner_change_matters(":1.42", &keys), "an item's app went");
    assert!(owner_change_matters("org.kde.StatusNotifierItem-777-1", &keys));
    assert!(!owner_change_matters(":1.309526", &keys), "a short-lived client of someone else's is nothing to the tray");
    assert!(!owner_change_matters(":1.4", &keys), "no prefix match");
}

#[test]
fn bl9778_the_status_worker_sleeps_until_asked() {
    // a request wakes it at once; without one it waits its turn (resume.rs has the timing test)
    let t = std::thread::spawn(|| crate::resume::wait_or_refresh(5_000));
    std::thread::sleep(Duration::from_millis(50));
    crate::resume::request_refresh();
    assert!(t.join().unwrap());
}
