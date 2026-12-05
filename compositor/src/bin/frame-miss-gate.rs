//! BL1632: the frame-miss gate. Runs the scripted headless session (open the launcher, drag a window, switch workspace) at the given
//! refresh rate and exits non-zero when FrameMissed exceeds 1 % of the presented frames (docs/design/fluid.md section 19).
//!
//! Usage: frame-miss-gate [--hz N] [--seconds S] [--size WxH] [--stall-every K --stall-ms MS]
//! The stall options inject a fault (every Kth frame held MS longer) to prove the gate fails.

use sankasi_compositor::frame_session::{run, Session};

fn main() {
    let mut cfg = Session::default();
    let (mut stall_every, mut stall_ms) = (0u32, 0.0f64);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().unwrap_or_else(|| { eprintln!("{name} needs a value"); std::process::exit(2) });
        match a.as_str() {
            "--hz" => cfg.refresh_hz = value("--hz").parse().unwrap_or_else(|_| { eprintln!("--hz needs a number"); std::process::exit(2) }),
            "--seconds" => cfg.seconds = value("--seconds").parse().unwrap_or_else(|_| { eprintln!("--seconds needs a number"); std::process::exit(2) }),
            "--size" => {
                let v = value("--size");
                let parsed = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                cfg.size = parsed.unwrap_or_else(|| { eprintln!("--size needs WxH"); std::process::exit(2) });
            }
            "--stall-every" => stall_every = value("--stall-every").parse().unwrap_or(0),
            "--stall-ms" => stall_ms = value("--stall-ms").parse().unwrap_or(0.0),
            other => {
                eprintln!("unknown option {other}; usage: frame-miss-gate [--hz N] [--seconds S] [--size WxH] [--stall-every K --stall-ms MS]");
                std::process::exit(2);
            }
        }
    }
    if stall_every > 0 {
        cfg.stall = Some((stall_every, stall_ms));
    }
    let report = run(&cfg);
    println!("frame-miss-gate: {} Hz, budget {:.2} ms, {} presented, {} missed", report.refresh_hz, report.budget_ms, report.presented, report.missed);
    match report.gate() {
        Ok(share) => println!("frame-miss-gate: PASS ({:.2} % missed)", share * 100.0),
        Err(why) => {
            eprintln!("frame-miss-gate: FAIL: {why}");
            std::process::exit(1);
        }
    }
}
