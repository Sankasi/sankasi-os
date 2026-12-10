//! BL1858: the About pane's system report: a plain-text report (product release, base version, build, kernel, CPU, memory, GPUs, disks with
//! model, size and health, display modes, installed driver versions) that Copy report puts on the clipboard and Save to Files writes.
//!
//! Serial numbers and MAC addresses are left out unless the "Include identifiers" switch is on, and are then collected in their own
//! section, so the report can be shared without them. The data comes from a [`Sys`] (the real machine, or a fixture in tests).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::{Cell, RefCell};

/// One disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub model: String,
    pub size_bytes: u64,
    /// "healthy", "failing", or "not available" when SMART cannot be read.
    pub health: String,
    pub serial: String,
}

/// What the report is made from.
pub trait Sys {
    fn product_release(&self) -> String;
    fn base_version(&self) -> String;
    fn build(&self) -> String;
    /// BL2118: the complete build identifier (release, base, build and revision) in one line; empty when the source has none.
    fn identifier(&self) -> String { String::new() }
    fn device_name(&self) -> String;
    fn kernel(&self) -> String;
    fn cpu(&self) -> String;
    fn memory(&self) -> String;
    fn gpus(&self) -> Vec<String>;
    fn disks(&self) -> Vec<Disk>;
    /// One line per display with its current mode.
    fn displays(&self) -> Vec<String>;
    /// (package, version) of the installed graphics and firmware drivers.
    fn drivers(&self) -> Vec<(String, String)>;
    fn system_serial(&self) -> String;
    fn mac_addresses(&self) -> Vec<String>;
}

/// Is `s` a MAC address (six hex pairs with : or -)?
fn has_mac(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 17 {
        return false;
    }
    (0..=b.len() - 17).any(|i| {
        let w = &b[i..i + 17];
        w.chunks(3).enumerate().all(|(k, c)| {
            let pair_ok = c.len() >= 2 && c[0].is_ascii_hexdigit() && c[1].is_ascii_hexdigit();
            let sep_ok = k == 5 || (c.len() == 3 && (c[2] == b':' || c[2] == b'-'));
            pair_ok && sep_ok
        })
    })
}

