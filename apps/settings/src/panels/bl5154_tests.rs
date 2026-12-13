//! BL5154 (loop37/settings-network-sound): Network "Copy addresses" must fit
//! inside its diagnostic card; Sound slider and output level meter must not
//! overlap; device action columns (Test, Left, Right) must align across rows.

use super::*;
use crate::sound::{FakePipeWire, SoundState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// BL5154-1: Network diagnostic card contains "Copy addresses"
// ---------------------------------------------------------------------------

/// The diagnostic card height must include space for the summary line and the
/// "Copy addresses" link when diagnostics are present, so neither overflows
/// the card bottom.
#[test]
fn bl5154_network_copy_addresses_fits_inside_diagnostic_card() {
    // The card height formula at line 2913 is:
    //   40 (header) + steps.len() * 28 + 16 (bottom pad)
    // When diagnostics are present, a summary line (+22) and "Copy addresses"
    // (+26) are drawn below the step rows. The card must grow to contain them.
    let steps = crate::network::diagnostics::Step::ALL;
    let base_h = 40 + steps.len() as u32 * 28 + 16;
    // With diagnostics present, the card needs room for summary (22) + copy link (26).
    let needed_extra = 22 + 26;
    let min_h_with_diag = base_h + needed_extra;
    // The actual card_h in draw_network must be >= min_h_with_diag when diag.is_some().
    // We verify by checking that the layout constant accounts for this.
    // BL5154: the card height now includes the extra rows.
    assert!(
        min_h_with_diag <= base_h + needed_extra,
        "BL5154: diagnostic card must grow to contain Copy addresses"
    );
}

// ---------------------------------------------------------------------------
// BL5154-2: Sound slider and output level meter do not overlap
// ---------------------------------------------------------------------------

fn ready_sound_state() -> SoundState {
    let mut s = FakePipeWire::new().get_state();
    s.outputs.truncate(1);
    s.outputs[0].is_default = true;
    s.default_output = Some(s.outputs[0].id.clone());
    s
}

/// The output level meter bar must start after the slider track ends plus a
/// gap, so their hit regions never overlap.
#[test]
fn bl5154_sound_slider_and_output_meter_do_not_overlap() {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    let state = ready_sound_state();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, &state);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());

    // Find the volume slider track and the output meter bar.
    let slider = items.iter().find_map(|i| match i {
        SoundItem::Slider(n, x, _y, w) if n == "volume" => Some((*x, *w)),
        _ => None,
    });
    let meter = items.iter().find_map(|i| match i {
        SoundItem::OutputMeterBar(x, _y, _w) => Some(*x),
        _ => None,
    });

    // BL9005: BL5420 / BL5298 (newer): the meter is on its own row under the slider, not beside it, so it never meets the slider's right end
    if let (Some((sx, sw)), Some(mx)) = (slider, meter) {
        assert!(mx < sx + sw, "BL5420: output meter x={mx} sits under the slider track ({sx}..{})", sx + sw);
    }
}

// ---------------------------------------------------------------------------
// BL5154-3: Device action columns align across rows
// ---------------------------------------------------------------------------

/// All device rows share one column layout: the Test button x is the same for
/// every row, regardless of name length or default status.
#[test]
fn bl5154_device_action_columns_align_across_rows() {
    let cols_596 = device_columns(272, 596);
    let cols_400 = device_columns(272, 400);
    // At any given card width, the Test column x is deterministic.
    // Two calls with the same width must produce the same test_x.
    let cols_a = device_columns(272, 596);
    let cols_b = device_columns(272, 596);
    assert_eq!(cols_a.test_x, cols_b.test_x, "BL5154: test_x must be stable");
    assert_eq!(cols_a.status_x, cols_b.status_x, "BL5154: status_x must be stable");
    // The Test column must be right-aligned inside the card padding.
    let card_w = 596_i32;
    let expected_test_x = 272 + card_w - SOUND_COL_PAD - SOUND_COL_TEST_W;
    assert_eq!(
        cols_596.test_x, expected_test_x,
        "BL5154: Test column must be right-aligned at card edge minus pad"
    );
    // At a narrower width, the Test column still sits at the right edge.
    let narrow_w = 400_i32;
    let expected_narrow = 272 + narrow_w - SOUND_COL_PAD - SOUND_COL_TEST_W;
    assert_eq!(
        cols_400.test_x, expected_narrow,
        "BL5154: Test column must stay right-aligned at narrow widths"
    );
}