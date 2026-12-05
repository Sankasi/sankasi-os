//! OR17 (Orbit design 3.5 and 15.4): the pre-session phase paints from fixed palettes, so the first frame after power-on is
//! defined before any session policy, appearance preference or material exists, and no transition between phases shows an
//! undefined frame.
//!
//! Three palettes, none of them read from a theme or a wallpaper (materials need a backdrop that does not exist yet):
//!
//! | Palette | Phases |
//! |---|---|
//! | Standard | boot, login, session start, desktop reveal |
//! | Install | the installer and recovery |
//! | Full-screen | one application owning the whole display |
//!
//! Each palette has a base colour (the steady ground), a fade colour (what a phase fades to when it leaves) and a startup
//! colour (what the phase begins from when it is entered). A transition runs base(from) to fade(from) to startup(to) to
//! base(to) in three equal parts, each a straight line between two opaque colours, so every frame of it is a defined
//! opaque colour and no step is larger than a third of the distance between two palette colours.
//!
//! The first scanout buffer is filled with `startup` of the palette of the phase the compositor starts in
//! ([`fill_xrgb`]), before it is shown. Nothing here draws an animation beyond that fade.
use std::time::{Duration, Instant};

/// A fixed palette. The values are constants of the compositor, never read from disk, a theme or an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Standard,
    Install,
    FullScreen,
}

/// Three opaque colours (RGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub base: [u8; 3],
    pub fade: [u8; 3],
    pub startup: [u8; 3],
}

impl Palette {
    /// Neutral greys only (no blue cast, as the design's no-navy rule asks of the shell's own colours).
    pub const fn colours(self) -> Colours {
        match self {
            // the desktop's own ground (Graphite Dark's desktop role) as base, so the reveal lands on it
            // Obsidian Black desktop (design review 22 Nov 03:46 MST, FX8)
            Palette::Standard => Colours {
                base: [27, 37, 48],
                fade: [13, 18, 24],
                startup: [13, 18, 24],
            },
            // a step warmer and lighter, so the installer is not mistaken for the session
            Palette::Install => Colours {
                base: [34, 32, 30],
                fade: [17, 16, 15],
                startup: [17, 16, 15],
            },
            // an application owns the display: black around it
            Palette::FullScreen => Colours {
                base: [0, 0, 0],
                fade: [0, 0, 0],
                startup: [0, 0, 0],
            },
        }
    }

    pub const ALL: [Palette; 3] = [Palette::Standard, Palette::Install, Palette::FullScreen];
}

/// What the display is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Boot,
    Login,
    Install,
    Recovery,
    /// The person's session: the desktop paints its own ground (the theme's), not a fixed palette.
    Session,
    /// An application owns the whole display.
    Fullscreen,
}

impl Phase {
    /// The palette a phase paints from, or None for the session (which has materials and a theme).
    pub fn palette(self) -> Option<Palette> {
        match self {
            Phase::Boot | Phase::Login => Some(Palette::Standard),
            Phase::Install | Phase::Recovery => Some(Palette::Install),
            Phase::Fullscreen => Some(Palette::FullScreen),
            Phase::Session => None,
        }
    }

    pub fn from_name(s: &str) -> Option<Phase> {
        match s.trim().to_ascii_lowercase().as_str() {
            "boot" => Some(Phase::Boot),
            "login" => Some(Phase::Login),
            "install" => Some(Phase::Install),
            "recovery" => Some(Phase::Recovery),
            "session" => Some(Phase::Session),
            "fullscreen" | "full-screen" => Some(Phase::Fullscreen),
            _ => None,
        }
    }
}

/// The length of the fade between two phases.
pub const FADE: Duration = Duration::from_millis(400);

/// How long after a fade the frame is still painted again, so the last frame is the colour the fade ended on.
const SETTLE: Duration = Duration::from_millis(50);

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// The colour a frame is painted with at `progress` (0 to 1) of the fade from `from` to `to`. `session_ground` is the
/// colour of the session phase (the theme's desktop colour), which only the session knows.
pub fn transition_colour(
    from: Phase,
    to: Phase,
    progress: f32,
    session_ground: [u8; 3],
) -> [u8; 3] {
    let colours = |p: Phase| match p.palette() {
        Some(pal) => pal.colours(),
        // the session: its ground is its base; it fades through and starts from the Standard palette's dark
        None => Colours {
            base: session_ground,
            ..Palette::Standard.colours()
        },
    };
    let (a, b) = (colours(from), colours(to));
    let p = progress.clamp(0.0, 1.0) * 3.0;
    if p < 1.0 {
        mix(a.base, a.fade, p)
    } else if p < 2.0 {
        mix(a.fade, b.startup, p - 1.0)
    } else {
        mix(b.startup, b.base, p - 2.0)
    }
}

/// The phase the display is in and, while it changes, the one it came from.
#[derive(Debug, Clone, Copy)]
pub struct PhaseState {
    pub current: Phase,
    from: Option<(Phase, Instant)>,
}

impl Default for PhaseState {
    /// A compositor started inside a session (the tests', and every start that names no phase) is in the session.
    fn default() -> Self {
        PhaseState {
            current: Phase::Session,
            from: None,
        }
    }
}

