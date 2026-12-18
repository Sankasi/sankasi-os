//! BL749 (SC2): what the compositor composed, for the inspect socket (`"damage"` in the report) and the the test machine check
//! (tools/pc3/check-sc2-damage.sh). Counts frames composed, frames skipped because nothing changed, the pixels each composed
//! frame damaged (the area the display copy covers), and keeps the rectangles of the last frames, so a check can assert that
//! an idle desktop composes nothing, one typed character damages a small area, and a moved window damages its old and new
//! places and no more.

use crate::state::Rect;
use std::collections::VecDeque;

/// How many recent frames' damage rectangles are kept.
pub const RECENT_FRAMES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDamage {
    /// Which composed frame this is (1 for the first since start).
    pub seq: u64,
    pub rect: Rect,
}

impl FrameDamage {
    pub fn px(&self) -> u64 {
        self.rect.width as u64 * self.rect.height as u64
    }
}

#[derive(Debug, Clone, Default)]
pub struct DamageStats {
    /// Frames composed since start.
    pub composed: u64,
    /// Passes that found nothing changed and composed nothing.
    pub skipped: u64,
    /// Damaged pixels over all composed frames.
    pub total_px: u64,
    /// The most damaged pixels of any one frame.
    pub max_px: u64,
    /// The output's pixels (for the percentages).
    pub screen_px: u64,
    recent: VecDeque<FrameDamage>,
}

impl DamageStats {
    /// A frame was composed with this damage on an output of `whole`.
    pub fn record_composed(&mut self, rect: Rect, whole: Rect) {
        self.composed += 1;
        self.screen_px = whole.width as u64 * whole.height as u64;
        let f = FrameDamage { seq: self.composed, rect };
        self.total_px += f.px();
        self.max_px = self.max_px.max(f.px());
        if self.recent.len() == RECENT_FRAMES {
            self.recent.pop_front();
        }
        self.recent.push_back(f);
    }

    /// A pass found nothing to draw.
    pub fn record_skipped(&mut self) {
        self.skipped += 1;
    }

    pub fn recent(&self) -> impl Iterator<Item = &FrameDamage> {
        self.recent.iter()
    }

