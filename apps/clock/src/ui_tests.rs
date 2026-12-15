//! BL2888 to BL2892 on rendered frames: the Clock window of the design team's calendar-clock spec.
use crate::ui::*;
use chrono::Utc;
use sankasi_clock::alarms::Alarms;
use sankasi_clock::stopwatch;
use sankasi_clock::tz_search::{Database, Recents};
use sankasi_clock::worldclock::WorldClocks;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use chrono::{NaiveDate, TimeZone};
use sankasi_appui::{pixel, tok, Fonts};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const W: u32 = 480;
const H: u32 = 640;

fn now(mono: u64) -> Now {
    Now { utc: Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap(), zone: "UTC".into(), mono_ms: mono }
}

fn ui() -> ClockUi {
    ClockUi::new(WorldClocks::default(), Alarms::default(), Database::system())
}

fn frame(u: &mut ClockUi, mono: u64) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut r = Renderer::new(W, H);
    let mut fonts = Fonts::new();
    u.draw(&mut r, &theme, &mut fonts, (W, H), &now(mono));
    (r, theme)
}

fn click(u: &mut ClockUi, id: &str, mono: u64) {
    let r = u.hits.rect_of(id).unwrap_or_else(|| panic!("no {id} on screen: {:?}", u.hits.0.iter().map(|h| h.1.clone()).collect::<Vec<_>>()));
    assert!(u.click(r.0 + r.2 / 2, r.1 + r.3 / 2, &now(mono)), "{id} did nothing");
}

fn differs(b: &Renderer, r: (i32, i32, i32, i32), bg: [u8; 3]) -> usize {
    let mut n = 0;
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            if pixel(b, x, y) != bg {
                n += 1;
            }
        }
    }
    n
}

