//! OR18: sinks. The compositor always composes into a virtual framebuffer and every consumer of it is a sink: the display presents it, a remote viewer
//! and a recorder get it with the metadata they need. A remote or recording sink gets, with every frame, a timestamp (nanoseconds on the compositor's
//! own monotonic clock, never going back), a sequence number (1, 2, 3 per sink, so a gap is a lost frame), the damage regions (the rectangles that
//! changed, clipped to the frame, or the whole frame when it is the first, the size changed or a keyframe was asked for), and the cursor as a layer of its
//! own (position, hotspot, visibility and a shape serial), so that moving the pointer never re-encodes the pixels under it. The display sink draws its
//! cursor on a plane, so it gets none. A frame with no damage and no cursor change is delivered to no sink. At most [`MAX_DAMAGE_RECTS`] rectangles
//! are sent; more become their bounding box.
//!
//! This is the pure model of the plan: the frame loop calls [`SinkSet::frame`] after each composition. It carries no titles, app names or pixels.

/// How many damage rectangles a frame carries before they merge into their bounding box.
pub const MAX_DAMAGE_RECTS: usize = 16;

/// What a sink is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinkKind {
    Display,
    Remote,
    Recording,
}

impl SinkKind {
    /// Whether the cursor travels as a layer of its own.
    pub fn separate_cursor(self) -> bool {
        !matches!(self, SinkKind::Display)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SinkId(pub u32);

/// A rectangle `[x, y, width, height]` in frame pixels.
pub type Rect = [u32; 4];

/// The cursor layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorLayer {
    pub x: i32,
    pub y: i32,
    pub hot_x: i32,
    pub hot_y: i32,
    pub visible: bool,
    /// Changes whenever the cursor image changes, so a sink fetches the image only then.
    pub shape_serial: u64,
}

/// What one sink gets for one composed frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameMeta {
    pub sink: SinkId,
    pub kind: SinkKind,
    pub sequence: u64,
    pub timestamp_ns: u64,
    pub width: u32,
    pub height: u32,
    /// The changed rectangles; the whole frame when `full`.
    pub damage: Vec<Rect>,
    pub full: bool,
    /// Present for remote and recording sinks.
    pub cursor: Option<CursorLayer>,
}

struct Sink {
    id: SinkId,
    kind: SinkKind,
    sequence: u64,
    size: Option<(u32, u32)>,
    keyframe: bool,
    last_cursor: Option<CursorLayer>,
}

/// The sinks of the virtual framebuffer.
#[derive(Default)]
pub struct SinkSet {
    sinks: Vec<Sink>,
    next: u32,
    last_ns: u64,
}

/// `rects` clipped to a `w` by `h` frame, empty ones dropped, merged into the bounding box when there are more than [`MAX_DAMAGE_RECTS`].
pub fn normalize_damage(rects: &[Rect], w: u32, h: u32) -> Vec<Rect> {
    let mut out: Vec<Rect> = rects
        .iter()
        .filter_map(|&[x, y, rw, rh]| {
            if x >= w || y >= h {
                return None;
            }
            let rw = rw.min(w - x);
            let rh = rh.min(h - y);
            (rw > 0 && rh > 0).then_some([x, y, rw, rh])
        })
        .collect();
    out.dedup();
    if out.len() > MAX_DAMAGE_RECTS {
        let x0 = out.iter().map(|r| r[0]).min().unwrap();
        let y0 = out.iter().map(|r| r[1]).min().unwrap();
        let x1 = out.iter().map(|r| r[0] + r[2]).max().unwrap();
        let y1 = out.iter().map(|r| r[1] + r[3]).max().unwrap();
        out = vec![[x0, y0, x1 - x0, y1 - y0]];
    }
    out
}

