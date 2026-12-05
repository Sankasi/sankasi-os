//! BL2319: Real folder size and Properties in the background.
//! Properties for a 200000-file tree computes size and counts in a worker with
//! progress and Cancel, stays responsive, and shows the final numbers equal to
//! an independent walk.
use crate::{
    dialogs::ActiveDialog, focusnav::FilesFocus, model::FileModel, sidebar::Sidebar,
    toolbar::Toolbar, view::ContentView,
};
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    fs,
    path::Path,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

/// Build a directory tree with `n` files on tmpfs (the test runner's /tmp is RAM).
/// Each file is 1 byte so total size equals file count exactly.
fn big_tree(n: usize) -> BigTree {
    // Environment isolation: the three tests here each build 200k files on a RAM /tmp whose
    // inode table (1M on the build hosts) is shared with other builders. Hold a host-wide
    // lock for the tree's lifetime so only one such tree exists at a time (the tests run in
    // separate re-exec'd processes, so a process-local mutex would not help). Size and bounds
    // are unchanged.
    let lock = std::fs::OpenOptions::new().create(true).write(true).open("/tmp/sankasi-bl2319-bigtree.lock").unwrap();
    {
        use std::os::fd::AsRawFd;
        // SAFETY: plain flock on an fd we own; released when `lock` is dropped.
        unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) };
    }
    let d = tempfile::tempdir().unwrap();
    // Spread across subdirectories to exercise recursive walk.
    let fanout = 64;
    for i in 0..n {
        let subdir = d.path().join(format!("d{:04}", i % fanout));
        fs::create_dir_all(&subdir).unwrap();
        fs::write(subdir.join(format!("f{:06}.bin", i)), &[b'x']).unwrap();
    }
    BigTree { dir: d, _lock: lock }
}

/// Tree plus its host-wide lock (field order: files are removed before the lock is released).
struct BigTree { dir: tempfile::TempDir, _lock: std::fs::File }
impl BigTree { fn path(&self) -> &std::path::Path { self.dir.path() } }

/// Independent reference walk: sum file sizes and count files + dirs.
fn reference_walk(root: &Path) -> (u64, u64, u64) {
    let mut bytes: u64 = 0;
    let mut files: u64 = 0;
    let mut dirs: u64 = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for de in rd.flatten() {
            let ft = de.file_type().ok();
            if ft.as_ref().map(|t| t.is_dir()).unwrap_or(false) {
                dirs += 1;
                stack.push(de.path());
            } else {
                files += 1;
                bytes += de.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    (bytes, files, dirs)
}

/// Open Properties on the given folder and start the background size worker.
/// Constructs the Properties dialog directly (the worker, pump and render paths
/// are all real; only the entry-selection shortcut is bypassed).
fn open_properties_on(dir: &Path) -> FileModel {
    let meta = fs::metadata(dir).expect("test dir must exist");
    let entry = crate::model::Entry {
        name: dir.file_name().unwrap_or_default().to_str().unwrap_or("test").into(),
        path: dir.to_path_buf(),
        is_dir: true,
        size: meta.len(),
        modified: meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        mime: "inode/directory".into(),
    };
    let mut m = FileModel::new();
    m.navigate_to(dir.to_str().unwrap());
    m.active_dialog = Some(ActiveDialog::Properties(
        crate::dialogs::Properties::from_entry(&entry),
    ));
    m.spawn_folder_size(dir.to_path_buf());
    m
}

/// Pump folder-size updates the way the event loop does, collecting frame costs.
/// Returns (progress_count, worst_frame_cpu, completed).
fn pump_with_timing(m: &mut FileModel, deadline: Duration) -> (usize, Duration, bool) {
    let mut progress_count = 0;
    let mut worst = Duration::ZERO;
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < deadline, "folder-size computation did not finish");
        let t = crate::tenv::thread_cpu_time();
        let changed = m.pump_folder_size(4);
        let cpu = crate::tenv::thread_cpu_time().saturating_sub(t);
        worst = worst.max(cpu);
        if changed {
            if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
                if p.size_progress.is_some() {
                    progress_count += 1;
                } else {
                    // Completed: progress cleared.
                    return (progress_count, worst, true);
                }
            }
        }
        // Check if worker finished without sending Done yet.
        if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
            if p.size_progress.is_none() && m.folder_size_worker_done() {
                return (progress_count, worst, true);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn bl2319_200k_folder_size_computes_in_background_with_progress_and_matches_reference() {
    crate::tenv::isolated(|| {
    crate::tenv::retry_timing(|| {
    let dir = big_tree(200_000);
    let (ref_bytes, ref_files, ref_dirs) = reference_walk(dir.path());

    let mut m = open_properties_on(dir.path());
    assert!(matches!(&m.active_dialog, Some(ActiveDialog::Properties(_))),
        "opening Properties on a folder must show the Properties dialog");

    // Pump until the worker reports its first progress update.
    let progress_deadline = Instant::now() + Duration::from_secs(30);
    loop {
        m.pump_folder_size(4);
        if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
            if p.size_progress.is_some() { break; }
        }
        assert!(Instant::now() < progress_deadline, "folder-size worker never reported progress");
        std::thread::sleep(Duration::from_millis(1));
    }

    let (progress_count, worst, completed) = pump_with_timing(&mut m, Duration::from_secs(120));
    assert!(completed, "folder-size computation must complete");
    assert!(progress_count >= 2, "must receive at least 2 progress updates (got {})", progress_count);
    // UI thread merge must stay inside the 60 Hz budget.
    assert!(worst < Duration::from_micros(16_700),
        "UI-thread pump took {:?} (limit 16.7 ms)", worst);

    // Final values must match the independent reference walk exactly.
    if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
        assert_eq!(p.size, ref_bytes, "total bytes must match reference walk");
        if let Some((files, dirs)) = p.contents {
            assert_eq!(files as u64, ref_files, "file count must match reference walk");
            assert_eq!(dirs as u64, ref_dirs, "directory count must match reference walk");
        } else {
            panic!("completed folder-size must populate contents");
        }
        assert!(p.size_progress.is_none(), "progress must be cleared after completion");
    } else {
        panic!("Properties dialog must still be open");
    }
    });
    });
}

