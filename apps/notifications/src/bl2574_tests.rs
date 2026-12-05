//! BL2574 (docs/design/audio-usb-devices.md): the three toasts of a USB drive, drawn on real frames: mounted (plug, title, the mount path in
//! mono, ghost Open and Eject right-aligned), writing (spinner or progress bar with its percentage, Eject out of reach at 40 %) and
//! safe to remove (the tick in a circle, one line, no buttons, gone after 3 s). The hints a sender uses turn a Notify call into the card.
use super::*;
use crate::model::{Card, NotificationStore, Urgency, CARD_MOUNTED, CARD_SAFE, CARD_WRITING};

fn card_toast(summary: &str, body: &str, actions: &[&str], card: Card, expire: i32) -> (Renderer, model::Notification, (i32, i32, u32, u32), Theme, FontCache) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let store = NotificationStore::new_ephemeral();
    let (id, _) = store.add_full("Files".into(), summary.into(), body.into(), String::new(), Urgency::Normal, actions.iter().map(|a| a.to_string()).collect(), expire);
    store.set_card(id, Some(card.clone()));
    let n = store.display_toasts()[0].0.clone();
    assert_eq!(n.card.as_ref(), Some(&card));
    let mut buf = Renderer::new(layer_ui::SURFACE_W, layer_ui::SURFACE_H);
    draw_toasts_at(&mut buf, &theme, &mut font, &store, &std::collections::HashMap::new());
    let rect = layer_ui::card_rects_full(1, layer_ui::SURFACE_W, &[1000], false, &[], &[toast_extra_h(&n, false)])[0];
    (buf, n, rect, theme, font)
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * layer_ui::SURFACE_W + x as u32) as usize])
}

fn differs(buf: &Renderer, r: (i32, i32, i32, i32), from: [u8; 3]) -> usize {
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| at(buf, x, y) != from).count()
}

fn mounted() -> Card {
    Card { kind: CARD_MOUNTED.into(), progress: None, path: "/run/media/robin/SANDISK".into(), eject_disabled: false }
}

#[test]
fn bl2574_mounted_has_the_plug_the_path_in_mono_and_two_ghost_buttons_right_aligned() {
    let (buf, n, rect, theme, font) = card_toast("USB Drive Mounted", "", &["open", "Open", "eject", "Eject"], mounted(), 8000);
    assert_eq!(rect.3, 98, "12 + 20 + 18 + 8 + 28 + 12");
    let surface = at(&buf, rect.0 + rect.2 as i32 / 2, rect.1 + 4);
    let widths: Vec<i32> = ["Open", "Eject"].iter().map(|l| font.measure(l) as i32).collect();
    let rects = toast_action_rects_for(&n, rect, &widths);
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[1].0 + rects[1].2 as i32, rect.0 + rect.2 as i32 - 16, "right-aligned, 16 px from the edge");
    assert_eq!(rects[0].0 + rects[0].2 as i32 + 8, rects[1].0, "8 px between the buttons");
    for r in &rects {
        assert_eq!((r.3, r.1 + 28 + 12), (28, rect.1 + rect.3 as i32), "28 px high, 12 px from the bottom");
        assert!(r.2 >= 64, "at least 64 px wide");
        // the 1 px border stroke: the top edge row is not the card face, one px inside it is (ghost: no fill)
        let mx = r.0 + r.2 as i32 / 2 - 14;
        assert_ne!(at(&buf, mx, r.1), at(&buf, mx, r.1 + 1), "{r:?}: a 1 px stroke");
        assert!(differs(&buf, (r.0 + 8, r.1 + 4, r.2 as i32 - 16, 20), at(&buf, mx, r.1 + 1)) > 20, "the label is drawn");
    }
    // the plug in the 18 px slot, the title, and the mono path under it
    assert!(differs(&buf, (rect.0 + 16, rect.1 + 13, 18, 18), surface) > 20, "the plug glyph");
    assert!(differs(&buf, (rect.0 + 42, rect.1 + 12, 150, 18), surface) > 60, "the title");
    assert!(differs(&buf, (rect.0 + 42, rect.1 + 32, 180, 16), surface) > 60, "the path");
    // the label colour is the action ink, not the primary text colour
    let ink = theme.token("text_link_on_glass").or_else(|| theme.token("text_action")).unwrap();
    let mut hits = 0;
    for y in rects[0].1..rects[0].1 + 28 {
        for x in rects[0].0..rects[0].0 + rects[0].2 as i32 {
            if at(&buf, x, y).iter().zip(ink).all(|(a, b)| a.abs_diff(b) <= 20) {
                hits += 1;
            }
        }
    }
    assert!(hits > 5, "the Open label is in the action ink ({hits} px)");
    assert_eq!(toast_action_keys(&n), vec!["open".to_string(), "eject".to_string()]);
}

