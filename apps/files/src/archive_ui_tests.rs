//! BL2634 on rendered frames and through the real menu: the status bar, the "Compress as..." submenu, the job it starts and the toast.
use crate::archive_job::{Format, Job, Progress, State};
use crate::archive_ui::*;
use crate::controls::{self, Act};
use crate::view::ContextAction;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

const W: u32 = 1200;
const H: u32 = 700;

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn run_at(percent: u8, file: &str, secs: u64) -> ArchiveRun {
    let job = Job::fixture(Progress { file: file.into(), percent, elapsed: Duration::from_secs(secs), updates: 5, state: State::Running });
    ArchiveRun { job, kind: RunKind::Compress, label: "Project".into(), started: Instant::now(), format: Some(Format::TarXz) }
}

fn bar_frame(theme: &Theme, run: &ArchiveRun) -> Renderer {
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    controls::clear();
    draw_bar(&mut buf, theme, &mut FontCache::new(13.0), run, W, H);
    buf
}

#[test]
fn bl2634_the_status_bar_is_32px_with_a_4px_progress_bar_whose_fill_is_the_percentage() {
    assert_eq!(bar_rect(W, H), (0, 668, 1200, 32));
    for theme in [Theme::dark(), Theme::light()] {
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let border = theme.token("border").unwrap_or(theme.line);
        let buf = bar_frame(&theme, &run_at(40, "Project/big.bin", 12));
        // the fill: 40 % of the width in accent, the rest the border track, 4 px tall along the top
        assert!(near(px(&buf, 100, 669), accent, 4), "accent fill at 100: {:?}", px(&buf, 100, 669));
        assert!(near(px(&buf, 700, 669), border, 6), "the track beyond 40 %: {:?}", px(&buf, 700, 669));
        assert!(near(px(&buf, 478, 669), accent, 6) && !near(px(&buf, 482, 669), accent, 6), "the fill ends at 480 px (40 % of 1200)");
        assert!(!near(px(&buf, 100, 668 + 6), accent, 6), "only 4 px tall: nothing accent below it");
        let surface = theme.token("surface").unwrap_or(theme.panel);
        assert!(near(px(&buf, 600, 690), surface, 4), "the bar itself is `surface`");
        // text: the file name at the left, the percentage after it, the time; each leaves ink
        let ink = |x0: i32, x1: i32| (x0..x1).any(|x| (672..696).any(|y| !near(px(&buf, x, y), surface, 10)));
        assert!(ink(16, 120), "the file name");
        assert!(ink(130, 330), "the percentage and the elapsed time follow it");
        // cancel: a 28 x 28 target at the right end
        let c = controls::all().into_iter().find(|h| h.act == Act::ArchiveCancel).expect("cancel");
        assert_eq!((c.w, c.h), (28, 28));
        assert!(c.x + c.w <= W as i32 && c.x > 1100 && c.y >= 668);
        assert!((c.x..c.x + 28).any(|x| (c.y..c.y + 28).any(|y| !near(px(&buf, x, y), surface, 10))), "a cross is drawn in it");
    }
    // 0 % shows only the track, 100 % only the fill
    let t = Theme::dark();
    let accent = t.token("accent").unwrap_or(t.accent);
    assert!(!near(px(&bar_frame(&t, &run_at(0, "", 0)), 5, 669), accent, 6));
    assert!(near(px(&bar_frame(&t, &run_at(100, "", 0)), 1190, 669), accent, 6));
}

#[test]
fn bl2634_the_elapsed_time_reads_minutes_and_seconds() {
    assert_eq!((elapsed_label(0), elapsed_label(12), elapsed_label(65), elapsed_label(3725)), ("0:00".into(), "0:12".into(), "1:05".into(), "1:02:05".into()));
    assert_eq!(toast_text(RunKind::Compress, &State::Done("/x/Project.tar.xz".into())), Some(("Archive created".into(), "Project.tar.xz".into())));
    assert_eq!(toast_text(RunKind::Compress, &State::Cancelled), None);
}