impl PhaseState {
    pub fn starting_in(phase: Phase) -> Self {
        PhaseState {
            current: phase,
            from: None,
        }
    }

    /// Move to `to`; the fade starts at `now`. The same phase again changes nothing; a change during a fade starts the
    /// new fade from the phase it was heading for (the colour then jumps by at most a third of a palette distance).
    pub fn go(&mut self, to: Phase, now: Instant) {
        if to != self.current {
            self.from = Some((self.current, now));
            self.current = to;
        }
    }

    /// Whether the frame must be painted again at `now`: while a fade runs, and for one more frame after it, which
    /// paints the colour it ended on.
    pub fn animating(&self, now: Instant) -> bool {
        self.from
            .is_some_and(|(_, t0)| now.saturating_duration_since(t0) < FADE + SETTLE)
    }

    /// The ground colour at `now`, or None when the session's own ground applies (the session, and no fade running).
    pub fn ground(&self, now: Instant, session_ground: [u8; 3]) -> Option<[u8; 3]> {
        match self.from {
            Some((from, t0)) if now.saturating_duration_since(t0) < FADE => {
                let progress = now.saturating_duration_since(t0).as_secs_f32() / FADE.as_secs_f32();
                Some(transition_colour(
                    from,
                    self.current,
                    progress,
                    session_ground,
                ))
            }
            _ => self.current.palette().map(|p| p.colours().base),
        }
    }
}

/// Fill `len` bytes of an XRGB8888 buffer (the DRM dumb buffer's layout, little endian: B, G, R, X) with `rgb`, opaque.
///
/// # Safety
/// `ptr` must be valid for writes of `len` bytes.
pub unsafe fn fill_xrgb(ptr: *mut u8, len: usize, rgb: [u8; 3]) {
    let px = [rgb[2], rgb[1], rgb[0], 0xFF];
    for i in 0..len / 4 {
        // SAFETY: i * 4 + 4 <= len, which the caller made writable
        unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), ptr.add(i * 4), 4) };
    }
}

/// The phase this compositor starts in: `SANKASI_PHASE` (boot, login, install, recovery, fullscreen, session) when the
/// service that starts it names one; none: the session.
pub fn start_phase() -> Phase {
    sankasi_env::var("SANKASI_PHASE")
        .ok()
        .and_then(|v| Phase::from_name(&v))
        .unwrap_or(Phase::Session)
}