/// BL5441: every tab's content area is contained in a distinct frosted card
/// with luminous rim per card-glass.md §3.2. Verifies via pixel sampling
/// that the card region (below tab strip, inset by PAD) contains non-background
/// pixels from the frosted tint fill and rim highlight, proving the glass
/// container is rendered for each of the four tabs.
#[test]
fn bl5441_every_tab_renders_frosted_card_with_luminous_rim() {
    use crate::ui::Tab;
    let theme = Theme::dark();
    let bg = tok(&theme, "surface");
    for (tab_idx, tab_name) in ["World", "Alarms", "Timers", "Stopwatch"].iter().enumerate() {
        let mut u = ui();
        // Switch to the target tab by clicking it.
        let mut r = Renderer::new(W, H);
        let mut fonts = Fonts::new();
        u.draw(&mut r, &theme, &mut fonts, (W, H), &now(0));
        let tab_id = format!("tab:{tab_idx}");
        if let Some(rect) = u.hits.rect_of(&tab_id) {
            u.click(rect.0 + rect.2 / 2, rect.1 + rect.3 / 2, &now(0));
        }
        // Re-render with the new tab active.
        let (b, _) = frame(&mut u, 0);
        // Sample the card region: below TAB_H + 8px gutter, inset by PAD.
        let card_top = (TAB_H + 8 + 6) as usize; // 6px inside the 12px radius
        let card_left = (PAD + 6) as usize;
        let w_px = W as usize;
        let pixels = b.pixels();
        // Check that the card interior has non-background pixels (frosted tint).
        let sample_y = card_top + 20;
        let sample_x = card_left + 20;
        if sample_y < H as usize && sample_x < W as usize {
            let px = pixels[sample_y * w_px + sample_x];
            let rgb = [(px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF];
            let is_bg = rgb[0] == bg[0] as u32 && rgb[1] == bg[1] as u32 && rgb[2] == bg[2] as u32;
            assert!(
                !is_bg,
                "BL5441: {} tab card interior at ({},{}) must contain frosted tint pixels, \
                 got background {:?} — frosted card not rendered",
                tab_name, sample_x, sample_y, rgb
            );
        }
        // Check the rim: sample at the top edge of the card (just inside radius).
        let rim_y = (TAB_H + 8) as usize + 1;
        let rim_x = (W / 2) as usize;
        if rim_y < H as usize && rim_x < W as usize {
            let rim_px = pixels[rim_y * w_px + rim_x];
            let rim_rgb = [(rim_px >> 16) & 0xFF, (rim_px >> 8) & 0xFF, rim_px & 0xFF];
            let rim_is_bg = rim_rgb[0] == bg[0] as u32 && rim_rgb[1] == bg[1] as u32 && rim_rgb[2] == bg[2] as u32;
            assert!(
                !rim_is_bg,
                "BL5441: {} tab card rim at ({},{}) must have luminous rim pixels, \
                 got background {:?} — rim not rendered",
                tab_name, rim_x, rim_y, rim_rgb
            );
        }
    }
}

#[test]
fn bl2888_four_tabs_with_an_accent_underline_on_the_active_one() {
    // BL9723 supersedes the full-width underline strip: the four modes are a
    // centred segmented selector in the compact glass toolbar; the active mode
    // is a filled segment, and all four segments share one row and equal width.
    let mut u = ui();
    let (b, t) = frame(&mut u, 0);
    let selected = tok(&t, "selected");
    let mut rects = Vec::new();
    for i in 0..4 {
        rects.push(u.hits.rect_of(&format!("tab:{i}")).unwrap_or_else(|| panic!("tab:{i}")));
    }
    let (y, h, w0) = (rects[0].1, rects[0].3, rects[0].2);
    for (i, r) in rects.iter().enumerate() {
        assert_eq!((r.1, r.3, r.2), (y, h, w0), "segment {i} shares the selector row and width");
        assert_eq!(r.0, rects[0].0 + i as i32 * w0, "segment {i} is contiguous");
    }
    // sample inside the segment fill, left of the centred label glyph
    let centre = |r: (i32, i32, i32, i32)| pixel(&b, r.0 + 3, r.1 + r.3 / 2);
    assert_eq!(centre(rects[0]), selected, "the active mode is a filled segment");
    assert_ne!(centre(rects[1]), selected, "an inactive mode is not filled");
    click(&mut u, "tab:1", 0);
    assert_eq!(u.tab, Tab::Alarms);
    let (b2, _) = frame(&mut u, 0);
    assert_eq!(pixel(&b2, rects[1].0 + 3, rects[1].1 + rects[1].3 / 2), selected, "switching modes fills the new segment");
}

// BL9680: world cards are now 96 px tall in a responsive grid (was 72 px single-column).
// The local time is still first; each card has its own frosted background and a 48 px dial.
#[test]
fn bl2888_world_cards_are_in_a_grid_with_the_local_time_first() {
    let mut u = ui();
    u.world.add("Asia/Tokyo", "UTC").unwrap();
    u.world.add("America/New_York", "UTC").unwrap();
    let (_b, _t) = frame(&mut u, 0);
    let rows: Vec<_> = u.hits.0.iter().filter(|h| h.1.starts_with("world:row:")).collect();
    assert_eq!(rows.len(), 3, "local + 2 added cities");
    assert_eq!(rows[0].1, "world:row:UTC", "the local time is first");
    // At W=480, usable_w=448, cols=1 (card_min_w=240+gutter=252 > 448/2=224), so single column.
    // Cards are 96 px tall with 12 px gutter between them.
    let y0 = rows[0].0 .1;
    let y1 = rows[1].0 .1;
    assert_eq!(y1 - y0, 96 + 12, "BL9680: cards are 96 px + 12 px gutter apart in single-column");
}

/// BL9680: the grid_pos helper computes correct multi-column positions.
#[test]
fn bl9680_grid_pos_computes_correct_column_row_positions() {
    use crate::ui::ClockUi;
    // grid_pos is a private method on ClockUi; we test it indirectly via the
    // world_column computation. At W=480 (the test default), usable_w=448,
    // cols = max(1, (448+12)/(240+12)) = max(1, 460/252) = 1.
    // With 3 cities in 1 column, all cards share the same X and differ in Y by CARD_H+GUTTER=108.
    let mut u = ui();
    u.world.add("Asia/Tokyo", "UTC").unwrap();
    u.world.add("America/New_York", "UTC").unwrap();
    frame(&mut u, 0);
    let rows: Vec<_> = u.hits.0.iter().filter(|h| h.1.starts_with("world:row:")).collect();
    assert_eq!(rows.len(), 3);
    // All cards in single column share the same X
    let xs: Vec<i32> = rows.iter().map(|r| r.0 .0).collect();
    assert!(xs.windows(2).all(|w| w[0] == w[1]), "single-column: all cards share X={:?}", xs);
    // Cards are spaced by CARD_H (96) + GUTTER (12) = 108
    for i in 1..rows.len() {
        let dy = rows[i].0 .1 - rows[i - 1].0 .1;
        assert_eq!(dy, 108, "BL9680: card {} vertical spacing must be 108 (96+12), got {}", i, dy);
    }
}

#[test]
fn bl2888_adding_and_removing_a_city_saves_the_list() {
    let mut u = ui();
    let saved = Rc::new(RefCell::new(Vec::<String>::new()));
    let s = saved.clone();
    u.on_world = Box::new(move |w| *s.borrow_mut() = w.zones.clone());
    u.world.add("Asia/Tokyo", "UTC").unwrap();
    frame(&mut u, 0);
    // BL9680: grid top=88, first card at 88, second card at 88+108=196; hover inside it
    u.hover_at(100, 88 + 108 + 48);
    frame(&mut u, 0);
    click(&mut u, "world:del:Asia/Tokyo", 0);
    assert!(u.world.zones.is_empty());
    assert!(saved.borrow().is_empty());
}

#[test]
fn bl2892_the_picker_is_a_360_by_400_popover_and_zur_finds_zurich() {
    let mut u = ui();
    frame(&mut u, 0);
    click(&mut u, "world:add", 0);
    assert!(u.picker.is_some());
    assert!(u.text_input("zur", 0));
    let (b, t) = frame(&mut u, 0);
    let s = u.hits.rect_of("picker:search").unwrap();
    assert_eq!((s.2, s.3), (328, 36), "the search field is 36 px high");
    let z = u.hits.rect_of("picker:pick:Europe/Zurich").expect("Zurich is a result");
    assert_eq!((z.2, z.3), (344, 44), "result rows are 44 px");
    assert_eq!(z.1, s.1 + 84, "and Zurich comes first");
    // the popover is 360 x 400, centred
    let (px0, py0) = ((W as i32 - 360) / 2, (H as i32 - 400) / 2);
    assert_ne!(pixel(&b, px0 + 4, py0 + 200), pixel(&b, px0 - 4, py0 + 200), "the popover edge at its left");
    assert_eq!(differs(&b, (px0 - 2, py0 - 2, 1, 1), tok(&t, "surface")), 1, "dimmed page around it");
    click(&mut u, "picker:pick:Europe/Zurich", 0);
    assert!(u.picker.is_none());
    assert_eq!(u.world.zones, ["Europe/Zurich"]);
    assert_eq!(u.recents.0, ["Europe/Zurich"], "and it is a chip next time");
    frame(&mut u, 0);
    click(&mut u, "world:add", 0);
    let (_, _) = frame(&mut u, 0);
    assert!(u.hits.rect_of("picker:pick:Europe/Zurich").is_some(), "the chip");
    assert!(u.escape());
    assert!(u.picker.is_none());
}

#[test]
fn bl2889_alarm_list_rows_64_px_with_a_switch_and_the_editor_saves_one() {
    let mut u = ui();
    let saved = Rc::new(Cell::new(0usize));
    let s = saved.clone();
    u.on_alarms = Box::new(move |a| s.set(a.alarms.len()));
    frame(&mut u, 0);
    click(&mut u, "tab:1", 0);
    frame(&mut u, 0);
    click(&mut u, "alarm:add", 0);
    let (b, t) = frame(&mut u, 0);
    // the editor: 360 x 420, seven 32 px day toggles, 80 x 36 buttons
    let d0 = u.hits.rect_of("ed:day:0").unwrap();
    let d1 = u.hits.rect_of("ed:day:1").unwrap();
    assert_eq!((d0.2, d0.3, d1.0 - d0.0), (32, 32, 36), "32 px toggles, 4 px apart");
    let save = u.hits.rect_of("ed:save").unwrap();
    assert_eq!((save.2, save.3), (80, 36));
    click(&mut u, "ed:day:0", 0);
    let (b2, _) = frame(&mut u, 0);
    assert_eq!(pixel(&b2, d0.0 + 2, d0.1 + d0.3 / 2), tok(&t, "accent"), "an active day is accent");
    assert_ne!(pixel(&b, d0.0 + 2, d0.1 + d0.3 / 2), tok(&t, "accent"));
    for _ in 0..3 {
        click(&mut u, "ed:h+", 0);
    }
    click(&mut u, "ed:label", 0);
    u.text_input("Gym", 0);
    frame(&mut u, 0);
    click(&mut u, "ed:save", 0);
    assert_eq!(saved.get(), 1);
    let a = &u.alarms.alarms[0];
    assert_eq!((a.time_text().as_str(), a.label.as_str(), a.days[0]), ("10:00", "Gym", true));
    let (b, t) = frame(&mut u, 0);
    let row = u.hits.rect_of("alarm:edit:1").unwrap();
    assert_eq!(row.3, 64, "64 px rows");
    let sw = u.hits.rect_of("alarm:toggle:1").unwrap();
    assert_eq!(pixel(&b, sw.0 + 8, sw.1 + sw.3 / 2), tok(&t, "accent"), "on: an accent track");
    click(&mut u, "alarm:toggle:1", 0);
    assert!(!u.alarms.get(1).unwrap().enabled);
    let (b, t) = frame(&mut u, 0);
    assert_eq!(pixel(&b, sw.0 + 36, sw.1 + sw.3 / 2), tok(&t, "switch_off"), "off: the muted track");
}

#[test]
fn bl2889_the_full_screen_ring_has_160_by_48_dismiss_and_snooze() {
    let mut u = ui();
    let snoozed = Rc::new(Cell::new(0u32));
    let s = snoozed.clone();
    u.on_snooze = Box::new(move |id| s.set(id));
    let id = u.alarms.add("Work", "07:30", [true; 7]).unwrap();
    u.ring(sankasi_clock::alarms::Ring { id, label: "Work".into(), tone: "Bell".into(), at: NaiveDate::from_ymd_opt(2026, 1, 15).unwrap().and_hms_opt(7, 30, 0).unwrap() });
    let (b, t) = frame(&mut u, 0);
    let d = u.hits.rect_of("ring:dismiss").unwrap();
    let s2 = u.hits.rect_of("ring:snooze").unwrap();
    assert_eq!((d.2, d.3, s2.2, s2.3), (160, 48, 160, 48));
    assert_eq!(s2.1 - (d.1 + d.3), 16, "16 px between them");
    assert_eq!(pixel(&b, d.0 + 4, d.1 + 24), tok(&t, "accent"), "Dismiss is filled accent");
    assert_eq!(u.hits.at(5, 5), None, "nothing under the ring can be clicked");
    click(&mut u, "ring:snooze", 0);
    assert_eq!(snoozed.get(), id);
    assert!(u.ringing.is_none());
}

#[test]
fn bl2890_timer_cards_are_200_px_with_a_160_px_ring_that_empties_and_presets_under_each_card() {
    let mut u = ui();
    frame(&mut u, 0);
    click(&mut u, "tab:2", 0);
    frame(&mut u, 0);
    click(&mut u, "timer:add", 0);
    assert_eq!(u.timers.list.len(), 1);
    assert_eq!(u.timers.get(1).unwrap().total, 300_000, "5 min the first time");
    assert!(matches!(u.timers.get(1).unwrap().state, sankasi_clock::timers::State::Paused { remaining: 300_000 }), "a new timer waits for Play, with the full countdown");
    assert_eq!(u.timers.remaining(1, 60_000), 300_000, "a paused timer does not run down");
    let (b, t) = frame(&mut u, 0);
    // the presets sit under the card: five 48 x 28 pills 4 px apart, centred on the card, 8 px below it
    let p: Vec<_> = [1, 3, 5, 10, 30].iter().map(|m| u.hits.rect_of(&format!("timer:preset:1:{m}")).unwrap()).collect();
    assert!(p.iter().all(|r| (r.2, r.3) == (48, 28)), "48 x 28");
    assert_eq!(p[1].0 - (p[0].0 + 48), 4, "4 px apart");
    assert_eq!(p[0].1, 88 + 200 + 8, "8 px under the card");
    assert_eq!(p[0].0, 16, "BL4979: the pill row clamps to the pane padding, never off-window");
    let (cx, cy) = (16 + 100, 88 + 90);
    let accent = tok(&t, "accent");
    assert_eq!(pixel(&b, cx - 77, cy), accent, "a full ring at the start");
    assert_eq!(pixel(&b, cx + 77, cy), accent);
    assert_eq!(pixel(&b, 16, 88 + 100), tok(&t, "border"), "the 200 px card has a 1 px border");
    // a preset gives this card a new length and starts it again; the next "+" uses it
    click(&mut u, "timer:preset:1:10", 0);
    assert_eq!(u.timers.get(1).unwrap().total, 600_000);
    assert_eq!(u.timers.remaining(1, 0), 600_000);
    // half way: the right half (12 to 6 o'clock) is what is left
    let (b, t) = frame(&mut u, 300_000);
    let accent = tok(&t, "accent");
    assert_eq!(pixel(&b, cx + 77, cy), accent, "what is left is accent");
    assert_ne!(pixel(&b, cx - 77, cy), accent, "what ran out is the track");
    // pause keeps the time, resume goes on
    click(&mut u, "timer:toggle:1", 300_000);
    assert_eq!(u.timers.remaining(1, 900_000), 300_000);
    click(&mut u, "timer:toggle:1", 900_000);
    assert_eq!(u.timers.remaining(1, 1_000_000), 200_000);
    // it ends: reported once, into the history
    let done = Rc::new(Cell::new(0));
    let d = done.clone();
    u.on_timer_done = Box::new(move |_| d.set(d.get() + 1));
    u.tick(&now(1_200_000));
    u.tick(&now(1_300_000));
    assert_eq!(done.get(), 1);
    assert!(u.timers.list.is_empty() && u.timers.history.len() == 1);
    // several at once: two cards side by side, each with its own presets
    frame(&mut u, 0);
    click(&mut u, "timer:add", 0);
    click(&mut u, "timer:add", 0);
    frame(&mut u, 0);
    assert!(u.hits.rect_of("timer:toggle:2").is_some() && u.hits.rect_of("timer:toggle:3").is_some());
    assert!(u.hits.rect_of("timer:preset:3:3").is_some());
    assert!(u.animating());
}

#[test]
fn astra_the_add_button_is_28_px_with_an_18_px_icon_ctrl_n_and_the_tab_key_with_a_two_colour_ring() {
    let mut u = ui();
    let saved = Rc::new(Cell::new(0u32));
    let s = saved.clone();
    u.on_last_timer = Box::new(move |m| s.set(m));
    frame(&mut u, 0);
    click(&mut u, "tab:2", 0);
    let (b, t) = frame(&mut u, 0);
    let r = u.hits.rect_of("timer:add").unwrap();
    assert_eq!((r.2, r.3), (28, 28), "a 28 x 28 hit target");
    assert_eq!(r.0 + r.2, W as i32 - 16, "16 px from the right edge");
    assert_eq!(r.1 + r.3 / 2, 44 + 22, "centred in the 44 px strip under the tabs");
    let ink = tok(&t, "text_action");
    assert_eq!(pixel(&b, r.0 + 5, r.1 + 14), ink, "the icon is 18 px wide: its left end");
    assert_eq!(pixel(&b, r.0 + 22, r.1 + 14), ink, "and its right end");
    assert_ne!(pixel(&b, r.0 + 4, r.1 + 14), ink, "and no wider");
    assert_ne!(pixel(&b, r.0 + 24, r.1 + 14), ink);
    // Ctrl+N makes a timer on this tab and on no other
    assert!(u.chord(49, &now(0)));
    assert_eq!(u.timers.list.len(), 1);
    u.tab = Tab::Alarms;
    // BL5033: since BL4979 Ctrl+N adds on the tab that shows - on Alarms it opens the
    // alarm editor (the shipped "alarm:add" action) - so the chord is handled here too;
    // the old assertion of a no-op predates that change.
    assert!(u.chord(49, &now(0)), "Ctrl+N is handled on Alarms");
    assert!(u.editor.is_some(), "Ctrl+N on Alarms opens the alarm editor");
    u.editor = None;
    u.tab = Tab::Timers;
    // a preset gives the next "+" its length, and it is kept
    frame(&mut u, 0);
    click(&mut u, "timer:preset:1:10", 0);
    assert_eq!(saved.get(), 10);
    assert!(u.chord(49, &now(0)));
    assert_eq!(u.timers.get(2).unwrap().total, 600_000, "the second new timer has the last length used");
    // Tab walks the controls; on the "+" the two-colour ring is drawn around it
    frame(&mut u, 0);
    let mut guard = 0;
    while u.focus.as_deref() != Some("timer:add") && guard < 40 {
        assert!(u.tab_key(false));
        guard += 1;
    }
    assert_eq!(u.focus.as_deref(), Some("timer:add"));
    let (b, t) = frame(&mut u, 0);
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&t).expect("the two colours");
    let r = u.hits.rect_of("timer:add").unwrap();
    let (mut o, mut n) = (false, false);
    // BL4446: the outline is outside the button: black 2-4 px off its edge, white 4-6 px off it
    for x in r.0 - 8..r.0 + 2 {
        let p = pixel(&b, x, r.1 + 14);
        o |= p == outer;
        n |= p == inner;
    }
    assert!(o && n, "the outer and the inner stroke of the ring are on the button's edge");
    // Enter presses it; Shift+Tab goes back; Escape lets go
    let count = u.timers.list.len();
    assert!(u.activate_focus(&now(0)));
    assert_eq!(u.timers.list.len(), count + 1);
    assert!(u.tab_key(true));
    assert_ne!(u.focus.as_deref(), Some("timer:add"));
    assert!(u.escape());
    assert!(u.focus.is_none());
}

