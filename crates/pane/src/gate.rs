// SPDX-License-Identifier: Apache-2.0
//! The rules a transaction passes before the compositor looks at any window (docs/design/pane-split.md, step 2): a sequence
//! number that only goes forward, a bounded size, one geometry per window, and the frame tick it was made for. Transactions that
//! pass wait in a bounded queue and come out on a frame tick, oldest first; one made for a tick that has passed is refused as
//! stale. The compositor then validates each against the windows it has and applies it whole or not at all.

use std::collections::{BTreeSet, VecDeque};

use crate::model::WindowId;
use crate::protocol::{Op, Reply, Transaction};

/// The most changes one transaction may carry.
pub const MAX_OPS: usize = 256;
/// The most transactions that may wait for a tick.
pub const MAX_QUEUED: usize = 64;

/// What the gate hands over on a tick.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Due {
    /// Transactions to apply now, oldest first.
    pub apply: Vec<Transaction>,
    /// Refusals to send (stale ones that waited past their tick).
    pub refused: Vec<Reply>,
}

/// The queue in front of the compositor's layout commit.
#[derive(Debug, Default)]
pub struct Gate {
    last_seq: Option<u64>,
    frame: u64,
    queue: VecDeque<Transaction>,
}

fn reject(seq: u64, reason: &str) -> Reply {
    Reply::Rejected {
        seq,
        reason: reason.to_string(),
    }
}

impl Gate {
    pub fn new() -> Self {
        Self::default()
    }

    /// The last tick seen.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// How many transactions wait.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Takes a transaction in. It is refused (and nothing changes) when its sequence number is not past the last accepted one,
    /// when it is empty or has more than [`MAX_OPS`] changes, when it changes one window's geometry twice, when it is made for a
    /// tick that has already passed, or when [`MAX_QUEUED`] are already waiting.
    pub fn submit(&mut self, tx: Transaction) -> Result<(), Reply> {
        if self.last_seq.is_some_and(|last| tx.seq <= last) {
            return Err(reject(tx.seq, "sequence number is not past the last one"));
        }
        if tx.ops.is_empty() {
            return Err(reject(tx.seq, "no changes"));
        }
        if tx.ops.len() > MAX_OPS {
            return Err(reject(tx.seq, "too many changes"));
        }
        let mut seen: BTreeSet<WindowId> = BTreeSet::new();
        for op in &tx.ops {
            if let Op::Geometry { id, .. } = op {
                if !seen.insert(*id) {
                    return Err(reject(tx.seq, "a window's geometry is changed twice"));
                }
            }
        }
        if tx.frame.is_some_and(|f| f < self.frame) {
            return Err(reject(tx.seq, "stale: made for a tick that has passed"));
        }
        if self.queue.len() >= MAX_QUEUED {
            return Err(reject(tx.seq, "the queue is full"));
        }
        self.last_seq = Some(tx.seq);
        self.queue.push_back(tx);
        Ok(())
    }

    /// A frame tick: the transactions made for no tick in particular or for this one come out to be applied, oldest first; one
    /// made for a tick that has passed is refused as stale; one made for a later tick keeps waiting. Ticks only go forward (a
    /// repeated or earlier number is treated as the current one).
    pub fn tick(&mut self, frame: u64) -> Due {
        if frame > self.frame {
            self.frame = frame;
        }
        let mut due = Due::default();
        let mut keep: VecDeque<Transaction> = VecDeque::new();
        while let Some(tx) = self.queue.pop_front() {
            match tx.frame {
                Some(f) if f < self.frame => due
                    .refused
                    .push(reject(tx.seq, "stale: made for a tick that has passed")),
                Some(f) if f > self.frame => keep.push_back(tx),
                _ => due.apply.push(tx),
            }
        }
        self.queue = keep;
        due
    }
}
