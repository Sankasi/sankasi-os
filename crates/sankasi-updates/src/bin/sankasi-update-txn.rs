//! sankasi-update-txn: the update transaction around every dpkg run (BL3428). Called by apt's DPkg::Pre-Invoke / Post-Invoke hooks and by the
//! boot service: `begin`, `finish`, `recover`, `status`. See `sankasi_updates::transaction`.

use sankasi_updates::transaction::{self, Finished, SystemHost};

fn main() {
    let dir = transaction::state_dir();
    let host = SystemHost::default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let cmd = std::env::args().nth(1).unwrap_or_default();
    // never in the way of an update: a failure here is reported and the update goes on
    let result: Result<(), String> = match cmd.as_str() {
        "begin" => transaction::begin(&dir, &host, now).map(|j| println!("update transaction {} (snapshot: {})", j.id, if j.snapshot.is_empty() { "none" } else { &j.snapshot })).map_err(|e| e.to_string()),
        "finish" => transaction::finish(&dir, &host)
            .map(|f| match f {
                Finished::Kept => eprintln!("sankasi-update-txn: packages were left half-configured; the next boot rolls the update back"),
                _ => {}
            })
            .map_err(|e| e.to_string()),
        "recover" => transaction::recover(&dir, &host, now).map(|n| if let Some(n) = n { println!("rollback notice {} ({})", n.id, n.restored.as_str()) }).map_err(|e| e.to_string()),
        "rollback" => transaction::request_rollback(&dir).map(|snap| println!("{}", if snap { "rollback set: the next restart puts the system back as it was before the update" } else { "rollback set: no snapshot, the next boot finishes the packages with dpkg" })),
        "status" => {
            match transaction::read_journal(&dir) {
                Some(j) => print!("{}", j.to_text()),
                None => println!("no update in progress"),
            }
            Ok(())
        }
        _ => Err("usage: sankasi-update-txn begin|finish|recover|rollback|status".into()),
    };
    if let Err(e) = result {
        eprintln!("sankasi-update-txn {cmd}: {e}");
        std::process::exit(if cmd == "begin" || cmd == "finish" { 0 } else { 1 });
    }
}
