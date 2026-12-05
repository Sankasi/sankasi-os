//! OR2: transactions and fences, as a pure model. A transaction names the surfaces that must change together (a window and its decoration, a resize across
//! the surfaces of one window). Each member commits a buffer, with the fence that says when its rendering is done (explicit sync, `linux-drm-syncobj`; no fence
//! means the buffer is ready). The compositor applies the transaction all at once, or not at all: it waits until every member has committed and every fence has
//! signalled, so there is never a frame with half of a window changed. Requests that arrive for a surface while a transaction of it is pending are deferred in
//! their order and released when the transaction ends. If a fence does not signal in [`FENCE_TIMEOUT_MS`], or a member does not commit in
//! [`COMMIT_TIMEOUT_MS`], the transaction is abandoned: every member keeps its last good frame, the slow surface is marked unresponsive, and nothing is torn
//! down; a later transaction that applies for that surface clears the mark.
//!
//! The wl_surface, dmabuf and syncobj plumbing is the compositor's; this holds the rules, with time passed in as milliseconds. Carries no titles or content.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How long a fence may stay unsignalled after its commit (default; the reference gives none).
pub const FENCE_TIMEOUT_MS: u64 = 1000;
/// How long a transaction may wait for a member that has not committed.
pub const COMMIT_TIMEOUT_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SurfaceId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FenceId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TxId(pub u64);

/// What happened to a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Every member committed and every fence signalled: swap all of them in this frame. `(surface, commit serial)`, in surface order.
    Apply {
        tx: TxId,
        surfaces: Vec<(SurfaceId, u64)>,
    },
    /// The transaction was abandoned: nothing changes, and `unresponsive` is the surface that held it up.
    Abandon {
        tx: TxId,
        unresponsive: SurfaceId,
        reason: Reason,
    },
    /// Requests deferred behind the transaction, released in the order they came.
    Release {
        surface: SurfaceId,
        requests: Vec<u64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    FenceTimeout,
    CommitTimeout,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnknownTransaction,
    NotAMember,
    /// The surface is already in a pending transaction.
    Busy,
    Empty,
}

struct Commit {
    serial: u64,
    fence: Option<FenceId>,
    at_ms: u64,
}

struct Tx {
    members: BTreeSet<SurfaceId>,
    commits: BTreeMap<SurfaceId, Commit>,
    opened_ms: u64,
}

/// The transactions in flight.
#[derive(Default)]
pub struct Coordinator {
    next: u64,
    txs: BTreeMap<TxId, Tx>,
    signalled: HashSet<FenceId>,
    deferred: HashMap<SurfaceId, Vec<u64>>,
    unresponsive: BTreeSet<SurfaceId>,
}

