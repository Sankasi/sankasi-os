//! BL1848: the eject flow over scripted udisksctl, a real process holding the volume, and a live session bus with a mock
//! notification service.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::drives::{self, Drive, EjectTarget};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Note {
    summary: String,
    body: String,
    actions: Vec<String>,
    open_hint: Option<String>,
}

struct Mock(Arc<Mutex<Vec<Note>>>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Mock {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, _app: String, _replaces: u32, _icon: String, summary: String, body: String, actions: Vec<String>, hints: HashMap<String, zbus::zvariant::OwnedValue>, _timeout: i32) -> u32 {
        let open_hint = hints.get("x-sankasi-open").and_then(|v| String::try_from(v.try_clone().ok()?).ok());
        let mut n = self.0.lock().unwrap();
        n.push(Note { summary, body, actions, open_hint });
        n.len() as u32
    }
}

struct Bus {
    daemon: Child,
    _service: zbus::blocking::Connection,
    notes: Arc<Mutex<Vec<Note>>>,
}

impl Bus {
    fn start() -> Bus {
        let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("a private bus needs dbus-daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_string();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let service = zbus::blocking::connection::Builder::address(address.as_str())
            .unwrap()
            .serve_at("/org/freedesktop/Notifications", Mock(notes.clone()))
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .build()
            .unwrap();
        crate::notify::BUS_ADDRESS.with(|a| *a.borrow_mut() = Some(address));
        Bus { daemon, _service: service, notes }
    }
    fn notes(&self) -> Vec<Note> {
        self.notes.lock().unwrap().clone()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        crate::notify::BUS_ADDRESS.with(|a| *a.borrow_mut() = None);
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn usb(mount: &std::path::Path) -> Drive {
    Drive { label: "USB Stick".into(), mount_point: mount.to_path_buf(), total_bytes: 8 << 30, free_bytes: 4 << 30, is_removable: true, object_path: "/block/sdz1".into(), is_mounted: true, device_path: "/dev/sdz1".into() }
}

fn wait_for(mut f: impl FnMut() -> bool, what: &str) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(10)), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_busy_volume_lists_who_holds_it_and_retry_after_closing_it_ejects_and_posts_safe_to_remove() {
    let bus = Bus::start();
    let t = tempfile::tempdir().unwrap();
    let mount = t.path().join("USB Stick");
    std::fs::create_dir(&mount).unwrap();
    std::fs::write(mount.join("report.txt"), "open on the stick").unwrap();
    let drive = usb(&mount);
    // the first unmount is refused because something uses the volume; once it is closed the next one works
    drives::test_runner::install(vec![("unmount", Err("udisksctl unmount failed: Error unmounting /dev/sdz1: target is busy")), ("unmount", Ok(""))]);
    // an application that has its working folder on the stick
    let mut holder = Command::new("sleep").arg("60").current_dir(&mount).spawn().unwrap();
    let mut w = Win::new(t.path());
    w.sidebar.set_drives_for_test(vec![drive.clone()]);
    w.draw();
    let act = Act::DriveEject(EjectTarget(drive.clone()));
    assert!(w.registered(&act), "the storage card paints an eject button for the stick");
    assert!(w.click(&act));
    let Some(ActiveDialog::DriveBusy { holders, .. }) = &w.model.active_dialog else { panic!("the busy dialog should open: {:?}", w.model.error_message) };
    assert!(holders.iter().any(|h| h.pid == holder.id() && h.name == "sleep"), "the holder is named: {holders:?}");
    let lines = crate::eject::busy_lines("USB Stick", holders);
    assert!(lines.iter().any(|l| l == "\u{2022} sleep") && lines[0].contains("is in use"), "{lines:?}");
    assert!(w.registered(&Act::DriveBusyRetry) && w.registered(&Act::DriveBusyCancel));
    assert!(bus.notes().is_empty(), "no Safe to remove while it is still in use");
    // close the application, then retry
    holder.kill().unwrap();
    holder.wait().unwrap();
    assert!(w.click(&Act::DriveBusyRetry));
    assert!(w.model.active_dialog.is_none(), "ejected");
    let calls = drives::test_runner::calls();
    assert_eq!(calls.iter().filter(|c| c[0] == "unmount").count(), 2, "{calls:?}");
    let unmount_idx = calls.iter().rposition(|c| c[0] == "unmount").unwrap();
    let power_idx = calls.iter().position(|c| c[0] == "power-off").expect("the device is powered off after the unmount");
    assert!(unmount_idx < power_idx, "unmount first, then power off: {calls:?}");
    // the notification arrived on the live bus
    wait_for(|| !bus.notes().is_empty(), "the Safe to remove notification never arrived");
    let n = bus.notes().remove(0);
    assert_eq!(n.summary, "Safe to Remove"); // BL2574 (row text)
    assert_eq!(n.body, "You can unplug the USB drive."); // BL2574 (row text and design spec): the card says it plainly, the volume is not named
    assert!(n.actions.is_empty());
    assert!(w.model.op_notice.as_deref().unwrap().contains("safe to remove"));
    drives::test_runner::install(vec![]);
}

#[test]
fn cancel_closes_the_busy_dialog_without_ejecting_and_other_failures_say_why() {
    let t = tempfile::tempdir().unwrap();
    let drive = usb(t.path());
    drives::test_runner::install(vec![("unmount", Err("udisksctl unmount failed: Error unmounting /dev/sdz1: target is busy"))]);
    let mut w = Win::new(t.path());
    w.model.eject_drive_flow(&drive);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::DriveBusy { .. })));
    assert!(w.click(&Act::DriveBusyCancel));
    assert!(w.model.active_dialog.is_none());
    assert!(!drives::test_runner::calls().iter().any(|c| c[0] == "power-off"), "nothing was powered off");
    drives::test_runner::install(vec![("unmount", Err("udisksctl unmount failed: not authorized"))]);
    w.model.eject_drive_flow(&drive);
    assert!(w.model.active_dialog.is_none());
    assert!(w.model.error_message.as_deref().unwrap().contains("Could not eject USB Stick"));
    drives::test_runner::install(vec![]);
}