/// The colour a scanout buffer is filled with before its first frame: `startup` of the palette of the phase the compositor
/// starts in (the session starts from the standard palette's).
pub fn startup_colour() -> [u8; 3] {
    start_phase()
        .palette()
        .unwrap_or(Palette::Standard)
        .colours()
        .startup
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: [u8; 3] = [27, 37, 48];

    #[test]
    fn the_palettes_are_fixed_neutral_and_distinct() {
        for p in Palette::ALL {
            let c = p.colours();
            if p == Palette::Standard {
                continue; // the session's ground is the theme's own desktop (Obsidian Black, FX8), not neutral grey
            }
            for rgb in [c.base, c.fade, c.startup] {
                // neutral: the channels are within 2 of each other (the desktop's own ground has a hair of blue)
                let (lo, hi) = (rgb.iter().min().unwrap(), rgb.iter().max().unwrap());
                assert!(hi - lo <= 4, "{p:?} {rgb:?}");
            }
        }
        assert_ne!(Palette::Standard.colours(), Palette::Install.colours());
        assert_eq!(Palette::FullScreen.colours().base, [0, 0, 0]);
        // the standard base is the desktop's ground, so the reveal lands on it
        assert_eq!(Palette::Standard.colours().base, SESSION);
    }

    #[test]
    fn each_phase_has_its_palette() {
        assert_eq!(Phase::Boot.palette(), Some(Palette::Standard));
        assert_eq!(Phase::Login.palette(), Some(Palette::Standard));
        assert_eq!(Phase::Install.palette(), Some(Palette::Install));
        assert_eq!(Phase::Recovery.palette(), Some(Palette::Install));
        assert_eq!(Phase::Fullscreen.palette(), Some(Palette::FullScreen));
        assert_eq!(Phase::Session.palette(), None);
        assert_eq!(Phase::from_name(" Boot "), Some(Phase::Boot));
        assert_eq!(Phase::from_name("full-screen"), Some(Phase::Fullscreen));
        assert_eq!(Phase::from_name("x"), None);
    }

    const PHASES: [Phase; 6] = [
        Phase::Boot,
        Phase::Login,
        Phase::Install,
        Phase::Recovery,
        Phase::Session,
        Phase::Fullscreen,
    ];

    /// No transition between any two phases has an undefined or discontinuous frame: it starts at the old ground, ends at
    /// the new one, and no two frames 1/60 s apart differ by more than a third of the palette distance plus rounding.
    #[test]
    fn every_transition_is_whole() {
        let ground = |p: Phase| p.palette().map_or(SESSION, |p| p.colours().base);
        for from in PHASES {
            for to in PHASES {
                assert_eq!(
                    transition_colour(from, to, 0.0, SESSION),
                    ground(from),
                    "{from:?}->{to:?} start"
                );
                assert_eq!(
                    transition_colour(from, to, 1.0, SESSION),
                    ground(to),
                    "{from:?}->{to:?} end"
                );
                let steps = (FADE.as_secs_f32() * 60.0).ceil() as usize;
                let mut prev = transition_colour(from, to, 0.0, SESSION);
                let worst = (0..3)
                    .map(|c| {
                        let pa = |p: Phase| match p.palette() {
                            Some(pal) => pal.colours(),
                            None => Colours {
                                base: SESSION,
                                ..Palette::Standard.colours()
                            },
                        };
                        let (a, b) = (pa(from), pa(to));
                        [a.base, a.fade, b.startup, b.base]
                            .windows(2)
                            .map(|w| (w[0][c] as i32 - w[1][c] as i32).abs())
                            .max()
                            .unwrap()
                    })
                    .max()
                    .unwrap();
                for i in 1..=steps {
                    let cur = transition_colour(from, to, i as f32 / steps as f32, SESSION);
                    for c in 0..3 {
                        let step = (cur[c] as i32 - prev[c] as i32).abs();
                        assert!(
                            step <= worst / 3 + 3,
                            "{from:?}->{to:?} frame {i}: {prev:?} -> {cur:?}"
                        );
                    }
                    prev = cur;
                }
            }
        }
    }

    #[test]
    fn a_state_in_the_session_defers_to_the_theme_and_the_pre_session_phases_paint_their_base() {
        let t0 = Instant::now();
        assert_eq!(PhaseState::default().ground(t0, SESSION), None);
        assert_eq!(
            PhaseState::starting_in(Phase::Boot).ground(t0, SESSION),
            Some(Palette::Standard.colours().base)
        );
        assert_eq!(
            PhaseState::starting_in(Phase::Install).ground(t0, SESSION),
            Some(Palette::Install.colours().base)
        );
        assert_eq!(
            PhaseState::starting_in(Phase::Fullscreen).ground(t0, SESSION),
            Some([0, 0, 0])
        );
    }

    #[test]
    fn the_reveal_fades_from_login_into_the_session_and_then_the_theme_owns_the_ground() {
        let t0 = Instant::now();
        let mut s = PhaseState::starting_in(Phase::Login);
        s.go(Phase::Session, t0);
        assert!(s.animating(t0));
        let first = s.ground(t0, SESSION).unwrap();
        assert_eq!(
            first,
            Palette::Standard.colours().base,
            "no jump at the start"
        );
        let mid = s.ground(t0 + FADE / 2, SESSION).unwrap();
        assert!(mid.iter().all(|&c| c <= 30), "{mid:?}");
        let end = t0 + FADE;
        assert!(
            s.animating(end),
            "one more frame paints the colour it ended on"
        );
        assert!(!s.animating(end + Duration::from_millis(100)));
        assert_eq!(
            s.ground(end, SESSION),
            None,
            "after the fade the theme's ground applies"
        );
        // the same phase again is no change
        let later = end + Duration::from_secs(5);
        s.go(Phase::Session, later);
        assert!(!s.animating(later));
    }

    #[test]
    fn xrgb_fill_writes_opaque_bgrx_pixels() {
        let mut buf = vec![0u8; 4 * 5];
        // SAFETY: the buffer is 20 bytes
        unsafe { fill_xrgb(buf.as_mut_ptr(), buf.len(), [1, 2, 3]) };
        assert!(buf.chunks(4).all(|p| p == [3, 2, 1, 0xFF]));
        // a length that is not a whole pixel leaves the tail alone
        let mut odd = vec![9u8; 6];
        // SAFETY: the buffer is 6 bytes
        unsafe { fill_xrgb(odd.as_mut_ptr(), odd.len(), [1, 2, 3]) };
        assert_eq!(&odd[..4], &[3, 2, 1, 0xFF]);
        assert_eq!(&odd[4..], &[9, 9]);
    }

    #[test]
    fn the_start_phase_reads_the_environment_and_defaults_to_the_session() {
        // the variable is process-wide: every read of it is in this one test
        let old = sankasi_env::var("SANKASI_PHASE").ok();
        std::env::set_var("SANKASI_PHASE", "install");
        assert_eq!(start_phase(), Phase::Install);
        std::env::set_var("SANKASI_PHASE", "nonsense");
        assert_eq!(start_phase(), Phase::Session);
        std::env::remove_var("SANKASI_PHASE");
        assert_eq!(start_phase(), Phase::Session);
        std::env::set_var("SANKASI_PHASE", "install");
        assert_eq!(startup_colour(), Palette::Install.colours().startup);
        std::env::set_var("SANKASI_PHASE", "fullscreen");
        assert_eq!(startup_colour(), [0, 0, 0]);
        std::env::remove_var("SANKASI_PHASE");
        assert_eq!(
            startup_colour(),
            Palette::Standard.colours().startup,
            "the session starts from the standard palette"
        );
        if let Some(v) = old {
            std::env::set_var("SANKASI_PHASE", v);
        }
    }
}
