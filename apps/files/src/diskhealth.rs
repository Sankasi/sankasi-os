//! BL1672: read-only disk health (files-browser-ux.txt p.19, Disk health: smartctl / nvme-cli, only if supported and
//! authorized). The Advanced tab of Properties, for a mount point backed by a drive, shows a SMART summary: overall
//! health, temperature, power-on hours and wear. The data comes from a privileged broker call gated by polkit
//! (`pkexec smartctl -j -H -A`, read only: no self-tests, no settings). "Not supported" and "authorization needed" are
//! shown explicitly, a denial is remembered (no prompt loop) until the person asks again, and nothing here offers a
//! mutating action. Queries run on a worker thread so the window stays responsive.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub struct Smart {
    pub passed: bool,
    pub temperature_c: Option<i32>,
    pub power_on_hours: Option<u64>,
    /// Percent of rated endurance used (NVMe) or remaining life derived from SSD wear attributes.
    pub wear_used_percent: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Health(Smart),
    /// The drive (or this kind of device) has no SMART data.
    Unsupported,
    /// polkit refused or the person dismissed the prompt.
    Denied,
    Failed(String),
}

/// Whatever answers a health query for a device node such as `/dev/nvme0n1p2`.
pub trait Broker: Send + Sync {
    fn query(&self, device: &str) -> Reply;
}

/// The arguments handed to smartctl: read only, JSON out. Nothing here can change the drive.
pub fn readonly_args(device: &str) -> Vec<String> {
    ["-j", "-H", "-A", device].iter().map(|s| s.to_string()).collect()
}

/// The disk a partition node belongs to: `/dev/nvme0n1p2` -> `/dev/nvme0n1`, `/dev/sdb1` -> `/dev/sdb`.
pub fn whole_disk(device: &str) -> String {
    let name = device.trim_start_matches("/dev/");
    let base = if name.starts_with("nvme") || name.starts_with("mmcblk") {
        match name.rfind('p') {
            Some(i) if name[i + 1..].chars().all(|c| c.is_ascii_digit()) && i + 1 < name.len() => &name[..i],
            _ => name,
        }
    } else {
        name.trim_end_matches(|c: char| c.is_ascii_digit())
    };
    format!("/dev/{base}")
}

pub fn parse_smartctl(json: &str) -> Reply {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Reply::Failed("unreadable smartctl output".into()) };
    if let Some(msgs) = v["smartctl"]["messages"].as_array() {
        let text: String = msgs.iter().filter_map(|m| m["string"].as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        if text.contains("unsupported") || text.contains("smart support is: unavailable") || text.contains("unknown usb bridge") || text.contains("device type") {
            if v.get("smart_status").is_none() {
                return Reply::Unsupported;
            }
        }
        if text.contains("permission denied") || text.contains("operation not permitted") {
            return Reply::Denied;
        }
    }
    let Some(passed) = v["smart_status"]["passed"].as_bool() else { return Reply::Unsupported };
    let temperature_c = v["temperature"]["current"].as_i64().map(|t| t as i32);
    let power_on_hours = v["power_on_time"]["hours"].as_u64();
    let wear = v["nvme_smart_health_information_log"]["percentage_used"].as_u64().map(|p| p as u32).or_else(|| {
        v["ata_smart_attributes"]["table"].as_array().and_then(|t| {
            t.iter().find(|a| matches!(a["id"].as_u64(), Some(177) | Some(231) | Some(233))).and_then(|a| a["value"].as_u64()).map(|val| 100u32.saturating_sub(val.min(100) as u32))
        })
    });
    Reply::Health(Smart { passed, temperature_c, power_on_hours, wear_used_percent: wear })
}

/// The production broker: `pkexec smartctl`, so polkit decides and prompts.
pub struct PkexecBroker;