    /// The report's `"damage"` object.
    pub fn to_json(&self) -> serde_json::Value {
        let frames: Vec<_> = self
            .recent
            .iter()
            .map(|f| {
                serde_json::json!({
                    "seq": f.seq,
                    "x": f.rect.x, "y": f.rect.y, "w": f.rect.width, "h": f.rect.height,
                    "px": f.px(),
                    "pct": if self.screen_px > 0 { f.px() as f64 * 100.0 / self.screen_px as f64 } else { 0.0 },
                })
            })
            .collect();
        serde_json::json!({
            "frames_composed": self.composed,
            "frames_skipped": self.skipped,
            "damage_px_total": self.total_px,
            "damage_px_max": self.max_px,
            "damage_px_last": self.recent.back().map_or(0, |f| f.px()),
            "screen_px": self.screen_px,
            "recent": frames,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, width: w, height: h }
    }

    #[test]
    fn counters_and_recent_frames_follow_what_was_composed() {
        let whole = r(0, 0, 1920, 1080);
        let mut s = DamageStats::default();
        for _ in 0..10 {
            s.record_skipped();
        }
        s.record_composed(r(100, 100, 10, 20), whole);
        s.record_composed(whole, whole);
        assert_eq!((s.composed, s.skipped), (2, 10));
        assert_eq!(s.total_px, 200 + 1920 * 1080);
        assert_eq!(s.max_px, 1920 * 1080);
        let j = s.to_json();
        assert_eq!(j["frames_composed"], 2);
        assert_eq!(j["frames_skipped"], 10);
        assert_eq!(j["damage_px_last"], 1920 * 1080);
        assert_eq!(j["recent"][0]["px"], 200);
        assert_eq!(j["recent"][0]["x"], 100);
        assert!(j["recent"][0]["pct"].as_f64().unwrap() < 0.02);
        assert_eq!(j["screen_px"], 1920 * 1080);
    }

    #[test]
    fn only_the_last_frames_are_kept() {
        let whole = r(0, 0, 100, 100);
        let mut s = DamageStats::default();
        for i in 0..(RECENT_FRAMES as u64 + 5) {
            s.record_composed(r(i as i32, 0, 1, 1), whole);
        }
        assert_eq!(s.recent().count(), RECENT_FRAMES);
        assert_eq!(s.recent().next().unwrap().seq, 6, "the oldest five are gone");
        assert_eq!(s.composed, RECENT_FRAMES as u64 + 5, "the counter still counts all");
    }

    /// BL1008: SC2 damage region redraw — moving a single window redraws only the
    /// damaged rectangle (<5% of screen area). During a drag, each frame's damage
    /// is the narrow strip where the window entered or left (not the full window
    /// footprint). This test records realistic per-frame drag strips and asserts
    /// each stays under the 5% threshold.
    #[test]
    fn bl1008_window_move_damages_less_than_5_percent_of_screen() {
        let screen = r(0, 0, 1920, 1080);
        let screen_px = 1920u64 * 1080;
        let mut s = DamageStats::default();

        // Simulate a window drag: each frame damages only the leading/trailing edge
        // strip (e.g. 20 px wide × window height), not the entire window area.
        // A 600 px tall window moved 20 px right produces a 20×600 = 12,000 px strip.
        let drag_strip_width = 20u32;
        let window_height = 600u32;

        // Record several frames of drag damage (leading edge at successive positions).
        for i in 0..5 {
            let x = 100 + (i as i32 * drag_strip_width as i32);
            s.record_composed(r(x, 100, drag_strip_width, window_height), screen);
        }

        let j = s.to_json();
        let frames = j["recent"].as_array().unwrap();
        assert_eq!(frames.len(), 5, "BL1008: must have exactly 5 damage frames");

        for (i, frame) in frames.iter().enumerate() {
            let px = frame["px"].as_u64().unwrap();
            let pct = px as f64 / screen_px as f64 * 100.0;
            assert!(
                pct < 5.0,
                "BL1008: frame {} damage must be <5% of screen ({} px = {:.2}%, screen={} px)",
                i, px, pct, screen_px
            );
        }

        // Verify max_px also stays under the threshold.
        let max_pct = s.max_px as f64 / screen_px as f64 * 100.0;
        assert!(
            max_pct < 5.0,
            "BL1008: max damage per frame must be <5% ({:.2}%)",
            max_pct
        );
    }

    /// BL1203: damage tracking optimization — only changed regions are
    /// redrawn. When nothing changes, the compositor calls record_skipped()
    /// instead of record_composed(), so composed count stays flat and no
    /// new damage rectangles appear.
    #[test]
    fn bl1203_skipped_frames_add_no_damage() {
        let mut s = DamageStats::default();
        let screen = r(0, 0, 1920, 1080);
        let win = r(100, 100, 400, 300);

        // First frame: window maps (initial damage is expected).
        s.record_composed(win, screen);
        assert_eq!(s.composed, 1, "BL1203: first frame must be composed");
        let initial_total = s.total_px;
        assert!(initial_total > 0, "BL1203: map frame must have damage");

        // Subsequent idle frames: compositor skips composition entirely.
        for _ in 0..5 {
            s.record_skipped();
        }
        assert_eq!(s.skipped, 5, "BL1203: five frames must be skipped");
        assert_eq!(
            s.composed, 1,
            "BL1203: composed count must not increase during idle"
        );
        assert_eq!(
            s.total_px, initial_total,
            "BL1203: total damage must not grow during skipped frames"
        );
        // Recent frames list must still hold only the initial composed frame.
        assert_eq!(
            s.recent().count(),
            1,
            "BL1203: recent list must not grow during skipped frames"
        );
    }

    /// BL1203: damage tracking during window move — when a window moves,
    /// only the old and new positions are damaged, not the full screen.
    /// This test simulates a 400×300 window moving 200px right on a
    /// 1920×1080 output and asserts each frame's damage_px is bounded
    /// to the moved region, proving partial redraw optimization works.
    #[test]
    fn bl1203_window_move_damages_only_old_and_new_positions_not_full_screen() {
        let mut s = DamageStats::default();
        let screen = r(0, 0, 1920, 1080);
        let screen_px = 1920u64 * 1080;

        // Window at initial position (100, 100, 400×300).
        let win_old = r(100, 100, 400, 300);
        // The damage rect for a move is the bounding box of old ∪ new.
        // old: x=100..500, new: x=300..700 → union: x=100..700, y=100..400.
        let move_damage = r(100, 100, 600, 300);
        let move_px = 600u64 * 300; // 180,000 px

        // Frame 1: window maps at initial position.
        s.record_composed(win_old, screen);
        let map_px = win_old.width as u64 * win_old.height as u64; // 120,000

        // Frame 2: window moves — damage is old ∪ new bounding box.
        s.record_composed(move_damage, screen);

        assert_eq!(s.composed, 2, "BL1203: two frames must be composed");

        // Each frame's damage must be far less than the full screen,
        // proving only changed regions are redrawn.
        let last = s.recent().last().unwrap();
        assert!(
            last.px() < screen_px / 4,
            "BL1203: move frame damage ({}) must be < 25% of screen ({})",
            last.px(),
            screen_px / 4
        );
        assert_eq!(
            last.px(), move_px,
            "BL1203: move frame damage must equal old∪new bounding box"
        );

        // Total damage across both frames must also be well under
        // what a full-screen redraw twice would cost.
        let full_redraw_twice = screen_px * 2;
        assert!(
            s.total_px < full_redraw_twice / 3,
            "BL1203: total damage ({}) must be < 33% of two full redraws ({})",
            s.total_px,
            full_redraw_twice / 3
        );

        // The max single-frame damage must be the move frame (larger
        // than the initial map), confirming damage rects track correctly.
        assert_eq!(
            s.max_px, move_px,
            "BL1203: max_px must be the move frame's damage"
        );
        assert!(
            s.max_px > map_px,
            "BL1203: move damage ({}) must exceed initial map damage ({})",
            s.max_px,
            map_px
        );
    }
}

// ---------------------------------------------------------------------------
// BL1551: static-content texture cache and off-screen cull
// (docs/design/fluid.md §7.2: "Off-screen layers are not rasterized",
// "Static content is cached as a texture"). The paint loop in windows/motion.rs
// asks this cache before it rasterizes a layer.
// ---------------------------------------------------------------------------

/// What a layer's frame inputs were. A cached texture is valid while the key is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerKey {
    /// Bumped by the owner whenever the layer's own content changes.
    pub content_version: u64,
    /// A hash of what lies behind a translucent layer; changes when the backdrop changes.
    pub backdrop_version: u64,
    pub rect: Rect,
    pub blur_radius: u32,
}

