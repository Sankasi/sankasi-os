//! CG11: which Wayland clients are the desktop's own. Only they get the privileged protocol, zwlr_layer_shell_v1 (a
//! surface above every window, an exclusive zone, the keyboard taken from the focused app): the top bar, the dock,
//! Home, the launcher and the other on-demand surfaces, all started by `compositor-panels`. An app's window, and any
//! other client of `wayland-0`, gets windows (xdg_shell) only. No client can read another's pixels: the compositor
//! offers no screen capture protocol at all, and the composed screen leaves it only to the Mesh service it starts
//! itself (remote.rs, with a session and its bar), and to a screenshot the person at the screen took (capture.rs).
//!
//! A path socket cannot tell the desktop's clients from an app, since both run as this user. So the desktop's clients
//! never connect to it: `compositor-panels` holds a broker connection the compositor handed it (an inherited socket,
//! `SANKASI_SHELL_FD`; sankasi-session makes the pair before it starts the compositor, passing the compositor its end
//! as `SANKASI_SHELL_BROKER_FD`, and the compositor gives each `compositor-panels toggle` it runs an end of its own).
//! For each surface it writes `connect\n` there and gets back `ok\n` with a new connected socket (SCM_RIGHTS), whose
//! other end the compositor has made a trusted client; the surface's `sankasi-ui` gets it as `WAYLAND_SOCKET`.
//!
//! B11: the same broker gives a connection bound to one app, `connect-app <id>\n`, for an app's verified install only
//! (installed_app). `compositor-panels` asks for it when it starts the app (`launch`), and passes it to that app's
//! window as `WAYLAND_SOCKET`. A window on it is that app whatever id it sets, and only such windows can have the
//! app's own title bar and icon. The broker is the desktop's alone, so an app cannot ask for another's connection;
//! anyone may ask `compositor-panels` to launch an app, but what starts is that app's verified install.
//!
//! DG14: in a session (sankasi-session handed the compositor its broker) the filter is on from the start: a shell
//! component is one that holds a broker connection, never a client that asked for a layer-shell role first. Without
//! a session broker (tests, a compositor run by hand) the filter comes on with the first trusted connection, so a
//! desktop whose `compositor-panels` predates the broker keeps its top bar; the log says which.
//!
//! DG12: the desktop plane (the desktop's own surface on the bottom layer, the background layer, and with them the drops,
//! mounted locations and icons drawn there) is one process's. The broker hands it out as a capability of its own:
//! `connect desktop\n` gets a connection that holds the plane, and only while no other connection holds it (`busy`
//! otherwise); the plane is free again when that client goes. Any other client's desktop-plane surface is closed on
//! its first commit (wayland_socket.rs), so neither an app nor another shell component can put one up.
use sankasi_permissions::transfer::Label;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// DG12: whether a live client holds the desktop plane (set when the broker grants it, cleared when that client goes).
pub static DESKTOP_HELD: AtomicBool = AtomicBool::new(false);

/// B11: what a connection from `connect-app` is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// the app its windows are, whatever id they set
    pub app: String,
    /// an app the per-user store installed (`connect-app <id> store <label>`): the desktop vouches for it, as no
    /// platform record is there to check. Its windows keep the compositor's title bar and their monogram, so a store
    /// app gets nothing of a platform app by its id.
    pub store: bool,
    /// the label its manifest gives (store apps); None: the verified install's (installed_app)
    pub label: Option<Label>,
}

/// What a broker connection is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grant {
    /// CG11: one of the desktop's surfaces (layer shell), bound to no app
    Shell,
    /// DG12: a shell surface that also holds the desktop plane
    DesktopPlane,
    /// B11: a window connection bound to this app
    App(Bind),
}

/// B11 + fast launch: window connections the compositor itself made for an app it starts directly
/// (launch_socket.rs), waiting for the main loop. The same `(our end, Grant::App)` the broker's `connect-app` makes.
static DIRECT_APPS: Mutex<Vec<(UnixStream, Grant)>> = Mutex::new(Vec::new());

/// A Wayland connection bound to `app_id`, made here without a round trip through the broker: the fd for the app's
/// window (its `WAYLAND_SOCKET`). The caller has checked that `app_id` is a verified install (installed_app), as the
/// broker's `connect-app` does. The main loop inserts our end at its next turn (`poll`).
pub fn bound_connection(app_id: &str) -> std::io::Result<OwnedFd> {
    let (ours, theirs) = UnixStream::pair()?;
    DIRECT_APPS.lock().unwrap_or_else(|e| e.into_inner()).push((
        ours,
        Grant::App(Bind {
            app: app_id.to_string(),
            store: false,
            label: None,
        }),
    ));
    Ok(OwnedFd::from(theirs))
}

