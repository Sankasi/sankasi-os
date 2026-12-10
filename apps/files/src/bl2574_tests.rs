//! BL2574 (docs/design/audio-usb-devices.md): a USB drive's notifications. Mounted: "USB Drive Mounted" with the mount point
//! (`/run/media/$USER/<label>`) and Open and Eject. Eject with writes pending: the card turns to "Writing\u{2026} do not remove" (Eject out of
//! reach), the volume is flushed synchronously before the unmount, then the card turns to "Safe to Remove" for 3 seconds. Nothing is lost:
//! what was written reads back with the same checksum at the moment of the unmount. Over a private session bus.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::drives::{Drive, EjectOutcome};
use crate::eject::{eject_sequence, Cards};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default)]
struct Note {
    replaces: u32,
    summary: String,
    body: String,
    actions: Vec<String>,
    card: String,
    path: String,
    value: Option<i32>,
    eject_disabled: bool,
    timeout: i32,
}

struct Mock(Arc<Mutex<Vec<Note>>>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Mock {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, _app: String, replaces: u32, _icon: String, summary: String, body: String, actions: Vec<String>, hints: HashMap<String, zbus::zvariant::OwnedValue>, timeout: i32) -> u32 {
        let s = |k: &str| hints.get(k).and_then(|v| String::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
        let mut n = self.0.lock().unwrap();
        n.push(Note {
            replaces,
            summary,
            body,
            actions,
            card: s("x-sankasi-card"),
            path: s("x-sankasi-path"),
            value: hints.get("value").and_then(|v| i32::try_from(v.try_clone().ok()?).ok()),
            eject_disabled: hints.get("x-sankasi-eject-disabled").is_some_and(|v| bool::try_from(v.try_clone().unwrap()).unwrap_or(false)),
            timeout,
        });
        // ids are unique across the buses of parallel tests, as a real service's are (the open and eject tables are keyed by id)
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);
        if replaces > 0 { replaces } else { NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }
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
        let service = zbus::blocking::connection::Builder::address(address.as_str()).unwrap().serve_at("/org/freedesktop/Notifications", Mock(notes.clone())).unwrap().name("org.freedesktop.Notifications").unwrap().build().unwrap();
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

fn drive(mount: &Path) -> Drive {
    Drive { label: "SANDISK".into(), mount_point: mount.to_path_buf(), total_bytes: 1 << 30, free_bytes: 1 << 29, is_removable: true, object_path: String::new(), is_mounted: true, device_path: "/dev/sdz1".into() }
}

/// A checksum (FNV-1a over the bytes): enough to tell a short or torn file from the whole one.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

#[test]
fn bl2574_the_mount_point_is_under_run_media_user_label() {
    assert_eq!(crate::notify::media_mount_path("robin", "SANDISK"), PathBuf::from("/run/media/robin/SANDISK"));
}

#[test]
fn bl2574_mounting_posts_the_card_with_open_and_eject_and_eject_finds_its_drive() {
    let bus = Bus::start();
    let t = tempfile::tempdir().unwrap();
    let mount = t.path().join("SANDISK");
    std::fs::create_dir(&mount).unwrap();
    let id = crate::notify::mounted("SANDISK", &mount).unwrap();
    let n = bus.notes().remove(0);
    assert_eq!((n.summary.as_str(), n.card.as_str(), n.path.as_str()), ("USB Drive Mounted", "usb-mounted", mount.to_str().unwrap()));
    assert_eq!(n.actions, ["default", "Open", "open", "Open", "eject", "Eject"]);
    assert_eq!(crate::notify::open_target(id, "open"), Some(mount.clone()));
    assert_eq!(crate::notify::eject_target(id, "eject"), Some(mount.clone()));
    assert_eq!(crate::notify::eject_target(id, "open"), None);
}

#[derive(Default)]
struct Log(Vec<String>);
struct Posting<'a>(&'a mut Log);
impl Cards for Posting<'_> {
    fn writing(&mut self, id: Option<u32>) -> Option<u32> {
        self.0.0.push("writing".into());
        let id = crate::notify::writing(id, None).ok();
        id
    }
    fn safe(&mut self, id: Option<u32>) {
        self.0.0.push("safe".into());
        let _ = crate::notify::safe_card(id);
    }
}

#[test]
fn bl2574_eject_with_pending_writes_shows_writing_flushes_then_safe_to_remove_with_no_data_lost() {
    let bus = Bus::start();
    let t = tempfile::tempdir().unwrap();
    let mount = t.path().join("SANDISK");
    std::fs::create_dir(&mount).unwrap();
    let card = crate::notify::mounted("SANDISK", &mount).unwrap();
    // the writes: 4 MiB written to the stick and not yet synced
    let data: Vec<u8> = (0..4 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let want = checksum(&data);
    let mut f = std::fs::File::create(mount.join("backup.bin")).unwrap();
    f.write_all(&data).unwrap();
    let mut log = Log::default();
    let events: Mutex<Vec<String>> = Mutex::new(vec![]);
    let outcome = eject_sequence(
        &drive(&mount),
        Some(card),
        &mut Posting(&mut log),
        &|_| true,
        &mut |m| {
            events.lock().unwrap().push("flush".into());
            crate::eject::flush_mount(m)
        },
        &mut |_| {
            events.lock().unwrap().push("unmount".into());
            // at the unmount the file is whole: nothing is lost
            let on_disk = std::fs::read(mount.join("backup.bin")).unwrap();
            assert_eq!((on_disk.len(), checksum(&on_disk)), (data.len(), want), "the stick holds every byte when it is unmounted");
            EjectOutcome::Done
        },
    );
    assert!(matches!(outcome, EjectOutcome::Done));
    assert_eq!(*events.lock().unwrap(), ["flush", "unmount"], "flushed before the unmount");
    assert_eq!(log.0, ["writing", "safe"], "writing first, safe to remove last");
    let notes = bus.notes();
    // mounted, writing (the same card), safe (the same card)
    assert_eq!(notes.len(), 3, "{notes:#?}");
    let (w, s) = (&notes[1], &notes[2]);
    assert_eq!((w.replaces, w.summary.as_str(), w.card.as_str(), w.eject_disabled, w.actions.len()), (card, "Writing\u{2026} do not remove", "usb-writing", true, 0));
    assert_eq!((s.replaces, s.summary.as_str(), s.body.as_str(), s.card.as_str(), s.timeout), (card, "Safe to Remove", "You can unplug the USB drive.", "usb-safe", 3000), "3 seconds, no buttons");
    assert!(s.actions.is_empty());
}

#[test]
fn bl2574_a_busy_volume_flushes_but_is_not_safe_to_remove_and_nothing_pending_skips_the_writing_card() {
    let _bus = Bus::start();
    let t = tempfile::tempdir().unwrap();
    let d = drive(t.path());
    let mut log = Log::default();
    let busy = eject_sequence(&d, None, &mut Posting(&mut log), &|_| false, &mut |_| Ok(()), &mut |_| EjectOutcome::Busy(vec![]));
    assert!(matches!(busy, EjectOutcome::Busy(_)));
    assert!(log.0.is_empty(), "no writing card when nothing is pending, no safe card while the volume is in use");
    let mut log = Log::default();
    let failed = eject_sequence(&d, None, &mut Posting(&mut log), &|_| true, &mut |_| Err(std::io::Error::other("io error")), &mut |_| EjectOutcome::Done);
    assert!(matches!(failed, EjectOutcome::Failed(_)), "a failed flush is not a safe removal");
    assert_eq!(log.0, ["writing"]);
}
