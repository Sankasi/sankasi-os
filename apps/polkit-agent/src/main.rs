//! sankasi-polkit-agent: the session's polkit authentication agent.
//!
//! Started from the session (image/start-session.sh, with an XDG autostart entry as a fallback). It registers
//! with polkitd on the system bus for this logind session and shows a themed password dialog whenever an
//! action needs authentication.

use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use sankasi_polkit_agent::agent::{self, AuthAgent, UiRequest};
use sankasi_polkit_agent::helper::{HelperLauncher, RealHelper};
use sankasi_polkit_agent::{session_end, ui};

fn main() {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }
    log::info!("sankasi-polkit-agent starting");

    // BL9931: end with the compositor this session started with
    let var = |k: &str| std::env::var(k).ok();
    let compositor = match session_end::socket(var("WAYLAND_DISPLAY").as_deref(), var("XDG_RUNTIME_DIR").as_deref()).map(|s| session_end::watch(&s)) {
        Some(Ok(fd)) => Some(fd),
        Some(Err(e)) => {
            // the session script starts another agent while its compositor lives
            log::warn!("the compositor does not answer ({e}): ending");
            return;
        }
        None => None,
    };

    let (wake_rx, wake_tx) = UnixStream::pair().expect("wake socketpair");
    wake_rx.set_nonblocking(true).ok();
    let wake_tx = Arc::new(Mutex::new(wake_tx));
    let (tx, rx) = std::sync::mpsc::channel::<UiRequest>();

    // D-Bus side: serve the agent object and keep it registered with polkitd.
    {
        let wake = wake_tx.clone();
        std::thread::Builder::new()
            .name("polkit-dbus".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).build().expect("tokio runtime");
                rt.block_on(async move {
                    let poke = Arc::new(move || {
                        use std::io::Write;
                        if let Ok(mut w) = wake.lock() {
                            let _ = w.write_all(&[1]);
                        }
                    });
                    let agent = AuthAgent::new(tx, poke);
                    let conn = loop {
                        match zbus::Connection::system().await {
                            Ok(c) => break c,
                            Err(e) => {
                                log::warn!("system bus not available: {e}; retrying");
                                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                            }
                        }
                    };
                    if let Err(e) = agent::serve(&conn, agent).await {
                        log::error!("cannot export the agent object: {e}");
                        return;
                    }
                    let locale = std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());
                    loop {
                        let Some(sid) = agent::current_session_id() else {
                            log::warn!("no logind session id; retrying");
                            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                            continue;
                        };
                        match agent::register(&conn, &sid, &locale, agent::AGENT_PATH).await {
                            Ok(()) => {
                                log::info!("registered with polkitd for session {sid}");
                                break;
                            }
                            Err(e) => {
                                log::warn!("registration failed: {e}; retrying");
                                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                            }
                        }
                    }
                    std::future::pending::<()>().await;
                });
            })
            .expect("spawn dbus thread");
    }

    // UI side: one dialog at a time on the main thread.
    let launcher: Arc<dyn HelperLauncher> = Arc::new(RealHelper::default());
    loop {
        // poll() skips a negative descriptor
        let gone = compositor.as_ref().map_or(-1, |c| c.as_raw_fd());
        let mut pfd = [wake_rx.as_raw_fd(), gone].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
        unsafe { libc::poll(pfd.as_mut_ptr(), 2, -1) };
        if pfd[1].revents != 0 {
            log::info!("the compositor has ended: ending too");
            return;
        }
        let mut sink = [0u8; 64];
        use std::io::Read;
        while (&wake_rx).read(&mut sink).map(|n| n > 0).unwrap_or(false) {}
        while let Ok(req) = rx.try_recv() {
            if req.cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = req.reply.send(sankasi_polkit_agent::dialog::Outcome::Cancelled);
                continue;
            }
            ui::run_dialog(req, launcher.clone());
        }
    }
}
