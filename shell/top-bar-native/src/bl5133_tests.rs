//! BL5133 (loop26/cc-media-module, P1): the Control Centre media module is bound to MPRIS
//! (shows the active player; hidden when nothing plays) with circular transport buttons,
//! and the connectivity group rows are full-width glass capsules. Tests on the shipped
//! state-wiring path (`State::cc_data`) and the layout model.

use crate::control_center as cc;

/// BL5133: the shipped state-wiring path maps every MPRIS field from SystemStatus into
/// CcData — title, artist, playing state, album art URL — so the media card always shows
/// what the active player reports. Verified by source inspection of the production wiring
/// in `State::cc_data` (state.rs), which is the only path that feeds `draw_cc_media_card`.
#[test]
fn bl5133_mpris_fields_wire_through_cc_data() {
    let src = include_str!("state.rs");
    // The cc_data function reads every MPRIS field from self.system.* and writes it to d.*
    assert!(src.contains("d.mpris = self.system.mpris_active"),
        "BL5133: cc_data must wire mpris_active");
    assert!(src.contains("d.playing = self.system.mpris_playback_status == \"Playing\""),
        "BL5133: cc_data must derive playing from playback_status");
    assert!(src.contains("d.title = self.system.mpris_title.clone()"),
        "BL5133: cc_data must wire mpris_title");
    assert!(src.contains("d.artist = self.system.mpris_artist.clone()"),
        "BL5133: cc_data must wire mpris_artist");
    assert!(src.contains("self.system.mpris_art_url.starts_with(\"file://\")"),
        "BL5133: cc_data must resolve file:// art URLs for album artwork");
}

/// BL5133: without an active MPRIS player the layout has no media row at all — the card
/// is hidden, not shown empty. This is the hide-when-idle acceptance criterion.
#[test]
fn bl5133_media_hidden_when_no_player() {
    let lay = cc::layout(false);
    assert!(lay.media.is_none(),
        "BL5133: no active player → no media row in the CC layout");
    // With a player the row appears at the bottom of the panel, below battery.
    let lay_with = cc::layout(true);
    let m = lay_with.media.expect("an active player gives a media row");
    assert!(m.y > lay_with.battery.unwrap().y + lay_with.battery.unwrap().h,
        "BL5133: the media row sits below the battery section");
}

/// BL5133: the media card's transport buttons are circular discs (width == height) and
/// the play/pause button is centred among them. Verified on the shipped `media_buttons`
/// geometry helper that `draw_cc_media_card` calls.
#[test]
fn bl5133_transport_buttons_are_circular_discs() {
    let lay = cc::layout(true);
    let m = lay.media.expect("a player gives a media row");
    let buttons = cc::media_buttons(&m);
    for (i, b) in buttons.iter().enumerate() {
        assert!((b.w - b.h).abs() < 0.01,
            "BL5133: transport button {} must be circular (w={} h={})", i, b.w, b.h);
        assert!(b.w >= 28.0,
            "BL5133: transport button {} must be generously sized ({} px)", i, b.w);
    }
    // The three buttons sit in a row with consistent spacing.
    let gap01 = buttons[1].x - (buttons[0].x + buttons[0].w);
    let gap12 = buttons[2].x - (buttons[1].x + buttons[1].w);
    assert!((gap01 - gap12).abs() < 0.01,
        "BL5133: transport buttons have uniform spacing ({gap01} vs {gap12})");
}

/// BL5133, BL9936: the connectivity rows (Wi-Fi, Bluetooth, Airplane Mode) fill their module's width and stack in it, each
/// tall enough to press.
#[test]
fn bl5133_connectivity_rows_fill_their_module() {
    let lay = cc::layout(false);
    let g = lay.connectivity;
    let rows = [lay.tiles[0], lay.tiles[1], lay.tiles[4]];
    for (i, t) in rows.iter().enumerate() {
        assert_eq!((t.x, t.w), (g.x, g.w), "row {i}");
        assert!(t.h >= 40.0, "row {i} is tall enough to press ({} px)", t.h);
    }
    for p in rows.windows(2) { assert!((p[1].y - p[0].y - p[0].h).abs() < 0.01, "the rows stack"); }
}

/// BL5133: the media card renders with the correct height for its content (artwork +
/// text + transport buttons) and sits within the panel bounds.
#[test]
fn bl5133_media_card_fits_within_panel() {
    let lay = cc::layout(true);
    let m = lay.media.expect("a player gives a media row");
    assert!(m.h >= 60.0,
        "BL5133: media card must be tall enough for artwork + text + buttons ({} px)", m.h);
    assert!(m.x >= cc::PAD && m.x + m.w <= cc::WIDTH - cc::PAD,
        "BL5133: media card fits within panel horizontal bounds");
    assert!(m.y + m.h <= lay.height,
        "BL5133: media card fits within panel vertical bounds (bottom {} vs panel {})",
        m.y + m.h, lay.height);
}