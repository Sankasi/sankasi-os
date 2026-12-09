//! BL2038: what the launcher does when an app tile is activated. The tile answers at once (it is marked as launching in the next
//! frame), the launcher closes as soon as the launch request is accepted (the request being accepted, not the window appearing), and a
//! refused launch keeps the launcher up with the reason shown, so the person can pick again.
use std::time::Instant;

/// What to do with the launcher once the request has been answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Accepted: close the launcher now.
    Close,
    /// Refused: the launcher stays (or comes back) with the error showing.
    Stay,
}

#[derive(Debug, Default)]
pub struct LaunchFlow {
    tile: Option<usize>,
    error: Option<String>,
    began: Option<Instant>,
}

impl LaunchFlow {
    /// The activation: from this moment the tile (when it is a grid tile) is drawn as launching, and an earlier error is gone.
    pub fn begin(&mut self, tile: Option<usize>, now: Instant) {
        self.tile = tile;
        self.error = None;
        self.began = Some(now);
    }

    /// The service's answer to the request for `name`: accepted closes the launcher; refused clears the tile's launching mark and
    /// says why.
    pub fn resolve(&mut self, name: &str, result: Result<(), String>) -> Step {
        match result {
            Ok(()) => Step::Close,
            Err(reason) => {
                self.tile = None;
                self.error = Some(format!("Couldn't open {name}: {}", short_reason(&reason)));
                Step::Stay
            }
        }
    }

    /// The whole activation through `spawn` (the launch service): begin, ask, resolve.
    pub fn request(&mut self, tile: Option<usize>, name: &str, spawn: &mut dyn FnMut() -> std::io::Result<()>, now: Instant) -> Step {
        self.begin(tile, now);
        let result = spawn().map_err(|e| e.to_string());
        self.resolve(name, result)
    }

    /// The grid tile that is launching (drawn at once, no spring).
    pub fn tile(&self) -> Option<usize> {
        self.tile
    }

    /// The reason the last launch was refused, as the launcher shows it.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// BL4927: a refusal that another surface answers (the App Not Found dialog): the
    /// launching tile clears and no inline error is worded, so the person sees one
    /// response, not two.
    pub fn refuse_quietly(&mut self) {
        self.tile = None;
        self.error = None;
    }

    /// A new opening of the launcher starts clean.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The part of an error a person can use: no `(os error N)`, one line.
pub fn short_reason(reason: &str) -> String {
    let first = reason.lines().next().unwrap_or("").trim();
    let first = match first.rfind(" (os error") {
        Some(i) => first[..i].trim(),
        None => first,
    };
    if first.is_empty() { "the launch request was refused".to_string() } else { first.to_string() }
}

#[cfg(test)]
mod bl4927_tests {
    use super::*;

    #[test]
    fn bl4927_refuse_quietly_clears_the_tile_and_words_no_inline_error() {
        let mut f = LaunchFlow::default();
        let now = Instant::now();
        let step = f.request(Some(2), "Vim", &mut || Err(std::io::Error::other("vim is not installed")), now);
        assert_eq!(step, Step::Stay);
        assert!(f.error().is_some(), "the plain resolve still words the reason");
        // the dialog path: the refusal is recorded, but the inline error is not worded
        f.begin(Some(3), now);
        f.refuse_quietly();
        assert_eq!(f.tile(), None);
        assert!(f.error().is_none(), "BL4927: no inline error when the dialog answers");
    }
}
