//! The cloud provider against a local WebDAV fixture: BL1933 (listing, etags, cache, conditional requests), BL1934 (availability
//! states), BL1935 (placeholders and on-demand open), BL1936 (conflicts), BL1938 (quota and resume), BL1939 (pause and metered),
//! and BL1914's conformance suite.

use sankasi_files_cloud::fixture::Fixture;
use sankasi_files_cloud::*;
use std::cell::Cell;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn account(fx: &Fixture) -> Account {
    Account { id: "ana@localhost".into(), url: fx.url.clone(), user: fx.user.clone() }
}

fn provider(fx: &Fixture, root: &Path) -> CloudProvider {
    CloudProvider::new(account(fx), &fx.password, root.to_path_buf())
}

fn blocks(p: &Path) -> u64 { std::fs::metadata(p).unwrap().blocks() }

struct Net(Cell<bool>);
impl Network for Net { fn metered(&self) -> bool { self.0.get() } }

fn bytes(n: usize, seed: u8) -> Vec<u8> { (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect() }

#[test]
fn bl1933_lists_ten_files_with_etags_caches_a_get_and_the_second_list_is_conditional() {
    let fx = Fixture::start();
    for i in 0..10 {
        fx.put_file(&format!("docs/file{i:02}.txt"), &bytes(100 + i * 10, i as u8), 1_700_000_000 + i as u64);
    }
    let cache = tempfile::tempdir().unwrap();
    let p = provider(&fx, cache.path());
    assert!(CloudProvider::capabilities().offline, "the provider declares offline");
    let first = p.refresh("docs").unwrap();
    assert!(!first.from_cache);
    let entries = p.entries("docs");
    assert_eq!(entries.len(), 10);
    for (i, e) in entries.iter().enumerate() {
        let want = fx.file(&format!("docs/file{i:02}.txt")).unwrap();
        assert_eq!((e.name.as_str(), e.size, e.etag.as_str(), e.mtime), (format!("file{i:02}.txt").as_str(), want.data.len() as u64, want.etag.as_str(), want.mtime));
    }
    // GET one file into the cache
    let path = p.download("docs/file03.txt", &AtomicBool::new(false), &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), fx.file("docs/file03.txt").unwrap().data);
    assert!(path.starts_with(cache.path()), "bytes live under the account's cache");
    // the second list sends If-None-Match and reuses the cached metadata
    fx.clear_requests();
    let second = p.refresh("docs").unwrap();
    assert!(second.from_cache, "a 304 reuses the cached listing");
    let req = fx.requests();
    assert_eq!(req.len(), 1);
    assert!(req[0].headers.get("if-none-match").is_some_and(|v| v.starts_with("\"l")), "{:?}", req[0].headers);
    assert_eq!(p.entries("docs").len(), 10);
    // a changed folder is fetched afresh
    fx.put_file("docs/new.txt", b"x", 1_700_000_100);
    assert!(!p.refresh("docs").unwrap().from_cache);
    assert_eq!(p.entries("docs").len(), 11);
}

#[test]
fn bl1934_pin_goes_online_only_syncing_available_offline_and_free_up_keeps_the_remote_file() {
    let fx = Fixture::start();
    let data = bytes(160 * 1024, 7);
    fx.put_file("docs/big.bin", &data, 1_700_000_000);
    fx.set_slow(16 * 1024, 10);
    let cache = tempfile::tempdir().unwrap();
    let p = Arc::new(provider(&fx, cache.path()));
    p.refresh("docs").unwrap();
    let mut seen = vec![p.state("docs/big.bin")];
    p.pin("docs/big.bin");
    let worker = { let p = p.clone(); std::thread::spawn(move || p.run_queue(&Net(Cell::new(false)))) };
    while !worker.is_finished() {
        let s = p.state("docs/big.bin");
        if seen.last() != Some(&s) { seen.push(s); }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(worker.join().unwrap(), 1);
    let s = p.state("docs/big.bin");
    if seen.last() != Some(&s) { seen.push(s); }
    assert_eq!(seen, vec![Availability::OnlineOnly, Availability::Syncing, Availability::AvailableOffline], "the state sequence");
    let path = p.tree_path("docs/big.bin");
    assert_eq!(std::fs::read(&path).unwrap(), data, "the bytes are on disk");
    assert!(p.is_pinned("docs/big.bin"));
    // free up space: the cached bytes go, the remote file stays
    p.free_up("docs/big.bin");
    assert_eq!(blocks(&path), 0, "no bytes are cached any more");
    assert_eq!(p.cached_bytes("docs/big.bin"), 0);
    assert!(fx.has("docs/big.bin"), "the remote file is still there");
    assert_eq!(p.state("docs/big.bin"), Availability::OnlineOnly);
    assert!(!p.is_pinned("docs/big.bin"));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), data.len() as u64, "it still lists with its size");
}

