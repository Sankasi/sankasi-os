/// BL2820: Store offline state shows 128×128 illustration (text_muted glyph),
/// headline "No internet connection" (title3 text_primary), body "Connect to a
/// network to browse and install apps." (body text_secondary), and "Retry"
/// button (accent fill, 36 px height, md radius 10 px). Container vertically
/// centred in content area with 24 px padding.
use crate::state::{ClickAction, StoreState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const WIN_W: u32 = 1200;
const WIN_H: u32 = 800;

fn offline_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    // BL2461: the full-page offline state is for a computer that is offline with no saved catalogue (with one, BL3004 shows the cached
    // content under the offline banner instead)
    s.catalog_status.fetched_at = None;
    s.catalog_status.refresh_error = Some("network unreachable".into());
    assert!(s.offline_no_cache(), "test requires offline with no cached catalogue");
    s
}

fn render_offline(state: &StoreState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(WIN_W, WIN_H);
    buf.clear(theme.bg);
    crate::draw_frame(&mut buf, &theme, &mut font, state);
    buf
}

/// Count non-background pixels in a rectangular region.
fn count_non_bg(pixels: &[u32], w: u32, x0: u32, y0: u32, x1: u32, y1: u32, bg: u32) -> usize {
    let mut count = 0usize;
    for y in y0..y1.min(WIN_H) {
        for x in x0..x1.min(WIN_W) {
            let i = (y * w + x) as usize;
            if pixels[i] != bg {
                count += 1;
            }
        }
    }
    count
}

/// BL2820: 128×128 illustration renders centred above the heading.
/// Icon centred at cx=600, top at cy-120=280, so region [536..664, 280..408].
#[test]
fn bl2820_illustration_renders_128x128() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));

    // 128×128 icon centred at (600, 344): [536..664, 280..408]
    let icon_pixels = count_non_bg(buf.pixels(), WIN_W, 536, 280, 664, 408, bg);
    assert!(
        icon_pixels >= 500,
        "BL2820: 128×128 illustration must render ≥500 non-bg pixels, got {}",
        icon_pixels
    );
}

/// BL2820: headline "No internet connection" renders below the illustration.
#[test]
fn bl2820_heading_no_internet_connection_renders() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));

    // Heading region: centred horizontally, around y=390..420
    let heading_pixels = count_non_bg(buf.pixels(), WIN_W, 300, 385, 900, 420, bg);
    assert!(
        heading_pixels >= 200,
        "BL2820: heading 'No internet connection' must render ≥200 non-bg pixels, got {}",
        heading_pixels
    );
}

/// BL2820: body "Connect to a network to browse and install apps." renders below heading.
#[test]
fn bl2820_body_text_renders() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));

    // Body region: centred horizontally, around y=420..450
    let body_pixels = count_non_bg(buf.pixels(), WIN_W, 200, 415, 1000, 450, bg);
    assert!(
        body_pixels >= 150,
        "BL2820: body text must render ≥150 non-bg pixels, got {}",
        body_pixels
    );
}

/// BL2820: "Retry" button renders below the body text with accent fill.
/// Button is 120×36 px centred at (600, cy+56+18) = (600, 474).
#[test]
fn bl2820_retry_button_renders() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));

    // Button region: centred at cx=600, y=456..492, width 120 → [540..660]
    let btn_pixels = count_non_bg(buf.pixels(), WIN_W, 540, 456, 660, 492, bg);
    assert!(
        btn_pixels >= 200,
        "BL2820: 'Retry' button must render ≥200 non-bg pixels, got {}",
        btn_pixels
    );
}

/// BL2820: clicking the "Retry" button returns OpenNetworkSettings.
#[test]
fn bl2820_click_retry_button_returns_open_network_settings() {
    let mut state = offline_state();
    let w = WIN_W;
    let h = 772u32; // content height (full_height - 28 status bar)
    let cx = (w / 2) as i32;
    let cy = (h / 2) as i32;
    // Click centre of Retry button at (cx, cy+56+18)
    let click_x = cx;
    let click_y = cy + 56 + 18;

    let action = state.handle_click(click_x, click_y, w);
    assert!(
        matches!(action, ClickAction::OpenNetworkSettings),
        "BL2820: clicking Retry button must return OpenNetworkSettings, got {:?}",
        action
    );
}

/// BL2820: clicking outside the button in offline state returns None.
#[test]
fn bl2820_click_outside_button_in_offline_state_returns_none() {
    let mut state = offline_state();
    let action = state.handle_click(100, 100, WIN_W);
    assert!(
        matches!(action, ClickAction::None),
        "BL2820: clicking outside button in offline state must return None, got {:?}",
        action
    );
}

/// BL2820: illustration uses text_muted colour (not danger or accent).
#[test]
fn bl2820_illustration_uses_muted_colour() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let muted_packed: u32 = sankasi_toolkit::render::pack(muted);
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));

    // The icon's top blob starts 20 px under the icon's top and the body at 42: find the top of the cloud in the middle column (the page's
    // position depends on the window chrome), then sample the middle of the body, 34 px lower
    let px = WIN_W / 2;
    let top = (150..500u32).find(|&y| buf.pixels()[(y * WIN_W + px) as usize] == muted_packed).expect("the cloud is drawn");
    let py = top + 34 + 20;
    let i = (py * WIN_W + px) as usize;
    let pixel = buf.pixels()[i];
    assert!(
        pixel == muted_packed || pixel == bg,
        "BL2820: illustration pixel at ({},{}) should be muted ({:#x}) or bg ({:#x}), got {:#x}",
        px, py, muted_packed, bg, pixel
    );
}

/// BL2820: container is vertically centred — icon top is above centre, button bottom below.
#[test]
fn bl2820_container_vertically_centred() {
    let state = offline_state();
    let buf = render_offline(&state);
    let theme = Theme::dark();
    let bg: u32 = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));
    let cy = (WIN_H / 2) as i32; // 400

    // Icon should have content above centre (y < cy)
    let above = count_non_bg(buf.pixels(), WIN_W, 536, 280, 664, cy as u32, bg);
    // Button should have content below centre (y > cy)
    let below = count_non_bg(buf.pixels(), WIN_W, 540, cy as u32, 660, 500, bg);

    assert!(above >= 200, "BL2820: illustration must extend above vertical centre, got {} pixels", above);
    assert!(below >= 100, "BL2820: button must extend below vertical centre, got {} pixels", below);
}