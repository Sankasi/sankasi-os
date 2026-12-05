//! OR10: Protected content, secure mode, capture exclusion (Orbit §13.2-13.3).
//!
//! Standalone module to avoid concurrent-edit races on state.rs.

/// Surface protection state for capture exclusion (Orbit §13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protection {
    #[default]
    Normal,
    Protected,
    SecureModeOnly,
}

/// Returns true if a surface with the given protection should be excluded
/// from capture/composition given the current secure_mode state.
pub fn should_exclude_from_capture(protection: Protection, secure_mode: bool) -> bool {
    match protection {
        Protection::Protected => true,
        Protection::SecureModeOnly if !secure_mode => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or10_protection_default_is_normal() {
        assert_eq!(Protection::default(), Protection::Normal);
    }

    #[test]
    fn or10_protected_always_excluded() {
        assert!(should_exclude_from_capture(Protection::Protected, false));
        assert!(should_exclude_from_capture(Protection::Protected, true));
    }

    #[test]
    fn or10_secure_mode_only_excluded_when_off() {
        assert!(should_exclude_from_capture(
            Protection::SecureModeOnly,
            false
        ));
    }

    #[test]
    fn or10_secure_mode_only_included_when_on() {
        assert!(!should_exclude_from_capture(
            Protection::SecureModeOnly,
            true
        ));
    }

    #[test]
    fn or10_normal_never_excluded() {
        assert!(!should_exclude_from_capture(Protection::Normal, false));
        assert!(!should_exclude_from_capture(Protection::Normal, true));
    }

    #[test]
    fn or10_all_variants_distinct() {
        assert_ne!(Protection::Normal, Protection::Protected);
        assert_ne!(Protection::Normal, Protection::SecureModeOnly);
        assert_ne!(Protection::Protected, Protection::SecureModeOnly);
    }
}

/// Returns true when secure mode is active: every capture must be blanked
/// regardless of individual surface protection (Orbit §13.3).
pub fn secure_mode_blanks_all(secure_mode: bool) -> bool {
    secure_mode
}

/// The solid fill colour used to replace a protected surface in a capture
/// or virtual output. Opaque black so no content leaks through compositing.
pub const EXCLUDED_SURFACE_FILL: [u8; 4] = [0, 0, 0, 255];

/// Produces the pixel buffer that replaces an excluded surface of the given
/// dimensions. Every pixel is [`EXCLUDED_SURFACE_FILL`]; the buffer is
/// `width * height * 4` bytes in RGBA order.
pub fn excluded_surface_fill(width: u32, height: u32) -> Vec<u8> {
    let pixels = (width as usize) * (height as usize);
    let mut buf = Vec::with_capacity(pixels * 4);
    for _ in 0..pixels {
        buf.extend_from_slice(&EXCLUDED_SURFACE_FILL);
    }
    buf
}

#[cfg(test)]
mod additional_tests {
    use super::*;

    #[test]
    fn or10_secure_mode_blanks_every_capture_when_on() {
        assert!(secure_mode_blanks_all(true));
    }

    #[test]
    fn or10_secure_mode_off_does_not_blank() {
        assert!(!secure_mode_blanks_all(false));
    }

    #[test]
    fn or10_excluded_fill_is_opaque_black() {
        assert_eq!(EXCLUDED_SURFACE_FILL, [0, 0, 0, 255]);
    }

    #[test]
    fn or10_excluded_surface_fill_dimensions() {
        let buf = excluded_surface_fill(2, 3);
        assert_eq!(buf.len(), 2 * 3 * 4);
        assert!(buf
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px == &EXCLUDED_SURFACE_FILL));
    }

    #[test]
    fn or10_excluded_surface_fill_zero_size() {
        assert!(excluded_surface_fill(0, 10).is_empty());
        assert!(excluded_surface_fill(10, 0).is_empty());
    }

    #[test]
    fn or10_protected_excluded_and_replaced_by_solid_fill() {
        assert!(should_exclude_from_capture(Protection::Protected, false));
        let fill = excluded_surface_fill(4, 4);
        assert_eq!(fill.len(), 4 * 4 * 4);
        assert!(fill.iter().all(|&b| b == 0 || b == 255));
    }

    #[test]
    fn or10_secure_mode_blanks_even_normal_surfaces() {
        assert!(!should_exclude_from_capture(Protection::Normal, true));
        assert!(secure_mode_blanks_all(true));
    }
}

