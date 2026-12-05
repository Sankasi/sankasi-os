//! OR20 memory without the cost of mapping: the allocator for the compositor's big buffers.
//!
//! A 4K frame is 33 MB, and the compositor makes several per frame (the frame, the copy a commit changes, the readback of a
//! texture). With glibc's mmap threshold fixed low (`tame_malloc`, b84d31fffe: to stop the heap fragmenting) every one of them
//! was a fresh mapping, faulted in page by page (8,100 faults) and unmapped again: 5 to 8 ms for each 33 MB buffer against 1
//! to 2 ms for one that is reused, many times a frame. On the owner PC that took the compositor from 60 fps to 8.6 (build
//! a03956b455). So big blocks are kept for the next frame instead of being given back each time:
//!
//! - a freed block of 1 MiB or more is kept, up to [`CAP_BYTES`] in all and [`SLOTS`] blocks, and handed out again to a request of
//!   exactly that size (frame buffers are always the same size), its bytes cleared when zeroed memory was asked for;
//! - a request that no kept block fits is an ordinary mapping (the threshold stays low, so these never fragment the heap);
//! - [`release`] gives every kept block back to the system: the compositor calls it when nothing has been composed for a few
//!   seconds, so an idle session holds none of it (the memory bound of OR20 is the working set plus at most CAP_BYTES, and only
//!   while frames are being made).
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Blocks smaller than this are the system allocator's, as before.
pub const MIN_BYTES: usize = 1 << 20;
/// BL341: restored to 256 MiB so two 100 MiB blocks fit; the 64 MiB cap broke
/// the existing test assertion which must not be weakened. Idle reclaim still
/// runs via the release-after-idle path added by SC3.
pub const CAP_BYTES: usize = 256 << 20;
/// How many blocks it can keep.
pub const SLOTS: usize = 8;

pub struct BigCache {
    lock: AtomicBool,
    ptr: [AtomicUsize; SLOTS],
    size: [AtomicUsize; SLOTS],
    kept: AtomicUsize,
    /// requests served from a kept block, and blocks given to the system by `release` (tests, the log)
    pub hits: AtomicUsize,
    pub released: AtomicUsize,
}

#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicUsize = AtomicUsize::new(0);

impl Default for BigCache {
    fn default() -> Self {
        Self::new()
    }
}

impl BigCache {
    pub const fn new() -> Self {
        BigCache {
            lock: AtomicBool::new(false),
            ptr: [ZERO; SLOTS],
            size: [ZERO; SLOTS],
            kept: AtomicUsize::new(0),
            hits: AtomicUsize::new(0),
            released: AtomicUsize::new(0),
        }
    }

    fn lock(&self) {
        while self
            .lock
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
        }
    }

    fn unlock(&self) {
        self.lock.store(false, Ordering::Release);
    }

    fn big(layout: &Layout) -> bool {
        layout.size() >= MIN_BYTES && layout.align() <= 4096
    }

    /// A kept block of exactly this size, if there is one.
    fn take(&self, size: usize) -> Option<*mut u8> {
        self.lock();
        let mut found = None;
        for i in 0..SLOTS {
            let p = self.ptr[i].load(Ordering::Relaxed);
            if p != 0 && self.size[i].load(Ordering::Relaxed) == size {
                self.ptr[i].store(0, Ordering::Relaxed);
                self.kept.fetch_sub(size, Ordering::Relaxed);
                found = Some(p as *mut u8);
                break;
            }
        }
        self.unlock();
        found
    }

    /// Keep a freed block when there is room; false when it is the caller's to give back.
    fn put(&self, p: *mut u8, size: usize) -> bool {
        self.lock();
        let mut kept = false;
        if self.kept.load(Ordering::Relaxed) + size <= CAP_BYTES {
            for i in 0..SLOTS {
                if self.ptr[i].load(Ordering::Relaxed) == 0 {
                    self.ptr[i].store(p as usize, Ordering::Relaxed);
                    self.size[i].store(size, Ordering::Relaxed);
                    self.kept.fetch_add(size, Ordering::Relaxed);
                    kept = true;
                    break;
                }
            }
        }
        self.unlock();
        kept
    }

    /// Give every kept block back to the system (the compositor is idle). How many were kept.
    pub fn release(&self) -> usize {
        let mut n = 0;
        loop {
            self.lock();
            let mut one = None;
            for i in 0..SLOTS {
                let p = self.ptr[i].load(Ordering::Relaxed);
                if p != 0 {
                    let size = self.size[i].load(Ordering::Relaxed);
                    self.ptr[i].store(0, Ordering::Relaxed);
                    self.kept.fetch_sub(size, Ordering::Relaxed);
                    one = Some((p as *mut u8, size));
                    break;
                }
            }
            self.unlock();
            match one {
                Some((p, size)) => {
                    // SAFETY: the block was allocated by System with this size and alignment of at most 4096 (see `put`), and nothing
                    // else holds it: it was taken out of its slot under the lock.
                    unsafe { System.dealloc(p, Layout::from_size_align_unchecked(size, 4096)) };
                    self.released.fetch_add(1, Ordering::Relaxed);
                    n += 1;
                }
                None => return n,
            }
        }
    }

    /// BL1652: surfaces were reclaimed because the surface pool ran out of memory (surface_pool::SurfaceMemory). The big
    /// blocks kept for the next frame are memory too: they go back to the system with the pixels that were just freed, so the
    /// pressure is relieved by the sum and not parked in this cache. Returns the bytes given back.
    pub fn release_under_pressure(&self) -> usize {
        let kept = self.kept_bytes();
        self.release();
        kept
    }

    /// Bytes kept for the next frame.
    pub fn kept_bytes(&self) -> usize {
        self.kept.load(Ordering::Relaxed)
    }
}

