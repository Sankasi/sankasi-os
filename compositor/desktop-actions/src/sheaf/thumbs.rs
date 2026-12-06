//! Thumbnail priority for an unfurled sheaf (desktop-sheaf.md sections 11 and 11.2): the first four cards ask for
//! their thumbnails at interactive priority, the rest at background priority, and background requests are cancelled on
//! gather. A card whose thumbnail has not arrived keeps showing its kind glyph: nothing animates and nothing is blank.
//!
//! The thumbnail service is behind [`Thumbnailer`]. The desktop client implements it over the Files thumbnail cache
//! (`apps/files` `thumbnail_cache`: `is_valid`, `generate`); this module owns only the priorities and the lifecycle.

use super::folder::{ItemMeta, Kind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Cards at interactive priority.
pub const INTERACTIVE_CARDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Priority {
    Interactive,
    Background,
}

pub type RequestId = u64;

/// The service that makes thumbnails. A request that is cancelled before it ran produces nothing.
pub trait Thumbnailer {
    fn request(&mut self, path: &Path, priority: Priority) -> RequestId;
    fn cancel(&mut self, id: RequestId);
}

/// Decoded thumbnail pixels: `w` x `h`, RGB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbPixels {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

/// What a card shows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardFace {
    /// Its kind glyph: the thumbnail has not arrived (or never will).
    KindGlyph(Kind),
    Thumbnail(ThumbPixels),
}

struct Slot {
    path: PathBuf,
    kind: Kind,
    request: Option<(RequestId, Priority)>,
    pixels: Option<ThumbPixels>,
}

/// The thumbnails of one sheaf's visible cards.
#[derive(Default)]
pub struct CardThumbs {
    slots: Vec<Slot>,
    by_request: HashMap<RequestId, usize>,
}

impl CardThumbs {
    pub fn new() -> Self {
        Self::default()
    }

    /// The sheaf unfurls: ask for every visible card. Card `i` is interactive when `i < 4`, background otherwise.
    /// A card that already holds its thumbnail asks for nothing.
    pub fn unfurl(&mut self, items: &[ItemMeta], th: &mut dyn Thumbnailer) {
        if self.slots.len() != items.len() || self.slots.iter().zip(items).any(|(s, m)| s.path != m.path) {
            self.slots = items.iter().map(|m| Slot { path: m.path.clone(), kind: m.kind, request: None, pixels: None }).collect();
            self.by_request.clear();
        }
        for (i, m) in items.iter().enumerate() {
            let slot = &mut self.slots[i];
            slot.kind = m.kind;
            if slot.pixels.is_some() || slot.request.is_some() {
                continue;
            }
            let p = if i < INTERACTIVE_CARDS { Priority::Interactive } else { Priority::Background };
            let id = th.request(&m.path, p);
            slot.request = Some((id, p));
            self.by_request.insert(id, i);
        }
    }

    /// The sheaf gathers: every background request still outstanding is cancelled. Interactive ones are left to finish.
    pub fn gather(&mut self, th: &mut dyn Thumbnailer) {
        for slot in &mut self.slots {
            if let Some((id, Priority::Background)) = slot.request {
                th.cancel(id);
                self.by_request.remove(&id);
                slot.request = None;
            }
        }
    }

    /// A thumbnail arrived. Unknown (cancelled, stale) requests are ignored. Returns the card it belongs to.
    pub fn deliver(&mut self, id: RequestId, pixels: ThumbPixels) -> Option<usize> {
        let i = self.by_request.remove(&id)?;
        let slot = self.slots.get_mut(i)?;
        slot.request = None;
        slot.pixels = Some(pixels);
        Some(i)
    }

    /// What card `i` shows: the thumbnail once it has arrived, its kind glyph until then.
    pub fn face(&self, i: usize) -> Option<CardFace> {
        let s = self.slots.get(i)?;
        Some(match &s.pixels {
            Some(p) => CardFace::Thumbnail(p.clone()),
            None => CardFace::KindGlyph(s.kind),
        })
    }

