//! Headless replay of the same network actions and painter used by the GUI.
//! Explicit preview data; never runs nmcli or starts a disk installation.
use crate::{
    demo_state, draw_frame,
    interact::{self, Hit},
    network_setup,
    state::Step,
};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{io, path::Path};

fn capture(
    dir: &Path,
    name: &str,
    w: u32,
    h: u32,
    theme: &Theme,
    state: &crate::state::InstallerState,
) -> io::Result<()> {
    let mut image = Renderer::new(w, h);
    draw_frame(&mut image, theme, &mut FontCache::new(16.0), state);
    std::fs::write(
        dir.join(format!("{name}.hits.json")),
        interact::dump_json("Network", (0., 0.)),
    )?;
    let file = std::fs::File::create(dir.join(format!("{name}.png")))?;
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| {
            [
                ((p >> 16) & 255) as u8,
                ((p >> 8) & 255) as u8,
                (p & 255) as u8,
            ]
        })
        .collect();
    encoder
        .write_header()
        .map_err(io::Error::other)?
        .write_image_data(&rgb)
        .map_err(io::Error::other)
}
pub fn write(dir: &Path, w: u32, h: u32, theme: &Theme) -> io::Result<()> {
    let mut state = demo_state();
    state.apply_hit(Hit::GoTo(Step::Network));
    let request = state
        .network
        .pending
        .take()
        .ok_or_else(|| io::Error::other("network refresh not dispatched"))?;
    state.network.apply(network_setup::run(request, true), true);
    state.apply_hit(Hit::NetworkSelect(1));
    state.type_text("preview-password");
    capture(dir, "network-before", w, h, theme, &state)?;
    let before_connected = state.network.snapshot.connected();
    state.apply_hit(Hit::NetworkConnect);
    let blocked_during_activation = !state.advance();
    let request = state
        .network
        .pending
        .take()
        .ok_or_else(|| io::Error::other("network connection not dispatched"))?;
    state.network.apply(network_setup::run(request, true), true);
    state.error_message = None;
    capture(dir, "network-connected", w, h, theme, &state)?;
    let after_connected = state.network.snapshot.connected();
    let profile_count = state.network.profiles.len();
    state.apply_hit(Hit::Next);
    let next_step = format!("{:?}", state.step);
    let handed_off = state.to_install_config().unwrap().network_profiles.len();
    state.step = Step::Network;
    state.apply_hit(Hit::NetworkOffline);
    let report = serde_json::json!({"mode":"preview-only", "before_connected":before_connected,
        "after_connected":after_connected,"blocked_during_activation":blocked_during_activation,
        "profiles":profile_count,"installed_profiles":handed_off,"next_step":next_step,
        "offline_step":format!("{:?}",state.step),"offline":state.offline});
    std::fs::write(
        dir.join("network-evidence.json"),
        serde_json::to_vec_pretty(&report)?,
    )
}
