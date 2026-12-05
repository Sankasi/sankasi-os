//! A real, uniquely named virtual pressure/tilt pen. No physical devices are opened.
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

pub struct Pen {
    file: File,
    pub path: std::path::PathBuf,
}
impl Pen {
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
        for event in [0, 1, 3, 4] {
            bit(iow(100, 4), event);
        }
        for key in [320, 321, 330, 331, 332] {
            bit(iow(101, 4), key);
        }
        bit(iow(104, 4), 0); // MSC_SERIAL identifies a tool, not a pointer.
        for property in [0] {
            bit(iow(110, 4), property);
        }
        for (code, min, max, resolution) in [
            (0, 0, 32767, 100),
            (1, 0, 32767, 100),
            (24, 0, 1023, 0),
            (25, 0, 255, 0),
            (26, -64, 63, 0),
            (27, -64, 63, 0),
        ] {
            bit(iow(103, 4), code);
            let setup = AbsSetup {
                code: code as u16,
                info: AbsInfo {
                    value: 0,
                    min,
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
            "sankasi-bl553-pen-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut setup = Setup {
            id: Id {
                bus: 3,
                vendor: 0x056a,
                product: 0x0553,
                version: 1,
            },
            name: [0; 80],
            ff: 0,
        };
        setup.name[..name.len()].copy_from_slice(name.as_bytes());
        assert_eq!(
            unsafe { libc::ioctl(fd, iow(3, std::mem::size_of::<Setup>()), &setup) },
            0,
            "configure virtual tablet pen"
        );
        assert_eq!(
            unsafe { libc::ioctl(fd, 0x5501) },
            0,
            "create virtual tablet pen"
        );
        let mut pen = Self {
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
                                .any(|line| line == "E:ID_INPUT_TABLET=1")
                            {
                                pen.path = path;
                                return pen;
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("udev did not classify the virtual tablet pen and publish its event node");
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
    pub fn proximity(&mut self, x: i32, y: i32, inside: bool) {
        self.write(3, 0, x);
        self.write(3, 1, y);
        self.write(4, 0, 553);
        self.write(1, 320, i32::from(inside));
        if !inside {
            self.write(1, 330, 0);
            self.write(3, 24, 0);
        }
        self.write(0, 0, 0);
    }
    pub fn draw(&mut self, pressure: i32, tilt_x: i32, tilt_y: i32) {
        self.write(3, 24, pressure);
        self.write(3, 26, tilt_x);
        self.write(3, 27, tilt_y);
        self.write(3, 25, 0);
        self.write(1, 330, i32::from(pressure > 0));
        self.write(0, 0, 0);
    }
}
impl Drop for Pen {
    fn drop(&mut self) {
        unsafe { libc::ioctl(self.file.as_raw_fd(), 0x5502) };
    }
}