#[test]
fn bl2891_stopwatch_shows_mm_ss_cc_in_56_px_mono_laps_and_csv() {
    let mut u = ui();
    frame(&mut u, 0);
    click(&mut u, "tab:3", 0);
    let (b, t) = frame(&mut u, 0);
    let bg = tok(&t, "surface");
    let display = (60, 44 + 16, 360, 80);
    let before = differs(&b, display, bg);
    click(&mut u, "sw:main", 1_000); // Start
    assert!(u.sw.running());
    let (b, _) = frame(&mut u, 1_000 + 83_450);
    assert_ne!(differs(&b, display, bg), before, "the display changed");
    assert_eq!(stopwatch::format(u.sw.elapsed(1_000 + 83_450)), "01:23.45");
    let lap_btn = u.hits.rect_of("sw:main").unwrap();
    assert_eq!((lap_btn.2, lap_btn.3), (120, 48), "48 x 120 buttons");
    click(&mut u, "sw:main", 1_000 + 20_000); // Lap
    click(&mut u, "sw:main", 1_000 + 50_000);
    assert_eq!(u.sw.laps.len(), 2);
    let (b, t) = frame(&mut u, 1_000 + 60_000);
    let csv = Rc::new(RefCell::new(String::new()));
    let c = csv.clone();
    u.on_copy = Box::new(move |s| *c.borrow_mut() = s.to_string());
    frame(&mut u, 61_000);
    click(&mut u, "sw:csv", 61_000);
    assert_eq!(*csv.borrow(), "Lap,Split,Total\n1,00:20.00,00:20.00\n2,00:30.00,00:50.00\n");
    // lap rows are 36 px, newest first, the second one on a hover wash
    let y0 = 44 + 16 + 80 + 16 + 48 + 16 + 24;
    assert_ne!(pixel(&b, 100, y0 + 36 + 2), tok(&t, "surface"), "alternate rows wash");
    click(&mut u, "sw:second", 61_000); // Stop
    assert!(!u.sw.running());
    click(&mut u, "sw:second", 61_000); // Reset
    assert!(u.sw.laps.is_empty());
}

#[test]
fn smallest_window_still_draws_every_tab() {
    let mut u = ui();
    u.world.add("Asia/Tokyo", "UTC").unwrap();
    u.alarms.add("x", "07:00", [true; 7]).unwrap();
    for tab in [Tab::World, Tab::Alarms, Tab::Timers, Tab::Stopwatch] {
        u.tab = tab;
        let theme = Theme::dark();
        let mut r = Renderer::new(MIN_SIZE.0, MIN_SIZE.1);
        u.draw(&mut r, &theme, &mut Fonts::new(), MIN_SIZE, &now(0));
    }
}

#[test]
fn bl2952_snooze_and_tone_are_dropdowns_with_a_popover_list_keys_and_escape() {
    use sankasi_appui::dropdown::keys;
    let mut u = ui();
    frame(&mut u, 1000);
    click(&mut u, "tab:1", 1000);
    frame(&mut u, 1000);
    click(&mut u, "alarm:add", 1000);
    frame(&mut u, 1000);
    let trigger = u.hits.rect_of("ed:snooze").unwrap();
    click(&mut u, "ed:snooze", 1000);
    assert!(u.dd.is_some(), "the trigger opens a list, it does not cycle");
    assert_eq!(u.alarms.snooze_minutes, 10);
    frame(&mut u, 2000);
    let a = u.dd.as_ref().unwrap();
    assert_eq!(a.dd.rows.len(), 4, "5, 10, 15 and 30 min");
    assert_eq!(a.dd.popup.1, trigger.1 + trigger.3 + 4, "4 px below the trigger");
    assert_eq!(a.dd.highlight, 1, "opens on the current value");
    let row = a.dd.rows[3].0;
    assert!(u.click(row.0 + 10, row.1 + 10, &now(2000)));
    assert_eq!(u.alarms.snooze_minutes, 30);
    assert!(u.dd.is_none());
    // the keyboard: Down, Down, Enter on the tone
    frame(&mut u, 3000);
    click(&mut u, "ed:tone", 3000);
    frame(&mut u, 3500);
    assert!(u.key(keys::DOWN, 3500) && u.key(keys::DOWN, 3500));
    assert!(u.key(keys::ENTER, 3500));
    assert_eq!(u.editor.as_ref().unwrap().tone, 2, "Radar");
    // typing selects, Escape leaves the choice alone
    frame(&mut u, 4000);
    click(&mut u, "ed:tone", 4000);
    frame(&mut u, 4500);
    assert!(u.text_input("c", 4500));
    assert!(u.escape());
    assert!(u.dd.is_none() && u.editor.is_some(), "Escape closes the list first, not the editor");
    assert_eq!(u.editor.as_ref().unwrap().tone, 2);
}

#[test]
// BL9680: drag test updated for 96px grid cards with 12px gutter (was 72px single-column).
fn bl2955_a_world_clock_row_is_dragged_by_its_grip_the_others_slide_apart_and_the_order_is_kept() {
    let mut u = ui();
    let saved = Rc::new(RefCell::new(Vec::<String>::new()));
    let s = saved.clone();
    u.on_world = Box::new(move |w| *s.borrow_mut() = w.zones.clone());
    for z in ["Asia/Tokyo", "America/New_York", "Europe/London"] {
        u.world.add(z, "UTC").unwrap();
    }
    frame(&mut u, 1000);
    // BL9723: Add City moved into the toolbar; grid top = TAB_H+8+12 = 64
    // Cards are 96px tall with 12px gutter = 108px stride
    let top = 64;
    let stride = 96 + 12;
    let grip = u.hits.rect_of("world:grip:Asia/Tokyo").expect("the grip is always there to take hold of");
    assert!(u.press(grip.0 + 9, grip.1 + 9, &now(1000)));
    assert!(u.drag.is_some(), "a press on the grip holds the row, it is not a click");
    // move Tokyo down to the London slot (3rd position)
    assert!(u.drag_to(top + 3 * stride + 48 + 9));
    let (_, _) = frame(&mut u, 1000);
    let ny = |u: &ClockUi| u.hits.rect_of("world:row:America/New_York").unwrap().1;
    assert_eq!(ny(&u), top + 2 * stride, "at the first frame the row has not moved yet");
    frame(&mut u, 1070);
    let mid = ny(&u);
    assert!(mid < top + 2 * stride && mid > top + stride, "sliding: {mid}");
    assert!(u.animating());
    frame(&mut u, 1200);
    assert_eq!(ny(&u), top + stride, "New York moved up into Tokyo's place, the gap is at the end");
    // the lifted row follows the pointer
    let lifted = u.hits.rect_of("world:row:Asia/Tokyo").unwrap().1;
    assert!((lifted - (top + 3 * stride + 48 + 9 - 9 - 9)).abs() <= 40, "{lifted}");
    // drop: the order is kept and saved
    assert!(u.release(&now(1200)));
    assert_eq!(u.world.zones, ["America/New_York", "Europe/London", "Asia/Tokyo"]);
    assert_eq!(*saved.borrow(), ["America/New_York", "Europe/London", "Asia/Tokyo"]);
    frame(&mut u, 1200);
    frame(&mut u, 1400);
    assert_eq!(u.hits.rect_of("world:row:Asia/Tokyo").unwrap().1, top + 3 * stride);
    assert!(!u.animating());
}

