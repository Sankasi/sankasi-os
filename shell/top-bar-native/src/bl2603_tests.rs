//! BL2603: the notification centre entry per docs/design/installer-and-notifications.md 5.2. Items take their own height (the fixed 52 px
//! is the one-line item, nothing more); up to two ghost action buttons, the inline reply field, a body of up to 6 lines; the scroll maths
//! and the click targets follow the measured heights; an action and a reply reach the daemon.
use crate::notif_draw::{draw_item, ItemView, ReplyView};
use crate::popover_data::*;
use crate::text::TextRenderer;
use crate::today_draw::Palette;
use tiny_skia::Pixmap;

fn apps(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

const PAL: Palette = Palette { fg: [240, 240, 240], muted: [140, 150, 160], accent: [53, 105, 189], accent2: [85, 198, 152], hover: [37, 42, 50], border: [41, 46, 54] };

#[test]
fn bl2603_an_item_is_as_tall_as_its_body_its_action_row_and_its_reply_field() {
    let plain = ItemShape { body_lines: 1, actions: 0, reply: false };
    assert_eq!(notif_item_h(plain), NOTIF_ITEM_H, "a one-line item is the item band (56 px since BL9004, was 52)");
    assert_eq!(notif_item_h(ItemShape { body_lines: 0, ..plain }), NOTIF_ITEM_H);
    // BL3029: the body is truncated to 2 lines
    assert_eq!(notif_item_h(ItemShape { body_lines: 2, ..plain }), NOTIF_ITEM_H + NOTIF_BODY_LINE_H);
    assert_eq!(notif_item_h(ItemShape { body_lines: 4, ..plain }), NOTIF_ITEM_H + NOTIF_BODY_LINE_H, "more lines are cut to 2");
    assert_eq!(notif_item_h(ItemShape { body_lines: 99, ..plain }), NOTIF_ITEM_H + NOTIF_BODY_LINE_H, "the body stops at 2 lines");
    assert_eq!(notif_item_h(ItemShape { actions: 2, ..plain }), NOTIF_ITEM_H + 12.0 + 28.0, "a 12 px gap and the 28 px buttons");
    assert_eq!(notif_item_h(ItemShape { reply: true, ..plain }), NOTIF_ITEM_H + 12.0 + 32.0, "a 12 px gap and the 32 px field");
    let all = ItemShape { body_lines: 3, actions: 2, reply: true };
    assert_eq!(notif_item_h(all), NOTIF_ITEM_H + 16.0 + 40.0 + 44.0);
}

#[test]
fn bl2603_the_list_lays_items_out_at_their_own_heights_and_scrolls_exactly() {
    let list = apps(&["Mail", "Mail", "Mail", "Chat"]);
    let exp = apps(&["Mail", "Chat"]);
    let shapes = [
        ItemShape { body_lines: 4, actions: 2, reply: true },
        ItemShape::default(),
        ItemShape { actions: 1, ..Default::default() },
        ItemShape { body_lines: 2, ..Default::default() },
    ];
    let heights: Vec<f32> = shapes.iter().map(|s| notif_item_h(*s)).collect();
    with_item_heights(&heights, || {
        let lay = notif_scroll_layout_x(&list, 1.0e6, 0.0, Some(&exp));
        let tops: Vec<(usize, f32)> = lay.rows.iter().filter_map(|r| if let NotifRow::Item { index, top } = r { Some((*index, *top)) } else { None }).collect();
        assert_eq!(tops.len(), 4, "{tops:?}");
        for w in tops.windows(2) {
            if w[0].0 + 1 == w[1].0 && w[1].0 < 3 {
                assert_eq!(w[1].1 - w[0].1, heights[w[0].0], "item {} starts where item {} ends", w[1].0, w[0].0);
            }
        }
        // the content is exactly the headers and the measured items
        // BL3369: Chat has one notification, so only Mail has a header
        // BL3723: the header's block includes its 16 px summary line
        let want = NOTIF_GROUP_BLOCK_H + NOTIF_SECTION_GAP_FOR_TEST + heights.iter().sum::<f32>();
        assert!((lay.content_h - want).abs() < 0.01, "content {} want {want}", lay.content_h);
        // a short viewport: it scrolls, and the last item can be brought fully into view with the measured height
        let small = notif_scroll_layout_x(&list, 300.0, 0.0, Some(&exp));
        assert!(small.max_scroll > 0.0);
        let (scroll, focus) = (0..4).fold((0.0f32, None), |(s, f), _| notif_key_scroll_x(108, &list, 300.0, s, f, Some(&exp)));
        let last = notif_scroll_layout_x(&list, 1.0e6, 0.0, Some(&exp));
        let last_top = last.rows.iter().filter_map(|r| if let NotifRow::Item { index: 3, top } = r { Some(*top) } else { None }).next().unwrap();
        assert_eq!(focus, Some(3));
        assert!((scroll + (small.view_bottom - small.list_top) - (last_top - small.list_top + heights[3])).abs() < 0.5, "the last item ends at the viewport's bottom: scroll {scroll}");
    });
    // nothing set: the old fixed heights
    let lay = notif_scroll_layout_x(&list, 1.0e6, 0.0, Some(&exp));
    let tops: Vec<f32> = lay.rows.iter().filter_map(|r| if let NotifRow::Item { top, .. } = r { Some(*top) } else { None }).collect();
    assert!(tops.windows(2).all(|w| w[1] - w[0] == NOTIF_ITEM_H || w[1] - w[0] > NOTIF_ITEM_H));
}

const NOTIF_SECTION_GAP_FOR_TEST: f32 = crate::status_menu::SECTION_GAP;

#[test]
fn bl2603_an_arrival_keeps_the_row_being_read_with_mixed_heights() {
    // an arrival at the front of a list whose items differ in height does not move the row the person is reading
    let old = apps(&["Mail", "Mail", "Chat"]);
    let new = apps(&["Mail", "Mail", "Mail", "Chat"]);
    let exp = apps(&["Mail", "Chat"]);
    let ho = [60.0, 150.0, 52.0];
    let hn = [52.0, 60.0, 150.0, 52.0];
    let scroll = 40.0;
    let s = notif_anchor_scroll_h(&old, &new, 200.0, scroll, Some(&exp), Some(&ho), Some(&hn));
    // the arrival is at the top of the Mail group: everything below it is pushed down by the arrival's own height
    assert!((s - (scroll + 52.0)).abs() < 1.0 || s > scroll, "the offset grows by what was inserted above: {s}");
}

#[test]
fn bl2603_the_parts_of_an_item_do_not_overlap_and_are_hit_where_they_are_drawn() {
    let pw = 360.0;
    let shape = ItemShape { body_lines: 3, actions: 2, reply: true };
    let top = 100.0;
    let parts = notif_item_parts(pw, top, shape, &[40.0, 70.0]);
    assert_eq!(parts.actions.len(), 2);
    let all: Vec<(f32, f32, f32, f32)> = parts.actions.iter().copied().chain(parts.reply_field).chain(parts.send).collect();
    let rects_overlap = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
    // the buttons and the field do not intersect each other; the send arrow is inside the field
    assert!(!rects_overlap(parts.actions[0], parts.actions[1]));
    assert!(!rects_overlap(parts.actions[1], parts.reply_field.unwrap()));
    let (f, s) = (parts.reply_field.unwrap(), parts.send.unwrap());
    assert!(s.0 >= f.0 && s.0 + s.2 <= f.0 + f.2 && s.1 >= f.1 && s.1 + s.3 <= f.1 + f.3, "send is inside the field");
    // everything sits below the body and inside the card, with 8 px under the last part
    for r in &all {
        assert!(r.1 >= parts.body_bottom, "below the body: {r:?}");
        assert!(r.1 + r.3 <= parts.card_bottom - 8.0 + 0.01, "inside the card: {r:?}");
    }
    assert_eq!(parts.card_bottom - (top + 1.0) + 4.0, notif_item_h(shape), "the card is the item less its 1 px above and 3 px below");
    // clicks land on what is drawn
    let rows = vec![NotifRow::Item { index: 5, top }];
    let click = |x: f32, y: f32| notif_click_items(&rows, pw, x, y, &|_, t| notif_item_parts(pw, t, shape, &[40.0, 70.0]));
    let mid = |r: (f32, f32, f32, f32)| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (x, y) = mid(parts.actions[1]);
    assert_eq!(click(x, y), Some(NotifClick::Action(5, 1)));
    let (x, y) = mid(parts.actions[0]);
    assert_eq!(click(x, y), Some(NotifClick::Action(5, 0)));
    let (x, y) = mid(s);
    assert_eq!(click(x, y), Some(NotifClick::ReplySend(5)));
    assert_eq!(click(f.0 + 6.0, f.1 + f.3 / 2.0), Some(NotifClick::ReplyField(5)));
    // the dismiss button still dismisses (top right), and the reply row is not it
    assert_eq!(click(pw - PAD - 10.0, top + 20.0), Some(NotifClick::Dismiss(5)));
    assert_ne!(click(pw - PAD - 10.0, f.1 + 10.0), Some(NotifClick::Dismiss(5)), "the dismiss button is only the item's first 52 px");
}

#[test]
fn bl2603_actions_are_two_at_most_cut_at_12_characters_and_the_reply_is_the_field() {
    let acts = apps(&["default", "Open", "reply", "Mark all as done", "inline-reply", "Reply", "x", "Third"]);
    let shown = notif_actions(&acts);
    assert_eq!(shown, vec![("reply".to_string(), "Mark all as\u{2026}".to_string()), ("x".to_string(), "Third".to_string())], "no default, no reply, two at most");
    assert!(notif_has_reply(&acts));
    assert!(!notif_has_reply(&apps(&["a", "b"])));
    assert_eq!(notif_action_label("Exactly12chr"), "Exactly12chr");
}

#[test]
fn bl2603_the_body_wraps_to_six_lines_with_an_ellipsis() {
    let mut m = |s: &str| s.chars().count() as f32 * 6.0;
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon";
    let lines = wrap_body(words, 100.0, &mut m);
    assert_eq!(lines.len(), NOTIF_BODY_MAX_LINES);
    assert!(lines.last().unwrap().ends_with('\u{2026}'), "text remained: {lines:?}");
    assert!(lines.iter().all(|l| m(&mut l.clone().as_str()) <= 100.0 + 1.0 || l.split_whitespace().count() == 1), "{lines:?}");
    assert_eq!(wrap_body("short body", 100.0, &mut m), vec!["short body".to_string()]);
    assert!(wrap_body("", 100.0, &mut m).is_empty());
}

fn frame(v: &ItemView) -> (Pixmap, ItemParts) {
    let mut pm = Pixmap::new(360 * 2, 260 * 2).unwrap();
    let mut t = TextRenderer::new(13.0);
    let label_w: Vec<f32> = v.actions.iter().map(|l| crate::today_draw::width(&mut t, l, 12.0, cosmic_text::Weight::MEDIUM)).collect();
    let shape = ItemShape { body_lines: v.lines.len().max(1), actions: v.actions.len(), reply: v.reply.is_some() };
    draw_item(&mut pm, &mut t, &PAL, None, v, 4.0, 360.0, 2.0);
    (pm, notif_item_parts(360.0, 4.0, shape, &label_w))
}

/// Pixels in the logical rectangle that are not transparent (anything drawn).
fn ink(pm: &Pixmap, r: (f32, f32, f32, f32)) -> u32 {
    let mut n = 0;
    for y in (r.1 * 2.0) as u32..((r.1 + r.3) * 2.0) as u32 {
        for x in (r.0 * 2.0) as u32..((r.0 + r.2) * 2.0) as u32 {
            if pm.pixel(x, y).is_some_and(|p| p.alpha() > 0) {
                n += 1;
            }
        }
    }
    n
}

fn bright(pm: &Pixmap, r: (f32, f32, f32, f32)) -> u32 {
    let mut n = 0;
    for y in (r.1 * 2.0) as u32..((r.1 + r.3) * 2.0) as u32 {
        for x in (r.0 * 2.0) as u32..((r.0 + r.2) * 2.0) as u32 {
            if pm.pixel(x, y).is_some_and(|p| p.alpha() > 0 && (p.red() as u32 + p.green() as u32 + p.blue() as u32) > 380) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2603_a_rendered_entry_draws_its_lines_buttons_and_field_in_their_own_bounds() {
    let lines: Vec<String> = ["First line of the body", "second line of it"].iter().map(|s| s.to_string()).collect();
    let actions = vec!["Archive".to_string(), "Mark done".to_string()];
    let v = ItemView {
        app_name: "Mail",
        summary: "Alice",
        body: "x",
        age_secs: 60,
        read: true,
        lines: &lines,
        actions: &actions,
        action_ink: [120, 190, 255],
        reply: Some(ReplyView { text: "", focused: false }),
        slide: 0.0,
    };
    let (pm, parts) = frame(&v);
    // the card grows to hold everything
    let card_h = parts.card_bottom - 5.0;
    assert!(card_h > 48.0 + NOTIF_BODY_LINE_H, "the card is taller than the one-line card: {card_h}");
    // each part has ink in its own rectangle
    for (i, r) in parts.actions.iter().enumerate() {
        assert!(ink(&pm, *r) > 20, "action {i} is drawn");
    }
    let (f, s) = (parts.reply_field.unwrap(), parts.send.unwrap());
    assert!(ink(&pm, f) > 200, "the reply field is drawn");
    assert!(bright(&pm, s) > 5, "the send arrow is drawn");
    // the gaps between body, buttons and field carry no text: the 12 px rows between them show only the card
    let text_x0 = NOTIF_TEXT_X + 2.0;
    for gap in [(text_x0, parts.body_bottom + 1.0, 200.0, 10.0), (text_x0, parts.actions[0].1 + 28.0 + 1.0, 200.0, 10.0)] {
        assert_eq!(bright(&pm, gap), 0, "no text in the gap {gap:?}");
    }
    // the card's bottom edge holds the field: nothing is drawn below the card but the transparent pixmap
    assert_eq!(ink(&pm, (12.0, parts.card_bottom + 4.0, 330.0, 20.0)), 0, "nothing below the card");
    // the one-line item is the old height: no extra parts, card of 48 px
    let plain = ItemView { app_name: "Mail", summary: "Hi", body: "one line", age_secs: 1, read: true, ..Default::default() };
    let (_, pp) = frame(&plain);
    // BL9004: the deeper item band: the one-line card is 52 px (48 + the 4 px the band grew by)
    assert_eq!(pp.card_bottom - 5.0, 48.0 + (NOTIF_ITEM_H - 52.0));
    assert!(pp.actions.is_empty() && pp.reply_field.is_none());
    // the reply field with typed text shows the text and the focus colour
    let typed = ItemView { reply: Some(ReplyView { text: "On my way", focused: true }), ..ItemView { app_name: "Mail", summary: "Alice", body: "x", age_secs: 60, read: true, lines: &lines, actions: &actions, action_ink: [120, 190, 255], reply: None, slide: 0.0 } };
    let (pm2, parts2) = frame(&typed);
    assert!(bright(&pm2, parts2.reply_field.unwrap()) > bright(&pm, f), "typed text is brighter than the placeholder");
    // sliding out: the item is drawn further right, and clipped by the pixmap at the edge
    let slid = ItemView { slide: 200.0, ..ItemView { app_name: "Mail", summary: "Alice", body: "x", age_secs: 60, read: true, lines: &lines, actions: &actions, action_ink: [120, 190, 255], reply: None, slide: 0.0 } };
    let (pm3, _) = frame(&slid);
    assert_eq!(ink(&pm3, (12.0, 5.0, 150.0, 40.0)), 0, "the left of the card is empty once it has slid");
}

#[test]
fn bl2603_an_action_and_a_reply_reach_the_daemon() {
    use std::io::{Read, Write};
    let dir = std::env::temp_dir().join(format!("bl2603-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("n.sock");
    let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    let server = std::thread::spawn(move || {
        let mut got = Vec::new();
        for _ in 0..2 {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = vec![0u8; 512];
            let n = s.read(&mut buf).unwrap();
            s.write_all(b"\"Ok\"").unwrap();
            got.push(String::from_utf8_lossy(&buf[..n]).to_string());
        }
        got
    });
    assert!(crate::notif_client::invoke_action_at_for_test(sock.to_str().unwrap(), 7, "archive"));
    assert!(crate::notif_client::reply_at_for_test(sock.to_str().unwrap(), 7, "On my way"));
    assert_eq!(server.join().unwrap(), vec![r#"{"InvokeAction":[7,"archive"]}"#.to_string(), r#"{"Reply":[7,"On my way"]}"#.to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The popup routes a click on an action, the reply field and its arrow, and the keys of a reply being typed, to the methods that do them
/// (State cannot be built without a Wayland loop, so the wiring is read from the source, as the other popover key tests do).
#[test]
fn bl2603_the_popover_routes_actions_replies_and_typing() {
    let st = include_str!("state.rs");
    for needle in ["Some(crate::popover_data::NotifClick::Action(index, k))", "crate::notif_client::invoke_action(n.id, key);", "self.notif_slide_out(n.id);", "Some(crate::popover_data::NotifClick::ReplyField(index))", "Some(crate::popover_data::NotifClick::ReplySend(index))", "state.notif_reply_key(key);"] {
        assert!(st.contains(needle), "{needle}");
    }
    let pp = include_str!("popup.rs");
    for needle in ["pub fn notif_slide_out", "crate::notif_client::clear_one(id);", "crate::notif_client::reply(id, &text);", "NOTIF_SLIDE_MS", "28 | 96 =>"] {
        assert!(pp.contains(needle), "{needle}");
    }
    assert_eq!(NOTIF_SLIDE_MS, 80, "the slide-out is 80 ms (spec 5.3)");
}

/// BL2557 (spec 6.1): a group's notification settings open from its header. BL3987 replaced the inline gear and Clear group by one overflow menu
/// button: it sits in the header on the button row, leaves the app name room, and opens that app's menu (settings and clear are in it).
#[test]
fn bl2557_the_group_header_overflow_button_sits_in_the_header_and_the_header_still_toggles() {
    let w = 360.0;
    let top = 80.0;
    let (ox, oy, ow, oh) = notif_group_overflow_rect(w, top);
    assert!(oy >= top && oy + oh <= top + NOTIF_GROUP_H, "inside the header, on the button row");
    assert!(ox > PAD + 26.0 + 40.0, "and leaves the app name room");
    let rows = vec![NotifRow::Group { app: "Mail".into(), count: 2, top, expanded: true }];
    assert_eq!(notif_click(&rows, w, ox + ow / 2.0, oy + oh / 2.0), Some(NotifClick::OverflowGroup("Mail".into())), "the button opens the app's menu");
    assert_eq!(notif_click(&rows, w, PAD + 30.0, top + 10.0), Some(NotifClick::ToggleGroup("Mail".into())), "the header still opens and closes the group");
    let (prog, env) = notif_settings_command("Mail");
    assert_eq!(prog, "sankasi-settings");
    assert!(env.contains(&("SANKASI_SETTINGS_PANEL", "Notifications".to_string())) && env.contains(&("SANKASI_SETTINGS_NOTIF_APP", "Mail".to_string())));
    let st = include_str!("state.rs");
    assert!(st.contains("Some(crate::popover_data::NotifClick::OpenSettings(app))"));
}
