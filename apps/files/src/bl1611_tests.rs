//! BL1611: the transfer queue with real files, real threads and a speed cap so pause/cancel land mid-file.
use crate::transfer::*;
use std::fs;
use std::time::{Duration, Instant};

fn pump(q: &mut TransferQueue, ms: u64, log: &mut Vec<(Instant, QueueEvent)>) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        let now = Instant::now();
        for e in q.poll(now) {
            log.push((now, e));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn bytes_of(q: &TransferQueue, id: JobId) -> u64 {
    q.job(id).and_then(|j| j.progress.as_ref()).map_or(0, |p| p.bytes_done)
}

#[test]
fn three_copies_run_in_order_the_second_pauses_and_resumes_the_third_cancels_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let (src, dst) = (d.path().join("src"), d.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let sizes = [20_000usize, 40_000, 200_000];
    let mut srcs = Vec::new();
    for (i, n) in sizes.iter().enumerate() {
        let p = src.join(format!("file{i}.bin"));
        fs::write(&p, vec![i as u8 + 1; *n]).unwrap();
        srcs.push(p);
    }
    let mut q = TransferQueue::new().with_speed_limit(50_000);
    let ids: Vec<JobId> = srcs.iter().map(|s| q.enqueue(vec![s.clone()], dst.clone(), false)).collect();
    let mut log = Vec::new();
    let t0 = Instant::now();

    // job 2 starts after job 1 is done; pause it mid-file
    let deadline = Instant::now() + Duration::from_secs(20);
    while bytes_of(&q, ids[1]) < 5_000 {
        assert!(Instant::now() < deadline, "job 2 never started");
        pump(&mut q, 20, &mut log);
    }
    assert_eq!(q.job(ids[0]).unwrap().state, JobState::Done, "strict order: job 1 finished first");
    assert_eq!(q.job(ids[2]).unwrap().state, JobState::Queued);
    assert!(q.pause(ids[1]));
    pump(&mut q, 150, &mut log);
    let frozen = bytes_of(&q, ids[1]);
    pump(&mut q, 400, &mut log);
    assert_eq!(bytes_of(&q, ids[1]), frozen, "no bytes move while paused");
    assert_eq!(q.job(ids[2]).unwrap().state, JobState::Queued, "the queue does not skip past a paused job");
    assert!(q.resume(ids[1]));

    // job 3: cancel once it is well into the file
    let deadline = Instant::now() + Duration::from_secs(20);
    while bytes_of(&q, ids[2]) < 60_000 {
        assert!(Instant::now() < deadline, "job 3 never got going");
        pump(&mut q, 20, &mut log);
    }
    assert_eq!(q.job(ids[1]).unwrap().state, JobState::Done);
    assert!(q.cancel(ids[2]));
    pump(&mut q, 600, &mut log);

    assert_eq!(q.job(ids[2]).unwrap().state, JobState::Cancelled);
    assert!(q.is_idle());
    // the cancelled copy left nothing behind: no file, no staging folder
    let mut names: Vec<String> = fs::read_dir(&dst).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    names.sort();
    assert_eq!(names, ["file0.bin", "file1.bin"]);
    assert_eq!(fs::read(dst.join("file1.bin")).unwrap(), vec![2u8; 40_000]);
    assert!(srcs[2].exists(), "the original is untouched");
    // per-file status
    assert_eq!(q.job(ids[0]).unwrap().files[0].state, FileState::Done);
    assert_eq!(q.job(ids[2]).unwrap().files[0].state, FileState::Cancelled);

    // order of starting
    let started: Vec<JobId> = log.iter().filter_map(|(_, e)| if let QueueEvent::State(id, JobState::Running) = e { Some(*id) } else { None }).collect();
    assert_eq!(started, ids);

    // progress events for job 3 arrive at about 4-10 Hz
    let times: Vec<Instant> = log.iter().filter_map(|(t, e)| if matches!(e, QueueEvent::Progress(id, _) if *id == ids[2]) { Some(*t) } else { None }).collect();
    assert!(times.len() >= 5, "enough ticks to measure: {}", times.len());
    let span = times.last().unwrap().duration_since(times[0]).as_secs_f64();
    let hz = (times.len() - 1) as f64 / span;
    assert!((4.0..=10.0).contains(&hz), "progress rate {hz:.1} Hz");

    // the file list was asked to re-lay out once per finished job, not once per tick
    let ticks = log.iter().filter(|(_, e)| matches!(e, QueueEvent::Progress(..))).count();
    assert!(ticks > 10);
    assert_eq!(q.layout_invalidations(), 3);
    let _ = t0;
}

#[test]
fn the_progress_gate_admits_at_most_about_nine_per_second_whatever_the_input_rate() {
    let mut g = ProgressGate::new(ProgressGate::DEFAULT_INTERVAL);
    let base = Instant::now();
    let admitted = (0..2000u64).filter(|ms| g.admit(base + Duration::from_millis(*ms))).count();
    // 2 seconds of 1 kHz input
    assert!((18..=20).contains(&admitted), "{admitted}");
}

#[test]
fn a_failed_job_is_reported_per_file_and_retry_repeats_only_what_is_still_needed() {
    let d = tempfile::tempdir().unwrap();
    let (src, dst) = (d.path().join("src"), d.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let (a, b) = (src.join("a.txt"), src.join("b.txt"));
    fs::write(&a, "aaa").unwrap();
    fs::write(&b, "bbb").unwrap();
    // validation fails: the destination is not writable
    let ro = d.path().join("ro");
    fs::create_dir(&ro).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    let mut q = TransferQueue::new();
    let id = q.enqueue(vec![a.clone(), b.clone()], ro.clone(), false);
    let mut log = Vec::new();
    pump(&mut q, 500, &mut log);
    if unsafe { libc::geteuid() } == 0 {
        return; // root can write anywhere: nothing to fail
    }
    let job = q.job(id).unwrap();
    assert_eq!(job.state, JobState::Failed);
    assert!(job.files.iter().all(|f| matches!(f.state, FileState::Failed(_))));
    assert!(fs::read_dir(&ro).unwrap().next().is_none());
    // a finished job cannot be retried; a failed one can, and a vanished source is dropped
    fs::remove_file(&b).unwrap();
    let again = q.retry(id).expect("retry creates a job for what is left");
    assert_eq!(q.job(again).unwrap().sources, vec![a.clone()]);
    assert_eq!(q.job(again).unwrap().attempts, 2);
    assert!(q.retry(again).is_none(), "a queued job is not retried");
    pump(&mut q, 600, &mut log);
    assert_eq!(q.job(again).unwrap().state, JobState::Failed, "still read-only");
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    let third = q.retry(again).unwrap();
    pump(&mut q, 600, &mut log);
    assert_eq!(q.job(third).unwrap().state, JobState::Done);
    assert_eq!(fs::read_to_string(ro.join("a.txt")).unwrap(), "aaa");
    // nothing left to repeat once the copy exists
    assert!(q.retry(third).is_none());
}