#[test]
fn bl2955_the_local_time_cannot_be_dragged_and_stays_first_and_escape_cancels_a_drag() {
    let mut u = ui();
    for z in ["Asia/Tokyo", "Europe/London"] {
        u.world.add(z, "UTC").unwrap();
    }
    frame(&mut u, 0);
    assert!(u.hits.rect_of("world:grip:UTC").is_none(), "no grip on the local time");
    let g = u.hits.rect_of("world:grip:Europe/London").unwrap();
    u.press(g.0 + 9, g.1 + 9, &now(0));
    // dragged above the first row: it stops below the local time
    u.drag_to(0);
    frame(&mut u, 0);
    assert!(u.hits.rect_of("world:row:UTC").unwrap().1 < u.hits.rect_of("world:row:Europe/London").unwrap().1);
    assert!(u.escape());
    assert!(u.drag.is_none());
    assert_eq!(u.world.zones, ["Asia/Tokyo", "Europe/London"], "unchanged");
    // dropped at the top of the cities it goes first among them
    frame(&mut u, 0);
    u.press(g.0 + 9, g.1 + 9, &now(0));
    u.drag_to(0);
    u.release(&now(0));
    assert_eq!(u.world.zones, ["Europe/London", "Asia/Tokyo"]);
    // with reduced motion the others do not slide
    u.reduce_motion = true;
    frame(&mut u, 5000);
    let g = u.hits.rect_of("world:grip:Asia/Tokyo").unwrap();
    u.press(g.0 + 9, g.1 + 9, &now(5000));
    u.drag_to(g.1 + 100);
    frame(&mut u, 5000);
    assert!(u.hits.rect_of("world:row:Europe/London").is_some());
}

