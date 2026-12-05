//! `sankasi-music --service`: no window. The MPRIS2 object on the session bus (BL2959) over the queue the app saved and the library in
//! `~/Music`, so media keys, playerctl and the lock screen reach Music before its window is open.
use sankasi_music::{bridge::Bridge, engine::Engine, keys::Player, library::Library, mpris::Mpris, queue::{queue_path, Add, Queue}};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn state_home() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(Into::into).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"))
}

pub fn music_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_MUSIC_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Music"))
}

pub fn run(music_dir: std::path::PathBuf, address: Option<String>) {
    let qpath = queue_path(&state_home());
    let mut queue = Queue::load(&qpath);
    if queue.items.is_empty() {
        let mut lib = Library::new(&music_dir);
        lib.scan(|_| {});
        for t in lib.tracks() {
            queue.add(t.clone(), Add::Last);
        }
    }
    let shared = Arc::new(Mutex::new(Mpris::new(Player::new(queue))));
    let _svc = match sankasi_music::dbus::Service::start(shared.clone(), address.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("sankasi-music: could not take org.mpris.MediaPlayer2.sankasi-music: {e}");
            std::process::exit(1);
        }
    };
    println!("sankasi-music: serving {}", sankasi_music::mpris::BUS_NAME);
    let mut bridge = Bridge::new(Engine::start_default());
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let mut m = shared.lock().unwrap();
        bridge.sync(&mut m);
        if m.quit_requested {
            let _ = m.player.queue.save(&qpath);
            return;
        }
    }
}