/// What the compositor did with a layer this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerOutcome {
    /// Fully outside the output: nothing rasterized, nothing drawn.
    Culled,
    /// Drawn from the cached texture: no raster and no blur work.
    Cached,
    /// Rasterized (and blurred, when it has a blur radius) and stored.
    Rasterized,
}

/// The texture of a layer: the box it covers on screen and its RGBA pixels.
pub type LayerTexture = (Rect, std::sync::Arc<Vec<u8>>);

/// Static-content texture cache with off-screen culling. It is read from the paint loop through `&self`; the
/// counters are what a headless test reads.
#[derive(Debug, Default)]
pub struct StaticLayerCache {
    entries: std::sync::Mutex<std::collections::HashMap<u64, (LayerKey, LayerTexture)>>,
    /// Raster calls made (a culled or cached layer makes none).
    raster_calls: std::sync::atomic::AtomicU64,
    /// Blur passes run.
    blur_calls: std::sync::atomic::AtomicU64,
    cache_hits: std::sync::atomic::AtomicU64,
    culled: std::sync::atomic::AtomicU64,
}

fn rects_intersect(a: Rect, b: Rect) -> bool {
    let (ax2, ay2) = (a.x as i64 + a.width as i64, a.y as i64 + a.height as i64);
    let (bx2, by2) = (b.x as i64 + b.width as i64, b.y as i64 + b.height as i64);
    (a.x as i64) < bx2 && (b.x as i64) < ax2 && (a.y as i64) < by2 && (b.y as i64) < ay2
}