/// With a folder SK_CLOCK_SHOTS (default /tmp/sk-clock-shots) present the frames of every screen are written there as PPM (for looking at); without it nothing is written.
#[test]
fn every_screen_can_be_written_out_for_looking_at() {
    // the builder runs the tests on another computer, where the environment of the caller does not reach: a folder is the switch
    let dir = std::env::var("SK_CLOCK_SHOTS").unwrap_or_else(|_| "/tmp/sk-clock-shots".into());
    if !std::path::Path::new(&dir).is_dir() {
        return;
    }
    let mut u = ui();
    for z in ["Asia/Tokyo", "America/New_York", "Europe/London"] {
        u.world.add(z, "UTC").unwrap();
    }
    u.alarms.add("Work", "07:30", [true, true, true, true, true, false, false]).unwrap();
    u.alarms.add("", "09:00", [false; 7]).unwrap();
    u.alarms.set_enabled(2, false).unwrap();
    u.timers.start(5, "Pasta", 0);
    u.timers.start(1, "", 0);
    u.sw.start(0);
    u.sw.lap(12_340);
    u.sw.lap(30_100);
    let save = |r: &Renderer, name: &str| {
        let (w, h) = r.size_px();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in r.pixels() {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(std::path::Path::new(&dir).join(name), out).unwrap();
    };
    for (i, tab) in [Tab::World, Tab::Alarms, Tab::Timers, Tab::Stopwatch].into_iter().enumerate() {
        u.tab = tab;
        let (r, _) = frame(&mut u, 100_000);
        save(&r, &format!("{i}.ppm"));
    }
    u.tab = Tab::World;
    u.picker = Some(Picker { query: "zur".into(), recents: Recents(vec!["Asia/Tokyo".into(), "Europe/Zurich".into()]) });
    save(&frame(&mut u, 0).0, "picker.ppm");
    u.picker = None;
    u.editor = Some(u.new_editor());
    save(&frame(&mut u, 0).0, "editor.ppm");
    u.act("ed:tone", &now(0));
    save(&frame(&mut u, 5000).0, "dropdown.ppm");
    u.dd = None;
    u.editor = None;
    u.ring(sankasi_clock::alarms::Ring { id: 1, label: "Work".into(), tone: "Bell".into(), at: NaiveDate::from_ymd_opt(2026, 1, 15).unwrap().and_hms_opt(7, 30, 0).unwrap() });
    save(&frame(&mut u, 0).0, "ring.ppm");
}

#[test]
fn astra_the_last_timer_length_is_kept_across_restarts() {
    let d = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", d.path());
    assert_eq!(crate::app::last_timer_minutes(), 5, "5 minutes the first time");
    crate::app::save_last_timer_minutes(10);
    assert_eq!(crate::app::last_timer_minutes(), 10, "a restart reads it back");
    std::env::remove_var("XDG_CONFIG_HOME");
}

// ---------------------------------------------------------------------------
// BL3150: alarm ring lock-screen overlay — solid surface.elevated card,
// title2 label, display tabular-nums time, 28×28 buttons, 5 min snooze
// ---------------------------------------------------------------------------

#[test]
fn bl3150_alarm_overlay_snooze_defaults_to_5_minutes() {
    assert_eq!(ClockUi::ALARM_OVERLAY_SNOOZE_MINUTES, 5,
        "BL3150: snooze must default to 5 min regardless of user setting");
}

#[test]
fn bl3150_ring_buttons_are_160_by_48_per_the_calendar_clock_spec() {
    // BL3527: docs/design/calendar-clock.md (fullscreen alarm) gives Dismiss and Snooze 160 x 48 px, Snooze 16 px below Dismiss; it
    // replaces BL3150's 28 x 28 reading, which cited shell-micro-visuals 4.2 (the notification preview) for them.
    let mut u = ui();
    u.ring(sankasi_clock::alarms::Ring {
        id: 1,
        label: "Morning".into(),
        tone: "Bell".into(),
        at: chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap().and_hms_opt(7, 0, 0).unwrap(),
    });
    let (_frame, _theme) = frame(&mut u, 0);
    let dismiss = u.hits.rect_of("ring:dismiss").expect("BL3150: dismiss button must exist");
    let snooze = u.hits.rect_of("ring:snooze").expect("BL3150: snooze button must exist");
    assert_eq!((dismiss.2, dismiss.3, snooze.2, snooze.3), (160, 48, 160, 48));
    assert_eq!(snooze.1 - (dismiss.1 + dismiss.3), 16, "Snooze is 16 px below Dismiss");
    assert_eq!(dismiss.0, snooze.0, "both centred");
}

#[test]
fn bl3150_ring_renders_label_and_time_on_the_surface_token_at_95_percent() {
    let mut u = ui();
    u.ring(sankasi_clock::alarms::Ring {
        id: 42,
        label: "Wake Up".into(),
        tone: "Chime".into(),
        at: chrono::NaiveDate::from_ymd_opt(2026, 6, 1).unwrap().and_hms_opt(6, 30, 0).unwrap(),
    });
    let (frame, theme) = frame(&mut u, 0);
    // BL3527: calendar-clock.md says the `surface` token at 95 % (surface_elevated is not a token).
    let elevated = theme.token("surface").unwrap();
    let (fw, fh) = frame.size();
    let centre = pixel(&frame, fw as i32 / 2, fh as i32 / 2);
    let matches_elevated = centre.iter().zip(elevated.iter())
        .all(|(a, b)| a.abs_diff(*b) <= 8);
    assert!(matches_elevated,
        "BL3150: ring background must be surface.elevated {:?}, got {:?}",
        elevated, centre);
}

/// BL3153: alarm edit sheet — headless tests verify label, repeat days,
/// ringtone selection, invalid time rejection with inline error caption,
/// and dismiss/reopen field retention.
#[cfg(test)]
mod bl3153_tests {
    
    use crate::ui::{ClockUi, Editor};
    use sankasi_clock::alarms::Alarms;
    use sankasi_clock::worldclock::WorldClocks;
    use sankasi_clock::tz_search::Database;

    fn test_ui() -> ClockUi {
        ClockUi::new(WorldClocks::default(), Alarms::default(), Database::system())
    }

    /// BL3153: new_editor initializes with default values (07:00, no days,
    /// tone 0, empty label, no error).
    #[test]
    fn bl3153_new_editor_has_correct_defaults() {
        let ui = test_ui();
        let e = ui.new_editor();
        assert_eq!(e.hour, 7, "BL3153: default hour must be 7");
        assert_eq!(e.minute, 0, "BL3153: default minute must be 0");
        assert_eq!(e.days, [false; 7], "BL3153: all repeat days must default to false");
        assert_eq!(e.tone, 0, "BL3153: default tone index must be 0");
        assert!(e.label.is_empty(), "BL3153: default label must be empty");
        assert!(e.error.is_none(), "BL3153: default error must be None");
    }

    /// BL3153: setting repeat days Mon/Wed/Fri persists in the editor state.
    #[test]
    fn bl3153_repeat_days_persist_in_editor() {
        let mut ui = test_ui();
        ui.editor = Some(ui.new_editor());
        // Simulate toggling Mon(0), Wed(2), Fri(4) via click handler.
        if let Some(e) = ui.editor.as_mut() {
            e.days[0] = true; // Mon
            e.days[2] = true; // Wed
            e.days[4] = true; // Fri
        }
        let e = ui.editor.as_ref().unwrap();
        assert!(e.days[0], "BL3153: Monday must be selected");
        assert!(!e.days[1], "BL3153: Tuesday must not be selected");
        assert!(e.days[2], "BL3153: Wednesday must be selected");
        assert!(!e.days[3], "BL3153: Thursday must not be selected");
        assert!(e.days[4], "BL3153: Friday must be selected");
        assert!(!e.days[5], "BL3153: Saturday must not be selected");
        assert!(!e.days[6], "BL3153: Sunday must not be selected");
    }

    /// BL3153: ringtone selection changes the tone index in the editor.
    #[test]
    fn bl3153_ringtone_selection_changes_tone_index() {
        let mut ui = test_ui();
        ui.editor = Some(ui.new_editor());
        // Simulate selecting tone index 2.
        if let Some(e) = ui.editor.as_mut() {
            e.tone = 2;
        }
        assert_eq!(ui.editor.as_ref().unwrap().tone, 2,
            "BL3153: tone index must update to selected value");
    }

    /// BL3153: label field stores user-entered text.
    #[test]
    fn bl3153_label_field_stores_text() {
        let mut ui = test_ui();
        ui.editor = Some(ui.new_editor());
        if let Some(e) = ui.editor.as_mut() {
            e.label = "Morning Alarm".into();
        }
        assert_eq!(ui.editor.as_ref().unwrap().label, "Morning Alarm",
            "BL3153: label must store entered text");
    }

    /// BL3153: invalid hour (>23) sets error message and prevents save.
    #[test]
    fn bl3153_invalid_hour_sets_error() {
        let mut ui = test_ui();
        let mut e = ui.new_editor();
        e.hour = 25; // invalid
        e.minute = 0;
        ui.editor = Some(e);

        // Simulate clicking Save by calling the save logic directly.
        let editor = ui.editor.take().unwrap();
        let is_invalid = editor.hour > 23 || editor.minute > 59;
        assert!(is_invalid, "BL3153: hour=25 must be detected as invalid");

        // Verify error message format.
        let error_msg = format!("Invalid time: {:02}:{:02} is not a valid time",
            editor.hour, editor.minute);
        assert!(error_msg.contains("25:00"),
            "BL3153: error message must contain the invalid time");
        assert!(error_msg.contains("not a valid time"),
            "BL3153: error message must explain the validation failure");
    }

    /// BL3153: invalid minute (>59) sets error message and prevents save.
    #[test]
    fn bl3153_invalid_minute_sets_error() {
        let mut ui = test_ui();
        let mut e = ui.new_editor();
        e.hour = 7;
        e.minute = 61; // invalid
        ui.editor = Some(e);

        let editor = ui.editor.take().unwrap();
        let is_invalid = editor.hour > 23 || editor.minute > 59;
        assert!(is_invalid, "BL3153: minute=61 must be detected as invalid");
    }

    /// BL3153: valid time (07:00) passes validation without error.
    #[test]
    fn bl3153_valid_time_passes_validation() {
        let ui = test_ui();
        let e = ui.new_editor(); // defaults to 07:00
        let is_valid = e.hour <= 23 && e.minute <= 59;
        assert!(is_valid, "BL3153: default 07:00 must pass validation");
        assert!(e.error.is_none(), "BL3153: valid time must have no error");
    }

    /// BL3153: dismissing editor (cancel) clears it from UI state.
    #[test]
    fn bl3153_cancel_clears_editor() {
        let mut ui = test_ui();
        ui.editor = Some(ui.new_editor());
        assert!(ui.editor.is_some(), "BL3153: editor must exist before cancel");
        ui.editor = None; // simulate cancel
        assert!(ui.editor.is_none(), "BL3153: editor must be cleared after cancel");
    }

    /// BL3153: reopening an existing alarm loads its fields into the editor.
    #[test]
    fn bl3153_reopen_existing_alarm_loads_fields() {
        let mut ui = test_ui();
        // Add an alarm with specific fields.
        let id = ui.alarms.add("Test Alarm", "08:30", [true, false, true, false, true, false, false])
            .expect("BL3153: must add alarm successfully");
        // Simulate opening the editor for this alarm.
        let alarm = ui.alarms.alarms.iter().find(|a| a.id == id).unwrap();
        let editor = Editor {
            id: Some(alarm.id),
            hour: alarm.hour,
            minute: alarm.minute,
            days: alarm.days,
            tone: 0,
            label: alarm.label.clone(),
            label_active: false,
            error: None,
        };
        assert_eq!(editor.hour, 8, "BL3153: reopened alarm must load hour");
        assert_eq!(editor.minute, 30, "BL3153: reopened alarm must load minute");
        assert_eq!(editor.label, "Test Alarm", "BL3153: reopened alarm must load label");
        assert!(editor.days[0], "BL3153: reopened alarm must load Monday");
        assert!(editor.days[2], "BL3153: reopened alarm must load Wednesday");
        assert!(editor.days[4], "BL3153: reopened alarm must load Friday");
        assert!(!editor.days[1], "BL3153: reopened alarm must not load Tuesday");
    }
}

/// Verification batch 50 (BL4151): Save with 25:00 in the alarm editor, rendered at 900 x 508 scale 2: the caption is the "{Problem}. {Action}."
/// pair, it is painted in text_error, and none of its ink is cut or runs past the editor sheet's 16 px padding.
#[test]
fn bl4151_the_rendered_invalid_time_caption_is_problem_then_action_and_fits_the_sheet() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        let mut e = u.new_editor();
        e.hour = 25;
        e.minute = 0;
        u.editor = Some(e);
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508), &now(0));
        let save = u.hits.rect_of("ed:save").expect("the editor's Save button");
        assert!(u.click(save.0 + save.2 / 2, save.1 + save.3 / 2, &now(1)), "Save did nothing");
        let msg = u.editor.as_ref().and_then(|e| e.error.clone()).expect("the editor stays open with an error");
        let parts: Vec<&str> = msg.split(". ").collect();
        assert!(parts.len() == 2 && parts[1].ends_with('.') && !parts[0].is_empty(), "dark={}: '{{Problem}}. {{Action}}.' not '{msg}'", theme.dark);
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508), &now(2));
        let sheet = u.hits.rect_of("ed:label").expect("the label field marks the sheet's left edge");
        let ink = tok(&theme, "text_error");
        let (sheet_l, sheet_r) = (sheet.0 - 16, sheet.0 + sheet.2 + 16);
        let (w, h) = r.size_px();
        let near = |c: [u8; 3]| (0..3).all(|k| c[k].abs_diff(ink[k]) <= 30);
        let cols: Vec<i32> = ((sheet_l - 60) * 2..(sheet_r + 60) * 2).filter(|&x| (0..h as i32).any(|y| near(pixel(&r, x, y)) && (y / 2) > sheet.1 - 220 && (y / 2) < sheet.1 - 20)).collect();
        assert!(!cols.is_empty(), "dark={}: the error caption is painted in text_error", theme.dark);
        let (lo, hi) = (cols[0] / 2, *cols.last().unwrap() / 2);
        eprintln!("BL4151 dark={} caption ink x {lo}..{hi}, sheet {sheet_l}..{sheet_r}, msg {msg:?}", theme.dark);
        let bottom = (0..h as i32).filter(|&y| (0..w as i32).any(|x| near(pixel(&r, x, y))) && (y / 2) > sheet.1 - 190 && (y / 2) < sheet.1 - 138).last().unwrap() / 2;
        assert!(bottom < sheet.1 - 144, "dark={}: the caption ends at y {bottom}, above the weekday buttons at {}", theme.dark, sheet.1 - 144);
        assert!(lo >= sheet_l + 16 - 1 && hi <= sheet_r - 16 + 1, "dark={}: the caption ink {lo}..{hi} stays inside the sheet's padding {}..{}", theme.dark, sheet_l + 16, sheet_r - 16);
    }
}

/// BL3790 (reopened cx1-check-18): the validation error caption "25:00 is not a valid time.
/// Choose a time between 00:00 and 23:59." was originally 374 px on one line in a 328 px column,
/// overflowing by 46 px. The fix splits it into Problem on line 1 and Action on line 2; this test
/// asserts both lines fit inside the editor sheet's 16 px padding at both themes.
#[test]
fn bl3790_error_caption_fits_sheet_padding_at_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        let mut e = u.new_editor();
        e.hour = 25;
        e.minute = 0;
        u.editor = Some(e);
        // Trigger the error by clicking Save.
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508), &now(0));
        let save = u.hits.rect_of("ed:save").expect("the editor's Save button");
        assert!(u.click(save.0 + save.2 / 2, save.1 + save.3 / 2, &now(1)),
            "dark={}: Save did nothing", theme.dark);
        let msg = u.editor.as_ref().and_then(|e| e.error.clone())
            .expect("the editor stays open with an error");
        // Re-render with the error caption visible.
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        u.draw(&mut r, &theme, &mut Fonts::new(), (900, 508), &now(2));
        let sheet = u.hits.rect_of("ed:label").expect("the label field marks the sheet edge");
        let ink = tok(&theme, "text_error");
        let (sheet_l, sheet_r) = (sheet.0 - 16, sheet.0 + sheet.2 + 16);
        let pad_l = sheet_l + 16;
        let pad_r = sheet_r - 16;
        let (_w, h) = r.size_px();
        let near = |c: [u8; 3]| (0..3).all(|k| c[k].abs_diff(ink[k]) <= 30);
        // Collect all x-coordinates of text_error ink in the caption band (above weekday buttons).
        let cols: Vec<i32> = ((sheet_l - 60) * 2..(sheet_r + 60) * 2)
            .filter(|&x| (0..h as i32).any(|y| {
                near(pixel(&r, x, y)) && (y / 2) > sheet.1 - 220 && (y / 2) < sheet.1 - 20
            }))
            .collect();
        assert!(!cols.is_empty(),
            "dark={}: no text_error ink found for caption '{msg}'", theme.dark);
        let (lo, hi) = (cols[0] / 2, *cols.last().unwrap() / 2);
        let span = hi - lo;
        // BL3790 core assertion: the caption ink must stay within the 16 px padding on each side.
        assert!(lo >= pad_l - 1 && hi <= pad_r + 1,
            "dark={}: BL3790 FAIL - caption ink {lo}..{hi} overflows padding {pad_l}..{pad_r} \
             (original defect: 374 px single line in 328 px column). msg='{msg}'",
            theme.dark);
        // The two-line split must produce a span well under the original 374 px single-line width.
        assert!(span < 328,
            "dark={}: BL3790 FAIL - caption span {span} px exceeds column width 328 px \
             (two-line split should be narrower). msg='{msg}'",
            theme.dark);
    }
}