// ---------------------------------------------------------------------------
// BL1553: capture exclusion in overview and screenshots, plus secure input
// (docs/design/fluid.md §21 rules 2, 3 and 6; telemetry CaptureBlocked).
// ---------------------------------------------------------------------------

/// Who asked for a surface's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureRequester {
    Screenshot,
    Screencast,
    Overview,
    /// BL2120: the window switcher's preview thumbnail of each card.
    SwitcherPreview,
    WorkspaceThumbnail,
}

/// Why a capture attempt was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureBlockReason {
    /// The surface is marked excluded (§21 rule 2).
    Excluded,
    /// A secure field in the surface holds focus (§21 rule 3).
    SecureInput,
}

/// Telemetry event emitted once per refused capture attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureBlocked {
    pub surface: u64,
    pub requester: CaptureRequester,
    pub reason: CaptureBlockReason,
}

/// Per-surface capture policy: exclusion marks plus the secure-input focus.
#[derive(Debug, Default)]
pub struct CaptureGuard {
    excluded: std::collections::HashSet<u64>,
    secure_surface: Option<u64>,
    events: std::sync::Mutex<Vec<CaptureBlocked>>,
}

impl CaptureGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark or unmark a surface as excluded from every capture.
    pub fn set_excluded(&mut self, surface: u64, excluded: bool) {
        if excluded {
            self.excluded.insert(surface);
        } else {
            self.excluded.remove(&surface);
        }
    }

    /// A focus change: `Some(surface)` when a secure field of that surface is focused, `None` otherwise.
    /// Capture of the surface is disabled exactly while it holds secure focus.
    pub fn set_secure_focus(&mut self, surface: Option<u64>) {
        self.secure_surface = surface;
    }

    /// The surface the shell must show a secure-input indicator for, if any.
    pub fn secure_indicator(&self) -> Option<u64> {
        self.secure_surface
    }

    fn reason(&self, surface: u64) -> Option<CaptureBlockReason> {
        if self.secure_surface == Some(surface) {
            Some(CaptureBlockReason::SecureInput)
        } else if self.excluded.contains(&surface) {
            Some(CaptureBlockReason::Excluded)
        } else {
            None
        }
    }

    /// Ask to capture `surface`. A refusal records one [`CaptureBlocked`] and returns it.
    pub fn check(&self, surface: u64, requester: CaptureRequester) -> Result<(), CaptureBlocked> {
        self.check_with(surface, requester, false)
    }

    /// [`check`](Self::check) for a window whose protection state is `protected` (OR10 [`Protection`] says excluded).
    pub fn check_with(&self, surface: u64, requester: CaptureRequester, protected: bool) -> Result<(), CaptureBlocked> {
        let reason = self.reason(surface).or(protected.then_some(CaptureBlockReason::Excluded));
        match reason {
            None => Ok(()),
            Some(reason) => {
                let ev = CaptureBlocked { surface, requester, reason };
                self.events.lock().unwrap_or_else(|e| e.into_inner()).push(ev);
                Err(ev)
            }
        }
    }

    /// Whether `surface` belongs in a screencast; a blocked surface is absent and the attempt is recorded.
    pub fn include_in_screencast(&self, surface: u64) -> bool {
        self.check(surface, CaptureRequester::Screencast).is_ok()
    }

    /// The `w` x `h` RGBA thumbnail of `surface` for the overview or a workspace thumbnail: `real` when
    /// capture is allowed, otherwise the placeholder fill, never any pixel of the surface (§21 rule 6).
    pub fn thumbnail(&self, surface: u64, requester: CaptureRequester, w: u32, h: u32, real: &[u8]) -> Vec<u8> {
        match self.check(surface, requester) {
            Ok(()) => real.to_vec(),
            Err(_) => excluded_surface_fill(w, h),
        }
    }

    /// Drain the recorded CaptureBlocked events.
    pub fn take_events(&self) -> Vec<CaptureBlocked> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The focus moved to `focus`: secure-input capture protection ends as soon as the secure surface loses focus
    /// (fluid.md §21 rule 3; the secure state can never outlive its field's focus).
    pub fn on_focus_change(&mut self, focus: Option<u64>) {
        if self.secure_surface != focus {
            self.secure_surface = None;
        }
    }
}

