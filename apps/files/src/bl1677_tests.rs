//! BL1677: encrypted volume unlock against a fake udisks2 service on a private bus: the passphrase travels only in the
//! Unlock D-Bus call, a wrong one is an inline error with a retry, nothing logs it, and eject locks the device again.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::drives::udisks::{Client, Objects, TEST_BUS};
use crate::sidebar::Sidebar;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const ROOT: &str = "/org/freedesktop/UDisks2";
const BACKING: &str = "/org/freedesktop/UDisks2/block_devices/sdz1";
const CLEAR: &str = "/org/freedesktop/UDisks2/block_devices/dm_0";
const DRIVE: &str = "/org/freedesktop/UDisks2/drives/Vault_USB";
const GOOD: &str = "correct horse battery staple";
const WRONG: &str = "hunter2-not-it";

#[derive(Default)]
struct State {
    unlocked: bool,
    mounted: bool,
    mount: PathBuf,
    /// Every call as udisks2 saw it: (method, passphrase argument).
    calls: Vec<(String, String)>,
}
type Shared = Arc<Mutex<State>>;

fn value<T: Into<Value<'static>>>(v: T) -> OwnedValue {
    OwnedValue::try_from(v.into()).unwrap()
}
fn nul(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}
fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p).unwrap()
}

fn objects(s: &State) -> Objects {
    let mut o = Objects::new();
    o.insert(path(DRIVE), HashMap::from([("org.freedesktop.UDisks2.Drive".into(), HashMap::from([("ConnectionBus".into(), value("usb")), ("Removable".into(), value(true)), ("CanPowerOff".into(), value(true)), ("Ejectable".into(), value(false))]))]));
    o.insert(
        path(BACKING),
        HashMap::from([
            ("org.freedesktop.UDisks2.Block".into(), HashMap::from([("Device".into(), value(nul(b"/dev/sdz1"))), ("Drive".into(), value(path(DRIVE))), ("IdLabel".into(), value("Vault")), ("Size".into(), value(8_000_000_000u64)), ("IdType".into(), value("crypto_LUKS"))])),
            ("org.freedesktop.UDisks2.Encrypted".into(), HashMap::from([("CleartextDevice".into(), value(path(if s.unlocked { CLEAR } else { "/" })))])),
        ]),
    );
    if s.unlocked {
        let mounts = if s.mounted { vec![nul(s.mount.as_os_str().as_encoded_bytes())] } else { vec![] };
        o.insert(
            path(CLEAR),
            HashMap::from([
                ("org.freedesktop.UDisks2.Block".into(), HashMap::from([("Device".into(), value(nul(b"/dev/dm-0"))), ("Drive".into(), value(path("/"))), ("CryptoBackingDevice".into(), value(path(BACKING))), ("IdLabel".into(), value("Vault")), ("Size".into(), value(8_000_000_000u64))])),
                ("org.freedesktop.UDisks2.Filesystem".into(), HashMap::from([("MountPoints".into(), value(mounts))])),
            ]),
        );
    }
    o
}

struct Manager(Shared);
#[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Manager {
    fn get_managed_objects(&self) -> Objects {
        objects(&self.0.lock().unwrap())
    }
}
struct Encrypted(Shared);
#[zbus::interface(name = "org.freedesktop.UDisks2.Encrypted")]
impl Encrypted {
    fn unlock(&self, passphrase: String, _options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<OwnedObjectPath> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(("Unlock".into(), passphrase.clone()));
        if passphrase != GOOD {
            return Err(zbus::fdo::Error::Failed("Error unlocking /dev/sdz1: Failed to activate device: Operation not permitted".into()));
        }
        s.unlocked = true;
        Ok(path(CLEAR))
    }
    fn lock(&self, _options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(("Lock".into(), String::new()));
        s.unlocked = false;
        s.mounted = false;
        Ok(())
    }
}
struct Filesystem(Shared);
#[zbus::interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl Filesystem {
    fn mount(&self, _options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<String> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(("Mount".into(), String::new()));
        s.mounted = true;
        Ok(s.mount.to_string_lossy().into_owned())
    }
    fn unmount(&self, _options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(("Unmount".into(), String::new()));
        s.mounted = false;
        Ok(())
    }
}
struct Hardware(Shared);
#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl Hardware {
    fn power_off(&self, _options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        self.0.lock().unwrap().calls.push(("PowerOff".into(), String::new()));
        Ok(())
    }
}