#[test]
fn bl2634_the_submenu_has_five_formats_and_compress_here_in_32px_rows_with_a_radio_on_the_current_one() {
    assert_eq!(SUBMENU_ITEMS.len(), 6);
    assert_eq!(SUBMENU_ITEMS[..5].iter().map(|i| match i { SubItem::Format(f) => f.ext(), _ => "" }).collect::<Vec<_>>(), ["zip", "tar.gz", "tar.xz", "7z", "tar.zst"]);
    assert_eq!(SUBMENU_ITEMS[5], SubItem::Here);
    let rows = submenu_rows();
    assert!(rows.windows(2).take(4).all(|w| w[1] - w[0] == 32), "32 px rows");
    assert_eq!(rows[5] - rows[4], 32 + 9, "a separator before Compress here");
    let rect = (300, 100, SUBMENU_W, 32 * 6 + 8 + 9);
    assert_eq!(submenu_hit(rect, 310, 100 + rows[2] + 5), Some(2));
    assert_eq!(submenu_hit(rect, 310, 100 + rows[5] + 5), Some(5));
    assert_eq!(submenu_hit(rect, 100, 150), None);
    // beside the parent menu: to the right when there is room, else to the left
    assert_eq!(submenu_rect((100, 100, 220, 300), 130, 1200, 700).0, 318);
    assert!(submenu_rect((1000, 100, 220, 300), 130, 1200, 700).0 < 1000, "no room on the right: the left");
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(W, H);
        buf.clear(theme.token("window").unwrap_or(theme.panel));
        let rect = (300, 100, SUBMENU_W, 32 * 6 + 8 + 9);
        draw_submenu(&mut buf, &theme, &mut FontCache::new(13.0), rect, 0, Format::TarXz, &[None, None, Some(2_000_000), None, None]);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let rows = submenu_rows();
        // the radio: an 8 px accent circle left of .tar.xz, nowhere else
        assert!(near(px(&buf, 300 + 12 + 4, 100 + rows[2] + 16), accent, 6), "radio on the current format");
        assert!(!near(px(&buf, 300 + 12 + 4, 100 + rows[0] + 16), accent, 6), "none on zip");
        // the size estimate in the caption at the right
        let muted_ink = (300 + 140..300 + 208).any(|x| (100 + rows[2]..100 + rows[2] + 32).any(|y| !near(px(&buf, x, y), px(&buf, 305, 100 + rows[2] + 2), 12)));
        assert!(muted_ink, "the size estimate");
    }
}

fn model_with_folder() -> (tempfile::TempDir, crate::model::FileModel) {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Project");
    std::fs::create_dir_all(&f).unwrap();
    for i in 0..4 {
        std::fs::write(f.join(format!("f{i}.txt")), vec![b'x'; 5000]).unwrap();
    }
    let mut m = crate::model::FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    m.select_index(m.entries().iter().position(|e| e.name == "Project").unwrap());
    (d, m)
}

