//! BL4449: the Store's card rows fit whole cards.

/// BL4449 (design: the Essentials row cut through its fourth card at 960 px): every card of the home's rows and of the grid ends inside the
/// main area, at a 1080p scale-2 window (960 logical) as at full HD scale 1.
#[test]
fn bl4449_every_card_fits_the_main_area_whole() {
    use crate::browse_model as bm;
    for w in [960u32, 1100, 1280, 1920] {
        let right = bm::content_x() + bm::main_w(w);
        let c = bm::home_cols(w);
        assert!(c >= 1 && c <= bm::COLS, "w={w}: {c} columns");
        for slot in 0..c {
            let r = bm::home_card_rect(0, slot, w);
            assert!(r.0 + r.2 <= right, "w={w}: card {slot} {r:?} runs past the main area's right edge {right}");
            assert!(r.2 >= bm::CARD_MIN_W, "w={w}: whole cards, at least {} wide", bm::CARD_MIN_W);
        }
    }
    assert_eq!(bm::home_cols(1920), bm::COLS, "a wide window keeps four columns");
}
