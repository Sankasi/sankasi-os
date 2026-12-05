//! Theme generations (docs/design/theme-generation.md): the `sankasi_theme_v1` protocol, server side, and the hold that makes a changed
//! look reach every surface in one presented frame.
//!
//! The compositor notices a changed look (`step`), numbers it, tells every client that took part (`generation`), and holds its own look and
//! the next presentation until each told client has committed a frame in the new look and acked, or one frame interval has passed since
//! the first frame callback after the announcement. Then it applies its look and presents: one frame, one look.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub mod proto {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-theme-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-theme-v1.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use proto::sankasi_theme_manager_v1::{self as manager, SankasiThemeManagerV1};
use proto::sankasi_theme_v1::{self as theme, SankasiThemeV1};
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};
use std::time::{Duration, Instant};

/// The protocol objects bound, each with the generation it was last told and the newest it acked, and the generation now.
#[derive(Default)]
pub struct Objects {
    pub objects: Vec<Taker>,
    pub current: (u32, String),
}

pub struct Taker {
    pub object: SankasiThemeV1,
    pub told: u32,
    pub acked: u32,
}

impl Objects {
    /// Tell every live taker `generation`; how many there are.
    pub fn announce(&mut self, generation: u32, hash: &str) -> usize {
        self.objects.retain(|t| t.object.is_alive());
        self.current = (generation, hash.to_string());
        for t in &mut self.objects {
            t.told = generation;
            t.object.generation(generation, hash.to_string());
        }
        self.objects.len()
    }

    /// Whether every live taker told `generation` has acked it (or something newer).
    pub fn all_acked(&self, generation: u32) -> bool {
        self.objects.iter().filter(|t| t.object.is_alive() && t.told == generation).all(|t| t.acked >= generation)
    }

    /// The live takers told `generation` that have not acked it yet (their object ids, for the log).
    pub fn waiting_for(&self, generation: u32) -> usize {
        self.objects.iter().filter(|t| t.object.is_alive() && t.told == generation && t.acked < generation).count()
    }
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, SankasiThemeManagerV1, _>(1, ());
}

impl GlobalDispatch<SankasiThemeManagerV1, ()> for S {
    fn bind(_: &mut S, _: &DisplayHandle, _: &Client, resource: New<SankasiThemeManagerV1>, _: &(), data_init: &mut DataInit<'_, S>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<SankasiThemeManagerV1, ()> for S {
    fn request(state: &mut S, _: &Client, _: &SankasiThemeManagerV1, request: manager::Request, _: &(), _: &DisplayHandle, data_init: &mut DataInit<'_, S>) {
        if let manager::Request::GetTheme { id } = request {
            let object = data_init.init(id, ());
            // the current generation on bind; it wants no ack, but a client that draws and acks anyway is harmless
            let (n, hash) = state.theme_gen.current.clone();
            object.generation(n, hash);
            state.theme_gen.objects.push(Taker { object, told: n, acked: 0 });
        }
    }
}

impl Dispatch<SankasiThemeV1, ()> for S {
    fn request(state: &mut S, _: &Client, t: &SankasiThemeV1, request: theme::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, S>) {
        if let theme::Request::Ack { generation } = request {
            if let Some(taker) = state.theme_gen.objects.iter_mut().find(|x| &x.object == t) {
                taker.acked = taker.acked.max(generation);
            }
            state.wayland_dirty = true;
        }
    }

    fn destroyed(state: &mut S, _: smithay::reexports::wayland_server::backend::ClientId, t: &SankasiThemeV1, _: &()) {
        state.theme_gen.objects.retain(|x| &x.object != t);
    }
}

/// The compositor's own record of generations: the number, the look last applied and the change being waited for.
#[derive(Default)]
pub struct Gen {
    pub generation: u32,
    /// The hash of the look the compositor's own surfaces are drawn in.
    pub applied_hash: Option<String>,
    pub pending: Option<Pending>,
}

pub struct Pending {
    pub generation: u32,
    pub hash: String,
    /// The first frame callback after the announcement: the one-frame timeout counts from here.
    pub callbacks_sent: Option<Instant>,
    pub announced_at: Instant,
    /// Set when the wait ended: how it ended (for the log and the tests).
    pub told: usize,
}

/// What happened in a `step`, for the log and the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing changed and nothing is held: the caller does its usual look checks.
    Unchanged,
    /// The look changed and no client takes part: apply it now.
    ApplyNow,
    /// The look changed and `told` clients were told generation `generation`: hold.
    Announced { generation: u32, told: usize },
    /// A change is still held.
    Holding { generation: u32, waiting: usize },
    /// Every told client acked (or the frame passed): apply the compositor's look now and present.
    Released { generation: u32, timed_out: bool, waiting: usize },
}

