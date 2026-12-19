//! BL10090: the 6-digit pairing code shown on the host.
//!
//! The row says a client pairs "with a 6-digit code shown on the host". The code is the only thing the
//! host checks before it hands out access, so it is a short-lived, single-use secret: it expires, it
//! survives a few wrong guesses and then locks, and once it is spent the host issues a new one. Nothing
//! here touches the network — the host helper compares the code the client sends against this challenge.

/// How long a code stays usable. The owner pairs from another room, so five minutes is generous and
/// still short enough that a code read off a screen cannot be replayed later.
pub const TTL_SECS: i64 = 300;

/// How many wrong guesses a challenge tolerates before it is spent. Brute-forcing 10^6 codes over SSH is
/// not the threat; a code left on a screen while the owner is away is, so the challenge dies quickly.
pub const MAX_ATTEMPTS: u32 = 5;

/// The digits of a code. Kept out of an ambiguous set is not needed here (the owner reads it off a
/// screen and types it), so all ten are used and the code is a uniform 6 digits.
const DIGITS: u8 = 10;

/// A code the host is willing to accept, until it expires or is spent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    code: String,
    issued_at: i64,
    attempts: u32,
    ttl_secs: i64,
}

/// Why a code was not accepted. The client shows the owner a different sentence for each, and the
/// host helper must never collapse them into one "bad code" that hides an expired challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    /// The code does not match and the challenge still has attempts left.
    Mismatch { attempts_left: u32 },
    /// The challenge is older than its TTL. A new `Challenge::new` is needed.
    Expired,
    /// The challenge has been tried too many times, or was already spent.
    Spent,
}

impl Challenge {
    /// A fresh challenge with a random code. `now` is passed in so tests can age a challenge.
    pub fn new(now: i64) -> Self {
        Self::with_ttl(now, TTL_SECS)
    }

    /// A fresh challenge with an explicit TTL.
    pub fn with_ttl(now: i64, ttl_secs: i64) -> Self {
        Self {
            code: random_code(),
            issued_at: now,
            attempts: 0,
            ttl_secs,
        }
    }

    /// A challenge built from a known code. Only the host helper's tests use this; production codes come
    /// from [`random_code`].
    pub fn with_code(now: i64, code: &str, ttl_secs: i64) -> Self {
        Self {
            code: code.to_string(),
            issued_at: now,
            attempts: 0,
            ttl_secs,
        }
    }

    /// The code to show the owner.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Seconds since the code was issued.
    pub fn age(&self, now: i64) -> i64 {
        (now - self.issued_at).max(0)
    }

    /// Whether the challenge is still inside its TTL.
    pub fn is_live(&self, now: i64) -> bool {
        self.age(now) < self.ttl_secs
    }

    /// Check a code the client sent. A wrong guess spends one attempt but does not reveal the code;
    /// an expired or spent challenge is refused without spending anything.
    pub fn verify(&mut self, candidate: &str, now: i64) -> Verdict {
        if !self.is_live(now) {
            return Verdict::Expired;
        }
        if self.attempts >= MAX_ATTEMPTS {
            return Verdict::Spent;
        }
        if constant_time_eq(candidate.as_bytes(), self.code.as_bytes()) {
            // Spent on success: the same code must not pair a second machine.
            self.attempts = MAX_ATTEMPTS;
            return Verdict::Accepted;
        }
        self.attempts += 1;
        if self.attempts >= MAX_ATTEMPTS {
            Verdict::Spent
        } else {
            Verdict::Mismatch {
                attempts_left: MAX_ATTEMPTS - self.attempts,
            }
        }
    }
}

