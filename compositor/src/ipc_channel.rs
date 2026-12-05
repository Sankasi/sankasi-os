//! BL1867: Bounded IPC channel per docs/design/fluid.md §16.
//!
//! Each client's message channel has a fixed capacity (256 messages). No image
//! data ever crosses it (pixels travel only in shared-memory pools). Overflow
//! disconnects only the offending client.

use std::collections::VecDeque;

/// Maximum number of pending messages per client before overflow disconnect.
pub const CHANNEL_CAPACITY: usize = 256;

/// The error returned when a client exceeds the channel capacity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverflowError {
    /// How many messages were pending when the overflow was detected.
    pub pending: usize,
}

impl std::fmt::Display for OverflowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "BL1867: IPC channel overflow ({} pending, capacity {})",
            self.pending, CHANNEL_CAPACITY
        )
    }
}

impl std::error::Error for OverflowError {}

/// A bounded per-client message queue. Messages are opaque tokens (no image
/// data crosses the channel — pixels travel only in shared-memory pools per
/// fluid.md §16). When the queue reaches [`CHANNEL_CAPACITY`], further sends
/// return [`OverflowError`] and the caller must disconnect the offending client.
#[derive(Debug)]
pub struct BoundedChannel {
    queue: VecDeque<u64>,
    /// Total messages ever enqueued (for diagnostics).
    total_enqueued: u64,
    /// Whether the channel has been closed due to overflow.
    overflowed: bool,
}

impl BoundedChannel {
    /// Create a new bounded channel with the default capacity.
    pub fn new() -> Self {
        Self {
            queue: VecDeque::with_capacity(CHANNEL_CAPACITY),
            total_enqueued: 0,
            overflowed: false,
        }
    }

    /// Enqueue a message. Returns `Err(OverflowError)` if the queue is at
    /// capacity — the caller must disconnect the offending client.
    pub fn send(&mut self, msg: u64) -> Result<(), OverflowError> {
        if self.overflowed {
            return Err(OverflowError {
                pending: self.queue.len(),
            });
        }
        if self.queue.len() >= CHANNEL_CAPACITY {
            self.overflowed = true;
            return Err(OverflowError {
                pending: self.queue.len(),
            });
        }
        self.queue.push_back(msg);
        self.total_enqueued += 1;
        Ok(())
    }

    /// Dequeue the next message, if any.
    pub fn recv(&mut self) -> Option<u64> {
        self.queue.pop_front()
    }

    /// Current number of pending messages. Never exceeds [`CHANNEL_CAPACITY`].
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Whether the channel was closed due to overflow.
    pub fn is_overflowed(&self) -> bool {
        self.overflowed
    }

    /// Total messages ever successfully enqueued.
    pub fn total_enqueued(&self) -> u64 {
        self.total_enqueued
    }
}

impl Default for BoundedChannel {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl1867_queue_never_exceeds_capacity() {
        let mut ch = BoundedChannel::new();
        // Fill to capacity.
        for i in 0..CHANNEL_CAPACITY {
            assert!(ch.send(i as u64).is_ok(), "send {} must succeed", i);
        }
        assert_eq!(ch.len(), CHANNEL_CAPACITY);
        // Next send must fail.
        let err = ch.send(9999).unwrap_err();
        assert_eq!(err.pending, CHANNEL_CAPACITY);
        // Queue length must not have grown beyond capacity.
        assert_eq!(ch.len(), CHANNEL_CAPACITY);
        assert!(ch.is_overflowed());
    }

    #[test]
    fn bl1867_overflow_disconnects_only_offending_client() {
        let mut flood = BoundedChannel::new();
        let mut other = BoundedChannel::new();

        // Flood one channel past capacity.
        for i in 0..CHANNEL_CAPACITY {
            flood.send(i as u64).unwrap();
        }
        assert!(flood.send(9999).is_err(), "flood channel must overflow");

        // Other channel must still work.
        for i in 0..100 {
            assert!(other.send(i as u64).is_ok(), "other channel send {} must succeed", i);
        }
        assert!(!other.is_overflowed());
        assert_eq!(other.len(), 100);
    }

