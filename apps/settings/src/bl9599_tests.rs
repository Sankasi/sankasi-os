//! BL9599 (astra57/keyboard-contextual-help-density): the Keyboard pane kept every function-key and shortcut
//! instruction as caption prose on the page, which dominated `25-settings-keyboard.png`. Each section now keeps one
//! 11 px / 16 px summary line and its prose sits behind a 28 px Help target the keyboard can reach; the hardware
//! line (Dell's Fn+Esc) shows only on a matching machine. These tests drive the shipped `keyboard::draw` /
//! `hits::perform` path on generic and Dell fixtures.

use crate::panels::hits::{self, Act};
use crate::panels::keyboard::{self, HELP_TARGET_H, SUMMARY_LINE_H, SUMMARY_PX, SUMMARY_WIDTH};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 960;
/// The review viewport's pane: the window's content height less the 44 px Reset footer band and the 28 px margin
/// the host enforces (state.rs), which is what `drawable_bottom` is set to.
const VIEW_H: i32 = 508;
const FOOTER_H: i32 = 44;
/// The first words of the Dell hardware line.
const DELL_LINE: &str = "This Dell laptop's firmware";

struct Fixture {
    buf: Renderer,
    font: FontCache,
    theme: Theme,
}

fn draw_page(dell: Option<bool>) -> Fixture {
    keyboard::close_help();
    keyboard::set_dell_fn_lock(dell);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let buf_h = (VIEW_H + FOOTER_H) as u32;
    let mut buf = Renderer::new(W, buf_h);
    buf.clear(theme.panel);
    hits::clear();
    keyboard::clear_texts();
    keyboard::with_sheet(None, || {
        crate::panels::draw_keyboard_for_test(&mut buf, &theme, &mut font, 220, 16, 700);
    });
    keyboard::set_dell_fn_lock(None);
    Fixture { buf, font, theme }
}

/// Every hit drawn on the last page, in page order.
fn help_targets() -> Vec<(i32, i32, u32, u32)> {
    hits::all()
        .into_iter()
        .filter_map(|h| match h.act {
            Act::KeyboardHelp(id) => Some((h.x, h.y, h.w.max(0) as u32, h.h.max(0) as u32, id)),
            _ => None,
        })
        .map(|(x, y, w, h, _)| (x, y, w, h))
        .collect()
}

fn drawn_texts() -> Vec<String> {
    keyboard::drawn_texts()
}

/// The generic machine: no hardware line anywhere on the page; three 28 px Help targets, one per prose section.
#[test]
fn bl9599_generic_machine_shows_summaries_and_help_targets_without_the_hardware_line() {
    let f = draw_page(Some(false));
    let page = drawn_texts().join("\n");
    assert!(!page.contains("Dell") && !page.contains("Fn+Esc"), "the generic machine shows no Dell line: {page}");
    let helps = help_targets();
    assert_eq!(helps.len(), 3, "one Help target per section: {helps:?}");
    for (_, _, w, h) in &helps {
        assert_eq!((*w, *h), (HELP_TARGET_H, HELP_TARGET_H), "the Help target is 28 px");
    }
    // the function-key card's prose is gone: the page carries the summary, not the three caption lines
    assert!(page.contains("The top row does media actions, or ordinary F1-F12 keys."), "the Function Keys summary");
    assert!(!page.contains("Off: the top row does volume"), "the Function Keys prose left the page");
    assert!(page.contains("Move focus between controls with Tab and Shift+Tab."), "the navigation summary");
    assert!(!page.contains("Press the Tab key to move focus forward and Shift Tab"), "the navigation prose left the page");
    assert!(page.contains("Speak instead of typing, wherever you can type text."), "the Dictation summary");
    assert!(!page.contains("To start dictating, use the shortcut or select"), "the Dictation prose left the page");
    let _ = &f;
}

