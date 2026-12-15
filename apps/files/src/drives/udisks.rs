//! BL387: real UDisks2 ObjectManager snapshots and filesystem/drive methods.
//! Protocol: https://storaged.org/doc/udisks2-api/latest/gdbus-org.freedesktop.UDisks2.Drive.html
use super::Drive;
use std::{collections::HashMap, os::unix::ffi::OsStringExt, path::PathBuf};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue},
};
const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const FS: &str = "org.freedesktop.UDisks2.Filesystem";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";

/// BL1677: object paths of the LUKS devices that are locked right now (set by every listing), for the sidebar's lock badge.
#[cfg(not(test))]
static LOCKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
// tests run in parallel threads with their own fake services: each thread has its own set
#[cfg(test)]
thread_local! {
    static LOCKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn is_locked(object_path: &str) -> bool {
    #[cfg(not(test))]
    return LOCKED.lock().unwrap().iter().any(|p| p == object_path);
    #[cfg(test)]
    LOCKED.with(|l| l.borrow().iter().any(|p| p == object_path))
}

pub(crate) fn set_locked(paths: Vec<String>) {
    #[cfg(not(test))]
    {
        *LOCKED.lock().unwrap() = paths;
    }
    #[cfg(test)]
    LOCKED.with(|l| *l.borrow_mut() = paths);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockError {
    WrongPassphrase,
    Failed(String),
}

#[cfg(test)]
thread_local! {
    /// Tests point the client at a private bus instead of the system bus.
    pub(crate) static TEST_BUS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
pub type Properties = HashMap<String, OwnedValue>;
pub type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;
fn property<T: TryFrom<OwnedValue>>(props: &Properties, name: &str) -> Option<T> {
    props.get(name)?.try_clone().ok()?.try_into().ok()
}
fn bytes_path(mut bytes: Vec<u8>) -> PathBuf {
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}
#[derive(Clone)]
pub struct Client(Connection);
impl Client {
    pub fn system() -> Result<Self, String> {
        #[cfg(test)]
        if let Some(address) = TEST_BUS.with(|b| b.borrow().clone()) {
            return Ok(Client::at(&address));
        }
        Connection::system().map(Self).map_err(|e| e.to_string())
    }
    #[cfg(test)]
    pub fn at(address: &str) -> Self {
        Self(
            zbus::blocking::connection::Builder::address(address)
                .unwrap()
                .build()
                .unwrap(),
        )
    }
    fn objects(&self) -> Result<Objects, String> {
        Proxy::new(&self.0, SERVICE, ROOT, "org.freedesktop.DBus.ObjectManager")
            .and_then(|p| p.call("GetManagedObjects", &()))
            .map_err(|e| e.to_string())
    }
    pub fn list(&self) -> Result<Vec<Drive>, String> {
        let objects = self.objects()?;
        let mut result = Vec::new();
        let mut locked = Vec::new();
        for (path, ifaces) in &objects {
            let Some(block) = ifaces.get(BLOCK) else {
                continue;
            };
            // BL1677: a locked LUKS device is listed as an unmounted, locked drive
            let is_locked_luks = ifaces.get(ENCRYPTED).is_some_and(|e| property::<OwnedObjectPath>(e, "CleartextDevice").is_some_and(|c| c.as_str() == "/"));
            if is_locked_luks && !property::<bool>(block, "HintIgnore").unwrap_or(false) {
                let drive = property::<OwnedObjectPath>(block, "Drive").and_then(|p| objects.get(&p)).and_then(|i| i.get(DRIVE));
                let removable = drive.is_some_and(|d| {
                    property::<bool>(d, "Removable").unwrap_or(false) || property::<bool>(d, "MediaRemovable").unwrap_or(false) || property::<bool>(d, "Ejectable").unwrap_or(false) || property::<String>(d, "ConnectionBus").as_deref() == Some("usb")
                });
                let device = property::<Vec<u8>>(block, "Device").map(bytes_path).unwrap_or_default();
                if removable && !device.as_os_str().is_empty() {
                    let label = property::<String>(block, "IdLabel").filter(|s| !s.is_empty()).unwrap_or_else(|| "Encrypted volume".into());
                    locked.push(path.to_string());
                    result.push(Drive { label, mount_point: PathBuf::new(), total_bytes: property::<u64>(block, "Size").unwrap_or(0), free_bytes: 0, is_removable: true, object_path: path.to_string(), is_mounted: false, device_path: device.to_string_lossy().into_owned() });
                }
                continue;
            }
            let Some(filesystem) = ifaces.get(FS) else {
                continue;
            };
            if property::<bool>(block, "HintIgnore").unwrap_or(false) {
                continue;
            }
            // BL5290 (loop #41): snap / app-image mounts (squashfs or iso9660 on a
            // loop device) are not user drives. loop_owner() marks them removable,
            // so they flooded the sidebar DRIVES section with loop0..loopN rows
            // (each "0 B free") and pushed the list into the footer band. Skip them.
            if is_image_loop(&objects, path, ifaces) {
                continue;
            }
            // BL1677: an unlocked volume takes the drive of the device it was unlocked from
            let backing = property::<OwnedObjectPath>(block, "CryptoBackingDevice").filter(|p| p.as_str() != "/");
            let parent = backing
                .as_ref()
                .and_then(|b| objects.get(b))
                .and_then(|i| i.get(BLOCK))
                .and_then(|b| property::<OwnedObjectPath>(b, "Drive"))
                .or_else(|| property::<OwnedObjectPath>(block, "Drive"));
            let drive = parent
                .as_ref()
                .and_then(|p| objects.get(p))
                .and_then(|i| i.get(DRIVE));
            let removable = loop_owner(&objects, path, ifaces).is_some()
                || drive.is_some_and(|d| {
                    property::<bool>(d, "Removable").unwrap_or(false)
                        || property::<bool>(d, "MediaRemovable").unwrap_or(false)
                        || property::<bool>(d, "Ejectable").unwrap_or(false)
                        || property::<String>(d, "ConnectionBus").as_deref() == Some("usb")
                });
            let size = property::<u64>(block, "Size").unwrap_or(0);
            if !removable || size == 0 {
                continue;
            }
            let mounts = property::<Vec<Vec<u8>>>(filesystem, "MountPoints").unwrap_or_default();
            let mounts: Vec<_> = mounts
                .into_iter()
                .map(bytes_path)
                .filter(|p| !p.as_os_str().is_empty())
                .collect();
            if mounts.iter().any(|p| p == std::path::Path::new("/")) {
                continue;
            }
            let device = property::<Vec<u8>>(block, "Device")
                .map(bytes_path)
                .unwrap_or_default();
            if device.as_os_str().is_empty() {
                continue;
            }
            let label = property::<String>(block, "IdLabel")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    device
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            let mount_point = mounts.first().cloned().unwrap_or_default();
            let mounted = !mount_point.as_os_str().is_empty();
            let (total, free) = if mounted {
                super::get_fs_space_pub(&mount_point)
            } else {
                (size, 0)
            };
            result.push(Drive {
                label,
                mount_point,
                total_bytes: total,
                free_bytes: free,
                is_removable: true,
                object_path: path.to_string(),
                is_mounted: mounted,
                device_path: device.to_string_lossy().into_owned(),
            });
        }
        result.sort_by(|a, b| a.device_path.cmp(&b.device_path));
        set_locked(locked);
        Ok(result)
    }

    /// BL1677: unlock a LUKS device. The passphrase travels only in this D-Bus call to udisks2: it is never put on a
    /// command line, in an environment variable, or in a log, and it is scrubbed from any error text that comes back.
    /// Returns the object path of the unlocked (cleartext) device.
    pub fn unlock(&self, path: &str, passphrase: &str) -> Result<String, UnlockError> {
        let options: HashMap<&str, OwnedValue> = HashMap::new();
        let r: Result<OwnedObjectPath, zbus::Error> = Proxy::new(&self.0, SERVICE, path, ENCRYPTED).and_then(|p| p.call("Unlock", &(passphrase, options)));
        match r {
            Ok(p) => Ok(p.to_string()),
            Err(e) => {
                let text = e.to_string().replace(passphrase, "[hidden]");
                let lower = text.to_lowercase();
                if !passphrase.is_empty() && (lower.contains("operation not permitted") || lower.contains("incorrect passphrase") || lower.contains("no key available") || lower.contains("bad passphrase")) {
                    Err(UnlockError::WrongPassphrase)
                } else {
                    Err(UnlockError::Failed(text))
                }
            }
        }
    }

    /// BL1677: lock an unlocked LUKS device again.
    pub fn lock(&self, path: &str) -> Result<(), String> {
        self.action(path, ENCRYPTED, "Lock")
    }
    pub fn mount(&self, path: &str) -> Result<PathBuf, String> {
        let options: HashMap<&str, OwnedValue> = HashMap::new();
        let point: String = Proxy::new(&self.0, SERVICE, path, FS)
            .and_then(|p| p.call("Mount", &(options,)))
            .map_err(|e| e.to_string())?;
        if !std::path::Path::new(&point).is_absolute() {
            return Err("UDisks returned an invalid mount point".into());
        }
        Ok(PathBuf::from(point))
    }
    pub fn eject(&self, target: &Drive) -> Result<(), String> {
        let objects = self.objects()?;
        // BL1677: an unlocked volume is unmounted and locked again before its drive is ejected
        let backing = objects
            .iter()
            .find(|(p, _)| p.as_str() == target.object_path)
            .and_then(|(_, i)| i.get(BLOCK))
            .and_then(|b| property::<OwnedObjectPath>(b, "CryptoBackingDevice"))
            .filter(|p| p.as_str() != "/");
        if let Some(backing) = backing {
            if objects.get(&OwnedObjectPath::try_from(target.object_path.clone()).map_err(|e| e.to_string())?).and_then(|i| i.get(FS)).and_then(|f| property::<Vec<Vec<u8>>>(f, "MountPoints")).is_some_and(|m| !m.is_empty()) {
                self.action(&target.object_path, FS, "Unmount")?;
            }
            self.lock(backing.as_str())?;
            let mut as_backing = target.clone();
            as_backing.object_path = backing.to_string();
            return self.eject(&as_backing);
        }
        let object = objects
            .iter()
            .find(|(p, _)| p.as_str() == target.object_path)
            .map(|(_, i)| i)
            .ok_or("The drive was unplugged")?;
        let block = object.get(BLOCK).ok_or("Missing block device")?;
        let parent: OwnedObjectPath = property(block, "Drive").ok_or("Missing parent drive")?;
        let loop_path = loop_owner(
            &objects,
            &OwnedObjectPath::try_from(target.object_path.clone()).map_err(|e| e.to_string())?,
            object,
        );
        // PowerOff can affect another Drive on the same physical USB device.
        // Do not silently unmount a distinct drive that the user did not select.
        if loop_path.is_none() {
            if let Some(drive) = objects.get(&parent).and_then(|i| i.get(DRIVE)) {
                let power_off = property::<bool>(drive, "CanPowerOff").unwrap_or(false)
                    && !property::<bool>(drive, "Ejectable").unwrap_or(false);
                if let Some(sibling) =
                    property::<String>(drive, "SiblingId").filter(|s| !s.is_empty())
                {
                    if power_off {
                        for ifaces in objects.values() {
                            let Some(other) = ifaces
                                .get(BLOCK)
                                .and_then(|b| property::<OwnedObjectPath>(b, "Drive"))
                            else {
                                continue;
                            };
                            if other == parent {
                                continue;
                            }
                            let related = objects
                                .get(&other)
                                .and_then(|i| i.get(DRIVE))
                                .and_then(|d| property::<String>(d, "SiblingId"))
                                .as_ref()
                                == Some(&sibling);
                            let mounted = ifaces
                                .get(FS)
                                .and_then(|f| property::<Vec<Vec<u8>>>(f, "MountPoints"))
                                .is_some_and(|m| !m.is_empty());
                            if related && mounted {
                                return Err(
                                    "Another drive on this USB device is mounted; eject it first"
                                        .into(),
                                );
                            }
                        }
                    }
                }
            }
        }
        let mut unmount = Vec::new();
        for (path, ifaces) in &objects {
            let same = if let Some(loop_path) = &loop_path {
                loop_owner(&objects, path, ifaces).as_ref() == Some(loop_path)
            } else {
                parent.as_str() != "/"
                    && ifaces
                        .get(BLOCK)
                        .and_then(|b| property::<OwnedObjectPath>(b, "Drive"))
                        .as_ref()
                        == Some(&parent)
            };
            if !same && path.as_str() != target.object_path {
                continue;
            }
            if let Some(filesystem) = ifaces.get(FS) {
                let mounts =
                    property::<Vec<Vec<u8>>>(filesystem, "MountPoints").unwrap_or_default();
                if mounts
                    .iter()
                    .cloned()
                    .map(bytes_path)
                    .any(|p| p == std::path::Path::new("/"))
                {
                    return Err("The system drive cannot be ejected".into());
                }
                if !mounts.is_empty() {
                    unmount.push(path.clone());
                }
            }
        }
        unmount.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in unmount {
            self.action(path.as_str(), FS, "Unmount")?;
        }
        if let Some(path) = loop_path {
            return self.action(path.as_str(), LOOP, "Delete");
        }
        let drive = objects
            .get(&parent)
            .and_then(|i| i.get(DRIVE))
            .ok_or("Missing parent drive properties")?;
        if property::<bool>(drive, "Ejectable").unwrap_or(false) {
            self.action(parent.as_str(), DRIVE, "Eject")
        } else if property::<bool>(drive, "CanPowerOff").unwrap_or(false) {
            self.action(parent.as_str(), DRIVE, "PowerOff")
        } else {
            Ok(())
        } // e.g. a card reader: unmounted and safe to remove, still attached.
    }
    fn action(&self, path: &str, interface: &str, method: &str) -> Result<(), String> {
        let options: HashMap<&str, OwnedValue> = HashMap::new();
        Proxy::new(&self.0, SERVICE, path, interface)
            .and_then(|p| p.call(method, &(options,)))
            .map_err(|e| e.to_string())
    }
}

/// BL5290 (loop #41): true for a snap / app-image mount — a loop-backed block
/// device whose filesystem is a read-only image (squashfs or iso9660). udisks2
/// reports these as removable, so without this filter the sidebar DRIVES list
/// fills with loop0..loopN "0 B free" rows that are not user drives.
pub(crate) fn is_image_loop(
    objects: &Objects,
    path: &OwnedObjectPath,
    ifaces: &HashMap<String, Properties>,
) -> bool {
    if loop_owner(objects, path, ifaces).is_none() {
        return false;
    }
    let Some(block) = ifaces.get(BLOCK) else { return false; };
    let id_type = property::<String>(block, "IdType").unwrap_or_default();
    matches!(id_type.as_str(), "squashfs" | "iso9660")
}

fn loop_owner(
    objects: &Objects,
    path: &OwnedObjectPath,
    ifaces: &HashMap<String, Properties>,
) -> Option<OwnedObjectPath> {
    if ifaces.contains_key(LOOP) {
        return Some(path.clone());
    }
    let table: OwnedObjectPath = property(ifaces.get(PARTITION)?, "Table")?;
    objects.get(&table)?.contains_key(LOOP).then_some(table)
}
