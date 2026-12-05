//! BL1895, BL1896, BL1897 (docs/design/settings-host.md sections 4.2 and 9): who holds what.
//!
//! The host is a broker: it enumerates bundles that declare a pane, loads a pane onto a surface, reads declarations and asks for
//! an index rebuild, and holds no pane capability. A pane receives the capability it declares from the component that owns the
//! resource, through the Permission Broker; the host passes the declaration along and keeps nothing. Sandbox inheritance is a
//! direction, not a stack: a pane is confined by its own profile only, whatever the host's profile forbids.

use super::broker::{BrokerOp, HostProfile};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// An action a process may not take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denied {
    pub what: String,
}

fn denied(what: impl Into<String>) -> Denied {
    Denied { what: what.into() }
}

/// The Permission Broker, as far as loading a pane needs it: the owning component's answer to "may this pane have this?".
pub trait PermissionBroker {
    fn grant(&self, pane_id: &str, capability: &str) -> bool;
}

/// A loaded pane's process: the capabilities it was granted and the directories its own profile lets it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneProcess {
    pub id: String,
    held: BTreeSet<String>,
    profile: PaneProfile,
}

/// A pane's own confinement (its Cell profile): the directories it declared read access to, nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneProfile {
    pub read_dirs: Vec<PathBuf>,
}

impl PaneProfile {
    /// The profile a pane's declaration asks for: each `read:<directory>` entry is a readable directory.
    pub fn from_declaration(declared: &[String]) -> PaneProfile {
        PaneProfile { read_dirs: declared.iter().filter_map(|d| d.strip_prefix("read:")).map(PathBuf::from).collect() }
    }
}

fn inside(path: &Path, dirs: &[PathBuf]) -> bool {
    let Ok(real) = path.canonicalize() else { return false };
    dirs.iter().any(|d| d.canonicalize().is_ok_and(|d| real.starts_with(d)))
}

impl PaneProcess {
    pub fn holds(&self, capability: &str) -> bool {
        self.held.contains(capability)
    }

    /// Use a capability: allowed when the pane was granted it.
    pub fn access(&self, capability: &str) -> Result<(), Denied> {
        if self.holds(capability) { Ok(()) } else { Err(denied(format!("{} does not hold {capability}", self.id))) }
    }

    /// Read a file: confined by the pane's own profile only (BL1897), never by the host's.
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, Denied> {
        if !inside(path, &self.profile.read_dirs) {
            return Err(denied(format!("{} may not read {}", self.id, path.display())));
        }
        std::fs::read(path).map_err(|e| denied(e.to_string()))
    }
}

/// The host process: a broker. It has a capability set, and nothing can put anything in it.
#[derive(Debug, Default)]
pub struct HostProcess {
    held: BTreeSet<String>,
}

impl HostProcess {
    pub fn new() -> HostProcess {
        HostProcess::default()
    }

    /// What the host holds: none of any pane's capabilities.
    pub fn capabilities(&self) -> &BTreeSet<String> {
        &self.held
    }

    /// The host acting for a pane: refused. It holds nothing, and could not grant anything if asked.
    pub fn access(&self, capability: &str) -> Result<(), Denied> {
        if self.held.contains(capability) { Ok(()) } else { Err(denied(format!("the host holds no {capability}"))) }
    }

    /// Load a pane onto a surface. The pane's declaration goes to the Permission Broker; whatever it grants is held by the pane's
    /// own process. The host keeps none of it.
    pub fn load_pane(&self, broker: &dyn PermissionBroker, id: &str, declared: &[String]) -> PaneProcess {
        let held = declared.iter().filter(|c| !c.starts_with("read:") && broker.grant(id, c)).cloned().collect();
        PaneProcess { id: id.to_string(), held, profile: PaneProfile::from_declaration(declared) }
    }
}

/// The host running under its profile (BL1896): every thing it does goes through here, and only the four broker operations and
/// reads inside the bundle directories are allowed.
pub struct HostSandbox {
    profile: HostProfile,
    bundle_dirs: Vec<PathBuf>,
    rebuilds: std::cell::Cell<u32>,
}

impl HostSandbox {
    pub fn new(profile: HostProfile, bundle_dirs: Vec<PathBuf>) -> HostSandbox {
        HostSandbox { profile, bundle_dirs, rebuilds: std::cell::Cell::new(0) }
    }

    fn allow(&self, op: BrokerOp) -> Result<(), Denied> {
        if self.profile.operations.contains(&op) { Ok(()) } else { Err(denied(format!("{} is not in the host's profile", op.name()))) }
    }

