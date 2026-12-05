//! S14: the door's group handling on a real setgid program (tests/test_consent_surface_s14.py copies this binary, makes
//! it setgid and runs it against the real consent service). Prints one JSON line of what the kernel says.
use sankasi_compositor::consent::{self, ConsentSurface, Door};
use std::time::{Duration, Instant};

fn gids() -> String {
    std::fs::read_to_string("/proc/thread-self/status")
        .unwrap_or_default()
        .lines()
        .find(|l| l.starts_with("Gid:"))
        .unwrap_or("")
        .split_whitespace()
        .skip(1)
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let socket = args.next().expect("the surface socket");
    let mode = args.next().unwrap_or_default();
    // SAFETY: getegid touches no memory
    let at_start = unsafe { libc::getegid() };
    consent::settle_group();
    let settled = gids();
    if mode == "forget" {
        consent::forget_group();
    }
    let after = gids();
    // what a program the compositor starts has
    let child = std::process::Command::new("/bin/sh")
        .args(["-c", "grep ^Gid: /proc/self/status"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let mut door = Door::at(socket.into());
    let mut s = ConsentSurface::default();
    let t0 = Instant::now();
    let mut question = None;
    while t0.elapsed() < Duration::from_secs(3) && question.is_none() {
        door.poll(&mut s);
        question = s.question().map(|q| q.what.clone());
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "{}",
        serde_json::json!({"egid_at_start": at_start, "settled": settled, "after": after, "child": child,
                           "main_thread_after_door": gids(), "question": question})
    );
}