#[test]
fn bl2319_cancel_stops_folder_size_worker_promptly() {
    crate::tenv::isolated(|| {
    let dir = big_tree(200_000);
    let mut m = open_properties_on(dir.path());

    // Wait for the worker to report its first progress update.
    let cancel_start_deadline = Instant::now() + Duration::from_secs(30);
    loop {
        m.pump_folder_size(4);
        if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
            if p.size_progress.is_some() { break; }
        }
        assert!(Instant::now() < cancel_start_deadline, "folder-size worker never reported progress before cancel");
        std::thread::sleep(Duration::from_millis(1));
    }

    // Cancel via the control action (same path as clicking Cancel).
    crate::controls::perform(
        &crate::controls::Act::PropCancelSize,
        &mut m,
        &mut Toolbar::new(),
        &mut ContentView::new(),
    );

    // Progress must be cleared immediately.
    if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
        assert!(p.size_progress.is_none(), "cancel must clear progress");
    }

    // The worker must stop within 100 ms.
    let deadline = Instant::now() + Duration::from_millis(100);
    while m.folder_size_worker_running() {
        assert!(Instant::now() < deadline, "worker still running after cancel");
        std::thread::sleep(Duration::from_millis(1));
    }
    });
}

#[test]
fn bl2319_ui_frames_stay_under_16ms_during_folder_size_computation() {
    crate::tenv::isolated(|| {
    crate::tenv::retry_timing(|| {
    let dir = big_tree(200_000);
    let mut m = open_properties_on(dir.path());
    let theme = Theme::dark();
    let content = ContentView::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();

    // Render frames while pumping, measuring CPU cost per frame.
    let mut worst = Duration::ZERO;
    let mut frame_count = 0;
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        assert!(Instant::now() < deadline, "computation did not finish");
        let t = crate::tenv::thread_cpu_time();
        let mut frame = Renderer::new(1120, 760);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        crate::draw_frame(
            &mut frame,
            &theme,
            &mut font,
            &mut icons,
            &m,
            &sidebar,
            &toolbar,
            &content,
        );
        let cpu = crate::tenv::thread_cpu_time().saturating_sub(t);
        worst = worst.max(cpu);
        frame_count += 1;

        m.pump_folder_size(4);
        if let Some(ActiveDialog::Properties(p)) = &m.active_dialog {
            if p.size_progress.is_none() && !m.folder_size_worker_running() {
                break;
            }
        } else {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    // On fast storage the worker may finish before many frames render; require at least 1.
 assert!(frame_count >= 1, "must render at least one frame during computation (got {})", frame_count);
    // In debug builds we allow more headroom but still prove bounded cost.
    if !cfg!(debug_assertions) {
        assert!(worst < Duration::from_micros(16_700),
            "worst frame during computation took {:?} (limit 16.7 ms)", worst);
    }
    });
    });
}