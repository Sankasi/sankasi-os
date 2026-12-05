//! Exercise every registry plan through the real transition sampler at t=0.
use sankasi_motion::transition::{Pose, Transition};
use sankasi_motion::{plan, registry, Preset, Settings};
#[test]
fn bl1313_accessibility_finishes_every_transition_at_its_start_in_every_preset() {
    let from = Pose::new(10., 20., 30., 40., 0.);
    let to = Pose::new(50., 60., 70., 80., 1.);
    let mut count = 0;
    for preset in [Preset::Balanced, Preset::Minimal, Preset::Off] {
        for speed in [0.5, 1., 2.] {
            let settings = Settings {
                os_reduce: true,
                preset,
                speed,
                ..Settings::default()
            };
            for name in registry().events.keys() {
                let p = plan(name, &settings);
                assert_eq!(p.duration_ms, 0., "{preset:?}, {speed}, {name}");
                let t = Transition::new(1000., &p, from, to, to);
                for now in [1000., 1001., 1100.] {
                    assert!(t.finished(now), "{name}: no future animation deadline");
                    assert_eq!(
                        t.sample(now),
                        to,
                        "{name}: final geometry and full opacity at the first instant"
                    );
                }
                count += 1;
            }
        }
    }
    assert!(
        count > 100,
        "exercise the full registry, not a selected timing constant"
    );
}
