//! The selected surface carries no pale outline; keyboard focus owns the ring.
use sankasi_toolkit::{controls, controls_skia, render::{Renderer, u32_to_rgb}};
use sankasi_ui::theme::Theme;

#[test]
fn bl1221_review_0344_unfocused_edges_are_the_selection_body_on_cpu_and_skia() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.set_accent([53, 105, 189]);
        for scale in [1.0, 1.25, 2.0] {
            // A row inset 4px into a 14px card has a 10px radius.
            let radius = controls::spec::radius("card") - 4.0;
            let mut cpu = Renderer::new_scaled_f(240, 64, scale);
            cpu.clear(theme.panel);
            controls::draw_selected_row_surface(&mut cpu, &theme, 10, 10, 200, 36, radius);
            let mut skia = tiny_skia::Pixmap::new(cpu.size_px().0, cpu.size_px().1).unwrap();
            skia.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            controls_skia::draw_selected_row_surface(&mut skia, scale, &theme, 10.0, 10.0, 200.0, 36.0, radius);
            for (x, y) in [(110, 10), (110, 45), (10, 28), (209, 28)] {
                let i = (cpu.px(y) as u32 * cpu.size_px().0 + cpu.px(x) as u32) as usize;
                assert_eq!(u32_to_rgb(cpu.pixels()[i]), controls::selected_row_solid_bg(&theme), "{name} scale={scale}: CPU edge");
                assert_eq!(&skia.data()[i * 4..i * 4 + 3], &controls::selected_row_solid_bg(&theme), "{name} scale={scale}: Skia edge");
            }
            // Both backends must reveal the backing at every rounded corner.
            for (x, y) in [(10, 10), (209, 10), (10, 45), (209, 45)] {
                let i = (cpu.px(y) as u32 * cpu.size_px().0 + cpu.px(x) as u32) as usize;
                assert_eq!(u32_to_rgb(cpu.pixels()[i]), theme.panel);
                assert_eq!(&skia.data()[i * 4..i * 4 + 3], &theme.panel);
            }
            let before = cpu.pixels().to_vec();
            controls::draw_focus_ring_for(&mut cpu, &theme, 10, 10, 200, 36, "selection");
            assert_ne!(cpu.pixels(), before, "keyboard focus has its own visible ring");
            let i = (cpu.px(28) as u32 * cpu.size_px().0 + cpu.px(15) as u32) as usize;
            assert_eq!(cpu.pixels()[i], before[i], "focus preserves the accent marker");
        }
    }
}
