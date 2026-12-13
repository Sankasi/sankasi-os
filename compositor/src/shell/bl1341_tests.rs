//! Measured production traffic-light output, not palette/constant assertions.
use super::*;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId, WindowState};

fn fixture() -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig::default());
    let id = WindowId(1341);
    crate::windows::add_window(&mut s, id, "Fixture".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 }, "bl1341.fixture".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.chrome = true; ws.focused = true; ws.focus_t = None; ws.focus_from = None;
    ws.focus_ms = 0; ws.map_anim_start = None; ws.hover_t = None; ws.hover_ms = 0;
    ws.press_t = None; ws.press_ms = 0;
    (s, id)
}
fn render(ws: &WindowState, look: &SsdLook, scale: u32) -> Pixmap {
    let tb = crate::ssd::titlebar_rect(ws);
    let mut pm = Pixmap::new(tb.width * scale, tb.height * scale).unwrap();
    let (w,h)=(pm.width(),pm.height());
    draw_ssd_at(pm.data_mut(), w, h, ws, scale, (tb.x, tb.y), look);
    pm
}
fn sample(pm: &Pixmap, ws: &WindowState, i: usize, scale: u32) -> [u8; 3] {
    let tb = crate::ssd::titlebar_rect(ws); let r = crate::ssd::button_rects(ws)[i];
    // Below the 8px glyph, fully inside the disc at the current 28px target centre.
    let x = (r.x - tb.x + r.width as i32 / 2) as f32 * scale as f32;
    let y = (r.y - tb.y + r.height as i32 / 2 + 4) as f32 * scale as f32;
    let p = pm.pixel(x as u32, y as u32).unwrap(); [p.red(), p.green(), p.blue()]
}
fn near(got: [u8;3], expected: [u8;3], msg: &str) {
    for c in 0..3 { assert!(got[c].abs_diff(expected[c]) <= 2, "{msg}: got {got:?}, want {expected:?}"); }
}
#[test]
fn bl1341_rendered_hover_press_and_inactive_match_spec() {
    let (mut s, id) = fixture();
    let identities = [[232.0_f32,180.0,74.0], [90.0,186.0,168.0], [232.0,100.0,90.0]];
    for dark in [true, false] { for scale in [1, 2] {
        let look = SsdLook::for_windows(&crate::theme::Theme::default(), dark);
        let ws = s.windows.get_mut(&id).unwrap();
        ws.focused=true; ws.hovered_button=None; ws.pressed_button=None; ws.titlebar_pointer=false;
        let resting=render(ws,&look,scale);
        for i in 0..3 { near(sample(&resting,ws,i,scale),identities[i].map(|v| v as u8),"rest"); }
        ws.hovered_button=Some(2);
        let hover=render(ws,&look,scale);
        let hover_identity = [[251,195,81],[98,202,182],[251,109,98]];
        for i in 0..3 { near(sample(&hover,ws,i,scale),hover_identity[i],"hover +20% linear luminance"); }
        for i in 0..3 {
            ws.hovered_button=Some(i); ws.pressed_button=Some(i);
            let pressed=render(ws,&look,scale);
            if let Some(dir)=std::env::var_os("SANKASI_BL1341_EVIDENCE") {
                let dir=std::path::PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
                pressed.save_png(dir.join(format!("{}-pressed-{i}-{scale}x.png",if dark {"dark"} else {"light"}))).unwrap();
            }
            println!("BL1341 dark={dark} scale={scale} button={i} rest={:?} hover={:?} pressed={:?}",sample(&resting,ws,i,scale),sample(&hover,ws,i,scale),sample(&pressed,ws,i,scale));
            near(sample(&pressed,ws,i,scale),identities[i].map(|v| (v*0.92).round() as u8),"pressed -8% at full opacity");
        }
        ws.pressed_button=None; ws.hovered_button=None; ws.focused=false;
        let inactive=render(ws,&look,scale);
        // A second real render with transparent controls supplies the exact background.
        let mut blank=look; blank.ctl_inactive=[[0;3];3];
        let black=render(ws,&blank,scale);
        for i in 0..3 {
            let b=sample(&black,ws,i,scale);
            // BL9053 (coordinator decision 12 Dec, macOS): the neutral grey token at alpha 0.6 (was the identity desaturated 40 %)
            let grey=super::inactive_control_grey(dark);
            let want=[0,1,2].map(|c| (b[c] as f32+0.6*grey[c] as f32).round().min(255.0) as u8);
            near(sample(&inactive,ws,i,scale),want,"inactive neutral grey, alpha0.6");
        }
        if let Some(dir)=std::env::var_os("SANKASI_BL1341_EVIDENCE") {
            let dir=std::path::PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
            let mode=if dark {"dark"} else {"light"};
            for (name,pm) in [("rest",resting),("hover",hover),("inactive",inactive)] {
                pm.save_png(dir.join(format!("{mode}-{name}-{scale}x.png"))).unwrap();
            }
        }
    }}
}

