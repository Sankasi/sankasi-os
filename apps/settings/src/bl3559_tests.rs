//! BL3559: the Night Light slider's range is 2000..6500 K in 100 K steps, default 4000 K (BL3381, the newer row). BL2775 and BL2903 said
//! 2700..6500 K; they are superseded, and this pins the shipped range so the two cannot drift apart again.
use crate::night_light_ui as nl;

#[test]
fn bl3559_the_range_is_2000_to_6500_k_in_100_k_steps_with_4000_k_by_default() {
    assert_eq!((nl::TEMP_MIN, nl::TEMP_MAX, nl::TEMP_STEP, nl::TEMP_DEFAULT), (2000.0, 6500.0, 100.0, 4000.0));
    assert!(nl::TEMP_MIN <= nl::TEMP_DEFAULT && nl::TEMP_DEFAULT <= nl::TEMP_MAX);
}

#[test]
fn bl3559_the_slider_reaches_below_the_superseded_2700_k_and_ends_exactly_on_the_range() {
    assert_eq!(nl::kelvin_at(0.0), 2000.0);
    assert_eq!(nl::kelvin_at(1.0), 6500.0);
    assert!(nl::kelvin_at(0.1) < 2700.0, "a tenth of the way along is already below 2700 K: the old range is gone");
    // every position lands on a 100 K step
    for i in 0..=45 {
        let k = nl::kelvin_at(i as f64 / 45.0);
        assert!(((k - 2000.0) / 100.0 - ((k - 2000.0) / 100.0).round()).abs() < 1e-3, "{k} is on a step");
    }
}