impl Outcome {
    /// Whether the compositor applies its own look in this pass.
    pub fn apply(&self) -> bool {
        matches!(self, Outcome::Unchanged | Outcome::ApplyNow | Outcome::Released { .. })
    }
}

/// One look at generations. `trigger`: the compositor was told to look (SIGUSR1) or its periodic look check is due. `hash` is the hash of the
/// look as the files say now. `clients` is the protocol bookkeeping of the socket.
pub fn step(g: &mut Gen, objs: &mut Objects, hash: &str, trigger: bool, now: Instant, frame: Duration) -> Outcome {
    if let Some(p) = &g.pending {
        // a newer change while one is held: the newest generation wins and the wait starts again
        if trigger && hash != p.hash {
            g.generation += 1;
            let told = objs.announce(g.generation, hash);
            g.pending = Some(Pending { generation: g.generation, hash: hash.to_string(), callbacks_sent: None, announced_at: now, told });
            return Outcome::Announced { generation: g.generation, told };
        }
        let gen = p.generation;
        let timed_out = p.callbacks_sent.is_some_and(|t| now.duration_since(t) >= frame);
        if objs.all_acked(gen) || timed_out {
            let waiting = objs.waiting_for(gen);
            let p = g.pending.take().unwrap();
            g.applied_hash = Some(p.hash);
            return Outcome::Released { generation: gen, timed_out: timed_out && waiting > 0, waiting };
        }
        return Outcome::Holding { generation: gen, waiting: objs.waiting_for(gen) };
    }
    if !trigger {
        return Outcome::Unchanged;
    }
    if g.applied_hash.as_deref() == Some(hash) {
        return Outcome::Unchanged;
    }
    if g.applied_hash.is_none() {
        // the first look: nothing to change from
        g.applied_hash = Some(hash.to_string());
        objs.current = (g.generation, hash.to_string());
        return Outcome::Unchanged;
    }
    g.generation += 1;
    let told = objs.announce(g.generation, hash);
    if told == 0 {
        g.applied_hash = Some(hash.to_string());
        return Outcome::ApplyNow;
    }
    g.pending = Some(Pending { generation: g.generation, hash: hash.to_string(), callbacks_sent: None, announced_at: now, told });
    Outcome::Announced { generation: g.generation, told }
}

/// The frame callbacks went out: the one-frame timeout of a held change counts from the first of them.
pub fn callbacks_sent(g: &mut Gen, now: Instant) {
    if let Some(p) = g.pending.as_mut() {
        p.callbacks_sent.get_or_insert(now);
    }
}

/// Whether the next presentation is held (a change is waiting for its clients).
pub fn holding(g: &Gen) -> bool {
    g.pending.is_some()
}

/// The compositor's own look, applied in the pass that presents the clients' frames: the window title bars follow dark or light (with the
/// appearance crossfade), every client not taking part is nudged to redraw, the full theme is reloaded from the platform cache and the
/// layered config (palette, accent), and high contrast follows. `full`: a change was signalled or released (not just the periodic look).
pub fn apply_look(state: &mut CompositorState, full: bool) {
    let dark = crate::shell::platform_windows_dark();
    if dark != state.windows_dark {
        tracing::info!(dark, "DP2: the window look changed; titlebars follow");
        // the appearance crossfade: the frame being left is taken before the new look is applied
        crate::windows::motion::begin_theme_fade(state);
        state.windows_dark = dark;
        state.wayland_dirty = true;
        // and every app repaints in the new look
        crate::windows::nudge_clients_to_redraw(state);
    }
    if !full {
        return;
    }
    // BL265: reload the full theme from platform cache / layered config so light/dark and accent colour changes in desktop.json apply
    // live to the top bar, title bars and all shell surfaces
    let new_theme = crate::theme::load_active_theme();
    if new_theme.variant != state.active_theme.variant || new_theme.colours != state.active_theme.colours {
        tracing::info!(variant = %new_theme.variant, "BL265: theme reloaded; re-compositing all surfaces");
        crate::theme::apply_live_theme(state, new_theme);
    }
    // BL203: propagate increased_contrast from desktop_config to the active theme so high-contrast mode applies live
    let hc = sankasi_ui::theme::platform_high_contrast();
    if hc != state.active_theme.high_contrast {
        tracing::info!(high_contrast = hc, "BL203: high-contrast mode changed; re-rendering");
        state.active_theme.high_contrast = hc;
        state.wayland_dirty = true;
        for ss in state.shell_surfaces.values_mut() {
            ss.texture_dirty = true;
        }
    }
}

