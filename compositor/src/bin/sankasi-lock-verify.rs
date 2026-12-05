//! BL4374: checks a person's password for the lock screen, outside the compositor's confinement.
//!
//! The compositor runs with PR_SET_NO_NEW_PRIVS, under which the setgid `unix_chkpwd` of pam_unix cannot read /etc/shadow. The compositor therefore
//! starts this program as a transient service of the person's own systemd user manager (`systemd-run --user --pipe`), which has no such confinement,
//! and writes the password to its standard input (never on a command line). Exit status 0: the password is right; 10: it is refused; any other: the
//! program could not do the check.
use std::io::BufRead;

fn main() {
    let user = match std::env::args().nth(1) {
        Some(u) if !u.is_empty() => u,
        _ => std::process::exit(2),
    };
    let mut password = String::new();
    if std::io::stdin().lock().read_line(&mut password).is_err() {
        std::process::exit(3);
    }
    let password = password.trim_end_matches(['\n', '\r']);
    match sankasi_compositor::session::pam_auth::authenticate_service(sankasi_compositor::session::pam_auth::PRODUCTION_SERVICE, &user, password) {
        Ok(()) => std::process::exit(0),
        Err(_) => std::process::exit(sankasi_compositor::session::pam_auth::LOCK_VERIFY_REFUSED),
    }
}
