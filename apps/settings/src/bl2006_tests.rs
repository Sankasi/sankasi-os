//! BL2006 / BL2007 / BL2008: the search index client. A fake index service on a private bus drives availability and the field's
//! state; a bus on an injected clock proves the retry backoff; fake backends prove a slow index never blocks the UI.
use crate::search_index::{self as si, Backend, Bus, IndexClient};
use crate::state::{SearchResult, SettingsState};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus() -> (Daemon, String) {
    use std::io::{BufRead, BufReader};
    let mut child = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon is required");
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
    (Daemon(child), address.trim().to_string())
}

/// The fake index service: it owns the index's bus name until stopped.
struct FakeIndex {
    stop: mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl FakeIndex {
    fn start(address: &str) -> FakeIndex {
        let (stop, rx) = mpsc::channel::<()>();
        let (ready, wait) = mpsc::channel();
        let address = address.to_string();
        let thread = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                let conn = zbus::connection::Builder::address(address.as_str()).unwrap().build().await.unwrap();
                conn.request_name(si::INDEX_NAME).await.unwrap();
                ready.send(()).unwrap();
                while rx.try_recv().is_err() {
                    tokio::time::sleep(sankasi_test_timing::scaled(Duration::from_millis(10))).await;
                }
            });
        });
        wait.recv_timeout(sankasi_test_timing::scaled(Duration::from_secs(5))).unwrap();
        FakeIndex { stop, thread: Some(thread) }
    }
    fn kill(mut self) {
        let _ = self.stop.send(());
        self.thread.take().unwrap().join().unwrap();
    }
}