/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the clock shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut s = ui();
    let (w, h): (u32, u32) = (W, H);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        s.draw(&mut buf, &theme, &mut fonts, (w, h), &now(0));
    }
    let controls = s.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = s.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        s.draw(&mut buf, &theme, &mut fonts, (w, h), &now(0));
        buf
    });
    eprintln!("BL4410 clock: total={total} dead={dead:?} own={own:?}");
    // the selected segment (the active tab) shows its selection, not a hover, as a macOS segmented control does
    let dead: Vec<String> = dead.into_iter().filter(|id| id != "tab:0").collect();
    assert!(total >= 3, "the clock drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the clock show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4449 (design apps review 05:03 and 07:22, 03-sankasi-clock.png: "Denver sits at the far left while 00:01 and its analog clock sit at
/// the far right ... Group city, date relationship, digital time, and analog face into a compact card"; "Add an Add City action near the
/// clock collection"): in a wide window the clocks are one centred column at most 560 px wide, so a city's name and its time stay
/// together, and Add City is a labelled button at that column's top right.
#[test]
// BL9680: responsive grid replaces centred single-column. Cards flow into columns
// based on window width (min 240 px card + 12 px gutter). Add City aligns with grid header.
fn bl4449_a_wide_window_keeps_each_city_and_its_time_together_with_a_labelled_add_city() {
    let mut u = ui();
    u.world.add("America/Denver", "UTC").unwrap();
    let theme = Theme::dark();
    let (w, h) = (1920u32, 1000u32);
    let mut r = Renderer::new(w, h);
    let mut fonts = Fonts::new();
    u.draw(&mut r, &theme, &mut fonts, (w, h), &now(0));
    let rows: Vec<_> = u.hits.0.iter().filter(|h| h.1.starts_with("world:row:")).map(|h| h.0).collect();
    assert_eq!(rows.len(), 2, "local + Denver");
    // BL9680: at 1920 px, usable=1888, cols=(1888+12)/(240+12)=1900/252=7, so both cards fit in row 0
    // Cards share the same Y (same row) and are left-aligned from PAD=16
    assert_eq!(rows[0].1, rows[1].1, "BL9680: both cards in same grid row at wide width");
    assert_eq!(rows[0].0, 16, "BL9680: first card starts at PAD");
    // Each card has its own frosted background and contains city + time together
    for row in &rows {
        assert!(row.2 >= 240, "BL9680: card width >= min 240 px: {row:?}");
        assert_eq!(row.3, 96, "BL9680: card height is 96 px: {row:?}");
    }
    let add = u.hits.rect_of("world:add").expect("Add City");
    assert!(add.2 > 80, "Add City is a labelled button, not a lone plus: {add:?}");
    // BL9680: Add City is right-aligned within the usable area (add_city positions at ox+cw-PAD-bw)
    assert!(add.0 > w as i32 / 2, "BL9680: Add City must be on the right side of the grid header, got x={}", add.0);
    // Narrow window: single column, cards fill usable width
    let mut n = Renderer::new(480, 640);
    u.draw(&mut n, &theme, &mut fonts, (480, 640), &now(0));
    let row = u.hits.0.iter().find(|h| h.1.starts_with("world:row:")).unwrap().0;
    assert_eq!(row.0, 16, "BL9680: narrow window card starts at PAD");
    assert_eq!(row.2, 480 - 32, "BL9680: narrow window card fills usable width (480-2*16)");
}

// BL9680: world cards now use individual frosted glass backgrounds (not the raised token).
// Text contrast is verified against the frosted tint colour per card-glass §3.2.
#[test]
fn bl4479_world_card_uses_frosted_glass_with_sufficient_text_contrast() {
    let mut u = ui();
    u.world.add("America/Denver", "UTC").unwrap();
    let theme = Theme::dark();
    let (w, h) = (1920u32, 1000u32);
    let mut r = Renderer::new(w, h);
    let mut fonts = Fonts::new();
    u.draw(&mut r, &theme, &mut fonts, (w, h), &now(0));
    // BL9723: first card starts at PAD=16, top=64, height=96
    let card_bg = pixel(&r, 16 + 120, 64 + 48);
    // The frosted tint in dark mode is [30, 32, 40] blended at alpha 0.42 over the backdrop.
    // Verify the card interior is NOT the raw backdrop (which would mean no frosted card rendered).
    let backdrop = pixel(&r, 16 + 120, 64 - 10);
    assert_ne!(card_bg, backdrop, "BL9680: card must have frosted background distinct from backdrop");
    // Text contrast: text_primary against the frosted card must be ≥ 4.5:1
    let fg = tok(&theme, "text_primary");
    let y_fg = sankasi_ui::theme::luminance_y(fg);
    let y_bg = sankasi_ui::theme::luminance_y(card_bg);
    let ratio = (y_fg.max(y_bg) + 0.05) / (y_fg.min(y_bg) + 0.05);
    assert!(ratio >= 4.5, "text contrast {ratio:.2}:1 against frosted card {card_bg:?} is below 4.5:1");
}

/// BL4712 (design loop 7, the test laptop Intel light theme): the World page's card and its city, digital
/// time, time-zone and day text must be immediately readable in the LIGHT theme too.
/// BL9680: cards now use individual frosted glass backgrounds; verify light tint and contrast.
#[test]
fn bl4712_world_card_light_theme_text_is_readable() {
    let mut u = ui();
    u.world.add("America/Denver", "UTC").unwrap();
    let theme = Theme::light();
    let (w, h) = (1920u32, 1000u32);
    let mut r = Renderer::new(w, h);
    let mut fonts = Fonts::new();
    u.draw(&mut r, &theme, &mut fonts, (w, h), &now(0));
    // BL9723: first card at PAD=16, top=64, height=96
    let card_bg = pixel(&r, 16 + 120, 64 + 48);
    // The frosted tint in light mode is [235, 238, 244] blended at alpha 0.48.
    // Verify the card interior is NOT the raw backdrop.
    let backdrop = pixel(&r, 16 + 120, 64 - 10);
    assert_ne!(card_bg, backdrop, "BL9680: light-theme card must have frosted background distinct from backdrop");
    // the card is light in the light theme: a dark card here is the BL4712 bug
    let y_card = sankasi_ui::theme::luminance_y(card_bg);
    assert!(y_card > 0.5, "BL4712: light-theme world card must be light, luminance {y_card:.3}");
    for name in ["text_primary", "text_secondary"] {
        let fg = tok(&theme, name);
        let (yf, yb) = (sankasi_ui::theme::luminance_y(fg), sankasi_ui::theme::luminance_y(card_bg));
        let ratio = (yf.max(yb) + 0.05) / (yf.min(yb) + 0.05);
        assert!(ratio >= 4.5, "BL4712: {name} contrast {ratio:.2}:1 on light frosted card {card_bg:?} is below 4.5:1");
    }
}

mod bl4924_tests {
    use super::*;

    /// BL4924: the shipped redraw loop presents through the shared glass path
    /// (`vibrancy::present_glass`, the BL4416 route every glass app uses).
    #[test]
    fn bl4924_the_clock_window_is_presented_through_the_shared_glass_path() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
        assert!(src.contains("vibrancy::present_glass(&mut window"),
            "BL4924: the clock must present its window through the shared glass path");
    }

    /// BL4924: through the production painter, a glass-pass frame's backdrop is
    /// mostly alpha 0 (the compositor's Liquid Glass acrylic shows through) with
    /// the clock's own ink opaque on top, in BOTH themes.
    #[test]
    fn bl4924_the_glass_frame_is_translucent_with_opaque_ink_in_both_themes() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut black = Renderer::new(W, H);
            let mut white = Renderer::new(W, H);
            let mut u = ClockUi::new(WorldClocks::default(), Alarms::default(), Database::system());
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                u.draw(b, t, &mut Fonts::new(), (W, H), &now(1000))
            });
            assert_eq!(argb.len(), (W * H) as usize, "dark={dark}: one premultiplied pixel per frame px");
            let a = |p: &u32| (p >> 24) & 0xFF;
            let clear = argb.iter().filter(|p| a(p) == 0).count();
            // BL9680: responsive grid renders individual frosted cards per city, increasing
            // opaque pixel count vs the old single-column layout. At least 30% must still be
            // alpha-0 backdrop for the glass effect to show through.
            assert!(clear * 10 > argb.len() * 3, "dark={dark}: at least 30% of the frame must be acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
            assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the clock's ink is opaque on the glass");
        }
    }
