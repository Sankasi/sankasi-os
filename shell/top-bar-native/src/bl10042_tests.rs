//! BL10042 (design review 17 Dec 1:15 PM: "why does the battery icon look like that? can you make it a little bit smaller; the
//! plug icon is not good, can you make it a flash (lightning) like Mac?"): the top bar's battery is the macOS menu-bar
//! glyph, drawn by the one drawing in sankasi-toolkit::battery that the Control Centre's Battery tile and the Settings
//! Battery pane call too; Low Power Mode turns its fill yellow; a machine without a battery has no power item at all
//! (pinned in bar.rs's `bl10042_tests`). BL10088's own tests pin the shape at the bar; these pin what BL10042 adds on
//! top of it: the Low Power fill, and the same glyph in the Control Centre tile.
use crate::control_center as cc;
use crate::draw::{battery_low_power, paint_battery_glyph, BATTERY_BODY, BATTERY_INK_W, BATTERY_LABEL_PT};
use crate::solid_bar::{BarPalette, BAR_BG};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// The charge x (charging, on AC) grid the owner's row asks for.
const STATES: [(bool, bool); 3] = [(false, false), (true, true), (false, true)];
const CHARGES: [u8; 3] = [10, 50, 100];

struct Mode(u8);
impl Mode {
    fn set(mode: u8) -> Self {
        let before = crate::bar::battery_low_power_mode();
        crate::bar::show_battery_low_power_mode(mode);
        Self(before)
    }
}
impl Drop for Mode {
    fn drop(&mut self) {
        crate::bar::show_battery_low_power_mode(self.0);
    }
}

fn paint(theme: &Theme, percent: u8, state: (bool, bool), scale: f32) -> Pixmap {
    let (w, h) = (BATTERY_INK_W + 4.0, 28.0);
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(BAR_BG[0], BAR_BG[1], BAR_BG[2], 255));
    paint_battery_glyph(&mut pm, theme, false, 2.0, 8.5, BATTERY_INK_W, BATTERY_BODY.1, state.0, percent, state.1, scale, 0.0);
    pm
}

/// The pixel of the fill bar's left end, demultiplied.
fn fill_pixel(pm: &Pixmap, scale: f32) -> [u8; 3] {
    let (ix, iy, _, ih) = crate::draw::battery_inner();
    let x = ((2.0 + ix + 1.0) * scale).round() as u32;
    let y = ((8.5 + iy + ih / 2.0) * scale).round() as u32;
    let c = pm.pixel(x, y).unwrap().demultiply();
    [c.red(), c.green(), c.blue()]
}

fn yellowish(p: [u8; 3]) -> bool {
    p[0] > 200 && p[1] > 150 && p[2] < 120
}

/// BL10042: at 10 / 50 / 100 % x charging / plugged / discharging, at 1x and 2x, the fill is macOS's yellow in Low
/// Power Mode ("Always", or "Only on Battery" off the adapter) and the bar's ink otherwise; the red of a low charge
/// yields to the yellow.
#[test]
fn low_power_mode_fills_the_bar_s_battery_yellow_at_every_state() {
    let theme = Theme::dark();
    for scale in [1.0, 2.0] {
        for &percent in &CHARGES {
            for &state in &STATES {
                // one render per stored choice, each inside its own guard
                let render_at = |mode: u8| {
                    let _m = Mode::set(mode);
                    fill_pixel(&paint(&theme, percent, state, scale), scale)
                };
                let plain = render_at(0);
                let lpm = render_at(2);
                let on_ac = render_at(2);
                let on_battery = render_at(1);
                assert!(yellowish(lpm), "{percent}% {state:?} at {scale}x: Low Power Mode (Always) fills yellow, got {lpm:?}");
                assert!(!yellowish(plain), "{percent}% {state:?} at {scale}x: without Low Power Mode the fill is not yellow");
                // "Only on Battery" is yellow off the adapter; "Always" is yellow everywhere
                assert_eq!(yellowish(on_battery), battery_low_power(1, state.1), "{percent}% {state:?} at {scale}x: Only on Battery");
                assert_eq!(yellowish(on_ac), battery_low_power(2, state.1), "{percent}% {state:?} at {scale}x: Always");
                assert_ne!(plain, lpm);
            }
        }
    }
    // the rule itself
    assert!(!battery_low_power(0, false) && !battery_low_power(0, true));
    assert!(battery_low_power(1, false) && !battery_low_power(1, true));
    assert!(battery_low_power(2, false) && battery_low_power(2, true));
}

