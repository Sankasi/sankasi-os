//! A private system bus with python-dbusmock services on it, for tests of the panes that talk to a system service
//! (NetworkManager, AccountsService, timedated: BL2128, BL2156, BL2157).
//!
//! These are dbusmock stand-ins, not the real daemons: dbusmock implements the D-Bus API of each service from a template, so the
//! pane's own client code (zbus, busctl, timedatectl) is exercised for real against a bus nothing else shares, but the daemon's own
//! behaviour is the template's. dbusmock lives in a virtualenv under /data on the build hosts (no system install, no sudo):
//! `python3 -m venv --system-site-packages /data/sk-dbusmock-venv && /data/sk-dbusmock-venv/bin/pip install python-dbusmock`
//! (0.38.1; the venv inherits the system python3-dbus and python3-gi). Override the location with SANKASI_TEST_DBUSMOCK_VENV.
//! Every child is stopped by its process id when the bus is dropped.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const DEFAULT_VENV: &str = "/data/sk-dbusmock-venv";

pub fn venv() -> PathBuf {
    PathBuf::from(std::env::var("SANKASI_TEST_DBUSMOCK_VENV").unwrap_or_else(|_| DEFAULT_VENV.into()))
}

pub struct MockBus {
    dir: PathBuf,
    children: Vec<Child>,
}

impl MockBus {
    pub fn start() -> MockBus {
        let python = venv().join("bin/python");
        assert!(python.exists(), "dbusmock venv missing at {}: see the header of dbusmock_harness.rs", venv().display());
        let dir = std::env::temp_dir().join(format!("skdm-{}-{:x}", std::process::id(), nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut me = MockBus { dir, children: Vec::new() };
        let bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", &format!("--address=unix:path={}", me.dir.join("bus").display())])
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon");
        me.children.push(bus);
        wait(|| me.dir.join("bus").exists(), "the private bus");
        // Settings' own command line clients (busctl, timedatectl) and the test's tools now reach this bus, on this thread only
        crate::service_cli::set_test_env(Some(vec![("DBUS_SYSTEM_BUS_ADDRESS".into(), me.address())]));
        me
    }

    /// The bus address, for a client that takes one (zbus) and as DBUS_SYSTEM_BUS_ADDRESS for the command line clients.
    pub fn address(&self) -> String {
        format!("unix:path={}", self.dir.join("bus").display())
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// A command in the environment of a client of this bus.
    pub fn tool(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DBUS_SYSTEM_BUS_ADDRESS", self.address())
            .env("DBUS_SESSION_BUS_ADDRESS", self.address())
            .env("LC_ALL", "C");
        c
    }

    /// Run python code in the venv against this bus (`bus = dbus.SystemBus()` is ready); returns stdout. Panics on failure.
    pub fn python(&self, code: &str) -> String {
        let prelude = "import dbus, sys\nbus = dbus.SystemBus()\n";
        let o = self.tool(venv().join("bin/python").to_str().unwrap()).args(["-c", &format!("{prelude}{code}")]).output().expect("python");
        assert!(o.status.success(), "python failed: {}\n{}", String::from_utf8_lossy(&o.stderr), code);
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    /// Start a dbusmock service from a template (a dbusmock template name or a path to a template file) owning `name`.
    pub fn mock(&mut self, template: &str, name: &str) {
        self.mock_env(template, name, &[]);
    }

    /// `mock` with extra environment for the service process (a template can read it).
    pub fn mock_env(&mut self, template: &str, name: &str, env: &[(&str, &str)]) {
        let log = std::fs::File::create(self.dir.join(format!("{name}.log"))).unwrap();
        let mut c = self.tool(venv().join("bin/python").to_str().unwrap());
        c.args(["-m", "dbusmock", "--system", "--template", template, "--logfile"]).arg(self.dir.join(format!("{name}.mock.log")));
        c.envs(env.iter().copied());
        c.stdin(Stdio::null()).stdout(Stdio::from(log.try_clone().unwrap())).stderr(Stdio::from(log));
        let child = c.spawn().expect("dbusmock");
        self.children.push(child);
        let t = Instant::now();
        loop {
            let o = self.tool("busctl").args(["--address", &self.address(), "status", name]).output().unwrap();
            if o.status.success() {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "{name} never appeared on the private bus: {}", std::fs::read_to_string(self.dir.join(format!("{name}.log"))).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for MockBus {
    fn drop(&mut self) {
        crate::service_cli::set_test_env(None);
        for c in self.children.iter_mut().rev() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn nanos() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0)
}

fn wait(mut ready: impl FnMut() -> bool, what: &str) {
    let t = Instant::now();
    while !ready() {
        assert!(t.elapsed() < Duration::from_secs(15), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}