/// The Dell fixture: the firmware line is the one hardware-specific instruction. It is appended to the Function
/// Keys summary on the page (the person need not open Help for it), and the pop-over holds the full prose.
#[test]
fn bl9599_dell_machine_shows_the_fn_lock_line_only_where_it_matches() {
    let mut f = draw_page(Some(true));
    let summaries = keyboard::drawn_summaries();
    assert_eq!(summaries.len(), 3, "one summary per section: {summaries:?}");
    let nav = summaries.iter().find(|(id, ..)| id == "navigation").unwrap();
    assert_eq!(nav.1, nav.2, "the generic summary is not touched by the hardware: {}", nav.2);
    let fn_keys = summaries.iter().find(|(id, ..)| id == "function_keys").expect("the Function Keys summary");
    assert!(fn_keys.1.starts_with("The top row does media actions, or ordinary F1-F12 keys. "), "the summary with the hardware line: {}", fn_keys.1);
    assert!(fn_keys.1.contains(DELL_LINE) && fn_keys.1.contains("Fn+Esc"), "the hardware line is in the Function Keys summary");
    assert!({
        let cap = FontCache::new(SUMMARY_PX);
        cap.measure(&fn_keys.2)
    } <= keyboard::SUMMARY_WIDTH as f32, "one line: {}", fn_keys.2);

    // the Function Keys Help target opens the pop-over with the full prose, hardware line included
    hits::perform(&Act::KeyboardHelp("function_keys")).unwrap();
    keyboard::clear_texts();
    keyboard::with_sheet(None, || {
        crate::panels::draw_keyboard_for_test(&mut f.buf, &f.theme, &mut f.font, 220, 16, 700);
    });
    let popped = drawn_texts().join("\n");
    keyboard::set_dell_fn_lock(None);
    assert_eq!(keyboard::help_open_id(), Some("function_keys"));
    assert!(popped.contains("Off: the top row does volume"), "the pop-over holds the prose: {popped}");
    assert!(popped.contains("On: F1-F12 are ordinary function keys."), "the pop-over holds the prose: {popped}");
    assert!(popped.contains(DELL_LINE), "the pop-over holds the hardware line");

    // the pop-over's Close button is a hit and a keyboard action
    let close = hits::all().into_iter().find(|h| matches!(h.act, Act::KeyboardHelpClose)).expect("the Close button");
    assert!(close.h >= 28, "Close is a 28 px target: {}", close.h);
    hits::perform(&Act::KeyboardHelpClose).unwrap();
    assert_eq!(keyboard::help_open_id(), None, "Close closes the pop-over");
    // any other action closes it too
    hits::perform(&Act::KeyboardHelp("dictation")).unwrap();
    assert_eq!(keyboard::help_open_id(), Some("dictation"));
    // the target's own press keeps its pop-over (pressing it again is the toggle that closes it)
    keyboard::note_action(Act::KeyboardHelp("dictation"), true);
    keyboard::with_sheet(None, || {
        crate::panels::draw_keyboard_for_test(&mut f.buf, &f.theme, &mut f.font, 220, 16, 700);
    });
    assert_eq!(keyboard::help_open_id(), Some("dictation"), "the target's own draw keeps its pop-over");
    hits::perform(&Act::FnKeysStandardToggle).unwrap();
    assert_eq!(keyboard::help_open_id(), None, "another action closes the pop-over");
}

/// The Help target is keyboard-reachable: its hit rect is registered on the drawn page (the host's focus ring and
/// Tab walk read the same rects), it is a 28 px target, and activating it opens its section's prose in the pop-over.
#[test]
fn bl9599_help_target_is_a_registered_keyboard_reachable_control() {
    let mut f = draw_page(Some(false));
    for (id, expected) in [("navigation", "Press Tab to move focus forward"), ("dictation", "Microphone source"), ("function_keys", "On: F1-F12")] {
        let target = hits::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::KeyboardHelp(i) if i == id))
            .unwrap_or_else(|| panic!("the {id} Help target is not a hit rect"));
        assert_eq!(target.h, HELP_TARGET_H as i32, "28 px target");
        assert_eq!(target.w, HELP_TARGET_H as i32, "28 px target");
        hits::perform(&Act::KeyboardHelp(id)).unwrap();
        keyboard::clear_texts();
        keyboard::with_sheet(None, || {
            crate::panels::draw_keyboard_for_test(&mut f.buf, &f.theme, &mut f.font, 220, 16, 700);
        });
        let text = drawn_texts().join("\n");
        assert!(text.contains(expected), "the {id} pop-over holds its prose");
        keyboard::close_help();
    }
}

/// The summaries stay one line: each drawn summary fits the section's text column on both fixtures, so no summary
/// wraps into a second line that would push the sections below it (and the last one's controls) toward the footer.
#[test]
fn bl9599_summaries_stay_one_line_on_both_fixtures() {
    for dell in [Some(false), Some(true)] {
        let _f = draw_page(dell);
        let summaries = keyboard::drawn_summaries();
        assert_eq!(summaries.len(), 3, "dell={dell:?}: one summary per section");
        let cap = FontCache::new(SUMMARY_PX);
        for (id, full, drawn) in &summaries {
            assert!(cap.measure(drawn).ceil() as f32 <= SUMMARY_WIDTH as f32, "dell={dell:?}: {id} summary is one line");
            if dell == Some(false) {
                assert_eq!(full, drawn, "dell={dell:?}: {id} summary needs no cut");
            }
        }
    }
}
