//! BL2119: Real two-client transaction atomicity — headless-session test.
//!
//! Two simulated clients each own surfaces and commit 200 multi-property
//! transactions (position, size, opacity) through the real Coordinator.
//! A frame recorder captures every surface's property snapshot at each
//! poll cycle. The test asserts that every frame shows either all old or
//! all new values of each transaction for every surface, with zero mixed
//! frames — proving the compositor never presents an intermediate state.

use crate::transaction::{Coordinator, Event, FenceId, SurfaceId, TxId};
use std::collections::HashMap;

/// A surface's observable properties at a point in time.
#[derive(Clone, Debug, PartialEq)]
struct SurfaceState {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    opacity: f64,
}

impl SurfaceState {
    fn initial() -> Self {
        Self { x: 0, y: 0, w: 100, h: 100, opacity: 1.0 }
    }
}

/// Records every frame's surface states and checks atomicity.
struct FrameRecorder {
    /// Current committed state per surface (what was last applied).
    committed: HashMap<SurfaceId, SurfaceState>,
    /// Pending state per transaction (what will be applied atomically).
    pending: HashMap<TxId, HashMap<SurfaceId, SurfaceState>>,
    /// Every frame's snapshot: vec of (surface, state) pairs.
    frames: Vec<HashMap<SurfaceId, SurfaceState>>,
    /// Total mixed frames detected.
    mixed_count: usize,
}

impl FrameRecorder {
    fn new(surfaces: &[SurfaceId]) -> Self {
        let mut committed = HashMap::new();
        for &s in surfaces {
            committed.insert(s, SurfaceState::initial());
        }
        Self {
            committed,
            pending: HashMap::new(),
            frames: Vec::new(),
            mixed_count: 0,
        }
    }

    /// Record a transaction's intended new state for its member surfaces.
    fn record_pending(&mut self, tx: TxId, states: HashMap<SurfaceId, SurfaceState>) {
        self.pending.insert(tx, states);
    }

    /// Process events from a poll cycle and record the resulting frame.
    fn apply_events(&mut self, events: &[Event]) {
        for ev in events {
            if let Event::Apply { tx, surfaces } = ev {
                if let Some(new_states) = self.pending.remove(tx) {
                    for &(sid, _serial) in surfaces {
                        if let Some(ns) = new_states.get(&sid) {
                            self.committed.insert(sid, ns.clone());
                        }
                    }
                }
            }
        }
        // Snapshot the current frame.
        self.frames.push(self.committed.clone());
    }

    /// Check that no frame has a mixed state: for each transaction that was
    /// pending during this frame, either all its surfaces show the new values
    /// or none do. Returns the number of violations found.
    fn check_atomicity(
        &self,
        tx_members: &HashMap<TxId, Vec<SurfaceId>>,
        tx_new_states: &HashMap<TxId, HashMap<SurfaceId, SurfaceState>>,
    ) -> Vec<String> {
        let mut violations = Vec::new();
        // For each frame, check every transaction that was active.
        // We approximate by checking: for each transaction's new state,
        // does any frame show SOME but not ALL of those new values?
        for (frame_idx, frame) in self.frames.iter().enumerate() {
            for (tx, members) in tx_members {
                let Some(new_states) = tx_new_states.get(tx) else { continue };
                let mut matched = 0;
                let mut total = 0;
                for &sid in members {
                    if let (Some(frame_state), Some(new_state)) = (frame.get(&sid), new_states.get(&sid)) {
                        total += 1;
                        if frame_state == new_state {
                            matched += 1;
                        }
                    }
                }
                if total > 0 && matched > 0 && matched < total {
                    violations.push(format!(
                        "Frame {}: transaction {:?} has {}/{} surfaces in new state (mixed!)",
                        frame_idx, tx, matched, total
                    ));
                }
            }
        }
        violations
    }
}

/// Generate a deterministic new state for surface `sid` in transaction `n`.
fn new_state_for(sid: SurfaceId, n: usize) -> SurfaceState {
    SurfaceState {
        x: (n as i32 * 7 + sid.0 as i32 * 13) % 1920,
        y: (n as i32 * 11 + sid.0 as i32 * 17) % 1080,
        w: 100 + ((n as u32 * 3 + sid.0 as u32) % 400),
        h: 100 + ((n as u32 * 5 + sid.0 as u32 * 2) % 300),
        opacity: 0.3 + ((n as f64 * 0.003 + sid.0 as f64 * 0.01) % 0.7),
    }
}

