//! BL2558, BL2569: what the image installs says what the code says: NetworkManager's connectivity check is the daemon's address and
//! interval, and the offline route unit installs the route the crate's tests prove gives EHOSTUNREACH.
use sankasi_network::{connectivity, route};
use std::path::Path;

fn image(file: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn bl2558_the_networkmanager_drop_in_is_the_probe_url_and_interval_of_the_code() {
    assert_eq!(image("NetworkManager/20-sankasi-connectivity.conf"), connectivity::networkmanager_dropin());
}

#[test]
fn bl2569_the_offline_route_unit_installs_the_route_of_the_code_before_the_network_comes_up() {
    let unit = image("systemd/system/sankasi-offline-route.service");
    let lines: Vec<&str> = unit.lines().filter(|l| l.starts_with("ExecStart=")).collect();
    let want: Vec<String> = route::ip_arguments().iter().map(|a| a.join(" ")).collect();
    assert_eq!(lines.len(), 2, "{unit}");
    for (line, want) in lines.iter().zip(&want) {
        assert!(line.ends_with(&format!("/usr/sbin/ip {want}")), "{line} vs {want}");
    }
    assert!(lines[1].starts_with("ExecStart=-"), "IPv6 may be disabled: its failure must not fail the unit");
    assert!(unit.contains("Before=network.target") && unit.contains("Type=oneshot"));
}

#[test]
fn bl2558_the_session_unit_runs_the_daemon_and_is_enabled_by_the_package_scripts() {
    assert!(image("systemd/user/sankasi-connectivityd.service").contains("ExecStart=/usr/bin/sankasi-connectivityd"));
    for script in ["build-deb.sh", "build-unified-deb.sh"] {
        let s = image(script);
        for needle in ["sankasi-connectivityd", "sankasi-offline-route.service", "20-sankasi-connectivity.conf", "default.target.wants"] {
            assert!(s.contains(needle), "{script} must install {needle}");
        }
    }
}

/// BL9867: the postinst of both packages restarts the running daemon of every logged-in user. The function is run as it is in the script,
/// with stand-ins for `systemctl`, `runuser` and `getent` that write down what they are asked.
#[test]
fn bl9867_an_upgrade_restarts_the_daemon_of_every_logged_in_user() {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    for script in ["build-deb.sh", "build-unified-deb.sh"] {
        let s = image(script);
        let from = s.find("restart_user_daemons() {").unwrap_or_else(|| panic!("{script} has no restart_user_daemons"));
        let function = &s[from..from + s[from..].find("\n}\n").unwrap() + 3];
        let rest = &s[from + function.len()..];
        let (dry, call, session) = (rest.find("nothing else was touched").unwrap(), rest.find("        restart_user_daemons\n").unwrap(), rest.find("if has_active_user_session").unwrap());
        assert!(dry < call && call < session, "{script}: called on configure, whether someone is logged in or not, but not in a dry run");

        let t = tempfile::tempdir().unwrap();
        let (bin, run, log) = (t.path().join("bin"), t.path().join("user"), t.path().join("log"));
        std::fs::create_dir_all(&bin).unwrap();
        let put = |name: &str, body: &str| {
            std::fs::write(bin.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        put("systemctl", r#"echo "${XDG_RUNTIME_DIR##*/} $*" >> "$LOG"; exit 1"#);
        put("runuser", r#"echo "as $2" >> "$LOG"; shift 3; exec "$@""#);
        put("getent", r#"[ "$2" = 1000 ] && echo "ann:x:1000:" || { [ "$2" = 1001 ] && echo "bob:x:1001:"; }"#);
        let sockets: Vec<_> = ["1000", "1001"].iter().map(|u| {
            std::fs::create_dir_all(run.join(u).join("systemd")).unwrap();
            UnixListener::bind(run.join(u).join("systemd/private")).unwrap()
        }).collect();
        std::fs::create_dir_all(run.join("1002")).unwrap(); // no manager there
        let out = std::process::Command::new("sh")
            .args(["-ec", &format!("{function}\nrestart_user_daemons\necho went on")])
            .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))
            .env("SANKASI_RUN_USER_DIR", &run)
            .env("LOG", &log)
            .output()
            .unwrap();
        drop(sockets);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "went on\n", "{script}: a failing systemctl must not fail the upgrade");
        let want = [("1000", "ann"), ("1001", "bob")].map(|(uid, user)| format!("as {user}\n{uid} --user daemon-reload\nas {user}\n{uid} --user try-restart sankasi-connectivityd.service\n")).concat();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), want, "{script}");
    }
}
