//! The Wayland side: one layer-shell Bottom surface per output (anchored on all four edges, so it is the desktop under every
//! window and below the top bar and dock), each with its own [`Desktop`] model and its own layout file, pointer and keyboard
//! input into the surface that has the focus, shm frames of what [`Painter`] draws, and the data-device drag a sheaf card or a
//! Ctrl-dragged icon starts.

use crate::model::{Button, Desktop, Effect};
use crate::paint::{to_argb8888, Painter};
use crate::shell::sheaf_tablet::Canvas;
use anyhow::{Context, Result};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, LoopHandle};
use calloop_wayland_source::WaylandSource;
use sankasi_desktop_actions::sheaf::input::{DropOutcome, ItemDragPayload};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
    shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    shell::WaylandSurface,
    shm::{slot::{Buffer, SlotPool}, Shm, ShmHandler},
    subcompositor::SubcompositorState,
    delegate_subcompositor,
};
use sankasi_toolkit::transition::proto::{sankasi_transition_manager_v1::SankasiTransitionManagerV1, sankasi_transition_v1::{self, SankasiTransitionV1}};
use std::io::Write;
use std::time::{Duration, Instant};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_subsurface, wl_surface},
    Connection, Dispatch, Proxy, QueueHandle,
};

/// The private type only the desktop's own icon drags offer: a drop of it on a desktop surface is a move of the tile.
pub const ICON_MIME: &str = "application/x-sankasi-desktop-icon";
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const IDLE_TICK: Duration = Duration::from_millis(250);
const FRAME_TICK: Duration = Duration::from_millis(16);
/// With no wl_output announced after this long, one surface is made for "the compositor's choice" (output = None).
const NO_OUTPUT_FALLBACK: Duration = Duration::from_millis(1500);

/// A sheaf transition the compositor is playing (BL1778): its protocol object and the card surfaces it moves. The client
/// commits twice around it: the base at the start, the resting state when `done` arrives.
struct ActiveTransition {
    obj: SankasiTransitionV1,
    sheaf: sankasi_desktop_actions::sheaf::desktop::SheafId,
    cards: Vec<(wl_subsurface::WlSubsurface, wl_surface::WlSurface)>,
    _buffers: Vec<Buffer>,
    _pool: SlotPool,
}

/// One output's icon layer.
struct Surf {
    name: String,
    surface: wl_surface::WlSurface,
    _layer: LayerSurface,
    pool: Option<SlotPool>,
    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    desktop: Desktop,
    layout_dump: Option<std::path::PathBuf>,
    last_dump: String,
    transition: Option<ActiveTransition>,
}

pub struct App {
    registry: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    /// BL1778: the compositor's sheaf transitions and the subsurfaces the cards are; None: the client paints every frame.
    transition_mgr: Option<SankasiTransitionManagerV1>,
    subcompositor: Option<SubcompositorState>,
    surfs: Vec<Surf>,
    /// The surface the pointer and the keyboard are on.
    pointer_on: Option<usize>,
    keyboard_on: Option<usize>,
    seat: Option<wl_seat::WlSeat>,
    exit: bool,
    painter: Painter,
    started: Instant,
    last_tick: Instant,
    last_serial: u32,
    ddm: Option<wl_data_device_manager::WlDataDeviceManager>,
    device: Option<wl_data_device::WlDataDevice>,
    drag_payload: Vec<u8>,
    drag_action: wl_data_device_manager::DndAction,
    drag_from: Option<usize>,
    /// Offers announced by the compositor and the types each carries.
    offers: std::collections::HashMap<wayland_client::backend::ObjectId, Vec<String>>,
    /// The desktop surface an icon drag of ours is over, and the offer we accepted for it.
    dnd_target: Option<(usize, wl_data_offer::WlDataOffer)>,
    dnd_pos: (f32, f32),
    /// The serial of the enter and whether the offer is accepted now: only while the drag is inside the surface's bounds.
    dnd_serial: u32,
    dnd_accepted: bool,
    dir: std::path::PathBuf,
    qh: QueueHandle<Self>,
}

/// A file-name-safe form of an output name.
pub fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    if s.is_empty() { "output".into() } else { s }
}