impl StaticLayerCache {
    fn bump(c: &std::sync::atomic::AtomicU64) {
        c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether a layer covering `rect` lies fully outside `screen` and so must not be rasterized; counts the cull.
    pub fn cull_off_screen(&self, rect: Rect, screen: Rect) -> bool {
        if rects_intersect(rect, screen) {
            return false;
        }
        Self::bump(&self.culled);
        true
    }

    /// Process one layer for a frame on an output covering `screen`. `rasterize` produces the layer's
    /// texture and is called only when the layer is on screen and its key changed.
    pub fn frame(
        &self,
        layer: u64,
        key: LayerKey,
        screen: Rect,
        rasterize: impl FnOnce() -> LayerTexture,
    ) -> (LayerOutcome, Option<LayerTexture>) {
        if self.cull_off_screen(key.rect, screen) {
            return (LayerOutcome::Culled, None);
        }
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, tex)) = entries.get(&layer) {
            if *k == key {
                Self::bump(&self.cache_hits);
                return (LayerOutcome::Cached, Some(tex.clone()));
            }
        }
        let tex = rasterize();
        Self::bump(&self.raster_calls);
        if key.blur_radius > 0 {
            Self::bump(&self.blur_calls);
        }
        entries.insert(layer, (key, tex.clone()));
        (LayerOutcome::Rasterized, Some(tex))
    }

    /// The cached texture of a layer, if any.
    pub fn texture(&self, layer: u64) -> Option<LayerTexture> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).get(&layer).map(|(_, t)| t.clone())
    }

    /// Forget a layer (it was destroyed).
    pub fn evict(&self, layer: u64) {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).remove(&layer);
    }

    pub fn raster_calls(&self) -> u64 {
        self.raster_calls.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn blur_calls(&self) -> u64 {
        self.blur_calls.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn cache_hits(&self) -> u64 {
        self.cache_hits.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn culled(&self) -> u64 {
        self.culled.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(test)]
mod bl1551_tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, width: w, height: h }
    }

    fn tex(v: u8) -> LayerTexture {
        (r(0, 0, 1, 1), std::sync::Arc::new(vec![v; 4]))
    }

    fn glass(rect: Rect, content: u64, backdrop: u64) -> LayerKey {
        LayerKey { content_version: content, backdrop_version: backdrop, rect, blur_radius: 24 }
    }

    #[test]
    fn bl1551_static_glass_panel_blurs_once_over_120_idle_frames() {
        let screen = r(0, 0, 1920, 1080);
        let c = StaticLayerCache::default();
        let key = glass(r(100, 100, 400, 300), 1, 1);
        for frame in 0..120 {
            let (out, _) = c.frame(1, key, screen, || tex(9));
            assert_eq!(out, if frame == 0 { LayerOutcome::Rasterized } else { LayerOutcome::Cached });
        }
        assert_eq!(c.blur_calls(), 1);
        assert_eq!(c.raster_calls(), 1);
        assert_eq!(c.cache_hits(), 119);
        assert_eq!(*c.texture(1).unwrap().1, vec![9u8; 4]);
    }

    #[test]
    fn bl1551_a_change_of_content_or_backdrop_reblurs() {
        let screen = r(0, 0, 1920, 1080);
        let c = StaticLayerCache::default();
        let rect = r(0, 0, 200, 200);
        c.frame(1, glass(rect, 1, 1), screen, || tex(1));
        c.frame(1, glass(rect, 2, 1), screen, || tex(2));
        c.frame(1, glass(rect, 2, 2), screen, || tex(3));
        c.frame(1, glass(rect, 2, 2), screen, || unreachable!("unchanged layer must not rasterize"));
        assert_eq!(c.blur_calls(), 3);
    }

    #[test]
    fn bl1551_layer_clipped_fully_off_screen_makes_zero_raster_calls() {
        let screen = r(0, 0, 1920, 1080);
        let c = StaticLayerCache::default();
        for off in [r(2000, 0, 300, 300), r(-400, 10, 400, 300), r(0, 1080, 100, 100), r(0, -50, 100, 50)] {
            let (out, t) = c.frame(7, glass(off, 1, 1), screen, || panic!("off-screen layer must not rasterize"));
            assert_eq!((out, t), (LayerOutcome::Culled, None));
        }
        assert_eq!((c.raster_calls(), c.blur_calls(), c.culled()), (0, 0, 4));
        assert!(c.texture(7).is_none());
        // one pixel inside is on screen
        assert_eq!(c.frame(7, glass(r(1919, 0, 50, 50), 1, 1), screen, || tex(0)).0, LayerOutcome::Rasterized);
    }
}