/// Broker ends handed to processes the compositor starts (`compositor-panels toggle`), waiting for the main loop.
static HANDED_OUT: Mutex<Vec<UnixStream>> = Mutex::new(Vec::new());

struct Conn {
    s: UnixStream,
    buf: Vec<u8>,
}

#[derive(Default)]
pub struct ShellBroker {
    conns: Vec<Conn>,
    /// DG14: sankasi-session handed this compositor a broker, so the desktop's surfaces hold a capability (their
    /// broker connection), and layer shell is theirs alone from the start, not from the first trusted connection
    from_session: bool,
}

impl ShellBroker {
    /// The broker connection sankasi-session made for the session's `compositor-panels`, from
    /// `SANKASI_SHELL_BROKER_FD` (taken out of the environment, so nothing the compositor starts sees it).
    pub fn from_env() -> Self {
        let mut b = Self::default();
        if let Some(fd) = sankasi_env::var("SANKASI_SHELL_BROKER_FD")
            .ok()
            .and_then(|v| v.parse::<RawFd>().ok())
            .filter(|fd| *fd > 2)
        {
            std::env::remove_var("SANKASI_SHELL_BROKER_FD");
            // SAFETY: sankasi-session passed this fd for the compositor alone; nothing else in it owns the number
            let s = unsafe { UnixStream::from_raw_fd(fd) };
            set_cloexec(fd);
            tracing::info!(fd, "CG11: shell broker from the session");
            b.add(s);
            b.from_session = true;
        }
        b
    }

    /// DG14: whether sankasi-session handed this compositor its broker (a real session, not a test or a bare run).
    pub fn is_the_sessions(&self) -> bool {
        self.from_session
    }

    pub fn add(&mut self, s: UnixStream) {
        let _ = s.set_nonblocking(true);
        self.conns.push(Conn { s, buf: vec![] });
    }

    /// Answer `connect` and `connect-app <id>` requests: for each, a socket pair whose first end is returned (to
    /// insert as a trusted client, or as a client bound to the app) and whose second goes back to the asker. Called
    /// once per main-loop turn.
    pub fn poll(&mut self) -> Vec<(UnixStream, Grant)> {
        self.poll_with(&|id| match crate::installed_app::known(id) {
            crate::installed_app::Known::App { .. } => Ok(()),
            // SB7/CA6: .desktop discovery has no signing; NotItself is gone.
            _ => Err(format!("{id} is not installed")),
        })
    }

