//! `sankasi-crash-report`: what the crash dialog calls. `preview FILE [--show-redacted]` prints the redacted report (at most 500 lines);
//! `submit FILE --app NAME --version V [--comment TEXT] --consent` sends it (or queues it); without `--consent` nothing is sent or stored;
//! `status` prints how many reports wait.

use sankasi_crash_report::{metadata::RealSystem, queue::Queue, redact, upload, Outcome, Report, SubmitError};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ctx = redact::Context::from_env();
    match args.first().map(String::as_str) {
        Some("preview") => {
            let Some(file) = args.get(1) else { return usage() };
            let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
                eprintln!("sankasi-crash-report: {file}: {e}");
                std::process::exit(1)
            });
            let p = redact::preview(&text, &ctx, args.iter().any(|a| a == "--show-redacted"));
            if let Some(w) = p.warning {
                println!("WARNING: {w}");
            }
            for l in &p.lines {
                println!("{l}");
            }
            if p.truncated {
                println!("... ({} redactions, preview limited to {} lines)", p.redactions, redact::MAX_PREVIEW_LINES);
            }
        }
        Some("submit") => {
            let Some(file) = args.get(1) else { return usage() };
            let text = std::fs::read_to_string(file).unwrap_or_default();
            let report = Report { app_name: arg(&args, "--app").unwrap_or_default(), app_version: arg(&args, "--version").unwrap_or_default(), text, comment: arg(&args, "--comment") };
            let transport = upload::TlsTransport::new(Vec::new());
            let url = upload::endpoint();
            match sankasi_crash_report::submit(&report, args.iter().any(|a| a == "--consent"), &ctx, &RealSystem, &transport, &upload::NetworkManagerNetwork, &Queue::system(), url.as_deref(), sankasi_crash_report::now_secs()) {
                Ok(Outcome::Sent) => println!("sent"),
                Ok(Outcome::Queued(id)) => println!("queued {id}"),
                Err(SubmitError::NoConsent) => {
                    eprintln!("no consent for this report: nothing was sent");
                    std::process::exit(2);
                }
                Err(SubmitError::Queue(e)) => {
                    eprintln!("sankasi-crash-report: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("status") => println!("{}", Queue::system().count()),
        _ => usage(),
    }
}

fn usage() {
    eprintln!("usage: sankasi-crash-report preview FILE [--show-redacted] | submit FILE --app NAME --version V [--comment TEXT] --consent | status");
    std::process::exit(64);
}
