//! BL501: the pixels shown by a mirrored monitor and its real input target agree.
use super::{CollectedEvent, InputSeat};
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, PendingPointerEvent, Rect, WindowId};

fn config(name: &str, size: (u32, u32)) -> OutputConfig {
    OutputConfig { name: name.into(), physical_size: size, scale: 1.0, refresh_hz: 60, ..Default::default() }
}
fn window(state: &mut CompositorState, id: u64, x: i32, color: [u8; 4]) {
    let id = WindowId(id);
    let rect = Rect { x, y: 100, width: 240, height: 200 };
    crate::windows::add_window(state, id, "BL501 pointer target".into(), rect, String::new());
    state.motion.active.remove(&id);
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = rect; w.chrome = false; w.ssd_radius = 0;
    w.client_pixels = Some(ClientBufferPixels { width: 240, height: 200, scale: 1, pixels: color.repeat(240 * 200) });
}
#[test]
fn bl501_click_on_mirror_reaches_the_visible_primary_window() {
    let mut state = CompositorState::new(config("A", (640, 480)));
    state.register_secondary_output(config("B", (800, 600)), (640, 0));
    window(&mut state, 5011, 100, [250, 0, 0, 255]);
    window(&mut state, 5012, 740, [0, 0, 250, 255]);
    state.desktop_primary = Some("B".into());
    state.mirrored_outputs.insert("A".into());
    let frame = crate::shell::compose_mirror_frame(&mut state, 640, 480).unwrap();
    let pixel = &frame[(160 * 640 + 160) * 4..(160 * 640 + 160) * 4 + 4];
    assert!(pixel[2] > 200 && pixel[0] < 60, "the displayed target is B's blue window: {pixel:?}");
    let mut seat = InputSeat::new_test(640, 480);
    seat.handle_events(vec![
        CollectedEvent::PointerMotionAbsolute { x: 160.0, y: 160.0 },
        CollectedEvent::PointerButton { button: 0x110, pressed: true },
        CollectedEvent::PointerButton { button: 0x110, pressed: false },
    ], &mut state);
    assert_eq!(state.cursor_position, (840.0, 200.0), "mirror coordinates must map into the source's desktop origin");
    assert!(state.pending_pointer_events.iter().any(|e| matches!(e,
        PendingPointerEvent::Button(0x110, true, _, _, Some(WindowId(5012))))),
        "the blue window shown in the mirror must receive the actual button");
    assert!(!state.pending_pointer_events.iter().any(|e| matches!(e,
        PendingPointerEvent::Button(_, _, _, _, Some(WindowId(5011))))),
        "the hidden physical-output window must not receive the click");
    seat.simulate_pointer_motion(10.0, 0.0, &mut state);
    assert_eq!(state.cursor_position, (850.0, 200.0), "relative motion must continue on the source instead of clamping back to A");
    seat.simulate_pointer_motion(-1000.0, 0.0, &mut state);
    assert_eq!(state.cursor_position, (640.0, 200.0), "crossing a clone edge must clamp, not wrap to the far side of the source");
}
#[test]
fn bl501_relative_pointer_can_reach_negative_extended_output_coordinates() {
    let mut state = CompositorState::new(config("A", (640, 480)));
    state.register_secondary_output(config("B", (800, 600)), (-800, 0));
    window(&mut state, 5021, -480, [0, 0, 250, 255]);
    let mut seat = InputSeat::new_test(640, 480);
    seat.simulate_pointer_motion(-700.0, 0.0, &mut state);
    assert_eq!(state.cursor_position, (-380.0, 240.0));
    seat.handle_events(vec![CollectedEvent::PointerButton { button: 0x110, pressed: true }], &mut state);
    assert!(state.pending_pointer_events.iter().any(|e| matches!(e,
        PendingPointerEvent::Button(0x110, true, _, _, Some(WindowId(5021))))),
        "moving a monitor left must not make its actual client unreachable");
}