impl SinkSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, kind: SinkKind) -> SinkId {
        self.next += 1;
        let id = SinkId(self.next);
        self.sinks.push(Sink {
            id,
            kind,
            sequence: 0,
            size: None,
            keyframe: true,
            last_cursor: None,
        });
        id
    }

    pub fn remove(&mut self, id: SinkId) -> bool {
        let n = self.sinks.len();
        self.sinks.retain(|s| s.id != id);
        self.sinks.len() != n
    }

    pub fn len(&self) -> usize {
        self.sinks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sinks.is_empty()
    }

    /// OR18: expose sink metadata for ai-control list_sinks. Returns a snapshot
    /// of each active sink's id, kind, sequence number and whether it receives
    /// a separate cursor layer (remote/recording do; display does not).
    pub fn sink_info(&self) -> Vec<(SinkId, SinkKind, u64)> {
        self.sinks
            .iter()
            .map(|s| (s.id, s.kind, s.sequence))
            .collect()
    }

    /// A sink lost frames or joined late: its next frame is the whole frame.
    pub fn request_keyframe(&mut self, id: SinkId) {
        if let Some(s) = self.sinks.iter_mut().find(|s| s.id == id) {
            s.keyframe = true;
        }
    }

    /// One composed frame of `w` by `h` with `damage` at `now_ns`: the metadata for each sink that gets it.
    pub fn frame(
        &mut self,
        now_ns: u64,
        w: u32,
        h: u32,
        damage: &[Rect],
        cursor: CursorLayer,
    ) -> Vec<FrameMeta> {
        // the clock never goes back
        let ts = now_ns.max(self.last_ns);
        self.last_ns = ts;
        let clipped = normalize_damage(damage, w, h);
        let mut out = vec![];
        for s in &mut self.sinks {
            let full = s.keyframe || s.size != Some((w, h));
            let cursor_changed = s.kind.separate_cursor() && s.last_cursor != Some(cursor);
            if !full && clipped.is_empty() && !cursor_changed {
                continue;
            }
            s.sequence += 1;
            s.size = Some((w, h));
            s.keyframe = false;
            if s.kind.separate_cursor() {
                s.last_cursor = Some(cursor);
            }
            out.push(FrameMeta {
                sink: s.id,
                kind: s.kind,
                sequence: s.sequence,
                timestamp_ns: ts,
                width: w,
                height: h,
                damage: if full {
                    vec![[0, 0, w, h]]
                } else {
                    clipped.clone()
                },
                full,
                cursor: s.kind.separate_cursor().then_some(cursor),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cur(x: i32) -> CursorLayer {
        CursorLayer {
            x,
            y: 0,
            hot_x: 1,
            hot_y: 1,
            visible: true,
            shape_serial: 1,
        }
    }

    #[test]
    fn the_first_frame_of_a_sink_is_whole_with_sequence_one() {
        let mut s = SinkSet::new();
        let id = s.add(SinkKind::Remote);
        let f = s.frame(10, 100, 50, &[[0, 0, 4, 4]], cur(0));
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].sink, f[0].sequence, f[0].full), (id, 1, true));
        assert_eq!(f[0].damage, vec![[0, 0, 100, 50]]);
        assert_eq!(f[0].timestamp_ns, 10);
    }

    #[test]
    fn later_frames_carry_only_the_damage_and_count_up() {
        let mut s = SinkSet::new();
        s.add(SinkKind::Recording);
        s.frame(1, 100, 50, &[], cur(0));
        let f = s.frame(2, 100, 50, &[[10, 10, 5, 5]], cur(0));
        assert_eq!(f[0].sequence, 2);
        assert!(!f[0].full);
        assert_eq!(f[0].damage, vec![[10, 10, 5, 5]]);
    }

    #[test]
    fn a_frame_with_nothing_new_goes_to_nobody() {
        let mut s = SinkSet::new();
        s.add(SinkKind::Remote);
        s.add(SinkKind::Display);
        s.frame(1, 100, 50, &[], cur(0));
        assert!(s.frame(2, 100, 50, &[], cur(0)).is_empty());
    }

    #[test]
    fn a_moving_cursor_sends_a_frame_with_no_pixel_damage() {
        let mut s = SinkSet::new();
        s.add(SinkKind::Remote);
        s.frame(1, 100, 50, &[], cur(0));
        let f = s.frame(2, 100, 50, &[], cur(7));
        assert_eq!(f.len(), 1);
        assert!(f[0].damage.is_empty() && !f[0].full);
        assert_eq!(f[0].cursor.unwrap().x, 7);
    }

    #[test]
    fn the_display_sink_gets_no_cursor_layer_and_is_not_woken_by_it() {
        let mut s = SinkSet::new();
        s.add(SinkKind::Display);
        let first = s.frame(1, 100, 50, &[], cur(0));
        assert_eq!(first[0].cursor, None);
        assert!(s.frame(2, 100, 50, &[], cur(9)).is_empty());
    }

    #[test]
    fn a_size_change_or_a_keyframe_request_gives_the_whole_frame() {
        let mut s = SinkSet::new();
        let id = s.add(SinkKind::Remote);
        s.frame(1, 100, 50, &[], cur(0));
        let f = s.frame(2, 200, 100, &[[1, 1, 1, 1]], cur(0));
        assert!(f[0].full && f[0].damage == vec![[0, 0, 200, 100]]);
        s.request_keyframe(id);
        let f = s.frame(3, 200, 100, &[], cur(0));
        assert_eq!(f.len(), 1);
        assert!(f[0].full);
    }

    #[test]
    fn each_sink_counts_its_own_sequence_and_a_late_sink_starts_whole() {
        let mut s = SinkSet::new();
        let a = s.add(SinkKind::Remote);
        s.frame(1, 10, 10, &[], cur(0));
        s.frame(2, 10, 10, &[[0, 0, 1, 1]], cur(0));
        let b = s.add(SinkKind::Recording);
        let f = s.frame(3, 10, 10, &[[0, 0, 1, 1]], cur(0));
        let fa = f.iter().find(|m| m.sink == a).unwrap();
        let fb = f.iter().find(|m| m.sink == b).unwrap();
        assert_eq!((fa.sequence, fa.full), (3, false));
        assert_eq!((fb.sequence, fb.full), (1, true));
    }

    #[test]
    fn the_timestamps_never_go_back() {
        let mut s = SinkSet::new();
        s.add(SinkKind::Remote);
        s.frame(100, 10, 10, &[], cur(0));
        let f = s.frame(50, 10, 10, &[[0, 0, 1, 1]], cur(0));
        assert_eq!(f[0].timestamp_ns, 100);
    }

    #[test]
    fn damage_is_clipped_and_empty_rects_dropped() {
        assert_eq!(
            normalize_damage(&[[90, 40, 50, 50], [5, 5, 0, 3], [200, 0, 4, 4]], 100, 50),
            vec![[90, 40, 10, 10]]
        );
    }

    #[test]
    fn too_many_rects_merge_into_their_bounding_box() {
        let rects: Vec<Rect> = (0..20).map(|i| [i * 4, i * 2, 2, 2]).collect();
        assert_eq!(normalize_damage(&rects, 1000, 1000), vec![[0, 0, 78, 40]]);
        assert_eq!(normalize_damage(&rects[..16], 1000, 1000).len(), 16);
    }

    #[test]
    fn a_removed_sink_gets_nothing() {
        let mut s = SinkSet::new();
        let id = s.add(SinkKind::Remote);
        assert!(s.remove(id));
        assert!(!s.remove(id));
        assert!(s.frame(1, 10, 10, &[[0, 0, 1, 1]], cur(0)).is_empty());
        assert!(s.is_empty());
    }
}
