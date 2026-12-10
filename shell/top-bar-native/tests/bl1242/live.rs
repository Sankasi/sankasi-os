//! BL1242: real native bar commits react to pointer enter/move/leave.
use super::*;

fn at(live: &Live, id: ShellSurfaceId, x: f64, y: f64) -> Vec<u8> {
    let p = live.state.shell_surfaces[&id]
        .client_pixels
        .as_ref()
        .unwrap();
    let scale = p.width as f64 / 320.0;
    let index = (((y * scale).floor() as u32 * p.width + (x * scale).floor() as u32) * 4) as usize;
    p.pixels[index..index + 4].to_vec()
}

fn evidence(live: &Live, id: ShellSurfaceId, dark: bool, scale: f64, state: &str) {
    if scale != 1.0 {
        return;
    }
    if let Ok(dir) = std::env::var("BL1242_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let pixels = live.state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap();
        let image = tiny_skia::Pixmap::from_vec(
            pixels.pixels.clone(),
            tiny_skia::IntSize::from_wh(pixels.width, pixels.height).unwrap(),
        )
        .unwrap();
        image
            .save_png(std::path::Path::new(&dir).join(format!(
                "live-user-{}-{state}.png",
                if dark { "dark" } else { "light" }
            )))
            .unwrap();
    }
}

#[test]
fn bl1242_real_user_menu_lock_hover_enters_moves_and_clears_without_phantom_selection() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    for dark in [true, false] {
        for scale in [1.0, 1.25, 2.0] {
            let mut live = Live::scaled(dark, scale, false);
            live.wait(|l| {
                l.surface("sankasi-top-bar").is_some()
                    || l.state
                        .shell_surfaces
                        .values()
                        .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            });
            let bar = live
                .state
                .shell_surfaces
                .values()
                .find(|s| s.kind == ShellKind::TopBar)
                .unwrap()
                .id;
            live.click(bar, "User");
            live.wait(|l| l.surface("sankasi-user-menu").is_some());
            let id = live.surface("sankasi-user-menu").unwrap();
            let mut lock = None;
            live.wait(|l| {
                let inspect = l.socket.inspect_surfaces();
                let Some(A11y::Tree(tree)) = inspect.bands.get(&bar) else {
                    return false;
                };
                lock = tree["children"]
                    .as_array()
                    .and_then(|nodes| nodes.iter().find(|n| n["name"] == "Lock"))
                    .map(|node| (node["y"].as_f64().unwrap(), node["h"].as_f64().unwrap()));
                lock.is_some()
            });
            let (top, height) = lock.unwrap();
            // BL5037: BL4956's glass account card (USER_CARD_H 64) + BL4932's settings… link
            // replaced the 48 px header and the 304 px popover; the first row follows the layout
            // maths (PAD + USER_CARD_H + SECTION_GAP + 8 = 100) and the popover is user_height() = 374.
            assert_eq!(
                (top, height),
                (100.0, 32.0),
                "actual account header matches command-height geometry (BL4956 card, BL4932 link)"
            );
            assert_eq!(live.state.shell_surfaces[&id].geometry.height, 374);
            let (x, y) = (288.0, top + height / 2.0);
            let idle = at(&live, id, x, y);
            evidence(&live, id, dark, scale, "idle");
            assert!(
                idle[3] < 250,
                "opening by pointer must not paint Lock as selected"
            );
            live.socket.send_pointer_to_layer(id, (0, 0), x, y, None);
            live.wait(|l| at(l, id, x, y) != idle);
            let hover = at(&live, id, x, y);
            evidence(&live, id, dark, scale, "hover-lock");
            assert!(
                hover[3] < 255,
                "hover uses the wash, not opaque keyboard selection"
            );
            // Clear while remaining on the same popup surface, proving motion
            // drives feedback rather than only the pointer-enter redraw.
            live.socket.send_pointer_to_layer(id, (0, 0), x, 32.0, None);
            live.wait(|l| at(l, id, x, y) == idle);
            live.socket
                .send_pointer_to_layer(id, (0, 0), x, y + 34.0, None);
            live.wait(|l| at(l, id, x, y + 34.0) == hover);
            assert_eq!(
                at(&live, id, x, y),
                idle,
                "moving to Switch User clears Lock"
            );
            live.socket
                .send_pointer_to_layer(bar, (0, 0), 10.0, 14.0, None);
            live.wait(|l| at(l, id, x, y + 34.0) == idle);
            assert!(
                live.surface("sankasi-user-menu").is_some(),
                "pointer feedback never activates a command"
            );
        }
    }
}
