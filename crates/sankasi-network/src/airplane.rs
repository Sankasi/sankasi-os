//! BL2562: Airplane Mode over rfkill.
//!
//! Enabling soft-blocks Wi-Fi, Bluetooth and cellular together and remembers which of them were on; disabling lifts the block of exactly
//! those, so a radio that was off before stays off. The kernel interface is `/dev/rfkill`: a read lists the devices as 8-byte events, a write
//! of `RFKILL_OP_CHANGE_ALL` blocks or unblocks every device of a type. NetworkManager and BlueZ follow rfkill themselves: Wi-Fi reconnects
//! to its saved network and Bluetooth reconnects its paired devices when the block is lifted.
use std::{
    collections::BTreeMap,
    fs, io,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The most the toggle may take before it gives up (the spinner shows for at most this long).
pub const TOGGLE_DEADLINE: Duration = Duration::from_secs(2);
/// Size of the airplane switch: 36 x 20 logical pixels (look-and-feel 2.4).
pub const SWITCH_SIZE_PX: (u32, u32) = (36, 20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Radio {
    Wifi,
    Bluetooth,
    Cellular,
}

impl Radio {
    pub const ALL: [Radio; 3] = [Radio::Wifi, Radio::Bluetooth, Radio::Cellular];
    pub fn key(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Cellular => "cellular",
        }
    }
    /// The rfkill type number: WLAN 1, BLUETOOTH 2, WWAN 5.
    pub fn rfkill_type(self) -> u8 {
        match self {
            Self::Wifi => 1,
            Self::Bluetooth => 2,
            Self::Cellular => 5,
        }
    }
    pub fn from_rfkill_type(t: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.rfkill_type() == t)
    }
}

/// What the machine has of one radio: no device at all, or devices that are all soft-blocked or not (and any hard-blocked by a switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadioState {
    pub present: bool,
    pub soft_blocked: bool,
    pub hard_blocked: bool,
}

pub trait RadioBackend {
    fn state(&mut self, radio: Radio) -> io::Result<RadioState>;
    fn set_soft_blocked(&mut self, radio: Radio, blocked: bool) -> io::Result<()>;
}

/// One `struct rfkill_event` of the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub idx: u32,
    pub kind: u8,
    pub op: u8,
    pub soft: u8,
    pub hard: u8,
}

pub const OP_ADD: u8 = 0;
pub const OP_CHANGE_ALL: u8 = 3;
pub const EVENT_SIZE: usize = 8;

impl Event {
    pub fn decode(b: &[u8]) -> Option<Event> {
        if b.len() < EVENT_SIZE {
            return None;
        }
        Some(Event { idx: u32::from_le_bytes(b[0..4].try_into().ok()?), kind: b[4], op: b[5], soft: b[6], hard: b[7] })
    }
    pub fn encode(&self) -> [u8; EVENT_SIZE] {
        let mut out = [0u8; EVENT_SIZE];
        out[0..4].copy_from_slice(&self.idx.to_le_bytes());
        out[4] = self.kind;
        out[5] = self.op;
        out[6] = self.soft;
        out[7] = self.hard;
        out
    }
}

/// The states of the devices in a list of events (the ADD events the kernel sends when the device is opened).
pub fn states_from_events(events: &[Event]) -> BTreeMap<Radio, RadioState> {
    let mut out: BTreeMap<Radio, RadioState> = BTreeMap::new();
    for e in events.iter().filter(|e| e.op == OP_ADD) {
        let Some(radio) = Radio::from_rfkill_type(e.kind) else { continue };
        let s = out.entry(radio).or_insert(RadioState { present: true, soft_blocked: true, hard_blocked: false });
        s.soft_blocked &= e.soft != 0;
        s.hard_blocked |= e.hard != 0;
    }
    out
}

/// `/dev/rfkill` (or a stand-in path).
pub struct RfkillDevice {
    path: PathBuf,
}

impl RfkillDevice {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    /// `/dev/rfkill`, or the path in `SANKASI_RFKILL_DEVICE` (a test's stand-in).
    pub fn system() -> Self {
        Self::new(std::env::var_os("SANKASI_RFKILL_DEVICE").filter(|v| !v.is_empty()).unwrap_or_else(|| "/dev/rfkill".into()))
    }
    fn read_events(&self) -> io::Result<Vec<Event>> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&self.path)?;
        let mut events = Vec::new();
        let mut buf = [0u8; EVENT_SIZE];
        loop {
            match file.read(&mut buf) {
                Ok(n) if n >= EVENT_SIZE => events.extend(Event::decode(&buf)),
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok(events)
    }
}