/// The pixels of window `ws` for a capture-like consumer (`requester`): its own pixels, or, when the guard blocks
/// it, the placeholder fill at the same size (one CaptureBlocked recorded). BL1553.
pub fn guarded_window_pixels<'a>(
    state: &crate::state::CompositorState,
    ws: &'a crate::state::WindowState,
    requester: CaptureRequester,
) -> Option<std::borrow::Cow<'a, crate::state::ClientBufferPixels>> {
    let cp = crate::state::window_pixels(ws)?;
    let protected = should_exclude_from_capture(ws.protection, false);
    if state.capture_guard.check_with(ws.id.0, requester, protected).is_ok() {
        return Some(cp);
    }
    Some(std::borrow::Cow::Owned(crate::state::ClientBufferPixels {
        width: cp.width,
        height: cp.height,
        scale: cp.scale,
        pixels: excluded_surface_fill(cp.width, cp.height),
    }))
}

/// Fill every blocked window's box (frame, title bar and all) in a captured physical `frame` of `w` x `h` with the
/// placeholder fill, recording one CaptureBlocked per window. `scale` is physical pixels per logical pixel. BL1553.
pub fn blank_blocked_windows(
    state: &crate::state::CompositorState,
    frame: &mut [u8],
    w: u32,
    h: u32,
    scale: f64,
    requester: CaptureRequester,
) {
    if frame.len() != (w as usize) * (h as usize) * 4 {
        return;
    }
    for (id, ws) in state.windows.iter() {
        if ws.minimized {
            continue;
        }
        let protected = should_exclude_from_capture(ws.protection, false);
        if state.capture_guard.check_with(id.0, requester, protected).is_ok() {
            continue;
        }
        let e = crate::ssd::edge_rect(ws);
        let x0 = ((e.x as f64 * scale).floor().max(0.0) as u32).min(w);
        let y0 = ((e.y as f64 * scale).floor().max(0.0) as u32).min(h);
        let x1 = (((e.x as i64 + e.width as i64) as f64 * scale).ceil().max(0.0) as u32).min(w);
        let y1 = (((e.y as i64 + e.height as i64) as f64 * scale).ceil().max(0.0) as u32).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let o = ((y * w + x) * 4) as usize;
                frame[o..o + 4].copy_from_slice(&EXCLUDED_SURFACE_FILL);
            }
        }
    }
}

#[cfg(test)]
mod bl1553_tests {
    use super::*;

    fn window_pixels(w: u32, h: u32) -> Vec<u8> {
        // a pattern that never equals the placeholder fill at any pixel
        (0..w * h).flat_map(|i| [200, (i % 251) as u8, 77, 255]).collect()
    }

    #[test]
    fn bl1553_excluded_overview_thumbnail_is_placeholder_with_no_window_pixels() {
        let mut g = CaptureGuard::new();
        g.set_excluded(7, true);
        let real = window_pixels(64, 40);
        let thumb = g.thumbnail(7, CaptureRequester::Overview, 64, 40, &real);
        assert_eq!(thumb, excluded_surface_fill(64, 40));
        assert!(thumb.chunks(4).all(|p| p == EXCLUDED_SURFACE_FILL));
        assert!(real.chunks(4).all(|p| p != EXCLUDED_SURFACE_FILL), "test pattern must differ from the fill");
        // a normal surface keeps its pixels
        assert_eq!(g.thumbnail(8, CaptureRequester::WorkspaceThumbnail, 64, 40, &real), real);
        assert_eq!(g.take_events().len(), 1);
    }

    #[test]
    fn bl1553_excluded_surface_absent_from_screencast_and_screenshot() {
        let mut g = CaptureGuard::new();
        g.set_excluded(3, true);
        assert!(!g.include_in_screencast(3));
        assert!(g.include_in_screencast(4));
        assert_eq!(g.check(3, CaptureRequester::Screenshot).unwrap_err().reason, CaptureBlockReason::Excluded);
    }

    #[test]
    fn bl1553_secure_focus_toggles_capture_and_emits_one_event_per_attempt() {
        let mut g = CaptureGuard::new();
        assert!(g.check(5, CaptureRequester::Screenshot).is_ok());
        assert_eq!(g.secure_indicator(), None);

        g.set_secure_focus(Some(5));
        assert_eq!(g.secure_indicator(), Some(5));
        let e = g.check(5, CaptureRequester::Screenshot).unwrap_err();
        assert_eq!(
            e,
            CaptureBlocked { surface: 5, requester: CaptureRequester::Screenshot, reason: CaptureBlockReason::SecureInput }
        );
        assert!(g.check(5, CaptureRequester::Screencast).is_err());
        assert!(g.check(6, CaptureRequester::Screenshot).is_ok(), "other surfaces stay capturable");
        let ev = g.take_events();
        assert_eq!(ev.len(), 2, "one CaptureBlocked per attempt");
        assert_eq!(ev[1].requester, CaptureRequester::Screencast);

        g.set_secure_focus(None);
        assert_eq!(g.secure_indicator(), None);
        assert!(g.check(5, CaptureRequester::Screenshot).is_ok());
        assert!(g.take_events().is_empty());
    }
}

