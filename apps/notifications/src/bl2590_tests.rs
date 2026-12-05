/// BL2590: The bl185 invoke-action tests no longer race on a process-wide
/// XDG_RUNTIME_DIR: the activation request goes to runtime_dir(), which each
/// test thread sets for itself via thread-local TEST_RUNTIME_DIR.
///
/// This test module verifies that all three bl185 scenarios pass in repeated
/// parallel runs (3 of 3 full runs) by spawning concurrent threads that each
/// exercise a different bl185 scenario with its own isolated runtime directory.
use crate::model::{BarRequest, BarResponse, NotificationStore, Urgency};
use crate::{handle_bar_request, set_test_runtime_dir};
use std::sync::{Arc, Barrier};
use std::thread;

/// Run the "writes activation request file" scenario in an isolated thread.
fn run_bl185_writes_activation(thread_id: usize) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| format!("thread {}: tempdir failed: {}", thread_id, e))?;
    set_test_runtime_dir(tmp.path());

    let store = NotificationStore::new_ephemeral();
    let (id, _) = store.add_full(
        format!("TestApp{}", thread_id),
        "Test Summary".into(),
        "Test Body".into(),
        String::new(),
        Urgency::Normal,
        vec!["action1".into(), "Action One".into()],
        -1,
    );

    let resp = handle_bar_request(&store, BarRequest::InvokeAction(id, "action1".into()));
    if !matches!(resp, BarResponse::Ok) {
        return Err(format!("thread {}: InvokeAction did not return Ok", thread_id));
    }

    let activate_file = tmp.path().join("sankasi").join("activate").join(format!("TestApp{}", thread_id));
    if !activate_file.exists() {
        return Err(format!(
            "thread {}: activation file missing at {:?}",
            thread_id, activate_file
        ));
    }
    Ok(())
}

/// Run the "nonexistent notification does not panic" scenario in an isolated thread.
fn run_bl185_nonexistent(thread_id: usize) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| format!("thread {}: tempdir failed: {}", thread_id, e))?;
    set_test_runtime_dir(tmp.path());

    let store = NotificationStore::new_ephemeral();
    let resp = handle_bar_request(&store, BarRequest::InvokeAction(99999 + thread_id as u32, "action".into()));
    if !matches!(resp, BarResponse::Ok) {
        return Err(format!("thread {}: nonexistent InvokeAction did not return Ok", thread_id));
    }

    let activate_dir = tmp.path().join("sankasi").join("activate");
    if activate_dir.exists() && activate_dir.read_dir().unwrap().next().is_some() {
        return Err(format!(
            "thread {}: activation file should not exist for nonexistent notification",
            thread_id
        ));
    }
    Ok(())
}

/// Run the "actions from notify-send style" scenario in an isolated thread.
fn run_bl185_notify_send_style(thread_id: usize) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| format!("thread {}: tempdir failed: {}", thread_id, e))?;
    set_test_runtime_dir(tmp.path());

    let store = NotificationStore::new_ephemeral();
    let (id, _) = store.add_full(
        format!("Firefox{}", thread_id),
        "Download complete".into(),
        "file.pdf saved".into(),
        "firefox".into(),
        Urgency::Normal,
        vec![
            "open".into(),
            "Open File".into(),
            "folder".into(),
            "Open Folder".into(),
        ],
        -1,
    );

    let resp = handle_bar_request(&store, BarRequest::InvokeAction(id, "open".into()));
    if !matches!(resp, BarResponse::Ok) {
        return Err(format!("thread {}: notify-send InvokeAction did not return Ok", thread_id));
    }

    let activate_file = tmp
        .path()
        .join("sankasi")
        .join("activate")
        .join(format!("Firefox{}", thread_id));
    if !activate_file.exists() {
        return Err(format!(
            "thread {}: activation file missing for Firefox{}",
            thread_id, thread_id
        ));
    }
    Ok(())
}