fn wait_until(limit: Duration, mut f: impl FnMut() -> bool) -> Option<Duration> {
    let t0 = Instant::now();
    while t0.elapsed() < limit {
        if f() {
            return Some(t0.elapsed());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[test]
fn bl2006_the_field_follows_the_index_service_on_the_bus_and_recovers_without_a_restart() {
    let (_daemon, address) = private_bus();
    si::set_available(true);
    let index = FakeIndex::start(&address);
    si::start(Some(address.clone()));
    let mut state = SettingsState::new();
    state.set_search_query("wifi");
    // while it runs: available, results, no unavailable state
    std::thread::sleep(Duration::from_millis(700));
    state.poll_search();
    assert!(si::available() && !state.search_unavailable() && !state.search_results().is_empty(), "available while the service runs");
    // killed: unavailable within 500 ms, and the field's state changes with it
    index.kill();
    let took = wait_until(sankasi_test_timing::scaled(Duration::from_millis(500)), || {
        state.poll_search();
        !si::available()
    });
    assert!(took.is_some(), "unavailable within 500 ms of killing the service");
    assert!(state.search_unavailable(), "the field says Search unavailable");
    assert_eq!(si::UNAVAILABLE_TEXT, "Search unavailable");
    // restarted: available again by itself (the retry backoff's first probe is 1 s after the vanish), results back
    let index = FakeIndex::start(&address);
    let back = wait_until(sankasi_test_timing::scaled(Duration::from_secs(5)), || {
        state.poll_search();
        si::available()
    });
    assert!(back.is_some(), "available again after the restart without reopening Settings");
    assert!(!state.search_unavailable() && !state.search_results().is_empty(), "and the results are back");
    index.kill();
    si::stop();
    si::set_available(true);
}

/// A bus on an injected clock: it answers from a flag and counts how often it was asked.
struct FlagBus(std::cell::Cell<bool>, std::cell::Cell<u32>);
impl Bus for FlagBus {
    fn has_owner(&self) -> Result<bool, String> {
        self.1.set(self.1.get() + 1);
        Ok(self.0.get())
    }
}

#[test]
fn bl2007_retries_come_1_3_7_and_37_seconds_after_the_vanish_never_in_between_and_stop_when_closed() {
    let t0 = Instant::now();
    let bus = FlagBus(std::cell::Cell::new(true), std::cell::Cell::new(0));
    let mut client = IndexClient::new(t0);
    // seen on the bus: up
    assert_eq!(client.step(t0, &bus), None);
    assert!(client.is_up());
    // it vanishes
    bus.0.set(false);
    let vanish = t0 + Duration::from_millis(200);
    assert_eq!(client.step(vanish, &bus), Some(false), "the watch sees it go");
    let asked = bus.1.get();
    // step the clock in 50 ms ticks for a minute: the probes happen exactly at 1, 3, 7 and 37 s after the vanish
    let mut probe_times = vec![];
    let mut t = vanish;
    for _ in 0..1200 {
        t += Duration::from_millis(50);
        let before = bus.1.get();
        client.step(t, &bus);
        if bus.1.get() != before {
            probe_times.push(t.duration_since(vanish).as_secs_f64());
        }
        if t.duration_since(vanish) > Duration::from_secs(40) {
            break;
        }
    }
    assert_eq!(&probe_times[..4], &[1.0, 3.0, 7.0, 37.0], "retry times after the vanish: {probe_times:?}");
    assert_eq!(probe_times.len(), 4, "no call between retries: {probe_times:?}");
    assert_eq!(bus.1.get() - asked, 4);
    // closing the window: no retries at all after it
    client.close();
    let count = bus.1.get();
    client.step(t + Duration::from_secs(120), &bus);
    assert_eq!(bus.1.get(), count, "no retries after the window closes");
    assert_eq!(client.next_probe(), None);
    // the in-process index (never seen on the bus) is not a vanish
    let mut local = IndexClient::new(t0);
    assert_eq!(local.step(t0, &FlagBus(std::cell::Cell::new(false), std::cell::Cell::new(0))), None);
    assert!(local.is_up());
    // and a returning index is noticed at the next probe
    let mut c2 = IndexClient::new(t0);
    bus.0.set(true);
    c2.step(t0, &bus);
    bus.0.set(false);
    c2.step(t0 + Duration::from_millis(200), &bus);
    bus.0.set(true);
    assert_eq!(c2.step(t0 + Duration::from_millis(1300), &bus), Some(true));
}

/// A fake index that answers after a delay (or never).
struct SlowIndex(Option<Duration>);
impl Backend for SlowIndex {
    fn query(&self, q: &str) -> Vec<SearchResult> {
        match self.0 {
            Some(d) => std::thread::sleep(d),
            None => std::thread::sleep(Duration::from_secs(8)),
        }
        SettingsState::search_panels(q)
    }
}

#[test]
fn bl2008_a_slow_index_shows_searching_then_its_late_results_limited_and_a_silent_one_times_out_at_2_s_with_the_sidebar_responsive() {
    si::set_available(true);
    // answers after 400 ms
    si::set_backend(Arc::new(SlowIndex(Some(Duration::from_millis(400)))));
    let mut state = SettingsState::new();
    state.set_search_query("a");
    let t0 = Instant::now();
    state.run_search_at(t0);
    assert!(state.is_searching() && state.search_pending(), "the query is out");
    assert!(!state.poll_search_at(t0 + Duration::from_millis(100)) || !state.search_searching(), "not yet Searching at 100 ms");
    // the UI is free while the query is out: panes can be opened
    state.set_active_panel(3);
    assert_eq!(state.active_panel_index(), 3, "navigation works while the query is out");
    assert!(state.poll_search_at(t0 + Duration::from_millis(320)), "after 300 ms the Searching state shows");
    assert!(state.search_searching() && !state.search_unavailable());
    // the late answer arrives (real time) and is rendered, cut to the slow-index limit
    let got = wait_until(sankasi_test_timing::scaled(Duration::from_secs(3)), || {
        state.poll_search_at(t0 + Duration::from_millis(500));
        !state.search_pending()
    });
    assert!(got.is_some(), "the late results arrive");
    assert!(!state.search_searching() && !state.search_unavailable());
    assert!(!state.search_results().is_empty(), "late results are rendered");
    assert!(state.search_results().len() <= si::SLOW_RESULT_LIMIT, "limited");
    // an index that never answers: Searching at 300 ms, unavailable for that query at 2 s, panes browsable throughout
    si::set_backend(Arc::new(SlowIndex(None)));
    let mut state = SettingsState::new();
    state.set_search_query("a");
    let t1 = Instant::now();
    state.run_search_at(t1);
    state.poll_search_at(t1 + Duration::from_millis(350));
    assert!(state.search_searching() && !state.search_unavailable(), "Searching at 350 ms");
    state.poll_search_at(t1 + Duration::from_millis(1900));
    assert!(!state.search_unavailable(), "still waiting at 1.9 s");
    assert!(state.poll_search_at(t1 + Duration::from_millis(2001)), "at 2 s the state changes");
    assert!(state.search_unavailable() && !state.search_searching(), "unavailable for that query");
    for row in [0usize, 4, 7] {
        state.handle_click(40, crate::layout::sidebar_top() + row as i32 * crate::layout::SB_ROW_H + crate::layout::SB_ROW_H / 2); // BL10003: the shared row geometry, was 36
        assert_eq!(state.active_panel_index(), row, "the sidebar stays responsive");
    }
    si::reset_backend();
}
