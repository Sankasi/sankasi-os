//! BL4159: toast dismiss fade — opacity 1→0 over fast 140 ms standard ease.
//! The toast is fully visible for TOAST_MS, then fades out over FAST_MS (140 ms).
use crate::model::*;
use crate::ui::*;
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

struct H {
    ui: MapsUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
    scale: u32,
}

impl H {
    fn new() -> H {
        let tiles = TileProvider::new(
            Box::new(FixtureSource::default()),
            Box::new(MemoryCache::default()),
            Box::new(FixtureNetwork::default()),
        );
        let mut ui = MapsUi::new(
            tiles,
            Box::new(FixtureSearch::default()),
            Box::new(FixtureRouter),
            Box::new(FixtureOpener::default()),
        );
        ui.tiles.fetch_budget = 10_000;
        // 900x508 at scale 2 per coordinator spec.
        let scale = 2u32;
        let mut h = H {
            ui,
            fonts: Fonts::new(),
            theme: Theme::dark(),
            r: Renderer::new_scaled(900, 508, scale),
            scale,
        };
        h.draw();
        h
    }
    fn draw(&mut self) {
        let (w, hh) = self.r.size();
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, hh));
    }
    fn at(&mut self, ms: f64) {
        self.ui.tick(ms);
        self.draw();
    }
    /// Sample a physical pixel at logical coordinates (x, y).
    fn px_logical(&self, x: i32, y: i32) -> Rgb {
        let sx = x * self.scale as i32;
        let sy = y * self.scale as i32;
        pixel(&self.r, sx, sy)
    }
}

fn near(a: Rgb, b: Rgb, tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

/// During TOAST_MS the toast is fully opaque: its background differs visibly from panel.
#[test]
fn toast_is_fully_visible_during_display_period() {
    let mut h = H::new();
    h.ui.say("Copied");
    h.at(1000.0);
    // Toast vertical center in logical coords: h - MARGIN - 40 + 20 = 508 - 16 - 40 + 20 = 472
    let (lw, lh) = h.r.size();
    let toast_y = lh as i32 - MARGIN - 40 + 20;
    let toast_x = lw as i32 / 2;
    let sampled = h.px_logical(toast_x, toast_y);
    // The toast background must differ from the panel background (elevated is subtle in dark theme).
    let diff = (0..3)
        .map(|i| (sampled[i] as i32 - h.theme.panel[i] as i32).abs())
        .max()
        .unwrap();
    assert!(
        diff > 10,
        "toast background ({sampled:?}) should differ from panel ({:?}) during display period",
        h.theme.panel
    );
}

/// Midway through the 140 ms fade the toast colour is between its display colour and panel.
#[test]
fn toast_fades_midway_through_dismiss_animation() {
    let mut h = H::new();
    h.ui.say("Copied");
    // Capture the fully-opaque toast colour first.
    h.at(1000.0);
    let (lw, lh) = h.r.size();
    let toast_y = lh as i32 - MARGIN - 40 + 20;
    let toast_x = lw as i32 / 2;
    let full = h.px_logical(toast_x, toast_y);

    // TOAST_MS = 3000, FAST_MS = 140. At 3020 ms we are 20 ms into the fade (~14%).
    // Standard ease bezier(0.2,0.8,0.2,1) rises slowly early, so fade_t is still high here.
    h.at(3020.0);
    let mid = h.px_logical(toast_x, toast_y);
    let panel = h.theme.panel;

    // The mid-fade pixel must differ from the full-opacity toast (it's fading toward panel).
    let diff_full = (0..3)
        .map(|i| (mid[i] as i32 - full[i] as i32).abs())
        .max()
        .unwrap();
    assert!(
        diff_full > 4,
        "mid-fade pixel ({mid:?}) should differ from full toast ({full:?})"
    );
    // And it must not yet be identical to panel (fade isn't complete).
    let diff_panel = (0..3)
        .map(|i| (mid[i] as i32 - panel[i] as i32).abs())
        .max()
        .unwrap();
    assert!(
        diff_panel > 4,
        "mid-fade pixel ({mid:?}) should still differ from panel ({panel:?})"
    );
}

/// After TOAST_MS + FAST_MS the toast is gone: the pixel matches the panel background.
#[test]
fn toast_is_gone_after_fade_completes() {
    let mut h = H::new();
    h.ui.say("Copied");
    // Well past TOAST_MS + FAST_MS = 3140 ms.
    h.at(3200.0);
    let (lw, lh) = h.r.size();
    let toast_y = lh as i32 - MARGIN - 40 + 20;
    let toast_x = lw as i32 / 2;
    assert!(
        near(h.px_logical(toast_x, toast_y), h.theme.panel, 8),
        "toast area should match panel background after fade completes"
    );
}

/// animating() returns true during the fade window so the render loop keeps ticking.
#[test]
fn animating_returns_true_during_toast_fade() {
    let mut h = H::new();
    h.ui.say("Copied");
    h.at(3050.0); // 50 ms into the fade
    assert!(h.ui.animating(), "animating() must be true during toast fade");
    h.at(3200.0); // well past fade
    // After fade, no other animation should be active in a fresh UI.
    assert!(!h.ui.animating(), "animating() must be false after toast fade completes");
}