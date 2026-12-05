//! The actual Settings protocol client against the actual compositor server.
use super::server::WaylandDisplay;
use crate::{output_management::{self, settings_client::OutputTransaction}, state::{CompositorState, OutputConfig, Rect, WindowId}};
use std::{collections::BTreeMap, os::unix::net::UnixStream, sync::mpsc, thread, time::Duration};

type Positions = Vec<(String, i32, i32)>;
#[derive(Debug)]
struct Snapshot { positions: Positions, windows: BTreeMap<u64, (i32, i32)> }
enum Control {
    Snapshot(mpsc::Sender<Snapshot>),
    Move(String, (i32, i32), mpsc::Sender<()>),
    Reject(mpsc::Sender<()>),
    Primary(mpsc::Sender<()>),
    Stop,
}
struct Server { control: mpsc::Sender<Control>, thread: Option<thread::JoinHandle<()>> }
impl Drop for Server {
    fn drop(&mut self) { let _ = self.control.send(Control::Stop); if let Some(t) = self.thread.take() { let _ = t.join(); } }
}
fn config(name: &str) -> OutputConfig {
    OutputConfig { name: name.into(), physical_size: (800, 600), scale: 1.0, refresh_hz: 60,
        transform: crate::output::Transform::Normal, ..Default::default() }
}
impl Server {
    fn start() -> (Self, wayland_client::Connection) {
        let (client, server) = UnixStream::pair().unwrap();
        let (control, commands) = mpsc::channel();
        let (ready, wait_ready) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut state = CompositorState::new(config("A"));
            let mut wd = WaylandDisplay::new(&config("A")).unwrap();
            for (name, x) in [("B", 800), ("C", 1600)] {
                state.register_secondary_output(config(name), (x, 0));
                wd.add_output_global(&config(name), (x, 0));
            }
            for (id, x) in [(71, 900), (72, 1700)] {
                let id = WindowId(id);
                crate::windows::add_window(&mut state, id, "BL501".into(), Rect { x, y: 100, width: 100, height: 100 }, String::new());
                state.windows.get_mut(&id).unwrap().geometry = Rect { x, y: 100, width: 100, height: 100 };
            }
            wd.sync_output_management(&state);
            wd.insert_trusted_client(server).unwrap();
            ready.send(()).unwrap();
            let mut reject = false;
            loop {
                while let Ok(command) = commands.try_recv() {
                    match command {
                        Control::Stop => return,
                        Control::Snapshot(reply) => {
                            let _ = reply.send(Snapshot {
                                positions: state.outputs.iter().map(|o| (o.config.name.clone(), o.position.0, o.position.1)).collect(),
                                windows: state.windows.iter().map(|(id, w)| (id.0, (w.geometry.x, w.geometry.y))).collect(),
                            });
                        }
                        Control::Move(name, position, reply) => {
                            state.apply_output_positions(&[(name, position)].into());
                            wd.sync_output_management(&state); let _ = wd.display.flush_clients(); let _ = reply.send(());
                        }
                        Control::Reject(reply) => { reject = true; let _ = reply.send(()); }
                        Control::Primary(reply) => {
                            state.outputs[1].config.physical_size = (1800,900);
                            state.outputs[1].config.scale = 1.5;
                            wd.apply_secondary_output(&state.outputs[1].config);
                            state.desktop_primary = Some("B".into());
                            wd.sync_output_management(&state);
                            let _ = wd.display.flush_clients(); let _ = reply.send(());
                        }
                    }
                }
                wd.dispatch_clients().unwrap();
                let mut epoch = wd.sync_output_management(&state);
                for apply in output_management::take_pending_applies() {
                    let response = apply.reply.as_ref().unwrap();
                    if apply.serial != epoch { response.cancelled(); continue; }
                    if reject { reject = false; response.failed(); continue; }
                    match apply.apply_positions(&mut state) {
                        Ok(_) => { epoch = wd.sync_output_management(&state); response.succeeded(); }
                        Err(_) => response.failed(),
                    }
                }
                wd.display.flush_clients().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        });
        wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
        (Self { control, thread: Some(worker) }, wayland_client::Connection::from_socket(client).unwrap())
    }
    fn snapshot(&self) -> Snapshot {
        let (send, receive) = mpsc::channel(); self.control.send(Control::Snapshot(send)).unwrap();
        receive.recv_timeout(Duration::from_secs(2)).unwrap()
    }
    fn move_externally(&self, name: &str, position: (i32, i32)) {
        let (send, receive) = mpsc::channel(); self.control.send(Control::Move(name.into(), position, send)).unwrap();
        receive.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    fn reject_next(&self) {
        let (send, receive) = mpsc::channel(); self.control.send(Control::Reject(send)).unwrap();
        receive.recv_timeout(Duration::from_secs(2)).unwrap();
    }
}