impl App {
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn make_surface(&mut self, output: Option<&wl_output::WlOutput>, name: String, scale: i32) {
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(&self.qh, surface.clone(), Layer::Bottom, Some("sankasi-desktop"), output);
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        // -1: extend under the top bar and dock; the grid starts clear of the bar (layout::ORIGIN_Y)
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        surface.commit();
        let safe = safe_name(&name);
        let dump = std::env::var_os("SANKASI_DESKTOP_LAYOUT_DUMP").map(std::path::PathBuf::from).map(|base| {
            let stem = base.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let ext = base.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            base.with_file_name(format!("{stem}-{safe}{ext}"))
        });
        log::info!("sankasi-desktop: surface for output {name} (layout file {:?})", crate::store::path_for(&safe));
        let delegate = self.transition_mgr.is_some() && self.subcompositor.is_some();
        self.surfs.push(Surf {
            name,
            surface,
            _layer: layer,
            pool: None,
            width: 0,
            height: 0,
            scale: scale.max(1),
            configured: false,
            dirty: true,
            desktop: {
                let mut d = Desktop::new(self.dir.clone(), (1280.0, 720.0), crate::store::path_for(&safe));
                d.delegate = delegate;
                d
            },
            layout_dump: dump,
            last_dump: String::new(),
            transition: None,
        });
    }

    /// Is (`x`, `y`) inside surface `i`?
    fn inside(&self, i: usize, x: f64, y: f64) -> bool {
        let s = &self.surfs[i];
        x >= 0.0 && y >= 0.0 && x < s.width as f64 && y < s.height as f64
    }

    fn surf_index(&self, surface: &wl_surface::WlSurface) -> Option<usize> {
        self.surfs.iter().position(|s| &s.surface == surface)
    }

    fn run_effects(&mut self, idx: usize, fx: Vec<Effect>) {
        for e in fx {
            match e {
                Effect::Redraw => self.surfs[idx].dirty = true,
                Effect::Open(p) => crate::open::open(&p),
                // BL4949: the weather card's setup action launches the Weather app.
                Effect::LaunchApp(app) => crate::open::launch(&app),
                Effect::Trash(p) => {
                    crate::open::trash(&p);
                    // the folder changes a moment later; the periodic rescan picks it up, this is the quick path
                    self.surfs[idx].desktop.scan(false);
                    self.surfs[idx].dirty = true;
                }
                Effect::BeginDrag(payload) => self.start_drag(idx, payload, false),
                Effect::BeginIconDrag(payload) => self.start_drag(idx, payload, true),
            }
        }
    }

    fn start_drag(&mut self, idx: usize, payload: ItemDragPayload, icon: bool) {
        let (Some(ddm), Some(seat)) = (self.ddm.clone(), self.seat.clone()) else { return };
        self.drag_payload = payload.bytes;
        let source = ddm.create_data_source(&self.qh, ());
        for m in &payload.mime_types {
            source.offer(m.clone());
        }
        if icon {
            // lets this desktop (every output's layer) tell its own icon drag from a foreign one when it comes back
            source.offer(ICON_MIME.to_string());
        }
        if ddm.version() >= 3 {
            source.set_actions(wl_data_device_manager::DndAction::Copy | wl_data_device_manager::DndAction::Move);
        }
        log::info!("dnd: start ({} types, icon {icon})", payload.mime_types.len());
        let qh = self.qh.clone();
        let device = self.device.get_or_insert_with(|| ddm.get_data_device(&seat, &qh, ())).clone();
        device.start_drag(Some(&source), &self.surfs[idx].surface, None, self.last_serial);
        self.drag_from = Some(idx);
    }

