//! BL9798: what libinput does not say about a touchpad, read from its evdev node beside libinput (no grab; the session
//! user is in `input`): where each touch of a sequence came down (macOS's Notification Centre swipe starts at the
//! trackpad's right edge, not the screen's) and whether the pad was pressed down (a two- or three-finger TAP is smart
//! zoom or Look Up; the same fingers CLICKING is a plain secondary or middle click).
use std::io::Read;
use std::os::fd::AsRawFd;
use std::time::Instant;

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const BTN_LEFT: u16 = 0x110;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const SLOTS: usize = 16;

/// One touch sequence: from the first finger down to the last finger up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sequence {
    /// Where each finger came down, 0 (left edge) to 1 (right edge).
    pub start_xs: Vec<f64>,
    /// The most fingers down at once.
    pub max_fingers: u32,
    /// The pad was pressed down (a physical click) during it.
    pub clicked: bool,
    /// When the last finger lifted (None while fingers are down).
    pub ended: Option<Instant>,
}

impl Sequence {
    /// Every finger of it came down in the right `edge` part of the pad.
    pub fn from_right_edge(&self, edge: f64) -> bool {
        !self.start_xs.is_empty() && self.start_xs.iter().all(|x| *x >= 1.0 - edge)
    }
}

#[derive(Debug)]
pub struct TouchpadRaw {
    file: Option<std::fs::File>,
    xmin: i32,
    xmax: i32,
    slot: usize,
    ids: [i32; SLOTS],
    xs: [i32; SLOTS],
    /// a finger whose x is not known yet (its TRACKING_ID came before its POSITION_X in the frame)
    pending_x: [bool; SLOTS],
    seq: Sequence,
}

impl TouchpadRaw {
    /// A reader for the pad whose x axis runs `xmin..=xmax` (tests feed it events).
    pub fn new(xmin: i32, xmax: i32) -> Self {
        Self { file: None, xmin, xmax: xmax.max(xmin + 1), slot: 0, ids: [-1; SLOTS], xs: [0; SLOTS], pending_x: [false; SLOTS], seq: Sequence::default() }
    }

    /// Open the evdev node (`/dev/input/eventN`) of a touchpad, non-blocking, read only.
    pub fn open(path: &str) -> std::io::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(path)?;
        // EVIOCGABS(ABS_MT_POSITION_X): struct input_absinfo { value, minimum, maximum, fuzz, flat, resolution }
        let mut info = [0i32; 6];
        let req: libc::c_ulong = (2 << 30) | ((24 as libc::c_ulong) << 16) | (0x45 << 8) | (0x40 + ABS_MT_POSITION_X as libc::c_ulong);
        // SAFETY: a valid fd and a 24-byte buffer, the size the request names
        if unsafe { libc::ioctl(file.as_raw_fd(), req as _, info.as_mut_ptr()) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut r = Self::new(info[1], info[2]);
        r.file = Some(file);
        Ok(r)
    }

    /// The descriptor (for the loop's wait).
    pub fn fd(&self) -> Option<std::os::fd::RawFd> {
        self.file.as_ref().map(|f| f.as_raw_fd())
    }

    /// Read everything the kernel has.
    pub fn read(&mut self, now: Instant) {
        let Some(mut f) = self.file.take() else { return };
        let mut buf = [0u8; 24 * 64];
        loop {
            match f.read(&mut buf) {
                Ok(n) if n >= 24 => {
                    for ev in buf[..n - n % 24].chunks_exact(24) {
                        let ty = u16::from_ne_bytes([ev[16], ev[17]]);
                        let code = u16::from_ne_bytes([ev[18], ev[19]]);
                        let value = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
                        self.feed(ty, code, value, now);
                    }
                }
                _ => break,
            }
        }
        self.file = Some(f);
    }

    /// One evdev event.
    pub fn feed(&mut self, ty: u16, code: u16, value: i32, now: Instant) {
        match (ty, code) {
            (EV_ABS, ABS_MT_SLOT) => self.slot = (value.max(0) as usize).min(SLOTS - 1),
            (EV_ABS, ABS_MT_TRACKING_ID) => {
                let s = self.slot;
                let down_before = self.fingers();
                if value >= 0 && self.ids[s] < 0 {
                    if down_before == 0 {
                        // a new sequence
                        self.seq = Sequence::default();
                    }
                    self.ids[s] = value;
                    self.pending_x[s] = true;
                } else if value < 0 && self.ids[s] >= 0 {
                    self.ids[s] = -1;
                    self.pending_x[s] = false;
                    if self.fingers() == 0 {
                        self.seq.ended = Some(now);
                    }
                }
                self.seq.max_fingers = self.seq.max_fingers.max(self.fingers());
            }
            (EV_ABS, ABS_MT_POSITION_X) => {
                let s = self.slot;
                self.xs[s] = value;
                if self.pending_x[s] && self.ids[s] >= 0 {
                    self.pending_x[s] = false;
                    let x = (value - self.xmin) as f64 / (self.xmax - self.xmin) as f64;
                    self.seq.start_xs.push(x.clamp(0.0, 1.0));
                }
            }
            (EV_KEY, BTN_LEFT) if value != 0 => self.seq.clicked = true,
            _ => {}
        }
    }

    pub fn fingers(&self) -> u32 {
        self.ids.iter().filter(|i| **i >= 0).count() as u32
    }

    /// The current sequence, or the last one when no finger is down.
    pub fn sequence(&self) -> &Sequence {
        &self.seq
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(r: &mut TouchpadRaw, slot: i32, id: i32, x: i32) {
        let now = Instant::now();
        r.feed(EV_ABS, ABS_MT_SLOT, slot, now);
        r.feed(EV_ABS, ABS_MT_TRACKING_ID, id, now);
        if id >= 0 {
            r.feed(EV_ABS, ABS_MT_POSITION_X, x, now);
        }
    }

    #[test]
    fn bl9798_a_a_sequence_knows_where_its_fingers_came_down_and_whether_the_pad_was_pressed() {
        let mut r = TouchpadRaw::new(0, 3000);
        // two fingers at the right edge
        touch(&mut r, 0, 10, 2900);
        touch(&mut r, 1, 11, 2850);
        assert_eq!(r.fingers(), 2);
        // they move: the start stays
        r.feed(EV_ABS, ABS_MT_SLOT, 0, Instant::now());
        r.feed(EV_ABS, ABS_MT_POSITION_X, 1200, Instant::now());
        touch(&mut r, 0, -1, 0);
        touch(&mut r, 1, -1, 0);
        let s = r.sequence();
        assert_eq!(s.max_fingers, 2);
        assert!(s.from_right_edge(0.1), "{s:?}");
        assert!(!s.clicked && s.ended.is_some());
        // the next sequence: three fingers in the middle, pressed down
        touch(&mut r, 0, 12, 1400);
        assert!(r.sequence().ended.is_none() && r.sequence().start_xs.len() == 1, "a new sequence starts afresh");
        touch(&mut r, 1, 13, 1500);
        touch(&mut r, 2, 14, 1600);
        r.feed(EV_KEY, BTN_LEFT, 1, Instant::now());
        for s in 0..3 {
            touch(&mut r, s, -1, 0);
        }
        let s = r.sequence();
        assert_eq!(s.max_fingers, 3);
        assert!(s.clicked && !s.from_right_edge(0.1));
    }
}
