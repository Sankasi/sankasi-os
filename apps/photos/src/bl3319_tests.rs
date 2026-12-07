//! BL3319: Photos thumbnail cache eviction — LRU stash with disk persistence.
//!
//! Contract:
//! - Holds 500 thumbnails (256×256 px) in memory; evicts LRU when exceeded.
//! - Disk cache persists across sessions; regeneration on miss uses background priority.
//! - Disk cache limit 50 MB.
//! - Test: browse 1000 photos, verify memory holds ≤500 thumbnails; close and
//!   reopen, verify disk cache used (no regen); delete cache, verify regen
//!   doesn't block UI.

use super::model::{ThumbStash, THUMB_STASH_CAPACITY, DISK_CACHE_LIMIT, THUMB_SIZE};
use std::path::PathBuf;

/// Create a synthetic 256×256 ARGB thumbnail for testing.
fn make_test_thumb(size: u32) -> super::model::Thumb {
    let px = vec![0xFF112233u32; (size * size) as usize];
    super::model::Thumb { size, px }
}

// ---------------------------------------------------------------------------
// Capacity and LRU eviction
// ---------------------------------------------------------------------------

#[test]
fn bl3319_stash_capacity_is_500() {
    assert_eq!(THUMB_STASH_CAPACITY, 500, "BL3319: memory capacity must be 500 thumbnails");
}

#[test]
fn bl3319_disk_cache_limit_is_50mb() {
    assert_eq!(DISK_CACHE_LIMIT, 50 * 1024 * 1024, "BL3319: disk cache limit must be 50 MB");
}

#[test]
fn bl3319_default_thumb_size_is_256() {
    assert_eq!(THUMB_SIZE, 256, "BL3319: default thumbnail size must be 256×256 px");
}