    /// BL1778: declare a transition to the compositor: a subsurface and a picture for every card, the cards' two ends, and then the
    /// base (the desktop without the cards) as the one commit that starts it.
    fn begin_transition(&mut self, idx: usize, st: crate::model::TransitionStart) {
        let (Some(mgr), Some(sub)) = (self.transition_mgr.clone(), self.subcompositor.as_ref()) else { return };
        let shm = &self.shm;
        let s = &mut self.surfs[idx];
        if !s.configured {
            return;
        }
        // the one before it is dropped: its cards are in the picture of the base we are about to commit
        if let Some(old) = s.transition.take() {
            s.desktop.transition_finished(old.sheaf);
            old.obj.destroy();
            for (sub, surf) in old.cards {
                sub.destroy();
                surf.destroy();
            }
        }
        let k = s.scale.max(1) as u32;
        let token = sankasi_toolkit::transition::token(st.unfurl);
        let dir = if st.unfurl { sankasi_transition_v1::Direction::Unfurl } else { sankasi_transition_v1::Direction::Gather };
        let obj = mgr.create_transition(&s.surface, dir, token.to_string(), st.cards.len() as u32, &self.qh, ());
        let mut pool = SlotPool::new(4 * 1024 * 1024, shm).expect("shm pool");
        let (mut buffers, mut cards) = (Vec::new(), Vec::new());
        for (i, ends) in st.cards.iter().enumerate() {
            let Some(canvas) = self.painter.card_canvas(&s.desktop, st.sheaf, i, k) else {
                // a card with no picture: the transition cannot be declared whole; paint every frame instead
                obj.destroy();
                for (sub, surf) in cards {
                    let (sub, surf): (wl_subsurface::WlSubsurface, wl_surface::WlSurface) = (sub, surf);
                    sub.destroy();
                    surf.destroy();
                }
                return;
            };
            let (cw, ch) = (canvas.w, canvas.h);
            let data = to_argb8888(&canvas);
            let Ok((buffer, slot)) = pool.create_buffer(cw as i32, ch as i32, (cw * 4) as i32, wl_shm::Format::Argb8888) else {
                log::warn!("desktop: no shm buffer for a card");
                continue;
            };
            slot[..data.len()].copy_from_slice(&data);
            let (subsurface, card_surface) = sub.create_subsurface(s.surface.clone(), &self.qh);
            subsurface.set_desync();
            card_surface.set_buffer_scale(k as i32);
            if buffer.attach_to(&card_surface).is_err() {
                continue;
            }
            card_surface.damage_buffer(0, 0, cw as i32, ch as i32);
            card_surface.commit();
            obj.set_card(i as u32, &card_surface, ends.from.0, ends.from.1, ends.from.2, ends.to.0, ends.to.1, ends.to.2, ends.angle_deg);
            buffers.push(buffer);
            cards.push((subsurface, card_surface));
        }
        // BL2045: the tablet is declared too, so it contracts with the cards instead of jumping at the end commit
        if let Some((tx, ty)) = st.tablet {
            if let Some(canvas) = self.painter.tablet_canvas(&s.desktop, st.sheaf, k) {
                let (tw, th) = (canvas.w, canvas.h);
                let data = to_argb8888(&canvas);
                if let Ok((buffer, slot)) = pool.create_buffer(tw as i32, th as i32, (tw * 4) as i32, wl_shm::Format::Argb8888) {
                    slot[..data.len()].copy_from_slice(&data);
                    let (subsurface, tablet_surface) = sub.create_subsurface(s.surface.clone(), &self.qh);
                    subsurface.set_desync();
                    tablet_surface.set_buffer_scale(k as i32);
                    if buffer.attach_to(&tablet_surface).is_ok() {
                        tablet_surface.damage_buffer(0, 0, tw as i32, th as i32);
                        tablet_surface.commit();
                        obj.set_tablet(&tablet_surface, tx, ty);
                        buffers.push(buffer);
                        cards.push((subsurface, tablet_surface));
                    }
                }
            }
        }
        s.desktop.transition_started(st.sheaf);
        s.transition = Some(ActiveTransition { obj, sheaf: st.sheaf, cards, _buffers: buffers, _pool: pool });
        s.dirty = true;
    }

    /// The compositor finished (or dropped) the transition `obj`: take the cards down and paint the resting state.
    fn end_transition(&mut self, obj: &SankasiTransitionV1) {
        for s in &mut self.surfs {
            if s.transition.as_ref().map_or(false, |t| &t.obj == obj) {
                let t = s.transition.take().unwrap();
                s.desktop.transition_finished(t.sheaf);
                t.obj.destroy();
                for (sub, surf) in t.cards {
                    sub.destroy();
                    surf.destroy();
                }
                s.dirty = true;
            }
        }
    }

    fn draw(&mut self, idx: usize) {
        let shm = &self.shm;
        let s = &mut self.surfs[idx];
        if !s.configured || s.width == 0 || s.height == 0 {
            return;
        }
        let scale = s.scale.max(1) as u32;
        let (w, h) = (s.width * scale, s.height * scale);
        let mut canvas = Canvas::transparent(w, h, scale);
        self.painter.paint(&s.desktop, &mut canvas);
        let data = to_argb8888(&canvas);
        let stride = (w * 4) as i32;
        let pool = s.pool.get_or_insert_with(|| SlotPool::new((w * h * 4) as usize, shm).expect("shm pool"));
        let Ok((buffer, slot)) = pool.create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888) else {
            log::warn!("desktop: no shm buffer");
            return;
        };
        slot[..data.len()].copy_from_slice(&data);
        s.surface.set_buffer_scale(s.scale.max(1));
        if buffer.attach_to(&s.surface).is_err() {
            return;
        }
        s.surface.damage_buffer(0, 0, w as i32, h as i32);
        s.surface.commit();
        s.dirty = false;
        if let Some(path) = &s.layout_dump {
            let json = s.desktop.layout_json();
            if json != s.last_dump {
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, &json).is_ok() {
                    let _ = std::fs::rename(&tmp, path);
                }
                s.last_dump = json;
            }
        }
    }
}

