//! Undo stack for the Desktop Actions API.
//!
//! Actions that mutate state return an opaque `UndoToken`. The shell keeps
//! an in-memory stack (last 64 entries) and exposes `undo(token)`. Tokens
//! are random strings, not sequential IDs, to prevent enumeration.

use std::collections::VecDeque;

/// Opaque undo token returned by mutating actions.
pub type UndoToken = String;

/// An entry in the undo stack: token + closure-like metadata the caller
/// uses to reverse the action. We store a serialisable descriptor so the
/// stack can be inspected in tests without holding real window handles.
#[derive(Debug, Clone)]
pub struct UndoEntry {
    pub token: UndoToken,
    pub description: String,
}

/// Fixed-capacity undo stack. Oldest entries are evicted when full.
pub struct UndoStack {
    capacity: usize,
    entries: VecDeque<UndoEntry>,
}

impl UndoStack {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
        }
    }

    /// Push a new undo entry. Returns the token the caller should hand back
    /// to the client. Evicts the oldest entry when at capacity.
    pub fn push(&mut self, description: impl Into<String>) -> UndoToken {
        let token = generate_token();
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(UndoEntry {
            token: token.clone(),
            description: description.into(),
        });
        token
    }

    /// Consume a token. Returns the matching entry's description on success,
    /// or an error if the token is unknown / expired.
    pub fn consume(&mut self, token: &str) -> Result<String, crate::DesktopActionsError> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.token == token)
            .ok_or_else(|| crate::DesktopActionsError::UndoExpired(token.to_string()))?;
        // Remove the entry and everything older than it (tokens are one-shot
        // and ordering matters for dependent reversals).
        let entry = self.entries.remove(pos).unwrap();
        // Drain older entries that preceded this one.
        for _ in 0..pos {
            self.entries.pop_front();
        }
        Ok(entry.description)
    }

    /// Number of live undo tokens.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn generate_token() -> UndoToken {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 16] = rng.gen();
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_consume_returns_description() {
        let mut stack = UndoStack::new(8);
        let tok = stack.push("restore window geometry");
        assert_eq!(stack.len(), 1);
        let desc = stack.consume(&tok).unwrap();
        assert_eq!(desc, "restore window geometry");
        assert!(stack.is_empty());
    }

    #[test]
    fn unknown_token_returns_error() {
        let mut stack = UndoStack::new(8);
        let result = stack.consume("nonexistent");
        assert!(result.is_err());
    }

    #[test]
    fn capacity_evicts_oldest() {
        let mut stack = UndoStack::new(3);
        let t1 = stack.push("first");
        let _t2 = stack.push("second");
        let _t3 = stack.push("third");
        assert_eq!(stack.len(), 3);
        let _t4 = stack.push("fourth");
        assert_eq!(stack.len(), 3);
        // t1 was evicted
        assert!(stack.consume(&t1).is_err());
    }

    #[test]
    fn consume_drains_older_entries() {
        let mut stack = UndoStack::new(8);
        let _t1 = stack.push("first");
        let t2 = stack.push("second");
        let _t3 = stack.push("third");
        // Consuming t2 should also remove t1 (older)
        stack.consume(&t2).unwrap();
        assert_eq!(stack.len(), 1); // only t3 remains
    }
}