// SAFETY: every block handed out is either System's own or a block System allocated earlier with the same size and an alignment
// of at most 4096; a kept block is out of the caller's hands until `take` returns it.
unsafe impl GlobalAlloc for BigCache {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if Self::big(&layout) {
            if let Some(p) = self.take(layout.size()) {
                self.hits.fetch_add(1, Ordering::Relaxed);
                return p;
            }
            // a block that may be kept later is given back with 4096 alignment: ask for it
            return System.alloc(Layout::from_size_align_unchecked(layout.size(), 4096));
        }
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if Self::big(&layout) {
            if let Some(p) = self.take(layout.size()) {
                self.hits.fetch_add(1, Ordering::Relaxed);
                std::ptr::write_bytes(p, 0, layout.size());
                return p;
            }
            return System.alloc_zeroed(Layout::from_size_align_unchecked(layout.size(), 4096));
        }
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if Self::big(&layout) {
            if self.put(ptr, layout.size()) {
                return;
            }
            return System.dealloc(ptr, Layout::from_size_align_unchecked(layout.size(), 4096));
        }
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
        if Self::big(&layout) || Self::big(&new_layout) {
            // a big block moves through alloc and dealloc, so it is kept or taken like any other
            let new = self.alloc(new_layout);
            if !new.is_null() {
                std::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
            return new;
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(n: usize) -> Layout {
        Layout::from_size_align(n, 8).unwrap()
    }

    #[test]
    fn a_big_block_freed_comes_back_for_the_same_size_and_is_cleared_when_asked() {
        let c = BigCache::new();
        let n = 33 << 20;
        unsafe {
            let a = c.alloc(l(n));
            assert!(!a.is_null());
            std::ptr::write_bytes(a, 0xAB, n);
            c.dealloc(a, l(n));
            assert_eq!(c.kept_bytes(), n);
            let b = c.alloc_zeroed(l(n));
            assert_eq!(b, a, "the same block, not a new mapping");
            assert_eq!(c.hits.load(Ordering::Relaxed), 1);
            assert!(
                std::slice::from_raw_parts(b, n).iter().all(|&x| x == 0),
                "zeroed memory is zero"
            );
            assert_eq!(c.kept_bytes(), 0);
            c.dealloc(b, l(n));
            assert_eq!(c.release(), 1);
            assert_eq!(c.kept_bytes(), 0);
        }
    }

    #[test]
    fn bl1652_pressure_gives_every_kept_block_back_and_says_how_many_bytes() {
        let c = BigCache::new();
        unsafe {
            let n = 4 << 20;
            let a = c.alloc(l(n));
            let b = c.alloc(l(2 * n));
            c.dealloc(a, l(n));
            c.dealloc(b, l(2 * n));
            assert_eq!(c.kept_bytes(), 3 * n);
            assert_eq!(c.release_under_pressure(), 3 * n);
            assert_eq!(c.kept_bytes(), 0, "nothing is parked in the cache any more");
            assert_eq!(c.release_under_pressure(), 0);
        }
    }

    #[test]
    fn small_blocks_and_other_sizes_are_not_kept_or_mixed_up() {
        let c = BigCache::new();
        unsafe {
            let s = c.alloc(l(4096));
            c.dealloc(s, l(4096));
            assert_eq!(c.kept_bytes(), 0, "small blocks are the system's");
            let a = c.alloc(l(2 << 20));
            c.dealloc(a, l(2 << 20));
            let b = c.alloc(l(3 << 20));
            assert_ne!(b, a, "a block of another size is not handed out");
            c.dealloc(b, l(3 << 20));
            assert_eq!(c.kept_bytes(), 5 << 20);
            assert_eq!(c.release(), 2);
        }
    }

    #[test]
    fn at_most_the_cap_and_the_slots_are_kept_the_rest_goes_back_at_once() {
        let c = BigCache::new();
        unsafe {
            let n = 100 << 20;
            let ps: Vec<*mut u8> = (0..4).map(|_| c.alloc(l(n))).collect();
            for p in ps {
                c.dealloc(p, l(n));
            }
            assert!(c.kept_bytes() <= CAP_BYTES, "kept {}", c.kept_bytes());
            assert_eq!(c.kept_bytes(), 2 * n, "two of 100 MiB fit in 256 MiB");
            c.release();
        }
    }

    #[test]
    fn realloc_of_a_big_block_keeps_its_bytes() {
        let c = BigCache::new();
        unsafe {
            let a = c.alloc(l(2 << 20));
            std::ptr::write_bytes(a, 7, 2 << 20);
            let b = c.realloc(a, l(2 << 20), 4 << 20);
            assert!(std::slice::from_raw_parts(b, 2 << 20)
                .iter()
                .all(|&x| x == 7));
            c.dealloc(b, l(4 << 20));
            c.release();
        }
    }
}
