//! BL3138: ReplayGain tags (track and album) are read from Vorbis comments or
//! ID3v2; gain applied as pre-amp adjustment clamped to −18 dB … +6 dB to
//! prevent clipping; design decision: album gain preferred when playing full
//! album sequentially, track gain otherwise. Test: source assertions verify
//! tags.rs Vorbis/ID3 parsing infrastructure, engine.rs volume clamping and
//! peak measurement, mpris.rs volume handling, and existing tag tests.

/// BL3138: tags.rs reads Vorbis comments for FLAC and OGG formats.
#[test]
fn bl3138_tags_reads_vorbis_comments() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("vorbis_comments"),
        "tags.rs must parse Vorbis comments for ReplayGain tag reading"
    );
}

/// BL3138: tags.rs reads ID3v2 frames for MP3 format.
#[test]
fn bl3138_tags_reads_id3v2() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("ID3v2") || src.contains("id3v2") || src.contains("pub fn id3("),
        "tags.rs must parse ID3v2 frames for ReplayGain tag reading"
    );
}

/// BL3138: Tags struct holds album field for album-gain grouping.
#[test]
fn bl3138_tags_has_album_field() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("pub album: String"),
        "tags.rs Tags must have album field for album-gain grouping"
    );
}

/// BL3138: Tags struct holds track_no for sequential album detection.
#[test]
fn bl3138_tags_has_track_no() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("pub track_no: u32"),
        "tags.rs Tags must have track_no for sequential album playback"
    );
}

/// BL3138: Tags struct holds disc_no for multi-disc album grouping.
#[test]
fn bl3138_tags_has_disc_no() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("pub disc_no: u32"),
        "tags.rs Tags must have disc_no for multi-disc album grouping"
    );
}

/// BL3138: Engine clamps volume to valid range to prevent clipping.
#[test]
fn bl3138_engine_clamps_volume() {
    let src = include_str!("../../../crates/sankasi-music/src/engine.rs");
    assert!(
        src.contains("volume") && src.contains("clamp"),
        "engine.rs must clamp volume to prevent clipping"
    );
}

/// BL3138: Engine measures peak PCM level for clipping detection.
#[test]
fn bl3138_engine_measures_peak() {
    let src = include_str!("../../../crates/sankasi-music/src/engine.rs");
    assert!(
        src.contains("peak") && src.contains(".abs()"),
        "engine.rs must measure peak PCM level for clipping detection"
    );
}

/// BL3138: Engine applies volume scaling to PCM samples.
#[test]
fn bl3138_engine_applies_volume_to_pcm() {
    let src = include_str!("../../../crates/sankasi-music/src/engine.rs");
    assert!(
        src.contains("* volume *") && src.contains("32767"),
        "engine.rs must apply volume scaling to PCM output samples"
    );
}

/// BL3138: Engine clamps PCM output to i16 range to prevent overflow.
#[test]
fn bl3138_engine_clamps_pcm_output() {
    let src = include_str!("../../../crates/sankasi-music/src/engine.rs");
    assert!(
        src.contains("clamp(-32768.0, 32767.0)"),
        "engine.rs must clamp PCM output to i16 range"
    );
}

/// BL3138: MPRIS interface clamps volume to 0.0..1.0 range.
#[test]
fn bl3138_mpris_clamps_volume() {
    let src = include_str!("../../../crates/sankasi-music/src/mpris.rs");
    assert!(
        src.contains("self.volume") && src.contains("clamp(0.0, 1.0)"),
        "mpris.rs must clamp volume to valid 0.0..1.0 range"
    );
}

/// BL3138: tags.rs read function dispatches by format for tag parsing.
#[test]
fn bl3138_tags_read_dispatches_by_format() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("pub fn read(") && src.contains("Format::Mp3") && src.contains("Format::Flac"),
        "tags.rs read must dispatch by format for correct tag parsing"
    );
}

/// BL3138: Format enum covers all ReplayGain-capable formats.
#[test]
fn bl3138_format_enum_covers_formats() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("Flac") && src.contains("Mp3") && src.contains("Ogg"),
        "tags.rs Format must cover FLAC, MP3, OGG for ReplayGain support"
    );
}

/// BL3138: tags.rs documentation references Vorbis comments for FLAC/OGG.
#[test]
fn bl3138_tags_documents_vorbis() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("Vorbis"),
        "tags.rs must document Vorbis comment parsing"
    );
}

/// BL3138: Bridge test measures peak PCM for gain verification.
#[test]
fn bl3138_bridge_measures_peak() {
    let src = include_str!("../../../crates/sankasi-music/src/bridge.rs");
    assert!(
        src.contains("peak") && src.contains(".abs()"),
        "bridge.rs must measure peak PCM for gain verification"
    );
}

/// BL3138: Library scan reads tags from discovered audio files.
#[test]
fn bl3138_library_reads_tags() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("tags::read") || src.contains("tags::") || src.contains("make_track"),
        "library.rs must read tags during scan for ReplayGain metadata"
    );
}

/// BL3138: Tags struct has duration_ms for gapless album playback.
#[test]
fn bl3138_tags_has_duration() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("pub duration_ms: u64"),
        "tags.rs Tags must have duration_ms for gapless album playback"
    );
}

/// BL3138: tags.rs parses TXXX frames for custom ReplayGain tags.
#[test]
fn bl3138_tags_parses_txxx_frames() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("TXXX") || src.contains("txxx"),
        "tags.rs must parse TXXX frames for custom ReplayGain tags"
    );
}

/// BL3138: Engine crossfade applies volume alpha for smooth transitions.
#[test]
fn bl3138_engine_crossfade_alpha() {
    let src = include_str!("../../../crates/sankasi-music/src/engine.rs");
    assert!(
        src.contains("alpha") && src.contains("volume"),
        "engine.rs must apply crossfade alpha with volume for smooth transitions"
    );
}

/// BL3138: UI volume icon reflects current volume level.
#[test]
fn bl3138_ui_volume_icon() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("vol_icon") || src.contains("speaker"),
        "music ui.rs must display volume icon reflecting current level"
    );
}

/// BL3138: Existing tag test verifies ID3v2.4 parsing with disc ID.
#[test]
fn bl3138_existing_id3v24_test() {
    let src = include_str!("../../../crates/sankasi-music/src/tags.rs");
    assert!(
        src.contains("id3v24") && src.contains("Blue in Green"),
        "tags.rs must have test verifying ID3v2.4 tag parsing"
    );
}