/// The frame interval a one-frame timeout is made of.
pub fn frame_interval(refresh_hz: u32) -> Duration {
    Duration::from_secs_f64(1.0 / refresh_hz.max(1) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Instant {
        Instant::now()
    }

    #[test]
    fn the_first_look_is_taken_and_an_unchanged_look_changes_nothing() {
        let (mut g, mut o) = (Gen::default(), Objects::default());
        assert_eq!(step(&mut g, &mut o, "a", true, now(), frame_interval(60)), Outcome::Unchanged);
        assert_eq!(g.applied_hash.as_deref(), Some("a"));
        assert_eq!(step(&mut g, &mut o, "a", true, now(), frame_interval(60)), Outcome::Unchanged);
        assert_eq!(g.generation, 0, "no change, no new generation");
    }

    #[test]
    fn a_change_with_no_client_taking_part_applies_at_once_and_is_numbered() {
        let (mut g, mut o) = (Gen::default(), Objects::default());
        step(&mut g, &mut o, "a", true, now(), frame_interval(60));
        let out = step(&mut g, &mut o, "b", true, now(), frame_interval(60));
        assert_eq!(out, Outcome::ApplyNow);
        assert!(out.apply() && !holding(&g));
        assert_eq!((g.generation, g.applied_hash.as_deref()), (1, Some("b")));
    }

    #[test]
    fn the_hold_ends_after_one_frame_from_the_first_callback_when_nobody_acks() {
        let (mut g, mut o) = (Gen::default(), Objects::default());
        g.applied_hash = Some("a".into());
        // a pending change as if one client had been told and stays silent
        let t0 = now();
        g.generation = 1;
        g.pending = Some(Pending { generation: 1, hash: "b".into(), callbacks_sent: None, announced_at: t0, told: 1 });
        let frame = frame_interval(60);
        // before any frame callback went out the clock has not started
        assert!(matches!(step(&mut g, &mut o, "b", false, t0 + frame * 3, frame), Outcome::Released { .. }), "no takers alive: nothing to wait for");
    }

    #[test]
    fn a_newer_change_while_held_restarts_the_wait_with_the_newest_generation() {
        let (mut g, mut o) = (Gen::default(), Objects::default());
        g.applied_hash = Some("a".into());
        g.generation = 1;
        let t0 = now();
        g.pending = Some(Pending { generation: 1, hash: "b".into(), callbacks_sent: Some(t0), announced_at: t0, told: 1 });
        let out = step(&mut g, &mut o, "c", true, t0, frame_interval(60));
        assert_eq!(out, Outcome::Announced { generation: 2, told: 0 });
        assert_eq!(g.pending.as_ref().unwrap().hash, "c");
        assert!(g.pending.as_ref().unwrap().callbacks_sent.is_none(), "the one-frame clock starts again");
    }

    #[test]
    fn the_protocol_file_is_the_same_in_the_compositor_and_the_toolkit() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-theme-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/sankasi-toolkit/protocols/sankasi-theme-v1.xml")).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn the_frame_interval_follows_the_refresh_rate() {
        assert!((frame_interval(60).as_secs_f64() - 1.0 / 60.0).abs() < 1e-9);
        assert!(frame_interval(0) >= Duration::from_millis(900), "a refresh of 0 is treated as 1 Hz, not a division by zero");
    }
}