impl Coordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a transaction over `members`.
    pub fn begin(&mut self, members: &[SurfaceId], now_ms: u64) -> Result<TxId, Error> {
        if members.is_empty() {
            return Err(Error::Empty);
        }
        let set: BTreeSet<SurfaceId> = members.iter().copied().collect();
        if self.txs.values().any(|t| !t.members.is_disjoint(&set)) {
            return Err(Error::Busy);
        }
        self.next += 1;
        let id = TxId(self.next);
        self.txs.insert(
            id,
            Tx {
                members: set,
                commits: BTreeMap::new(),
                opened_ms: now_ms,
            },
        );
        Ok(id)
    }

    /// A member commits `serial`, ready when `fence` signals (`None`: ready now). A second commit of the same member replaces the first.
    pub fn commit(
        &mut self,
        tx: TxId,
        surface: SurfaceId,
        serial: u64,
        fence: Option<FenceId>,
        now_ms: u64,
    ) -> Result<(), Error> {
        let t = self.txs.get_mut(&tx).ok_or(Error::UnknownTransaction)?;
        if !t.members.contains(&surface) {
            return Err(Error::NotAMember);
        }
        t.commits.insert(
            surface,
            Commit {
                serial,
                fence,
                at_ms: now_ms,
            },
        );
        Ok(())
    }

    /// A single surface's commit with a fence is a transaction of one.
    pub fn commit_single(
        &mut self,
        surface: SurfaceId,
        serial: u64,
        fence: Option<FenceId>,
        now_ms: u64,
    ) -> Result<TxId, Error> {
        let tx = self.begin(&[surface], now_ms)?;
        self.commit(tx, surface, serial, fence, now_ms)?;
        Ok(tx)
    }

    /// The fence signalled.
    pub fn fence_signalled(&mut self, fence: FenceId) {
        self.signalled.insert(fence);
    }

    /// Whether a transaction is pending for the surface.
    pub fn is_pending(&self, surface: SurfaceId) -> bool {
        self.txs.values().any(|t| t.members.contains(&surface))
    }

    /// A request for `surface` (an opaque number): deferred while a transaction of it is pending, else `true` (handle it now).
    pub fn request(&mut self, surface: SurfaceId, request: u64) -> bool {
        if self.is_pending(surface) {
            self.deferred.entry(surface).or_default().push(request);
            false
        } else {
            true
        }
    }

    pub fn is_unresponsive(&self, surface: SurfaceId) -> bool {
        self.unresponsive.contains(&surface)
    }

    fn ready(&self, c: &Commit) -> bool {
        c.fence.map(|f| self.signalled.contains(&f)).unwrap_or(true)
    }

    /// Decides every transaction at `now_ms`: applies the complete ones, abandons the ones that timed out.
    pub fn poll(&mut self, now_ms: u64) -> Vec<Event> {
        let mut events = vec![];
        let ids: Vec<TxId> = self.txs.keys().copied().collect();
        for id in ids {
            let t = &self.txs[&id];
            let complete = t.members.iter().all(|m| t.commits.contains_key(m));
            let verdict =
                if complete && t.commits.values().all(|c| self.ready(c)) {
                    Some(Ok(()))
                } else if let Some((s, _)) = t.commits.iter().find(|(_, c)| {
                    !self.ready(c) && now_ms.saturating_sub(c.at_ms) >= FENCE_TIMEOUT_MS
                }) {
                    Some(Err((*s, Reason::FenceTimeout)))
                } else {
                    t.members
                        .iter()
                        .find(|m| !t.commits.contains_key(m))
                        .filter(|_| now_ms.saturating_sub(t.opened_ms) >= COMMIT_TIMEOUT_MS)
                        .map(|s| Err((*s, Reason::CommitTimeout)))
                };
            let Some(verdict) = verdict else { continue };
            let t = self.txs.remove(&id).unwrap();
            match verdict {
                Ok(()) => {
                    let surfaces: Vec<(SurfaceId, u64)> =
                        t.commits.iter().map(|(s, c)| (*s, c.serial)).collect();
                    for (s, _) in &surfaces {
                        self.unresponsive.remove(s);
                    }
                    events.push(Event::Apply { tx: id, surfaces });
                }
                Err((s, reason)) => {
                    self.unresponsive.insert(s);
                    events.push(Event::Abandon {
                        tx: id,
                        unresponsive: s,
                        reason,
                    });
                }
            }
            for m in &t.members {
                if let Some(requests) = self.deferred.remove(m) {
                    events.push(Event::Release {
                        surface: *m,
                        requests,
                    });
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: SurfaceId = SurfaceId(1);
    const B: SurfaceId = SurfaceId(2);
    const C: SurfaceId = SurfaceId(3);

    #[test]
    fn a_transaction_applies_only_when_every_member_has_committed() {
        let mut c = Coordinator::new();
        let tx = c.begin(&[A, B], 0).unwrap();
        c.commit(tx, A, 10, None, 1).unwrap();
        assert!(c.poll(2).is_empty());
        c.commit(tx, B, 20, None, 3).unwrap();
        assert_eq!(
            c.poll(4),
            vec![Event::Apply {
                tx,
                surfaces: vec![(A, 10), (B, 20)]
            }]
        );
        assert!(!c.is_pending(A));
    }

    #[test]
    fn a_fence_holds_the_whole_transaction_until_it_signals() {
        let mut c = Coordinator::new();
        let tx = c.begin(&[A, B], 0).unwrap();
        c.commit(tx, A, 1, Some(FenceId(7)), 0).unwrap();
        c.commit(tx, B, 2, None, 0).unwrap();
        assert!(
            c.poll(10).is_empty(),
            "B is ready but A's fence is not: nothing applies"
        );
        c.fence_signalled(FenceId(7));
        assert!(matches!(c.poll(11).as_slice(), [Event::Apply { .. }]));
    }

    #[test]
    fn an_unsignalled_fence_abandons_the_transaction_and_marks_the_client() {
        let mut c = Coordinator::new();
        let tx = c.begin(&[A, B], 0).unwrap();
        c.commit(tx, A, 1, Some(FenceId(7)), 100).unwrap();
        c.commit(tx, B, 2, None, 100).unwrap();
        assert!(c.poll(100 + FENCE_TIMEOUT_MS - 1).is_empty());
        assert_eq!(
            c.poll(100 + FENCE_TIMEOUT_MS),
            vec![Event::Abandon {
                tx,
                unresponsive: A,
                reason: Reason::FenceTimeout
            }]
        );
        assert!(c.is_unresponsive(A) && !c.is_unresponsive(B));
        assert!(
            !c.is_pending(A) && !c.is_pending(B),
            "no member is left stuck"
        );
    }

    #[test]
    fn a_member_that_never_commits_times_out() {
        let mut c = Coordinator::new();
        let tx = c.begin(&[A, B], 0).unwrap();
        c.commit(tx, A, 1, None, 5).unwrap();
        assert_eq!(
            c.poll(COMMIT_TIMEOUT_MS),
            vec![Event::Abandon {
                tx,
                unresponsive: B,
                reason: Reason::CommitTimeout
            }]
        );
        assert!(c.is_unresponsive(B));
    }

    #[test]
    fn a_later_applied_transaction_clears_the_unresponsive_mark() {
        let mut c = Coordinator::new();
        let tx = c.commit_single(A, 1, Some(FenceId(1)), 0).unwrap();
        c.poll(FENCE_TIMEOUT_MS);
        assert!(c.is_unresponsive(A));
        let _ = tx;
        c.commit_single(A, 2, None, 2000).unwrap();
        c.poll(2001);
        assert!(!c.is_unresponsive(A));
    }

    #[test]
    fn requests_are_deferred_in_order_and_released_when_it_ends() {
        let mut c = Coordinator::new();
        assert!(c.request(A, 1), "no transaction: handled at once");
        let tx = c.begin(&[A, B], 0).unwrap();
        assert!(!c.request(A, 2));
        assert!(!c.request(A, 3));
        assert!(!c.request(B, 9));
        assert!(c.request(C, 4));
        c.commit(tx, A, 1, None, 0).unwrap();
        c.commit(tx, B, 1, None, 0).unwrap();
        let ev = c.poll(1);
        assert_eq!(ev.len(), 3);
        assert!(ev.contains(&Event::Release {
            surface: A,
            requests: vec![2, 3]
        }));
        assert!(ev.contains(&Event::Release {
            surface: B,
            requests: vec![9]
        }));
        assert!(c.request(A, 5));
    }

    #[test]
    fn deferred_requests_are_released_after_an_abandon_too() {
        let mut c = Coordinator::new();
        let tx = c.commit_single(A, 1, Some(FenceId(1)), 0).unwrap();
        assert!(!c.request(A, 8));
        let ev = c.poll(FENCE_TIMEOUT_MS);
        assert!(ev.contains(&Event::Abandon {
            tx,
            unresponsive: A,
            reason: Reason::FenceTimeout
        }));
        assert!(ev.contains(&Event::Release {
            surface: A,
            requests: vec![8]
        }));
    }

    #[test]
    fn a_surface_is_in_one_transaction_at_a_time() {
        let mut c = Coordinator::new();
        c.begin(&[A, B], 0).unwrap();
        assert_eq!(c.begin(&[B, C], 0), Err(Error::Busy));
        assert_eq!(c.begin(&[], 0), Err(Error::Empty));
        assert!(c.begin(&[C], 0).is_ok());
    }

    #[test]
    fn only_members_commit_and_a_recommit_replaces() {
        let mut c = Coordinator::new();
        let tx = c.begin(&[A], 0).unwrap();
        assert_eq!(c.commit(tx, B, 1, None, 0), Err(Error::NotAMember));
        assert_eq!(
            c.commit(TxId(99), A, 1, None, 0),
            Err(Error::UnknownTransaction)
        );
        c.commit(tx, A, 1, Some(FenceId(1)), 0).unwrap();
        c.commit(tx, A, 2, None, 0).unwrap();
        assert_eq!(
            c.poll(1),
            vec![Event::Apply {
                tx,
                surfaces: vec![(A, 2)]
            }]
        );
    }

    #[test]
    fn an_early_signal_counts_and_independent_transactions_do_not_wait_for_each_other() {
        let mut c = Coordinator::new();
        c.fence_signalled(FenceId(5));
        let t1 = c.commit_single(A, 1, Some(FenceId(5)), 0).unwrap();
        let t2 = c.commit_single(B, 1, Some(FenceId(6)), 0).unwrap();
        assert_eq!(
            c.poll(1),
            vec![Event::Apply {
                tx: t1,
                surfaces: vec![(A, 1)]
            }]
        );
        assert!(c.is_pending(B));
        let _ = t2;
    }
}