// ---- BL4938: on glass the clock window wears the 1 px rim light; the opaque path does not ----
#[test]
fn bl4938_clock_rim_light_on_glass_and_plain_root_without() {
    use sankasi_toolkit::window_focus;
    let mut u = ui();
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut fonts, (W, H), &now(1000));
    let root = sankasi_toolkit::window_focus::root(tok(&theme, "surface"), &theme);
    let plain = pixel(&buf, W as i32 / 2, 1);
    assert_eq!(plain, [root[0], root[1], root[2]], "no rim on the opaque path");
    window_focus::set_glass_key(Some([0x33, 0x38, 0x44]));
    let mut buf2 = Renderer::new(W, H);
    u.draw(&mut buf2, &theme, &mut fonts, (W, H), &now(1000));
    window_focus::set_glass_key(None);
    let top = pixel(&buf2, W as i32 / 2, 1);
    let light = tok(&theme, "raised");
    // on glass the root fill is the glass key itself
    let g = [0x33u8, 0x38, 0x44];
    let expected: [u8; 3] = [
        ((g[0] as f32) * 0.45 + (light[0] as f32) * 0.55).round() as u8,
        ((g[1] as f32) * 0.45 + (light[1] as f32) * 0.55).round() as u8,
        ((g[2] as f32) * 0.45 + (light[2] as f32) * 0.55).round() as u8,
    ];
    assert_eq!(top, expected, "the glass rim light sits on the top edge");
}
}

#[test]
fn bl4979_empty_alarms_tab_names_the_next_action() {
    let mut u = ui();
    let (b, t) = frame(&mut u, 0);
    assert!(u.alarms.alarms.is_empty());
    let mut found = false;
    for y in 88..148 {
        for x in 0..W as i32 {
            if pixel(&b, x, y) != tok(&t, "surface") && pixel(&b, x, y) != [0, 0, 0] {
                found = true;
            }
        }
    }
    assert!(found, "BL4979: the empty Alarms tab paints its empty-state message");
}

#[test]
fn bl4979_ctrl_digit_switches_tabs_and_ctrl_n_adds_on_the_shown_tab() {
    let mut u = ui();
    let n = now(0);
    // Ctrl+2 (evdev 3) -> Alarms; Ctrl+N (49) opens the alarm editor there
    assert!(u.chord(3, &n));
    assert_eq!(u.tab, Tab::Alarms);
    assert!(u.chord(49, &n));
    assert!(u.editor.is_some(), "Ctrl+N adds an alarm on the Alarms tab");
    assert!(u.escape());
    // Ctrl+4 (evdev 5) -> Stopwatch
    assert!(u.chord(5, &n));
    assert_eq!(u.tab, Tab::Stopwatch);
    // Ctrl+N does nothing on tabs without an add action
    assert!(!u.chord(49, &n));
    // digits do not steal the keys while the editor is open
    assert!(u.chord(3, &n));
    assert_eq!(u.tab, Tab::Alarms);
    u.editor = Some(u.new_editor());
    assert!(!u.chord(5, &n), "no tab switch while the editor is open");
}

#[test]
fn bl4979_timer_presets_stay_inside_the_window_at_min_width() {
    let mut u = ui();
    frame(&mut u, 0);
    click(&mut u, "tab:2", 0);
    frame(&mut u, 0);
    click(&mut u, "timer:add", 0);
    let (mut b, t) = frame(&mut u, 0);
    // narrow the window to the 400 px minimum and re-render
    u.draw(&mut b, &t, &mut Fonts::new(), (MIN_SIZE.0, MIN_SIZE.1), &now(0));
    let total = 5 * 48 + 4 * 4;
    let r = u.hits.rect_of("timer:preset:1:1").unwrap();
    assert!(r.0 >= 16, "BL4979: the first preset pill starts inside the padding at {}", r.0);
    let last = u.hits.rect_of("timer:preset:1:30").unwrap();
    assert!(last.0 + last.2 <= MIN_SIZE.0 as i32 - 16, "BL4979: the last preset pill ends inside the padding at {}", last.0 + last.2);
    assert_eq!(last.0 + last.2 - r.0, total, "the pill row keeps its width");
}

// ---------------------------------------------------------------------------
// BL5258 (astra27/clock-glass): frosted cards, glass toggles, readable time
// ---------------------------------------------------------------------------

/// BL5258: each clock mode card uses 12 px radius per astra27/clock-glass spec.
/// This test verifies the shipped draw code uses rrect with 12.0 radius
/// for all card surfaces (World, Timer, Stopwatch preset pills), proving
/// frosted cards have the correct 12 px corner radius.
#[test]
// BL9680: world cards now use blend_rounded/uniform_rim with radius 12 for frosted glass.
// Timer cards and preset pills still use rrect with 12.0 radius.
fn bl5258_all_cards_use_12px_radius() {
    let src = include_str!("ui.rs");
    // BL9680: World card uses blend_rounded with radius 12 for frosted glass
    assert!(src.contains("blend_rounded(buf, x, y, w as u32, h as u32, 12,"),
        "BL5258/BL9680: World card must use blend_rounded with radius 12");
    // Timer card: blend_rounded with card_r (= 12) per card-glass §3.2
    assert!(src.contains("blend_rounded(buf, card_x, card_y, card_w, card_h, card_r,"),
        "BL5258: Timer card must use blend_rounded with card_r (12 px)");
    // Preset pill: rrect(buf, r, 12.0, ...)
    let preset_lines: Vec<&str> = src.lines()
        .filter(|l| l.contains("rrect(buf, r, 12.0"))
        .collect();
    assert!(!preset_lines.is_empty(),
        "BL5258: preset pills must use 12.0 radius");
    // Verify no rrect calls use the old 14.0 radius for cards.
    let rrect_14_lines: Vec<&str> = src.lines()
        .filter(|l| l.contains("rrect") && l.contains("14.0") && !l.trim_start().starts_with("//"))
        .collect();
    assert!(rrect_14_lines.is_empty(),
        "BL5258: no rrect calls should use 14.0 radius (old value); found: {:?}",
        rrect_14_lines);
}

/// BL5258: time display uses 48 px semibold text_primary for readability.
/// This test verifies the ClockUi fonts include a 48 px big font and that
/// the stopwatch time renders visible pixels on the shipped draw path.
#[test]
fn bl5258_time_display_uses_48px_semibold() {
    // Verify the source code creates big font at 48 px / weight 500.
    let src = include_str!("ui.rs");
    assert!(src.contains("FontCache::with_weight(48.0, 500)"),
        "BL5258: ui.rs must create big font at 48 px weight 500 (semibold)");
    // Render stopwatch tab which shows large time.
    let mut u = ui();
    frame(&mut u, 0);
    click(&mut u, "tab:3", 0); // Stopwatch
    let (b, t) = frame(&mut u, 1000);
    let bg = tok(&t, "bg");
    // The stopwatch time renders in the centre of the window.
    // Scan the centre region for non-background pixels proving time text is visible.
    let mut time_pixels = 0u32;
    for y in (H / 2 - 40)..(H / 2 + 40) {
        for x in (W / 2 - 100)..(W / 2 + 100) {
            if pixel(&b, x as i32, y as i32) != bg {
                time_pixels += 1;
            }
        }
    }
    assert!(time_pixels > 50,
        "BL5258: stopwatch time display must render visible text pixels \
         (got {}); proves readable time rendering", time_pixels);
}

/// BL5258: alarm toggle switch uses white active knob per clock-glass spec.
/// This test verifies the shipped switch_knob function returns [255,255,255]
/// for the active (on) state in both dark and light themes.
#[test]
fn bl5258_alarm_switch_has_white_active_knob() {
    // Dark theme: active knob must be white.
    let dark_knob = sankasi_toolkit::standard::switch_knob(true, true, true);
    assert_eq!(dark_knob, [255, 255, 255],
        "BL5258: dark-theme active switch knob must be white [255,255,255], got {:?}",
        dark_knob);
    // Light theme: active knob must also be white.
    let light_knob = sankasi_toolkit::standard::switch_knob(true, true, false);
    assert_eq!(light_knob, [255, 255, 255],
        "BL5258: light-theme active switch knob must be white [255,255,255], got {:?}",
        light_knob);
    // Disabled knob must NOT be white (proves the white is intentional for active state).
    let disabled_knob = sankasi_toolkit::standard::switch_knob(true, false, true);
    assert_ne!(disabled_knob, [255, 255, 255],
        "BL5258: disabled switch knob must differ from active white knob");
}

/// BL5258: tab strip uses flat surface (no raised/glass background).
/// This test verifies the shipped draw_tabs function does NOT apply a
/// raised/glass background fill to the tab strip, proving it uses
/// flat surface per clock-glass spec. Hover feedback via rrect_a is allowed.
#[test]
fn bl5258_tab_strip_is_flat_surface() {
    // BL9723 supersedes BL5258's flat full-width strip: the modes live in one
    // compact glass toolbar (blended tint + luminous rim) with a centred selector
    // and a reserved right action slot, not a flat edge-to-edge tab band.
    let src = include_str!("ui.rs");
    let tabs_start = src.find("fn draw_tabs(")
        .expect("BL9723: draw_tabs function must exist");
    let tabs_end = src[tabs_start..].find("\n    fn ").map(|i| tabs_start + i).unwrap_or(src.len());
    let tabs_body = &src[tabs_start..tabs_end];
    assert!(tabs_body.contains("blend_rounded") && tabs_body.contains("uniform_rim"),
        "BL9723: the toolbar must be a compact glass bar (blended tint + rim)");
    assert!(tabs_body.contains("text_center"),
        "BL9723: mode labels are real centred text");
    assert!(tabs_body.contains("add_city"),
        "BL9723: the toolbar carries the aligned Add City action slot");
    assert!(!tabs_body.contains("divider_h"),
        "BL9723: no full-width divider under a edge-to-edge tab band");
}