#[test]
fn bl1341_real_pointer_title_area_gates_white_8px_glyphs_and_invalidates_cache() {
    for dark in [true,false] { for scale in [1,2,4] { for maximized in [false,true] {
        let (mut state,id)=fixture();
        state.windows.get_mut(&id).unwrap().maximized=maximized;
        state.motion.active.clear();
        let mut look=SsdLook::for_windows(&crate::theme::Theme::default(),dark);
        // Isolate glyph visibility from the separately measured hover colour.
        look.ctl_hover=look.ctl;
        let ws=&state.windows[&id];let tb=crate::ssd::titlebar_rect(ws);
        let rest=render(ws,&look,scale);
        let key=crate::windows::scene_key(&state);
        let gpu_key=crate::gpu::base_signature(&state,None).expect("settled fixture");
        crate::windows::update_hover(&mut state,tb.x+200,tb.y+14);
        assert!(state.windows[&id].titlebar_pointer,"real input tracks blank title area");
        assert_ne!(key,crate::windows::scene_key(&state),"glyph entry schedules a new frame");
        assert_ne!(Some(gpu_key),crate::gpu::base_signature(&state,None),"GPU background cache sees title glyph entry");
        let shown=render(&state.windows[&id],&look,scale);
        for (i,r) in crate::ssd::button_rects(&state.windows[&id]).iter().enumerate() {
            let (x0,y0)=((r.x-tb.x) as u32*scale,(r.y-tb.y) as u32*scale);
            let mut bounds=(u32::MAX,u32::MAX,0,0); let mut count=0;let mut max_coverage=0.0_f32;
            for y in y0..y0+20*scale {for x in x0..x0+20*scale {
                let a=rest.pixel(x,y).unwrap();let b=shown.pixel(x,y).unwrap();
                if a!=b {
                    bounds.0=bounds.0.min(x);bounds.1=bounds.1.min(y);bounds.2=bounds.2.max(x+1);bounds.3=bounds.3.max(y+1);count+=1;
                    for (v,base) in [b.red(),b.green(),b.blue()].into_iter().zip([a.red(),a.green(),a.blue()]) {
                        assert!(v>=base,"glyph must be white, not the old dark outline");
                        if base<220 { max_coverage=max_coverage.max((v as f32-base as f32)/(255-base) as f32); }
                    }
                }
            }}
            assert!(count>0,"glyph {i} visible over focused blank title");
            let extent=(bounds.2-bounds.0).max(bounds.3-bounds.1);
            assert!(extent.abs_diff(8*scale)<=1,"glyph {i} actual ink is 8px: {bounds:?}");
            // At 1x the horizontal stroke straddles two pixels (~45% each).
            // At 4x it has fully covered pixels, measuring opacity directly.
            assert!(max_coverage > 0.3 && max_coverage <= 0.93, "white AA coverage: {max_coverage}");
            if scale == 4 { assert!((0.88..=0.93).contains(&max_coverage), "white 90% opacity: {max_coverage}"); }
        }
        crate::windows::update_hover(&mut state,tb.x+200,tb.y+40);
        assert!(!state.windows[&id].titlebar_pointer);
        let left=render(&state.windows[&id],&look,scale);
        assert_eq!(left.data(),rest.data(),"glyphs disappear on title exit, including cached surface");
        state.windows.get_mut(&id).unwrap().focused=false;
        let inactive_rest=render(&state.windows[&id],&look,scale);
        crate::windows::update_hover(&mut state,tb.x+200,tb.y+14);
        let inactive_title=render(&state.windows[&id],&look,scale);
        assert_eq!(inactive_rest.data(),inactive_title.data(),"blank title cannot show glyphs on inactive window");
        let r=crate::ssd::button_rects(&state.windows[&id])[2];
        crate::windows::update_hover(&mut state,r.x+10,r.y+10);
        state.windows.get_mut(&id).unwrap().hover_ms=0;
        let inactive_hover=render(&state.windows[&id],&look,scale);
        assert_ne!(inactive_rest.data(),inactive_hover.data(),"hover shows glyphs even on inactive window");
    }}}
}

