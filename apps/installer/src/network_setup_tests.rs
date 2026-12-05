use super::*;
use std::os::unix::fs::PermissionsExt;

#[derive(Default)]
struct FakeNm {
    calls: Vec<Vec<String>>,
    uuid: String,
    secret_path: Option<std::path::PathBuf>,
    connected: bool,
    fail_activation: bool,
    wrong_uuid: bool,
    scan_failed: bool,
    radio_failed: bool,
}
impl Commands for FakeNm {
    fn run(&mut self, args: &[String]) -> Result<String, String> {
        self.calls.push(args.to_vec());
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        if a.starts_with(&["connection", "add"]) {
            self.uuid = args[a.iter().position(|v| *v == "connection.uuid").unwrap() + 1].clone();
        } else if a.starts_with(&["connection", "up"]) {
            if let Some(index) = a.iter().position(|v| *v == "passwd-file") {
                let path = std::path::PathBuf::from(&a[index + 1]);
                assert_eq!(
                    std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                    0o600
                );
                assert_eq!(
                    std::fs::read_to_string(&path).unwrap(),
                    "802-11-wireless-security.psk:private:雪 password\\value\n"
                );
                self.secret_path = Some(path);
            }
            if self.fail_activation {
                return Err("Activation failed".into());
            }
            self.connected = true;
        } else if a.contains(&"DEVICE,TYPE,STATE") {
            let status = if self.connected {
                "connected"
            } else {
                "disconnected"
            };
            return Ok(format!(
                "enp1s0:ethernet:{status}\nwlan0:wifi:{status}\nlo:loopback:connected\n"
            ));
        } else if a == ["radio", "wifi"] {
            return if self.radio_failed {
                Err("radio failed".into())
            } else {
                Ok("enabled\n".into())
            };
        } else if a.contains(&"IN-USE,SSID,SIGNAL,SECURITY") {
            if self.scan_failed {
                return Err("Scan failed".into());
            }
            return Ok(":Cafe\\:雪\\\\room:48:WPA2\n*:Cafe\\:雪\\\\room:88:WPA2\n:Guest:64:--\n:Legacy:32:WEP\n::90:WPA2\ninvalid\\\n".into());
        } else if a.contains(&"GENERAL.CON-UUID") {
            return Ok(if self.wrong_uuid {
                "another-profile".into()
            } else {
                self.uuid.clone()
            });
        }
        Ok(String::new())
    }
}
fn wifi(security: Security) -> Target {
    Target::Wifi {
        interface: "wlan0".into(),
        ssid: "Cafe:雪\\room".into(),
        security,
    }
}
const PASSWORD: &str = "private:雪 password\\value";

#[test]
fn scan_decodes_escaped_ssids_and_keeps_active_strongest_duplicate() {
    let mut backend = Backend {
        commands: FakeNm::default(),
    };
    let snapshot = backend.snapshot().unwrap();
    assert_eq!(snapshot.devices.len(), 2);
    assert_eq!(snapshot.access_points.len(), 3);
    let ap = &snapshot.access_points[0];
    assert_eq!(ap.ssid, "Cafe:雪\\room");
    assert_eq!((ap.signal, ap.active), (88, true));
    assert_eq!(snapshot.access_points[1].security, Security::Open);
    assert_eq!(snapshot.access_points[2].security, Security::Enterprise);
    assert_eq!(fields("x\\"), Vec::<String>::new());
}

#[test]
fn confirmed_wifi_uses_private_ephemeral_secret_and_installed_profile_retains_it() {
    for security in [Security::Personal, Security::Sae] {
        let mut backend = Backend {
            commands: FakeNm::default(),
        };
        let update = backend
            .execute(Request::Connect(wifi(security.clone()), PASSWORD.into()))
            .unwrap();
        assert!(update.snapshot.connected());
        let profile = update.profile.unwrap();
        assert_eq!(profile.uuid(), backend.commands.uuid);
        assert!(profile.keyfile().contains("method=auto"));
        assert!(profile
            .keyfile()
            .contains("security=802-11-wireless-security"));
        assert!(profile.keyfile().contains(&format!(
            "ssid={}\n",
            "Cafe:雪\\room"
                .as_bytes()
                .iter()
                .map(|b| format!("{b};"))
                .collect::<String>()
        )));
        assert!(profile
            .keyfile()
            .contains("psk=private:雪\\spassword\\\\value\n"));
        assert!(profile.keyfile().contains(if security == Security::Sae {
            "key-mgmt=sae"
        } else {
            "key-mgmt=wpa-psk"
        }));
        assert!(!backend.commands.secret_path.unwrap().exists());
        assert!(backend
            .commands
            .calls
            .iter()
            .flatten()
            .all(|a| !a.contains(PASSWORD)));
        assert!(!backend
            .commands
            .calls
            .iter()
            .any(|a| a.starts_with(&words(&["connection", "delete"]))));
    }
}

#[test]
fn failed_or_unconfirmed_activation_deletes_only_its_own_profile_and_secret() {
    for wrong_uuid in [false, true] {
        let mut backend = Backend {
            commands: FakeNm {
                fail_activation: !wrong_uuid,
                wrong_uuid,
                ..Default::default()
            },
        };
        assert!(backend
            .execute(Request::Connect(wifi(Security::Personal), PASSWORD.into()))
            .is_err());
        assert!(!backend.commands.secret_path.unwrap().exists());
        let delete = backend.commands.calls.last().unwrap();
        assert_eq!(
            delete,
            &words(&["connection", "delete", "uuid", &backend.commands.uuid])
        );
    }
}

#[test]
fn ethernet_works_when_wifi_scan_or_radio_fails_without_a_secret_file() {
    for radio_failed in [false, true] {
        let mut backend = Backend {
            commands: FakeNm {
                scan_failed: true,
                radio_failed,
                ..Default::default()
            },
        };
        let update = backend
            .execute(Request::Connect(
                Target::Wired("enp1s0".into()),
                String::new(),
            ))
            .unwrap();
        assert!(update.snapshot.connected());
        assert!(update.snapshot.notice.is_some());
        assert!(update.profile.unwrap().keyfile().contains("type=ethernet"));
        assert!(backend.commands.secret_path.is_none());
    }
}

#[test]
fn invalid_credentials_never_reach_network_manager() {
    let mut backend = Backend {
        commands: FakeNm::default(),
    };
    for (target, password) in [
        (wifi(Security::Personal), "bad\nsecret"),
        (wifi(Security::Enterprise), "password"),
        (Target::Wired("-bad".into()), ""),
    ] {
        assert!(backend
            .execute(Request::Connect(target, password.into()))
            .is_err());
    }
    assert!(backend.commands.calls.is_empty());
}

#[test]
fn dry_run_cannot_execute_network_commands() {
    struct NoCommands;
    impl Commands for NoCommands {
        fn run(&mut self, _: &[String]) -> Result<String, String> {
            panic!("dry run invoked nmcli")
        }
    }
    let update = run_with(
        Request::Connect(Target::Wired("enp1s0".into()), String::new()),
        true,
        NoCommands,
    )
    .unwrap();
    assert!(update.snapshot.connected());
    assert!(update.profile.is_some());
}
