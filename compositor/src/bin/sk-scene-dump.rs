//! BL1870: sk-scene-dump prints the compositor scene as JSON (see `scene_dump`). `sk-scene-dump --live [SOCKET]` asks the running
//! compositor (inspect socket); without arguments it dumps the fixed two-window plus popover scene.
use sankasi_compositor::inspect_socket::{default_path, fetch};

fn main() {
    let mut args = std::env::args().skip(1);
    let value = if args.next().as_deref() == Some("--live") {
        let path = args.next().map(std::path::PathBuf::from).unwrap_or_else(default_path);
        match fetch(&path) {
            Ok(report) => report["scene"].clone(),
            Err(e) => { eprintln!("sk-scene-dump: {}: {e}", path.display()); std::process::exit(2) }
        }
    } else {
        sankasi_compositor::scene_dump::dump(&sankasi_compositor::scene_dump::fixture())
    };
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
}