/// BL10042: the glyph is the macOS menu-bar box — the body with its terminal at most 25 x 12 pt, and no taller than
/// the bar's other status icons — and the percentage left of it stays the 12 pt of Settings > Battery.
#[test]
fn the_glyph_is_the_small_macos_box() {
    assert!(BATTERY_BODY.0 + 2.5 <= 25.0, "body + terminal: {}", BATTERY_BODY.0);
    assert!(BATTERY_BODY.1 <= 12.0);
    assert_eq!(BATTERY_INK_W, 24.5);
    assert_eq!(BATTERY_LABEL_PT, 12.0);
    // the bar's own drawing is the shared one: the bar's layer equals the toolkit's, byte for byte
    let ink = Theme::dark().token("text_primary").unwrap();
    let bg = BarPalette::new().body.0;
    let red = BarPalette::new().danger;
    for scale in [1.0, 2.0] {
        let bar = crate::draw::battery_layer(ink, bg, 64, true, false, false, scale).unwrap();
        let shared = sankasi_toolkit::battery::layer(ink, bg, red, 64, true, false, false, scale).unwrap();
        assert_eq!(bar.data(), shared.data(), "the bar draws the shared glyph at {scale}x");
    }
}

/// BL10042: the Control Centre's Battery tile carries the same glyph, at the tile's right: its outline is the tile's
/// ink there, and Low Power Mode turns its fill yellow.
#[test]
fn the_control_centre_battery_tile_carries_the_glyph() {
    let theme = Theme::dark();
    let scale = 2.0;
    let layout = cc::layout(false);
    let group = layout.battery.unwrap();
    let data = cc::CcData { battery: Some(64), charging: false, ac_online: false, ..Default::default() };
    let render = |mode: u8| {
        let _m = Mode::set(mode);
        let mut pm = Pixmap::new((cc::WIDTH * scale).ceil() as u32, (layout.height * scale).ceil() as u32).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        crate::draw::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);
        pm
    };
    let gx = group.x + group.w - 14.0 - BATTERY_INK_W;
    let gy = group.y + (group.h - BATTERY_BODY.1) / 2.0;
    // the outline's top edge at the body's middle: the tile's ink
    let outline = |pm: &Pixmap| {
        let c = pm
            .pixel(((gx + BATTERY_BODY.0 / 2.0) * scale).round() as u32, ((gy + 0.5) * scale).round() as u32)
            .unwrap()
            .demultiply();
        [c.red(), c.green(), c.blue()]
    };
    let _never = Mode::set(0);
    let plain = render(0);
    let (ix, iy, _, ih) = crate::draw::battery_inner();
    let fill = |pm: &Pixmap| {
        let c = pm
            .pixel(((gx + ix + 1.0) * scale).round() as u32, ((gy + iy + ih / 2.0) * scale).round() as u32)
            .unwrap()
            .demultiply();
        [c.red(), c.green(), c.blue()]
    };
    let p = fill(&plain);
    assert!(p[0] > 150 && p[2] > 150, "the tile's fill bar is the ink: {p:?}");
    let _always = Mode::set(2);
    let lpm = render(2);
    assert!(yellowish(fill(&lpm)), "the tile's fill turns yellow in Low Power Mode: {:?}", fill(&lpm));
    // the glyph is the shared drawing: the tile's layer equals the bar's
    let bg = if theme.dark { theme.bg } else { [255, 255, 255] };
    let tile = sankasi_toolkit::battery::layer(theme.fg, bg, BarPalette::new().danger, 64, false, false, false, scale).unwrap();
    let bar = crate::draw::battery_layer(theme.fg, bg, 64, false, false, false, scale).unwrap();
    assert_eq!(tile.data(), bar.data());
    assert!(outline(&plain)[0] > 100, "the tile's glyph has its outline: {:?}", outline(&plain));
}