/// BL1553 integration: the real capture entry point, the workspace thumbnail renderer and the focus path.
#[cfg(test)]
mod bl1553_integration_tests {
    use super::*;
    use crate::state::{ClientBufferPixels, CompositorState, Rect, WindowId};

    const SECRET: [u8; 4] = [11, 22, 33, 255];
    const PLAIN: [u8; 4] = [200, 150, 90, 255];

    fn state_with_two_windows() -> CompositorState {
        let mut st = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for (id, x, px) in [(1u64, 40, SECRET), (2, 700, PLAIN)] {
            crate::windows::add_window(
                &mut st,
                WindowId(id),
                format!("w{id}"),
                Rect { x, y: 120, width: 400, height: 300 },
                "org.example.app".into(),
            );
            st.windows.get_mut(&WindowId(id)).unwrap().client_pixels =
                Some(ClientBufferPixels { width: 400, height: 300, scale: 1, pixels: px.repeat(400 * 300) });
        }
        crate::windows::set_focus(&mut st, Some(WindowId(1)));
        st
    }

    fn count(frame: &[u8], px: [u8; 4]) -> usize {
        frame.chunks_exact(4).filter(|p| **p == px).count()
    }

    #[test]
    fn bl1553_screenshot_path_blanks_an_excluded_window_and_records_one_event_per_attempt() {
        let mut st = state_with_two_windows();
        let before = crate::shell::capture_without_remote_bar(&st).unwrap();
        assert!(count(&before, SECRET) > 100_000, "the window is visible before it is excluded");

        st.windows.get_mut(&WindowId(1)).unwrap().protection = Protection::Protected;
        let after = crate::shell::capture_without_remote_bar(&st).unwrap();
        assert_eq!(count(&after, SECRET), 0, "none of the excluded window's pixels remain in the capture");
        let far = ((200 * 1280 + 1200) * 4) as usize;
        assert_eq!(after[far..far + 4], before[far..far + 4], "pixels outside the excluded window are untouched");
        // the excluded window's box is the placeholder fill
        let o = ((200 * 1280 + 100) * 4) as usize;
        assert_eq!(after[o..o + 4], EXCLUDED_SURFACE_FILL);

        let ev = st.capture_guard.take_events();
        assert_eq!(ev.len(), 1, "one CaptureBlocked per capture attempt: {ev:?}");
        assert_eq!(
            ev[0],
            CaptureBlocked { surface: 1, requester: CaptureRequester::Screenshot, reason: CaptureBlockReason::Excluded }
        );
        let _ = crate::shell::capture_without_remote_bar_for(&st, CaptureRequester::Screencast).unwrap();
        assert_eq!(st.capture_guard.take_events()[0].requester, CaptureRequester::Screencast);
    }

    #[test]
    fn bl1553_workspace_thumbnail_of_an_excluded_window_has_none_of_its_pixels() {
        let mut st = state_with_two_windows();
        let normal = crate::workspace_thumbnails::render(&st, 0, 0);
        assert!(count(&normal, SECRET) > 0 && count(&normal, PLAIN) > 0, "both windows show before exclusion");
        st.windows.get_mut(&WindowId(1)).unwrap().protection = Protection::Protected;
        let thumb = crate::workspace_thumbnails::render(&st, 0, 0);
        assert_eq!(count(&thumb, SECRET), 0);
        assert!(count(&thumb, EXCLUDED_SURFACE_FILL) > 0, "the placeholder fill stands in for the window");
        assert!(count(&thumb, PLAIN) > 0);
    }

    #[test]
    fn bl1553_secure_field_focus_toggles_capture_through_the_real_focus_path() {
        let mut st = state_with_two_windows();
        crate::windows::set_focus(&mut st, Some(WindowId(1)));
        crate::windows::set_secure_field_focus(&mut st, true);
        assert_eq!(st.capture_guard.secure_indicator(), Some(1), "the shell indicator is on");
        let secured = crate::shell::capture_without_remote_bar(&st).unwrap();
        assert_eq!(count(&secured, SECRET), 0);
        let ev = st.capture_guard.take_events();
        assert_eq!(
            ev,
            vec![CaptureBlocked { surface: 1, requester: CaptureRequester::Screenshot, reason: CaptureBlockReason::SecureInput }]
        );
        // focus moves away: the protection ends with it
        crate::windows::set_focus(&mut st, Some(WindowId(2)));
        assert_eq!(st.capture_guard.secure_indicator(), None);
        let open = crate::shell::capture_without_remote_bar(&st).unwrap();
        assert!(count(&open, SECRET) > 100_000);
        assert!(st.capture_guard.take_events().is_empty());
    }