impl Broker for PkexecBroker {
    fn query(&self, device: &str) -> Reply {
        let out = std::process::Command::new("pkexec").arg("smartctl").args(readonly_args(device)).output();
        match out {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Reply::Unsupported,
            Err(e) => Reply::Failed(e.to_string()),
            // pkexec: 126 = not authorized or dismissed, 127 = could not authenticate
            Ok(o) if matches!(o.status.code(), Some(126) | Some(127)) => Reply::Denied,
            Ok(o) => {
                let text = String::from_utf8_lossy(&o.stdout);
                if text.trim().is_empty() {
                    if String::from_utf8_lossy(&o.stderr).contains("not found") { Reply::Unsupported } else { Reply::Failed("no answer from smartctl".into()) }
                } else {
                    parse_smartctl(&text)
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Checking,
    Done(Reply),
}

struct Registry {
    broker: Arc<dyn Broker>,
    states: HashMap<String, State>,
}

fn registry() -> &'static Mutex<Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Registry { broker: Arc::new(PkexecBroker), states: HashMap::new() }))
}

/// Replace the broker (tests) and forget what was learned.
pub fn set_broker(b: Arc<dyn Broker>) {
    let mut r = registry().lock().unwrap();
    r.broker = b;
    r.states.clear();
}

/// The state of `device`'s health; the first call starts one background query. A finished answer, a denial included,
/// is kept until `retry` so a refusal never turns into a prompt loop.
pub fn status(device: &str) -> State {
    let dev = whole_disk(device);
    let broker = {
        let mut r = registry().lock().unwrap();
        if let Some(s) = r.states.get(&dev) {
            return s.clone();
        }
        r.states.insert(dev.clone(), State::Checking);
        r.broker.clone()
    };
    let d = dev.clone();
    std::thread::spawn(move || {
        let reply = broker.query(&d);
        registry().lock().unwrap().states.insert(d, State::Done(reply));
    });
    State::Checking
}

/// Ask again (the person pressed "Check again" after a denial or a failure).
pub fn retry(device: &str) {
    registry().lock().unwrap().states.remove(&whole_disk(device));
}

/// The plain-language lines for a state.
pub fn describe(state: &State) -> Vec<String> {
    match state {
        State::Checking => vec!["Checking the drive\u{2026}".into()],
        State::Done(Reply::Unsupported) => vec!["Not supported: this drive does not report SMART health data.".into()],
        State::Done(Reply::Denied) => vec!["Authorization needed: reading drive health requires administrator permission, which was not granted.".into(), "Choose \u{201c}Check again\u{201d} to be asked once more.".into()],
        State::Done(Reply::Failed(e)) => vec![format!("The drive could not be checked: {e}")],
        State::Done(Reply::Health(s)) => {
            let mut v = vec![if s.passed { "Overall health: good (SMART passed)".to_string() } else { "Overall health: FAILING. Back up your files now.".to_string() }];
            v.push(format!("Temperature: {}", s.temperature_c.map(|t| format!("{t} \u{b0}C")).unwrap_or_else(|| "not reported".into())));
            v.push(format!("Power-on time: {}", s.power_on_hours.map(|h| format!("{h} hours ({} days)", h / 24)).unwrap_or_else(|| "not reported".into())));
            v.push(format!("Wear: {}", s.wear_used_percent.map(|w| format!("{w}% of rated life used")).unwrap_or_else(|| "not reported".into())));
            v
        }
    }
}

/// The device node behind `path` when `path` is a mount point backed by a drive.
pub fn device_of_mount(path: &std::path::Path) -> Option<String> {
    let v = crate::mountinfo::volume(path)?;
    (v.mount_point == path && v.device.starts_with("/dev/")).then_some(v.device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    struct Fake {
        reply: Reply,
        calls: AtomicUsize,
        args: Mutex<Vec<String>>,
    }
    impl Broker for Fake {
        fn query(&self, device: &str) -> Reply {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.args.lock().unwrap().push(device.to_string());
            self.reply.clone()
        }
    }

    fn wait_done(dev: &str) -> State {
        let t = Instant::now();
        loop {
            let s = status(dev);
            if s != State::Checking || t.elapsed() > Duration::from_secs(5) {
                return s;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn with(reply: Reply) -> (Arc<Fake>, State) {
        let f = Arc::new(Fake { reply, calls: AtomicUsize::new(0), args: Mutex::new(vec![]) });
        set_broker(f.clone());
        let first = status("/dev/nvme0n1p2");
        assert_eq!(first, State::Checking, "the call returns at once; the answer arrives later");
        let s = wait_done("/dev/nvme0n1p2");
        (f, s)
    }

    #[serial_test::serial]
    #[test]
    fn healthy_failing_unsupported_and_denied_each_have_their_text() {
        let (f, s) = with(Reply::Health(Smart { passed: true, temperature_c: Some(41), power_on_hours: Some(4800), wear_used_percent: Some(7) }));
        assert_eq!(describe(&s), ["Overall health: good (SMART passed)", "Temperature: 41 \u{b0}C", "Power-on time: 4800 hours (200 days)", "Wear: 7% of rated life used"]);
        assert_eq!(f.args.lock().unwrap().as_slice(), ["/dev/nvme0n1"], "the whole disk is queried, not the partition");

        let (_f, s) = with(Reply::Health(Smart { passed: false, temperature_c: None, power_on_hours: None, wear_used_percent: None }));
        let t = describe(&s);
        assert!(t[0].starts_with("Overall health: FAILING") && t[1] == "Temperature: not reported");

        let (_f, s) = with(Reply::Unsupported);
        assert_eq!(describe(&s), ["Not supported: this drive does not report SMART health data."]);

        let (f, s) = with(Reply::Denied);
        let t = describe(&s);
        assert!(t[0].starts_with("Authorization needed") && t[1].contains("Check again"), "{t:?}");
        // no prompt loop: repeated paints never ask again
        for _ in 0..50 {
            assert_eq!(status("/dev/nvme0n1p2"), s);
        }
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        // only an explicit retry asks once more
        retry("/dev/nvme0n1p2");
        let _ = wait_done("/dev/nvme0n1p2");
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn only_read_only_smartctl_arguments_are_ever_used() {
        let a = readonly_args("/dev/sda");
        assert_eq!(a, ["-j", "-H", "-A", "/dev/sda"]);
        for banned in ["-s", "--set", "-t", "--test", "-X", "--abort", "-C", "--captive", "-o", "-S", "--smart=on"] {
            assert!(!a.iter().any(|x| x == banned), "{banned}");
        }
        assert_eq!(whole_disk("/dev/nvme0n1p2"), "/dev/nvme0n1");
        assert_eq!(whole_disk("/dev/sdb1"), "/dev/sdb");
        assert_eq!(whole_disk("/dev/mmcblk0p1"), "/dev/mmcblk0");
        assert_eq!(whole_disk("/dev/nvme0n1"), "/dev/nvme0n1");
    }

    #[test]
    fn smartctl_json_is_parsed_for_nvme_and_ata() {
        let nvme = r#"{"smart_status":{"passed":true},"temperature":{"current":38},"power_on_time":{"hours":1234},"nvme_smart_health_information_log":{"percentage_used":3}}"#;
        assert_eq!(parse_smartctl(nvme), Reply::Health(Smart { passed: true, temperature_c: Some(38), power_on_hours: Some(1234), wear_used_percent: Some(3) }));
        let ata = r#"{"smart_status":{"passed":false},"temperature":{"current":50},"power_on_time":{"hours":9},"ata_smart_attributes":{"table":[{"id":177,"value":88}]}}"#;
        assert_eq!(parse_smartctl(ata), Reply::Health(Smart { passed: false, temperature_c: Some(50), power_on_hours: Some(9), wear_used_percent: Some(12) }));
        assert_eq!(parse_smartctl(r#"{"smartctl":{"messages":[{"string":"Unsupported device type"}]}}"#), Reply::Unsupported);
        assert_eq!(parse_smartctl(r#"{"smartctl":{"messages":[{"string":"Permission denied"}]}}"#), Reply::Denied);
        assert!(matches!(parse_smartctl("garbage"), Reply::Failed(_)));
    }

    #[serial_test::serial]
    #[test]
    fn the_advanced_tab_of_a_mount_point_shows_health_and_stays_responsive_when_denied() {
        // the real entry point: Properties of "/" with Show advanced on
        let f = Arc::new(Fake { reply: Reply::Denied, calls: AtomicUsize::new(0), args: Mutex::new(vec![]) });
        set_broker(f.clone());
        crate::advanced::set(true);
        let mut model = crate::model::FileModel::new();
        model.navigate_to("/");
        let rows = crate::advanced::file_facts(std::path::Path::new("/"));
        let health = rows.iter().find(|r| r.0 == "DISK HEALTH").expect("a disk health row for a mount point");
        let dev = device_of_mount(std::path::Path::new("/"));
        if dev.is_some() {
            assert!(health.1.contains("Checking") || health.1.contains("Authorization needed"), "{}", health.1);
            let _ = wait_done(&dev.unwrap());
            let rows = crate::advanced::file_facts(std::path::Path::new("/"));
            assert!(rows.iter().find(|r| r.0 == "DISK HEALTH").unwrap().1.starts_with("Authorization needed"));
            for _ in 0..20 {
                let _ = crate::advanced::file_facts(std::path::Path::new("/"));
            }
            assert_eq!(f.calls.load(Ordering::SeqCst), 1, "painting the tab again does not prompt again");
        } else {
            assert!(health.1.contains("not a physical drive") || health.1.contains("Not a drive"), "{}", health.1);
        }
        // a plain file has no disk health row at all
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x"), "x").unwrap();
        assert!(!crate::advanced::file_facts(&d.path().join("x")).iter().any(|r| r.0 == "DISK HEALTH"));
        // no mutating action exists on this surface: the module offers only status/retry/describe
        crate::advanced::set(false);
    }
}
