//! BL2063 (docs/design/desktop-sheaf.md 8.3): the single-arc rule on the live desktop. Two sheaves; the first is open; a click on the
//! second tile gathers the first and unfurls the second from the same instant, the gather (190 ms) is over before the unfurl
//! (260 ms) is, and at no sample are both arcs fully visible. The samples are the real desktop process's layout dump, taken as
//! fast as the compositor loop turns.
mod support;
use serde_json::Value;
use std::time::{Duration, Instant};
use support::{centre, serial, Live, Options};

#[derive(Debug, Clone, PartialEq)]
struct Sample {
    at: Duration,
    first: String,
    second: String,
    /// cards drawn for the first and for the second sheaf
    cards: (usize, usize),
}

fn state_of(l: &Value, name: &str) -> String {
    l["tiles"].as_array().unwrap().iter().find(|t| t["name"] == name).map(|t| t["state"].as_str().unwrap_or("-").to_string()).unwrap_or_default()
}

fn sample(live: &Live, t0: Instant) -> Option<Sample> {
    let l = live.layout()?;
    let ids: Vec<u64> = ["Projects", "Photos"].iter().map(|n| l["tiles"].as_array().unwrap().iter().find(|t| t["name"] == *n).unwrap()["id"].as_u64().unwrap()).collect();
    let n = |id: u64| l["cards"].as_array().unwrap().iter().filter(|c| c["sheaf"].as_u64() == Some(id)).count();
    Some(Sample { at: t0.elapsed(), first: state_of(&l, "Projects"), second: state_of(&l, "Photos"), cards: (n(ids[0]), n(ids[1])) })
}

fn two_sheaves() -> Live {
    let mut live = Live::with(Options { folders: vec![("Projects".into(), 5), ("Photos".into(), 5)], ..Default::default() });
    live.wait("both folder tiles", |l| l.desktop_surface().is_some() && l.tile("Projects").is_some() && l.tile("Photos").is_some());
    live.make_sheaf("Projects");
    live.make_sheaf("Photos");
    live
}

fn click_tile(live: &mut Live, name: &str) {
    let id = live.desktop_surface().unwrap();
    let (x, y) = centre(&live.tile(name).unwrap());
    live.click(id, x, y, 0x110);
}

#[test]
fn bl2063_clicking_the_second_tile_gathers_the_first_and_unfurls_the_second_in_one_swap() {
    let _s = serial();
    let mut live = two_sheaves();
    click_tile(&mut live, "Projects");
    live.wait("the first sheaf is unfurled", |l| l.tile("Projects").map_or(false, |t| t["state"] == "Unfurled"));
    live.settle(100);
    assert_eq!(live.tile("Photos").unwrap()["state"], "Gathered");

    // the swap, sampled as fast as the loop turns
    let id = live.desktop_surface().unwrap();
    let (x, y) = centre(&live.tile("Photos").unwrap());
    live.pointer(id, x, y, None);
    live.settle(30);
    let t0 = Instant::now();
    live.pointer(id, x, y, Some((0x110, true)));
    live.pointer(id, x, y, Some((0x110, false)));
    let mut samples: Vec<Sample> = Vec::new();
    // the desktop writes its layout dump when it paints; the compositor plays the transitions, so keep sampling until the swap has settled
    while t0.elapsed() < Duration::from_millis(2500) {
        live.pump();
        if let Some(s) = sample(&live, t0) {
            if samples.last().map_or(true, |p| (&p.first, &p.second, p.cards) != (&s.first, &s.second, s.cards)) {
                samples.push(s);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let seen: Vec<String> = samples.iter().map(|s| format!("{:?}ms {} / {} cards {:?}", s.at.as_millis(), s.first, s.second, s.cards)).collect();
    let log = seen.join("\n");

    // both transitions start in the same sample: the first sample that is not (Unfurled, Gathered) is (Gathering, Unfurling)
    let start = samples.iter().find(|s| (s.first.as_str(), s.second.as_str()) != ("Unfurled", "Gathered")).unwrap_or_else(|| panic!("no swap seen\n{log}"));
    assert_eq!((start.first.as_str(), start.second.as_str()), ("Gathering", "Unfurling"), "both begin together\n{log}");

    // the first is gathered before the second finishes arriving
    let first_gathered = samples.iter().find(|s| s.first == "Gathered").unwrap_or_else(|| panic!("the first never gathered\n{log}"));
    let second_unfurled = samples.iter().find(|s| s.second == "Unfurled").unwrap_or_else(|| panic!("the second never unfurled\n{log}"));
    assert!(first_gathered.at <= second_unfurled.at, "the 190 ms gather ends before the 260 ms unfurl\n{log}");
    assert_eq!(second_unfurled.first, "Gathered", "when the second is fully out the first is already away\n{log}");

    // at no sample are both arcs fully visible, and the cards never exceed one full arc plus the one still gathering
    let full = 5;
    for s in &samples {
        assert!(!(s.first == "Unfurled" && s.second == "Unfurled"), "two open arcs at {:?}\n{log}", s.at);
        assert!(s.cards.0 + s.cards.1 <= 2 * full, "more cards than one arc and the one gathering at {:?}: {:?}\n{log}", s.at, s.cards);
        if s.second == "Unfurled" {
            assert_eq!(s.cards.0, 0, "no first-arc card is left once the second is out\n{log}");
        }
    }
    // at rest exactly one is unfurled
    assert_eq!((live.tile("Projects").unwrap()["state"].clone(), live.tile("Photos").unwrap()["state"].clone()), (Value::String("Gathered".into()), Value::String("Unfurled".into())));
}