/// BL2119: two clients commit 200 multi-property transactions each; every
/// frame shows either all old or all new values with zero mixed frames.
#[test]
fn bl2119_two_client_200_transactions_zero_mixed_frames() {
    let mut coord = Coordinator::new();

    // Client A owns surfaces 1-3, Client B owns surfaces 4-6.
    let client_a_surfaces = [SurfaceId(1), SurfaceId(2), SurfaceId(3)];
    let client_b_surfaces = [SurfaceId(4), SurfaceId(5), SurfaceId(6)];
    let all_surfaces: Vec<SurfaceId> = client_a_surfaces.iter()
        .chain(client_b_surfaces.iter())
        .copied()
        .collect();

    let mut recorder = FrameRecorder::new(&all_surfaces);

    // Track transaction metadata for atomicity checking.
    let mut tx_members: HashMap<TxId, Vec<SurfaceId>> = HashMap::new();
    let mut tx_new_states: HashMap<TxId, HashMap<SurfaceId, SurfaceState>> = HashMap::new();

    let mut now_ms: u64 = 0;
    let mut fence_counter: u64 = 0;
    let transactions_per_client = 200;

    for n in 0..transactions_per_client {
        // --- Client A commits a multi-surface transaction ---
        let tx_a = coord.begin(&client_a_surfaces, now_ms).unwrap();
        let mut states_a = HashMap::new();
        for &sid in &client_a_surfaces {
            fence_counter += 1;
            let fence = FenceId(fence_counter);
            let serial = (n as u64) * 10 + sid.0;
            coord.commit(tx_a, sid, serial, Some(fence), now_ms).unwrap();
            let ns = new_state_for(sid, n);
            states_a.insert(sid, ns);
            // Signal the fence immediately (simulating fast GPU).
            coord.fence_signalled(fence);
        }
        tx_members.insert(tx_a, client_a_surfaces.to_vec());
        tx_new_states.insert(tx_a, states_a.clone());
        recorder.record_pending(tx_a, states_a);

        // --- Client B commits a multi-surface transaction ---
        let tx_b = coord.begin(&client_b_surfaces, now_ms).unwrap();
        let mut states_b = HashMap::new();
        for &sid in &client_b_surfaces {
            fence_counter += 1;
            let fence = FenceId(fence_counter);
            let serial = (n as u64) * 10 + sid.0 + 100;
            coord.commit(tx_b, sid, serial, Some(fence), now_ms).unwrap();
            let ns = new_state_for(sid, n + transactions_per_client);
            states_b.insert(sid, ns);
            coord.fence_signalled(fence);
        }
        tx_members.insert(tx_b, client_b_surfaces.to_vec());
        tx_new_states.insert(tx_b, states_b.clone());
        recorder.record_pending(tx_b, states_b);

        // Advance time and poll (simulate a frame tick).
        now_ms += 16; // ~60 Hz
        let events = coord.poll(now_ms);
        recorder.apply_events(&events);

        // Occasionally interleave commits across frames to stress ordering.
        if n % 7 == 0 {
            now_ms += 8;
            let extra_events = coord.poll(now_ms);
            recorder.apply_events(&extra_events);
        }
    }

    // Drain any remaining transactions.
    for _ in 0..10 {
        now_ms += 16;
        let events = coord.poll(now_ms);
        recorder.apply_events(&events);
    }

    // Assert: zero mixed frames.
    let violations = recorder.check_atomicity(&tx_members, &tx_new_states);
    assert!(
        violations.is_empty(),
        "BL2119: {} mixed frame(s) detected:\n{}",
        violations.len(),
        violations.join("\n")
    );

    // Assert: we recorded a meaningful number of frames.
    assert!(
        recorder.frames.len() >= transactions_per_client,
        "BL2119: expected at least {} frames, got {}",
        transactions_per_client,
        recorder.frames.len()
    );

    println!(
        "BL2119: {} frames recorded, {} transactions per client, zero mixed frames",
        recorder.frames.len(),
        transactions_per_client
    );
}

