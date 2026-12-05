//! BL2052: sk-material-report [SOCKET]. Asks the running compositor (its inspect socket, enabled by /etc/sankasi/test-input) for each
//! mapped surface's material token, blur class, blur radius applied, cost class, backdrop source and degradation reason, as JSON.
use sankasi_compositor::inspect_socket::{default_path, fetch};

fn main() {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from).unwrap_or_else(default_path);
    match fetch(&path) {
        Ok(report) => println!("{}", serde_json::to_string_pretty(&report["materials"]).unwrap()),
        Err(e) => { eprintln!("sk-material-report: {}: {e}", path.display()); std::process::exit(2) }
    }
}