#[test]
fn bl501_mirror_input_keeps_fractional_scale_letterboxing_and_touch_targets_aligned() {
    let mut state = CompositorState::new(config("A", (800, 800)));
    let mut source = config("B", (1200, 600)); source.scale = 1.5;
    state.register_secondary_output(source, (800, 0));
    window(&mut state, 5031, 1080, [0, 0, 250, 255]);
    state.desktop_primary = Some("B".into()); state.mirrored_outputs.insert("A".into());
    // B fits as 800x400 centred between 200px black bars on A. The
    // physical centre (400,400) is logical source (400,200) plus B's origin.
    let mut seat = InputSeat::new_test(800, 800);
    seat.handle_events(vec![CollectedEvent::TouchDown { slot: 0, x: 400.0, y: 400.0, time: 1 },
        CollectedEvent::TouchMotion { slot: 0, x: 410.0, y: 400.0, time: 2 }], &mut state);
    assert!(matches!(&state.pending_touch_events[0], crate::state::PendingTouchEvent::Down {
        x, y, target: Some(WindowId(5031)), .. } if (*x,*y) == (1200.0,200.0)), "touch must follow the fitted, fractional-scale source");
    assert!(matches!(&state.pending_touch_events[1], crate::state::PendingTouchEvent::Motion {
        x, y, target: Some(WindowId(5031)), .. } if (*x,*y) == (1210.0,200.0)));
    seat.handle_events(vec![CollectedEvent::TabletToolAxis { x:400.0,y:400.0, pressure:0.5,
        tilt_x:0.0,tilt_y:0.0,rotation:0.0,slider:0.0,distance:0.0 }], &mut state);
    assert!(matches!(&state.pending_tablet_events[0], crate::state::PendingTabletEvent::Axis {
        x, y, target: Some(WindowId(5031)), pressure, .. } if (*x,*y,*pressure) == (1200.0,200.0,0.5)),
        "stylus position and pressure must reach the same visible client");
}

#[test]
fn bl501_layer_hits_follow_bound_outputs_and_the_live_primary() {
    use crate::state::{ShellKind, ShellSurfaceId};
    let mut state = CompositorState::new(config("A", (640, 480)));
    state.register_secondary_output(config("B", (800, 600)), (640, 0));
    for (id, output) in [(5041, Some(0)), (5042, Some(1)), (5043, None)] {
        let rect = if output.is_some() { Rect { x:0,y:0,width:640,height:32 } }
            else { Rect { x:50,y:50,width:200,height:80 } };
        let id = ShellSurfaceId(id);
        crate::shell::add_shell_surface(&mut state, id, if output.is_some() { ShellKind::TopBar } else { ShellKind::Launcher }, rect, 100);
        let shell = state.shell_surfaces.get_mut(&id).unwrap();
        shell.client_drawn = true;
        shell.output_id = output.map(|i| crate::output::OutputId(format!("sankasi-output-{i}")));
    }
    state.desktop_primary = Some("B".into());
    assert_eq!(crate::shell::pointer_surface_at(&state,100.0,10.0).unwrap().0, ShellSurfaceId(5041));
    let (id, rect) = crate::shell::pointer_surface_at(&state,740.0,10.0).expect("B's actual top bar must receive input");
    assert_eq!((id,rect.x,rect.y), (ShellSurfaceId(5042),640,0));
    let (id, rect) = crate::shell::pointer_surface_at(&state,740.0,60.0).expect("the unbound popup follows the live primary");
    assert_eq!((id,rect.x,rect.y), (ShellSurfaceId(5043),690,50));
    state.mirrored_outputs.insert("A".into());
    let mut seat = InputSeat::new_test(640,480);
    seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x:80.0,y:48.0 }], &mut state);
    let (x,y) = state.cursor_position;
    assert_eq!((x,y),(740.0,60.0));
    let (id, rect) = crate::shell::pointer_surface_at(&state,x,y).unwrap();
    assert_eq!((id,x-rect.x as f64,y-rect.y as f64), (ShellSurfaceId(5043),50.0,10.0),
        "the protocol receives coordinates local to the popup shown by the mirror");
    // The old physical output's popup region is no longer an invisible target.
    assert!(crate::shell::pointer_surface_at(&state,100.0,60.0).is_none());
}