#[test]
fn bl1935_a_placeholder_lists_without_downloading_open_reports_progress_cancel_leaves_nothing_and_a_full_open_is_identical() {
    let fx = Fixture::start();
    let data = bytes(20 * 1024 * 1024, 3);
    fx.put_file("videos/clip.bin", &data, 1_700_000_500);
    fx.set_slow(256 * 1024, 4);
    let cache = tempfile::tempdir().unwrap();
    let p = provider(&fx, cache.path());
    p.refresh("videos").unwrap();
    let path = p.tree_path("videos/clip.bin");
    let md = std::fs::metadata(&path).unwrap();
    assert_eq!((md.len(), md.mtime()), (data.len() as u64, 1_700_000_500), "name, size and mtime come from PROPFIND");
    assert_eq!(md.blocks(), 0, "zero cached bytes");
    assert!(fx.requests().iter().all(|r| r.method != "GET"), "listing downloads nothing");
    assert_eq!(p.state("videos/clip.bin"), Availability::OnlineOnly);

    // open starts a download with progress events; cancel at 50 percent removes the partial file
    let cancel = AtomicBool::new(false);
    let mut events: Vec<(u64, u64)> = Vec::new();
    let r = p.open("videos/clip.bin", &Net(Cell::new(false)), false, &cancel, &mut |d, t| {
        events.push((d, t));
        if d * 2 >= t { cancel.store(true, std::sync::atomic::Ordering::SeqCst); }
    });
    assert!(matches!(r, Err(OpenError::Download(DownloadError::Cancelled))), "{r:?}");
    assert!(events.len() > 3 && events.windows(2).all(|w| w[0].0 < w[1].0) && events.iter().all(|e| e.1 == data.len() as u64), "progress events");
    let last = events.last().unwrap();
    assert!(last.0 * 2 >= last.1 && last.0 < last.1, "cancelled at about half: {last:?}");
    assert!(std::fs::read_dir(cache.path().join("partial")).unwrap().next().is_none(), "no partial file is left");
    assert_eq!(blocks(&path), 0, "and the placeholder is still a placeholder");
    assert_eq!(p.state("videos/clip.bin"), Availability::OnlineOnly);

    // a completed open yields identical bytes
    fx.clear_slow();
    let opened = p.open("videos/clip.bin", &Net(Cell::new(false)), false, &AtomicBool::new(false), &mut |_, _| {}).unwrap();
    assert!(std::fs::read(&opened).unwrap() == data);
    assert_eq!(p.state("videos/clip.bin"), Availability::AvailableOffline);
}

#[test]
fn bl1936_a_local_edit_and_a_remote_change_is_a_conflict_never_overwritten_and_keep_both_loses_nothing() {
    let fx = Fixture::start();
    fx.put_file("docs/report.txt", b"original", 1_700_000_000);
    let cache = tempfile::tempdir().unwrap();
    let p = provider(&fx, cache.path());
    p.refresh("docs").unwrap();
    p.pin("docs/report.txt");
    p.run_queue(&Net(Cell::new(false)));
    assert_eq!(p.sync("docs/report.txt").unwrap(), SyncOutcome::Unchanged);
    // a local-only edit is uploaded
    let local = p.tree_path("docs/report.txt");
    std::fs::write(&local, b"local edit one").unwrap();
    assert_eq!(p.sync("docs/report.txt").unwrap(), SyncOutcome::Uploaded);
    assert_eq!(fx.file("docs/report.txt").unwrap().data, b"local edit one");
    // a remote-only change is fetched
    fx.put_file("docs/report.txt", b"remote edit", 1_700_000_100);
    assert_eq!(p.sync("docs/report.txt").unwrap(), SyncOutcome::Downloaded);
    assert_eq!(std::fs::read(&local).unwrap(), b"remote edit");
    // both changed: a conflict, and nothing was overwritten
    std::fs::write(&local, b"my local version").unwrap();
    fx.put_file("docs/report.txt", b"their remote version", 1_700_000_200);
    assert_eq!(p.sync("docs/report.txt").unwrap(), SyncOutcome::Conflict);
    assert_eq!(std::fs::read(&local).unwrap(), b"my local version", "local untouched");
    assert_eq!(fx.file("docs/report.txt").unwrap().data, b"their remote version", "remote untouched");
    // keep both
    let copy = p.keep_both("docs/report.txt").unwrap();
    assert_eq!(copy, "docs/report (conflicted copy).txt", "a stable suffix");
    assert_eq!(std::fs::read(p.tree_path("docs/report.txt")).unwrap(), b"their remote version", "the original name holds the remote content");
    assert_eq!(std::fs::read(p.tree_path(&copy)).unwrap(), b"my local version", "the suffixed name holds the local content");
    assert_eq!(fx.file("docs/report.txt").unwrap().data, b"their remote version", "the remote version stays as is");
    assert_eq!(fx.file(&copy).unwrap().data, b"my local version", "the local copy is on the server too: no data loss");
    let h = p.history();
    assert!(h.iter().any(|e| e.kind == "conflict" && e.rel == "docs/report.txt" && e.detail.contains("conflicted copy")), "{h:?}");
    // a second conflict gets another stable name
    assert_eq!(p.conflicted_name("docs/report.txt"), "docs/report (conflicted copy 2).txt");
}

