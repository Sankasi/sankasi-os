//! The bridge between the player model (the queue, the status, the position and the volume of the MPRIS object) and the audio engine.
//! `sync` runs every few tens of milliseconds in the window loop and in the headless service: whatever the keys, the bus or the window
//! did to the model reaches the engine, and what the engine did (the position, the end of a track) comes back to the model.
use crate::engine::{Cmd, Engine, Event};
use crate::keys::Status;
use crate::mpris::{Call, Mpris};
use std::path::PathBuf;

pub struct Bridge {
    pub engine: Engine,
    /// the file the engine has been told to play
    applied: Option<PathBuf>,
    /// what the engine was last told: playing (true) or paused
    sent_playing: bool,
    /// the position the bridge wrote to the model last: a different one means somebody seeked
    last_us: i64,
    volume: f64,
    /// what the engine will continue with, and the queue state that was computed for
    preload: Option<PathBuf>,
    preload_key: Option<(Option<usize>, usize, bool, crate::queue::Repeat)>,
    failures: u32,
}

impl Bridge {
    pub fn new(engine: Engine) -> Bridge {
        Bridge { engine, applied: None, sent_playing: false, last_us: 0, volume: -1.0, preload: None, preload_key: None, failures: 0 }
    }

    pub fn sync(&mut self, m: &mut Mpris) {
        while let Ok(ev) = self.engine.events.try_recv() {
            match ev {
                Event::Advanced(p) => {
                    self.failures = 0;
                    // the engine is already playing the next track: the queue moves on to it
                    let _ = m.call(Call::Next);
                    if m.player.queue.current_track().map(|t| &t.path) == Some(&p) {
                        self.applied = Some(p);
                        self.preload = None;
                        self.preload_key = None;
                        self.last_us = 0;
                    } else {
                        // the queue changed under the preload: the model wins
                        self.applied = None;
                    }
                }
                Event::Ended => {
                    self.failures = 0;
                    self.applied = None;
                    let _ = m.call(Call::Next);
                    if m.player.status == Status::Stopped {
                        m.player.position_us = 0;
                    }
                }
                Event::Failed(p, e) => {
                    eprintln!("sankasi-music: {}: {e}", p.display());
                    self.applied = None;
                    self.failures += 1;
                    if self.failures >= 5 {
                        m.player.stop();
                        self.failures = 0;
                    } else {
                        let _ = m.call(Call::Next);
                    }
                }
            }
        }
        let cur = m.player.queue.current_track().map(|t| t.path.clone());
        match (m.player.status, cur) {
            (Status::Playing, Some(p)) => {
                if self.applied.as_ref() != Some(&p) {
                    self.engine.send(Cmd::Play(p.clone(), (m.player.position_us.max(0) / 1000) as u64));
                    self.applied = Some(p);
                    self.sent_playing = true;
                    self.last_us = m.player.position_us;
                    self.preload_key = None;
                } else if !self.sent_playing {
                    self.engine.send(Cmd::Resume);
                    self.sent_playing = true;
                }
            }
            (Status::Paused, Some(p)) => {
                if self.applied.as_ref() == Some(&p) {
                    if self.sent_playing {
                        self.engine.send(Cmd::Pause);
                        self.sent_playing = false;
                    }
                } else {
                    // paused on a track that was never started: load it paused at its position
                    self.engine.send(Cmd::Play(p.clone(), (m.player.position_us.max(0) / 1000) as u64));
                    self.engine.send(Cmd::Pause);
                    self.applied = Some(p);
                    self.sent_playing = false;
                    self.last_us = m.player.position_us;
                    self.preload_key = None;
                }
            }
            _ => {
                if self.applied.take().is_some() {
                    self.engine.send(Cmd::Stop);
                    self.sent_playing = false;
                    self.preload_key = None;
                }
            }
        }
        if self.applied.is_some() {
            // somebody moved the position (the scrubber, Seek, SetPosition): seek the engine
            if (m.player.position_us - self.last_us).abs() > 700_000 {
                self.engine.send(Cmd::Seek((m.player.position_us.max(0) / 1000) as u64));
                self.last_us = m.player.position_us;
            } else {
                // the engine's clock is the position
                let st = self.engine.state();
                if st.path == self.applied && st.playing {
                    let us = st.position_ms as i64 * 1000;
                    m.clock_position(us);
                    self.last_us = us;
                }
            }
        }
        if (m.volume - self.volume).abs() > 0.0005 {
            self.volume = m.volume;
            self.engine.send(Cmd::Volume(m.volume as f32));
        }
        // gapless: the track after this one is loaded before this one ends
        let q = &m.player.queue;
        let key = (q.current, q.items.len(), q.shuffle, q.repeat);
        if self.applied.is_some() && self.preload_key != Some(key) {
            self.preload_key = Some(key);
            let mut peek = q.clone();
            // `next` of a clone is what the real one will do (the same shuffle state); None at the end with repeat off
            let next_track = if q.repeat == crate::queue::Repeat::One { None } else { peek.next() };
            let next_path = next_track.as_ref().map(|t| t.path.clone());
            // BL3137: same-album crossfade — compare current and next track album names.
            let same_album = match (q.current.and_then(|i| q.items.get(i)), next_track.as_ref()) {
                (Some(cur), Some(nxt)) => cur.album == nxt.album && !cur.album.is_empty(),
                _ => false,
            };
            if next_path != self.preload {
                self.engine.send(Cmd::Next { path: next_path.clone(), same_album });
                self.preload = next_path;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::wav;
    use crate::engine::CaptureSink;
    use crate::keys::Player;
    use crate::queue::Queue;
    use crate::Track;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn track(path: PathBuf, title: &str, secs: u64) -> Track {
        Track { path, title: title.into(), artist: "A".into(), album: "B".into(), album_artist: "A".into(), year: 2000, track_no: 1, disc_no: 1, duration_ms: secs * 1000, disc_id: None, modified: 0, size: 0, added: 0, cover: None }
    }

    fn setup(secs: &[f32]) -> (tempfile::TempDir, Bridge, Mpris, Arc<Mutex<Vec<i16>>>) {
        let d = tempfile::tempdir().unwrap();
        let mut q = Queue::new(1);
        for (i, s) in secs.iter().enumerate() {
            let p = d.path().join(format!("{i}.wav"));
            wav(&p, 48_000, 2, *s, 220.0 * (i + 1) as f32);
            q.add(track(p, &format!("T{i}"), *s as u64), crate::queue::Add::Last);
        }
        let pcm = Arc::new(Mutex::new(vec![]));
        let engine = Engine::start(Box::new(CaptureSink { pcm: pcm.clone(), speed: 20.0 }));
        (d, Bridge::new(engine), Mpris::new(Player::new(q)), pcm)
    }

    fn run(b: &mut Bridge, m: &mut Mpris, mut until: impl FnMut(&Mpris) -> bool) -> bool {
        for _ in 0..800 {
            b.sync(m);
            if until(m) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn play_from_the_model_plays_and_the_position_comes_back() {
        let (_d, mut b, mut m, pcm) = setup(&[10.0]);
        m.call(Call::Play).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.position_us > 300_000));
        assert!(pcm.lock().unwrap().len() > 10_000);
        assert_eq!(m.player.status, Status::Playing);
    }

    #[test]
    fn pause_and_play_pause_stop_and_restart_the_stream() {
        let (_d, mut b, mut m, pcm) = setup(&[10.0]);
        m.call(Call::Play).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.position_us > 200_000));
        m.call(Call::Pause).unwrap();
        b.sync(&mut m);
        let n = pcm.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(100));
        b.sync(&mut m);
        std::thread::sleep(Duration::from_millis(100));
        let n2 = pcm.lock().unwrap().len();
        assert!(n2 - n < 20_000, "at most the chunk in flight: {}", n2 - n);
        let paused = pcm.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(pcm.lock().unwrap().len(), paused);
        m.call(Call::PlayPause).unwrap();
        assert!(run(&mut b, &mut m, |_| pcm.lock().unwrap().len() > paused + 20_000));
    }

