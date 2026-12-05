//! BL2275: About reads the host's own sources and shows "Unknown" for what it cannot read, never a made-up value. Parsers against a
//! fixture /proc and lspci text, and the live readings of this host against independent probes (a shell, `df`, `lspci`).
use crate::system_info as si;
use std::process::Command;

const CPUINFO: &str = "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Xeon(R) Gold 6130 CPU @ 2.10GHz\ncpu MHz\t\t: 2100.000\n\nprocessor\t: 1\nmodel name\t: Intel(R) Xeon(R) Gold 6130 CPU @ 2.10GHz\n";
const MEMINFO: &str = "MemTotal:       16384000 kB\nMemFree:         1024000 kB\nSwapTotal:             0 kB\n";
const LSPCI: &str = "00:00.0 Host bridge [0600]: Intel Corporation 440FX [8086:1237]\n00:02.0 VGA compatible controller [0300]: NVIDIA Corporation TU104 [GeForce RTX 2060] [10de:1f08] (rev a1)\n00:03.0 Ethernet controller [0200]: Red Hat, Inc. Virtio network device [1af4:1000]\n";

#[test]
fn bl2275_fixture_sources_parse_to_their_values_and_missing_ones_are_unknown() {
    assert_eq!(si::cpu_model_from(CPUINFO).as_deref(), Some("Intel(R) Xeon(R) Gold 6130 CPU @ 2.10GHz"));
    assert_eq!(si::total_ram_from(MEMINFO).as_deref(), Some("15 GiB"), "16384000 kB is 15.6 GiB, shown whole");
    assert_eq!(si::total_ram_from("MemTotal: 524288 kB\n").as_deref(), Some("512 MiB"));
    assert!(si::gpu_from_lspci(LSPCI).unwrap().contains("GeForce RTX 2060"));
    // a source that says nothing is not turned into a value
    assert_eq!(si::cpu_model_from("processor\t: 0\nvendor_id\t: x\n"), None);
    assert_eq!(si::cpu_model_from("model name\t:   \n"), None);
    assert_eq!(si::total_ram_from("MemFree: 5 kB\n"), None);
    assert_eq!(si::total_ram_from("MemTotal: lots kB\n"), None);
    assert_eq!(si::gpu_from_lspci("00:00.0 Host bridge [0600]: Intel Corporation 440FX\n"), None);
    assert_eq!(si::gpu_from_lspci(""), None);
}

fn probe(cmd: &str) -> Option<String> {
    let o = Command::new("sh").args(["-c", cmd]).env("LC_ALL", "C").output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (o.status.success() && !t.is_empty()).then_some(t)
}

#[test]
fn bl2275_this_hosts_readings_equal_the_independent_probes() {
    // CPU: the probe is `grep` and `cut`, not the parser
    match probe("grep -m1 '^model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ *//'") {
        Some(p) => assert_eq!(si::cpu_model(), p),
        None => assert_eq!(si::cpu_model(), "Unknown CPU"),
    }
    // memory: awk on MemTotal, in GiB (whole) or MiB
    match probe("awk '/^MemTotal:/ {print $2}' /proc/meminfo").and_then(|k| k.parse::<u64>().ok()) {
        Some(kb) => {
            let mib = kb / 1024;
            assert_eq!(si::total_ram(), if mib >= 1024 { format!("{} GiB", mib / 1024) } else { format!("{mib} MiB") });
        }
        None => assert_eq!(si::total_ram(), "Unknown"),
    }
    // disk: df's size of / against the total the pane shows
    match probe("df -B1 --output=size / | tail -1").and_then(|b| b.trim().parse::<u64>().ok()) {
        Some(total) => {
            let shown = si::disk_usage();
            let want = format!("{:.0} GiB", total as f64 / 1_073_741_824.0);
            assert!(shown.ends_with(&format!("/ {want}")), "{shown} against df {want}");
        }
        None => assert_eq!(si::disk_usage(), "Unknown"),
    }
    // GPU: lspci run directly; without lspci the pane says Unknown GPU
    match probe("lspci -nn 2>/dev/null") {
        Some(text) => match si::gpu_from_lspci(&text) {
            Some(name) => assert_eq!(si::gpu_name(), name),
            None => assert_eq!(si::gpu_name(), "Unknown GPU"),
        },
        None => assert_eq!(si::gpu_name(), "Unknown GPU"),
    }
}
