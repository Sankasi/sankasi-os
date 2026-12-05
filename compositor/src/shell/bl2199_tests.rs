//! BL2199: the Overview by keyboard and for a screen reader. Three workspaces with windows: the arrows move between the windows and, from
//! the first row, up to the workspace thumbnails (Left and Right along them, Enter shows one, Down goes back); typing filters; Enter activates
//! the picked window; Escape leaves; and every thumbnail is named by workspace and window title with its position.
use super::overview::{a11y, is_open, key, open};
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

const ESC: u32 = 1;
const ENTER: u32 = 28;
const LEFT: u32 = 105;
const RIGHT: u32 = 106;
const UP: u32 = 103;
const DOWN: u32 = 108;

fn desk() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2199".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    crate::windows::add_workspace(&mut s);
    crate::windows::add_workspace(&mut s);
    // workspace 0: Files and Notes; 1: Terminal; 2: Files again (another folder)
    for (id, title, app, ws) in [(1u64, "Files", "org.sankasi.files", 0usize), (2, "Notes", "org.sankasi.notes", 0), (3, "Terminal", "sankasi-terminal", 1), (4, "Downloads - Files", "org.sankasi.files", 2)] {
        crate::windows::add_window(&mut s, WindowId(id), title.into(), Rect { x: 40 * id as i32, y: 80, width: 500, height: 340 }, app.into());
        crate::windows::set_window_workspace(&mut s, WindowId(id), Some(ws));
    }
    s.motion.active.clear();
    crate::windows::switch_workspace(&mut s, 0);
    crate::windows::activate(&mut s, WindowId(1));
    s
}

