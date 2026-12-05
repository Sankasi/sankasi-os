//! Who is on the other end of a local socket, from data the kernel gives any process: peer credentials, a pidfd, and
//! the world-readable /proc/<pid>/uid_map and /proc/<pid>/cgroup. No capability is needed, and none is held: a service
//! that writes consent has no business with CAP_SYS_PTRACE. A peer that cannot be classified is refused.
//!
//! - **uid_map:** the initial user namespace maps the whole range. A process cannot fake that, as an unprivileged
//!   namespace can only map its own uid, so anything else is in a user namespace, which every sandbox makes.
//! - **cgroup:** the sandbox's own scope (`sankasi-sandbox`, platform/sandbox) counts as sandboxed whatever the map says.
//! - **pidfd:** read /proc first, then check that the pidfd's process is still alive. If it has gone, its pid may be
//!   someone else's by now, so what /proc said proves nothing.
use std::os::unix::net::UnixStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// In the initial user namespace and no sandbox scope: inside the person's own boundary.
    Host,
    Sandboxed,
    /// Cannot be told: treat as refused.
    Unknown,
}

/// The name in a cgroup path that marks S8's sandbox.
pub const SANDBOX_CGROUP: &str = "sankasi-sandbox";

/// The classification of what /proc said. Pure, for the tests.
pub fn classify(uid_map: &str, cgroup: &str) -> Class {
    let fields: Vec<&str> = uid_map.split_whitespace().collect();
    if fields.is_empty() || cgroup.trim().is_empty() {
        return Class::Unknown;
    }
    if fields != ["0", "0", "4294967295"] || cgroup.contains(SANDBOX_CGROUP) {
        return Class::Sandboxed;
    }
    Class::Host
}

/// A local peer, from the kernel: S1's CallerIdentity (platform/caller-identity), which has the pidfd and the start
/// time, so what /proc says is about this process and not one that took its pid.
#[derive(Debug)]
pub struct Peer {
    pub uid: u32,
    /// The effective group at connect: a setgid program's group proves which program connected.
    pub gid: u32,
    /// For logs only.
    pub pid: i32,
    caller: sankasi_caller_identity::CallerIdentity,
}

impl Peer {
    pub fn of(s: &UnixStream) -> Option<Peer> {
        let caller = sankasi_caller_identity::CallerIdentity::of(s).ok()?;
        Some(Peer {
            uid: caller.euid,
            gid: caller.egid,
            pid: caller.pid(),
            caller,
        })
    }

    /// The caller itself, for what the service hands this process and expects back from it only (S1's `Handles`).
    pub fn caller(&self) -> &sankasi_caller_identity::CallerIdentity {
        &self.caller
    }

    pub fn class(&self) -> Class {
        let (Ok(map), Ok(cgroup)) = (
            self.caller.read_proc("uid_map"),
            self.caller.read_proc("cgroup"),
        ) else {
            return Class::Unknown;
        };
        classify(&map, &cgroup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = "         0          0 4294967295\n";
    const CG: &str = "0::/user.slice/user-1000.slice/session-2.scope\n";

    #[test]
    fn the_table() {
        assert_eq!(classify(WHOLE, CG), Class::Host);
        assert_eq!(
            classify("         0       1000          1\n", CG),
            Class::Sandboxed
        );
        assert_eq!(
            classify("      1000       1000          1\n", CG),
            Class::Sandboxed
        );
        assert_eq!(
            classify(
                WHOLE,
                "0::/user.slice/app.slice/sankasi-sandbox-com.acme.app-12.scope\n"
            ),
            Class::Sandboxed
        );
        assert_eq!(classify(&format!("{WHOLE}{WHOLE}"), CG), Class::Sandboxed);
        assert_eq!(classify("", CG), Class::Unknown);
        assert_eq!(classify(WHOLE, ""), Class::Unknown);
    }

    #[test]
    fn this_process_is_what_proc_says_and_a_gone_one_is_unknown() {
        let (a, _b) = UnixStream::pair().unwrap();
        let me = Peer::of(&a).unwrap();
        assert_eq!(me.pid as u32, std::process::id());
        let expect = classify(
            &std::fs::read_to_string("/proc/self/uid_map").unwrap(),
            &std::fs::read_to_string("/proc/self/cgroup").unwrap(),
        );
        assert_eq!(me.class(), expect);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s");
        let l = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let mut child = std::process::Command::new("python3")
            .args(["-I", "-c", "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nsys.stdin.read()"])
            .arg(&path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (s, _) = l.accept().unwrap();
        let p = Peer::of(&s).unwrap();
        assert_eq!(p.class(), expect);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(
            p.class(),
            Class::Unknown,
            "it has gone, and its pid proves nothing"
        );
    }

    // -- Edge and error path tests --

    #[test]
    fn sandbox_cgroup_constant_value() {
        assert_eq!(SANDBOX_CGROUP, "sankasi-sandbox");
    }

    #[test]
    fn class_variants_distinct() {
        assert_ne!(Class::Host, Class::Sandboxed);
        assert_ne!(Class::Host, Class::Unknown);
        assert_ne!(Class::Sandboxed, Class::Unknown);
    }

    #[test]
    fn class_copy_clone_eq() {
        let c = Class::Host;
        let copied = c;
        assert_eq!(c, copied);
        let cloned = c.clone();
        assert_eq!(c, cloned);
    }

    #[test]
    fn classify_whitespace_only_cgroup_is_unknown() {
        assert_eq!(classify(WHOLE, "   "), Class::Unknown);
        assert_eq!(classify(WHOLE, "\t\n"), Class::Unknown);
    }

    #[test]
    fn classify_whitespace_only_uid_map_is_unknown() {
        assert_eq!(classify("   ", CG), Class::Unknown);
        assert_eq!(classify("\t\n", CG), Class::Unknown);
    }

    #[test]
    fn classify_multiple_uid_map_lines_is_sandboxed() {
        // Two lines means a user namespace mapping, which is sandboxed
        assert_eq!(classify(&format!("{WHOLE}{WHOLE}"), CG), Class::Sandboxed);
    }

    #[test]
    fn classify_partial_initial_map_is_sandboxed() {
        // Not the full range: 0->1000 with length 1
        assert_eq!(
            classify("         0       1000          1\n", CG),
            Class::Sandboxed
        );
    }

    #[test]
    fn classify_sandbox_cgroup_in_nested_path() {
        assert_eq!(
            classify(WHOLE, "0::/system.slice/sankasi-sandbox-app.scope"),
            Class::Sandboxed
        );
    }

    #[test]
    fn classify_debug_format() {
        let debug = format!("{:?}", Class::Host);
        assert!(debug.contains("Host"));
        let debug = format!("{:?}", Class::Sandboxed);
        assert!(debug.contains("Sandboxed"));
        let debug = format!("{:?}", Class::Unknown);
        assert!(debug.contains("Unknown"));
    }
}