struct Fake {
    daemon: Child,
    _conn: zbus::blocking::Connection,
    state: Shared,
}
impl Drop for Fake {
    fn drop(&mut self) {
        TEST_BUS.with(|b| *b.borrow_mut() = None);
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn start(mount: PathBuf) -> Fake {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("a private bus needs dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    let state: Shared = Arc::new(Mutex::new(State { mount, ..Default::default() }));
    let conn = zbus::blocking::connection::Builder::address(address.as_str())
        .unwrap()
        .serve_at(ROOT, Manager(state.clone()))
        .unwrap()
        .serve_at(BACKING, Encrypted(state.clone()))
        .unwrap()
        .serve_at(CLEAR, Filesystem(state.clone()))
        .unwrap()
        .serve_at(DRIVE, Hardware(state.clone()))
        .unwrap()
        .name("org.freedesktop.UDisks2")
        .unwrap()
        .build()
        .unwrap();
    TEST_BUS.with(|b| *b.borrow_mut() = Some(address));
    Fake { daemon, _conn: conn, state }
}

fn type_text(w: &mut Win, s: &str) {
    assert!(crate::handle_text(&mut w.model, s));
}

#[test]
fn a_locked_volume_shows_a_lock_badge_and_unlock_prompts_in_a_dialog_then_mounts_it() {
    let t = tempfile::tempdir().unwrap();
    let vault = t.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("secret.txt"), "inside").unwrap();
    let fake = start(vault.clone());
    crate::drives::test_runner::install(vec![]); // any udisksctl command line would be recorded here
    let client = Client::system().unwrap();
    let drives = client.list().unwrap();
    assert_eq!(drives.len(), 1);
    assert_eq!(drives[0].label, "Vault");
    assert!(!drives[0].is_mounted && crate::drives::is_locked(&drives[0]), "listed as a locked drive");

    let mut w = Win::new(t.path());
    let mut sb = Sidebar::new();
    sb.set_drives_for_test(drives.clone());
    // the sidebar row says Locked (words) and draws the lock icon: pixels differ from the same row when unlocked
    // clicking the row asks for the passphrase in the Sankasi dialog
    let _ = sb.click(sb.storage_first_row_y() + 36 + 18);
    let d = sb.take_unlock_request().expect("a locked volume asks for its passphrase instead of mounting");
    w.model.open_unlock(&d);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Unlock(_))));
    w.draw();
    assert!(w.registered(&Act::UnlockSubmit) && w.registered(&Act::UnlockCancel));

    // a wrong passphrase: an inline error, the dialog stays, the field is empty for a retry
    type_text(&mut w, WRONG);
    assert!(crate::crypto::key(&mut w.model, 28, None)); // Enter
    let Some(ActiveDialog::Unlock(dlg)) = &w.model.active_dialog else { panic!("the dialog stays open after a wrong passphrase") };
    let err = dlg.error.clone().expect("an inline error");
    assert!(err.contains("did not unlock") && err.contains("try again"), "{err}");
    assert!(dlg.passphrase.is_empty(), "cleared for the retry");
    assert!(!err.contains(WRONG));
    // the retry works
    type_text(&mut w, GOOD);
    assert!(w.click(&Act::UnlockSubmit));
    assert!(w.model.active_dialog.is_none(), "unlocked");
    assert_eq!(w.model.current_path_str(), vault.to_str().unwrap(), "and opened");
    assert!(w.model.op_notice.as_deref().unwrap().contains("is unlocked"));

    // udisks2 received the passphrase only as the argument of its Unlock call
    let calls = fake.state.lock().unwrap().calls.clone();
    assert_eq!(calls.iter().filter(|(m, _)| m == "Unlock").map(|(_, p)| p.as_str()).collect::<Vec<_>>(), [WRONG, GOOD]);
    assert!(calls.iter().any(|(m, _)| m == "Mount"));
    // nothing touched a command line, and nothing that can be printed or logged holds the secret
    assert!(crate::drives::test_runner::calls().is_empty(), "no udisksctl or cryptsetup process: {:?}", crate::drives::test_runner::calls());
    for secret in [WRONG, GOOD] {
        let shown = format!("{:?} {:?} {:?} {:?}", w.model.active_dialog, w.model.error_message, w.model.op_notice, crate::drives::udisks::is_locked(secret));
        assert!(!shown.contains(secret), "{shown}");
    }
    let mut dbg = crate::dialogs::UnlockDialog { label: "V".into(), object_path: "/x".into(), passphrase: GOOD.into(), error: None };
    assert!(!format!("{dbg:?}").contains(GOOD), "Debug hides the passphrase");
    dbg.passphrase.clear();
    let state_dir = std::path::Path::new(&crate::tenv::var("HOME").unwrap()).join(".local/state/sankasi");
    if let Ok(rd) = std::fs::read_dir(&state_dir) {
        for e in rd.flatten() {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            assert!(!text.contains(GOOD) && !text.contains(WRONG), "{:?} holds a passphrase", e.path());
        }
    }
}

