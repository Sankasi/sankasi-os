//! BL9865: a home of 163 000 files was read and written again at every launch, in one transaction that the closing app threw away.
use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
use sankasi_files_index::store::Store;
use sankasi_files_index::watch::Watcher;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn put(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
    // an hour old: a file of this very second can still change within it
    std::fs::File::open(p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
}

fn home(files: usize) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for n in 0..files {
        put(&t.path().join(format!("d{}/note{n}.txt", n % 7)), &format!("word{n} common"));
    }
    t
}

/// `more` for `n` pieces of work.
fn times(mut n: usize) -> impl FnMut() -> bool {
    move || {
        n = n.saturating_sub(1);
        n > 0
    }
}

#[test]
fn bl9865_a_second_scan_writes_only_what_changed() {
    let (t, db) = (home(50), tempfile::tempdir().unwrap());
    let path = db.path().join("i.sqlite3");
    let vol = Volume::local(t.path());
    scan_volume(&Store::open(&path).unwrap(), &vol, &ScanConfig::default()).unwrap();

    let store = Store::open(&path).unwrap();
    let writes = store.write_counter();
    let count = || writes.load(std::sync::atomic::Ordering::Relaxed);
    let rep = scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
    assert_eq!((rep.indexed, rep.removed, count()), (57, 0, 0), "nothing changed, nothing written");

    put(&t.path().join("d1/note1.txt"), "word1 and something longer");
    std::fs::remove_file(t.path().join("d2/note2.txt")).unwrap();
    put(&t.path().join("d3/new.txt"), "fresh");
    let rep = scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
    assert_eq!((rep.removed, count()), (1, 3), "one changed, one new, one gone");
    assert_eq!(store.count().unwrap(), 57);
    assert!(store.contains(&t.path().join("d3/new.txt")).unwrap() && !store.contains(&t.path().join("d2/note2.txt")).unwrap());
}

#[test]
fn bl9865_a_scan_cut_short_goes_on_at_the_next_launch() {
    let (t, db) = (home(300), tempfile::tempdir().unwrap());
    let path = db.path().join("i.sqlite3");
    let vols = || vec![Volume::local(t.path())];
    let (kept, writes);
    {
        let store = Store::open(&path).unwrap();
        let mut w = Watcher::start(vols(), ScanConfig::default(), 4096).unwrap();
        w.pump_while(&store, &mut times(150)).unwrap();
        assert!(w.scanning() && !store.scanned().unwrap(), "not through: searches must not use it yet");
        kept = store.count().unwrap();
        assert!((100..300).contains(&kept), "{kept} stored");
    } // the app closes here
    let store = Store::open(&path).unwrap();
    assert_eq!(store.count().unwrap(), kept, "what was stored is kept");
    assert!(!store.scanned().unwrap());
    writes = store.write_counter();
    let mut w = Watcher::start(vols(), ScanConfig::default(), 4096).unwrap();
    for _ in 0..1000 {
        w.pump_while(&store, &mut times(20)).unwrap();
        if !w.scanning() { break; }
    }
    assert!(store.scanned().unwrap());
    assert_eq!(store.count().unwrap(), 307);
    assert_eq!(writes.load(std::sync::atomic::Ordering::Relaxed) as usize, 307 - kept, "only the rest was written");
}

#[test]
fn bl9865_what_happens_during_a_scan_in_steps_is_not_lost() {
    let t = home(200);
    let store = Store::open_memory().unwrap();
    let mut w = Watcher::start(vec![Volume::local(t.path())], ScanConfig::default(), 4096).unwrap();
    let mut gone = None;
    for round in 0..1000 {
        w.pump_while(&store, &mut times(20)).unwrap();
        if round == 4 {
            put(&t.path().join("d0/during.txt"), "x");
            put(&t.path().join("later/deep/er.txt"), "x");
            let p = t.path().join("d6/note6.txt");
            std::fs::remove_file(&p).unwrap();
            gone = Some(p);
        }
        if round > 4 && !w.scanning() { break; }
    }
    w.pump_while(&store, &mut || true).unwrap();
    assert!(store.contains(&t.path().join("d0/during.txt")).unwrap());
    assert!(store.contains(&t.path().join("later/deep/er.txt")).unwrap());
    assert!(!store.contains(&gone.unwrap()).unwrap());
    assert_eq!(store.count().unwrap(), 207 + 1 + 3 - 1);
    // and the folders are watched now
    put(&t.path().join("later/deep/after.txt"), "x");
    w.pump_while(&store, &mut || true).unwrap();
    assert!(store.contains(&t.path().join("later/deep/after.txt")).unwrap());
}

#[test]
fn bl9865_a_file_written_again_and_again_is_read_once() {
    let t = home(3);
    let store = Store::open_memory().unwrap();
    let mut w = Watcher::start(vec![Volume::local(t.path())], ScanConfig::default(), 4096).unwrap();
    w.pump_while(&store, &mut || true).unwrap();
    for n in 0..100 {
        std::fs::write(t.path().join("d0/app.log"), format!("line {n}")).unwrap();
    }
    assert_eq!(w.pump_while(&store, &mut || true).unwrap().applied, 1);
    assert_eq!(store.search_names("app").unwrap().len(), 1);
}