    /// As [`poll`](Self::poll), with `check` saying whether an id is a verified install.
    pub fn poll_with(
        &mut self,
        check: &dyn Fn(&str) -> Result<(), String>,
    ) -> Vec<(UnixStream, Grant)> {
        for s in HANDED_OUT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
        {
            self.add(s);
        }
        let mut out: Vec<(UnixStream, Grant)> = DIRECT_APPS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        self.conns.retain_mut(|c| {
            let mut chunk = [0u8; 256];
            loop {
                match c.s.read(&mut chunk) {
                    Ok(0) => return false,
                    Ok(n) => {
                        c.buf.extend_from_slice(&chunk[..n]);
                        if c.buf.len() > 4096 {
                            return false;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            while let Some(i) = c.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = c.buf.drain(..=i).collect();
                let line = String::from_utf8_lossy(line.trim_ascii()).into_owned();
                let words: Vec<&str> = line.split(' ').collect();
                let grant = match words.as_slice() {
                    ["connect"] => Grant::Shell,
                    ["connect", "desktop"] if DESKTOP_HELD.load(Ordering::SeqCst) => {
                        tracing::warn!(
                            "DG12: a second process asked for the desktop plane; it is held"
                        );
                        let _ = c.s.write_all(b"busy the desktop plane is held\n");
                        continue;
                    }
                    ["connect", "desktop"] => Grant::DesktopPlane,
                    ["connect-app", id] if crate::client_text::is_id(id) => {
                        if let Err(why) = check(id) {
                            tracing::warn!(app_id = id, %why, "B11: no bound connection");
                            let why = why.replace('\n', " ");
                            let _ = c.s.write_all(format!("error {why}\n").as_bytes());
                            continue;
                        }
                        Grant::App(Bind {
                            app: id.to_string(),
                            store: false,
                            label: None,
                        })
                    }
                    ["connect-app", id, "store", label] if crate::client_text::is_id(id) => {
                        // the store's own install: the desktop read its label; any word it does not know hides
                        Grant::App(Bind {
                            app: id.to_string(),
                            store: true,
                            label: Some(Label::from_name(label).unwrap_or(Label::Secret)),
                        })
                    }
                    _ => {
                        let _ = c.s.write_all(b"error unknown request\n");
                        continue;
                    }
                };
                match UnixStream::pair() {
                    Ok((ours, theirs)) => {
                        if send_with_fd(&c.s, b"ok\n", theirs.as_raw_fd()).is_ok() {
                            if grant == Grant::DesktopPlane {
                                DESKTOP_HELD.store(true, Ordering::SeqCst);
                                tracing::info!("DG12: the desktop plane is granted");
                            }
                            out.push((ours, grant));
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "CG11: no socket pair for a shell client"),
                }
            }
            true
        });
        out
    }
}

/// A broker end for a process the compositor starts: returns the fd to put in the child's `SANKASI_SHELL_FD`
/// (close-on-exec cleared in the child only, by `inherit_in_child`); the other end joins the broker.
pub fn hand_out() -> std::io::Result<OwnedFd> {
    let (ours, theirs) = UnixStream::pair()?;
    HANDED_OUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(ours);
    Ok(OwnedFd::from(theirs))
}

/// In a `pre_exec` hook: keep `fd` open across exec in the child.
pub fn inherit_in_child(fd: RawFd) -> std::io::Result<()> {
    // SAFETY: fcntl on an fd the parent owns; async-signal-safe, as pre_exec requires
    if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn set_cloexec(fd: RawFd) {
    // SAFETY: fcntl on an fd we own
    unsafe {
        libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
    }
}

/// Write `bytes` with `fd` attached (SCM_RIGHTS).
pub(crate) fn send_with_fd(s: &UnixStream, bytes: &[u8], fd: RawFd) -> std::io::Result<()> {
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr() as *mut libc::c_void,
        iov_len: bytes.len(),
    };
    // SAFETY: CMSG_SPACE is a pure size computation
    let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) } as usize;
    let mut cbuf = vec![0u8; space];
    // SAFETY: msghdr is plain data; every pointer in it refers to iov or cbuf, which outlive the sendmsg call, and the
    // one control message written fits in cbuf (CMSG_SPACE of one fd)
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = space as _;
        let c = libc::CMSG_FIRSTHDR(&msg);
        (*c).cmsg_level = libc::SOL_SOCKET;
        (*c).cmsg_type = libc::SCM_RIGHTS;
        (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
        std::ptr::write_unaligned(libc::CMSG_DATA(c) as *mut RawFd, fd);
        // the broker socket is non-blocking; a 3-byte reply with one fd fits any socket buffer
        if libc::sendmsg(s.as_raw_fd(), &msg, libc::MSG_NOSIGNAL) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// recvmsg with one fd, as compositor-panels does (socket.recv_fds)
    fn recv_with_fd(s: &UnixStream) -> (Vec<u8>, Option<OwnedFd>) {
        let mut buf = [0u8; 128];
        let mut iov = libc::iovec {
            iov_base: buf.as_mut_ptr() as *mut libc::c_void,
            iov_len: buf.len(),
        };
        let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) } as usize;
        let mut cbuf = vec![0u8; space];
        unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
            msg.msg_controllen = space as _;
            let n = libc::recvmsg(s.as_raw_fd(), &mut msg, 0);
            assert!(n >= 0);
            let c = libc::CMSG_FIRSTHDR(&msg);
            let fd = (!c.is_null() && (*c).cmsg_type == libc::SCM_RIGHTS).then(|| {
                OwnedFd::from_raw_fd(std::ptr::read_unaligned(libc::CMSG_DATA(c) as *const RawFd))
            });
            (buf[..n as usize].to_vec(), fd)
        }
    }

