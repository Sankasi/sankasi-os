//! BL1799: the Settings host without panes. This is the host of docs/design/settings-host.md (declarations, sidebar order,
//! identity resolution, vocabulary, deep links, pane-scoped failures, the broker profile and roaming), built from the same
//! source as the application but with no pane drawn, so its release size is what the 5 MiB budget of section 4.1 measures
//! (`tools/ci/settings_host_budget.py --build-host sankasi-settings-host`).
//!
//!   sankasi-settings-host --check            validate every declaration, vocabulary file, the broker profile and the table
//!   sankasi-settings-host --print-sidebar    the sidebar as the ordering file lays out the declared panes
//!   sankasi-settings-host --print-size       this file's size in bytes
//!   sankasi-settings-host --open <link>      resolve a deep link to its pane and section, or say why not (exit 2)

#[cfg(feature = "panes")]
fn main() {
    eprintln!("sankasi-settings-host is the host-only build: build it with --no-default-features --features host-only");
    std::process::exit(2);
}

#[cfg(not(feature = "panes"))]
#[path = "../host/mod.rs"]
#[allow(dead_code)]
mod host;

// the colour tiles the host draws a pane mark from
#[cfg(not(feature = "panes"))]
#[path = "../tile_icons.rs"]
#[allow(dead_code)]
mod tile_icons;

#[cfg(not(feature = "panes"))]
fn main() {
    use host::declaration::PaneSet;
    use host::ordering::Ordering;
    let args: Vec<String> = std::env::args().collect();
    let set = PaneSet::builtin();
    let title = |d: &host::declaration::Declaration| host::header::for_id(&d.id, &id_title(&d.id)).title;
    // the size of this very file (a stripped release build reports what the budget measures)
    if args.iter().any(|a| a == "--print-size") {
        match std::env::current_exe().and_then(std::fs::metadata) {
            Ok(m) => println!("{}", m.len()),
            Err(e) => {
                eprintln!("error {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--check") {
        let mut problems = Vec::new();
        for d in set.panes() {
            match host::vocabulary::builtin_source(&d.vocabulary) {
                Some(src) => {
                    if let Err(e) = host::vocabulary::Vocabulary::parse(&d.vocabulary, src) {
                        problems.push(e.to_string());
                    }
                }
                None => problems.push(format!("pane {}: vocabulary file {} is not shipped", d.id, d.vocabulary)),
            }
        }
        if let Err(e) = host::broker::builtin() {
            problems.push(format!("broker profile: {e}"));
        }
        for line in &problems {
            eprintln!("error {line}");
        }
        if problems.is_empty() {
            println!("ok {} panes", set.len());
            return;
        }
        std::process::exit(1);
    }
    if args.iter().any(|a| a == "--print-sidebar") {
        // a pane that breaks while being laid out is that pane's failure, not the host's
        match host::failure::guarded("sidebar", || Ordering::builtin().lay_out(&set, &title)) {
            Ok(sections) => {
                for s in sections {
                    println!("{}: {}", s.name, s.panes.join(", "));
                }
            }
            Err(f) => {
                eprintln!("error {f}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--open") {
        match args.get(i + 1).map(|u| host::link::open(&set, u)) {
            Some(Ok(t)) => println!("{} {}", t.pane, t.section.unwrap_or_default()),
            Some(Err(e)) => {
                eprintln!("error {e}");
                std::process::exit(2);
            }
            None => {
                eprintln!("error --open needs a settings link");
                std::process::exit(2);
            }
        }
        return;
    }
    eprintln!("usage: sankasi-settings-host --check | --print-sidebar | --open <sankasi-settings://pane[/section]>");
    std::process::exit(2);
}

/// "mouse-touchpad" -> "Mouse Touchpad": the title a pane without a built-in implementation shows.
#[cfg(not(feature = "panes"))]
fn id_title(id: &str) -> String {
    id.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