pub fn run() -> Result<()> {
    let conn = Connection::connect_to_env().context("connect to Wayland")?;
    let (globals, event_queue) = registry_queue_init(&conn).context("registry")?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("layer shell")?;
    let ddm = globals.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(&qh, 1..=3, ()).ok();
    // BL1778: without the protocol (or a subcompositor) the client keeps painting every animation frame
    // SANKASI_DESKTOP_NO_TRANSITION: keep painting every frame (the fallback path), whatever the compositor offers
    let allowed = std::env::var_os("SANKASI_DESKTOP_NO_TRANSITION").is_none();
    let transition_mgr = if allowed { globals.bind::<SankasiTransitionManagerV1, _, _>(&qh, 1..=1, ()).ok() } else { None };
    let subcompositor = if allowed { SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh).ok() } else { None };
    if transition_mgr.is_some() && subcompositor.is_some() {
        log::info!("sankasi-desktop: sheaf transitions are played by the compositor");
    } else {
        log::info!("sankasi-desktop: no sankasi_transition_v1: painting every animation frame");
    }
    let theme = sankasi_ui::theme::Theme::named(if std::env::var("SANKASI_DESKTOP_THEME").as_deref() == Ok("light") { "light" } else { "dark" });
    let mut app = App {
        registry: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        transition_mgr,
        subcompositor,
        surfs: vec![],
        pointer_on: None,
        keyboard_on: None,
        seat: None,
        exit: false,
        painter: Painter::new(theme),
        started: Instant::now(),
        last_tick: Instant::now(),
        last_serial: 0,
        ddm,
        device: None,
        drag_payload: vec![],
        drag_action: wl_data_device_manager::DndAction::empty(),
        drag_from: None,
        offers: Default::default(),
        dnd_target: None,
        dnd_pos: (0.0, 0.0),
        dnd_serial: 0,
        dnd_accepted: false,
        dir: crate::desktop_dir(),
        qh: qh.clone(),
    };
    let _ = std::fs::create_dir_all(&app.dir);

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let handle: LoopHandle<App> = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(handle.clone()).map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    handle
        .insert_source(Timer::from_duration(FRAME_TICK), move |_, _, app| {
            let now = Instant::now();
            let dt = now.duration_since(app.last_tick).as_millis().min(100) as u32;
            app.last_tick = now;
            if app.surfs.is_empty() && app.started.elapsed() > NO_OUTPUT_FALLBACK {
                app.make_surface(None, "primary".into(), 1);
            }
            let mut busy = false;
            for i in 0..app.surfs.len() {
                let animating = app.surfs[i].desktop.tick(dt);
                for st in app.surfs[i].desktop.take_transition_starts() {
                    app.begin_transition(i, st);
                }
                // while the compositor plays a transition the client commits nothing: the base at its start, the resting state at its end
                let compositor_plays = !app.surfs[i].desktop.delegated.is_empty();
                if (animating && !compositor_plays) || app.surfs[i].desktop.rescan_if_changed() {
                    app.surfs[i].dirty = true;
                }
                if app.surfs[i].dirty {
                    app.draw(i);
                }
                busy |= animating || app.surfs[i].dirty || app.surfs[i].transition.is_some();
            }
            TimeoutAction::ToDuration(if busy { FRAME_TICK } else { IDLE_TICK })
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    log::info!("sankasi-desktop: running, folder {}", app.dir.display());
    while !app.exit {
        event_loop.dispatch(Duration::from_millis(100), &mut app)?;
    }
    Ok(())
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, new_factor: i32) {
        if let Some(i) = self.surf_index(surface) {
            self.surfs[i].scale = new_factor.max(1);
            self.surfs[i].pool = None;
            self.surfs[i].dirty = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let info = self.output_state.info(&output);
        let name = info.as_ref().and_then(|i| i.name.clone()).unwrap_or_else(|| format!("output-{}", output.id().protocol_id()));
        if self.surfs.iter().any(|s| s.name == name) {
            return;
        }
        let scale = info.map(|i| i.scale_factor).unwrap_or(1);
        self.make_surface(Some(&output), name, scale);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        // one output's layer closed (the output went away): drop that surface; the process ends with the last one
        if let Some(i) = self.surf_index(layer.wl_surface()) {
            self.surfs.remove(i);
            self.pointer_on = None;
            self.keyboard_on = None;
        }
        if self.surfs.is_empty() {
            self.exit = true;
        }
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        let Some(i) = self.surf_index(layer.wl_surface()) else { return };
        let (w, h) = configure.new_size;
        let s = &mut self.surfs[i];
        if w > 0 && h > 0 {
            s.width = w;
            s.height = h;
            s.desktop.resize(w as f32, h as f32);
            s.pool = None;
        }
        s.configured = true;
        s.dirty = true;
        self.draw(i);
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat.get_or_insert(seat);
    }
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        self.seat.get_or_insert_with(|| seat.clone());
        if capability == Capability::Pointer {
            let _ = seat.get_pointer(qh, ());
            // the data device: starts our drags and hears the drops on our own surfaces
            if self.device.is_none() {
                if let Some(ddm) = self.ddm.clone() {
                    self.device = Some(ddm.get_data_device(&seat, qh, ()));
                }
            }
        }
        if capability == Capability::Keyboard {
            let _ = seat.get_keyboard(qh, ());
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(App);
delegate_subcompositor!(App);
delegate_shm!(App);
delegate_layer!(App);
delegate_output!(App);
delegate_registry!(App);
delegate_seat!(App);

impl Dispatch<wl_pointer::WlPointer, ()> for App {
    fn event(app: &mut Self, _: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { serial, surface, surface_x, surface_y } => {
                app.last_serial = serial;
                app.pointer_on = app.surf_index(&surface);
                if let Some(i) = app.pointer_on {
                    let fx = app.surfs[i].desktop.pointer_move(surface_x as f32, surface_y as f32);
                    app.run_effects(i, fx);
                }
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                if let Some(i) = app.pointer_on {
                    let fx = app.surfs[i].desktop.pointer_move(surface_x as f32, surface_y as f32);
                    app.run_effects(i, fx);
                }
            }
            wl_pointer::Event::Button { serial, button, state, .. } => {
                app.last_serial = serial;
                let pressed = format!("{state:?}").contains("Pressed");
                let b = match button {
                    BTN_LEFT => Button::Left,
                    BTN_RIGHT => Button::Right,
                    _ => return,
                };
                let now = app.now_ms();
                if let Some(i) = app.pointer_on {
                    let fx = app.surfs[i].desktop.button(b, pressed, now);
                    app.run_effects(i, fx);
                }
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                if axis == wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll) {
                    if let Some(i) = app.pointer_on {
                        let fx = app.surfs[i].desktop.scroll(value as f32 / 15.0);
                        app.run_effects(i, fx);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(app: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Enter { surface, .. } => app.keyboard_on = app.surf_index(&surface),
            wl_keyboard::Event::Key { serial, key, state, .. } => {
                app.last_serial = serial;
                let pressed = format!("{state:?}").contains("Pressed");
                let Some(i) = app.keyboard_on.or(app.pointer_on).or(if app.surfs.is_empty() { None } else { Some(0) }) else { return };
                if matches!(key, 42 | 54) {
                    app.surfs[i].desktop.shift = pressed;
                }
                if pressed {
                    let fx = app.surfs[i].desktop.key(key);
                    app.run_effects(i, fx);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for App {
    fn event(_: &mut Self, _: &wl_data_device_manager::WlDataDeviceManager, _: wl_data_device_manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for App {
    fn event(app: &mut Self, _: &wl_data_device::WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                log::info!("dnd: offer {:?}", id.id());
                app.offers.insert(id.id(), vec![]);
            }
            wl_data_device::Event::Enter { serial, surface, x, y, id } => {
                log::info!("dnd: enter x={x} y={y} offer={}", id.is_some());
                let Some(offer) = id else { return };
                let ours = app.offers.get(&offer.id()).map_or(false, |m| m.iter().any(|t| t == ICON_MIME));
                match app.surf_index(&surface) {
                    // our own icon drag is over one of our surfaces: take it, the tile follows
                    Some(i) if ours => {
                        if offer.version() >= 3 {
                            offer.set_actions(wl_data_device_manager::DndAction::Move, wl_data_device_manager::DndAction::Move);
                        }
                        app.dnd_pos = (x as f32, y as f32);
                        app.dnd_serial = serial;
                        // a position outside the surface is over no desktop at all (an output with no icon layer): not a place to
                        // drop, so the offer is not accepted and a release there cancels the drag
                        let inside = app.inside(i, x, y);
                        offer.accept(serial, inside.then(|| ICON_MIME.to_string()));
                        app.dnd_accepted = inside;
                        let fx = if inside { app.surfs[i].desktop.drag_motion(x as f32, y as f32) } else { app.surfs[i].desktop.drag_left() };
                        app.dnd_target = Some((i, offer));
                        app.run_effects(i, fx);
                    }
                    _ => offer.accept(serial, None),
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                log::info!("dnd: motion x={x} y={y}");
                if let Some((i, offer)) = app.dnd_target.clone() {
                    app.dnd_pos = (x as f32, y as f32);
                    let inside = app.inside(i, x, y);
                    if inside != app.dnd_accepted {
                        offer.accept(app.dnd_serial, inside.then(|| ICON_MIME.to_string()));
                        app.dnd_accepted = inside;
                    }
                    let fx = if inside { app.surfs[i].desktop.drag_motion(x as f32, y as f32) } else { app.surfs[i].desktop.drag_left() };
                    app.run_effects(i, fx);
                }
            }
            wl_data_device::Event::Leave => {
                log::info!("dnd: leave (target {})", app.dnd_target.is_some());
                if let Some((i, offer)) = app.dnd_target.take() {
                    offer.destroy();
                    let fx = app.surfs[i].desktop.drag_left();
                    app.run_effects(i, fx);
                }
            }
            wl_data_device::Event::Drop => {
                log::info!("dnd: drop (target {})", app.dnd_target.is_some());
                if let Some((i, offer)) = app.dnd_target.take() {
                    // dropped back on the desktop: a move
                    let (x, y) = app.dnd_pos;
                    let fx = app.surfs[i].desktop.drag_dropped_here(x, y);
                    app.run_effects(i, fx);
                    if offer.version() >= 3 {
                        offer.finish();
                    }
                    offer.destroy();
                }
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(App, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for App {
    fn event(app: &mut Self, offer: &wl_data_offer::WlDataOffer, event: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            app.offers.entry(offer.id()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, ()> for App {
    fn event(app: &mut Self, source: &wl_data_source::WlDataSource, event: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            // the target asks for the data: the same bytes a Files drag writes
            wl_data_source::Event::Send { mime_type, fd } => {
                let mut f = std::fs::File::from(fd);
                let _ = if mime_type == ICON_MIME { f.write_all(b"icon") } else { f.write_all(&app.drag_payload) };
            }
            wl_data_source::Event::Action { dnd_action } => {
                if let wayland_client::WEnum::Value(a) = dnd_action {
                    app.drag_action = a;
                }
            }
            wl_data_source::Event::DndFinished => {
                log::info!("dnd: source finished");
                let outcome = if app.drag_action.contains(wl_data_device_manager::DndAction::Move) { DropOutcome::Moved } else { DropOutcome::Copied };
                if let Some(i) = app.drag_from.take().filter(|&i| i < app.surfs.len()) {
                    let fx = app.surfs[i].desktop.drag_finished(outcome);
                    app.run_effects(i, fx);
                }
                source.destroy();
            }
            wl_data_source::Event::Cancelled => {
                log::info!("dnd: source cancelled");
                if let Some(i) = app.drag_from.take().filter(|&i| i < app.surfs.len()) {
                    let fx = app.surfs[i].desktop.drag_finished(DropOutcome::Cancelled);
                    app.run_effects(i, fx);
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<SankasiTransitionManagerV1, ()> for App {
    fn event(_: &mut Self, _: &SankasiTransitionManagerV1, _: <SankasiTransitionManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<SankasiTransitionV1, ()> for App {
    fn event(app: &mut Self, obj: &SankasiTransitionV1, event: sankasi_transition_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            sankasi_transition_v1::Event::Started { .. } => {}
            sankasi_transition_v1::Event::Done | sankasi_transition_v1::Event::Cancelled => app.end_transition(obj),
            _ => {}
        }
    }
}