/// Replace MAC addresses in free text and drop lines that carry a serial number.
fn scrub(text: &str) -> String {
    text.lines()
        .filter(|l| !l.to_lowercase().contains("serial"))
        .map(|l| {
            let mut out = String::new();
            let mut rest = l;
            while !rest.is_empty() {
                // find the next MAC-looking window
                let pos = (0..rest.len()).find(|&i| rest.is_char_boundary(i) && rest.len() - i >= 17 && rest.get(i..i + 17).is_some_and(has_mac)); // BL2118: `get`, not a slice: a window can end inside a multi-byte character (the build line has \u{b7})
                match pos {
                    Some(i) => {
                        out.push_str(&rest[..i]);
                        out.push_str("[removed]");
                        rest = &rest[i + 17..];
                    }
                    None => {
                        out.push_str(rest);
                        break;
                    }
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn gb(bytes: u64) -> String {
    if bytes >= 1_000_000_000_000 {
        format!("{:.1} TB", bytes as f64 / 1e12)
    } else {
        format!("{:.0} GB", bytes as f64 / 1e9)
    }
}

/// The report. With `include_identifiers` false, no serial number and no MAC address appears anywhere in it.
pub fn generate(sys: &dyn Sys, include_identifiers: bool) -> String {
    let mut t = String::new();
    t.push_str("Sankasi OS\nSystem report\n\n");
    t.push_str(&format!(
        "[Product]\nProduct release: {}\nBase version: {}\nBuild: {}\n{}Device name: {}\n\n",
        sys.product_release(),
        sys.base_version(),
        sys.build(),
        // BL2118: the whole identifier, so Copy report carries what the build line only shows the two ends of
        Some(sys.identifier()).filter(|i| !i.is_empty()).map(|i| format!("Identifier: {i}\n")).unwrap_or_default(),
        sys.device_name()
    ));
    t.push_str(&format!("[Kernel]\nKernel: {}\n\n[Processor]\nCPU: {}\n\n[Memory]\nMemory: {}\n\n", sys.kernel(), sys.cpu(), sys.memory()));
    t.push_str("[Graphics]\n");
    let gpus = sys.gpus();
    if gpus.is_empty() {
        t.push_str("GPU: none detected\n");
    }
    for g in gpus {
        t.push_str(&format!("GPU: {g}\n"));
    }
    t.push_str("\n[Disks]\n");
    let disks = sys.disks();
    if disks.is_empty() {
        t.push_str("Disk: none detected\n");
    }
    for d in &disks {
        t.push_str(&format!("Disk: {}, {}, health {}\n", d.model, gb(d.size_bytes), d.health));
    }
    t.push_str("\n[Displays]\n");
    let displays = sys.displays();
    if displays.is_empty() {
        t.push_str("Display: none detected\n");
    }
    for d in displays {
        t.push_str(&format!("Display: {d}\n"));
    }
    t.push_str("\n[Drivers]\n");
    let drivers = sys.drivers();
    if drivers.is_empty() {
        t.push_str("Driver: none listed\n");
    }
    for (name, version) in drivers {
        t.push_str(&format!("Driver: {name} {version}\n"));
    }
    if include_identifiers {
        t.push_str("\n[Identifiers]\n");
        t.push_str(&format!("System serial number: {}\n", sys.system_serial()));
        for d in &disks {
            t.push_str(&format!("Disk serial number ({}): {}\n", d.model, d.serial));
        }
        for m in sys.mac_addresses() {
            t.push_str(&format!("MAC address: {m}\n"));
        }
        t
    } else {
        // nothing identifying may remain anywhere, including in free text a driver or a display name carries
        format!("{}\n", scrub(&t).trim_end())
    }
}

// ---- the report the pane uses ----------------------------------------------------------------------------------------------

thread_local! {
    static INCLUDE_IDS: Cell<bool> = const { Cell::new(false) };
    static SYS: RefCell<Option<Box<dyn Sys>>> = const { RefCell::new(None) };
}

pub fn include_identifiers() -> bool {
    INCLUDE_IDS.with(|c| c.get())
}

pub fn toggle_identifiers() -> bool {
    INCLUDE_IDS.with(|c| {
        c.set(!c.get());
        c.get()
    })
}

pub fn set_identifiers(on: bool) {
    INCLUDE_IDS.with(|c| c.set(on));
}

/// Install a fixture machine (tests); `None` goes back to the real one.
pub fn install(sys: Option<Box<dyn Sys>>) {
    SYS.with(|s| *s.borrow_mut() = sys);
}

/// The report for the machine the pane is on, with the switch as it is now.
pub fn current() -> String {
    SYS.with(|s| match s.borrow().as_ref() {
        Some(sys) => generate(sys.as_ref(), include_identifiers()),
        None => generate(&RealSys, include_identifiers()),
    })
}

// ---- the real machine -------------------------------------------------------------------------------------------------------

pub struct RealSys;

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

impl Sys for RealSys {
    fn product_release(&self) -> String {
        crate::system_info::version_rows()[0].1.clone()
    }
    fn base_version(&self) -> String {
        crate::system_info::version_rows()[1].1.clone()
    }
    fn build(&self) -> String {
        crate::system_info::version_rows()[2].1.clone()
    }
    fn identifier(&self) -> String {
        crate::system_info::copy_text()
    }
    fn device_name(&self) -> String {
        crate::system_info::hostname()
    }
    fn kernel(&self) -> String {
        crate::system_info::kernel_version()
    }
    fn cpu(&self) -> String {
        crate::system_info::cpu_model()
    }
    fn memory(&self) -> String {
        crate::system_info::total_ram()
    }
    fn gpus(&self) -> Vec<String> {
        // every display controller lspci lists; the pane's single GPU name when lspci is not there
        match run("lspci", &["-mm"]) {
            Some(t) => {
                let v: Vec<String> = t
                    .lines()
                    .filter(|l| l.contains("VGA") || l.contains("3D controller") || l.contains("Display controller"))
                    .map(|l| l.split('"').filter(|p| !p.trim().is_empty()).skip(2).take(2).collect::<Vec<_>>().join(" "))
                    .filter(|s| !s.is_empty())
                    .collect();
                if v.is_empty() { vec![crate::system_info::gpu_name()] } else { v }
            }
            None => vec![crate::system_info::gpu_name()],
        }
    }
    fn disks(&self) -> Vec<Disk> {
        let Some(t) = run("lsblk", &["-d", "-b", "-n", "-P", "-o", "NAME,MODEL,SIZE,SERIAL,TYPE"]) else { return vec![] };
        t.lines()
            .filter_map(|l| {
                let f = |k: &str| l.split(&format!("{k}=\"")).nth(1).and_then(|r| r.split('"').next()).unwrap_or("").trim().to_string();
                if f("TYPE") != "disk" {
                    return None;
                }
                let name = f("NAME");
                // SMART health when smartctl is there and allowed; otherwise honest
                let health = run("smartctl", &["-H", &format!("/dev/{name}")])
                    .map(|o| if o.contains("PASSED") || o.contains("OK") { "healthy" } else { "failing" }.to_string())
                    .unwrap_or_else(|| "not available".into());
                Some(Disk { model: if f("MODEL").is_empty() { name } else { f("MODEL") }, size_bytes: f("SIZE").parse().unwrap_or(0), health, serial: f("SERIAL") })
            })
            .collect()
    }
    fn displays(&self) -> Vec<String> {
        crate::system_info::display_info().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
    }
    fn drivers(&self) -> Vec<(String, String)> {
        let out = run("dpkg-query", &["-W", "-f=${Package} ${Version}\\n", "mesa-vulkan-drivers", "libgl1-mesa-dri", "libdrm2", "xserver-xorg-video-all", "nvidia-driver", "firmware-amd-graphics", "firmware-misc-nonfree", "intel-media-va-driver"]);
        out.map(|t| t.lines().filter_map(|l| l.split_once(' ').map(|(a, b)| (a.to_string(), b.trim().to_string()))).collect()).unwrap_or_default()
    }
    fn system_serial(&self) -> String {
        std::fs::read_to_string("/sys/class/dmi/id/product_serial").map(|s| s.trim().to_string()).unwrap_or_else(|_| "not available".into())
    }
    fn mac_addresses(&self) -> Vec<String> {
        let mut v = vec![];
        if let Ok(rd) = std::fs::read_dir("/sys/class/net") {
            for e in rd.flatten() {
                if e.file_name() == "lo" {
                    continue;
                }
                if let Ok(a) = std::fs::read_to_string(e.path().join("address")) {
                    let a = a.trim().to_string();
                    if !a.is_empty() && a != "00:00:00:00:00:00" {
                        v.push(a);
                    }
                }
            }
        }
        v.sort();
        v
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;

    pub const SYSTEM_SERIAL: &str = "SN-PC3-0042-ABCDEF";
    pub const DISK_SERIAL: &str = "WD-WXC1A23B4567";
    pub const MAC: &str = "aa:bb:cc:dd:ee:01";

    /// A known machine: every field has a distinctive value, and the identifiers are in places a careless report would leak them.
    pub struct Fixture;
    impl Sys for Fixture {
        fn product_release(&self) -> String { "0.1.0".into() }
        fn base_version(&self) -> String { "Debian 13 (trixie)".into() }
        fn build(&self) -> String { "20261128.1042.gabc1234".into() }
        fn device_name(&self) -> String { "pc3".into() }
        fn kernel(&self) -> String { "6.12.57-amd64".into() }
        fn cpu(&self) -> String { "AMD Ryzen 7 5800X 8-Core Processor".into() }
        fn memory(&self) -> String { "32 GB".into() }
        fn gpus(&self) -> Vec<String> { vec!["NVIDIA GeForce RTX 3080".into(), "AMD Radeon Graphics".into()] }
        fn disks(&self) -> Vec<Disk> {
            vec![
                Disk { model: "WD Blue SN570 1TB".into(), size_bytes: 1_000_204_886_016, health: "healthy".into(), serial: DISK_SERIAL.into() },
                Disk { model: "Samsung SSD 860".into(), size_bytes: 500_107_862_016, health: "not available".into(), serial: "S3Z9NB0K123456".into() },
            ]
        }
        fn displays(&self) -> Vec<String> { vec!["DP-1 3840x2160@60Hz".into(), format!("HDMI-A-1 1920x1080@60Hz (adapter {MAC})")] }
        fn drivers(&self) -> Vec<(String, String)> {
            vec![("nvidia-driver".into(), "550.163.01-2".into()), ("mesa-vulkan-drivers".into(), "25.0.7-2".into())]
        }
        fn system_serial(&self) -> String { SYSTEM_SERIAL.into() }
        fn mac_addresses(&self) -> Vec<String> { vec![MAC.into(), "aa:bb:cc:dd:ee:02".into()] }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::*;
    use super::*;

    #[test]
    fn every_section_and_field_is_present() {
        let r = generate(&Fixture, false);
        for section in ["[Product]", "[Kernel]", "[Processor]", "[Memory]", "[Graphics]", "[Disks]", "[Displays]", "[Drivers]"] {
            assert!(r.contains(section), "{section} missing:\n{r}");
        }
        for want in [
            "Product release: 0.1.0",
            "Base version: Debian 13 (trixie)",
            "Build: 20261128.1042.gabc1234",
            "Kernel: 6.12.57-amd64",
            "CPU: AMD Ryzen 7 5800X 8-Core Processor",
            "Memory: 32 GB",
            "GPU: NVIDIA GeForce RTX 3080",
            "GPU: AMD Radeon Graphics",
            "Disk: WD Blue SN570 1TB, 1.0 TB, health healthy",
            "Disk: Samsung SSD 860, 500 GB, health not available",
            "Display: DP-1 3840x2160@60Hz",
            "Driver: nvidia-driver 550.163.01-2",
            "Driver: mesa-vulkan-drivers 25.0.7-2",
        ] {
            assert!(r.contains(want), "{want:?} missing:\n{r}");
        }
        assert!(r.starts_with("Sankasi OS"));
        assert!(r.contains("Kernel:") && r.contains("CPU:") && r.contains("Memory:"), "the lines the older report test looks for");
    }

    #[test]
    fn serial_numbers_and_mac_addresses_are_absent_by_default() {
        let r = generate(&Fixture, false);
        assert!(!r.contains(SYSTEM_SERIAL) && !r.contains(DISK_SERIAL) && !r.contains("S3Z9NB0K123456"), "{r}");
        assert!(!r.contains("aa:bb:cc") && !r.contains("MAC address") && !r.to_lowercase().contains("serial"), "{r}");
        assert!(!r.contains("[Identifiers]"));
        // the MAC that sat inside a display line is redacted, the rest of the line stays
        assert!(r.contains("HDMI-A-1 1920x1080@60Hz (adapter [removed])"), "{r}");
    }

    #[test]
    fn the_switch_adds_the_identifiers_in_their_own_section() {
        let r = generate(&Fixture, true);
        assert!(r.contains("[Identifiers]"));
        assert!(r.contains(&format!("System serial number: {SYSTEM_SERIAL}")));
        assert!(r.contains(&format!("Disk serial number (WD Blue SN570 1TB): {DISK_SERIAL}")));
        assert!(r.contains(&format!("MAC address: {MAC}")) && r.contains("MAC address: aa:bb:cc:dd:ee:02"));
        // everything else is the same report
        let without = generate(&Fixture, false);
        assert!(r.starts_with(without.lines().take(12).collect::<Vec<_>>().join("\n").as_str()));
    }

    #[test]
    fn mac_detection_finds_colon_and_dash_forms_and_nothing_else() {
        assert!(has_mac("aa:bb:cc:dd:ee:ff"));
        assert!(has_mac("addr AA-BB-CC-DD-EE-FF end"));
        assert!(!has_mac("1920x1080@60Hz"));
        assert!(!has_mac("aa:bb:cc:dd:ee"));
        assert_eq!(scrub("link aa:bb:cc:dd:ee:ff up\nSerial: 123\nkeep"), "link [removed] up\nkeep");
    }
}