#[test]
fn ejecting_an_unlocked_volume_unmounts_locks_it_again_and_powers_the_drive_off() {
    let t = tempfile::tempdir().unwrap();
    let vault = t.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    let fake = start(vault);
    let client = Client::system().unwrap();
    let locked = client.list().unwrap().remove(0);
    client.unlock(&locked.object_path, GOOD).unwrap();
    client.mount(CLEAR).unwrap();
    let listed = client.list().unwrap();
    assert_eq!(listed.len(), 1, "the unlocked volume is the drive now");
    assert!(listed[0].is_mounted && !crate::drives::is_locked(&listed[0]));
    assert_eq!(listed[0].object_path, CLEAR);
    client.eject(&listed[0]).unwrap();
    let methods: Vec<String> = fake.state.lock().unwrap().calls.iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(methods, ["Unlock", "Mount", "Unmount", "Lock", "PowerOff"], "unmount, lock, then eject");
    assert!(!fake.state.lock().unwrap().unlocked);
}

#[test]
fn an_empty_passphrase_is_not_sent_and_cancel_closes_the_dialog() {
    let t = tempfile::tempdir().unwrap();
    let fake = start(t.path().to_path_buf());
    let drive = Client::system().unwrap().list().unwrap().remove(0);
    let mut w = Win::new(t.path());
    w.model.open_unlock(&drive);
    assert!(crate::crypto::key(&mut w.model, 28, None));
    let Some(ActiveDialog::Unlock(d)) = &w.model.active_dialog else { panic!() };
    assert_eq!(d.error.as_deref(), Some("Type the passphrase first."));
    assert!(fake.state.lock().unwrap().calls.is_empty(), "nothing was sent");
    assert!(crate::crypto::key(&mut w.model, 1, None)); // Escape
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn the_sidebar_row_of_a_locked_volume_is_painted_with_the_badge() {
    use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
    let drive = crate::drives::Drive { label: "Vault".into(), mount_point: PathBuf::new(), total_bytes: 8_000_000_000, free_bytes: 0, is_removable: true, object_path: BACKING.into(), is_mounted: false, device_path: "/dev/sdz1".into() };
    let paint = |locked: bool| {
        crate::drives::udisks::set_locked(if locked { vec![BACKING.to_string()] } else { vec![] });
        let mut sb = Sidebar::new();
        sb.set_drives_for_test(vec![drive.clone()]);
        let theme = sankasi_ui::theme::Theme::dark();
        let mut f = Renderer::new_scaled_f(260, 900, 1.0);
        f.clear(theme.bg);
        sb.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 260, None);
        f.pixels().to_vec()
    };
    let (locked, plain) = (paint(true), paint(false));
    assert_ne!(locked, plain, "a locked volume says Locked and carries the lock icon");
    let diff = locked.iter().zip(&plain).filter(|(a, b)| a != b).count();
    assert!(diff > 60, "{diff} pixels differ: the word and the icon");
    crate::drives::udisks::set_locked(vec![]);
}