fn wait_done(m: &mut crate::model::FileModel) {
    let end = Instant::now() + Duration::from_secs(60);
    while m.poll_archive() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bl2634_compress_as_opens_the_submenu_and_a_format_runs_in_the_background_and_ends_in_a_toast() {
    let (d, mut m) = model_with_folder();
    m.open_context_menu(100, 100);
    let i = m.context_menu.as_ref().unwrap().items.iter().position(|i| i.action == ContextAction::Compress).unwrap();
    assert_eq!(m.context_menu.as_ref().unwrap().items[i].label, "Compress as\u{2026}");
    m.context_menu.as_mut().unwrap().selected = i;
    assert!(m.context_menu_activate().is_none(), "activating it opens the submenu and nothing runs");
    assert!(m.context_menu.is_some() && m.context_submenu.is_some(), "the menu stays, the submenu is open");
    assert_eq!(m.context_submenu, Some(0), "zip is the default");
    assert!(m.archive_run.is_none());
    // Down twice: .tar.xz; Enter compresses with it
    m.context_submenu_move(1);
    m.context_submenu_move(1);
    m.context_submenu_activate();
    assert!(m.context_menu.is_none() && m.context_submenu.is_none(), "both menus close");
    assert_eq!(m.compress_format, Format::TarXz, "and the choice is the format now");
    assert!(m.archive_run.is_some(), "the job runs in the background (no dialog)");
    assert!(m.active_dialog.is_none());
    wait_done(&mut m);
    let archive = d.path().join("Project.tar.xz");
    assert!(archive.exists(), "the archive is there");
    let fin = m.archive_finished.clone().expect("the completion toast is due");
    assert_eq!((fin.archive, fin.folder), (archive, d.path().to_path_buf()));
    assert!(m.op_notice.as_deref().unwrap_or("").contains("Archive created"));
    // "Compress here" uses the chosen format next time
    m.select_index(m.entries().iter().position(|e| e.name == "Project").unwrap());
    m.open_context_menu(100, 100);
    m.context_menu.as_mut().unwrap().selected = i;
    m.context_menu_activate();
    assert_eq!(m.context_submenu, Some(2), "the radio is on .tar.xz now");
    m.context_submenu_move(3);
    assert_eq!(m.context_submenu, Some(5));
    m.context_submenu_activate();
    wait_done(&mut m);
    assert!(d.path().join("Project (2).tar.xz").exists(), "Compress here: the chosen format, a name of its own");
}

#[test]
fn bl2634_cancel_in_the_status_bar_stops_the_job_and_leaves_no_archive() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Big");
    std::fs::create_dir_all(&f).unwrap();
    let mut x: u64 = 88172645463325252;
    for i in 0..30 {
        let v: Vec<u8> = (0..1_500_000).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x as u8 }).collect();
        std::fs::write(f.join(format!("f{i}.bin")), v).unwrap();
    }
    let mut m = crate::model::FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    m.select_index(m.entries().iter().position(|e| e.name == "Big").unwrap());
    m.start_compress(Format::TarXz).unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while m.archive_run.as_ref().is_some_and(|r| r.job.progress().updates == 0) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(2));
    }
    // draw the bar: the cancel button is registered; click it
    let mut buf = Renderer::new(W, H);
    controls::clear();
    draw_bar(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), m.archive_run.as_ref().unwrap(), W, H);
    assert!(controls::all().iter().any(|h| h.act == Act::ArchiveCancel));
    let mut tb = crate::toolbar::Toolbar::new();
    let mut cv = crate::view::ContentView::new();
    controls::perform(&Act::ArchiveCancel, &mut m, &mut tb, &mut cv);
    wait_done(&mut m);
    assert!(m.archive_run.is_none() && m.archive_finished.is_none());
    assert!(m.op_notice.as_deref().unwrap_or("").contains("Cancelled"));
    let left: Vec<String> = d.path().read_dir().unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left, vec!["Big".to_string()], "no archive and no partial file remain: {left:?}");
}

#[test]
fn bl2634_the_keyboard_opens_the_submenu_with_right_and_left_or_escape_closes_it() {
    let (_d, mut m) = model_with_folder();
    let mut w = crate::batch2_harness::Win::new(_d.path());
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "Project").unwrap());
    w.model.open_context_menu(100, 100);
    let i = w.model.context_menu.as_ref().unwrap().items.iter().position(|i| i.action == ContextAction::Compress).unwrap();
    w.model.context_menu.as_mut().unwrap().selected = i;
    let key = |w: &mut crate::batch2_harness::Win, k: u32| crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, k, false, false, false);
    key(&mut w, 106); // Right
    assert!(w.model.context_submenu.is_some(), "Right opens the submenu");
    key(&mut w, 108);
    assert_eq!(w.model.context_submenu, Some(1));
    key(&mut w, 105); // Left
    assert!(w.model.context_submenu.is_none() && w.model.context_menu.is_some(), "Left closes the submenu, the menu stays");
    key(&mut w, 106);
    key(&mut w, 1); // Escape closes the submenu first
    assert!(w.model.context_submenu.is_none() && w.model.context_menu.is_some());
    let _ = &mut m;
}