    /// Requests in flight, as (card, priority).
    pub fn pending(&self) -> Vec<(usize, Priority)> {
        self.slots.iter().enumerate().filter_map(|(i, s)| s.request.map(|(_, p)| (i, p))).collect()
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;

    /// A thumbnailer that holds every request until the test delivers it.
    #[derive(Default)]
    pub struct DelayedThumbnailer {
        pub next: RequestId,
        pub requests: Vec<(RequestId, PathBuf, Priority)>,
        pub cancelled: Vec<RequestId>,
    }

    impl Thumbnailer for DelayedThumbnailer {
        fn request(&mut self, path: &Path, priority: Priority) -> RequestId {
            self.next += 1;
            self.requests.push((self.next, path.to_path_buf(), priority));
            self.next
        }
        fn cancel(&mut self, id: RequestId) {
            self.cancelled.push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::DelayedThumbnailer;
    use super::*;

    fn items(n: usize) -> Vec<ItemMeta> {
        (0..n)
            .map(|i| ItemMeta { name: format!("f{i}.png"), path: PathBuf::from(format!("/d/f{i}.png")), kind: Kind::Image, modified: None })
            .collect()
    }

    #[test]
    fn bl1655_first_four_cards_are_interactive_the_rest_background() {
        let mut th = DelayedThumbnailer::default();
        let mut c = CardThumbs::new();
        c.unfurl(&items(12), &mut th);
        assert_eq!(th.requests.len(), 12);
        for (i, (_, path, p)) in th.requests.iter().enumerate() {
            assert_eq!(path, &PathBuf::from(format!("/d/f{i}.png")));
            let want = if i < 4 { Priority::Interactive } else { Priority::Background };
            assert_eq!(*p, want, "card {i}");
        }
        // unfurling again does not ask twice
        c.unfurl(&items(12), &mut th);
        assert_eq!(th.requests.len(), 12);
    }

    #[test]
    fn bl1655_gather_cancels_the_background_requests_only() {
        let mut th = DelayedThumbnailer::default();
        let mut c = CardThumbs::new();
        c.unfurl(&items(12), &mut th);
        // card 6 arrives before the gather; it is no longer outstanding
        c.deliver(th.requests[6].0, ThumbPixels { w: 1, h: 1, rgb: vec![1, 2, 3] });
        c.gather(&mut th);
        let mut cancelled = th.cancelled.clone();
        cancelled.sort();
        let want: Vec<RequestId> = (5..=12).filter(|&id| id != 7).collect(); // requests 5..=12 are cards 4..=11, minus card 6 (id 7)
        assert_eq!(cancelled, want, "every outstanding background request, none of the interactive ones");
        assert_eq!(c.pending().iter().map(|&(i, _)| i).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        // a late delivery for a cancelled request is ignored
        assert_eq!(c.deliver(8, ThumbPixels { w: 1, h: 1, rgb: vec![9, 9, 9] }), None);
        assert_eq!(c.face(7), Some(CardFace::KindGlyph(Kind::Image)));
        // unfurling again re-requests the cancelled cards in the background
        c.unfurl(&items(12), &mut th);
        assert_eq!(th.requests.len(), 12 + 7);
        assert!(th.requests[12..].iter().all(|(_, _, p)| *p == Priority::Background));
    }

    #[test]
    fn bl1655_a_card_keeps_its_kind_glyph_until_the_thumbnail_arrives() {
        let mut th = DelayedThumbnailer::default();
        let mut c = CardThumbs::new();
        c.unfurl(&items(6), &mut th);
        let before: Vec<_> = (0..6).map(|i| c.face(i)).collect();
        for _frame in 0..30 {
            assert_eq!((0..6).map(|i| c.face(i)).collect::<Vec<_>>(), before, "no frame-to-frame change while waiting");
        }
        assert!(before.iter().all(|f| *f == Some(CardFace::KindGlyph(Kind::Image))));
        let px = ThumbPixels { w: 2, h: 2, rgb: vec![200; 12] };
        assert_eq!(c.deliver(th.requests[2].0, px.clone()), Some(2));
        assert_eq!(c.face(2), Some(CardFace::Thumbnail(px)));
        assert_eq!(c.face(1), before[1], "the others are untouched");
    }
}
