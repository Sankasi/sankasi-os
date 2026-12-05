//! BL1284: measure the production volume master, not control constants. (Thumb: look-and-feel section 2.4, 16 px, r8; the
//! coordinator ruled on 29 Nov that this supersedes BL1428/BL1284's r10.)
use super::*;
use sankasi_ui::theme::Theme;
use crate::text::TextRenderer;

fn white(p: tiny_skia::PremultipliedColorU8) -> bool {
    p.alpha() == 255 && p.red() >= 253 && p.green() >= 253 && p.blue() >= 253
}
#[test]
fn bl1284_real_volume_master_has_rx8_pill_and_r8_circular_thumb() {
    let mut text = TextRenderer::new(13.);
    for theme in [Theme::dark(),Theme::light()] {
        for scale in [1.0_f32,1.25,1.5,2.0] {
            let t = crate::volume_slider::volume_track(200.);
            let cy = t.row_top + t.row_h/2.;
            for level in [0_u8,1,25,50,75,99,100] {
                for muted in [false,true] {
                    let mut pm=Pixmap::new((200.*scale) as u32,(116.*scale) as u32).unwrap();
                    draw_volume_master(&mut text,&mut pm,&theme,200.,level,muted,scale);
                    let value=if muted {0.} else {level as f32/100.};
                    let cx=(t.x+t.w*value).clamp(t.x+10.,t.x+t.w-10.);
                    let probe=[t.x+t.w*0.25,t.x+t.w*0.75].into_iter()
                        .max_by(|a,b|(a-cx).abs().total_cmp(&(b-cx).abs())).unwrap();
                    let rows=((cy-12.)*scale) as u32..((cy+12.)*scale) as u32;
                    let painted:Vec<_>=rows.filter(|y|pm.pixel((probe*scale) as u32,*y).unwrap().alpha()>0).collect();
                    let height=painted.last().unwrap()-painted[0]+1;
                    assert!((height as f32-20.*scale).abs()<=1.,
                        "BL1284 volume track must be 20px high (rx10 capsule, BL2805: section 2.4), measured {} at scale={scale}",height as f32/scale);
                    let mut xs=Vec::new();let mut ys=Vec::new();
                    for y in ((cy-12.)*scale) as u32..((cy+12.)*scale).ceil() as u32 {
                        for x in ((t.x-1.)*scale) as u32..((t.x+t.w+1.)*scale).ceil() as u32 {
                            let p=pm.pixel(x,y).unwrap();
                            let (lx,ly)=((x as f32+0.5)/scale,(y as f32+0.5)/scale);
                            let circle=((lx-cx).hypot(ly-cy)-8.)*scale;
                            if circle < -1. {assert!(white(p),"thumb must cover radius8 interior at ({lx},{ly}), scale={scale}");}
                            if circle > 1. {assert!(!white(p),"thumb must be circular, no square corners at ({lx},{ly}), scale={scale}");}
                            if white(p) {xs.push(x);ys.push(y);}
                            // Exclude the thumb and its soft shadow; compare both track
                            // endcaps to an independent radius8 capsule signed distance.
                            if (lx-cx).abs()>12. {
                                let cap_x=lx.clamp(t.x+10.,t.x+t.w-10.);
                                let distance=((lx-cap_x).hypot(ly-cy)-10.)*scale;
                                if distance < -1. {assert_eq!(p.alpha(),255,"pill interior must be opaque");}
                                if distance > 1. {assert_eq!(p.alpha(),0,"track corner must follow rx10 circle, not a rectangle");}
                            }
                        }
                    }
                    let width=xs.iter().max().unwrap()-xs.iter().min().unwrap()+1;
                    let thumb_h=ys.iter().max().unwrap()-ys.iter().min().unwrap()+1;
                    assert!((width as f32-16.*scale).abs()<=2. && (thumb_h as f32-16.*scale).abs()<=2.,
                        "actual white thumb diameter must be 16px: {width}x{thumb_h} at scale={scale}");
                    let colour = |x:f32| {let p=pm.pixel((x*scale) as u32,(cy*scale) as u32).unwrap();[p.red(),p.green(),p.blue()]};
                    let filled=t.x+t.w*value*0.5;
                    if value>0.2 && (filled-cx).abs()>12. {
                        assert_eq!(colour(filled),theme.token("accent").unwrap(),"filled track retains the accent role");
                    }
                    let unfilled=t.x+t.w*(value+(1.-value)*0.5);
                    if value<0.8 && (unfilled-cx).abs()>12. {
                        let expected=sankasi_toolkit::anim::mix(sankasi_toolkit::controls::raised(&theme),theme.fg,0.16);
                        assert_eq!(colour(unfilled),expected,"unfilled track retains the shared neutral material");
                    }
                    assert!(t.contains(cx,cy));
                    assert_eq!(t.level_at(t.x),0);assert_eq!(t.level_at(t.x+t.w),100);
                    eprintln!("BL1284 dark={} scale={scale} level={level} muted={muted}: track_height={height} thumb={width}x{thumb_h}",theme.dark);
                    if (!muted && [0,50,100].contains(&level)) || (muted && level==50) {
                        if let Ok(root)=std::env::var("SANKASI_BL1284_EVIDENCE_DIR") {
                            std::fs::create_dir_all(&root).unwrap();
                            let mut frame=Pixmap::new(pm.width(),pm.height()).unwrap();
                            draw_popup_chrome(&mut frame,&theme,10.,scale);
                            draw_volume_master(&mut text,&mut frame,&theme,200.,level,muted,scale);
                            frame.save_png(std::path::Path::new(&root).join(format!("volume-{}-{scale}x-{level:03}-muted-{muted}.png",if theme.dark {"dark"}else{"light"}))).unwrap();
                        }
                    }
                }
            }
        }
    }
}