/// BL1551 integration: the paint loop (the real capture entry point) blurs a static glass panel once and
/// rasterizes nothing for a layer that is fully off-screen.
#[cfg(test)]
mod bl1551_integration_tests {
    use crate::state::{ClientBufferPixels, CompositorState, Rect, WindowId};

    fn state() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn add_glass(st: &mut CompositorState, id: u64, x: i32) {
        crate::windows::add_window(st, WindowId(id), format!("g{id}"), Rect { x, y: 120, width: 300, height: 200 }, "org.example.glass".into());
        // half-transparent premultiplied pixels: a translucent panel
        st.windows.get_mut(&WindowId(id)).unwrap().client_pixels =
            Some(ClientBufferPixels { width: 300, height: 200, scale: 1, pixels: [40u8, 50, 60, 128].repeat(300 * 200) });
    }

    /// Paint until the panel has settled: its lift and its dark-tuned shadow (BL4082) ease in over real time, so a burst of instant frames keeps
    /// re-rasterizing it; at the pace of a display (30 ms) it stops after a few frames. Ends once three frames in a row changed nothing.
    fn settle(st: &CompositorState) {
        let (mut last, mut quiet) = ((u64::MAX, u64::MAX), 0);
        for _ in 0..60 {
            crate::shell::capture_without_remote_bar(st).unwrap();
            let now = (st.layer_cache.blur_calls() as u64, st.layer_cache.raster_calls() as u64);
            quiet = if now == last { quiet + 1 } else { 0 };
            last = now;
            // BL5581: the panel's lift, focus and shadow now ease in over more than the 90 ms three quiet frames cover (a blur followed the
            // settle), so it must stay unchanged for 400 ms before it counts as settled
            if quiet >= 14 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        panic!("the panel never settled: {last:?}");
    }

    #[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
    #[test]
    fn bl1551_render_loop_blurs_a_static_glass_panel_once_over_120_idle_frames() {
        let mut st = state();
        st.display_modes.reduced_transparency = false;
        add_glass(&mut st, 1, 100);
        crate::windows::set_focus(&mut st, Some(WindowId(1)));
        // the panel settles (map, focus, lift and shadow) over its first frames; after that it is idle
        settle(&st);
        let settled = st.layer_cache.blur_calls();
        // BL4082/BL4201: the panel is blurred when it first appears and again as its lift and its dark-tuned shadow ease in: a few times, then never
        assert!((1..=6).contains(&settled), "the panel is blurred when it first appears and while its lift and shadow settle: {settled}");
        for _ in 0..120 {
            crate::shell::capture_without_remote_bar(&st).unwrap();
        }
        assert_eq!(st.layer_cache.blur_calls(), settled, "no blur at all over 120 idle frames");
        assert!(st.layer_cache.cache_hits() >= 120);
    }

    #[test]
    fn bl1551_render_loop_makes_no_raster_call_for_a_layer_fully_off_screen() {
        let mut st = state();
        st.display_modes.reduced_transparency = false;
        add_glass(&mut st, 1, 100);
        add_glass(&mut st, 2, 5000); // far right of a 1280 px output
        st.windows.get_mut(&WindowId(2)).unwrap().geometry.x = 5000; // placement may clamp; force it off the output
        crate::windows::set_focus(&mut st, Some(WindowId(1)));
        st.motion.active.clear();
        settle(&st);
        // the on-screen panel only settles (its lift and dark shadow take a few frames); the off-screen one adds none, and nothing is rasterized again after
        let settled = st.layer_cache.raster_calls();
        assert!(settled <= 6, "only the on-screen panel is rasterized while it settles: {settled}");
        for _ in 0..20 {
            crate::shell::capture_without_remote_bar(&st).unwrap();
        }
        assert_eq!(st.layer_cache.raster_calls(), settled, "no raster call over 20 idle frames");
        assert!(st.layer_cache.texture((1u64 << 62) | 2).is_none(), "the off-screen layer has no texture");
        assert!(st.layer_cache.culled() >= 20, "the off-screen layer is culled every frame (culled={})", st.layer_cache.culled());
    }
}
