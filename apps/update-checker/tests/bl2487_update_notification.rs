//! BL2487: the update-available notification names the count and the total download size and has a "View Updates" action that opens
//! the Updates pane; dismissing it does not silence the next one: when a new update appears, a new notification comes with the new
//! count. The real checker binary, a fake `apt` that reads its list from a file the test edits, and a fake notification daemon socket
//! that records every message. Isolated HOME, XDG_CONFIG_HOME, XDG_STATE_HOME and XDG_RUNTIME_DIR.
#[path = "support/notify_env.rs"]
mod notify_env;
use notify_env::{Env, DAY};
use std::fs;

#[test]
fn bl2487_the_notification_says_how_many_and_how_much_and_offers_view_updates_and_a_new_update_notifies_again_after_a_dismissal() {
    let env = Env::new();
    let t0 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    // five updates, 120 MB in all
    let five = [("alpha", 30_000_000u64), ("bravo", 30_000_000), ("charlie", 25_000_000), ("delta", 20_000_000), ("echo", 15_000_000)];
    env.set_updates(&five);
    env.check(t0);
    let notes = env.notes();
    assert_eq!(notes.len(), 1, "one notification for the five updates");
    let first = &notes[0];
    assert_eq!(first["hints"]["update-count"], 5, "the count");
    assert_eq!(first["summary"], "5 updates available");
    let body = first["body"].as_str().unwrap();
    assert!(body.contains("5 updates in total"), "{body}");
    assert!(body.contains("120.0 MB"), "the total download size: {body}");
    // the action that opens the Updates pane
    assert_eq!(first["actions"], serde_json::json!(["update-all", "Update All", "open-store-updates", "View"]), "{}", first["actions"]);
    // BL3468: it goes by itself after 10 s
    assert_eq!(first["expire_timeout"], 10_000, "it auto-dismisses at 10 s");

    // the person dismisses it (the daemon keeps nothing of ours; the checker's record of what it told is not touched by a dismissal),
    // and the next day nothing has changed: no second notification
    env.check(t0 + DAY + 3600);
    assert_eq!(env.notes().len(), 1, "an unchanged set does not notify again");

    // a sixth update arrives: a new notification, with the new count and size
    let mut six = five.to_vec();
    six.push(("foxtrot", 10_000_000));
    env.set_updates(&six);
    env.check(t0 + 2 * DAY + 7200);
    let notes = env.notes();
    assert_eq!(notes.len(), 2, "a new update notifies again, whatever happened to the first notification");
    assert_eq!(notes[1]["hints"]["update-count"], 6, "count = 6");
    assert_eq!(notes[1]["summary"], "6 updates available");
    assert!(notes[1]["body"].as_str().unwrap().contains("130.0 MB"));
    assert_eq!(notes[1]["actions"], serde_json::json!(["update-all", "Update All", "open-store-updates", "View"]));
    // what the bar's badge and the Store read says six, and that six were told
    let status = fs::read_to_string(env.home().join(".local/state/sankasi/updates.json")).unwrap();
    assert_eq!(sankasi_updates::notified_total_in(&status), 6);
}