    #[test]
    fn bl1867_recv_frees_capacity_for_new_sends() {
        let mut ch = BoundedChannel::new();
        for i in 0..CHANNEL_CAPACITY {
            ch.send(i as u64).unwrap();
        }
        assert_eq!(ch.len(), CHANNEL_CAPACITY);

        // Drain half.
        for _ in 0..CHANNEL_CAPACITY / 2 {
            ch.recv().unwrap();
        }
        assert_eq!(ch.len(), CHANNEL_CAPACITY / 2);

        // Can send again up to capacity.
        for i in 0..CHANNEL_CAPACITY / 2 {
            ch.send((1000 + i) as u64).unwrap();
        }
        assert_eq!(ch.len(), CHANNEL_CAPACITY);
    }

    #[test]
    fn bl1867_flood_10000_messages_stops_at_capacity() {
        let mut ch = BoundedChannel::new();
        let mut overflow_at = None;
        for i in 0..10000u64 {
            match ch.send(i) {
                Ok(()) => {}
                Err(e) => {
                    overflow_at = Some((i, e));
                    break;
                }
            }
        }
        let (msg_idx, err) = overflow_at.expect("must overflow before 10000 messages");
        assert_eq!(
            msg_idx, CHANNEL_CAPACITY as u64,
            "overflow must happen at exactly message {}",
            CHANNEL_CAPACITY
        );
        assert_eq!(err.pending, CHANNEL_CAPACITY);
        assert_eq!(ch.len(), CHANNEL_CAPACITY);
        assert!(ch.is_overflowed());
        assert_eq!(ch.total_enqueued(), CHANNEL_CAPACITY as u64);
    }

    #[test]
    fn bl1867_no_image_data_in_channel() {
        // The channel carries only u64 tokens, never pixel buffers.
        // This is enforced by the type system: BoundedChannel::send takes u64,
        // not Vec<u8> or any buffer type. Verify the API surface.
        let mut ch = BoundedChannel::new();
        ch.send(42).unwrap();
        assert_eq!(ch.recv(), Some(42));
        // There is no send_bytes, send_buffer, or similar method.
        // The type signature is the contract.
    }

    #[test]
    fn bl1867_overflow_error_names_the_reason() {
        let mut ch = BoundedChannel::new();
        for i in 0..CHANNEL_CAPACITY {
            ch.send(i as u64).unwrap();
        }
        let err = ch.send(0).unwrap_err();
        let msg = format!("{}", err);
        assert!(
            msg.contains("overflow"),
            "error message must name the reason: {}",
            msg
        );
        assert!(
            msg.contains(&CHANNEL_CAPACITY.to_string()),
            "error message must include capacity: {}",
            msg
        );
    }

    #[test]
    fn bl1867_after_overflow_all_sends_fail() {
        let mut ch = BoundedChannel::new();
        for i in 0..CHANNEL_CAPACITY {
            ch.send(i as u64).unwrap();
        }
        ch.send(0).unwrap_err(); // trigger overflow
        assert!(ch.is_overflowed());

        // Even after draining, sends must still fail (channel is permanently closed).
        while ch.recv().is_some() {}
        assert!(ch.is_empty());
        assert!(ch.send(0).is_err(), "post-overflow sends must fail even when empty");
    }

    #[test]
    fn bl1867_two_clients_independent_channels() {
        let mut clients: Vec<BoundedChannel> = (0..5).map(|_| BoundedChannel::new()).collect();

        // Client 0 floods.
        for i in 0..CHANNEL_CAPACITY {
            clients[0].send(i as u64).unwrap();
        }
        assert!(clients[0].send(0).is_err());

        // Clients 1-4 must be unaffected.
        for c in 1..5 {
            for i in 0..50 {
                assert!(
                    clients[c].send(i as u64).is_ok(),
                    "client {} send {} must succeed after client 0 overflow",
                    c,
                    i
                );
            }
            assert!(!clients[c].is_overflowed());
        }
    }
}