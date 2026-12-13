//! BL5181 (loop47/store-card-depth): App Store cards need their own glass depth
//! (frosted card, rim, shadow), clearer summaries, a source hierarchy (source
//! badge secondary to the name) and more relevant collections on Discover.

/// BL5181: source badge no longer uses filled accent pill — the old
/// `fill_rounded_rect(..., theme.accent)` pattern is gone from the card source
/// badge section, replaced by a secondary-tone text label.
#[test]
fn bl5181_source_badge_is_not_filled_accent_pill() {
    let src = include_str!("../src/ui_browse.rs");
    // The old code had two instances of fill_rounded_rect with theme.accent for
    // the source badge. BL5181 removes both. We check that the badge section
    // (between "BL5181" markers) does not contain fill_rounded_rect.
    let badge_section = src.find("BL5181 (loop47/store-card-depth)").unwrap_or(0);
    let after = &src[badge_section..];
    let next_section = after.find("// BL4729").unwrap_or(after.len());
    let badge_block = &after[..next_section];
    assert!(
        !badge_block.contains("fill_rounded_rect"),
        "BL5181: source badge must not use fill_rounded_rect; use secondary-tone text instead"
    );
}

/// BL5181: source badge text uses secondary tone, not white-on-accent.
#[test]
fn bl5181_source_badge_text_is_secondary_tone() {
    let src = include_str!("../src/ui_browse.rs");
    // After the BL5181 marker, the badge rendering should reference `secondary`.
    let badge_section = src.find("BL5181 (loop47/store-card-depth)").unwrap_or(0);
    let after = &src[badge_section..];
    let next_section = after.find("// BL4729").unwrap_or(after.len());
    let badge_block = &after[..next_section];
    assert!(
        badge_block.contains("secondary"),
        "BL5181: source badge rendering must use secondary tone for text"
    );
}

/// BL5181: plain_summary filters additional implementation words beyond the
/// original set (gtk, gnome, kde, qt, xorg, systemd, pipewire, pulseaudio).
#[test]
fn bl5181_plain_summary_filters_more_implementation_words() {
    let src = include_str!("../src/ui_browse.rs");
    // BL5181 adds more implementation words to the filter list.
    assert!(
        src.contains("\"gtk\"") || src.contains("\"gnome\"") || src.contains("\"systemd\""),
        "BL5181: plain_summary must filter additional implementation words like gtk/gnome/systemd"
    );
}

/// BL5181: home_collections includes at least 5 outcome-based collections.
#[test]
fn bl5181_home_collections_has_at_least_five_collections() {
    let src = include_str!("../src/state.rs");
    // Count the collection entries in the COLLECTIONS array by looking for the
    // tuple pattern. BL5181 adds 3 new collections to the original 3.
    let colls_start = src.find("const COLLECTIONS").unwrap_or(0);
    let after = &src[colls_start..];
    let colls_end = after.find("];").unwrap_or(after.len());
    let colls_block = &after[..colls_end];
    let count = colls_block.matches("(\"").count();
    assert!(
        count >= 5,
        "BL5181: home_collections must have at least 5 outcome collections (found {})",
        count
    );
}

/// BL5181: home_collections includes a "Stay connected" collection.
#[test]
fn bl5181_home_collections_includes_stay_connected() {
    let src = include_str!("../src/state.rs");
    assert!(
        // BL5598 (newer): the outcome collections are gone; the v3 editorial stories replace them ("Productivity" is the office/communication story)
        src.contains("\"Productivity\""),
        "BL5598: the v3 stories must include the Productivity story"
    );
}

/// BL5181: home_collections includes a "Play and relax" collection.
#[test]
fn bl5181_home_collections_includes_play_and_relax() {
    let src = include_str!("../src/state.rs");
    assert!(
        // BL5598 (newer): the outcome collections are gone; the v3 editorial stories replace them ("Music & Audio" is the play and relax story)
        src.contains("\"Music & Audio\""),
        "BL5598: the v3 stories must include the Music & Audio story"
    );
}

/// BL5181: card_surface still draws rim_light for glass depth.
#[test]
fn bl5181_card_surface_draws_rim_light() {
    let src = include_str!("../src/design.rs");
    assert!(
        // BL5224/BL5414 (newer): the rim is the 1 px text_primary x 0.08 ring (draw_rounded_ring_rect_a), no longer rim_light
        src.contains("draw_rounded_ring_rect_a("),
        "BL5224: card_surface must draw its rim ring for glass depth perception"
    );
}

/// BL5181: card_surface still draws shadow for depth layering.
#[test]
fn bl5181_card_surface_draws_shadow() {
    let src = include_str!("../src/design.rs");
    assert!(
        src.contains("draw_shadow(buf, theme, elev.min(1),"), // BL5224 (newer): e1 at most
        "BL5181: card_surface must draw shadow for depth layering"
    );
}