#[test]
fn bl501_real_settings_client_reads_named_heads_and_swaps_monitors_atomically() {
    let (server, connection) = Server::start();
    let mut client = OutputTransaction::from_connection(connection).unwrap();
    let heads = client.heads();
    assert_eq!(heads.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
    assert!(heads.iter().all(|h| (h.width, h.height, h.refresh_hz, h.scale) == (800, 600, 60, 1.0)));
    assert_eq!(heads[1].position, (800, 0));
    // Reverse parameter order: connector identity, never an arbitrary first
    // enabled head, must determine the output being moved.
    client.apply_positions(&[("C".into(), 800, 0), ("B".into(), 1600, 0)]).unwrap();
    let snapshot = server.snapshot();
    assert_eq!(snapshot.positions, [("A".into(), 0, 0), ("B".into(), 1600, 0), ("C".into(), 800, 0)]);
    assert_eq!(snapshot.windows[&71], (1700, 100), "a swap moves each window once, from its original monitor");
    assert_eq!(snapshot.windows[&72], (900, 100));
    assert_eq!(client.heads()[1].position, (1600, 0), "the acknowledged epoch publishes its real applied geometry");
    client.apply_positions(&[("B".into(), 800, 0), ("C".into(), 1600, 0)]).unwrap();
    assert_eq!(server.snapshot().windows[&71], (900, 100), "the native transaction restores the original layout");
}

#[test]
fn bl501_real_settings_client_observes_rejection_without_a_partial_layout() {
    let (server, connection) = Server::start();
    let mut client = OutputTransaction::from_connection(connection).unwrap();
    server.reject_next();
    assert!(client.apply_positions(&[("B".into(), -800, 0)]).unwrap_err().contains("rejected"));
    assert_eq!(server.snapshot().positions[1], ("B".into(), 800, 0));
    assert!(client.apply_positions(&[("A".into(), 100, 0)]).is_err(), "unsupported scan-out movement cannot be acknowledged");
    assert_eq!(server.snapshot().positions[0], ("A".into(), 0, 0));
}

#[test]
fn bl501_real_settings_client_cancels_a_stale_epoch() {
    let (server, connection) = Server::start();
    let mut client = OutputTransaction::from_connection(connection).unwrap();
    server.move_externally("B", (1200, 0));
    assert!(client.apply_positions(&[("B".into(), -800, 0)]).unwrap_err().contains("Displays changed"));
    assert_eq!(server.snapshot().positions[1], ("B".into(), 1200, 0), "cancelled requests cannot undo another client's layout");
}

mod primary_panels {
    use super::*;
    use std::{os::fd::AsRawFd, time::Instant};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, protocol::{wl_registry, wl_compositor, wl_surface, wl_output, wl_callback}};
    use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1::{self, ZwlrLayerShellV1}, zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1}};
    use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, wp_fractional_scale_v1::{self, WpFractionalScaleV1}};
    #[derive(Default)]
    struct Panels {
        compositor: Option<wl_compositor::WlCompositor>, shell: Option<ZwlrLayerShellV1>,
        fractional: Option<WpFractionalScaleManagerV1>, outputs: Vec<wl_output::WlOutput>,
        configures: Vec<(u32,u32,u32)>, scales: Vec<(u32,u32)>,
        surface_outputs: BTreeMap<u32,std::collections::BTreeSet<usize>>, synced: bool,
    }
    impl Dispatch<wl_registry::WlRegistry, ()> for Panels {
        fn event(s:&mut Self,r:&wl_registry::WlRegistry,e:wl_registry::Event,_:&(),_:&Connection,q:&QueueHandle<Self>) {
            if let wl_registry::Event::Global { name,interface,version } = e {
                match interface.as_str() {
                    "wl_compositor" => s.compositor=Some(r.bind(name,version.min(6),q,())),
                    "zwlr_layer_shell_v1" => s.shell=Some(r.bind(name,version.min(4),q,())),
                    "wp_fractional_scale_manager_v1" => s.fractional=Some(r.bind(name,1,q,())),
                    "wl_output" => s.outputs.push(r.bind(name,version.min(4),q,())),
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<ZwlrLayerSurfaceV1,u32> for Panels {
        fn event(s:&mut Self,layer:&ZwlrLayerSurfaceV1,e:zwlr_layer_surface_v1::Event,id:&u32,_:&Connection,_:&QueueHandle<Self>) {
            if let zwlr_layer_surface_v1::Event::Configure { serial,width,height } = e {
                layer.ack_configure(serial); s.configures.push((*id,width,height));
            }
        }
    }
    impl Dispatch<WpFractionalScaleV1,u32> for Panels {
        fn event(s:&mut Self,_:&WpFractionalScaleV1,e:wp_fractional_scale_v1::Event,id:&u32,_:&Connection,_:&QueueHandle<Self>) {
            if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e { s.scales.push((*id,scale)); }
        }
    }
    impl Dispatch<wl_surface::WlSurface,u32> for Panels {
        fn event(s:&mut Self,_:&wl_surface::WlSurface,e:wl_surface::Event,id:&u32,_:&Connection,_:&QueueHandle<Self>) {
            match e {
                wl_surface::Event::Enter { output } => {
                    let index=s.outputs.iter().position(|o|*o==output).unwrap(); s.surface_outputs.entry(*id).or_default().insert(index);
                }
                wl_surface::Event::Leave { output } => {
                    let index=s.outputs.iter().position(|o|*o==output).unwrap(); s.surface_outputs.entry(*id).or_default().remove(&index);
                }
                _ => {}
            }
        }
    }
    impl Dispatch<wl_callback::WlCallback,()> for Panels {
        fn event(s:&mut Self,_:&wl_callback::WlCallback,_:wl_callback::Event,_:&(),_:&Connection,_:&QueueHandle<Self>) { s.synced=true; }
    }
    wayland_client::delegate_noop!(Panels: ignore wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(Panels: ignore wl_output::WlOutput);
    wayland_client::delegate_noop!(Panels: ignore ZwlrLayerShellV1);
    wayland_client::delegate_noop!(Panels: ignore WpFractionalScaleManagerV1);
    fn wait(conn:&Connection,queue:&mut wayland_client::EventQueue<Panels>,panels:&mut Panels,done:impl Fn(&Panels)->bool) {
        let deadline=Instant::now()+Duration::from_secs(3);
        loop {
            queue.dispatch_pending(panels).unwrap();
            if done(panels) { return; }
            assert!(Instant::now()<deadline,"real layer client did not receive primary size/scale in time; configures={:?}; scales={:?}",panels.configures,panels.scales);
            conn.flush().unwrap();
            let Some(read)=queue.prepare_read() else { continue };
            let mut fd=libc::pollfd { fd:conn.backend().poll_fd().as_raw_fd(),events:libc::POLLIN,revents:0 };
            let ready=unsafe { libc::poll(&mut fd,1,100) };
            assert!(ready>=0);
            if ready>0 { read.read().unwrap(); }
        }
    }
    #[test]
    fn bl501_real_unbound_panel_reconfigures_for_the_live_primary_without_moving_a_bound_panel() {
        let (server,conn)=Server::start();
        let mut queue=conn.new_event_queue::<Panels>(); let q=queue.handle();
        conn.display().get_registry(&q,()); let mut panels=Panels::default();
        wait(&conn,&mut queue,&mut panels,|s|s.outputs.len()==3 && s.compositor.is_some() && s.shell.is_some() && s.fractional.is_some());
        let mut objects=Vec::new();
        for id in 0..2 {
            let surface=panels.compositor.as_ref().unwrap().create_surface(&q,id);
            let fractional=panels.fractional.as_ref().unwrap().get_fractional_scale(&surface,&q,id);
            let output=if id==1 { Some(&panels.outputs[0]) } else { None };
            let layer=panels.shell.as_ref().unwrap().get_layer_surface(&surface,output,zwlr_layer_shell_v1::Layer::Top,"sankasi-top-bar".into(),&q,id);
            layer.set_anchor(zwlr_layer_surface_v1::Anchor::Top|zwlr_layer_surface_v1::Anchor::Left|zwlr_layer_surface_v1::Anchor::Right);
            layer.set_size(0,32); surface.commit(); objects.push((surface,layer,fractional));
        }
        wait(&conn,&mut queue,&mut panels,|s|s.configures.contains(&(0,800,32)) && s.configures.contains(&(1,800,32)));
        panels.configures.clear(); // Keep actual advertised scale history: unchanged scales are not resent.
        let (send,receive)=mpsc::channel(); server.control.send(Control::Primary(send)).unwrap(); receive.recv_timeout(Duration::from_secs(2)).unwrap();
        wait(&conn,&mut queue,&mut panels,|s|s.configures.contains(&(0,1200,32)) && s.scales.contains(&(0,180)) && s.configures.contains(&(1,800,32)) && s.scales.contains(&(1,120)));
        assert!(panels.configures.iter().filter(|(id,_,_)|*id==1).all(|(_,w,h)|(*w,*h)==(800,32)),"a panel explicitly bound to A must keep A's width");
        assert!(!panels.scales.iter().any(|(id,scale)|*id==1 && *scale!=120),"a bound panel must not receive B's fractional scale");
        objects[0].0.commit(); objects[1].0.commit();
        panels.synced=false; conn.display().sync(&q,());
        wait(&conn,&mut queue,&mut panels,|s|s.synced);
        assert_eq!(panels.surface_outputs.get(&0),Some(&[1].into_iter().collect()),
            "a subsequent commit cannot re-enter physical A after the default panel moved to B");
        assert_eq!(panels.surface_outputs.get(&1),Some(&[0].into_iter().collect()),
            "the explicitly A-bound panel remains solely on A");
        for (surface,layer,fractional) in objects { fractional.destroy();layer.destroy();surface.destroy(); }
        conn.flush().unwrap();
    }
}

#[test]
fn bl501_existing_home_app_reflows_when_primary_changes_and_reverts() {
    let mut state=CompositorState::new(config("A"));
    state.register_secondary_output(config("B"),(800,0));
    state.home_work_area=Some(Rect { x:0,y:0,width:800,height:600 });
    state.home_content=Some(Rect { x:100,y:50,width:600,height:450 });
    let bind=crate::shell_clients::Bind { app:"bl501-existing-home-app".into(),store:false,label:None };
    let id=WindowId(5071);
    crate::windows::add_bound_window(&mut state,id,"Home app".into(),Rect { x:0,y:0,width:300,height:200 },bind.app.clone(),&bind);
    let mut wd=WaylandDisplay::new(&config("A")).unwrap(); wd.add_output_global(&config("B"),(800,0));
    wd.relayout_maximized(&mut state);
    let original=state.windows[&id].geometry;
    state.desktop_primary=Some("B".into());
    wd.sync_output_management(&state); wd.relayout_maximized(&mut state);
    assert_eq!(state.windows[&id].geometry.x,original.x+800,"existing hosted app follows Home's primary-output work area");
    assert_eq!(state.windows[&id].geometry.y,original.y);
    state.desktop_primary=None;
    wd.sync_output_management(&state); wd.relayout_maximized(&mut state);
    assert_eq!(state.windows[&id].geometry,original,"revert must restore the original hosted app origin");
}
