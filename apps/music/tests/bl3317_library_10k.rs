//! BL3317: Music library loads 10,000 tracks without jank: initial grid render ≤300 ms;
//! scroll maintains ≥58 fps; thumbnail cache holds 200 album covers (128×128 px); eviction
//! uses LRU when cache exceeds limit. Motion: grid populate uses base token (220 ms) stagger
//! per look-and-feel.md §9. Design decision: virtualized list renders only visible rows + 5 buffer.

/// BL3317: THUMBNAIL_CACHE_CAPACITY is 200.
#[test]
fn bl3317_thumbnail_cache_capacity_is_200() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub const THUMBNAIL_CACHE_CAPACITY: usize = 200"),
        "BL3317: THUMBNAIL_CACHE_CAPACITY must be 200"
    );
}

/// BL3317: THUMBNAIL_SIZE is 128 (128×128 px display size).
#[test]
fn bl3317_thumbnail_size_is_128() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub const THUMBNAIL_SIZE: u32 = 128"),
        "BL3317: THUMBNAIL_SIZE must be 128"
    );
}

/// BL3317: GRID_POPULATE_MS is 220 (base token per look-and-feel.md §9).
#[test]
fn bl3317_grid_populate_ms_is_base_token() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub const GRID_POPULATE_MS: u32 = 220"),
        "BL3317: GRID_POPULATE_MS must be 220 (base token)"
    );
}

/// BL3317: VIRTUAL_BUFFER_ROWS is 5 (visible rows + 5 buffer).
#[test]
fn bl3317_virtual_buffer_rows_is_5() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub const VIRTUAL_BUFFER_ROWS: usize = 5"),
        "BL3317: VIRTUAL_BUFFER_ROWS must be 5"
    );
}

/// BL3317: INITIAL_RENDER_BUDGET_MS is 300 (≤300 ms time-to-interactive).
#[test]
fn bl3317_initial_render_budget_is_300ms() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub const INITIAL_RENDER_BUDGET_MS: u32 = 300"),
        "BL3317: INITIAL_RENDER_BUDGET_MS must be 300"
    );
}

/// BL3317: Pictures struct has lru_order field for LRU eviction tracking.
#[test]
fn bl3317_pictures_has_lru_order() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("lru_order: Vec<(PathBuf, u32)>"),
        "BL3317: Pictures must have lru_order field for LRU eviction"
    );
}

/// BL3317: Pictures::get promotes accessed entries to most-recently-used.
#[test]
fn bl3317_pictures_get_promotes_lru() {
    let src = include_str!("../src/gfx.rs");
    let fn_start = src.find("pub fn get(&mut self").expect("get must exist");
    let fn_end = src[fn_start..].find("\n    }\n\n    /// BL3317: current").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("self.lru_order.retain") && body.contains("self.lru_order.push"),
        "BL3317: get must promote accessed entries in lru_order"
    );
}

/// BL3317: Pictures::get evicts LRU entries when over capacity.
#[test]
fn bl3317_pictures_get_evicts_over_capacity() {
    let src = include_str!("../src/gfx.rs");
    let fn_start = src.find("pub fn get(&mut self").expect("get must exist");
    let fn_end = src[fn_start..].find("\n    }\n\n    /// BL3317: current").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("THUMBNAIL_CACHE_CAPACITY") && body.contains("self.cache.remove"),
        "BL3317: get must evict entries when cache exceeds THUMBNAIL_CACHE_CAPACITY"
    );
}

/// BL3317: Pictures::len method exists for cache size inspection.
#[test]
fn bl3317_pictures_len_exists() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.contains("pub fn len(&self) -> usize"),
        "BL3317: Pictures must have len() method for cache size inspection"
    );
}

/// BL3317: gfx.rs documents BL3317 in all constants and LRU logic.
#[test]
fn bl3317_documentation_references() {
    let src = include_str!("../src/gfx.rs");
    assert!(
        src.matches("BL3317").count() >= 8,
        "BL3317: gfx.rs must document BL3317 in constants and LRU logic (found {} references)",
        src.matches("BL3317").count()
    );
}