#[test]
fn open_holders_finds_a_process_with_a_file_open_on_the_volume() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("f.txt"), "x").unwrap();
    let mut child = Command::new("tail").arg("-f").arg(t.path().join("f.txt")).stdout(Stdio::null()).spawn().unwrap();
    wait_for(|| drives::open_holders(t.path()).iter().any(|h| h.pid == child.id()), "tail was not seen holding the file");
    let h = drives::open_holders(t.path());
    assert_eq!(h.iter().find(|h| h.pid == child.id()).unwrap().name, "tail");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!drives::open_holders(t.path()).iter().any(|h| h.pid == child.id()), "gone once closed");
    assert!(drives::is_busy_error("Error unmounting: target is busy") && drives::is_busy_error("org.freedesktop.UDisks2.Error.DeviceBusy"));
    assert!(!drives::is_busy_error("not authorized"));
}

#[test]
fn a_drive_that_is_plugged_in_posts_open_in_files_and_the_click_opens_it() {
    let bus = Bus::start();
    let t = tempfile::tempdir().unwrap();
    let mount = t.path().join("USB Stick");
    std::fs::create_dir(&mount).unwrap();
    let mut w = Win::new(t.path());
    // the first look only learns what was already there: nothing is announced for it
    assert!(w.sidebar.take_new_drives().is_empty());
    w.sidebar.set_drives_for_test(vec![usb(&mount)]);
    let fresh = w.sidebar.take_new_drives();
    assert_eq!(fresh.len(), 1, "the stick appeared");
    assert!(w.sidebar.take_new_drives().is_empty(), "and is announced once");
    let id = crate::notify::drive_plugged_in(&fresh[0].label, &fresh[0].mount_point).unwrap();
    wait_for(|| !bus.notes().is_empty(), "the plugged-in notification never arrived");
    let n = bus.notes().remove(0);
    assert_eq!(n.summary, "USB Drive Mounted"); // BL2574 (row text)
    assert_eq!(n.actions, ["default", "Open", "open", "Open", "eject", "Eject"], "it offers Open and Eject");
    assert_eq!(n.open_hint.as_deref(), mount.to_str());
    // clicking the notification's action brings the folder up in the window
    assert_eq!(crate::notify::open_target(id, "default"), Some(mount.clone()));
    assert_eq!(crate::notify::open_target(id, "dismissed"), None);
    w.model.provider_sink().emit(crate::provider_events::ProviderEvent::OpenLocation(mount.clone()));
    let mut sb = crate::sidebar::Sidebar::new();
    assert!(w.model.pump_provider_events(&mut sb));
    assert_eq!(w.model.current_path_str(), mount.to_str().unwrap());
}
