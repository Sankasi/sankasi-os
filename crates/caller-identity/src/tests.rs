use super::*;
use std::os::unix::net::UnixListener;
use std::process::{Child, Command, Stdio};

/// A child process that connects to `path` and waits until its stdin closes.
fn connect_child(path: &std::path::Path) -> Child {
    Command::new("python3")
        .args([
            "-I",
            "-c",
            "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nsys.stdin.read()",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

fn listener() -> (tempfile::TempDir, std::path::PathBuf, UnixListener) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("s");
    let l = UnixListener::bind(&p).unwrap();
    (d, p, l)
}

#[test]
fn the_kernel_names_this_process() {
    let (a, _b) = UnixStream::pair().unwrap();
    let me = CallerIdentity::of(&a).unwrap();
    assert_eq!(me.pid() as u32, std::process::id());
    // SAFETY: no preconditions
    assert_eq!(me.euid, unsafe { libc::geteuid() });
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    assert_eq!(me.key().start_time, start_time_of(&stat).unwrap());
    assert!(me.same_process());
    assert!(me.read_proc("status").unwrap().contains("Name:"));
    assert_eq!(me.exe().unwrap(), std::env::current_exe().unwrap());
}

#[test]
fn a_caller_that_has_gone_proves_nothing() {
    let (_d, path, l) = listener();
    let mut child = connect_child(&path);
    let (s, _) = l.accept().unwrap();
    let c = CallerIdentity::of(&s).unwrap();
    assert_eq!(c.pid() as u32, child.id());
    assert!(c.same_process());
    assert!(c.read_proc("cmdline").unwrap().contains("python3"));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!c.same_process());
    assert_eq!(
        c.read_proc("cmdline"),
        Err(Gone),
        "its pid may be another process's by now"
    );
    assert_eq!(c.exe(), Err(Gone));
}

#[test]
fn a_reused_pid_is_not_the_caller() {
    // the kernel gives a new process the pid of one that exited; what tells them apart is the start time. Here the
    // pid is this process's and the start time another's, as for an identity kept from a process that has gone
    let (a, _b) = UnixStream::pair().unwrap();
    let mut old = CallerIdentity::of(&a).unwrap();
    old.start_time += 1;
    assert!(!old.same_process(), "the same pid, another process");
    assert_eq!(old.read_proc("status"), Err(Gone));
    assert_eq!(old.exe(), Err(Gone));
}

#[test]
fn a_handle_is_good_only_for_its_process_while_it_lives() {
    let (_d, path, l) = listener();
    let mut first = connect_child(&path);
    let (s1, _) = l.accept().unwrap();
    let a = CallerIdentity::of(&s1).unwrap();
    let mut second = connect_child(&path);
    let (s2, _) = l.accept().unwrap();
    let b = CallerIdentity::of(&s2).unwrap();
    assert_eq!(a.euid, b.euid, "the same user");

    let mut h: Handles<&str> = Handles::new();
    let id = h.issue(&a, "grant: ~/Documents");
    assert_eq!(h.get(&a, id).map(|v| *v), Ok("grant: ~/Documents"));
    assert_eq!(
        h.get(&b, id).err(),
        Some(HandleError::NotYours),
        "another process of the same user"
    );
    assert_eq!(h.get(&a, id ^ 1).err(), Some(HandleError::Unknown));

    // a's process exits: its handle is revoked, whoever shows it
    first.kill().unwrap();
    first.wait().unwrap();
    assert_eq!(h.get(&b, id).err(), Some(HandleError::Stale));
    assert_eq!(
        h.get(&a, id).err(),
        Some(HandleError::Unknown),
        "revoked, not merely refused"
    );

    let id2 = h.issue(&b, "grant: ~/Pictures");
    let gone = {
        let mut third = connect_child(&path);
        let (s3, _) = l.accept().unwrap();
        let c = CallerIdentity::of(&s3).unwrap();
        let idc = h.issue(&c, "grant: ~/Music");
        third.kill().unwrap();
        third.wait().unwrap();
        idc
    };
    assert_eq!(h.sweep(), 1, "the handle of the process that went");
    assert_eq!(h.revoke(gone), None);
    assert_eq!(h.get(&b, id2).map(|v| *v), Ok("grant: ~/Pictures"));
    second.kill().unwrap();
    second.wait().unwrap();
}

fn vouch(pid: u32) -> Holder {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    Holder::vouched(pid as i32, start_time_of(&stat).unwrap()).unwrap()
}

/// A handle a host issues for an app's own process is that process's from the moment it exists: a process that
/// reaches the socket first and knows the number is refused, and there is no first-use claim to win.
#[test]
fn a_handle_issued_to_a_named_process_cannot_be_claimed_by_another_that_comes_first() {
    let (_d, path, l) = listener();
    let mut app = connect_child(&path);
    let mut thief = connect_child(&path);
    let (s_app, _) = l.accept().unwrap();
    let (s_thief, _) = l.accept().unwrap();
    // the accept order is the connect order; sort out who is who by pid
    let (a, b) = (
        CallerIdentity::of(&s_app).unwrap(),
        CallerIdentity::of(&s_thief).unwrap(),
    );
    let (app_id, thief_id) = (app.id(), thief.id());
    let (a, b) = if a.pid() as u32 == app_id {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(b.pid() as u32, thief_id);

    let mut h: Handles<&str> = Handles::new();
    let id = h.issue_to(vouch(app_id), "grant: ~/Documents");
    assert!(h.visible_to(&a, id) && !h.visible_to(&b, id));
    // the thief is first to use it, and gets nothing; it does not take the handle from the app either
    assert_eq!(h.get(&b, id).err(), Some(HandleError::NotYours));
    assert_eq!(h.get(&a, id).map(|v| *v), Ok("grant: ~/Documents"));
    // the holder exits: the handle is revoked, not handed to whoever asks next
    app.kill().unwrap();
    app.wait().unwrap();
    assert_eq!(h.get(&b, id).err(), Some(HandleError::Stale));
    assert_eq!(h.get(&b, id).err(), Some(HandleError::Unknown));
    thief.kill().unwrap();
    thief.wait().unwrap();
}

#[test]
fn a_named_process_must_be_the_one_with_that_start_time() {
    let (_d, path, _l) = listener();
    let mut c = connect_child(&path);
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", c.id())).unwrap();
    let start = start_time_of(&stat).unwrap();
    assert!(Holder::vouched(c.id() as i32, start).is_ok());
    // the same pid with another start time is another process
    assert!(Holder::vouched(c.id() as i32, start + 1).is_err());
    c.kill().unwrap();
    c.wait().unwrap();
    assert!(Holder::vouched(c.id() as i32, start).is_err(), "gone");
}

#[test]
fn releasing_a_caller_revokes_only_its_handles() {
    let (_d, path, l) = listener();
    let mut c1 = connect_child(&path);
    let (s1, _) = l.accept().unwrap();
    let a = CallerIdentity::of(&s1).unwrap();
    let mut c2 = connect_child(&path);
    let (s2, _) = l.accept().unwrap();
    let b = CallerIdentity::of(&s2).unwrap();
    let mut h: Handles<u8> = Handles::new();
    let (x, y) = (h.issue(&a, 1), h.issue(&b, 2));
    assert_eq!(h.release(&a), 1);
    assert!(!h.contains(x) && h.contains(y));
    c1.kill().unwrap();
    c2.kill().unwrap();
    c1.wait().unwrap();
    c2.wait().unwrap();
}

#[test]
fn the_start_time_is_read_past_a_command_with_spaces_and_parentheses() {
    let stat =
        "4242 (my (odd) prog) S 1 4242 4242 0 -1 4194560 100 0 0 0 1 2 0 0 20 0 1 0 987654 1000 10";
    assert_eq!(start_time_of(stat), Some(987654));
    assert_eq!(start_time_of("garbage"), None);
}

#[test]
fn a_socket_without_a_peer_has_no_identity() {
    let (_d, path, _l) = listener();
    // a listening socket's own fd is not a connected peer: no credentials
    let unconnected = std::os::unix::net::UnixDatagram::unbound().unwrap();
    // SAFETY: a valid fd, borrowed for the call only; the stream wrapper is forgotten so it does not close it
    let s = unsafe { UnixStream::from_raw_fd(unconnected.as_raw_fd()) };
    let r = CallerIdentity::of(&s);
    std::mem::forget(s);
    assert!(r.is_err(), "{r:?}");
    let _ = path;
}

// ------------------------------------------------------------ loopback TCP

use std::net::{TcpListener, TcpStream};

/// A child that connects to `addr` over TCP and waits until its stdin closes.
fn tcp_child(addr: std::net::SocketAddr) -> Child {
    Command::new("python3")
        .args([
            "-I",
            "-c",
            "import socket,sys\ns=socket.create_connection((sys.argv[1],int(sys.argv[2])))\nsys.stdin.read()",
        ])
        .arg(addr.ip().to_string())
        .arg(addr.port().to_string())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn a_loopback_tcp_caller_is_named_by_the_process_holding_its_end() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut child = tcp_child(l.local_addr().unwrap());
    let (s, _) = l.accept().unwrap();
    let c = CallerIdentity::of_tcp(&s).unwrap();
    assert_eq!(c.pid() as u32, child.id(), "the child, not this process");
    assert!(c.same_process());
    assert!(c.read_proc("cmdline").unwrap().contains("python3"));
    // SAFETY: no preconditions
    assert_eq!(c.euid, unsafe { libc::geteuid() });
    // T03 on TCP: the caller goes, and what its pid says is no longer about it
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!c.same_process());
    assert_eq!(c.read_proc("cmdline"), Err(Gone));
    assert_eq!(c.exe(), Err(Gone));
}

#[test]
fn a_loopback_tcp_handle_is_bound_to_its_process() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut first = tcp_child(l.local_addr().unwrap());
    let (s1, _) = l.accept().unwrap();
    let a = CallerIdentity::of_tcp(&s1).unwrap();
    let mut second = tcp_child(l.local_addr().unwrap());
    let (s2, _) = l.accept().unwrap();
    let b = CallerIdentity::of_tcp(&s2).unwrap();
    let mut h: Handles<&str> = Handles::new();
    let id = h.issue(&a, "grant");
    assert_eq!(h.get(&b, id).err(), Some(HandleError::NotYours));
    assert_eq!(h.get(&a, id).map(|v| *v), Ok("grant"));
    first.kill().unwrap();
    first.wait().unwrap();
    assert_eq!(h.get(&b, id).err(), Some(HandleError::Stale));
    second.kill().unwrap();
    second.wait().unwrap();
}