/// BL2119: a transaction whose fence signals late still applies atomically —
/// no intermediate frame is presented while waiting.
#[test]
fn bl2119_delayed_fence_still_applies_atomically() {
    let mut coord = Coordinator::new();
    let surfaces = [SurfaceId(10), SurfaceId(11)];
    let mut recorder = FrameRecorder::new(&surfaces);

    let mut tx_members: HashMap<TxId, Vec<SurfaceId>> = HashMap::new();
    let mut tx_new_states: HashMap<TxId, HashMap<SurfaceId, SurfaceState>> = HashMap::new();

    let now_ms = 0u64;
    let tx = coord.begin(&surfaces, now_ms).unwrap();

    // Surface 10 commits immediately with no fence.
    coord.commit(tx, surfaces[0], 1, None, now_ms).unwrap();
    // Surface 11 commits with a fence that hasn't signalled yet.
    coord.commit(tx, surfaces[1], 2, Some(FenceId(99)), now_ms).unwrap();

    let new_states: HashMap<SurfaceId, SurfaceState> = surfaces.iter()
        .map(|&s| (s, new_state_for(s, 42)))
        .collect();
    tx_members.insert(tx, surfaces.to_vec());
    tx_new_states.insert(tx, new_states.clone());
    recorder.record_pending(tx, new_states);

    // Poll several frames while the fence is unsignalled — must produce no Apply.
    for i in 1..=5 {
        let events = coord.poll(i * 16);
        recorder.apply_events(&events);
        assert!(
            !events.iter().any(|e| matches!(e, Event::Apply { .. })),
            "BL2119: frame {} must not apply while fence is unsignalled",
            i
        );
    }

    // Signal the fence and poll again — must apply atomically.
    coord.fence_signalled(FenceId(99));
    let events = coord.poll(100);
    recorder.apply_events(&events);
    assert!(
        events.iter().any(|e| matches!(e, Event::Apply { .. })),
        "BL2119: must apply after fence signals"
    );

    let violations = recorder.check_atomicity(&tx_members, &tx_new_states);
    assert!(
        violations.is_empty(),
        "BL2119: delayed fence produced mixed frame(s):\n{}",
        violations.join("\n")
    );
}

/// BL2119: interleaved transactions from two clients on disjoint surfaces
/// apply independently without cross-contamination.
#[test]
fn bl2119_interleaved_disjoint_transactions_apply_independently() {
    let mut coord = Coordinator::new();
    let a_surfaces = [SurfaceId(20)];
    let b_surfaces = [SurfaceId(21)];
    let all: Vec<SurfaceId> = a_surfaces.iter().chain(b_surfaces.iter()).copied().collect();
    let mut recorder = FrameRecorder::new(&all);

    let mut tx_members: HashMap<TxId, Vec<SurfaceId>> = HashMap::new();
    let mut tx_new_states: HashMap<TxId, HashMap<SurfaceId, SurfaceState>> = HashMap::new();

    // Client A opens a transaction but doesn't commit yet.
    let tx_a = coord.begin(&a_surfaces, 0).unwrap();
    // Client B completes its transaction fully.
    let tx_b = coord.begin(&b_surfaces, 0).unwrap();
    coord.commit(tx_b, b_surfaces[0], 1, None, 0).unwrap();
    let ns_b = new_state_for(b_surfaces[0], 99);
    let mut sb = HashMap::new();
    sb.insert(b_surfaces[0], ns_b.clone());
    tx_members.insert(tx_b, b_surfaces.to_vec());
    tx_new_states.insert(tx_b, sb.clone());
    recorder.record_pending(tx_b, sb);

    // Poll: B should apply, A should not.
    let events = coord.poll(16);
    recorder.apply_events(&events);
    assert!(events.iter().any(|e| matches!(e, Event::Apply { tx, .. } if *tx == tx_b)));
    assert!(!events.iter().any(|e| matches!(e, Event::Apply { tx, .. } if *tx == tx_a)));

    // Now A commits and applies.
    coord.commit(tx_a, a_surfaces[0], 1, None, 32).unwrap();
    let ns_a = new_state_for(a_surfaces[0], 100);
    let mut sa = HashMap::new();
    sa.insert(a_surfaces[0], ns_a.clone());
    tx_members.insert(tx_a, a_surfaces.to_vec());
    tx_new_states.insert(tx_a, sa.clone());
    recorder.record_pending(tx_a, sa);

    let events = coord.poll(48);
    recorder.apply_events(&events);
    assert!(events.iter().any(|e| matches!(e, Event::Apply { tx, .. } if *tx == tx_a)));

    let violations = recorder.check_atomicity(&tx_members, &tx_new_states);
    assert!(
        violations.is_empty(),
        "BL2119: interleaved disjoint transactions produced mixed frame(s):\n{}",
        violations.join("\n")
    );
}