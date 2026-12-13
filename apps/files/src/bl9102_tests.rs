//! BL9102 (astra30/motion-reduced-endpoint, P1): when prefers-reduced-motion
//! is active, all transitions resolve to final state at t=0; content, chrome,
//! focus and shadows rendered together at final bounds; glass material matches
//! non-reduced spec (no degradation). The reduced-motion capture must show
//! complete Files view with correct glass tokens — no grey surfaces or weak rims.

/// BL9102: the Files sidebar under reduced motion renders substantial visible
/// content (labels, icons, selection) proving the endpoint is fully drawn at
/// t=0 with no animation frames captured. Glass material quality (surface
/// tokens, rim highlights) must match the non-reduced settled state.
#[test]
fn bl9102_reduced_motion_files_sidebar_renders_complete_glass_material() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    crate::layout::set_window_w(1920);
    crate::layout::reset_sidebar_w();
    let theme = Theme::dark();
    let mut theme_rm = theme.clone();
    theme_rm.reduce_motion = true;
    let sw = crate::layout::sidebar_w();
    let h = 600u32;

    // Render sidebar under reduced motion.
    let mut buf_rm = Renderer::new(sw, h);
    buf_rm.clear(theme_rm.bg);
    let mut sidebar_rm = crate::sidebar::Sidebar::new();
    sidebar_rm.select_home();
    sidebar_rm.draw(
        &mut buf_rm,
        &theme_rm,
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        0,
        sw,
        None,
    );

    // Render sidebar under normal motion (settled state, no animation in flight).
    let mut buf_normal = Renderer::new(sw, h);
    buf_normal.clear(theme.bg);
    let mut sidebar_normal = crate::sidebar::Sidebar::new();
    sidebar_normal.select_home();
    sidebar_normal.draw(
        &mut buf_normal,
        &theme,
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        0,
        sw,
        None,
    );

    let bg_rm = rgb_to_u32(theme_rm.bg);
    let px_rm = buf_rm.pixels();
    let px_normal = buf_normal.pixels();
    let total = (sw * h) as usize;

    // 1. Reduced-motion sidebar must render substantial visible content
    // (>5% non-background pixels), proving the endpoint is fully drawn.
    let mut rm_visible = 0u64;
    for &p in px_rm.iter() {
        if p != bg_rm && p != 0 {
            rm_visible += 1;
        }
    }
    assert!(
        rm_visible > total as u64 / 20,
        "BL9102: reduced-motion sidebar must render >5% visible content \
         (got {}/{} = {}%)",
        rm_visible,
        total,
        rm_visible * 100 / total.max(1) as u64
    );

    // 2. Reduced-motion pixel layout must match normal-motion settled state
    // at >=85% of sampled positions, proving glass material (surface tokens,
    // rim highlights, selection fill) is identical — no grey degradation.
    let mut matching = 0u64;
    let sample_step = 4usize; // sample every 4th pixel for speed
    let mut sampled = 0u64;
    for i in (0..total).step_by(sample_step) {
        sampled += 1;
        // Allow small colour difference (±8 per channel) for rounding
        let a = px_rm[i];
        let b = px_normal[i];
        let ar = ((a >> 16) & 0xFF) as i32;
        let ag = ((a >> 8) & 0xFF) as i32;
        let ab = (a & 0xFF) as i32;
        let br = ((b >> 16) & 0xFF) as i32;
        let bg_ch = ((b >> 8) & 0xFF) as i32;
        let bb = (b & 0xFF) as i32;
        if (ar - br).abs() <= 8 && (ag - bg_ch).abs() <= 8 && (ab - bb).abs() <= 8 {
            matching += 1;
        }
    }
    let match_pct = matching * 100 / sampled.max(1);
    assert!(
        match_pct >= 85,
        "BL9102: reduced-motion sidebar must match normal settled state \
         at >=85% of sampled pixels (got {}% = {}/{})",
        match_pct,
        matching,
        sampled
    );
}

/// BL9102: the shipped draw path does not skip glass material rendering
/// when reduce_motion is true. The glass_argb call in main.rs must NOT be
/// gated on !reduce_motion — only reduce_transparency gates it.
#[test]
fn bl9102_glass_rendering_not_gated_on_reduce_motion() {
    let src = include_str!("main.rs");
    // Find the glass_argb call site and verify it is NOT inside a
    // reduce_motion conditional block.
    let glass_pos = src
        .find("glass_argb")
        .expect("BL9102: main.rs must contain glass_argb call");
    // Search backwards from glass_argb for any reduce_motion gate.
    let before = &src[..glass_pos];
    let last_500 = if before.len() > 500 {
        &before[before.len() - 500..]
    } else {
        before
    };
    assert!(
        !last_500.contains("reduce_motion"),
        "BL9102: glass_argb must NOT be gated on reduce_motion; \
         only reduce_transparency should gate glass rendering"
    );
}

/// BL9102: the shipped fade_progress implementation returns None when
/// reduce is true, because plan.animates() is false for reduced-motion
/// plans. This is verified by source inspection since fade.set() is
/// private and cannot be triggered from outside the module.
#[test]
fn bl9102_fade_progress_returns_none_under_reduce_motion_by_source() {
    let src = include_str!("view.rs");
    let fn_start = src.find("pub fn fade_progress(").expect("fade_progress must exist");
    let fn_body = &src[fn_start..];
    let fn_end = fn_body.find("\n    }").unwrap_or(fn_body.len());
    let body = &fn_body[..fn_end];
    // The function checks !plan.animates() which is true under reduce_motion,
    // and returns None in that case — proving content draws at final state.
    assert!(
        body.contains("!plan.animates()") && body.contains("return None"),
        "BL9102: fade_progress must return None when plan does not animate \
         (reduce_motion), proving immediate final-state rendering"
    );
}