impl RadioBackend for RfkillDevice {
    fn state(&mut self, radio: Radio) -> io::Result<RadioState> {
        Ok(states_from_events(&self.read_events()?)
            .remove(&radio)
            .unwrap_or(RadioState { present: false, soft_blocked: false, hard_blocked: false }))
    }
    fn set_soft_blocked(&mut self, radio: Radio, blocked: bool) -> io::Result<()> {
        if fs::metadata(&self.path)?.is_file() {
            // a stand-in file (the tests'): apply the change to its device list the way the kernel applies CHANGE_ALL to its devices
            let mut bytes = fs::read(&self.path)?;
            for e in bytes.as_chunks_mut::<{ EVENT_SIZE }>().0.iter_mut().filter(|e| e[4] == radio.rfkill_type() && e[5] == OP_ADD) {
                e[6] = blocked as u8;
            }
            return fs::write(&self.path, bytes);
        }
        let event = Event { idx: 0, kind: radio.rfkill_type(), op: OP_CHANGE_ALL, soft: blocked as u8, hard: 0 };
        let mut file = fs::OpenOptions::new().write(true).open(&self.path)?;
        file.write_all(&event.encode())
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The radios did not reach the wanted state in [`TOGGLE_DEADLINE`].
    Timeout,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Where the session remembers the radios' states: `$XDG_STATE_HOME/sankasi/airplane.json`, else `~/.local/state/sankasi/airplane.json`
/// (`SANKASI_AIRPLANE_STATE` overrides it, for tests).
pub fn default_state_file() -> PathBuf {
    if let Some(p) = std::env::var_os("SANKASI_AIRPLANE_STATE").filter(|v| !v.is_empty()) {
        return p.into();
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| "/tmp".into());
    base.join("sankasi/airplane.json")
}

/// Turns Airplane Mode on or off on this machine (the system rfkill device and the session's memory file).
pub fn toggle_system(on: bool) -> Result<(), String> {
    let air = Airplane::system();
    let mut dev = RfkillDevice::system();
    (if on { air.enable(&mut dev) } else { air.disable(&mut dev) }).map_err(|e| format!("{e:?}"))
}

/// Airplane Mode with its memory of the radios' previous states in `state_file` (so it survives a restart of the session).
pub struct Airplane {
    state_file: PathBuf,
}

impl Airplane {
    pub fn new(state_file: impl Into<PathBuf>) -> Self {
        Self { state_file: state_file.into() }
    }
    /// The one of this session ([`default_state_file`]).
    pub fn system() -> Self {
        Self::new(default_state_file())
    }

    /// Airplane Mode is on while its memory exists.
    pub fn is_on(&self) -> bool {
        self.state_file.is_file()
    }

    fn remembered(&self) -> BTreeMap<Radio, bool> {
        let text = fs::read_to_string(&self.state_file).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        Radio::ALL.into_iter().filter_map(|r| v.get(r.key()).and_then(|b| b.as_bool()).map(|b| (r, b))).collect()
    }

    fn wait_for<B: RadioBackend>(backend: &mut B, wanted: &[(Radio, bool)]) -> Result<(), Error> {
        let start = Instant::now();
        loop {
            let mut done = true;
            for (r, blocked) in wanted {
                if backend.state(*r)?.soft_blocked != *blocked {
                    done = false;
                }
            }
            if done {
                return Ok(());
            }
            if start.elapsed() >= TOGGLE_DEADLINE {
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Blocks every radio the machine has. If any step fails, the ones already changed are put back and nothing is remembered.
    pub fn enable<B: RadioBackend>(&self, backend: &mut B) -> Result<(), Error> {
        if self.is_on() {
            return Ok(());
        }
        let mut before = BTreeMap::new();
        for r in Radio::ALL {
            let s = backend.state(r)?;
            if s.present {
                before.insert(r, s.soft_blocked);
            }
        }
        // Remember first: a crash between the blocks and the memory must not lose which radios were on.
        let json: serde_json::Map<String, serde_json::Value> = before.iter().map(|(r, b)| (r.key().to_string(), (*b).into())).collect();
        write_atomic(&self.state_file, &serde_json::Value::Object(json).to_string())?;
        let mut changed = Vec::new();
        let result = (|| -> Result<(), Error> {
            for (r, was_blocked) in &before {
                if !was_blocked {
                    backend.set_soft_blocked(*r, true)?;
                    changed.push(*r);
                }
            }
            let wanted: Vec<_> = before.keys().map(|r| (*r, true)).collect();
            Self::wait_for(backend, &wanted)
        })();
        if result.is_err() {
            for r in changed {
                let _ = backend.set_soft_blocked(r, false);
            }
            let _ = fs::remove_file(&self.state_file);
        }
        result
    }

    /// Lifts the block of the radios that were on when Airplane Mode was enabled; the others stay as they were.
    pub fn disable<B: RadioBackend>(&self, backend: &mut B) -> Result<(), Error> {
        if !self.is_on() {
            return Ok(());
        }
        let remembered = self.remembered();
        let mut wanted = Vec::new();
        let mut first_error = None;
        for (r, was_blocked) in &remembered {
            if !was_blocked {
                match backend.set_soft_blocked(*r, false) {
                    Ok(()) => wanted.push((*r, false)),
                    Err(e) => first_error = first_error.or(Some(Error::Io(e))),
                }
            }
        }
        if let Some(e) = first_error {
            return Err(e); // the memory stays: a retry restores the rest
        }
        Self::wait_for(backend, &wanted)?;
        fs::remove_file(&self.state_file)?;
        Ok(())
    }

    /// The top bar shows the airplane icon when every radio the machine has is blocked (and there is at least one).
    pub fn combined_on<B: RadioBackend>(backend: &mut B) -> io::Result<bool> {
        let mut any = false;
        for r in Radio::ALL {
            let s = backend.state(r)?;
            if s.present {
                any = true;
                if !s.soft_blocked && !s.hard_blocked {
                    return Ok(false);
                }
            }
        }
        Ok(any)
    }
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine with these radios; `fail_on` makes the write for one radio fail.
    #[derive(Default)]
    struct Fake {
        radios: BTreeMap<Radio, RadioState>,
        fail_on: Option<Radio>,
        writes: Vec<(Radio, bool)>,
    }
    impl Fake {
        fn with(list: &[(Radio, bool)]) -> Self {
            let radios = list
                .iter()
                .map(|(r, blocked)| (*r, RadioState { present: true, soft_blocked: *blocked, hard_blocked: false }))
                .collect();
            Self { radios, ..Default::default() }
        }
        fn blocked(&self, r: Radio) -> bool {
            self.radios[&r].soft_blocked
        }
    }
    impl RadioBackend for Fake {
        fn state(&mut self, r: Radio) -> io::Result<RadioState> {
            Ok(self.radios.get(&r).copied().unwrap_or(RadioState { present: false, soft_blocked: false, hard_blocked: false }))
        }
        fn set_soft_blocked(&mut self, r: Radio, blocked: bool) -> io::Result<()> {
            if self.fail_on == Some(r) {
                return Err(io::Error::other("injected"));
            }
            self.writes.push((r, blocked));
            self.radios.get_mut(&r).unwrap().soft_blocked = blocked;
            Ok(())
        }
    }

    #[test]
    fn bl2562_events_round_trip_and_rfkill_types_map() {
        let e = Event { idx: 7, kind: 2, op: OP_CHANGE_ALL, soft: 1, hard: 0 };
        assert_eq!(Event::decode(&e.encode()), Some(e));
        assert_eq!(Event::decode(&[0; 7]), None);
        assert_eq!(Radio::ALL.map(Radio::rfkill_type), [1, 2, 5]);
        assert_eq!(Radio::from_rfkill_type(5), Some(Radio::Cellular));
        assert_eq!(Radio::from_rfkill_type(3), None, "UWB is not one of the three");
        assert_eq!(SWITCH_SIZE_PX, (36, 20));
    }

    #[test]
    fn bl2562_states_come_from_the_add_events_of_the_kernel() {
        let ev = |idx, kind, op, soft, hard| Event { idx, kind, op, soft, hard };
        let s = states_from_events(&[ev(0, 1, OP_ADD, 0, 0), ev(1, 2, OP_ADD, 1, 0), ev(2, 2, OP_ADD, 0, 0), ev(3, 1, 1, 1, 0), ev(4, 4, OP_ADD, 0, 0)]);
        assert!(!s[&Radio::Wifi].soft_blocked);
        assert!(!s[&Radio::Bluetooth].soft_blocked, "one unblocked Bluetooth device means the radio is on");
        assert!(!s.contains_key(&Radio::Cellular) && s.len() == 2, "a DEL event and other types are ignored");
    }

    #[test]
    fn bl2562_enabling_blocks_wifi_and_bluetooth_and_disabling_restores_each() {
        let dir = tempfile::tempdir().unwrap();
        let air = Airplane::new(dir.path().join("airplane.json"));
        let mut m = Fake::with(&[(Radio::Wifi, false), (Radio::Bluetooth, false), (Radio::Cellular, true)]);
        air.enable(&mut m).unwrap();
        assert!(air.is_on());
        assert!(Radio::ALL.iter().all(|r| m.blocked(*r)));
        assert!(Airplane::combined_on(&mut m).unwrap());
        assert_eq!(m.writes.len(), 2, "the cellular radio was off already and is not written");
        air.disable(&mut m).unwrap();
        assert!(!air.is_on());
        assert!(!m.blocked(Radio::Wifi) && !m.blocked(Radio::Bluetooth));
        assert!(m.blocked(Radio::Cellular), "a radio that was off before stays off");
        assert!(!Airplane::combined_on(&mut m).unwrap());
    }

    #[test]
    fn bl2562_a_radio_the_user_turned_off_before_stays_off_after() {
        let dir = tempfile::tempdir().unwrap();
        let air = Airplane::new(dir.path().join("a.json"));
        let mut m = Fake::with(&[(Radio::Wifi, false), (Radio::Bluetooth, true)]);
        air.enable(&mut m).unwrap();
        air.disable(&mut m).unwrap();
        assert!(!m.blocked(Radio::Wifi));
        assert!(m.blocked(Radio::Bluetooth));
    }

    #[test]
    fn bl2562_a_failed_block_puts_back_what_was_changed_and_remembers_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let air = Airplane::new(dir.path().join("a.json"));
        let mut m = Fake::with(&[(Radio::Wifi, false), (Radio::Bluetooth, false)]);
        m.fail_on = Some(Radio::Bluetooth);
        assert!(matches!(air.enable(&mut m), Err(Error::Io(_))));
        assert!(!air.is_on(), "no memory: the mode is not on");
        assert!(!m.blocked(Radio::Wifi), "the Wi-Fi block was rolled back: the change is all or nothing");
    }

    #[test]
    fn bl2562_the_memory_survives_a_new_airplane_value_and_enable_twice_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub/a.json");
        let mut m = Fake::with(&[(Radio::Wifi, false)]);
        Airplane::new(&file).enable(&mut m).unwrap();
        let again = Airplane::new(&file);
        assert!(again.is_on());
        again.enable(&mut m).unwrap();
        assert_eq!(m.writes.len(), 1, "enabling again must not overwrite the memory with the blocked state");
        again.disable(&mut m).unwrap();
        assert!(!m.blocked(Radio::Wifi));
        again.disable(&mut m).unwrap();
    }

    #[test]
    fn bl2562_a_machine_without_radios_is_never_on_and_a_failed_unblock_keeps_the_memory() {
        let dir = tempfile::tempdir().unwrap();
        let mut none = Fake::default();
        assert!(!Airplane::combined_on(&mut none).unwrap());
        let air = Airplane::new(dir.path().join("a.json"));
        let mut m = Fake::with(&[(Radio::Wifi, false)]);
        air.enable(&mut m).unwrap();
        m.fail_on = Some(Radio::Wifi);
        assert!(air.disable(&mut m).is_err());
        assert!(air.is_on(), "a retry can still restore");
        m.fail_on = None;
        air.disable(&mut m).unwrap();
        assert!(!m.blocked(Radio::Wifi));
    }

    #[test]
    fn bl2562_the_device_decodes_what_the_kernel_lists_and_writes_change_all_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rfkill");
        let list = [Event { idx: 0, kind: 1, op: OP_ADD, soft: 0, hard: 0 }, Event { idx: 1, kind: 2, op: OP_ADD, soft: 1, hard: 0 }];
        let bytes: Vec<u8> = list.iter().flat_map(|e| e.encode()).collect();
        fs::write(&path, &bytes).unwrap();
        let mut dev = RfkillDevice::new(&path);
        assert!(!dev.state(Radio::Wifi).unwrap().soft_blocked);
        assert!(dev.state(Radio::Bluetooth).unwrap().soft_blocked);
        assert!(!dev.state(Radio::Cellular).unwrap().present);
        // a regular file is a stand-in: a change blocks every device of the type in its list, as the kernel's CHANGE_ALL does
        dev.set_soft_blocked(Radio::Wifi, true).unwrap();
        assert!(dev.state(Radio::Wifi).unwrap().soft_blocked);
        assert!(dev.state(Radio::Bluetooth).unwrap().soft_blocked, "Bluetooth was blocked before and is untouched");
        dev.set_soft_blocked(Radio::Bluetooth, false).unwrap();
        assert!(!dev.state(Radio::Bluetooth).unwrap().soft_blocked && dev.state(Radio::Wifi).unwrap().soft_blocked);
        // the event the kernel's device is written
        assert_eq!(Event { idx: 0, kind: 1, op: OP_CHANGE_ALL, soft: 1, hard: 0 }.encode(), [0, 0, 0, 0, 1, 3, 1, 0]);
    }
}