    /// Broker operation: the bundles (directories) that declare a pane, i.e. hold a `pane.toml`.
    pub fn enumerate_bundles(&self) -> Result<Vec<PathBuf>, Denied> {
        self.allow(BrokerOp::EnumerateBundles)?;
        let mut out = vec![];
        for dir in &self.bundle_dirs {
            for entry in std::fs::read_dir(dir).map_err(|e| denied(e.to_string()))?.flatten() {
                if entry.path().join("pane.toml").is_file() {
                    out.push(entry.path());
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Broker operation: read a bundle's declaration.
    pub fn read_declaration(&self, bundle: &Path) -> Result<String, Denied> {
        self.allow(BrokerOp::ReadDeclarations)?;
        self.read(&bundle.join("pane.toml")).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// Broker operation: load a pane onto a surface (its own process, with what the Permission Broker grants it).
    pub fn load_pane(&self, broker: &dyn PermissionBroker, id: &str, declared: &[String]) -> Result<PaneProcess, Denied> {
        self.allow(BrokerOp::LoadPane)?;
        Ok(HostProcess::new().load_pane(broker, id, declared))
    }

    /// Broker operation: ask for the pane index to be rebuilt.
    pub fn request_index_rebuild(&self) -> Result<u32, Denied> {
        self.allow(BrokerOp::RebuildIndex)?;
        self.rebuilds.set(self.rebuilds.get() + 1);
        Ok(self.rebuilds.get())
    }

    /// A file read by the host: only inside its bundle directories (no namespace-wide read).
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, Denied> {
        if !inside(path, &self.bundle_dirs) {
            return Err(denied(format!("the host may not read {}", path.display())));
        }
        std::fs::read(path).map_err(|e| denied(e.to_string()))
    }

    /// A D-Bus call to another application: the host does not script other applications.
    pub fn dbus_call(&self, application: &str, method: &str) -> Result<(), Denied> {
        Err(denied(format!("the host does not script {application} ({method})")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A fake Permission Broker: it grants a pane exactly what its table says.
    struct FakeBroker(BTreeMap<&'static str, Vec<&'static str>>);
    impl PermissionBroker for FakeBroker {
        fn grant(&self, pane_id: &str, capability: &str) -> bool {
            self.0.get(pane_id).is_some_and(|c| c.contains(&capability))
        }
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // BL1895
    #[test]
    fn a_pane_declaring_calendar_read_holds_it_and_the_host_holds_none_and_cannot_read_the_calendar() {
        let broker = FakeBroker(BTreeMap::from([("calendar-pane", vec!["calendar-read"])]));
        let host = HostProcess::new();
        assert!(host.capabilities().is_empty(), "before any load");
        let pane = host.load_pane(&broker, "calendar-pane", &strings(&["calendar-read"]));
        assert!(pane.holds("calendar-read"), "the pane process holds what it declared and the owner granted");
        assert!(pane.access("calendar-read").is_ok());
        assert!(host.capabilities().is_empty(), "the host's capability set contains none of it: {:?}", host.capabilities());
        assert!(!host.capabilities().contains("calendar-read"));
        let refused = host.access("calendar-read").unwrap_err();
        assert!(refused.what.contains("calendar-read"), "a host-side attempt to read the calendar is denied: {refused:?}");
        // a pane the owner does not grant gets nothing, and the host still holds nothing
        let other = host.load_pane(&FakeBroker(BTreeMap::new()), "calendar-pane", &strings(&["calendar-read"]));
        assert!(!other.holds("calendar-read") && other.access("calendar-read").is_err());
        assert!(host.capabilities().is_empty());
    }

    // BL1896
    #[test]
    fn the_host_under_its_profile_denies_reads_outside_its_bundles_and_dbus_calls_while_the_four_broker_operations_work() {
        let profile = super::super::broker::builtin().unwrap();
        let root = tempfile::tempdir().unwrap();
        let bundles = root.path().join("bundles");
        std::fs::create_dir_all(bundles.join("alpha")).unwrap();
        std::fs::write(bundles.join("alpha/pane.toml"), "id = \"alpha\"\n").unwrap();
        std::fs::create_dir_all(bundles.join("not-a-pane")).unwrap();
        let outside = root.path().join("secret.txt");
        std::fs::write(&outside, "do not read").unwrap();
        let sandbox = HostSandbox::new(profile, vec![bundles.clone()]);

        // the four broker operations succeed
        let found = sandbox.enumerate_bundles().expect("enumerate bundles");
        assert_eq!(found, vec![bundles.join("alpha")], "only a bundle that declares a pane");
        assert_eq!(sandbox.read_declaration(&found[0]).expect("read declarations"), "id = \"alpha\"\n");
        let pane = sandbox.load_pane(&FakeBroker(BTreeMap::new()), "alpha", &[]).expect("load a pane");
        assert_eq!(pane.id, "alpha");
        assert_eq!(sandbox.request_index_rebuild().expect("rebuild index"), 1);

        // and nothing beyond them
        assert!(sandbox.read(&outside).is_err(), "a read outside the bundle directories is denied");
        assert!(sandbox.read(Path::new("/etc/passwd")).is_err(), "no namespace-wide read");
        assert!(sandbox.read(&bundles.join("alpha/../../secret.txt")).is_err(), "a path that climbs out is denied");
        assert!(sandbox.dbus_call("org.sankasi.Calendar", "ListEvents").is_err(), "a D-Bus call to another application is denied");

        // a profile without an operation refuses it
        let mut narrow = super::super::broker::builtin().unwrap();
        narrow.operations.retain(|o| *o != BrokerOp::RebuildIndex);
        assert!(HostSandbox::new(narrow, vec![bundles]).request_index_rebuild().is_err());
    }

    // BL1897
    #[test]
    fn a_pane_is_confined_by_its_own_profile_only_not_the_hosts() {
        let profile = super::super::broker::builtin().unwrap();
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let file = data.join("note.txt");
        std::fs::write(&file, "pane data").unwrap();
        // the host's profile forbids this directory: its bundle directory is somewhere else
        let bundles = root.path().join("bundles");
        std::fs::create_dir_all(&bundles).unwrap();
        let sandbox = HostSandbox::new(profile, vec![bundles]);
        assert!(sandbox.read(&file).is_err(), "the host's profile forbids the read");
        let broker = FakeBroker(BTreeMap::new());
        let declared = vec![format!("read:{}", data.display())];
        let with = sandbox.load_pane(&broker, "reader", &declared).unwrap();
        assert_eq!(with.read(&file).unwrap(), b"pane data", "the pane's own declaration governs: it can read what the host cannot");
        let without = sandbox.load_pane(&broker, "other", &[]).unwrap();
        assert!(without.read(&file).is_err(), "a pane without the declaration is denied the same read");
    }
}
