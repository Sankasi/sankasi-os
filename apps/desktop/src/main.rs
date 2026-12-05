//! sankasi-desktop: the desktop icon layer. Started by the session after the compositor, like the top bar.

fn main() {
    if std::env::var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "info");
    }
    env_logger::init();
    // a closed pipe must not kill the desktop (same as the other apps)
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    // the compositor may still be starting: retry the connection for a while
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match sankasi_desktop::wl::run() {
            Ok(()) => break,
            Err(e) if std::time::Instant::now() < deadline && format!("{e:#}").contains("connect") => {
                log::warn!("sankasi-desktop: Wayland not ready ({e:#}), retrying");
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            Err(e) => {
                eprintln!("sankasi-desktop: {e:#}");
                std::process::exit(1);
            }
        }
    }
}
