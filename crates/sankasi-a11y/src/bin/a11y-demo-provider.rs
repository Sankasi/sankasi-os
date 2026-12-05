//! A headless app for the AT-SPI test: serves a small Files-like tree on the accessibility bus (buttons, an entry, a tab, a
//! slider and a terminal with text), prints what assistive technology asks of it (`REQUEST Activate NewFolder`), reacts (a press
//! on "New folder" appends a line to the terminal and adds a control, so the change events can be checked) and exits after
//! `--seconds N` (default 20).
use sankasi_a11y::provider::{Provider, Request};
use sankasi_a11y::Tree;
use sankasi_toolkit::focus::{FocusItem, FocusManager, Role};
use sankasi_toolkit::Rect;
use std::time::{Duration, Instant};

fn main() {
    let secs: u64 = std::env::args().skip_while(|a| a != "--seconds").nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let item = |key: &str, name: &str, role: Role, x: f32, y: f32, enabled: bool| FocusItem {
        key: key.into(),
        name: name.into(),
        role,
        rect: Rect { x, y, w: 80.0, h: 28.0 },
        enabled,
    };
    let base = |extra: usize| {
        let mut v = vec![
            item("Back", "Back", Role::Button, 8.0, 8.0, true),
            item("NewFolder", "New folder", Role::Button, 100.0, 8.0, true),
            item("Search", "Search", Role::TextField, 200.0, 8.0, true),
            item("Tab(0)", "Documents", Role::Tab, 300.0, 8.0, true),
            item("Delete", "Delete", Role::Button, 400.0, 8.0, false),
            item("Volume", "Volume", Role::Slider, 8.0, 100.0, true),
            item("Screen", "Terminal", Role::Terminal, 8.0, 200.0, true),
        ];
        for i in 0..extra {
            v.push(item(&format!("Rename{i}"), "Rename", Role::Button, 500.0 + 90.0 * i as f32, 8.0, true));
        }
        v
    };
    let mut fm = FocusManager::new();
    fm.sync(&base(0));
    let mut p = match Provider::start("sankasi-files") {
        Ok(p) => p,
        Err(e) => {
            println!("NOPROVIDER {e}");
            return;
        }
    };
    let mut screen = String::from("user@host:~$ ls\nDocuments  Pictures\nuser@host:~$ ");
    let mut caret = screen.chars().count();
    let mut volume = 30.0f64;
    let mut extra = 0usize;
    let tree = |fm: &FocusManager, screen: &str, caret: usize, volume: f64| {
        Tree::from_focus_manager("sankasi-files", "Files", fm)
            .with_text("Screen", screen, caret)
            .with_selection("Screen", 0, 4)
            .with_value("Volume", volume, 0.0, 100.0, 5.0)
    };
    p.publish(&tree(&fm, &screen, caret, volume));
    println!("READY {}", p.bus_name());
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let mut changed = false;
        for r in p.take_requests() {
            match &r {
                Request::Activate(k) => {
                    println!("REQUEST Activate {k}");
                    if k == "NewFolder" {
                        screen.push_str("mkdir created folder\nuser@host:~$ ");
                        caret = screen.chars().count();
                        extra += 1;
                        fm.sync(&base(extra));
                        changed = true;
                    }
                }
                Request::Focus(k) => {
                    println!("REQUEST Focus {k}");
                    fm.focus_key(k);
                    changed = true;
                }
                Request::SetValue(k, v) => {
                    println!("REQUEST SetValue {k} {v}");
                    volume = *v;
                    changed = true;
                }
                Request::SetCaret(k, c) => {
                    println!("REQUEST SetCaret {k} {c}");
                    caret = *c;
                    changed = true;
                }
            }
        }
        let _ = (changed, extra);
        p.publish(&tree(&fm, &screen, caret, volume));
        std::thread::sleep(Duration::from_millis(50));
    }
}