fn names(v: &serde_json::Value, list: &str) -> Vec<(String, u64, u64, Vec<String>)> {
    let lists = v["children"].as_array().unwrap();
    let l = lists.iter().find(|c| c["name"] == list).unwrap();
    l["children"].as_array().unwrap().iter().map(|b| (
        b["name"].as_str().unwrap().to_string(),
        b["position"].as_u64().unwrap(),
        b["of"].as_u64().unwrap(),
        b["states"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect(),
    )).collect()
}

#[test]
fn bl2199_the_overview_is_operable_and_named_for_the_keyboard_and_a_screen_reader() {
    let mut s = desk();
    open(&mut s);
    assert!(is_open(&s));
    // the accessible tree at once: three workspace thumbnails named by workspace and window count, and this workspace's windows by title
    let tree = a11y(&s).expect("an Overview node");
    let strips = names(&tree, "Workspaces");
    let total = s.pane.workspaces().len();
    assert!(total >= 3);
    assert_eq!(strips.len(), total);
    assert_eq!((strips[0].1, strips[0].2), (1, total as u64), "position 1 of the strip");
    assert!(strips[0].0.contains("2 windows") && strips[1].0.contains("1 window,") || strips[1].0.ends_with("1 window"), "{strips:?}");
    assert!(strips[0].3.contains(&"current".to_string()));
    // BL2606: and the "+" tile is a button named "New workspace", outside the workspace list
    let kids = tree["children"].as_array().unwrap();
    assert!(kids.iter().any(|c| c["role"] == "button" && c["name"] == "New workspace"), "the + tile is in the tree: {kids:?}");
    let wins = names(&tree, "Windows");
    let titles: Vec<&str> = wins.iter().map(|w| w.0.as_str()).collect();
    assert_eq!(wins.len(), 2, "this workspace's two windows: {titles:?}");
    assert!(titles.iter().any(|t| t.starts_with("Files, workspace")) && titles.iter().any(|t| t.starts_with("Notes, workspace")), "named by window title and workspace: {titles:?}");
    assert!(wins[0].3.contains(&"focused".to_string()), "the first window has the keys");
    assert_eq!((wins[1].1, wins[1].2), (2, 2));

    // arrows move between the windows
    let first = s.overview.as_ref().unwrap().picked;
    key(&mut s, RIGHT, "", false);
    assert_eq!(s.overview.as_ref().unwrap().picked, first + 1);
    key(&mut s, LEFT, "", false);
    assert_eq!(s.overview.as_ref().unwrap().picked, first);
    let tree = a11y(&s).unwrap();
    assert!(names(&tree, "Windows")[first].3.contains(&"focused".to_string()));

    // Up from the top row reaches the workspace thumbnails: Right goes to workspace 2, Enter shows it
    key(&mut s, UP, "", false);
    assert_eq!(s.overview.as_ref().unwrap().strip_focus, Some(0), "the current workspace's thumbnail");
    assert!(names(&a11y(&s).unwrap(), "Workspaces")[0].3.contains(&"focused".to_string()));
    assert!(!names(&a11y(&s).unwrap(), "Windows").iter().any(|w| w.3.contains(&"focused".to_string())), "the keys are on a thumbnail, not a window");
    for _ in 0..total + 2 {
        key(&mut s, RIGHT, "", false);
    }
    assert_eq!(s.overview.as_ref().unwrap().strip_focus, Some(total - 1), "Right stops at the last workspace");
    for _ in 0..total - 2 {
        key(&mut s, LEFT, "", false);
    }
    assert_eq!(s.overview.as_ref().unwrap().strip_focus, Some(1));
    s.workspace_transit = None;
    key(&mut s, ENTER, "", false);
    assert_eq!(s.pane.active_workspace(), 1, "Enter shows the workspace");
    assert!(is_open(&s), "the overview stays up");
    let wins = names(&a11y(&s).unwrap(), "Windows");
    assert_eq!(wins.len(), 1);
    assert!(wins[0].0.starts_with("Terminal, workspace"), "{wins:?}");
    // Down from the thumbnails returns to the windows
    key(&mut s, UP, "", false);
    assert!(s.overview.as_ref().unwrap().strip_focus.is_some());
    key(&mut s, DOWN, "", false);
    assert_eq!(s.overview.as_ref().unwrap().strip_focus, None);

    // typing filters across workspaces: "files" matches two windows, on workspaces 0 and 2
    for c in "files".chars() {
        key(&mut s, 0, &c.to_string(), false);
    }
    let tree = a11y(&s).unwrap();
    assert_eq!(tree["children"][0]["value"], "files", "the filter field shows what was typed");
    let wins = names(&tree, "Windows");
    assert_eq!(wins.len(), 2, "the filtered set: {wins:?}");
    assert!(wins.iter().all(|w| w.0.to_lowercase().contains("files")));
    // Enter activates the picked window (it is on workspace 0 or 2) and closes the overview
    let picked_title = wins[0].0.clone();
    key(&mut s, ENTER, "", false);
    let focused = s.focused_window.expect("a window is activated");
    assert!(picked_title.starts_with(&s.windows[&focused].title), "the picked window was activated: {picked_title} / {}", s.windows[&focused].title);
    assert!(!is_open(&s), "the overview is closing");

    // Escape leaves without activating
    let mut s = desk();
    open(&mut s);
    let before = s.focused_window;
    key(&mut s, ESC, "", false);
    assert!(!is_open(&s));
    assert_eq!(s.focused_window, before);
    assert!(a11y(&s).is_none(), "no Overview node once it is closing");
}

/// look-and-feel section 2.1 (design review 2026-11-28-2049): the active workspace's thumbnail has a 2 px accent border; the others a 1 px quiet one.
#[test]
fn the_active_workspace_thumbnail_has_a_2px_accent_border() {
    let mut s = desk();
    open(&mut s);
    s.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_secs(2);
    let lay = super::overview::layout_now(&s).unwrap();
    let active = s.pane.active_workspace();
    let mut frame = vec![40u8; 1920 * 1080 * 4];
    for p in frame.chunks_exact_mut(4) { p[3] = 255; }
    super::overview::draw(&mut frame, 1920, 1080, &s, 1);
    let accent = super::switcher::hex(&s.active_theme.colours.accent, [53, 105, 189]);
    let at = |x: i32, y: i32| { let i = ((y as u32 * 1920 + x as u32) * 4) as usize; [frame[i], frame[i + 1], frame[i + 2]] };
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 4);
    let r = lay.strips[active];
    let mx = r.x + r.width as i32 / 2;
    assert!(near(at(mx, r.y), accent) && near(at(mx, r.y + 1), accent), "2 px accent border on the active thumbnail: {:?} {:?}", at(mx, r.y), at(mx, r.y + 1));
    assert!(!near(at(mx, r.y + 3), accent), "and no more than 2 px");
    let other = lay.strips[(active + 1) % lay.strips.len()];
    assert!(!near(at(other.x + other.width as i32 / 2, other.y), accent), "the other thumbnails have no accent border");
    // and no border of any colour: the edge row is the thumbnail's own fill, as the row two pixels in (no outline, no shadow outside it)
    let ox = other.x + other.width as i32 / 2;
    assert!(near(at(ox, other.y), at(ox, other.y + 2)), "no border on the other thumbnails: {:?} vs {:?}", at(ox, other.y), at(ox, other.y + 2));
    assert!(near(at(ox, other.y - 3), [40, 40, 40]) || near(at(ox, other.y - 3), at(ox, other.y - 6)), "no shadow above a thumbnail");
}