#[test]
fn bl2574_writing_shows_the_bar_and_percentage_or_the_spinner_and_eject_is_out_of_reach() {
    let writing = |p: Option<u8>| Card { kind: CARD_WRITING.into(), progress: p, path: String::new(), eject_disabled: true };
    // determinate: 200 x 6 pill, accent fill to 62 %, the rest in `border`, the percentage after it
    let (buf, n, rect, theme, mut font) = card_toast("Writing\u{2026} do not remove", "", &[], writing(Some(62)), 8000);
    assert_eq!(rect.3, 104);
    let (bx, by) = (rect.0 + 42, rect.1 + 12 + 20 + 8 + 5);
    let accent = theme.token("accent").unwrap();
    let border = theme.token("border").unwrap();
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 6);
    assert!(near(at(&buf, bx + 20, by + 3), accent), "filled part: {:?}", at(&buf, bx + 20, by + 3));
    assert!(near(at(&buf, bx + 190, by + 3), border), "unfilled part: {:?}", at(&buf, bx + 190, by + 3));
    assert!(near(at(&buf, bx + 123, by + 3), accent) && near(at(&buf, bx + 130, by + 3), border), "the fill ends at 62 % of 200 px");
    let surface = at(&buf, rect.0 + rect.2 as i32 / 2, rect.1 + 4);
    assert!(differs(&buf, (bx + 208, rect.1 + 12 + 20 + 8, 40, 16), surface) > 20, "the percentage");
    // Eject: one button, out of reach: its ring and label are the 40 % mix, not the live ones
    let w = [font.measure("Eject") as i32];
    let eject = toast_action_rects_for(&n, rect, &w)[0];
    let ring = at(&buf, eject.0 + eject.2 as i32 / 2 - 14, eject.1);
    let (mbuf, _, mrect, _, _) = card_toast("USB Drive Mounted", "", &["open", "Open", "eject", "Eject"], mounted(), 8000);
    let live = toast_action_rects_for(&crate::model::Notification { card: Some(mounted()), ..n.clone() }, mrect, &[font.measure("Open") as i32, font.measure("Eject") as i32])[1];
    let live_ring = at(&mbuf, live.0 + live.2 as i32 / 2 - 14, live.1);
    assert_ne!(ring, live_ring, "the disabled button's stroke is fainter");
    let (r0, l0) = (ring.iter().map(|v| *v as i32).sum::<i32>(), live_ring.iter().map(|v| *v as i32).sum::<i32>());
    let face = at(&buf, eject.0 + eject.2 as i32 / 2 - 14, eject.1 + 1).iter().map(|v| *v as i32).sum::<i32>();
    assert!((r0 - face).abs() < (l0 - face).abs() + 1, "closer to the face than the live ring is");
    assert!(toast_action_keys(&n).is_empty(), "nothing to press while writing");
    // indeterminate: no bar, the 18 px spinner instead, accent, turning
    let (sbuf, _, srect, _, _) = card_toast("Writing\u{2026} do not remove", "", &[], writing(None), 8000);
    let sc = at(&sbuf, srect.0 + 16 + 9, srect.1 + 13 + 9 - 8);
    let _ = sc;
    let mut accent_px = 0;
    for y in srect.1 + 13..srect.1 + 31 {
        for x in srect.0 + 16..srect.0 + 34 {
            if near(at(&sbuf, x, y), accent) {
                accent_px += 1;
            }
        }
    }
    assert!(accent_px > 25, "the spinner arc is drawn in the accent ({accent_px} px)");
    assert_eq!(differs(&sbuf, (srect.0 + 42 + 150, srect.1 + 12 + 20 + 8 + 5, 40, 6), at(&sbuf, srect.0 + srect.2 as i32 / 2, srect.1 + 4)), 0, "no bar without a figure");
}