#[test]
fn bl1938_the_quota_comes_from_the_server_and_a_killed_download_resumes_with_a_range_request() {
    let fx = Fixture::start();
    fx.set_quota(5_000_000_000, 10_000_000_000);
    let data = bytes(1_000_000, 9);
    fx.put_file("docs/movie.bin", &data, 1_700_000_000);
    let cache = tempfile::tempdir().unwrap();
    let p = provider(&fx, cache.path());
    let q = p.quota().unwrap();
    assert_eq!((q.used, q.used + q.available), (5_000_000_000, 15_000_000_000));
    p.refresh("docs").unwrap();
    // the connection dies at about 40 percent
    fx.drop_next_get_after(400_000);
    let r = p.download("docs/movie.bin", &AtomicBool::new(false), &mut |_, _| {});
    assert!(matches!(r, Err(DownloadError::Dav(_))), "{r:?}");
    let partial: Vec<_> = std::fs::read_dir(cache.path().join("partial")).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x == "part")).collect();
    assert_eq!(partial.len(), 1);
    let saved = partial[0].metadata().unwrap().len();
    assert!(saved >= 300_000 && saved < data.len() as u64, "about 40 percent is on disk: {saved}");
    assert!(!p.tree_path("docs/movie.bin").exists() || blocks(&p.tree_path("docs/movie.bin")) == 0, "the partial is not visible in the tree");
    drop(p);
    // the app restarts: a new provider over the same cache resumes from the saved offset
    fx.clear_requests();
    let p2 = provider(&fx, cache.path());
    let path = p2.download("docs/movie.bin", &AtomicBool::new(false), &mut |_, _| {}).unwrap();
    let gets: Vec<_> = fx.requests().into_iter().filter(|r| r.method == "GET").collect();
    assert_eq!(gets.len(), 1);
    assert_eq!(gets[0].headers.get("range").map(String::as_str), Some(format!("bytes={saved}-").as_str()), "Range from the saved offset");
    assert!(std::fs::read(path).unwrap() == data, "byte-identical");
}

