//! BL479: navigate the rendered overview through the keyboard device path.
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const W: u32 = 1920;
const H: u32 = 1080;

fn key(seat: &mut InputSeat, state: &mut CompositorState, code: u32) {
    seat.device_events(
        vec![
            CollectedEvent::KeyboardKey {
                keycode: code,
                pressed: true,
            },
            CollectedEvent::KeyboardKey {
                keycode: code,
                pressed: false,
            },
        ],
        state,
    );
}

fn frame(state: &CompositorState) -> Vec<u8> {
    let mut pixels = vec![0; (W * H * 4) as usize];
    overview::draw(&mut pixels, W, H, state, 1);
    pixels
}

#[test]
fn bl479_vertical_edges_keep_the_rendered_selection_and_enter_focuses_it() {
    for bottom in [false, true] {
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (W, H),
            scale: 1.0,
            ..Default::default()
        });
        state.display_modes.reduced_motion = true;
        for id in 1..=6 {
            let at = Rect {
                x: 100,
                y: 100,
                width: 800,
                height: 500,
            };
            windows::add_window(
                &mut state,
                WindowId(id),
                format!("Document {id}"),
                at,
                "com.test.overview".into(),
            );
            state.windows.get_mut(&WindowId(id)).unwrap().client_pixels =
                Some(ClientBufferPixels {
                    width: at.width,
                    height: at.height,
                    scale: 1,
                    pixels: [20 * id as u8, 80, 160, 255].repeat((at.width * at.height) as usize),
                });
        }
        windows::move_window_to_workspace(&mut state, WindowId(6), 1);
        let mut seat = InputSeat::new_test(W, H);
        seat.device_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 125,
                pressed: true,
            }],
            &mut state,
        );
        key(&mut seat, &mut state, 15); // Super+Tab opens overview.
        seat.device_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 125,
                pressed: false,
            }],
            &mut state,
        );
        assert!(overview::is_open(&state));
        let layout = overview::layout_now(&state).unwrap();
        assert_eq!(
            layout.thumbs.len(),
            5,
            "only this workspace's windows appear"
        );
        let cols = layout
            .thumbs
            .iter()
            .take_while(|t| t.rect.y == layout.thumbs[0].rect.y)
            .count();
        assert!(
            cols > 1 && cols < layout.thumbs.len(),
            "fixture must have multiple rows and columns"
        );
        let shot = frame(&state);
        for t in &layout.thumbs {
            let x = t.rect.x as u32 + t.rect.width / 2;
            let y = t.rect.y as u32 + t.rect.height / 2;
            let i = ((y * W + x) * 4) as usize;
            assert_eq!(
                &shot[i..i + 3],
                &[20 * t.id.0 as u8, 80, 160],
                "thumbnail must contain its client's pixels"
            );
        }
        key(&mut seat, &mut state, if bottom { 108 } else { 106 });
        let picked = if bottom { cols } else { 1 };
        assert_eq!(state.overview.as_ref().unwrap().picked, picked);
        let before = frame(&state);
        key(&mut seat, &mut state, if bottom { 108 } else { 103 });
        let after = frame(&state);
        assert!(
            before == after,
            "vertical boundary must leave the rendered selection unchanged (bottom={bottom})"
        );
        assert_eq!(state.overview.as_ref().unwrap().picked, picked);
        let target = layout.thumbs[picked].id;
        key(&mut seat, &mut state, 28);
        assert_eq!(
            state.focused_window,
            Some(target),
            "Enter activates the selected client"
        );
        assert!(state.overview.as_ref().unwrap().closing.is_some());
        overview::tick(&mut state);
        assert!(state.overview.is_none());
    }
}