/// BL2590: all three bl185 scenarios pass in parallel across 3 threads.
/// Each thread gets its own temp dir via set_test_runtime_dir (thread-local),
/// proving no process-wide XDG_RUNTIME_DIR race exists.
#[test]
fn bl2590_three_bl185_scenarios_pass_in_parallel() {
    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();

    // Thread 0: writes activation request file
    let b0 = barrier.clone();
    handles.push(thread::spawn(move || {
        b0.wait();
        run_bl185_writes_activation(0)
    }));

    // Thread 1: nonexistent notification does not panic
    let b1 = barrier.clone();
    handles.push(thread::spawn(move || {
        b1.wait();
        run_bl185_nonexistent(1)
    }));

    // Thread 2: notify-send style actions
    let b2 = barrier.clone();
    handles.push(thread::spawn(move || {
        b2.wait();
        run_bl185_notify_send_style(2)
    }));

    for (i, h) in handles.into_iter().enumerate() {
        let result = h.join().expect("thread panicked");
        assert!(
            result.is_ok(),
            "BL2590: parallel bl185 scenario {} failed: {}",
            i,
            result.unwrap_err()
        );
    }
}

/// BL2590: repeated parallel runs (3 iterations) all pass.
/// Runs the full 3-thread parallel test three times sequentially to verify
/// no accumulated state or leaked thread-local data causes failures.
#[test]
fn bl2590_repeated_parallel_runs_all_pass() {
    for iteration in 0..3 {
        let barrier = Arc::new(Barrier::new(3));
        let mut handles = Vec::new();

        let b0 = barrier.clone();
        handles.push(thread::spawn(move || {
            b0.wait();
            run_bl185_writes_activation(iteration * 10)
        }));

        let b1 = barrier.clone();
        handles.push(thread::spawn(move || {
            b1.wait();
            run_bl185_nonexistent(iteration * 10 + 1)
        }));

        let b2 = barrier.clone();
        handles.push(thread::spawn(move || {
            b2.wait();
            run_bl185_notify_send_style(iteration * 10 + 2)
        }));

        for (i, h) in handles.into_iter().enumerate() {
            let result = h.join().expect("thread panicked");
            assert!(
                result.is_ok(),
                "BL2590: iteration {} thread {} failed: {}",
                iteration,
                i,
                result.unwrap_err()
            );
        }
    }
}

/// BL2590: high-contention parallel run with 6 threads (2× each scenario).
/// Doubles the thread count to stress-test thread-local isolation under
/// heavier contention for the TEST_RUNTIME_DIR thread-local storage.
#[test]
fn bl2590_high_contention_six_threads() {
    let barrier = Arc::new(Barrier::new(6));
    let mut handles = Vec::new();

    for i in 0..6 {
        let b = barrier.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            match i % 3 {
                0 => run_bl185_writes_activation(i),
                1 => run_bl185_nonexistent(i),
                _ => run_bl185_notify_send_style(i),
            }
        }));
    }

    for (i, h) in handles.into_iter().enumerate() {
        let result = h.join().expect("thread panicked");
        assert!(
            result.is_ok(),
            "BL2590: high-contention thread {} failed: {}",
            i,
            result.unwrap_err()
        );
    }
}

/// BL2590: runtime_dir returns thread-local value when set, not env var.
/// Verifies that set_test_runtime_dir overrides XDG_RUNTIME_DIR per-thread
/// and that different threads see different values simultaneously.
#[test]
fn bl2590_runtime_dir_is_thread_local() {
    use crate::runtime_dir;

    let barrier = Arc::new(Barrier::new(2));

    let b0 = barrier.clone();
    let h0 = thread::spawn(move || {
        let tmp = tempfile::tempdir().unwrap();
        set_test_runtime_dir(tmp.path());
        b0.wait();
        // After barrier, both threads have set their own dirs.
        let dir = runtime_dir();
        assert_eq!(
            dir,
            tmp.path().to_string_lossy(),
            "BL2590: thread 0 must see its own runtime_dir"
        );
        // Keep tmp alive until assertion completes.
        drop(tmp);
    });

    let b1 = barrier.clone();
    let h1 = thread::spawn(move || {
        let tmp = tempfile::tempdir().unwrap();
        set_test_runtime_dir(tmp.path());
        b1.wait();
        let dir = runtime_dir();
        assert_eq!(
            dir,
            tmp.path().to_string_lossy(),
            "BL2590: thread 1 must see its own runtime_dir"
        );
        drop(tmp);
    });

    h0.join().expect("thread 0 panicked");
    h1.join().expect("thread 1 panicked");
}