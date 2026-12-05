//! BL2241: the two-stroke focus ring on single glass, stacked glass and opaque panes, both themes: the outer stroke against the
//! surface it sits on and the inner stroke against the link or accent content it surrounds are each at least 3:1.
use sankasi_toolkit::{
    focus::draw_focus_ring_themed,
    render::{u32_to_rgb, Renderer},
};
use sankasi_ui::theme::Theme;

fn lin(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn lum(c: [u8; 3]) -> f64 {
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}
fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t).round() as u8)
}

#[test]
fn bl2241_focus_ring_ratios_on_single_stacked_and_opaque_panes_in_both_themes() {
    let mut failing = Vec::new();
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        // single glass: the panel; stacked glass: two layers, each lifted toward the text colour; opaque: the window background
        let glass = theme.panel;
        let stacked = mix(mix(glass, theme.fg, 0.10), theme.fg, 0.10);
        for (pane, surface) in [("single", glass), ("stacked", stacked), ("opaque", theme.bg)] {
            for (what, content) in [("link/accent", theme.accent)] {
                let mut b = Renderer::new_scaled_f(120, 80, 1.0);
                b.clear(surface);
                b.fill_rect(24, 24, 72, 32, content);
                // the content starts 4 px in; rows 0-1 of the ring rect are surface, 2 is the outer stroke, 3 the inner one
                draw_focus_ring_themed(&mut b, 20.0, 20.0, 80.0, 40.0, 4.0, &theme);
                let (w, _) = b.size_px();
                let at = |y: u32| u32_to_rgb(b.pixels()[(y * w + 60) as usize]);
                let (outer, inner) = (at(22), at(23));
                let (r_surface, r_content) = (ratio(outer, at(21)), ratio(inner, at(24)));
                if r_surface < 3.0 {
                    failing.push(format!("{name}/{pane}/{what}: ring to surface {r_surface:.2}"));
                }
                if r_content < 3.0 {
                    failing.push(format!("{name}/{pane}/{what}: ring to content {r_content:.2}"));
                }
            }
        }
    }
    assert!(failing.is_empty(), "failing pairs: {failing:#?}");
}
