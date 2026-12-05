//! BL1846: the Trash retention row in Privacy & Security, through a real click.
use crate::pane_clicks::{click, open};
use crate::panels::hits::Act;
use crate::trash_retention as tr;

#[test]
fn the_row_defaults_to_never_and_cycles_7_30_90_never() {
    let mut s = open("Privacy & Security");
    assert_eq!(tr::load(), 0, "the default is Never (BL2632, spec section 2.3)");
    assert_eq!(tr::label(tr::load()), "Never");
    // Never -> 7 -> 30 -> 90 -> Never, each a real click that rewrites trash.json
    for (want, label) in [(7, "7 days"), (30, "30 days"), (90, "90 days"), (0, "Never")] {
        assert!(click(&mut s, &Act::TrashRetentionCycle), "the pane registers the row");
        assert_eq!(tr::load(), want);
        assert_eq!(tr::label(want), label);
    }
    let file = std::path::Path::new(&crate::tenv::var("HOME").unwrap()).join(".config/sankasi/trash.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(v["retention_days"], 0, "the file Files reads");
}

#[test]
fn every_step_is_one_of_the_four_choices() {
    assert_eq!(tr::STEPS, [0, 7, 30, 90]);
    assert_eq!(tr::next(0), 7);
    assert_eq!(tr::next(7), 30);
    assert_eq!(tr::next(30), 90);
    assert_eq!(tr::next(90), 0);
    assert_eq!(tr::next(45), 90, "an odd value moves up to the next step");
}
