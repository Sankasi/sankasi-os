//! `sankasi-crash-dialog --app NAME --report FILE [--version V] [--icon NAME] [--background] [--restarted-file FILE]`: the crash dialog
//! (BL3295) with the per-report opt-in (BL3297) and the redacted preview (BL3296). Nothing is sent without the checkbox; the exit status is
//! 0 for sent or queued and 1 for dismissed.

mod a11y;
mod app;
mod model;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod bl5172_tests;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("sankasi-crash-dialog {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    match app::parse(&args) {
        Some(a) => app::run(a),
        None => {
            eprintln!("usage: sankasi-crash-dialog --app NAME --report FILE [--version V] [--icon NAME] [--background] [--restarted-file FILE]");
            std::process::exit(64);
        }
    }
}