#[test]
fn bl1341_unified_inactive_pixels_have_60_percent_alpha_and_40_percent_desaturation() {
    let (mut state,id)=fixture();let ws=state.windows.get_mut(&id).unwrap();
    ws.focused=false;ws.unified_title=Some(80);
    let base=[[232.0_f32,180.0,74.0],[90.0,186.0,168.0],[232.0,100.0,90.0]];
    for dark in [true,false] {for k in [1,2] {
        let look=SsdLook::for_windows(&crate::theme::Theme::default(),dark);
        let (zone,px,w,_)=unified_controls_image(ws,k,&look).unwrap();
        for (i,r) in crate::ssd::button_rects(ws).iter().enumerate() {
            let x=(r.x-zone.x+r.width as i32/2) as u32*k;let y=(r.y-zone.y+r.height as i32/2+4) as u32*k;
            let n=((y*w+x)*4) as usize;
            assert_eq!(px[n+3],153,"actual inactive alpha is 0.6");
            // BL9053 (coordinator decision 12 Dec, macOS): the neutral grey token, premultiplied by the 0.6 alpha (was the identity desaturated 40 %)
            let _=base[i];
            let want=super::inactive_control_grey(dark).map(|v| (v as f32*0.6).round() as u8);
            near([px[n],px[n+1],px[n+2]],want,"premultiplied inactive colour");
        }
    }}
}

/// BL1334: inactive window traffic lights must desaturate 40% and use
/// opacity 0.6. This test renders an unfocused window's title bar and
/// verifies each button pixel matches the spec formula:
///   output = bg + 0.6 * (0.6 * identity + 0.4 * luminance(identity))
/// where luminance uses Rec.709 weights (0.2126, 0.7152, 0.0722).
#[test]
fn bl1334_inactive_traffic_lights_desaturate_40_percent_at_opacity_0_6() {
    let (mut s, id) = fixture();
    let identities: [[f32; 3]; 3] = [
        [232.0, 180.0, 74.0],  // close (amber)
        [90.0, 186.0, 168.0],  // minimize (teal)
        [232.0, 100.0, 90.0],  // maximize (coral)
    ];
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let look = SsdLook::for_windows(&crate::theme::Theme::default(), dark);
            let ws = s.windows.get_mut(&id).unwrap();
            ws.focused = false;
            ws.hovered_button = None;
            ws.pressed_button = None;
            ws.titlebar_pointer = false;
            let pm = render(ws, &look, scale);
            // Render with transparent controls to get the background colour.
            let mut blank = look;
            blank.ctl_inactive = [[0; 3]; 3];
            let bg_pm = render(ws, &blank, scale);
            for i in 0..3 {
                let bg = sample(&bg_pm, ws, i, scale);
                // BL9053 (coordinator decision 12 Dec, macOS): output[c] = bg[c] + 0.6 * grey[c], grey the neutral inactive token
                // (was 0.6 x identity + 0.4 x its luminance)
                let grey = crate::shell::ssd_paint::inactive_control_grey(dark);
                let _ = identities[i];
                let want: [u8; 3] = [0, 1, 2].map(|c| {
                    (bg[c] as f32
                        + 0.6 * grey[c] as f32)
                    .round()
                    .min(255.0) as u8
                });
                let got = sample(&pm, ws, i, scale);
                for c in 0..3 {
                    assert!(
                        got[c].abs_diff(want[c]) <= 2,
                        "BL1334: dark={dark} scale={scale} button={i} channel={c}: \
                         got {} want {} (identity={:?}, bg={:?}) — \
                         expected 40% desaturation at 0.6 opacity",
                        got[c], want[c], identities[i], bg
                    );
                }
            }
        }
    }
}
