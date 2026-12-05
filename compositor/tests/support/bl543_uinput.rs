//! A real, uniquely named virtual multitouch touchpad. No physical devices are opened.
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    time::{Duration, Instant},
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Id {
    bus: u16,
    vendor: u16,
    product: u16,
    version: u16,
}
#[repr(C)]
struct Setup {
    id: Id,
    name: [u8; 80],
    ff: u32,
}
#[repr(C)]
struct AbsInfo {
    value: i32,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}
#[repr(C)]
struct AbsSetup {
    code: u16,
    info: AbsInfo,
}
const fn iow(number: u64, size: usize) -> libc::c_ulong {
    ((1u64 << 30) | ((size as u64) << 16) | ((b'U' as u64) << 8) | number) as libc::c_ulong
}

pub struct Pad {
    file: File,
    pub path: std::path::PathBuf,
}
impl Pad {
    pub fn new() -> Self {
        assert_eq!(
            unsafe { libc::geteuid() },
            0,
            "uinput integration must run in the isolated the build host uinput test container"
        );
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/uinput")
            .expect("open virtual-input control device");
        let fd = file.as_raw_fd();
        let bit = |request, value| {
            assert_eq!(
                unsafe { libc::ioctl(fd, request, value as libc::c_int) },
                0,
                "set uinput capability {value}"
            )
        };
        for event in [0, 1, 3] {
            bit(iow(100, 4), event);
        }
        for key in [272, 325, 330, 333, 334, 335] {
            bit(iow(101, 4), key);
        }
        for property in [0, 2] {
            bit(iow(110, 4), property);
        }
        for (code, max, resolution) in [
            (0, 4000, 40),
            (1, 3000, 40),
            (47, 4, 0),
            (53, 4000, 40),
            (54, 3000, 40),
            (57, 65535, 0),
        ] {
            bit(iow(103, 4), code);
            let setup = AbsSetup {
                code: code as u16,
                info: AbsInfo {
                    value: 0,
                    min: 0,
                    max,
                    fuzz: 0,
                    flat: 0,
                    resolution,
                },
            };
            assert_eq!(
                unsafe { libc::ioctl(fd, iow(4, std::mem::size_of::<AbsSetup>()), &setup) },
                0,
                "axis {code}"
            );
        }
        let name = format!(
            "sankasi-bl543-pad-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut setup = Setup {
            id: Id {
                bus: 3,
                vendor: 0x1234,
                product: 0x0543,
                version: 1,
            },
            name: [0; 80],
            ff: 0,
        };
        setup.name[..name.len()].copy_from_slice(name.as_bytes());
        assert_eq!(
            unsafe { libc::ioctl(fd, iow(3, std::mem::size_of::<Setup>()), &setup) },
            0,
            "configure virtual touchpad"
        );
        assert_eq!(
            unsafe { libc::ioctl(fd, 0x5501) },
            0,
            "create virtual touchpad"
        );
        let mut pad = Self {
            file,
            path: std::path::PathBuf::new(),
        };
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            for entry in std::fs::read_dir("/sys/devices/virtual/input")
                .unwrap()
                .flatten()
            {
                if std::fs::read_to_string(entry.path().join("name"))
                    .ok()
                    .as_deref()
                    .map(str::trim)
                    != Some(name.as_str())
                {
                    continue;
                }
                for event in std::fs::read_dir(entry.path()).unwrap().flatten() {
                    if event.file_name().to_string_lossy().starts_with("event") {
                        let path = std::path::Path::new("/dev/input").join(event.file_name());
                        if let Ok(metadata) = path.metadata() {
                            let database = format!(
                                "/run/udev/data/c{}:{}",
                                libc::major(metadata.rdev()),
                                libc::minor(metadata.rdev())
                            );
                            if std::fs::read_to_string(database)
                                .unwrap_or_default()
                                .lines()
                                .any(|line| line == "E:ID_INPUT_TOUCHPAD=1")
                            {
                                pad.path = path;
                                return pad;
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("udev did not classify the virtual touchpad and publish its event node");
    }
    fn write(&mut self, kind: u16, code: u16, value: i32) {
        let event = libc::input_event {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            type_: kind,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&event as *const libc::input_event).cast::<u8>(),
                std::mem::size_of::<libc::input_event>(),
            )
        };
        self.file.write_all(bytes).unwrap();
    }
    fn contact(&mut self, slot: i32, x: i32, y: i32, begin: bool) {
        self.write(3, 47, slot);
        if begin {
            self.write(3, 57, slot + 1);
        }
        self.write(3, 53, x);
        self.write(3, 54, y);
        if slot == 0 {
            self.write(3, 0, x);
            self.write(3, 1, y);
        }
    }
    fn frame(&mut self, pump: &mut impl FnMut()) {
        self.write(0, 0, 0);
        std::thread::sleep(Duration::from_millis(12));
        pump();
    }
    pub fn replay(&mut self, gesture: &str, mut pump: impl FnMut()) {
        let count = if gesture == "swipe" { 3 } else { 2 };
        let tool = if count == 3 { 334 } else { 333 };
        for slot in 0..count {
            self.contact(slot, 1400 + slot * 600, 1200, true);
        }
        self.write(1, 330, 1);
        self.write(1, tool, 1);
        self.frame(&mut pump);
        std::thread::sleep(Duration::from_millis(100));
        pump();
        for step in 1..=28 {
            for slot in 0..count {
                let (x, y) = match gesture {
                    "pinch" => (
                        1400 + slot * 600 + if slot == 0 { -step * 18 } else { step * 18 },
                        1200,
                    ),
                    "scroll" => (1400 + slot * 600, 1200 + step * 40),
                    "swipe" => (1400 + slot * 600 - step * 35, 1200),
                    _ => panic!("unknown fixture gesture"),
                };
                self.contact(slot, x, y, false);
            }
            self.frame(&mut pump);
        }
        for slot in 0..count {
            self.write(3, 47, slot);
            self.write(3, 57, -1);
        }
        self.write(1, 330, 0);
        self.write(1, tool, 0);
        self.frame(&mut pump);
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(12));
            pump();
        }
    }
}
impl Drop for Pad {
    fn drop(&mut self) {
        unsafe { libc::ioctl(self.file.as_raw_fd(), 0x5502) };
    }
}
