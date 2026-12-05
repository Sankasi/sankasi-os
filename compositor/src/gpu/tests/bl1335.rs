use super::*;

fn title_band(frame: &[u8], ws: &crate::state::WindowState) -> Vec<u8> {
    let r = crate::ssd::titlebar_rect(ws);
    let mut crop = Vec::new();
    for y in r.y * 2..(r.y + r.height as i32) * 2 {
        let begin = (y as usize * 1280 + r.x as usize * 2) * 4;
        crop.extend_from_slice(&frame[begin..begin + r.width as usize * 2 * 4]);
    }
    crop
}

#[test]
#[serial_test::serial(gpu)]
fn bl1335_real_gpu_ssd_has_no_identity_text_or_title_uploads() {
    for gpu_decorations in [true, false] {
        for dark in [true, false] {
            let (mut s, id) = crate::shell::bl1335_tests::scene(dark);
            s.windows.get_mut(&id).unwrap().app_id = "org.test.bl1335.Window".into();
            let mut g = gpu(1280, 720).expect("BL1335 requires actual headless EGL pixels");
            g.gpu_deco = gpu_decorations;
            warm(&mut g, &s);
            assert_eq!(g.deco_mode, gpu_decorations);
            assert!(g.layered_frames > 0);
            let empty = title_band(&g.read_offscreen().unwrap(), &s.windows[&id]);
            let cpu_empty = title_band(&capture_screenshot(&s).unwrap(), &s.windows[&id]);
            let uploads = g.decos;
            for title in [
                "Terminal",
                "Files\nA document subtitle must not appear",
                "XWayland window",
            ] {
                let ws = s.windows.get_mut(&id).unwrap();
                ws.title = title.into();
                g.frame(&s, true, 0).unwrap();
                assert_eq!(
                    title_band(&g.read_offscreen().unwrap(), &s.windows[&id]),
                    empty,
                    "identity leaked into GPU SSD, gpu_decorations={gpu_decorations} dark={dark}"
                );
                assert_eq!(
                    title_band(&capture_screenshot(&s).unwrap(), &s.windows[&id]),
                    cpu_empty,
                    "identity leaked into composed CPU SSD"
                );
                assert_eq!(
                    g.decos, uploads,
                    "invisible title metadata must not upload decorations"
                );
                assert_eq!(s.windows[&id].title, title);
            }
            // A real control change must still paint and upload through these same caches.
            let ws = s.windows.get_mut(&id).unwrap();
            ws.hovered_button = Some(2);
            ws.hover_on = true;
            ws.hover_t = None;
            g.frame(&s, true, 0).unwrap();
            assert_ne!(
                title_band(&g.read_offscreen().unwrap(), &s.windows[&id]),
                empty,
                "WN1 must retain visible controls"
            );
        }
    }
}
