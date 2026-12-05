//! BL3158: Weather footer shows data-source attribution in caption 12 px text_muted;
//! attribution includes provider name and license link, opened in default browser on click.
use crate::model::*;
use crate::ui::*;
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn ready_ui() -> (WeatherUi, Fonts, Theme, Renderer) {
    let provider = FixtureProvider::default();
    let broker = FixtureBroker::default();
    let mut ui = WeatherUi::new_in(
        Box::new(provider),
        Box::new(broker),
        Box::new(FixtureLocation),
        crate::locations::scratch_file(),
    );
    // Grant permission so content renders instead of the permission screen.
    ui.allow_location();
    // Advance past skeleton loading period.
    ui.tick(400.0, 1_400);
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(1000, 700);
    let (w, h) = buf.size();
    ui.draw(&mut buf, &theme, &mut fonts, (w, h));
    (ui, fonts, theme, buf)
}

/// BL3158: attribution footer renders visible pixels at the bottom of the content area.
#[test]
fn bl3158_attribution_footer_renders_in_weather_frame() {
    let (_ui, _fonts, theme, buf) = ready_ui();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let (_, h) = buf.size();
    // The attribution is drawn near the bottom of the content area.
    let bottom_strip_start = h - 40;
    let mut bottom_pixels = 0u32;
    for y in bottom_strip_start..h {
        for x in 0..buf.size().0 {
            if buf.pixels()[(y * buf.size().0 + x) as usize] != bg {
                bottom_pixels += 1;
            }
        }
    }
    assert!(
        bottom_pixels > 20,
        "BL3158: attribution footer must render visible pixels in bottom strip, found {}",
        bottom_pixels
    );
}

/// BL3158: the attribution license link hit region is registered after drawing.
#[test]
fn bl3158_license_link_hit_region_registered() {
    let (ui, _fonts, _theme, _buf) = ready_ui();
    // The hits registry must contain an "attribution:license" entry.
    let rect = ui.hits.rect_of("attribution:license");
    assert!(
        rect.is_some(),
        "BL3158: attribution license link must be registered as a hit region"
    );
    let r = rect.unwrap();
    assert!(r.2 > 0 && r.3 > 0, "hit region must have positive dimensions");
}

/// BL3158: activating the attribution:license hit ID is handled (returns true).
#[test]
fn bl3158_activate_license_link_is_handled() {
    let (mut ui, _fonts, _theme, _buf) = ready_ui();
    let handled = ui.activate("attribution:license");
    assert!(
        handled,
        "BL3158: activate must handle attribution:license hit ID"
    );
}

/// BL3158: clicking the license link hit region triggers activation.
#[test]
fn bl3158_click_license_link_triggers_activation() {
    let (mut ui, _fonts, _theme, _buf) = ready_ui();
    let rect = ui.hits.rect_of("attribution:license")
        .expect("license link hit must exist");
    // Click the center of the license link hit region.
    let clicked = ui.click(rect.0 + rect.2 / 2, rect.1 + rect.3 / 2);
    assert!(clicked, "BL3158: clicking license link region must be handled");
}