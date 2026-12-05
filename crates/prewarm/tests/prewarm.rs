use sankasi_prewarm::*;
use std::collections::BTreeSet;

fn apps(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn none() -> BTreeSet<String> {
    BTreeSet::new()
}

fn tick(
    p: &mut Prewarm,
    now: u64,
    idle: bool,
    pinned: &[String],
    running: &BTreeSet<String>,
) -> Vec<Action> {
    p.tick(&Situation {
        now_ms: now,
        idle,
        pinned,
        running,
    })
}

fn start(a: &str) -> Action {
    Action::Start(a.to_string())
}

fn stop(a: &str) -> Action {
    Action::Stop(a.to_string())
}

#[test]
fn the_defaults_are_the_rows_figures() {
    let p = Policy::default();
    assert_eq!(
        (p.max_warm, p.min_start_gap_ms, p.evict_after_ms),
        (3, 1_000, 300_000)
    );
    assert_eq!(p.retry_after_failure_ms, 60_000);
}

#[test]
fn nothing_starts_while_the_machine_is_busy() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["files", "mail"]);
    assert!(tick(&mut p, 0, false, &pinned, &none()).is_empty());
    assert!(p.warm_apps().is_empty());
    assert_eq!(tick(&mut p, 1, true, &pinned, &none()), [start("files")]);
}

#[test]
fn one_start_per_tick_and_at_most_one_a_second() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["a", "b", "c", "d"]);
    assert_eq!(tick(&mut p, 10_000, true, &pinned, &none()), [start("a")]);
    assert!(
        tick(&mut p, 10_400, true, &pinned, &none()).is_empty(),
        "under a second since the last start"
    );
    assert!(tick(&mut p, 10_999, true, &pinned, &none()).is_empty());
    assert_eq!(tick(&mut p, 11_000, true, &pinned, &none()), [start("b")]);
}

#[test]
fn never_more_than_three_warm() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["a", "b", "c", "d", "e"]);
    let mut t = 0;
    for _ in 0..10 {
        tick(&mut p, t, true, &pinned, &none());
        t += 1_000;
    }
    assert_eq!(p.warm_apps(), ["a", "b", "c"]);
    assert!(
        tick(&mut p, t, true, &pinned, &none()).is_empty(),
        "full: nothing more is started"
    );
}

#[test]
fn a_running_app_is_never_warmed_and_a_warm_one_that_starts_running_is_stopped() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["a", "b"]);
    let running: BTreeSet<String> = ["a".to_string()].into_iter().collect();
    assert_eq!(
        tick(&mut p, 0, true, &pinned, &running),
        [start("b")],
        "a is running already"
    );
    let mut p2 = Prewarm::new(Policy::default());
    assert_eq!(tick(&mut p2, 0, true, &pinned, &none()), [start("a")]);
    let now_running: BTreeSet<String> = ["a".to_string()].into_iter().collect();
    let acts = tick(&mut p2, 2_000, true, &pinned, &now_running);
    assert_eq!(
        acts,
        [stop("a"), start("b")],
        "the warm process is not left beside the real window"
    );
}

#[test]
fn an_unused_warm_process_is_stopped_after_five_minutes_and_not_before() {
    let mut p = Prewarm::new(Policy {
        max_warm: 1,
        ..Policy::default()
    });
    let pinned = apps(&["a"]);
    assert_eq!(tick(&mut p, 0, true, &pinned, &none()), [start("a")]);
    assert!(tick(&mut p, 299_999, true, &pinned, &none()).is_empty());
    assert_eq!(
        tick(&mut p, 300_000, true, &pinned, &none()),
        [stop("a"), start("a")],
        "stopped, and warmed afresh while idle"
    );
}

#[test]
fn an_app_that_is_unpinned_is_stopped_and_stays_stopped() {
    let mut p = Prewarm::new(Policy::default());
    assert_eq!(
        tick(&mut p, 0, true, &apps(&["a", "b"]), &none()),
        [start("a")]
    );
    let acts = tick(&mut p, 5_000, true, &apps(&["b"]), &none());
    assert_eq!(acts, [stop("a"), start("b")]);
    assert!(!p.is_warm("a"));
}

#[test]
fn a_click_on_a_warm_app_takes_its_process_and_remembers_the_app() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["a", "b", "c"]);
    tick(&mut p, 0, true, &pinned, &none());
    assert!(p.is_warm("a"));
    assert!(p.claim("a"), "the click used the warm process");
    assert!(!p.is_warm("a"), "it is the app's own now");
    assert!(!p.claim("c"), "c was cold");
}

#[test]
fn the_most_recently_launched_app_is_warmed_first_then_the_docks_order() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["files", "mail", "notes"]);
    p.claim("notes");
    assert_eq!(tick(&mut p, 0, true, &pinned, &none()), [start("notes")]);
    p.claim("mail");
    assert_eq!(
        tick(&mut p, 1_000, true, &pinned, &none()),
        [start("mail")],
        "mail is now the latest, and is not warm"
    );
    assert_eq!(
        tick(&mut p, 2_000, true, &pinned, &none()),
        [start("files")]
    );
    // an app that is not pinned is remembered but never warmed
    let mut q = Prewarm::new(Policy::default());
    q.claim("gone");
    assert_eq!(
        tick(&mut q, 0, true, &apps(&["files"]), &none()),
        [start("files")]
    );
}

#[test]
fn a_failed_start_is_not_retried_for_a_minute() {
    let mut p = Prewarm::new(Policy::default());
    let pinned = apps(&["a", "b"]);
    assert_eq!(tick(&mut p, 0, true, &pinned, &none()), [start("a")]);
    p.start_failed("a", 100);
    assert!(!p.is_warm("a"));
    assert_eq!(
        tick(&mut p, 2_000, true, &pinned, &none()),
        [start("b")],
        "b, not a again"
    );
    assert!(
        tick(&mut p, 60_099, true, &pinned, &none()).is_empty(),
        "a is still resting, and b is warm already"
    );
    assert_eq!(tick(&mut p, 60_100, true, &pinned, &none()), [start("a")]);
}

#[test]
fn nothing_pinned_means_nothing_warm() {
    let mut p = Prewarm::new(Policy::default());
    assert!(tick(&mut p, 0, true, &[], &none()).is_empty());
}
