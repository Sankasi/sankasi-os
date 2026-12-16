//! BL9889 (owner/settings-mac-displays): the Displays pane's Refresh rate control is a popup, not a cycle.
//! macOS Lists the display's own rates ("120 Hz", "60 Hz", ...) in a menu under the control; clicking the control used to
//! step to the next rate, which hid every rate the display does offer behind repeated clicks.
//!
//! The list is the monitor's published rates (`desktop_config::refresh_rates_of`) — nothing is invented: a display that
//! reports one rate gets one row. Choosing a row writes the rate through the same path the arrangement's Apply uses
//! (`display_change::output` → `ModeEdit::Refresh`), so the change is proposed, confirmed or reverted like every other
//! display edit.
//!
//! One list is open at a time; it is drawn last, over the pane.

use sankasi_appui::dropdown::Outcome;
use sankasi_appui::{ActiveDropdown, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    static START: std::time::Instant = std::time::Instant::now();
}

/// The list that is up: which monitor, the rates it offered, and the widget.
struct Open {
    output: String,
    rates: Vec<u32>,
    active: ActiveDropdown,
}

fn now_ms() -> u64 {
    START.with(|s| s.elapsed().as_millis() as u64)
}

/// A rate as the control and its list spell it.
pub fn rate_label(hz: u32) -> String {
    format!("{hz} Hz")
}

/// The list's rows: the display's rates, highest first (the order the compositor publishes them in).
pub fn rate_labels(rates: &[u32]) -> Vec<String> {
    rates.iter().map(|&hz| rate_label(hz)).collect()
}

/// The row a rate selects: the first row whose rate is `hz`, else the highest row (a rate that is no longer published).
pub fn rate_index(rates: &[u32], hz: u32) -> usize {
    rates.iter().position(|&r| r == hz).unwrap_or(0)
}

/// Whether the list is up.
pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// Close the list without choosing (Escape, a click outside).
pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
}

/// Open the list for `output`, anchored on `trigger` (x, y, w, h). A display with no rates opens nothing.
pub fn open(output: &str, trigger: (i32, i32, i32, i32), rates: &[u32], current: u32) -> bool {
    if rates.is_empty() {
        close();
        return false;
    }
    let options = rate_labels(rates);
    let selected = rate_index(rates, current);
    let active = ActiveDropdown::open(&format!("refresh-{output}"), options, selected, trigger, now_ms());
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open {
            output: output.to_string(),
            rates: rates.to_vec(),
            active,
        })
    });
    true
}

/// Write the chosen rate through the display-change path (proposed, then kept or reverted with the rest of the edit).
fn apply(output: &str, hz: u32) -> Result<(), String> {
    crate::display_change::output(output, crate::display_layout::ModeEdit::Refresh(hz))
}

/// The rate a row stands for (None once the list is closed).
pub fn chosen_rate() -> Option<(String, u32)> {
    OPEN.with(|o| {
        let o = o.borrow();
        let op = o.as_ref()?;
        let hz = *op.rates.get(op.active.dd.selected)?;
        Some((op.output.clone(), hz))
    })
}

/// A click while the list is open: a row chooses, anything else closes it. True when the click was the list's.
pub fn click(x: i32, y: i32) -> bool {
    let clicked = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(open) = o.as_mut() else { return None };
        let chosen = match open.active.dd.click(x, y) {
            Outcome::Chosen(i) => Some((open.output.clone(), open.rates.clone(), i)),
            _ => None,
        };
        *o = None;
        Some(chosen)
    });
    let Some(clicked) = clicked else { return false };
    if let Some((output, rates, i)) = clicked {
        if let Some(&hz) = rates.get(i) {
            if let Err(e) = apply(&output, hz) {
                eprintln!("sankasi-settings: refresh rate: {e}");
            }
        }
    }
    true
}

/// A key while the list is open. True when the list handled it.
pub fn key(code: u32) -> bool {
    let (out, output, rates) = match OPEN.with(|o| {
        o.borrow_mut().as_mut().map(|op| {
            (
                op.active.dd.key(code, now_ms()),
                op.output.clone(),
                op.rates.clone(),
            )
        })
    }) {
        Some(v) => v,
        None => return false,
    };
    match out {
        Outcome::Chosen(i) => {
            close();
            if let Some(&hz) = rates.get(i) {
                if let Err(e) = apply(&output, hz) {
                    eprintln!("sankasi-settings: refresh rate: {e}");
                }
            }
            true
        }
        Outcome::Closed => {
            close();
            true
        }
        Outcome::Handled => true,
        Outcome::Ignored => false,
    }
}

/// Type-to-filter while the list is open.
pub fn text(s: &str) -> bool {
    OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| op.active.dd.type_text(s, now_ms()) != Outcome::Ignored)
            .unwrap_or(false)
    })
}

/// A pointer move while the list is open.
pub fn hover(x: i32, y: i32) -> bool {
    OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| op.active.dd.hover(x, y))
            .unwrap_or(false)
    })
}

