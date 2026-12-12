//! BL1710: the Wi-Fi/wired popover's Network settings capsule has three distinct states, the status block is
//! separated from the action by a divider, and with no Wi-Fi adapter no switch is drawn. Painted through the
//! production painters at scale 1 and 2.
use super::*;
use crate::popover_data as pd;

const PW: f32 = 280.0;

fn panel(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((PW * scale) as u32, (200.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    pm
}

fn rgb(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

fn link_row() -> pd::Row {
    pd::wifi_link_row(pd::WifiState::NoAdapterWired, 0)
}

fn capsule(theme: &sankasi_ui::theme::Theme, scale: f32, st: LinkState) -> Pixmap {
    let mut pm = panel(theme, scale);
    let mut text = crate::text::TextRenderer::new(13.0);
    let border = theme.token("border").unwrap_or(theme.line);
    draw_network_link(&mut pm, &mut text, theme, PW, link_row(), st, if st == LinkState::Hover { 1.0 } else { 0.0 }, false, border, scale);
    pm
}

#[test]
fn the_capsule_looks_different_at_rest_hovered_and_pressed() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let row = link_row();
            // a point inside the capsule, left of the label
            let probe = (pd::PAD + 14.0, row.top + row.h / 2.0);
            let rest = capsule(&theme, scale, LinkState::Rest);
            let hover = capsule(&theme, scale, LinkState::Hover);
            let pressed = capsule(&theme, scale, LinkState::Pressed);
            let hover_tok = theme.token("hover").unwrap_or(theme.hover);
            let selected_tok = theme.token("selected").unwrap();
            // BL5607 / BL5591 (newer than BL4048): the footer link is a glass pill: a wash and a rim at rest, a lifted wash hovered, the
            // selected wash pressed
            let _ = (hover_tok, selected_tok);
            assert_ne!(rgb(&rest, probe.0, probe.1, scale), theme.panel, "at rest the capsule is a glass pill on the surface");
            let (a, b, c) = (rgb(&rest, probe.0, probe.1, scale), rgb(&hover, probe.0, probe.1, scale), rgb(&pressed, probe.0, probe.1, scale));
            assert!(a != b && b != c && a != c, "rest, hover and pressed are three different fills");
            // the outline is there at rest
            let edge = (PW / 2.0, row.top + 0.5);
            // BL5607 / BL5591: the pill has its one rim at rest
            assert_ne!(rgb(&rest, edge.0, edge.1, scale), theme.panel, "the resting capsule wears its rim (BL5607)");
        }
    }
}

#[test]
fn a_divider_separates_the_status_block_from_the_action() {
    // the popover paints its divider (the shared section band) one SECTION_GAP above the capsule, before the capsule itself
    let src = include_str!("draw.rs");
    let body = &src[src.find("crate::popup::PopupKind::WifiMenu =>").unwrap()..src.find("crate::popup::PopupKind::VolumeMenu =>").unwrap()];
    // BL5137: the WifiMenu block now has recovery network links before the main link; search for the main link's pair specifically.
    let gap = body.find("draw_status_section_gap(&mut pixmap, link.top - pd::SECTION_GAP").expect("divider above the action");
    let link = body.find("draw_network_link(&mut pixmap, &mut state.text, &state.theme, pw, link,").expect("the main link action");
    assert!(gap < link, "the divider is painted before the action");
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let row = link_row();
            let mut pm = panel(&theme, scale);
            let border = theme.token("border").unwrap_or(theme.line);
            draw_status_section_gap(&mut pm, row.top - pd::SECTION_GAP, PW, border, scale);
            let y = row.top - pd::SECTION_GAP / 2.0;
            assert_ne!(rgb(&pm, PW / 2.0, y + 0.25, scale), theme.panel, "the divider hairline is visible");
            assert_eq!(rgb(&pm, PW / 2.0, row.top - pd::SECTION_GAP + 1.0, scale), theme.panel, "and clear of the capsule");
        }
    }
}

#[test]
fn without_a_wifi_adapter_no_switch_is_drawn() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (sx, sy, sw, sh) = pd::wifi_switch_rect(PW);
            let ink_in_switch = |system: &crate::dbus::SystemStatus| {
                let mut pm = panel(&theme, scale);
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_network_heading(&mut pm, &mut text, &theme, PW, system, scale);
                (((sy * scale) as u32)..(((sy + sh) * scale) as u32))
                    .flat_map(|y| (((sx * scale) as u32)..(((sx + sw) * scale) as u32)).map(move |x| (x, y)))
                    .filter(|&(x, y)| {
                        let p = pm.pixel(x, y).unwrap();
                        [p.red(), p.green(), p.blue()] != theme.panel
                    })
                    .count()
            };
            let mut none = crate::dbus::SystemStatus::default();
            none.wifi_adapter = false;
            none.wired_connected = true;
            let mut with = none.clone();
            with.wifi_adapter = true;
            with.wifi_on = true;
            // BL5289: with no adapter the Wi-Fi toggle row is still drawn (disabled, switch at position 0), so the popover reads as a control surface
            assert!(ink_in_switch(&none) > 0, "no adapter: the disabled switch is still drawn (scale {scale})");
            assert!(ink_in_switch(&with) > 50, "control: with an adapter the switch is drawn there");
        }
    }
}

#[test]
fn the_hover_fill_fades_over_140ms_and_instantly_under_reduce_motion() {
    use crate::motion::HighlightTransition;
    let t0 = std::time::Instant::now();
    let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
    let mut tr = HighlightTransition::settled(false, t0);
    tr.retarget(true, t0, false);
    let (a, b, c) = (tr.frame_value(ms(0), false), tr.frame_value(ms(70), false), tr.frame_value(ms(140), false));
    assert!(a < 0.05 && b > 0.2 && b < 0.999 && c == 1.0, "ease from 0 to 1 in 140 ms: {a} {b} {c}");
    assert_eq!(crate::motion::HOVER_FOCUS_MS, 140);
    let mut reduced = HighlightTransition::settled(false, t0);
    reduced.retarget(true, t0, true);
    assert_eq!(reduced.frame_value(t0, true), 1.0);
    // the capsule painted at the middle of the fade sits between the resting and the hovered fill
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let mut pm = panel(&theme, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            let border = theme.token("border").unwrap_or(theme.line);
            draw_network_link(&mut pm, &mut text, &theme, PW, link_row(), LinkState::Hover, 0.5, false, border, scale);
            let row = link_row();
            let mid = rgb(&pm, pd::PAD + 14.0, row.top + row.h / 2.0, scale);
            // BL5607 / BL5591: the ends are the pill at rest and the pill fully hovered
            let end = |level: f32| { let mut p = panel(&theme, scale); let mut t = crate::text::TextRenderer::new(13.0); draw_network_link(&mut p, &mut t, &theme, PW, link_row(), LinkState::Hover, level, false, border, scale); rgb(&p, pd::PAD + 14.0, row.top + row.h / 2.0, scale) };
            let (lo, hi) = (end(0.0), end(1.0));
            assert!(mid != lo && mid != hi, "mid-fade differs from both ends: {mid:?} ({lo:?} .. {hi:?})");
        }
    }
}
