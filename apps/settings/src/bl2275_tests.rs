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

fn gib(b: u64) -> String {
    format!("{:.0} GiB", b as f64 / 1_073_741_824.0)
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
    // disk: df's size of / against the total the pane shows (BL9854: the pane now labels total, free and used;
    // bl9854_storage_line_is_labelled_and_matches_the_host checks the whole labelled line against the host)
    match probe("df -B1 --output=size / | tail -1").and_then(|b| b.trim().parse::<u64>().ok()) {
        Some(total) => {
            let shown = si::disk_usage();
            let want = format!("{:.0} GiB", total as f64 / 1_073_741_824.0);
            assert!(shown.starts_with(&format!("{want} total,")), "{shown} against df {want} total");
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

/// BL9854: the About storage line names all three values, reads the host's own statvfs numbers the same way `df`
/// does, and lays out in at most two lines that fit the About card's column.
#[test]
fn bl9854_storage_line_is_labelled_and_matches_the_host() {
    use std::ffi::CStr;
    let shown = si::disk_usage();
    let gib = |b: u64| format!("{:.0} GiB", b as f64 / 1_073_741_824.0);
    assert_ne!(si::storage_line_from_statvfs(CStr::from_bytes_with_nul(b"/no-such-path\0").unwrap().as_ptr()), "x", "unreadable path");
    let unreadable = si::storage_line_from_statvfs(CStr::from_bytes_with_nul(b"/no-such-path\0").unwrap().as_ptr());
    assert_eq!(unreadable, "Unknown", "unreadable path reads {unreadable:?}");
    if shown == "Unknown" {
        return;
    }
    // every value is labelled: "N GiB total, M GiB free, K GiB used"
    let parts: Vec<&str> = shown.split(", ").collect();
    assert_eq!(parts.len(), 3, "storage line {shown:?} must have total, free and used parts");
    for (part, label) in parts.iter().zip([" total", " free", " used"]) {
        assert!(part.ends_with(&format!(" GiB{label}")), "storage line {shown:?}: part {part:?} is not labelled {label:?}");
    }
    // the host's numbers, read in this process the same way the pane reads them
    let out = probe("python3 -c 'import os;s=os.statvfs(\"/\");print(s.f_blocks,s.f_bfree,s.f_bavail)'")
        .or_else(|| probe("stat -f -c '%b %f %a' /"));
    let Some(out) = out else { return }; // no reader available (no python3, no stat): the line is still labelled
    let n: Vec<u64> = out.split_whitespace().map(|x| x.parse().expect("statvfs fields")).collect();
    assert_eq!(n.len(), 3, "{out}");
    let bs = 4096u64;
    let (blocks, free, avail) = (n[0] * bs, n[1] * bs, n[2] * bs);
    assert!(free >= avail, "host free {free} must be at least available {avail}");
    assert_eq!(shown, format!("{} total, {} free, {} used", gib(blocks), gib(avail), gib(blocks - avail)), "storage line against the host's statvfs");
}

/// BL9854: the wording of the About storage line, on a filesystem whose numbers are known (the row's example shape).
#[test]
fn bl9854_storage_line_wording() {
    use std::ffi::CStr;
    let g = 1_073_741_824u64;
    assert_eq!(si::storage_line(888 * g, 600 * g, 288 * g), "888 GiB total, 600 GiB free, 288 GiB used");
    // a filesystem with nothing free for users: all of it counts as used
    assert_eq!(si::storage_line(100 * g, 0, 100 * g), "100 GiB total, 0 GiB free, 100 GiB used");
    let unreadable = si::storage_line_from_statvfs(CStr::from_bytes_with_nul(b"/no-such-path\0").unwrap().as_ptr());
    assert_eq!(unreadable, "Unknown");
}

/// BL9854: the line fits the About card: at most the two lines the hardware tiles wrap to, each within the
/// tile's value column (12 px side padding on each side).
#[test]
fn bl9854_storage_line_fits_the_about_card() {
    // the widest realistic line: four-digit GiB values (a 16 TiB disk with a few TiB used)
    let g = 1_073_741_824u64;
    let text = si::storage_line(16_384 * g, 1_024 * g, 15_360 * g);
    // the About card's column: a 1040 px window, two tiles with a 16 px gap, 12 px side padding each (BL9637)
    let gap = 16;
    let cell_w = (1040 - gap) / 2 - 2 * 12;
    let mut font = crate::panels::font_cache_for_test();
    let lines = crate::panels::wrap_for_test(&mut font, &text, cell_w, 2);
    assert!(lines.len() <= 2, "{text:?} needs {} lines at {cell_w}px: {lines:?}", lines.len());
    assert!(lines.iter().all(|l| font.measure(l) <= cell_w as f32), "line overflows the column: {lines:?}");
}
