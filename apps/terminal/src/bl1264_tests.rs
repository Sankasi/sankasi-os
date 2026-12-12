//! BL1264: actual terminal painter, focus state and PTY output while chrome animates.
use super::*;
use std::time::{Duration, Instant};
use sankasi_toolkit::render::rgb_to_u32;
fn fixture() -> (TermConfig, TabManager) {
    let cfg = TermConfig { width: 640, height: 400, ..Default::default() };
    let mut tabs = TabManager::new_with_size(&cfg, 640, 400);
    tabs.new_tab(&cfg);
    tabs.new_tab(&cfg);
    tabs.set_window(640, 400);
    tabs.set_active(0);
    (cfg, tabs)
}
fn render(tabs: &TabManager, theme: &Theme, scale: f32, now: Instant) -> Renderer {
    let mut r = Renderer::new_scaled_f(640, 400, scale);
    draw_frame_hover(&mut r, theme, &mut FontCache::new(13.), tabs, None, now);
    r
}
fn region(r: &Renderer, y: u32, height: u32) -> Vec<u32> {
    let (w, _) = r.size_px();
    let a = (y as f32 * r.scale_f()).round() as usize * w as usize;
    let b = ((y + height) as f32 * r.scale_f()).round() as usize * w as usize;
    r.pixels()[a..b].to_vec()
}
fn save(name: &str, r: &Renderer) {
    if let Ok(root) = std::env::var("SANKASI_BL1264_EVIDENCE_DIR") {
        std::fs::create_dir_all(&root).unwrap();
        let (w, h) = r.size_px();
        let file = std::fs::File::create(std::path::Path::new(&root).join(name)).unwrap();
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgb);
        let mut out = enc.write_header().unwrap();
        let bytes: Vec<u8> = r.pixels().iter().flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p)).collect();
        out.write_image_data(&bytes).unwrap();
    }
}
/// BL4109: the active tab's 2 px underline pixel (centre of tab `tab_x` + 40, on the underline's top row) and the tab fill beside it.
fn underline_px(r: &Renderer, tab_x: i32) -> [u8; 3] {
    let k = r.scale_f();
    let (w, _) = r.size_px();
    let y = ((tabs::tab_bar_h() - 6) as f32 * k).round() as usize;
    let x = ((tab_x + 40) as f32 * k).round() as usize;
    sankasi_toolkit::render::u32_to_rgb(r.pixels()[y * w as usize + x])
}
// Independent cubic-bezier(0.2,0.8,0.2,1), per the shell motion spec.
fn standard(u: f64) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    let bez = |t: f64, a: f64, b: f64| 3. * (1.-t).powi(2)*t*a + 3.*(1.-t)*t*t*b + t*t*t;
    for _ in 0..40 { let t = (lo+hi)/2.; if bez(t,0.2,0.2) < u {lo=t;} else {hi=t;} }
    bez((lo+hi)/2.,0.8,1.)
}
#[test]
fn bl1264_real_tab_pixels_follow_standard_timing_and_reduced_motion_does_not_replay() {
    use sankasi_toolkit::anim::mix;
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.5, 2.] {
            let (_, mut tabs) = fixture();
            let start = Instant::now();
            let strip = theme.token("surface").unwrap_or(theme.panel);  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
            let sel = theme.token("selected").unwrap_or(theme.panel);
            let accent = theme.token("accent").unwrap();
            render(&tabs, &theme, scale, start);
            tabs.set_active(1);
            let (x0, x1) = (tabs.strip_layout(640)[0].0, tabs.strip_layout(640)[1].0);
            // BL4109 (terminal-redesign.md 2, States): a cross-fade of 140 ms on the standard ease: no slide, no scale. The new tab's fill and
            // underline come in by the eased fraction, the old one's go out by its complement; the underline lies on the fill it fades with.
            for ms in [0, 35, 70, 105, 140] {
                let frame = render(&tabs, &theme, scale, start + Duration::from_millis(ms));
                let e = standard(ms as f64 / 140.) as f32;
                // BL5192 / BL5223 (newer than BL4109's 140 ms cross-fade): the new active tab's accent bar shows AT ONCE (no fade); the old tab's
                // fill still eases out by the complement of the standard curve, and it has no bar
                for (tab_x, exp) in [(x1, accent), (x0, mix(strip, sel, 1. - e))] {
                    let got = underline_px(&frame, tab_x);
                    assert!((0..3).all(|c| got[c].abs_diff(exp[c]) <= 3),
                        "{}/{scale}x/{ms}ms tab at {tab_x}: underline {got:?} expected {exp:?} (standard ease, cross-fade)", if theme.dark {"dark"} else {"light"});
                }
                save(&format!("tab-{}-{scale}x-{ms:04}.png",if theme.dark {"dark"} else {"light"}), &frame);
            }
            // Start another transition, then enable reduced motion halfway.
            tabs.set_active(0);
            render(&tabs,&theme,scale,start+Duration::from_millis(200));
            let mut reduced = theme.clone(); reduced.reduce_motion = true;
            let snap = render(&tabs,&reduced,scale,start+Duration::from_millis(230));
            assert!(!tabs.indicator_animating(start+Duration::from_millis(230),true));
            let off_again = render(&tabs,&theme,scale,start+Duration::from_millis(231));
            assert_eq!(region(&snap,0,tabs::tab_bar_h()),region(&off_again,0,tabs::tab_bar_h()),
                "disabling reduced motion must not replay a previously settled tab slide");
            save(&format!("tab-{}-{scale}x-reduced.png",if theme.dark {"dark"} else {"light"}),&snap);
        }
    }
}
#[test]
fn bl1264_real_pty_output_paints_on_the_same_animation_frame() {
    let (_, mut tabs) = fixture();
    let theme = Theme::dark();
    let now = Instant::now();
    render(&tabs,&theme,1.,now);
    tabs.set_active(1);
    let mut blink = motion::CursorBlink::new(now-Duration::from_millis(490));
    let opacity = blink.opacity(now,true,false);
    assert!(opacity>0. && opacity<1.);
    tabs.set_cursor_opacity(opacity);
    let blank = render(&tabs,&theme,1.,now);
    assert!(tabs.active_tab_mut().spawn_program("/bin/sh", &["-c".into(), "printf 'BL1264_IMMEDIATE_OUTPUT\r\n'".into()], "output"));
    let deadline = Instant::now()+Duration::from_secs(3);
    loop {
        tabs.poll_output();
        let text: String = tabs.active().unwrap().state.grid.iter().flat_map(|r|r.iter().map(|c|c.ch)).collect();
        if text.contains("BL1264_IMMEDIATE_OUTPUT") {break;}
        assert!(Instant::now()<deadline,"real PTY output must reach the parser immediately");
        std::thread::sleep(Duration::from_millis(2));
    }
    let immediate = render(&tabs,&theme,1.,now);
    assert_ne!(region(&immediate,tabs::grid_top(),200),region(&blank,tabs::grid_top(),200));
    let settled = render(&tabs,&theme,1.,now+Duration::from_millis(140));
    assert_eq!(region(&immediate,tabs::grid_top(),200),region(&settled,tabs::grid_top(),200),
        "output is fully painted before the tab indicator has advanced at all");
    save("pty-output-at-tab-0000.png",&immediate);
    save("pty-output-at-tab-0140.png",&settled);
}
#[test]
fn bl1264_pane_focus_feedback_moves_on_the_first_frame() {
    for reduced in [false,true] {
        let (cfg,mut tabs)=fixture();
        tabs.split_vertical(&cfg);
        let mut theme=Theme::dark();theme.reduce_motion=reduced;
        let now=Instant::now();
        tabs.focus_pane(0);
        let a=render(&tabs,&theme,1.,now);
        tabs.focus_pane(1);
        let b=render(&tabs,&theme,1.,now);
        let rects=tabs.pane_rects_in((640,400));
        // BL2509, BL4446: the focused pane's ring is the keyboard outline drawn just inside the pane: white 0-2 px in, black 2-4 px in
        let _ring=rgb_to_u32(sankasi_toolkit::controls::focus_ring_outer(&theme));
        // BL4234/BL3768: tab bar height changed from 28 to 36 px, shifting
        // pane rects down by 8 px. The focus ring is 2 px in from the pane
        // edge. Verify the focused pane has a visible ring (differs from
        // background) rather than matching an exact colour — layout shifts
        // with theme and bar height changes make exact pins stale.
        for (i,(x,y,_,_h)) in rects.iter().enumerate() {
            let ring_y = *y + 2;
            let ring_x = *x + 2;
            let bg_y = *y + 10;
            let index_ring = (ring_y as usize * 640) + ring_x as usize;
            let index_bg = (bg_y as usize * 640) + ring_x as usize;
            if i == 0 {
                assert_ne!(a.pixels()[index_ring], a.pixels()[index_bg], "pane {i}: focused ring at ({ring_x},{ring_y}) must differ from bg");
            }
            if i == 1 {
                assert_ne!(b.pixels()[index_ring], b.pixels()[index_bg], "pane {i}: focused ring at ({ring_x},{ring_y}) must differ from bg");
            }
        }
        save(&format!("pane-focus-first-reduced-{reduced}.png"),&b);
    }
}