/// Scroll the list.
pub fn scroll(dy: f64) -> bool {
    OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| op.active.dd.scroll(dy))
            .unwrap_or(false)
    })
}

/// The open list's popup rectangle and its row rectangles (for tests and the pointer path).
pub fn geometry() -> Option<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32)>)> {
    OPEN.with(|o| {
        o.borrow().as_ref().map(|op| (
            op.active.dd.popup,
            op.active.dd.rows.iter().map(|(r, _)| *r).collect(),
        ))
    })
}

/// The monitor the list is open for.
pub fn open_for() -> Option<String> {
    OPEN.with(|o| o.borrow().as_ref().map(|op| op.output.clone()))
}

/// Draw the open list over the frame (call last, above the pane).
pub fn draw(buf: &mut Renderer, theme: &Theme) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(op) = o.as_mut() else { return };
        FONTS.with(|f| {
            let mut f = f.borrow_mut();
            let fonts = f.get_or_insert_with(Fonts::new);
            let (w, h) = buf.size();
            let reduce = crate::desktop_config::load().reduce_motion;
            op.active.dd.draw_popup(
                buf,
                theme,
                fonts,
                op.active.trigger,
                (w as i32, h as i32),
                now_ms(),
                reduce,
            );
        });
    });
}
#[cfg(test)]
mod bl9889_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// A monitor published to the settings app with three rates, the way the compositor publishes them
    /// (highest first), and a desktop.json under a per-test runtime dir.
    fn publish_dp1() {
        crate::display_layout::install_test_positions(vec![("DP-1".into(), 0, 0)]);
        let dir = std::env::temp_dir().join(format!(
            "sk-bl9889-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        let mode = |hz: f64| format!("{{\"w\":1920,\"h\":1080,\"hz\":{hz}}}");
        let out = format!(
            "{{\"name\":\"DP-1\",\"primary\":true,\"physical_w\":1920,\"physical_h\":1080,\"refresh_hz\":60,\"scale\":1.0,\"position_x\":0,\"position_y\":0,\"mirrored\":false,\"modes\":[{},{},{}],\"vrr_capable\":false,\"vrr_enabled\":false}}",
            mode(60.0), mode(120.0), mode(144.0)
        );
        std::fs::write(dir.join("sankasi/outputs.json"), format!("{{\"outputs\":[{out}]}}")).unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.to_str().unwrap());
    }

    #[test]
    fn bl9889_the_list_spells_each_rate_with_hertz() {
        close();
        assert_eq!(rate_label(144), "144 Hz");
        assert_eq!(rate_labels(&[144, 120, 60]), vec!["144 Hz", "120 Hz", "60 Hz"]);
    }

    #[test]
    fn bl9889_the_current_rate_selects_its_row_and_an_unpublished_one_falls_back_to_the_first() {
        let rates = [144u32, 120, 60];
        assert_eq!(rate_index(&rates, 120), 1);
        assert_eq!(rate_index(&rates, 60), 2);
        // A rate the display no longer publishes (it was unplugged or the mode dropped): the highest row.
        assert_eq!(rate_index(&rates, 75), 0);
    }

    #[test]
    fn bl9889_a_display_with_no_rates_opens_no_list() {
        close();
        assert!(!open("DP-1", (0, 0, 184, 28), &[], 60), "a display that reports no rate has no list to open");
        assert!(!is_open(), "nothing is open");
        assert!(geometry().is_none(), "no geometry when nothing is open");
    }

    #[test]
    fn bl9889_the_control_lists_the_monitors_rates_and_a_choice_writes_it() {
        close();
        publish_dp1();
        // 144 Hz is the current rate: the list marks its row and offers all three.
        assert!(open("DP-1", (400, 300, 184, 28), &[144, 120, 60], 144));
        assert!(is_open());
        assert_eq!(open_for().as_deref(), Some("DP-1"));
        // Down to 120 Hz, Enter chooses it: the write goes through the display-change path.
        assert!(key(sankasi_appui::dropdown::keys::DOWN), "Down moves through the list");
        assert!(key(sankasi_appui::dropdown::keys::ENTER), "Enter chooses the highlighted rate");
        assert!(!is_open(), "the list closes after a choice");
        assert_eq!(
            crate::desktop_config::output_refresh_setting("DP-1"),
            Some(120),
            "BL9889 FAIL: choosing 120 Hz must write that rate to the display"
        );
    }

    #[test]
    fn bl9889_the_list_draws_one_row_per_rate() {
        close();
        let mut buf = Renderer::new(900, 700);
        buf.clear(Theme::dark().token("bg").unwrap_or([24, 24, 24]));
        assert!(open("DP-1", (400, 300, 184, 28), &[144, 120, 60, 50, 30], 120));
        draw(&mut buf, &Theme::dark());
        let (_popup, rows) = geometry().expect("BL9889 FAIL: the list is open");
        assert_eq!(rows.len(), 5, "every rate the display reports gets a row");
        close();
        assert!(!is_open());
    }
}