#[test]
fn two_processes_holding_the_connection_are_no_one_caller() {
    // the child opens the connection and forks, so both hold it: neither is "the" caller
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let a = l.local_addr().unwrap();
    let code = "import socket,sys,os\ns=socket.create_connection((sys.argv[1],int(sys.argv[2])))\nos.fork()\nsys.stdin.read()";
    let mut child = Command::new("python3")
        .args(["-I", "-c", code])
        .arg(a.ip().to_string())
        .arg(a.port().to_string())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let (s, _) = l.accept().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        CallerIdentity::of_tcp(&s).err(),
        Some(IdentityError::Ambiguous)
    );
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn a_stream_that_is_not_loopback_tcp_has_no_identity() {
    // a connection to ourselves is a loopback one held by this very process: named, as this process
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let _c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let me = CallerIdentity::of_tcp(&l.accept().unwrap().0).unwrap();
    assert_eq!(me.pid() as u32, std::process::id());
    // a socket that is not a connected TCP one at all
    let (a, _b) = UnixStream::pair().unwrap();
    // SAFETY: a valid fd borrowed for the call; the wrapper is forgotten so it does not close it
    let t = unsafe { TcpStream::from_raw_fd(a.as_raw_fd()) };
    let r = CallerIdentity::of_tcp(&t);
    std::mem::forget(t);
    assert_eq!(r.err(), Some(IdentityError::NotLocal));
}