#[test]
fn bl2574_the_spinner_is_a_270_degree_two_pixel_arc_that_turns_once_a_second() {
    assert_eq!((spinner_angle(0, false), spinner_angle(500, false), spinner_angle(1000, false)), (0.0, 180.0, 0.0));
    assert_eq!(spinner_angle(500, true), 0.0, "still under reduced motion");
    let count = |angle: f32| {
        let mut buf = Renderer::new(40, 40);
        buf.clear([0, 0, 0]);
        draw_spinner(&mut buf, 20, 20, [255, 255, 255], angle);
        let mut set = std::collections::HashSet::new();
        for y in 0..40u32 {
            for x in 0..40u32 {
                if buf.pixels()[(y * 40 + x) as usize] & 0xff > 128 {
                    set.insert((x, y));
                }
            }
        }
        set
    };
    let (a, b) = (count(0.0), count(180.0));
    let union: std::collections::HashSet<_> = a.union(&b).collect();
    let ratio = a.len() as f32 / union.len() as f32;
    assert!((0.70..=0.80).contains(&ratio), "a 270 degree arc is three quarters of the full ring: {ratio}");
    assert_ne!(a, b, "turned half a circle it is elsewhere");
    // 2 px wide: at angle 0 the gap is the top right quarter, so look at the bottom of the ring: rows 27 and 28 around y 20, not 26
    let bottom = a.iter().map(|(_, y)| *y).max().unwrap();
    assert_eq!(bottom, 28, "outer radius 9 around y 20");
    assert!(a.contains(&(20, 28)) && a.contains(&(20, 27)) && !a.contains(&(20, 26)), "2 px thick, inner radius 7");
}

#[test]
fn bl2574_safe_to_remove_is_one_line_with_the_tick_no_buttons_and_goes_after_3_seconds() {
    let card = Card { kind: CARD_SAFE.into(), progress: None, path: String::new(), eject_disabled: false };
    let (buf, n, rect, theme, mut font) = card_toast("Safe to Remove", "You can unplug the USB drive.", &[], card, 3000);
    assert_eq!(rect.3, 62);
    let surface = at(&buf, rect.0 + rect.2 as i32 / 2, rect.1 + 4);
    let accent = theme.token("accent").unwrap();
    let mut tick = 0;
    for y in rect.1 + 13..rect.1 + 31 {
        for x in rect.0 + 16..rect.0 + 34 {
            if at(&buf, x, y).iter().zip(accent).all(|(a, b)| a.abs_diff(b) <= 24) {
                tick += 1;
            }
        }
    }
    assert!(tick > 15, "the tick in a circle is the accent ({tick} px)");
    assert!(differs(&buf, (rect.0 + 42, rect.1 + 12, 120, 18), surface) > 40, "the title");
    assert!(differs(&buf, (rect.0 + 42, rect.1 + 32, 200, 16), surface) > 60, "the body line");
    assert_eq!(differs(&buf, (rect.0 + 16, rect.1 + 48, 280, 10), surface), 0, "no buttons below it");
    assert!(toast_action_labels(&n).is_empty());
    assert_eq!(model::toast_budget(3000, Urgency::Normal), Some(std::time::Duration::from_secs(3)), "it dismisses itself after 3 s");
    let _ = &mut font;
}

#[tokio::test(flavor = "current_thread")]
async fn bl2574_the_hints_of_a_notify_call_make_the_card_and_a_replace_changes_it_in_place() {
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    let store = NotificationStore::new_ephemeral();
    let iface = crate::dbus_server::NotificationsInterface::new(store.clone());
    let mut hints: HashMap<String, Value<'_>> = HashMap::new();
    hints.insert("x-sankasi-card".into(), Value::from("usb-mounted"));
    hints.insert("x-sankasi-path".into(), Value::from("/run/media/robin/SANDISK"));
    let id = iface.notify("Files".into(), 0, "".into(), "USB Drive Mounted".into(), "".into(), vec!["open".into(), "Open".into(), "eject".into(), "Eject".into()], hints, 8000).await;
    let n = store.display_toasts()[0].0.clone();
    assert_eq!(n.card, Some(Card { kind: "usb-mounted".into(), progress: None, path: "/run/media/robin/SANDISK".into(), eject_disabled: false }));
    // the same id again, now writing with 40 %: replaced in place, not a second toast
    let mut hints: HashMap<String, Value<'_>> = HashMap::new();
    hints.insert("x-sankasi-card".into(), Value::from("usb-writing"));
    hints.insert("value".into(), Value::from(40i32));
    hints.insert("x-sankasi-eject-disabled".into(), Value::from(true));
    let again = iface.notify("Files".into(), id, "".into(), "Writing\u{2026} do not remove".into(), "".into(), vec![], hints, 0).await;
    assert_eq!(again, id);
    let all = store.display_toasts();
    assert_eq!(all.len(), 1, "one toast, changed in place");
    assert_eq!(all[0].0.card.as_ref().map(|c| (c.kind.as_str(), c.progress, c.eject_disabled)), Some(("usb-writing", Some(40), true)));
}