    #[test]
    fn a_connect_request_gets_a_connected_socket_whose_other_end_is_the_compositors() {
        let mut b = ShellBroker::default();
        let (panels, compositor) = UnixStream::pair().unwrap();
        b.add(compositor);
        assert!(b.poll().is_empty(), "nothing asked");
        (&panels).write_all(b"connect\n").unwrap();
        let mut ours = vec![];
        for _ in 0..100 {
            ours = b.poll();
            if !ours.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ours.len(), 1);
        assert_eq!(
            ours[0].1,
            Grant::Shell,
            "a desktop surface, bound to no app"
        );
        let (msg, fd) = recv_with_fd(&panels);
        assert_eq!(msg, b"ok\n");
        let mut theirs = UnixStream::from(fd.expect("a socket comes with the reply"));
        theirs.write_all(b"hello").unwrap();
        let mut got = [0u8; 5];
        ours[0].0.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"hello", "the two ends are one connection");
    }

    #[test]
    fn a_connection_bound_to_an_app_is_given_for_its_verified_install_only() {
        // B11: the check is installed_app's in the compositor; here, one that knows org.sankasi.notes alone
        let check = |id: &str| -> Result<(), String> {
            if id == "org.sankasi.notes" {
                Ok(())
            } else {
                Err(format!("{id} is not installed"))
            }
        };
        let mut b = ShellBroker::default();
        let (panels, compositor) = UnixStream::pair().unwrap();
        b.add(compositor);
        let ask = |b: &mut ShellBroker, line: &[u8]| {
            (&panels).write_all(line).unwrap();
            let mut got = vec![];
            for _ in 0..40 {
                got = b.poll_with(&check);
                if !got.is_empty() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (got, recv_with_fd(&panels))
        };
        let (got, (msg, fd)) = ask(&mut b, b"connect-app org.sankasi.notes\n");
        assert_eq!(msg, b"ok\n");
        assert!(fd.is_some());
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].1,
            Grant::App(Bind {
                app: "org.sankasi.notes".into(),
                store: false,
                label: None
            }),
            "bound to that app"
        );
        let (got, (msg, _)) = ask(&mut b, b"connect-app org.example.todo store classified\n");
        assert_eq!(msg, b"ok\n");
        assert_eq!(
            got[0].1,
            Grant::App(Bind {
                app: "org.example.todo".into(),
                store: true,
                label: Some(Label::Classified)
            }),
            "a store app, with its manifest's label"
        );
        let (got, _) = ask(&mut b, b"connect-app org.example.odd store whatever\n");
        assert!(
            matches!(&got[0].1, Grant::App(b) if b.label == Some(Label::Secret)),
            "a label it does not know hides"
        );
        for (line, says) in [
            (
                &b"connect-app com.example.bank\n"[..],
                &b"error com.example.bank is not installed"[..],
            ),
            (b"connect-app ../../etc\n", b"error unknown request"),
            (b"connect-app\n", b"error unknown request"),
        ] {
            let (got, (msg, fd)) = ask(&mut b, line);
            assert!(got.is_empty(), "{line:?}");
            assert!(fd.is_none());
            assert!(msg.starts_with(says), "{:?}", String::from_utf8_lossy(&msg));
        }
    }

    #[test]
    fn the_desktop_plane_is_granted_to_one_holder_at_a_time() {
        // the first asker holds it, a second is refused while it is held, and once the holder is gone (the
        // compositor clears it when that client disconnects) it can be asked for again
        DESKTOP_HELD.store(false, Ordering::SeqCst);
        let mut b = ShellBroker::default();
        let (one, c1) = UnixStream::pair().unwrap();
        let (two, c2) = UnixStream::pair().unwrap();
        b.add(c1);
        b.add(c2);
        let wait = |b: &mut ShellBroker| {
            let mut got = vec![];
            for _ in 0..100 {
                got = b.poll_with(&|_| Ok(()));
                if !got.is_empty() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            got
        };
        (&one).write_all(b"connect desktop\n").unwrap();
        let got = wait(&mut b);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, Grant::DesktopPlane);
        assert_eq!(recv_with_fd(&one).0, b"ok\n");
        assert!(DESKTOP_HELD.load(Ordering::SeqCst));
        (&two).write_all(b"connect desktop\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(b.poll_with(&|_| Ok(())).is_empty(), "no second holder");
        let (msg, fd) = recv_with_fd(&two);
        assert!(
            msg.starts_with(b"busy"),
            "{}",
            String::from_utf8_lossy(&msg)
        );
        assert!(fd.is_none());
        DESKTOP_HELD.store(false, Ordering::SeqCst);
        (&two).write_all(b"connect desktop\n").unwrap();
        assert_eq!(wait(&mut b).len(), 1, "free again once the holder is gone");
        DESKTOP_HELD.store(false, Ordering::SeqCst);
    }

    #[test]
    fn a_closed_broker_connection_is_dropped_and_others_are_refused_politely() {
        let mut b = ShellBroker::default();
        let (panels, compositor) = UnixStream::pair().unwrap();
        b.add(compositor);
        (&panels).write_all(b"screenshot\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(b.poll().is_empty());
        let (msg, fd) = recv_with_fd(&panels);
        assert!(msg.starts_with(b"error"));
        assert!(fd.is_none());
        drop(panels);
        // the close reaches the other end of the pair a moment later on a loaded machine: poll until it is seen
        let t0 = std::time::Instant::now();
        while !b.conns.is_empty() && t0.elapsed() < std::time::Duration::from_secs(5) {
            b.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(b.conns.is_empty());
    }
}
