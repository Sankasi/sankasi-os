//! BL10123: the actual bottom Dock layer-shell client.
use anyhow::{Context, Result};
use calloop::{EventLoop, LoopHandle};
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::{compositor::{CompositorHandler, CompositorState}, delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_seat, delegate_shm, output::{OutputHandler, OutputState}, registry::{ProvidesRegistryState, RegistryState}, registry_handlers, seat::{SeatHandler, SeatState}, shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure}, shm::{slot::SlotPool, Shm, ShmHandler}};
use smithay_client_toolkit::shell::WaylandSurface;
use std::time::Duration;
use wayland_client::{globals::registry_queue_init, protocol::{wl_output, wl_seat, wl_shm, wl_surface}, Connection, Dispatch, Proxy, QueueHandle};

struct Dock { surface: wl_surface::WlSurface, layer: LayerSurface, pool: Option<SlotPool>, configured: bool, width: u32, height: u32, scale: i32 }
struct App { registry: RegistryState, output: OutputState, seat: SeatState, shm: Shm, compositor: CompositorState, shell: LayerShell, dock: Option<Dock>, qh: QueueHandle<Self>, exit: bool }

impl App {
    fn create(&mut self, output: Option<&wl_output::WlOutput>) {
        if self.dock.is_some() { return; }
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.shell.create_layer_surface(&self.qh, surface.clone(), Layer::Top, Some("sankasi-dock"), output);
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 88);
        layer.set_exclusive_zone(88);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        surface.commit();
        self.dock = Some(Dock { surface, layer, pool: None, configured: false, width: 0, height: 0, scale: 1 });
    }
    fn draw(&mut self) {
        let Some(d) = self.dock.as_mut().filter(|d| d.configured && d.width > 0) else { return };
        let scale = d.scale.max(1) as u32; let (w,h)=(d.width*scale,d.height*scale);
        let mut px=vec![0u8;(w*h*4) as usize];
        // Solid pill: no glass. Five pinned apps + browser, separator, Downloads and Trash.
        let pill_w = 7*56*scale; let left=((w.saturating_sub(pill_w))/2) as i32; let top=(12*scale) as i32;
        for y in top..(top+64*scale as i32) { for x in left..(left+pill_w as i32) { if x>=0&&y>=0&&x<w as i32&&y<h as i32 { let i=((y as u32*w+x as u32)*4) as usize; px[i..i+4].copy_from_slice(&[24,24,26,255]); } } }
        for n in 0..7 { let x=left+(8+n*56) as i32*scale as i32; let y=top+8*scale as i32; for yy in y..y+48*scale as i32 { for xx in x..x+48*scale as i32 { if xx>=0&&yy>=0&&xx<w as i32&&yy<h as i32 { let i=((yy as u32*w+xx as u32)*4) as usize; let c=[[72,120,220,255],[220,150,70,255],[90,170,110,255],[180,90,190,255],[80,150,210,255],[150,100,60,255],[180,180,180,255]][n]; px[i..i+4].copy_from_slice(&c); } } } }
        let stride=(w*4) as i32; let pool=d.pool.get_or_insert_with(||SlotPool::new((w*h*4) as usize,&self.shm).unwrap()); let Ok((buf,slot))=pool.create_buffer(w as i32,h as i32,stride,wl_shm::Format::Argb8888) else{return}; slot[..px.len()].copy_from_slice(&px); d.surface.set_buffer_scale(d.scale.max(1)); let _=buf.attach_to(&d.surface); d.surface.damage_buffer(0,0,w as i32,h as i32); d.surface.commit();
    }
}

impl CompositorHandler for App { fn scale_factor_changed(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:i32){} fn transform_changed(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:wayland_client::protocol::wl_output::Transform){} fn frame(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:u32){} fn surface_enter(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:&wl_output::WlOutput){} fn surface_leave(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:&wl_output::WlOutput){} }
impl OutputHandler for App { fn output_state(&mut self)->&mut OutputState{&mut self.output} fn new_output(&mut self,_:&Connection,_:&QueueHandle<Self>,o:wl_output::WlOutput){self.create(Some(&o));} fn update_output(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_output::WlOutput){} fn output_destroyed(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_output::WlOutput){} }
impl LayerShellHandler for App { fn closed(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&LayerSurface){self.exit=true;} fn configure(&mut self,_:&Connection,_:&QueueHandle<Self>,layer:&LayerSurface,c:LayerSurfaceConfigure,_:u32){if let Some(d)=self.dock.as_mut(){if d.layer.wl_surface()==layer.wl_surface(){let(w,h)=c.new_size;d.width=w;d.height=h;d.configured=true;self.draw();}}} }
impl ShmHandler for App {fn shm_state(&mut self)->&mut Shm{&mut self.shm}}
impl SeatHandler for App {fn seat_state(&mut self)->&mut SeatState{&mut self.seat} fn new_seat(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_seat::WlSeat){} fn new_capability(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_seat::WlSeat,_:smithay_client_toolkit::seat::Capability){} fn remove_capability(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_seat::WlSeat,_:smithay_client_toolkit::seat::Capability){} fn remove_seat(&mut self,_:&Connection,_:&QueueHandle<Self>,_:wl_seat::WlSeat){} }
impl ProvidesRegistryState for App {fn registry(&mut self)->&mut RegistryState{&mut self.registry} registry_handlers![OutputState,SeatState];}
delegate_compositor!(App); delegate_output!(App); delegate_layer!(App); delegate_registry!(App); delegate_shm!(App); delegate_seat!(App);
pub fn run()->Result<()> {let c=Connection::connect_to_env().context("connect")?;let(g,eq)=registry_queue_init(&c)?;let q=eq.handle();let mut a=App{registry:RegistryState::new(&g),output:OutputState::new(&g,&q),seat:SeatState::new(&g,&q),shm:Shm::bind(&g,&q)?,compositor:CompositorState::bind(&g,&q)?,shell:LayerShell::bind(&g,&q)?,dock:None,qh:q.clone(),exit:false};let mut ev:EventLoop<App>=EventLoop::try_new()?;let h:LoopHandle<App>=ev.handle();WaylandSource::new(c,eq).insert(h.clone()).map_err(|e|anyhow::anyhow!("wayland source: {e}"))?;h.insert_source(calloop::timer::Timer::from_duration(Duration::from_secs(2)),|_,_,a|{if a.dock.is_none(){a.create(None);}a.draw();calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(2))}).map_err(|e|anyhow::anyhow!("timer: {e}"))?;while !a.exit{ev.dispatch(Duration::from_millis(100),&mut a)?;}Ok(())}
fn main(){env_logger::init(); if let Err(e)=run(){eprintln!("sankasi-dock: {e:#}");std::process::exit(1)}}