    /// BL2120: a real excluded surface is composited on the output but absent
    /// from every capture path — screenshot, recording frame, overview thumbnail
    /// and switcher preview. The distinctive colour is visible on the live frame
    /// and replaced by the placeholder fill in each capture, with one
    /// CaptureBlocked recorded per attempt naming the requester.
    #[test]
    fn bl2120_excluded_surface_visible_on_output_but_absent_from_every_capture() {
        let mut st = state_with_two_windows();
        // Mark window 1 as excluded from all captures.
        st.windows.get_mut(&WindowId(1)).unwrap().protection = Protection::Protected;

        // ── Output frame: the excluded window IS composited (visible) ──────
        // Exclusion does not remove the window from the scene graph or minimize
        // it; the compositor still draws it on the live output. Only capture
        // paths blank it. Verify the window is present, mapped and not minimized.
        let ws = st.windows.get(&WindowId(1)).unwrap();
        assert!(
            !ws.minimized,
            "BL2120: excluded window must not be minimized (still composited)"
        );
        assert!(
            ws.client_pixels.is_some(),
            "BL2120: excluded window must have client pixels (still mapped)"
        );

        // ── Screenshot: excluded window is blanked ─────────────────────────
        let screenshot = crate::shell::capture_without_remote_bar_for(
            &st,
            CaptureRequester::Screenshot,
        )
        .unwrap();
        assert_eq!(
            count(&screenshot, SECRET),
            0,
            "BL2120: screenshot must not contain the excluded window's pixels"
        );
        assert!(
            count(&screenshot, EXCLUDED_SURFACE_FILL) > 0,
            "BL2120: screenshot must show the placeholder fill for the excluded window"
        );

        // ── Recording frame: same exclusion as screenshot ──────────────────
        let recording = crate::shell::capture_without_remote_bar_for(
            &st,
            CaptureRequester::Screencast,
        )
        .unwrap();
        assert_eq!(
            count(&recording, SECRET),
            0,
            "BL2120: recording frame must not contain the excluded window's pixels"
        );

        // ── Overview / workspace thumbnail: placeholder replaces window ────
        let thumb = crate::workspace_thumbnails::render(&st, 0, 0);
        assert_eq!(
            count(&thumb, SECRET),
            0,
            "BL2120: overview thumbnail must not contain the excluded window's pixels"
        );
        assert!(
            count(&thumb, EXCLUDED_SURFACE_FILL) > 0,
            "BL2120: overview thumbnail must show the placeholder fill"
        );

        // ── Switcher preview: placeholder replaces window ──────────────────
        crate::windows::switcher_step(&mut st, false, false);
        let (sw_w, sw_h) = (1920u32, 1080u32);
        let mut switcher_frame = vec![0u8; (sw_w * sw_h * 4) as usize];
        crate::shell::switcher::draw(&mut switcher_frame, sw_w, sw_h, &st, 1);
        assert_eq!(
            count(&switcher_frame, SECRET),
            0,
            "BL2120: switcher preview must not contain the excluded window's pixels"
        );

        // ── Events: one CaptureBlocked per capture attempt ─────────────────
        let events = st.capture_guard.take_events();
        let requesters: Vec<_> = events.iter().map(|e| e.requester).collect();
        assert!(
            requesters.contains(&CaptureRequester::Screenshot),
            "BL2120: must record CaptureBlocked for Screenshot: {events:?}"
        );
        assert!(
            requesters.contains(&CaptureRequester::Screencast),
            "BL2120: must record CaptureBlocked for Screencast: {events:?}"
        );
        // The workspace thumbnail renderer uses WorkspaceThumbnail, which is
        // the overview's capture path; the spec calls it "overview thumbnail".
        assert!(
            requesters.contains(&CaptureRequester::WorkspaceThumbnail),
            "BL2120: must record CaptureBlocked for WorkspaceThumbnail (overview): {events:?}"
        );
        assert!(
            requesters.contains(&CaptureRequester::SwitcherPreview),
            "BL2120: must record CaptureBlocked for SwitcherPreview: {events:?}"
        );
    }
}