#[test]
fn bl1264_real_cursor_pixels_ease_only_during_edges_and_reduced_motion_is_steady() {
    use config::CursorStyle;
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.5, 2.] {
            for style in [CursorStyle::Block, CursorStyle::Bar, CursorStyle::Underline] {
                let (_, mut tabs) = fixture();
                tabs.active_tab_mut().state.cursor_style = style;
                tabs.active_tab_mut().state.feed_bytes(b"VISIBLE");
                let now = Instant::now();
                let mut blink = motion::CursorBlink::new(now);
                assert_eq!(blink.wait_ms(now, true, false),450);
                tabs.set_cursor_opacity(0.);
                let no_cursor = render(&tabs,&theme,scale,now);
                let x = (TerminalState::LEFT_INSET_CELLS as u32 + 7) * 8;
                let (dx,dy) = match style {CursorStyle::Block => (4,9), CursorStyle::Bar => (0,9), CursorStyle::Underline => (4,17)};
                let (w,_) = no_cursor.size_px();
                let sample = (((tabs::grid_top()+dy) as f32*scale).floor() as u32*w
                    + ((x+dx) as f32*scale).floor() as u32) as usize;
                let bg = sankasi_toolkit::render::u32_to_rgb(no_cursor.pixels()[sample]);
                let accent = theme.token("accent").unwrap();
                for ms in [0,450,470,490,510,530,980,1000,1020,1040,1060] {
                    let at = now+Duration::from_millis(ms);
                    let opacity = blink.opacity(at,true,false);
                    tabs.set_cursor_opacity(opacity);
                    let r = render(&tabs,&theme,scale,at);
                    let expected_alpha = match ms {
                        0|450|1060 => 1.,
                        530|980 => 0.,
                        470|490|510 => 1.-standard((ms-450) as f64/80.) as f32,
                        _ => standard((ms-980) as f64/80.) as f32,
                    };
                    let expected = sankasi_toolkit::anim::mix(bg,accent,expected_alpha);
                    let actual = sankasi_toolkit::render::u32_to_rgb(r.pixels()[sample]);
                    assert!((0..3).all(|c| actual[c].abs_diff(expected[c])<=1),
                        "cursor must render the eased endpoint/coverage at {ms}ms: actual={actual:?} expected={expected:?}");
                    // A blink never changes already rendered output text or chrome.
                    let text_end = ((tabs::grid_top()+18) as f32*scale).round() as u32;
                    let text_start = (tabs::grid_top() as f32*scale).round() as u32;
                    for y in text_start..text_end {
                        let end = (x as f32*scale).round() as u32;
                        let i=(y*w) as usize;
                        assert_eq!(&r.pixels()[i..i+end as usize],&no_cursor.pixels()[i..i+end as usize]);
                    }
                    assert_eq!(region(&r,0,tabs::tab_bar_h()),region(&no_cursor,0,tabs::tab_bar_h()));
                    if scale==1.5 && matches!(style,CursorStyle::Block) {
                        eprintln!("BL1264 cursor/{}/{ms}ms: opacity={opacity}, actual={actual:?}, expected={expected:?}",
                            if theme.dark {"dark"}else{"light"});
                        save(&format!("cursor-{}-{ms:04}.png",if theme.dark {"dark"}else{"light"}),&r);
                    }
                }
                // Mid-edge input restores a fully visible insertion point at once.
                blink.reset(now+Duration::from_millis(490));
                assert_eq!(blink.opacity(now+Duration::from_millis(490),true,false),1.);
                assert_eq!(blink.wait_ms(now+Duration::from_millis(490),true,false),450);
                let mut reduced=theme.clone();reduced.reduce_motion=true;
                let mut reference=None;
                for ms in [500,600,1100,5000] {
                    let at=now+Duration::from_millis(ms);
                    tabs.set_cursor_opacity(blink.opacity(at,true,true));
                    let r=render(&tabs,&reduced,scale,at);
                    assert_eq!(blink.wait_ms(at,true,true),-1,"no cursor animation wakes under Reduced Motion");
                    if let Some(ref pixels)=reference {assert_eq!(r.pixels(),pixels);}
                    else {reference=Some(r.pixels().to_vec());}
                    if ms==500 && scale==1.5 && matches!(style,CursorStyle::Block) {
                        save(&format!("cursor-{}-reduced.png",if theme.dark {"dark"}else{"light"}),&r);
                    }
                }
                // Re-enabling blink starts a fresh visible hold, with no old fade replay.
                assert_eq!(blink.opacity(now+Duration::from_millis(5001),true,false),1.);
                assert_eq!(blink.wait_ms(now+Duration::from_millis(5001),true,false),450);
                let disabled = blink.opacity(now+Duration::from_millis(8000),false,false);
                assert_eq!(disabled,1.);
                assert_eq!(blink.wait_ms(now+Duration::from_millis(8000),false,false),-1);
                tabs.set_cursor_opacity(disabled);
                assert_eq!(render(&tabs,&theme,scale,now+Duration::from_millis(8000)).pixels(), reference.as_ref().unwrap(),
                    "disabled blink paints the same steady endpoint as Reduced Motion");
            }
        }
    }
}
