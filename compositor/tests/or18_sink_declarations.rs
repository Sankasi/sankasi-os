//! OR18 PC check regression guard: verifies that compositor/src/sink.rs
//! exports the types and functions that tools/pc_checks/OR18.sh asserts
//! via static source inspection. If any of these symbols are renamed or
//! removed, this test fails at compile time — catching the regression
//! before the PC check runs on the test machine.
use sankasi_compositor::sink::{
    CursorLayer, FrameMeta, SinkId, SinkKind, SinkSet, MAX_DAMAGE_RECTS,
};

/// FrameMeta must carry sequence, timestamp_ns, damage and full fields.
#[test]
fn or18_frame_meta_has_required_fields() {
    let meta = FrameMeta {
        sink: SinkId(0),
        kind: SinkKind::Display,
        sequence: 1,
        timestamp_ns: 42,
        width: 1920,
        height: 1080,
        damage: vec![],
        full: true,
        cursor: None,
    };
    assert_eq!(meta.sequence, 1);
    assert_eq!(meta.timestamp_ns, 42);
    assert!(meta.full);
    assert!(meta.damage.is_empty());
}

/// SinkSet must construct and produce frames with correct sequence.
#[test]
fn or18_sink_set_constructs_and_frames() {
    let mut set = SinkSet::new();
    // Add a display sink so frame() has something to emit for
    let _id = set.add(SinkKind::Display);
    let cursor = CursorLayer::default();
    let frames = set.frame(1_000_000, 1920, 1080, &[], cursor);
    // First frame of a new sink is whole with sequence 1
    assert!(!frames.is_empty(), "first frame must be emitted");
    assert_eq!(frames[0].sequence, 1);
    assert!(frames[0].full);
}

/// MAX_DAMAGE_RECTS must be a positive constant bounding damage regions.
#[test]
fn or18_max_damage_rects_is_positive() {
    assert!(MAX_DAMAGE_RECTS > 0, "MAX_DAMAGE_RECTS must be > 0");
}