#[test]
fn bl501_home_app_placement_follows_the_live_primary_in_desktop_and_render_coordinates() {
    let mut state = CompositorState::new(config("A", (640,480)));
    state.register_secondary_output(config("B", (800,600)), (640,0));
    state.desktop_primary = Some("B".into());
    state.home_work_area = Some(Rect { x:0,y:0,width:800,height:600 });
    state.home_content = Some(Rect { x:100,y:50,width:600,height:450 });
    let area = crate::windows::home_content_rect(&state).unwrap();
    assert_eq!(area, Rect { x:740,y:50,width:600,height:450 });
    let binding = crate::shell_clients::Bind { app:"bl501-home-placement".into(),store:false,label:None };
    crate::windows::add_bound_window(&mut state, WindowId(5051), "primary Home app".into(),
        Rect { x:0,y:0,width:240,height:200 }, "bl501-home-placement".into(), &binding);
    let placed = state.windows[&WindowId(5051)].geometry;
    assert_eq!(state.windows[&WindowId(5051)].host_id, Some(crate::windows::HOME_HOST));
    assert!(placed.x >= area.x && placed.x + placed.width as i32 <= area.x + area.width as i32);
    assert!(placed.y >= area.y && placed.y + placed.height as i32 <= area.y + area.height as i32);
    let view = state.enter_output_view(1).unwrap();
    assert_eq!(crate::windows::home_content_rect(&state).unwrap(), Rect { x:100,y:50,width:600,height:450 });
    assert_eq!(state.windows[&WindowId(5051)].geometry.x, placed.x - 640);
    state.leave_output_view(view);
    assert_eq!(state.windows[&WindowId(5051)].geometry, placed);
    let view = state.enter_output_view(0).unwrap();
    assert!(crate::windows::home_content_rect(&state).is_none(), "Home on B cannot reserve an invisible work area on A");
    state.leave_output_view(view);
}

#[test]
fn bl501_home_work_area_changes_with_the_reconfigured_client_buffer() {
    use crate::state::{ShellKind, ShellSurfaceId};
    let mut state = CompositorState::new(config("A",(640,480)));
    state.register_secondary_output(config("B",(800,600)), (640,0));
    state.desktop_primary = Some("B".into());
    let id = ShellSurfaceId(5061);
    let old = Rect { x:0,y:0,width:640,height:480 };
    let new = Rect { x:0,y:0,width:800,height:600 };
    crate::shell::add_shell_surface(&mut state,id,ShellKind::Launcher,old,100);
    state.home_surface_id=Some(id); state.home_work_area=Some(old);
    state.layer_resizes.insert(id,new);
    crate::layer_shell::set_layer_buffer_with_dest(&mut state,id,ClientBufferPixels {
        width:800,height:600,scale:1,pixels:vec![255;800*600*4],
    },None);
    assert_eq!(state.shell_surfaces[&id].geometry,new);
    assert_eq!(state.home_work_area,Some(new),"app placement must adopt the newly configured Home size with its actual buffer");
    assert!(!state.layer_resizes.contains_key(&id));
    assert!(crate::windows::home_content_rect(&state).unwrap().x >= 640);
}

#[test]
fn bl501_absolute_click_stays_on_the_visible_unmirrored_primary_pixel() {
    let mut state=CompositorState::new(config("A",(640,480)));
    state.register_secondary_output(config("B",(800,600)),(640,0));
    window(&mut state,5081,100,[250,0,0,255]);
    let frame=crate::shell::capture_screenshot(&state).unwrap();
    let pixel=&frame[(160*640+160)*4..(160*640+160)*4+4];
    assert!(pixel[0]>200 && pixel[2]<60,"the physical output shows the red client under the absolute input point");
    let mut seat=InputSeat::new_test(640,480);
    seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x:160.0,y:160.0 },
        CollectedEvent::PointerButton { button:0x110,pressed:true }],&mut state);
    assert_eq!(state.cursor_position,(160.0,160.0),"an output-local device point must stay aligned with the actual primary pixels");
    assert!(state.pending_pointer_events.iter().any(|e| matches!(e,
        PendingPointerEvent::Button(0x110,true,_,_,Some(WindowId(5081))))));
}
