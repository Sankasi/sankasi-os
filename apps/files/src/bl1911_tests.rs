//! BL1911: the thumbnail work budget: visible items first, remote requests at the configured rate on an injected clock,
//! and a disk cache that never passes 256 MB.
use crate::thumb_budget::*;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

fn items(n: usize, remote_from: usize) -> Vec<Item> {
    (0..n).map(|i| Item { path: PathBuf::from(format!("/photos/img_{i:04}.jpg")), remote: i >= remote_from }).collect()
}

#[test]
fn five_hundred_items_with_a_twenty_row_viewport_serve_the_visible_ones_first() {
    let list = items(500, usize::MAX);
    let mut b = Budget::new(4);
    b.request_list(&list, 200..220, 1);
    let t = Instant::now();
    let mut pos = |b: &mut Budget| {
        let it = b.next(t).unwrap();
        list.iter().position(|i| *i == it).unwrap()
    };
    let first: Vec<usize> = (0..20).map(|_| pos(&mut b)).collect();
    assert_eq!(first, (200..220).collect::<Vec<_>>(), "the viewport, top to bottom, before anything else");
    // then the neighbours, closest first (just below and just above alternate), and everything is served exactly once
    let next4: Vec<usize> = (0..4).map(|_| pos(&mut b)).collect();
    assert_eq!(next4, [199, 220, 198, 221]);
    let mut seen = 24;
    while b.next(t).is_some() {
        seen += 1;
    }
    assert_eq!(seen, 500);
}

#[test]
fn a_newer_paint_goes_before_an_older_one() {
    let list = items(100, usize::MAX);
    let mut b = Budget::new(4);
    b.request_list(&list, 0..10, 1); // the person scrolled away from these
    b.request_list(&list, 60..70, 2); // before these were made
    let t = Instant::now();
    assert_eq!(b.next(t).unwrap(), list[60]);
}

#[test]
fn remote_requests_follow_the_configured_rate_and_never_hold_up_local_ones() {
    let list = items(30, 10); // 10 local, 20 remote
    let mut b = Budget::new(5);
    b.request_list(&list, 10..20, 1); // the viewport is all remote
    let t0 = Instant::now();
    let mut served = Vec::new();
    // at t0 five remote go, then only local items can: the throttled remote ones wait
    for _ in 0..5 {
        served.push(b.next(t0).unwrap());
    }
    assert!(served.iter().all(|i| i.remote));
    let local = b.next(t0).unwrap();
    assert!(!local.remote, "a local item is served while the remote ones wait for their rate");
    // drain the local ones: nothing but throttled remote items is left, so nothing is served inside the second
    while let Some(i) = b.next(t0 + Duration::from_millis(500)) {
        assert!(!i.remote);
    }
    assert!(b.next(t0 + Duration::from_millis(999)).is_none());
    assert_eq!(b.next_remote_at(t0 + Duration::from_millis(999)), Some(t0 + Duration::from_secs(1)));
    // a second later five more
    let mut n = 0;
    while b.next(t0 + Duration::from_secs(1)).is_some() {
        n += 1;
    }
    assert_eq!(n, 5, "five per second, no more");
    let mut n2 = 0;
    while b.next(t0 + Duration::from_secs(2)).is_some() {
        n2 += 1;
    }
    assert_eq!(n2, 5);
}

#[test]
fn the_disk_cache_never_passes_256_mb_after_400_mb_of_thumbnails_and_drops_the_least_recently_used() {
    let d = tempfile::tempdir().unwrap();
    let mut cache = DiskCache::open(d.path(), CACHE_CAP);
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let mb = 1_000_000u64;
    let mut total_written = 0;
    for i in 0..400u64 {
        let p = d.path().join(format!("{i:04}.png"));
        fs::File::create(&p).unwrap().set_len(mb).unwrap(); // a 1 MB thumbnail
        total_written += mb;
        cache.touch(&p, t0 + Duration::from_secs(i));
        let on_disk: u64 = fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
        assert!(on_disk <= CACHE_CAP && cache.total() <= CACHE_CAP, "after {i}: {on_disk}");
        if i == 100 {
            // an old thumbnail that is looked at again becomes the newest
            cache.touch(&d.path().join("0000.png"), t0 + Duration::from_secs(1000));
        }
    }
    assert_eq!(total_written, 400 * mb);
    assert!(d.path().join("0399.png").exists(), "the newest stays");
    assert!(d.path().join("0000.png").exists(), "a thumbnail used again survived");
    assert!(!d.path().join("0001.png").exists(), "the least recently used went first");
    let left = fs::read_dir(d.path()).unwrap().count() as u64;
    assert!(left * mb <= CACHE_CAP && left * mb > CACHE_CAP - 2 * mb, "the cache is filled up to the cap, not emptied: {left}");
}

#[test]
fn opening_a_folder_that_is_already_over_the_cap_trims_it_at_once() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..300u64 {
        fs::File::create(d.path().join(format!("{i}.png"))).unwrap().set_len(1_000_000).unwrap();
    }
    let c = DiskCache::open(d.path(), CACHE_CAP);
    assert!(c.total() <= CACHE_CAP);
    assert!(fs::read_dir(d.path()).unwrap().count() < 300);
}

#[test]
fn the_grid_asks_the_budgeted_service_and_the_thumbnails_still_arrive() {
    use crate::grid_thumbnails::GridThumbnails;
    use sankasi_toolkit::render::Renderer;
    let t = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for i in 0..30u32 {
        let p = t.path().join(format!("img_{i:02}.png"));
        image::RgbImage::from_pixel(64, 64, image::Rgb([(i * 8) as u8, 100, 200])).save(&p).unwrap();
        paths.push(p);
    }
    let g = GridThumbnails::new();
    let mut buf = Renderer::new(400, 400);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        g.begin_frame();
        let mut all = true;
        for (i, p) in paths.iter().enumerate() {
            all &= g.draw(&mut buf, p, (i % 6) as i32 * 64, (i / 6) as i32 * 64, 48);
        }
        if all {
            break;
        }
        assert!(Instant::now() < deadline, "thumbnails did not arrive");
        std::thread::sleep(Duration::from_millis(20));
    }
}