#[test]
fn admit_tcp_names_the_connection_not_the_request() {
    // a loopback caller of this user is admitted, as the process holding its end (the child), whatever it then sends
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut child = tcp_child(l.local_addr().unwrap());
    let (s, _) = l.accept().unwrap();
    let c = CallerIdentity::admit_tcp(s.local_addr(), s.peer_addr())
        .unwrap()
        .expect("loopback is checked");
    assert_eq!(c.pid() as u32, child.id());
    // a connection whose addresses cannot be read is refused
    let bad = || Err(std::io::Error::from(std::io::ErrorKind::NotConnected));
    assert!(CallerIdentity::admit_tcp(bad(), s.peer_addr()).is_err());
    assert!(CallerIdentity::admit_tcp(s.local_addr(), bad()).is_err());
    // a loopback peer no process holds (an address nobody connected from) is refused, not admitted by its address
    let nobody: SocketAddr = "127.0.0.1:1".parse().unwrap();
    assert_eq!(
        CallerIdentity::admit_tcp(s.local_addr(), Ok(nobody)).err(),
        Some(IdentityError::NotLocal)
    );
    // a listener that is not on loopback is a networked service: not this gate's to judge
    let net: SocketAddr = "10.1.2.3:8080".parse().unwrap();
    assert!(matches!(
        CallerIdentity::admit_tcp(Ok(net), Ok(nobody)),
        Ok(None)
    ));
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn the_pidfd_not_the_proc_entry_says_a_caller_has_exited() {
    // a process that has exited but not been reaped is a zombie: /proc/<pid>/stat is still there with the same start time, so only the
    // pidfd can say it is gone
    let (_d, path, l) = listener();
    let mut child = connect_child(&path);
    let (s, _) = l.accept().unwrap();
    let c = CallerIdentity::of(&s).unwrap();
    assert!(c.same_process());
    child.kill().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while c.same_process() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", c.pid)).unwrap();
    assert_eq!(
        start_time_of(&stat),
        Some(c.start_time),
        "the zombie's /proc entry still names it"
    );
    assert!(!c.same_process(), "but its pidfd says it has exited");
    assert_eq!(c.exe(), Err(Gone));
    child.wait().unwrap();
}

#[test]
fn a_pid_now_held_by_another_live_process_is_not_the_caller() {
    // the pid of a caller that exited, now another live process's: what is left to tell them apart is the pidfd and the start time, and
    // each refuses it alone
    let (_d, path, l) = listener();
    let mut child = connect_child(&path);
    let (s, _) = l.accept().unwrap();
    let mut gone = CallerIdentity::of(&s).unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    let (me_a, _me_b) = UnixStream::pair().unwrap();
    let live = CallerIdentity::of(&me_a).unwrap();
    assert!(live.same_process());

    // the dead caller's pidfd with a live process's pid and start time
    gone.pid = live.pid;
    gone.start_time = live.start_time;
    assert!(
        !gone.same_process(),
        "its pidfd is for the process that exited"
    );
    assert_eq!(gone.exe(), Err(Gone));

    // a live caller's pidfd with another live process's pid: the start time of that pid is not its own
    let mut other = connect_child(&path);
    let (s2, _) = l.accept().unwrap();
    let mut wrong_pid = CallerIdentity::of(&s2).unwrap();
    assert!(wrong_pid.same_process());
    wrong_pid.pid = live.pid;
    assert!(!wrong_pid.same_process(), "a pid of another process");
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_handle_of_an_exited_process_is_stale_even_when_its_pid_and_start_time_are_shown_by_another() {
    // a caller that took the dead owner's pid and start time (as after a reuse) holds nothing: the handle is tied to the owner's pidfd
    let (_d, path, l) = listener();
    let mut first = connect_child(&path);
    let (s1, _) = l.accept().unwrap();
    let owner = CallerIdentity::of(&s1).unwrap();
    let mut second = connect_child(&path);
    let (s2, _) = l.accept().unwrap();
    let mut impostor = CallerIdentity::of(&s2).unwrap();

    let mut h: Handles<&str> = Handles::new();
    let id = h.issue(&owner, "grant: ~/Documents");
    assert_eq!(h.get(&owner, id).map(|v| *v), Ok("grant: ~/Documents"));
    assert_eq!(h.get(&impostor, id).err(), Some(HandleError::NotYours));

    first.kill().unwrap();
    first.wait().unwrap();
    impostor.pid = owner.pid;
    impostor.start_time = owner.start_time;
    assert_eq!(impostor.key(), owner.key(), "the same pid and start time");
    assert_eq!(
        h.get(&impostor, id).err(),
        Some(HandleError::Stale),
        "the owner's pidfd shows it has exited"
    );
    assert_eq!(
        h.get(&impostor, id).err(),
        Some(HandleError::Unknown),
        "and the handle is revoked"
    );
    assert!(!h.visible_to(&impostor, id));
    second.kill().unwrap();
    second.wait().unwrap();
}