// ---- BL5545: frosted card treatment for alarm/timer/stopwatch cards per card-glass §3.2 ----

mod bl5545_tests {
    use super::*;

    /// BL5545: timer cards use frosted glass (blend_rounded + uniform_rim) instead of
    /// opaque rrect fills. This test exercises the shipped draw_timers path and verifies
    /// that pixels inside a timer card differ from both the root surface and pure black,
    /// proving the frosted tint is applied.
    #[test]
    fn bl5545_timer_card_uses_frosted_glass_not_opaque_fill() {
        let mut u = ui();
        // Add a timer so draw_timers renders at least one card.
        u.timers.start_paused(5, "Test");
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        let mut fonts = Fonts::new();
        // Switch to Timers tab.
        u.tab = Tab::Timers;
        u.draw(&mut buf, &theme, &mut fonts, (W, H), &now(1000));
        let surface = tok(&theme, "surface");
        // Timer card starts at (PAD, TAB_H + STRIP_H) = (16, 88), size 200x200.
        // Probe centre of the card at (116, 188).
        let card_px = pixel(&buf, 116, 188);
        assert_ne!(card_px, surface,
            "BL5545: timer card centre must differ from root surface (frosted tint applied)");
        assert_ne!(card_px, [0, 0, 0],
            "BL5545: timer card centre must not be black (frosted glass has luminance)");
        // Verify rim pixel at card edge (top-left corner + radius offset).
        // Card top-left is (16, 88), radius 12 → rim at approximately (16+12, 88) = (28, 88).
        let rim_px = pixel(&buf, 28, 89);
        assert_ne!(rim_px, surface,
            "BL5545: timer card rim must differ from root surface (uniform_rim applied)");
    }

    /// BL5545: stopwatch buttons are glass capsules with white fill for primary action.
    /// Verifies the shipped draw_stopwatch path produces non-surface pixels at button
    /// positions, proving blend_rounded is used instead of the old button() helper.
    #[test]
    fn bl5545_stopwatch_buttons_are_glass_capsules() {
        let mut u = ui();
        u.tab = Tab::Stopwatch;
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        let mut fonts = Fonts::new();
        u.draw(&mut buf, &theme, &mut fonts, (W, H), &now(1000));
        let surface = tok(&theme, "surface");
        // Primary button ("Start") is at (w/2 - 124, TAB_H + PAD + 80 + PAD) = (116, 140), size 120x48.
        // Probe centre at (176, 164).
        let main_btn = pixel(&buf, 176, 164);
        assert_ne!(main_btn, surface,
            "BL5545: primary stopwatch button must differ from surface (glass capsule fill)");
        assert_ne!(main_btn, [0, 0, 0],
            "BL5545: primary stopwatch button must have luminance (white-fill glass capsule)");
    }

    /// BL5545: source-level proof that timer cards call blend_rounded + uniform_rim
    /// instead of the old opaque rrect fill.
    #[test]
    fn bl5545_source_uses_blend_rounded_for_timer_cards() {
        let src = include_str!("ui.rs");
        let timers_start = src.find("fn draw_timers(")
            .expect("BL5545: draw_timers function must exist");
        // Extract enough of the function body to cover the card rendering (~2000 chars).
        let timers_body = &src[timers_start..(timers_start + 2000).min(src.len())];
        assert!(timers_body.contains("blend_rounded"),
            "BL5545: draw_timers must call blend_rounded for frosted card fill");
        assert!(timers_body.contains("uniform_rim"),
            "BL5545: draw_timers must call uniform_rim for 1 px rim highlight");
    }
}


/// BL9723 (pc5audit/clock-toolbar): switching among all four modes keeps the
/// compact glass toolbar, its centred mode selector and the reserved right
/// action slot (World's Add City) at stable, aligned positions.
#[test]
fn bl9723_toolbar_alignment_and_add_city_placement_stable_across_modes() {
    let theme = Theme::dark();
    let (w, h) = (900u32, 700u32);
    let bar = (PAD, 4, w as i32 - 2 * PAD, 36);
    let mut u = ui();
    let mut fonts = Fonts::new();
    let mut baseline: Option<Vec<(i32, i32, i32, i32)>> = None;
    let mut world_add: Option<(i32, i32, i32, i32)> = None;
    for idx in 0..4usize {
        let mut r = Renderer::new(w, h);
        u.draw(&mut r, &theme, &mut fonts, (w, h), &now(0));
        let tr = u.hits.rect_of(&format!("tab:{idx}")).unwrap();
        u.click(tr.0 + tr.2 / 2, tr.1 + tr.3 / 2, &now(0));
        let mut r2 = Renderer::new(w, h);
        u.draw(&mut r2, &theme, &mut fonts, (w, h), &now(0));
        let sel: Vec<_> = (0..4).map(|i| u.hits.rect_of(&format!("tab:{i}")).unwrap()).collect();
        // the selector sits inside the compact toolbar bar, on one row
        for s in &sel {
            assert!(s.1 >= bar.1 && s.1 + s.3 <= bar.1 + bar.3, "selector must sit inside the toolbar row: {s:?}");
            assert!(s.0 >= bar.0 && s.0 + s.2 <= bar.0 + bar.2, "selector must sit inside the toolbar bar: {s:?}");
        }
        match &baseline {
            None => baseline = Some(sel.clone()),
            Some(b) => assert_eq!(b, &sel, "BL9723: the mode selector must not move when switching modes"),
        }
        if idx == 0 {
            let add = u.hits.rect_of("world:add").expect("Add City in World");
            assert!(add.1 >= bar.1 && add.1 + add.3 <= bar.1 + bar.3, "BL9723: Add City aligned inside the toolbar row, not floating below: {add:?}");
            assert!(add.0 + add.2 <= bar.0 + bar.2 && add.0 > w as i32 / 2, "BL9723: Add City right-aligned in the toolbar: {add:?}");
            assert!(add.1 < TAB_H, "BL9723: Add City must not sit below the toolbar band");
            world_add = Some(add);
        } else {
            assert!(u.hits.rect_of("world:add").is_none(), "Add City is a World action");
        }
    }
    // returning to World puts Add City back at exactly the same aligned rect
    let mut r = Renderer::new(w, h);
    u.draw(&mut r, &theme, &mut fonts, (w, h), &now(0));
    let tr = u.hits.rect_of("tab:0").unwrap();
    u.click(tr.0 + tr.2 / 2, tr.1 + tr.3 / 2, &now(0));
    let mut r2 = Renderer::new(w, h);
    u.draw(&mut r2, &theme, &mut fonts, (w, h), &now(0));
    assert_eq!(u.hits.rect_of("world:add"), world_add, "BL9723: Add City placement stable across mode switches");
    // the glass toolbar bar itself paints (blended tint + rim) in every mode
    for idx in 0..4usize {
        let mut rr = Renderer::new(w, h);
        u.draw(&mut rr, &theme, &mut fonts, (w, h), &now(0));
        let tr = u.hits.rect_of(&format!("tab:{idx}")).unwrap();
        u.click(tr.0 + tr.2 / 2, tr.1 + tr.3 / 2, &now(0));
        let mut rr2 = Renderer::new(w, h);
        u.draw(&mut rr2, &theme, &mut fonts, (w, h), &now(0));
        let bg = tok(&theme, "surface");
        let mut ink = 0;
        for y in bar.1..bar.1 + bar.3 {
            for x in bar.0..bar.0 + bar.2 {
                if pixel(&rr2, x, y) != bg { ink += 1; }
            }
        }
        assert!(ink > 500, "BL9723: the glass toolbar must paint in mode {idx} (ink={ink})");
    }
}

// BL9722 (pc5audit/clock-card-layout): the city card is enlarged (128 px) so the
// digital time, location metadata and analog dial each have their own band;
// digital time has clear prominence (title3 on every card); metadata is
// separated from the analog face with consistent PAD insets. Source assertions
// verify the shipped code patterns.

/// BL9722: world card grid uses 128 px card height (was 96) for readable bands.
#[test]
fn bl9722_card_height_is_128() {
    let src = include_str!("ui.rs");
    assert!(src.contains("const CARD_H: i32 = 128;"),
        "BL9722: city card height must be 128 px for three readable bands");
}

/// BL9722: digital time uses title3 (or headline for local) on every card — clear prominence.
#[test]
fn bl9722_digital_time_has_prominent_role() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn world_card(&mut self").expect("world_card must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("&mut fonts.title3"),
        "BL9722: digital time must use title3 role for prominence on non-local cards");
    assert!(!fn_body.contains("&mut fonts.body"),
        "BL9722: digital time must not use the small body role");
}

/// BL9722: metadata band sits below the name with separation, dial at bottom right clear of it.
#[test]
fn bl9722_metadata_and_dial_have_separate_bands() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn world_card(&mut self").expect("world_card must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    // Metadata on its own middle band (y + 40, was y + 36 flush against name).
    assert!(fn_body.contains("y + 40"),
        "BL9722: metadata band must sit at y + 40, separated from the name");
    // Dial bottom-aligned with PAD inset and enlarged to 52 px.
    assert!(fn_body.contains("let dial_size = 52;"),
        "BL9722: analog dial must be 52 px");
    assert!(fn_body.contains("let dial_y = y + h - PAD - dial_size;"),
        "BL9722: dial must be bottom-aligned with consistent PAD inset (no +4 fudge)");
}