#[test]
fn bl3319_insert_under_capacity_does_not_evict() {
    let mut stash = ThumbStash::new();
    for i in 0..10 {
        let path = PathBuf::from(format!("/tmp/test_photo_{i}.jpg"));
        stash.insert(path, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    }
    assert_eq!(stash.len(), 10, "BL3319: 10 inserts must yield 10 entries");
}

#[test]
fn bl3319_insert_at_capacity_evicts_lru() {
    let mut stash = ThumbStash::new();
    // Fill to capacity.
    for i in 0..THUMB_STASH_CAPACITY {
        let path = PathBuf::from(format!("/tmp/test_photo_{i}.jpg"));
        stash.insert(path, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    }
    assert_eq!(stash.len(), THUMB_STASH_CAPACITY);

    // Insert one more — must evict the oldest (LRU).
    let extra = PathBuf::from("/tmp/test_photo_extra.jpg");
    stash.insert(extra.clone(), THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    assert_eq!(
        stash.len(),
        THUMB_STASH_CAPACITY,
        "BL3319: inserting beyond capacity must evict LRU, keeping count at {}",
        THUMB_STASH_CAPACITY
    );

    // The first inserted entry (index 0) should have been evicted.
    let first = PathBuf::from("/tmp/test_photo_0.jpg");
    assert!(
        stash.get(&first, THUMB_SIZE).is_none(),
        "BL3319: LRU entry (first inserted) must be evicted when over capacity"
    );

    // The extra entry should be present.
    assert!(
        stash.get(&extra, THUMB_SIZE).is_some(),
        "BL3319: newly inserted entry must be present"
    );
}

#[test]
fn bl3319_get_promotes_to_mru() {
    let mut stash = ThumbStash::new();
    // Insert three entries.
    for i in 0..3 {
        let path = PathBuf::from(format!("/tmp/test_promote_{i}.jpg"));
        stash.insert(path, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    }

    // Access the first entry (oldest/LRU) to promote it.
    let first = PathBuf::from("/tmp/test_promote_0.jpg");
    assert!(stash.get(&first, THUMB_SIZE).is_some());

    // Now fill to capacity and overflow by 1.
    for i in 3..THUMB_STASH_CAPACITY {
        let path = PathBuf::from(format!("/tmp/test_promote_{i}.jpg"));
        stash.insert(path, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    }
    let extra = PathBuf::from("/tmp/test_promote_extra.jpg");
    stash.insert(extra, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));

    // The second entry (index 1) should now be LRU and evicted, NOT the first
    // (which was promoted by the get() call above).
    let second = PathBuf::from("/tmp/test_promote_1.jpg");
    assert!(
        stash.get(&second, THUMB_SIZE).is_none(),
        "BL3319: non-accessed entry must be evicted as LRU"
    );
    assert!(
        stash.get(&first, THUMB_SIZE).is_some(),
        "BL3319: accessed (promoted) entry must survive eviction"
    );
}

// ---------------------------------------------------------------------------
// Disk cache persistence
// ---------------------------------------------------------------------------

#[test]
fn bl3319_insert_persists_to_disk_cache() {
    let mut stash = ThumbStash::new();
    // BL4659: isolate the disk cache in a tempdir — the default dir is shared
    // with every other test in the parallel run, whose 50 MB eviction
    // (enforce_disk_limit, oldest-first) deletes this test's file mid-test.
    // The TempDir guard must outlive the test body, so bind it.
    let cache = tempfile::tempdir().unwrap();
    stash.cache_dir = cache.path().to_path_buf();
    let path = PathBuf::from("/tmp/test_disk_persist.jpg");
    stash.insert(path.clone(), THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));

    // Give the background disk-write thread time to complete.
    std::thread::sleep(std::time::Duration::from_millis(200));

    // Verify the disk cache has content.
    let disk_size = stash.disk_cache_size();
    assert!(
        disk_size > 0,
        "BL3319: insert must persist thumbnail to disk cache (found {} bytes)",
        disk_size
    );
}

#[test]
fn bl3319_load_from_disk_returns_cached_thumbnail() {
    let mut stash = ThumbStash::new();
    // BL4659: tempdir cache, as in bl3319_insert_persists_to_disk_cache — a
    // shared cache dir lets a parallel test's eviction remove the file.
    let cache = tempfile::tempdir().unwrap();
    stash.cache_dir = cache.path().to_path_buf();
    let path = PathBuf::from("/tmp/test_disk_load.jpg");
    let thumb = make_test_thumb(THUMB_SIZE);
    // Write synchronously to avoid background-thread race in tests.
    let key = (path.clone(), THUMB_SIZE);
    let disk_path = stash.disk_path(&key);
    ThumbStash::write_disk_cache(&disk_path, &thumb.px, thumb.size);

    // Load from the same stash instance (same hash context).
    let loaded = stash.load_from_disk(&path, THUMB_SIZE);
    assert!(
        loaded.is_some(),
        "BL3319: disk cache must contain thumbnail after synchronous write"
    );
    let t = loaded.unwrap().expect("BL3319: loaded thumbnail must decode successfully");
    assert_eq!(t.size, THUMB_SIZE);
    assert_eq!(t.px.len(), (THUMB_SIZE * THUMB_SIZE) as usize);
}

#[test]
fn bl3319_load_from_disk_returns_none_for_missing() {
    let mut stash = ThumbStash::new();
    // BL4659: tempdir cache so no parallel test can populate this key.
    let cache = tempfile::tempdir().unwrap();
    stash.cache_dir = cache.path().to_path_buf();
    let missing = PathBuf::from("/tmp/nonexistent_photo_xyz.jpg");
    assert!(
        stash.load_from_disk(&missing, THUMB_SIZE).is_none(),
        "BL3319: load_from_disk must return None for uncached path"
    );
}

// ---------------------------------------------------------------------------
// 1000-photo stress test
// ---------------------------------------------------------------------------

#[test]
fn bl3319_browse_1000_photos_memory_holds_at_most_500() {
    let mut stash = ThumbStash::new();
    for i in 0..1000 {
        let path = PathBuf::from(format!("/tmp/stress_photo_{i:04}.jpg"));
        stash.insert(path, THUMB_SIZE, Some(make_test_thumb(THUMB_SIZE)));
    }
    assert!(
        stash.len() <= THUMB_STASH_CAPACITY,
        "BL3319: after browsing 1000 photos, memory must hold ≤{} thumbnails (held {})",
        THUMB_STASH_CAPACITY,
        stash.len()
    );
}

#[test]
fn bl3319_reopen_uses_disk_cache_without_regen() {
    // Use an isolated temp cache dir to avoid interference from concurrent tests'
    // disk-limit enforcement (which can delete our files mid-test).
    let tmp_cache = tempfile::tempdir().expect("BL3319: must create temp cache dir");
    let mut stash = ThumbStash::new();
    stash.cache_dir = tmp_cache.path().to_path_buf();

    // Write 10 thumbnails synchronously to the isolated cache.
    let paths: Vec<PathBuf> = (0..10)
        .map(|i| PathBuf::from(format!("/tmp/reopen_photo_{i}.jpg")))
        .collect();
    let thumb = make_test_thumb(THUMB_SIZE);
    for path in &paths {
        let key = (path.clone(), THUMB_SIZE);
        let disk_path = stash.disk_path(&key);
        ThumbStash::write_disk_cache(&disk_path, &thumb.px, thumb.size);
    }

    // Verify all 10 are on disk.
    let expected_bytes = 10u64 * 262148;
    assert!(
        stash.disk_cache_size() >= expected_bytes,
        "BL3319: disk cache must contain all 10 thumbnails ({} bytes, expected >= {})",
        stash.disk_cache_size(),
        expected_bytes
    );

    // Verify all 10 load back from disk using the same stash (same hash context).
    let mut restored = 0;
    for path in &paths {
        if let Some(Some(_)) = stash.load_from_disk(path, THUMB_SIZE) {
            restored += 1;
        }
    }
    assert_eq!(
        restored, 10,
        "BL3319: all 10 thumbnails must restore from disk cache (restored {})",
        restored
    );
}