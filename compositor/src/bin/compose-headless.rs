//! Row 816: headless compositor render — produces a PNG of the composed desktop
//! without requiring DRM/KMS master access. Registers the standard shell surfaces
//! (wallpaper, launcher; the top bar and dock are packages since DP9), calls render_to_texture for each,
//! composites them back-to-front into a single output buffer at 1280×800 (the
//! VM's native DRM mode), and writes the result as
//! docs/own-shell/m1-screenshots/row816-composed-desktop.png.

use anyhow::Result;
use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};
use image::{ImageBuffer, RgbaImage};

fn main() -> Result<()> {
    // Match the VM's native mode reported by DRM: 1280×800 @ 60 Hz.
    let w = 1280u32;
    let h = 800u32;
    let output = OutputConfig {
        name: "HEADLESS-ROW816".to_string(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
            ..Default::default()
        };

    let mut state = CompositorState::new(output);

    // Register the four core shell surfaces that form the composed desktop.
    // Layer ordering: wallpaper (0) < top bar / dock (10) < launcher (5).
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(0),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
        0,
    );
    // DP9: no launcher surface of the compositor's own (the launcher is the org.sankasi.launcher package).

    // DP9: no compositor-drawn top bar or dock; the packages draw them on the PC (not in this headless render).

    eprintln!(
        "headless compose: {} shell surfaces registered",
        state.shell_surfaces.len()
    );

    // Populate textures for every shell surface via w149's software composer.
    let ids: Vec<_> = state.shell_surfaces.keys().copied().collect();
    for id in &ids {
        if let Err(e) = shell::render_to_texture(&mut state, *id) {
            eprintln!("render_to_texture failed for {:?}: {}", id, e);
        }
    }

    // Collect surfaces sorted by layer (back-to-front) for correct compositing.
    let mut surfaces: Vec<_> = state.shell_surfaces.values().collect();
    surfaces.sort_by_key(|s| s.layer);

    // HD25: fill buffer with opaque desktop colour so headless output is never
    // fully transparent. Without this, the PNG has 0% opaque pixels because no
    // app windows are registered as shell surfaces in pure headless mode.
    let desktop_bg: [u8; 4] = [0x17, 0x18, 0x19, 0xFF]; // Graphite Dark desktop role
    let mut buf: Vec<u8> = vec![0; (w * h * 4) as usize];
    for chunk in buf.chunks_exact_mut(4) {
        chunk[0] = desktop_bg[0];
        chunk[1] = desktop_bg[1];
        chunk[2] = desktop_bg[2];
        chunk[3] = desktop_bg[3];
    }

    for ss in &surfaces {
        let x0 = ss.geometry.x.max(0) as u32;
        let y0 = ss.geometry.y.max(0) as u32;
        let sw = ss.geometry.width;
        let sh = ss.geometry.height;
        let x1 = (x0 + sw).min(w);
        let y1 = (y0 + sh).min(h);

        if let Some(ref tex) = ss.texture {
            for dy in 0..(y1 - y0) {
                for dx in 0..(x1 - x0) {
                    let src_idx = ((dy * sw + dx) * 4) as usize;
                    if src_idx + 3 >= tex.pixels.len() {
                        continue;
                    }
                    let sa = tex.pixels[src_idx + 3] as u32;
                    if sa == 0 {
                        continue;
                    }
                    let dst_off = (((y0 + dy) * w + x0 + dx) * 4) as usize;
                    if dst_off + 3 >= buf.len() {
                        continue;
                    }
                    let sr = tex.pixels[src_idx] as u32;
                    let sg = tex.pixels[src_idx + 1] as u32;
                    let sb = tex.pixels[src_idx + 2] as u32;
                    if sa == 255 {
                        buf[dst_off] = sr as u8;
                        buf[dst_off + 1] = sg as u8;
                        buf[dst_off + 2] = sb as u8;
                        buf[dst_off + 3] = 255;
                    } else {
                        let dr = buf[dst_off] as u32;
                        let dg = buf[dst_off + 1] as u32;
                        let db = buf[dst_off + 2] as u32;
                        let inv = 255 - sa;
                        buf[dst_off] = ((sr * sa + dr * inv) / 255) as u8;
                        buf[dst_off + 1] = ((sg * sa + dg * inv) / 255) as u8;
                        buf[dst_off + 2] = ((sb * sa + db * inv) / 255) as u8;
                        buf[dst_off + 3] = 255;
                    }
                }
            }
        }
    }

    // Convert RGBA buffer to PNG via the image crate.
    let img: RgbaImage = ImageBuffer::from_raw(w, h, buf).expect("buffer size matches dimensions");

    let out_path = "docs/own-shell/m1-screenshots/row816-composed-desktop.png";
    std::fs::create_dir_all("docs/own-shell/m1-screenshots")?;
    img.save(out_path)?;
    eprintln!("composed desktop written to {}", out_path);

    Ok(())
}