/// A uniformly random 6-digit code, drawn from the system CSPRNG.
///
/// `/dev/urandom` is read directly rather than pulling in a random-number crate: the value only has to be
/// unpredictable, and a dependency here would be compiled into every app that links this crate. If the
/// device cannot be read the code is not guessable by construction, so this fails loudly instead of
/// falling back to the clock.
pub fn random_code() -> String {
    use std::io::Read;
    let mut buf = [0u8; 8];
    match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)) {
        Ok(()) => {}
        Err(_) => panic!("sankasi-pair: /dev/urandom is unreadable; refusing to issue a guessable code"),
    }
    // 48 bits of entropy fold into 6 decimal digits; the modulo bias over 10^6 is under 1e-5 and the
    // code is checked, not stored, so it does not matter.
    let mut value: u64 = 0;
    for byte in buf.iter().take(6) {
        value = value * 256 + u64::from(*byte);
    }
    format!("{:06}", value % (DIGITS as u64).pow(6))
}

/// Compare two byte strings without an early exit on the first differing byte.
///
/// The code is short and secret; a timing leak across SSH is not a realistic attack, but the comparison is
/// three lines and costs nothing.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_code_is_six_digits() {
        for _ in 0..200 {
            let code = random_code();
            assert_eq!(code.len(), 6, "code {code} is not six characters");
            assert!(
                code.chars().all(|c| c.is_ascii_digit()),
                "code {code} has a non-digit"
            );
        }
    }

    #[test]
    fn codes_are_not_all_the_same() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            seen.insert(random_code());
        }
        // 10^6 possibilities; 200 draws colliding entirely would mean the RNG is stuck.
        assert!(seen.len() > 150, "only {} distinct codes in 200 draws", seen.len());
    }

    #[test]
    fn the_right_code_is_accepted() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", TTL_SECS);
        assert_eq!(ch.verify("481902", now), Verdict::Accepted);
    }

    #[test]
    fn a_wrong_code_reports_the_attempts_left() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", TTL_SECS);
        assert_eq!(ch.verify("000000", now), Verdict::Mismatch { attempts_left: 4 });
        assert_eq!(ch.verify("111111", now), Verdict::Mismatch { attempts_left: 3 });
    }

    #[test]
    fn a_code_is_spent_after_five_wrong_guesses() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", TTL_SECS);
        for expected in 1..=4 {
            assert_eq!(
                ch.verify("000000", now),
                Verdict::Mismatch {
                    attempts_left: 5 - expected
                }
            );
        }
        assert_eq!(ch.verify("000000", now), Verdict::Spent);
        // The right code no longer works once the challenge is spent.
        assert_eq!(ch.verify("481902", now), Verdict::Spent);
    }

    #[test]
    fn a_code_pairs_one_machine_only() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", TTL_SECS);
        assert_eq!(ch.verify("481902", now), Verdict::Accepted);
        assert_eq!(ch.verify("481902", now), Verdict::Spent);
    }

    #[test]
    fn a_code_expires() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", 300);
        assert_eq!(ch.verify("481902", now + 299), Verdict::Accepted);

        let mut ch = Challenge::with_code(now, "481902", 300);
        assert_eq!(ch.verify("481902", now + 300), Verdict::Expired);
        assert_eq!(ch.verify("000000", now + 10_000), Verdict::Expired);
    }

    #[test]
    fn age_never_goes_negative_when_the_clock_moves_back() {
        let ch = Challenge::with_code(1_000_000, "481902", 300);
        assert_eq!(ch.age(999_000), 0);
        assert!(ch.is_live(999_000));
    }

    #[test]
    fn a_different_length_code_is_never_accepted() {
        let now = 1_000_000;
        let mut ch = Challenge::with_code(now, "481902", TTL_SECS);
        // A prefix of the real code, and the real code with a character dropped.
        assert_eq!(ch.verify("48190", now), Verdict::Mismatch { attempts_left: 4 });
        assert_eq!(ch.verify("4819022", now), Verdict::Mismatch { attempts_left: 3 });
    }

    #[test]
    fn constant_time_eq_matches_equality() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"", b"a"));
        assert!(constant_time_eq(b"", b""));
    }
}