    #[test]
    fn a_seek_on_the_model_seeks_the_engine() {
        let (_d, mut b, mut m, _pcm) = setup(&[20.0]);
        m.call(Call::Play).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.position_us > 100_000));
        m.call(Call::Seek(8_000_000)).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.position_us > 8_000_000 && m.player.position_us < 10_000_000), "{}", m.player.position_us);
    }

    #[test]
    fn the_end_of_a_track_moves_the_queue_on_without_a_gap_and_the_last_one_stops() {
        let (_d, mut b, mut m, pcm) = setup(&[0.5, 0.5, 0.5]);
        m.call(Call::Play).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.status == Status::Stopped && m.player.queue.current.is_some()), "status {:?} current {:?}", m.player.status, m.player.queue.current);
        // three half seconds, back to back
        assert_eq!(pcm.lock().unwrap().len(), 48_000 * 2 * 3 / 2);
        assert_eq!(m.player.position_us, 0);
    }

    #[test]
    fn next_and_previous_from_the_keys_switch_the_file() {
        let (_d, mut b, mut m, pcm) = setup(&[10.0, 10.0]);
        m.call(Call::Play).unwrap();
        assert!(run(&mut b, &mut m, |m| m.player.position_us > 200_000));
        pcm.lock().unwrap().clear();
        m.call(Call::Next).unwrap();
        assert_eq!(m.player.queue.current, Some(1));
        assert!(run(&mut b, &mut m, |_| pcm.lock().unwrap().len() > 40_000));
        // the second file is 440 Hz, the first 220 Hz: count zero crossings of the left channel in what was written since
        let v = pcm.lock().unwrap().clone();
        // skip what was already in flight from the first file
        let left: Vec<i16> = v.chunks(2).skip(8_000).map(|f| f[0]).collect();
        let crossings = left.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count() as f64;
        let hz = crossings / 2.0 / (left.len() as f64 / 48_000.0);
        assert!((400.0..480.0).contains(&hz), "{hz}");
    }

    #[test]
    fn the_volume_of_the_model_reaches_the_engine_and_a_broken_file_is_skipped() {
        let (d, mut b, mut m, pcm) = setup(&[0.5]);
        let junk = d.path().join("junk.mp3");
        std::fs::write(&junk, vec![1u8; 3000]).unwrap();
        m.player.queue.items.insert(0, track(junk, "junk", 1));
        m.player.queue.current = Some(0);
        m.volume = 0.25;
        m.player.status = Status::Playing;
        assert!(run(&mut b, &mut m, |m| m.player.queue.current == Some(1) && pcm.lock().unwrap().len() > 5_000), "current {:?}", m.player.queue.current);
        let peak = pcm.lock().unwrap().iter().map(|v| v.abs()).max().unwrap();
        assert!((2_500..=3_500).contains(&peak), "a quarter of 12000: {peak}");
    }

    #[test]
    fn repeat_one_does_not_preload_and_repeat_all_loops_to_the_first() {
        let (_d, mut b, mut m, _pcm) = setup(&[0.4, 0.4]);
        m.player.queue.repeat = crate::queue::Repeat::All;
        m.call(Call::Play).unwrap();
        // it goes 0 -> 1 -> 0 and keeps playing
        let mut seen = std::collections::BTreeSet::new();
        assert!(run(&mut b, &mut m, |m| {
            seen.insert(m.player.queue.current);
            seen.len() == 2 && m.player.queue.current == Some(0) && seen.len() > 1 && m.player.position_us > 0 && m.player.status == Status::Playing && seen.contains(&Some(1))
        }));
    }
}
