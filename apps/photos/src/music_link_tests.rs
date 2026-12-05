//! BL3451: the slideshow keeps the music in step over MPRIS, with no direct coupling to the Music app.
use super::*;
use std::sync::{Arc, Mutex};

#[derive(Default, Debug)]
struct World {
    /// (name, playing)
    players: Vec<(String, bool)>,
    calls: Vec<String>,
}
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);
impl Fake {
    fn with(players: &[(&str, bool)]) -> Fake {
        let f = Fake::default();
        f.0.lock().unwrap().players = players.iter().map(|(n, p)| (n.to_string(), *p)).collect();
        f
    }
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }
    fn set(&self, who: &str, playing: bool) {
        for p in self.0.lock().unwrap().players.iter_mut().filter(|p| p.0 == who) {
            p.1 = playing;
        }
    }
    fn playing_now(&self, who: &str) -> bool {
        self.0.lock().unwrap().players.iter().any(|p| p.0 == who && p.1)
    }
}
impl Bus for Fake {
    fn playing(&mut self) -> Option<String> {
        self.0.lock().unwrap().players.iter().find(|p| p.1).map(|p| p.0.clone())
    }
    fn is_playing(&mut self, who: &str) -> bool {
        self.playing_now(who)
    }
    fn pause(&mut self, who: &str) {
        self.0.lock().unwrap().calls.push(format!("pause {who}"));
        self.set(who, false);
    }
    fn play(&mut self, who: &str) {
        self.0.lock().unwrap().calls.push(format!("play {who}"));
        self.set(who, true);
    }
}

const MUSIC: &str = "org.mpris.MediaPlayer2.sankasi-music";

#[test]
fn pausing_the_slideshow_pauses_the_music_and_playing_it_again_resumes_it() {
    let mut f = Fake::with(&[(MUSIC, true)]);
    let mut c = Coupling::default();
    c.start(&mut f);
    c.pause(&mut f);
    assert!(!f.playing_now(MUSIC));
    c.resume(&mut f);
    assert!(f.playing_now(MUSIC));
    assert_eq!(f.calls(), vec![format!("pause {MUSIC}"), format!("play {MUSIC}")]);
}

#[test]
fn a_slideshow_that_found_no_music_playing_touches_nothing() {
    let mut f = Fake::with(&[(MUSIC, false)]);
    let mut c = Coupling::default();
    c.start(&mut f);
    c.pause(&mut f);
    c.resume(&mut f);
    c.end(&mut f);
    assert!(f.calls().is_empty());
}

#[test]
fn music_a_person_paused_themselves_is_not_started_by_the_slideshow() {
    let mut f = Fake::with(&[(MUSIC, true)]);
    let mut c = Coupling::default();
    c.start(&mut f);
    f.set(MUSIC, false); // the person pauses it in Music
    c.pause(&mut f);
    c.resume(&mut f);
    c.end(&mut f);
    assert!(f.calls().is_empty());
    assert!(!f.playing_now(MUSIC));
}

#[test]
fn ending_a_paused_show_gives_the_music_back_and_a_pause_is_not_sent_twice() {
    let mut f = Fake::with(&[(MUSIC, true)]);
    let mut c = Coupling::default();
    c.start(&mut f);
    c.pause(&mut f);
    c.pause(&mut f);
    c.end(&mut f);
    assert!(f.playing_now(MUSIC));
    assert_eq!(f.calls(), vec![format!("pause {MUSIC}"), format!("play {MUSIC}")]);
    // the show is over: a stray resume does nothing
    c.resume(&mut f);
    assert_eq!(f.calls().len(), 2);
}

#[test]
fn the_link_carries_the_commands_to_the_bus_in_order() {
    let f = Fake::with(&[(MUSIC, true)]);
    let link = MusicLink::with_bus(f.clone());
    link.slideshow_started();
    link.slideshow_paused();
    link.sync();
    assert!(!f.playing_now(MUSIC));
    link.slideshow_resumed();
    link.slideshow_ended();
    link.sync();
    assert!(f.playing_now(MUSIC));
}

#[test]
fn dropping_the_link_in_a_paused_show_gives_the_music_back() {
    let f = Fake::with(&[(MUSIC, true)]);
    {
        let link = MusicLink::with_bus(f.clone());
        link.slideshow_started();
        link.slideshow_paused();
        link.sync();
        assert!(!f.playing_now(MUSIC));
    }
    assert!(f.playing_now(MUSIC));
}

// the real bus: a private dbus-daemon, and the Music app's own MPRIS service on it
mod live {
    use super::*;
    use sankasi_music::dbus::{Service, Shared};
    use sankasi_music::keys::{Player as KPlayer, Status};
    use sankasi_music::mpris::Mpris;
    use sankasi_music::queue::Queue;
    use sankasi_music::Track;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};

    struct Daemon(Child);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn private_bus() -> (Daemon, String) {
        let mut child = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("private test bus");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
        (Daemon(child), address.trim().to_string())
    }
    fn shared(status: Status) -> Shared {
        let mut q = Queue::new(1);
        q.add_all([Track { path: PathBuf::from("/m/1.mp3"), title: "Song".into(), artist: "A".into(), album: "B".into(), album_artist: "A".into(), year: 2000, track_no: 1, disc_no: 1, duration_ms: 300_000, disc_id: None, modified: 0, size: 0, added: 0, cover: None }]);
        q.current = Some(0);
        let mut p = KPlayer::new(q);
        p.status = status;
        Arc::new(Mutex::new(Mpris::new(p)))
    }
    fn status(m: &Shared) -> Status {
        m.lock().unwrap().player.status
    }
    fn wait_for(m: &Shared, want: Status) -> bool {
        for _ in 0..100 {
            if status(m) == want {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn the_slideshow_pauses_and_resumes_the_real_music_app_over_mpris() {
        let (_bus, address) = private_bus();
        let m = shared(Status::Playing);
        let _svc = Service::start(m.clone(), Some(&address)).expect("music served");
        let link = MusicLink::with_bus(ZBus::connect(Some(&address)).expect("connected"));
        link.slideshow_started();
        link.slideshow_paused();
        link.sync();
        assert!(wait_for(&m, Status::Paused), "the music paused with the slideshow");
        link.slideshow_resumed();
        link.sync();
        assert!(wait_for(&m, Status::Playing), "and went on with it");
        link.slideshow_paused();
        link.slideshow_ended();
        link.sync();
        assert!(wait_for(&m, Status::Playing), "ending the show gave it back");
    }

    #[test]
    fn music_that_is_not_playing_is_left_alone() {
        let (_bus, address) = private_bus();
        let m = shared(Status::Paused);
        let _svc = Service::start(m.clone(), Some(&address)).expect("music served");
        let link = MusicLink::with_bus(ZBus::connect(Some(&address)).expect("connected"));
        link.slideshow_started();
        link.slideshow_paused();
        link.slideshow_resumed();
        link.slideshow_ended();
        link.sync();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(status(&m), Status::Paused);
    }
}