#[test]
fn bl1939_metered_pauses_the_queue_an_explicit_open_asks_first_unmetered_resumes_and_pause_persists() {
    let fx = Fixture::start();
    for n in ["a", "b", "c"] { fx.put_file(&format!("docs/{n}.bin"), &bytes(5000, n.as_bytes()[0]), 1_700_000_000); }
    let cache = tempfile::tempdir().unwrap();
    let net = Net(Cell::new(true));
    let p = provider(&fx, cache.path());
    p.refresh("docs").unwrap();
    for n in ["a", "b", "c"] { p.pin(&format!("docs/{n}.bin")); }
    fx.clear_requests();
    assert_eq!(p.run_queue(&net), 0, "a metered link stops the queued downloads");
    assert_eq!(p.queued().len(), 3);
    assert!(fx.requests().iter().all(|r| r.method != "GET"), "nothing was downloaded");
    assert_eq!(p.state("docs/a.bin"), Availability::Syncing, "queued files read as syncing");
    // an explicit open asks first
    let r = p.open("docs/b.bin", &net, false, &AtomicBool::new(false), &mut |_, _| {});
    assert!(matches!(r, Err(OpenError::NeedsMeteredConfirmation)));
    assert!(fx.requests().iter().all(|r| r.method != "GET"));
    let ok = p.open("docs/b.bin", &net, true, &AtomicBool::new(false), &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(ok).unwrap().len(), 5000, "after the confirmation it opens");
    // unmetered resumes the queue (b is already here)
    net.0.set(false);
    assert_eq!(p.run_queue(&net), 2);
    assert!(p.queued().is_empty());
    // allowing metered links lets the queue run on a metered one
    net.0.set(true);
    p.free_up("docs/c.bin");
    p.pin("docs/c.bin");
    assert_eq!(p.run_queue(&net), 0);
    p.set_allow_metered(true);
    assert_eq!(p.run_queue(&net), 1);
    // Pause sync stops transfers and is remembered across a restart
    p.free_up("docs/a.bin");
    p.pin("docs/a.bin");
    p.set_paused(true);
    assert_eq!(p.run_queue(&Net(Cell::new(false))), 0, "paused");
    drop(p);
    let again = provider(&fx, cache.path());
    assert!(again.paused(), "the paused state survived the restart");
    assert_eq!(again.run_queue(&Net(Cell::new(false))), 0);
    again.set_paused(false);
    assert_eq!(again.run_queue(&Net(Cell::new(false))), 1);
}

// ---- BL1914: the conformance suite against the cloud provider -----------------------------------------------------

use sankasi_provider_conformance as conf;

struct CloudAdapter(CloudProvider);

impl conf::ProviderAdapter for CloudAdapter {
    fn capabilities(&self) -> conf::Capabilities {
        let c = CloudProvider::capabilities();
        conf::Capabilities { read: c.read, write: c.write, rename: c.rename, trash: c.trash }
    }
    fn list(&self, dir: &str) -> Result<Vec<conf::Entry>, conf::ProviderError> {
        self.0.refresh(dir).map_err(|e| conf::ProviderError::Other(e.message()))?;
        Ok(self.0.entries(dir).into_iter().map(|e| conf::Entry { name: e.name, is_dir: e.is_dir, size: e.size }).collect())
    }
    fn stat(&self, path: &str) -> Result<conf::Entry, conf::ProviderError> {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        self.list(dir)?.into_iter().find(|e| e.name == name).ok_or(conf::ProviderError::NotFound)
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, conf::ProviderError> {
        let (dir, _) = path.rsplit_once('/').unwrap_or(("", path));
        self.0.refresh(dir).map_err(|e| conf::ProviderError::Other(e.message()))?;
        let p = self.0.download(path, &AtomicBool::new(false), &mut |_, _| {}).map_err(|_| conf::ProviderError::NotFound)?;
        std::fs::read(p).map_err(|e| conf::ProviderError::Other(e.to_string()))
    }
    fn write(&self, path: &str, data: &[u8]) -> Result<(), conf::ProviderError> { self.0.upload(path, data).map_err(|e| conf::ProviderError::Other(e.message())) }
    fn rename(&self, from: &str, to: &str) -> Result<(), conf::ProviderError> { self.0.rename_remote(from, to).map_err(|e| conf::ProviderError::Other(e.message())) }
    fn trash(&self, _: &str) -> Result<(), conf::ProviderError> { Err(conf::ProviderError::Unsupported) }
}

#[test]
fn bl1914_the_cloud_provider_conforms() {
    let fx = Fixture::start();
    fx.put_file("docs/report.txt", b"the report", 1_700_000_000);
    let cache = tempfile::tempdir().unwrap();
    let adapter = CloudAdapter(provider(&fx, cache.path()));
    let failures = conf::run(&adapter, &conf::Fixture { dir: "docs".into(), file: "report.txt".into(), contents: b"the report".to_vec() });
    assert!(failures.is_empty(), "{failures:?}");
    assert!(fx.has("docs/report.txt"), "an unsupported trash did not delete the remote file");
}

#[test]
fn a_wrong_password_is_an_auth_error_not_a_listing() {
    let fx = Fixture::start();
    let cache = tempfile::tempdir().unwrap();
    let p = CloudProvider::new(account(&fx), "wrong", cache.path().to_path_buf());
    assert!(matches!(p.refresh(""), Err(sankasi_files_cloud::dav::DavError::Auth)));
}
