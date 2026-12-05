//! Deleting a workspace must carry its clients to the fallback workspace's monitor.
use sankasi_compositor::{output_workspaces, windows, shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId}};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { physical_size: (640,480), scale: 1.0, ..Default::default() });
    s.outputs.push(OutputInfo { id: OutputId(17), config: OutputConfig { physical_size: (800,600), scale: 1.25, ..Default::default() }, position: (640,100), active: true, primary: false });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (5.0,5.0);
    assert!(windows::set_workspace_output(&mut s, 0, Some(OutputId(0))));
    assert!(windows::set_workspace_output(&mut s, 2, Some(OutputId(17))));
    assert!(output_workspaces::switch(&mut s, 1, 2));
    assert!(output_workspaces::switch(&mut s, 0, 0));
    s
}
fn add(s: &mut CompositorState, id: WindowId, workspace: usize) {
    windows::add_window(s, id, "workspace removal".into(), Rect { x:80,y:90,width:160,height:120 }, "bl572-removal".into());
    let w = s.windows.get_mut(&id).unwrap();
    w.geometry = Rect { x:80,y:90,width:160,height:120 };
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.client_pixels = Some(ClientBufferPixels { width:160,height:120,scale:1,pixels:[36,160,72,255].repeat(160*120) });
    windows::set_window_workspace(s,id,Some(workspace));
    s.motion.active.clear();
}
#[test]
fn bl572_deleted_workspace_clients_follow_bound_fallback_and_other_monitor_stays_local() {
    for (removed, fallback, destination) in [(1,0,0),(0,2,1)] {
        for minimized in [false,true] {
            let mut s = state();
            let id = WindowId(10);
            if removed == 1 { assert!(windows::set_workspace_output(&mut s,1,Some(OutputId(17)))); }
            add(&mut s,id,removed);
            s.windows.get_mut(&id).unwrap().minimized = minimized;
            let peer = WindowId(11);
            add(&mut s,peer,2);
            s.windows.get_mut(&peer).unwrap().geometry.x += 220;
            let peer_geometry = s.windows[&peer].geometry;
            // Deletion uses the global active workspace as its fallback.
            assert!(output_workspaces::switch(&mut s,destination,fallback));
            let seq = s.windows[&id].client_seq;
            s.pending_configure.clear();
            assert!(windows::remove_workspace(&mut s,removed));
            let new_fallback = fallback - usize::from(fallback > removed);
            assert_eq!(windows::window_workspace(&s,id),new_fallback);
            assert_eq!(output_workspaces::window_output(&s,id),destination,"deleted workspace {removed}: clients must move to bound fallback {fallback}");
            assert_eq!(s.windows[&id].minimized,minimized);
            assert_eq!(s.windows[&id].client_seq,seq,"moving must not fabricate a client repaint");
            assert_eq!(s.windows[&peer].geometry,peer_geometry,"unrelated monitor client must not move");
            assert!(s.pending_configure.iter().any(|(window,..)| *window == id));
            for output in 0..2 {
                let view = output_workspaces::snapshot(&s,output).unwrap();
                assert!(view.active.is_some(),"output {output} must select an available local workspace after deletion");
            }
            {
                let old = s.enter_output_view(destination).unwrap();
                let geometry = s.windows[&id].geometry;
                let (pw,_) = s.output.physical_size;
                let (x,y) = ((geometry.x+20) as f64 * s.output.scale as f64,(geometry.y+20) as f64 * s.output.scale as f64);
                let image = capture_screenshot(&s).unwrap();
                let pixel = ((y as u32 * pw + x as u32)*4) as usize;
                if minimized { assert_ne!(&image[pixel..pixel+4], &[36,160,72,255], "minimized client remains hidden after moving"); }
                else { assert_eq!(&image[pixel..pixel+4], &[36,160,72,255],"fallback output must paint moved client"); }
                if !minimized {
                    image::save_buffer(std::env::temp_dir().join(format!("bl572-removal-output{destination}-dev.png")), &image, pw, s.output.physical_size.1, image::ColorType::Rgba8).unwrap();
                }
                s.leave_output_view(old);
            }
        }
    }
}

#[test]
fn bl572_deletion_selects_a_workspace_available_on_each_monitor() {
    let mut s = state();
    assert!(output_workspaces::switch(&mut s,1,2));
    assert!(windows::remove_workspace(&mut s,0));
    let left = output_workspaces::snapshot(&s,0).unwrap();
    assert!(left.active.is_some(), "left monitor must fall back to a workspace it can display, rather than right-bound workspace 2");
    assert_eq!(left.ids[left.active.unwrap()],0,"prefer the first remaining local workspace when the global fallback belongs elsewhere");
    assert_eq!(output_workspaces::active(&s,1),1,"the right monitor keeps its original workspace after renumbering");
}

#[test]
fn bl572_refused_workspace_deletion_never_moves_clients_or_monitor_selections() {
    let mut s = state();
    let id = WindowId(30);
    add(&mut s,id,2);
    let geometry = s.windows[&id].geometry;
    let views = s.output_workspaces.clone();
    s.pending_configure.clear();
    for invalid in [0,usize::MAX] {
        assert!(!windows::remove_workspace(&mut s,invalid));
        assert_eq!(s.windows[&id].geometry,geometry);
        assert_eq!(s.output_workspaces,views);
        assert_eq!(windows::window_workspace(&s,id),2);
        assert!(s.pending_configure.is_empty());
    }
}
